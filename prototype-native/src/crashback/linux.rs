//! Linux: the signals of a broken program. In the handler only what is allowed there: the texts and the command line are made ready
//! before, nothing asks for memory, and the kernel is called directly for the new process (glibc's own fork takes locks the crashed
//! thread may hold). What was there before me comes back first, so Rust's word about a full stack and the system's core file stay.
use super::{ARMED, DEALT, DOWN, LEAVING};
use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicI32, Ordering::SeqCst};
use std::sync::OnceLock;
use std::time::Duration;

const SIGNALS: [(i32, &str); 5] = [(libc::SIGSEGV, "SIGSEGV"), (libc::SIGBUS, "SIGBUS"), (libc::SIGILL, "SIGILL"), (libc::SIGFPE, "SIGFPE"), (libc::SIGABRT, "SIGABRT")];

struct Ready {
    argv: Vec<*const libc::c_char>,
    /// the same without systemd-run
    plain: Vec<*const libc::c_char>,
    /// owns what the two point to
    _args: Vec<CString>,
    code: CString,
    /// Echo runs as a systemd service: that ends with its main program and takes the new Echo along, unless it had time to leave
    service: bool,
}
// SAFETY: written once before the handlers are there and only read after; the pointers go to CStrings it owns itself.
unsafe impl Sync for Ready {}
// SAFETY: as above.
unsafe impl Send for Ready {}

static READY: OnceLock<Ready> = OnceLock::new();
static BEFORE: OnceLock<[libc::sigaction; 5]> = OnceLock::new();
/// a program Echo starts is a copy of Echo for a moment: a crash in there isn't Echo's
static ME: AtomicI32 = AtomicI32::new(0);

fn command(exe: &Path, pid: u32, service: bool) -> Option<Vec<CString>> {
    let mut a = vec![];
    if service {
        a.extend(["/usr/bin/systemd-run", "--user", "--scope", "--collect", "--quiet", "--"].map(|s| s.as_bytes().to_vec()));
    }
    a.push(exe.as_os_str().as_bytes().to_vec());
    a.extend([super::FLAG.as_bytes().to_vec(), pid.to_string().into_bytes()]);
    a.into_iter().map(|b| CString::new(b).ok()).collect()
}

pub fn catch(exe: &Path, code: &Path) -> bool {
    let service = crate::linux::needs_own_scope();
    let (Some(args), Ok(code)) = (command(exe, std::process::id(), service), CString::new(code.as_os_str().as_bytes())) else { return false };
    let list = |a: &[CString]| a.iter().map(|a| a.as_ptr()).chain([std::ptr::null()]).collect::<Vec<_>>();
    let (argv, plain) = (list(&args), list(&args[args.len() - 3..]));
    if READY.set(Ready { argv, plain, _args: args, code, service }).is_err() {
        return false;
    }
    ME.store(std::process::id() as i32, SeqCst);
    // SAFETY: plain C structs that are filled by sigaction itself, or in full before they are used.
    unsafe {
        let mut before: [libc::sigaction; 5] = std::mem::zeroed();
        for ((sig, _), b) in SIGNALS.iter().zip(before.iter_mut()) {
            libc::sigaction(*sig, std::ptr::null(), b);
        }
        // who catches one of these may repair it and go on: then that's no crash, and I want to know that it exists
        if SIGNALS.iter().zip(&before).any(|((s, _), b)| ![libc::SIGSEGV, libc::SIGBUS].contains(s) && b.sa_sigaction != libc::SIG_DFL) {
            super::log_line("crash: another part of Echo catches crash signals too");
        }
        let _ = BEFORE.set(before);
        let mut mine: libc::sigaction = std::mem::zeroed();
        mine.sa_sigaction = on_signal as extern "C" fn(i32, *mut libc::siginfo_t, *mut libc::c_void) as usize;
        mine.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK;
        libc::sigemptyset(&mut mine.sa_mask);
        SIGNALS.iter().all(|(sig, _)| libc::sigaction(*sig, &mine, std::ptr::null_mut()) == 0)
    }
}

