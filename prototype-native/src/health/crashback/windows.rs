//! Windows: the last filter before Windows ends a broken program. The thread that crashed may have no stack left or hold any lock, so it
//! only wakes a thread that was waiting for this, and gives it 3 s. When that worked, Echo ends at once (Windows would write a memory
//! picture first and keep the recorder's lock that long); when it didn't, everything goes on as if I weren't there.
//! Passed by: "fail fast" in a foreign library and a broken heap, Windows ends those without asking anybody.
#[path = "callers.rs"]
mod callers;
use super::{ARMED, DEALT, DOWN, LEAVING};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering::SeqCst};
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{SetUnhandledExceptionFilter, EXCEPTION_POINTERS, LPTOP_LEVEL_EXCEPTION_FILTER};
use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT};
use windows_sys::Win32::System::Threading::{CreateEventW, GetCurrentProcess, OpenProcess, SetEvent, Sleep, TerminateProcess, WaitForSingleObject, INFINITE, PROCESS_TERMINATE};

const LAST_MS: u32 = 3000;
/// starts a line that says what was going on: what the encoder was doing, and where the memory was that couldn't be used
const DOING: &str = "@";

struct Ready {
    exe: PathBuf,
    code: PathBuf,
    wake: usize,
    done: usize,
}
static READY: OnceLock<Ready> = OnceLock::new();
static BEFORE: OnceLock<LPTOP_LEVEL_EXCEPTION_FILTER> = OnceLock::new();
static CODE: AtomicI32 = AtomicI32::new(0);
static AT: AtomicUsize = AtomicUsize::new(0);
/// the address an access violation asked for
static WANTED: AtomicUsize = AtomicUsize::new(usize::MAX);
/// the broken thread's state: its stack stays as it is while the filter waits
static STATE: AtomicUsize = AtomicUsize::new(0);
static STARTED: AtomicBool = AtomicBool::new(false);

pub fn catch(exe: &Path, code: &Path) -> bool {
    // SAFETY: two events without a name that live as long as Echo; the filter is a function of this program.
    unsafe {
        let (wake, done) = (CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()), CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()));
        if wake.is_null() || done.is_null() {
            return false;
        }
        let (wake, done) = (wake as usize, done as usize);
        if READY.set(Ready { exe: exe.into(), code: code.into(), wake, done }).is_err() {
            return false;
        }
        if std::thread::Builder::new().name("crash".into()).stack_size(256 * 1024).spawn(helper).is_err() {
            return false;
        }
        let _ = BEFORE.set(SetUnhandledExceptionFilter(Some(filter)));
        true
    }
}

/// asleep until Echo crashes
fn helper() {
    let Some(r) = READY.get() else { return };
    // SAFETY: both events are never closed.
    unsafe { WaitForSingleObject(r.wake as HANDLE, INFINITE) };
    if signing_out() {
        // graphics drivers break on the way out, and 2.0.66 counted that as a crash of Echo's
        DEALT.store(true, SeqCst);
        // SAFETY: as above.
        unsafe { SetEvent(r.done as HANDLE) };
        return;
    }
    let doing = echo_core::encshut::moment(); // before anything here takes time
    if ARMED.load(SeqCst) {
        STARTED.store(start(), SeqCst);
    }
    let doing = doing.map(|m| format!("\n{DOING}{m}")).unwrap_or_default();
    let wanted = near_zero(CODE.load(SeqCst), WANTED.load(SeqCst)).map(|m| format!("\n{DOING}{m}")).unwrap_or_default();
    let broke = format!("{:x} {}{wanted}{doing}", CODE.load(SeqCst), place(AT.load(SeqCst)));
    let _ = std::fs::write(&r.code, broke);
    DEALT.store(true, SeqCst);
    // only now: a stack that is broken itself can end this thread too, and then everything above is done
    #[cfg(target_arch = "x86_64")]
    {
        // SAFETY: the broken thread waits in `filter` for the event below.
        let called: Vec<String> = unsafe { callers::addresses(STATE.load(SeqCst) as *const _) }.into_iter().map(place).collect();
        if !called.is_empty() {
            // added at the end, so what is there already can't get lost
            let _ = std::fs::OpenOptions::new().append(true).open(&r.code).and_then(|mut f| std::io::Write::write_all(&mut f, format!("\n{}", called.join("\n")).as_bytes()));
        }
    }
    // SAFETY: as above.
    unsafe { SetEvent(r.done as HANDLE) };
}

