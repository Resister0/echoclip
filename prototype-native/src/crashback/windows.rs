//! Windows: the last filter before Windows ends a broken program. The thread that crashed may have no stack left or hold any lock, so it
//! only wakes a thread that was waiting for this, and gives it 3 s. When that worked, Echo ends at once (Windows would write a memory
//! picture first and keep the recorder's lock that long); when it didn't, everything goes on as if I weren't there.
//! Passed by: "fail fast" in a foreign library and a broken heap, Windows ends those without asking anybody.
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
    if ARMED.load(SeqCst) && !signing_out() {
        STARTED.store(start(), SeqCst);
    }
    let _ = std::fs::write(&r.code, format!("{:x} {}", CODE.load(SeqCst), place(AT.load(SeqCst))));
    DEALT.store(true, SeqCst);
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
            }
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
            return NOWHERE.into();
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

/// "0xc0000005 in atio6axx.dll +0x1234" out of what the helper wrote down
pub fn words(text: &str) -> Option<String> {
    let (code, at) = text.trim().split_once(' ')?;
    Some(format!("0x{:08x} in {at}", u32::from_str_radix(code, 16).ok()?)) // English for everybody
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_file_a_crash_happened_in() {
        assert_eq!(words("c0000005 atio6axx.dll +0x1234\n").as_deref(), Some("0xc0000005 in atio6axx.dll +0x1234"));
        assert_eq!(words(""), None);
        assert!(place(place as fn(usize) -> String as usize).starts_with("Echo +0x"));
        assert_eq!((place(8).as_str(), place(0).as_str()), ("an unknown place", "an unknown place"));
    }

    #[test]
    fn only_the_echo_that_started_me_counts_as_the_old_one() {
        assert!(!runs(std::process::id()) && !runs(4));
    }
}