extern "C" fn on_signal(sig: i32, info: *mut libc::siginfo_t, ctx: *mut libc::c_void) {
    // SAFETY: the kernel hands over a valid info and context; everything called here is allowed in a signal handler.
    unsafe {
        // sent by somebody (`kill`, abort()): it doesn't come again by itself, so it's sent again below and has to end Echo then
        let sent = (*info).si_code <= 0;
        let mut plain: libc::sigaction = std::mem::zeroed();
        plain.sa_sigaction = libc::SIG_DFL;
        let old = SIGNALS.iter().position(|s| s.0 == sig).and_then(|i| BEFORE.get().map(|b| &b[i]));
        if ME.load(SeqCst) == libc::getpid() && !LEAVING.load(SeqCst) {
            if !DOWN.swap(true, SeqCst) {
                // the new one first: writing down where it happened may take a moment
                if ARMED.load(SeqCst) {
                    start();
                }
                write_down(sig, at(ctx));
                DEALT.store(true, SeqCst);
            }
            // another thread broke first: Echo stays until the new one is started
            for _ in 0..60 {
                if DEALT.load(SeqCst) {
                    break;
                }
                nap(50);
            }
        }
        // only now, or the next thread with this signal would end Echo before the new one is started
        libc::sigaction(sig, old.filter(|_| !sent).unwrap_or(&plain), std::ptr::null_mut());
        if sent {
            libc::raise(sig);
        }
    }
}

/// where the thread was when it broke
#[cfg(target_arch = "x86_64")]
// SAFETY: only for the third argument of a handler with SA_SIGINFO.
unsafe fn at(ctx: *mut libc::c_void) -> u64 {
    // SAFETY: the third argument of a handler with SA_SIGINFO is the thread's saved state.
    unsafe { (*(ctx as *const libc::ucontext_t)).uc_mcontext.gregs[libc::REG_RIP as usize] as u64 }
}
#[cfg(not(target_arch = "x86_64"))]
// SAFETY: looks at nothing, it is unsafe like the one above so that both are called the same way.
unsafe fn at(_: *mut libc::c_void) -> u64 {
    0
}

/// a number as hex into `buf`, without asking for memory
fn hex(mut n: u64, buf: &mut [u8; 16]) -> &[u8] {
    let mut i = 16;
    loop {
        i -= 1;
        buf[i] = b"0123456789abcdef"[(n & 15) as usize];
        n >>= 4;
        if n == 0 || i == 0 {
            return &buf[i..];
        }
    }
}

/// "<signal> <address>" in hex, then the list of what lies where in Echo's memory: `words` finds the file's name with it
// SAFETY: for the signal handler: only calls that are allowed there, and memory of its own.
unsafe fn write_down(sig: i32, at: u64) {
    let Some(r) = READY.get() else { return };
    let mut b = [0u8; 16];
    // SAFETY: open, read, write and close with buffers of the given sizes.
    unsafe {
        let f = libc::open(r.code.as_ptr(), libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC | libc::O_CLOEXEC, 0o600);
        if f < 0 {
            return;
        }
        let put = |t: &[u8]| { libc::write(f, t.as_ptr().cast(), t.len()); };
        put(hex(sig as u64, &mut b));
        put(b" ");
        put(hex(at, &mut b));
        put(b"\n");
        let maps = libc::open(c"/proc/self/maps".as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC);
        if maps >= 0 {
            let mut chunk = [0u8; 2048];
            loop {
                let n = libc::read(maps, chunk.as_mut_ptr().cast(), chunk.len());
                if n <= 0 {
                    break;
                }
                put(&chunk[..n as usize]);
            }
            libc::close(maps);
        }
        libc::close(f);
    }
}