unsafe extern "system" fn filter(p: *const EXCEPTION_POINTERS) -> i32 {
    if let Some(r) = READY.get().filter(|_| !LEAVING.load(SeqCst) && !DOWN.swap(true, SeqCst)) {
        // SAFETY: Windows hands over a valid record; the events live as long as Echo.
        unsafe {
            if let Some(e) = p.as_ref().and_then(|p| p.ExceptionRecord.as_ref()) {
                CODE.store(e.ExceptionCode, SeqCst);
                AT.store(e.ExceptionAddress as usize, SeqCst);
                if e.NumberParameters >= 2 {
                    WANTED.store(e.ExceptionInformation[1], SeqCst);
                }
            }
            STATE.store(p.as_ref().map_or(0, |p| p.ContextRecord as usize), SeqCst);
            SetEvent(r.wake as HANDLE);
            WaitForSingleObject(r.done as HANDLE, LAST_MS);
            if STARTED.load(SeqCst) {
                TerminateProcess(GetCurrentProcess(), CODE.load(SeqCst) as u32);
            }
        }
    }
    // another thread broke first: Echo stays until the new one is started
    for _ in 0..LAST_MS / 50 {
        if LEAVING.load(SeqCst) || DEALT.load(SeqCst) || READY.get().is_none() {
            break;
        }
        // SAFETY: only sleeps.
        unsafe { Sleep(50) };
    }
    // SAFETY: the filter that was there before me, with what Windows gave me.
    BEFORE.get().copied().flatten().map_or(0, |f| unsafe { f(p) })
}

/// An access violation close to 0 means a thing that isn't there (yet, or any more); far from it, memory that was given back. The address
/// itself only says something in the first case.
fn near_zero(code: i32, wanted: usize) -> Option<String> {
    (code == 0xc0000005_u32 as i32 && wanted != usize::MAX).then(|| if wanted < 0x10000 { format!("memory 0x{wanted:x}") } else { "memory far off".into() }) // English for everybody
}

/// "atio6axx.dll +0x1234": the file an address belongs to
fn place(at: usize) -> String {
    const NOWHERE: &str = "an unknown place"; // English for everybody
    if at == 0 {
        return NOWHERE.into(); // a call to nowhere; asked about 0, Windows names Echo itself
    }
    // SAFETY: only asks which file an address belongs to; the buffer's size goes along.
    unsafe {
        let mut m = std::ptr::null_mut();
        let mut buf = [0u16; 520];
        if GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, at as *const u16, &mut m) == 0 {
            return super::gone::place(at).unwrap_or_else(|| NOWHERE.into());
        }
        let n = GetModuleFileNameW(m, buf.as_mut_ptr(), buf.len() as u32) as usize;
        if n == 0 || n >= buf.len() {
            return NOWHERE.into(); // a path that was cut off ends in a folder's name
        }
        let name = String::from_utf16_lossy(&buf[..n]);
        let file = name.rsplit(['\\', '/']).next().unwrap_or("");
        let own = std::env::current_exe().is_ok_and(|e| e.file_name().is_some_and(|f| f.to_string_lossy() == file));
        format!("{} +0x{:x}", if own { "Echo" } else { file }, at.wrapping_sub(m as usize)) // somebody may have named the file anew
    }
}

pub fn start() -> bool {
    let Some(r) = READY.get() else { return false };
    let null = Stdio::null;
    Command::new(&r.exe).args([super::FLAG, &std::process::id().to_string()]).stdin(null()).stdout(null()).stderr(null()).spawn().is_ok()
}

/// Windows is shutting down or the person signs out: whatever breaks now isn't Echo's
pub fn signing_out() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};
    // SAFETY: only reads a number.
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

/// Is that still the Echo that started me? A number can belong to another program by now.
pub fn runs(pid: u32) -> bool {
    let me = std::process::id();
    let all = echo_core::winutil::processes();
    let name = all.iter().find(|p| p.0 == me).map(|p| &p.2);
    // no list at all = Windows couldn't make one: that says nothing
    all.is_empty() || all.iter().any(|p| p.0 == me && p.1 == pid) && all.iter().any(|p| p.0 == pid && Some(&p.2) == name)
}

pub fn end(pid: u32) {
    if echo_core::winutil::processes().is_empty() {
        return; // whose number it is can't be seen
    }
    // SAFETY: a handle opened, checked and closed here; `runs` has just seen that the number belongs to my Echo.
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if !h.is_null() {
            TerminateProcess(h, 1);
            CloseHandle(h);
        }
    }
}

/// a sign-out ends every program of that sign-in, the new Echo too
pub fn desktop_there() -> bool {
    true
}

/// "0xc0000005 in ntdll.dll +0x1234, called from nvoglv64.dll, Echo, while an encoder ran" out of what the helper wrote down
pub fn words(text: &str) -> Option<String> {
    let mut l = text.trim().lines();
    let (code, at) = l.next()?.split_once(' ')?;
    let (doing, way): (Vec<&str>, Vec<&str>) = l.partition(|l| l.starts_with(DOING));
    let from = callers::files(at, &way.into_iter().map(String::from).collect::<Vec<_>>());
    let from = if from.is_empty() { String::new() } else { format!(", called from {}", from.join(", ")) }; // English for everybody
    let doing: String = doing.iter().map(|d| format!(", {}", &d[DOING.len()..])).collect();
    // the callers last: a report is cut at 140 letters
    Some(format!("0x{:08x} in {at}{doing}{from}", u32::from_str_radix(code, 16).ok()?)) // English for everybody
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_file_a_crash_happened_in() {
        assert_eq!(words("c0000005 atio6axx.dll +0x1234\n").as_deref(), Some("0xc0000005 in atio6axx.dll +0x1234"));
        assert_eq!(words("c0000005 ntdll.dll +0x1a12d\nntdll.dll +0x20\nnvoglv64.dll +0x7\nEcho +0x9").as_deref(), Some("0xc0000005 in ntdll.dll +0x1a12d, called from nvoglv64.dll, Echo"));
        assert_eq!(words("c0000005 ntdll.dll +0x1\n@while an encoder ran\nnvEncMFTH264x.dll +0x7").as_deref(), Some("0xc0000005 in ntdll.dll +0x1, while an encoder ran, called from nvEncMFTH264x.dll"));
        assert_eq!(words("c0000005 ntdll.dll +0x1\n@while an encoder ran").as_deref(), Some("0xc0000005 in ntdll.dll +0x1, while an encoder ran"));
        assert_eq!(words("c0000005 ntdll.dll +0x1\n@memory 0x28\n@while an encoder ran\nx.dll +0x7").as_deref(), Some("0xc0000005 in ntdll.dll +0x1, memory 0x28, while an encoder ran, called from x.dll"));
        assert_eq!(near_zero(0xc0000005_u32 as i32, 0x28).as_deref(), Some("memory 0x28"));
        assert!(near_zero(0xc0000005_u32 as i32, 0x7ff0_1234_5678).is_some_and(|t| !t.contains("7ff0")), "no address of this PC in a report");
        assert!(near_zero(0xc0000094_u32 as i32, 0x28).is_none() && near_zero(0xc0000005_u32 as i32, usize::MAX).is_none());
        assert_eq!(words(""), None);
        assert!(place(place as fn(usize) -> String as usize).starts_with("Echo +0x"));
        assert_eq!((place(8).as_str(), place(0).as_str()), ("an unknown place", "an unknown place"));
    }

    #[test]
    fn only_the_echo_that_started_me_counts_as_the_old_one() {
        assert!(!runs(std::process::id()) && !runs(4));
    }
}