fn nap(ms: i64) {
    let t = libc::timespec { tv_sec: ms / 1000, tv_nsec: ms % 1000 * 1_000_000 };
    // SAFETY: only sleeps.
    unsafe { libc::nanosleep(&t, std::ptr::null_mut()) };
}

/// The new Echo, with nothing of this one: no open files (the AppImage's own would stay mounted), no output (the pipe behind it may be what broke)
pub fn start() -> bool {
    let Some(r) = READY.get() else { return false };
    let pid = run(&r.argv);
    if pid > 0 && r.service {
        nap(1500);
        let mut how = 0;
        // SAFETY: only asks how the process I just started is.
        if unsafe { libc::waitpid(pid, &mut how, libc::WNOHANG) } == pid && how != 0 {
            return run(&r.plain) > 0; // systemd didn't want to
        }
    }
    pid > 0
}

/// allowed in a signal handler. 0 or less = it didn't work
fn run(argv: &[*const libc::c_char]) -> i32 {
    extern "C" {
        static environ: *const *const libc::c_char;
    }
    // SAFETY: a plain copy of this process that only calls the kernel before it becomes the new Echo; argv ends in a null.
    unsafe {
        let pid = libc::syscall(libc::SYS_clone, libc::SIGCHLD as libc::c_long, 0, 0, 0, 0);
        if pid == 0 {
            let mut none: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&mut none);
            libc::sigprocmask(libc::SIG_SETMASK, &none, std::ptr::null_mut());
            libc::setsid();
            let null = libc::open(c"/dev/null".as_ptr(), libc::O_RDWR);
            for fd in 0..3 {
                libc::dup2(null, fd);
            }
            if libc::syscall(libc::SYS_close_range, 3, libc::c_uint::MAX, 0) != 0 {
                for fd in 3..4096 {
                    libc::close(fd);
                }
            }
            libc::execve(argv[0], argv.as_ptr(), environ);
            libc::_exit(127);
        }
        pid as i32
    }
}

/// signing out sends SIGTERM, which is no crash; the new Echo looks whether the desktop is there (`desktop_there`)
pub fn signing_out() -> bool {
    false
}

/// Is that still an Echo that runs? One that is only waiting to be cleared away (Z) is gone once its last thread is: until then it holds
/// the recorder's lock.
pub fn runs(pid: u32) -> bool {
    let Ok(s) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { return false };
    let (Some(a), Some(b)) = (s.find('('), s.rfind(')')) else { return false };
    let mine = std::fs::read_to_string("/proc/self/comm").unwrap_or_default();
    let threads = || std::fs::read_dir(format!("/proc/{pid}/task")).map_or(0, |d| d.count());
    s[a + 1..b] == *mine.trim_end() && (!s[b + 1..].trim_start().starts_with(['Z', 'X']) || threads() > 1)
}

pub fn end(pid: u32) {
    // SAFETY: only sends a signal; `runs` has just seen that the number belongs to an Echo.
    unsafe { libc::kill(pid as i32, libc::SIGKILL) };
}

/// After signing out there is nothing to draw on. A desktop that crashed itself is back within seconds.
pub fn desktop_there() -> bool {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let way = match (var("WAYLAND_DISPLAY"), var("DISPLAY")) {
        (Some(w), _) => Path::new(&var("XDG_RUNTIME_DIR").unwrap_or_default()).join(w),
        (None, Some(d)) if d.starts_with(':') => {
            let n: String = d[1..].chars().take_while(char::is_ascii_digit).collect();
            let f = Path::new("/tmp/.X11-unix").join(format!("X{n}"));
            if !f.exists() {
                return true; // only reachable another way: Echo's window will tell
            }
            f
        }
        _ => return true,
    };
    (0..20).any(|i| {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(500));
        }
        std::os::unix::net::UnixStream::connect(&way).is_ok()
    })
}

/// "SIGSEGV in libmpv.so.2 +0x1234" out of what the handler wrote down
pub fn words(text: &str) -> Option<String> {
    let mut lines = text.lines();
    let (sig, at) = lines.next()?.split_once(' ')?;
    let (sig, at) = (i32::from_str_radix(sig, 16).ok()?, u64::from_str_radix(at.trim(), 16).ok()?);
    let name = SIGNALS.iter().find(|s| s.0 == sig)?.1;
    let own = std::env::current_exe().ok().and_then(|e| Some(e.file_name()?.to_str()?.to_string()));
    // the file's first piece in memory is where counting starts
    let piece = |l: &str| {
        let (a, b) = l.split_whitespace().next()?.split_once('-')?;
        // the path is all the rest, blanks too. Only what is sure to be a program file's name goes on, never a piece of a folder's
        let path = l[l.find('/')?..].trim_end_matches(" (deleted)");
        let file = path.rsplit('/').next()?;
        let file = if own.as_deref() == Some(file) { "Echo" } else if file.contains(".so") { file } else { "another file" }.to_string();
        Some((u64::from_str_radix(a, 16).ok()?, u64::from_str_radix(b, 16).ok()?, file))
    };
    let all: Vec<_> = lines.filter_map(piece).collect();
    let place = all.iter().find(|(a, b, _)| (*a..*b).contains(&at)).map(|(_, _, f)| {
        let first = all.iter().find(|x| x.2 == *f).map_or(0, |x| x.0);
        format!("{f} +0x{:x}", at - first)
    });
    Some(format!("{name} in {}", place.unwrap_or_else(|| "an unknown place".into()))) // English for everybody
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    fn shown(c: &[CString]) -> Vec<&CStr> {
        c.iter().map(|c| c.as_c_str()).collect()
    }

    #[test]
    fn finds_the_file_a_crash_happened_in() {
        let maps = "b 7f0000001234\n7f0000000000-7f0000001000 r--p 00000000 08:06 1 /usr/lib64/libmpv.so.2\n7f0000001000-7f0000009000 r-xp 00001000 08:06 1 /usr/lib64/libmpv.so.2\n7f0000009000-7f000000a000 rw-p 00000000 00:00 0\n";
        assert_eq!(words(maps).as_deref(), Some("SIGSEGV in libmpv.so.2 +0x1234"));
        let blank = "b 7f0000000010\n7f0000000000-7f0000001000 r-xp 00000000 08:06 1 /home/x/My Games/Echo two/libfoo.so (deleted)\n";
        assert_eq!(words(blank).as_deref(), Some("SIGSEGV in libfoo.so +0x10"), "never a folder's name");
        assert_eq!(words(&blank.replace("libfoo.so", "some name")).as_deref(), Some("SIGSEGV in another file +0x10"));
        assert_eq!(words("6 0\n").as_deref(), Some("SIGABRT in an unknown place"));
        assert_eq!(words(""), None);
        assert_eq!(words("63 0\n"), None, "no signal of mine");
    }

    #[test]
    fn writes_numbers_without_asking_for_memory() {
        let mut b = [0; 16];
        assert_eq!(hex(0, &mut b), b"0");
        assert_eq!(hex(0x7f00_1234, &mut b), b"7f001234");
        assert_eq!(hex(u64::MAX, &mut b), b"ffffffffffffffff");
    }

    #[test]
    fn a_service_starts_the_new_echo_outside_of_itself() {
        let c = command(Path::new("/opt/my games/Echo.AppImage"), 42, false).unwrap();
        assert_eq!(shown(&c), [c"/opt/my games/Echo.AppImage", c"--after-crash", c"42"]);
        let c = command(Path::new("/e"), 42, true).unwrap();
        assert_eq!(c[0].as_c_str(), c"/usr/bin/systemd-run");
        assert_eq!(shown(&c[6..]), [c"/e", c"--after-crash", c"42"]);
    }

    #[test]
    fn only_an_echo_counts_as_the_old_one() {
        assert!(runs(std::process::id()));
        assert!(!runs(1), "another program has that number by now");
        assert!(!runs(u32::MAX - 1));
    }
}
