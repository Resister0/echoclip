//! Echo starts again by itself after a crash (25 Dec 2026). Before that the save key was dead until somebody noticed that the tray icon
//! was gone. No second program watches over Echo: the one that crashes starts the new one in the moment it goes down, so whoever ends
//! Echo in the Task Manager, with `kill` or by signing out never gets it back.
//! A crash is a panic on the window's thread, Rust giving up, or a crash in a library (crashback/linux.rs, crashback/windows.rs); on
//! Windows also a window loop that ends with an error. A virus scanner that ends Echo ends it for good, and nothing in here is new to
//! Echo: the same file is started once, as at "Restart" in Settings, with no new start entry and no program that waits.
//! Only after a minute, at most 3 times in 24 hours and 10 minutes apart: the new Echo looks at that once more itself, so a fault in
//! here can't make a loop. Server switch `off:crash_restart`.
use crate::lib_net::log_line; // Echo's own log: the recorder's starts anew with it
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};

#[cfg(any(windows, test))]
#[path = "crashback/gone.rs"]
mod gone;
#[cfg(target_os = "linux")]
#[path = "crashback/linux.rs"]
mod os;
#[cfg(windows)]
#[path = "crashback/windows.rs"]
mod os;

/// `--after-crash <pid>`: the Echo that comes after a crashed one
pub const FLAG: &str = "--after-crash";
/// an Echo that dies sooner isn't started again; the next start asks for a newer version at once (crashmark.rs)
const FIRST: u64 = 60;
const APART: u64 = 600;
const DAY: u64 = 86400;
const A_DAY: usize = 3;
/// the old one gets this long to be gone, then it's ended
const OLD_MAX: Duration = Duration::from_secs(20);

/// a new one may be started
static ARMED: AtomicBool = AtomicBool::new(false);
/// Echo ends on purpose: whatever breaks from here on brings nobody back
static LEAVING: AtomicBool = AtomicBool::new(false);
/// the first crash counts; what breaks while Echo goes down belongs to it
static DOWN: AtomicBool = AtomicBool::new(false);
/// this Echo came after a crashed one
static CAME_BACK: AtomicBool = AtomicBool::new(false);
/// the first crash is dealt with: another thread that breaks meanwhile waits for this, or it would end Echo too early
static DEALT: AtomicBool = AtomicBool::new(false);

fn dir() -> PathBuf {
    echo_core::recorder::app_dir_pub()
}
/// when Echo came back, in seconds since 1970, one per line
fn times_file() -> PathBuf {
    dir().join("came-back.txt")
}
/// what the crash handler could write down in its last moment
fn code_file() -> PathBuf {
    dir().join("crash-code")
}

/// The version that held the recorder's lock last. A crash is told by the next Echo, and that can be a newer one by then: 2.0.68 told a
/// crash in its first hours that may have been 2.0.67's.
fn ran_file() -> PathBuf {
    dir().join("ran")
}

/// writes this version down and returns the one before it
fn ran(f: &std::path::Path, now: &str) -> Option<String> {
    let before = std::fs::read_to_string(f).ok().map(|t| t.trim().to_string()).filter(|t| crate::errsend::is_version(t));
    if before.as_deref() != Some(now) {
        let _ = std::fs::write(f, now);
    }
    before
}

fn unix() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Seconds until Echo may come back once more, 0 = now. A time a little ahead (the clock was set back) counts as this moment, one more
/// than a day ahead is a wrong clock's and counts as nothing.
fn wait(times: &[u64], now: u64) -> u64 {
    let mut ages: Vec<u64> = times.iter().filter(|&&t| t <= now.saturating_add(DAY)).map(|&t| now.saturating_sub(t)).filter(|&a| a < DAY).collect();
    ages.sort_unstable();
    let last = ages.first().map_or(0, |a| APART.saturating_sub(*a));
    last.max(ages.get(A_DAY - 1).map_or(0, |a| DAY - a))
}

fn times() -> Vec<u64> {
    std::fs::read_to_string(times_file()).unwrap_or_default().lines().filter_map(|l| l.trim().parse().ok()).collect()
}

/// the file's new text: the last few only
fn with(mut times: Vec<u64>, now: u64) -> String {
    times.push(now);
    times.iter().skip(times.len().saturating_sub(A_DAY + 1)).map(|t| format!("{t}\n")).collect()
}

fn after(args: &[String]) -> Option<u32> {
    args.iter().position(|a| a == FLAG).and_then(|i| args.get(i + 1)?.parse().ok())
}

/// The command line for a restart. One that somebody asked for doesn't come after a crash any more, or it would count as one and end at once.
pub fn without(args: Vec<String>) -> Vec<String> {
    let at = args.iter().position(|a| a == FLAG).unwrap_or(args.len());
    args.into_iter().enumerate().filter(|(i, _)| *i != at && *i != at + 1).map(|(_, a)| a).collect()
}

/// this Echo came back after a crash
pub fn came_back() -> bool {
    CAME_BACK.load(SeqCst)
}

fn off() -> bool {
    crate::crashmark::off("crash_restart")
}

/// main(), before there is a window: an Echo that comes after a crash waits for the old one, and ends when it shouldn't be there
pub fn early() {
    let Some(pid) = after(&std::env::args().collect::<Vec<_>>()) else { return };
    let no = |why: &str| {
        log_line(&format!("crash: Echo doesn't come back - {why}"));
        std::process::exit(0);
    };
    if off() {
        no("switched off on the server");
    }
    let (now, before) = (unix(), times());
    if wait(&before, now) > 0 {
        no("it came back too often already");
    }
    // written before anything else can go wrong: without it nothing would count the next time
    if std::fs::write(times_file(), with(before.clone(), now)).is_err() {
        no("the time can't be written down");
    }
    let t = Instant::now();
    while os::runs(pid) && t.elapsed() < OLD_MAX {
        std::thread::sleep(Duration::from_millis(100));
    }
    if os::runs(pid) {
        log_line("crash: the old Echo doesn't end, so it's ended now");
        os::end(pid);
        // one that hangs in the graphics driver is gone later, and until then it holds the recorder's lock
        let t = Instant::now();
        std::thread::sleep(Duration::from_secs(1));
        while os::runs(pid) && t.elapsed() < OLD_MAX {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    if !os::desktop_there() {
        // the sign-out took the old one down, that's no crash to count or to tell
        let _ = std::fs::write(times_file(), before.iter().map(|t| format!("{t}\n")).collect::<String>());
        let _ = std::fs::remove_file(code_file());
        no("the desktop is gone");
    }
    CAME_BACK.store(true, SeqCst);
    log_line(&format!("crash: this Echo came back after a crash, waited {:.1} s for the old one", t.elapsed().as_secs_f32()));
}

/// rec_core::wire, once this Echo holds the recorder's lock, on the window's thread: what a crash in a library left behind goes to the
/// crash mark and the error list, and from now on crashes are caught
pub fn ready() {
    let before = ran(&ran_file(), &crate::lib_set::app_version());
    if let Ok(text) = std::fs::read(code_file()) {
        let _ = std::fs::remove_file(code_file());
        if let Some(words) = os::words(&String::from_utf8_lossy(&text)) {
            log_line(&format!("APP CRASH (the run before): {words}"));
            let way: Vec<&str> = std::str::from_utf8(&text).unwrap_or("").lines().skip(1).take(16).collect();
            // on Linux the file goes on with the list of what lies where in memory
            if cfg!(windows) && !way.is_empty() {
                log_line(&format!("crash: the way there, the last call first: {}", way.join(" < ")));
            }
            crate::crashmark::mark(before.as_deref());
            crate::errsend::outside(&words, before.as_deref());
        }
    }
    let exe = crate::lib_set::echo_file();
    let caught = exe.is_some_and(|e| os::catch(&e, &code_file()));
    if !caught {
        log_line("crash: Echo can't come back by itself on this PC");
        return;
    }
    let test = test_hook();
    arm_in(test.as_ref().map_or(FIRST, |t| t.0));
    if let Some((_, secs, kind)) = test {
        slint::Timer::single_shot(Duration::from_secs(secs), move || break_it(&kind));
    }
}

/// once the recorder runs again: the save key had been dead for a moment, and what was before is gone
pub fn say(records: bool) {
    if came_back() {
        let more = if records { "It records again. Moments from before the crash can't be saved." } else { "" };
        crate::rec_core::toast("Echo crashed and is back", more, false);
    }
}

fn arm_in(secs: u64) {
    slint::Timer::single_shot(Duration::from_secs(secs), || {
        let left = wait(&times(), unix());
        if left == 0 && !off() {
            ARMED.store(true, SeqCst);
        } else {
            arm_in(left.clamp(60, 3600)); // the server's switch can change too
        }
    });
}

/// Echo quits, restarts or updates: called before anything is taken down
pub fn leaving() {
    LEAVING.store(true, SeqCst);
}

/// a restart or an update was to end Echo and didn't: Echo goes on
pub fn staying() {
    LEAVING.store(false, SeqCst);
}

/// Rust's last words before it ends the whole program, whichever thread it was
fn gives_up(words: &str) -> bool {
    words.starts_with("panic in a function that cannot unwind") || words.starts_with("panic in a destructor during cleanup")
}

/// The panic hook. `window` = it's the window's thread, and Echo ends with it.
pub fn panicked(info: &std::panic::PanicHookInfo, window: bool) {
    let what = info.payload().downcast_ref::<&str>().copied().unwrap_or("");
    if window || gives_up(what) {
        go("a crash in Echo");
    }
}

/// The window's loop ended. With an error and nobody had quit it's a crash (Windows; on Linux signing out ends it the same way). From here
/// on Echo only closes, without a desktop maybe: what breaks now is no crash any more.
pub fn ended(error: Option<String>) {
    // without OpenGL the next one can't open a window either
    if cfg!(windows) && error.is_some_and(|e| !crate::errsend::no_display(&e)) {
        go("the window's loop ended");
    }
    leaving();
}

fn go(why: &str) {
    if LEAVING.load(SeqCst) || DOWN.swap(true, SeqCst) {
        return;
    }
    if ARMED.load(SeqCst) && !os::signing_out() {
        let ok = os::start();
        log_line(&format!("crash: {why} - {}", if ok { "a new Echo was started" } else { "no new Echo could be started" }));
    }
    DEALT.store(true, SeqCst);
}

/// `ECHO_TEST_CRASH=<kind>:<armed after s>:<crashes after s>`, for test copies: panic, worker (a thread that gives up), segv, two (threads at once), abort
fn test_hook() -> Option<(u64, u64, String)> {
    let v = std::env::var("ECHO_TEST_CRASH").ok()?;
    let mut p = v.split(':');
    let kind = p.next()?.to_string();
    Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?, kind))
}

fn break_it(kind: &str) {
    extern "C" fn cannot_unwind() {
        panic!("a test crash on a worker");
    }
    match kind {
        "panic" => panic!("a test crash"),
        "worker" => { std::thread::spawn(|| cannot_unwind()); }
        "abort" => std::process::abort(),
        // SAFETY: none, that's the point: a test copy reads where nothing is.
        "segv" => unsafe { std::ptr::read_volatile(8 as *const u32); },
        "two" => (0..4).for_each(|_| { std::thread::spawn(|| break_it("segv")); }),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_comes_back_three_times_a_day_and_ten_minutes_apart() {
        let now = 1_800_000_000;
        assert_eq!(wait(&[], now), 0);
        assert_eq!(wait(&[now - 30], now), 570, "10 minutes apart");
        assert_eq!(wait(&[now - 600], now), 0);
        assert_eq!(wait(&[now - 7200, now - 700], now), 0, "the third one");
        assert_eq!(wait(&[now - 7200, now - 4000, now - 700], now), DAY - 7200, "until the first of the three is a day old");
        assert_eq!(wait(&[now - DAY, now - 4000, now - 700], now), 0);
        assert_eq!(wait(&[now + 3600], now), 600, "the clock was set back an hour");
        assert_eq!(wait(&[now + 9 * DAY], now), 0, "written with a wrong clock");
    }

    #[test]
    fn a_crash_belongs_to_the_version_that_ran_before() {
        let f = std::env::temp_dir().join(format!("echo_ran_{}", std::process::id()));
        let _ = std::fs::remove_file(&f);
        assert_eq!(ran(&f, "2.0.69"), None, "an older Echo wrote nothing down");
        assert_eq!(ran(&f, "2.0.69").as_deref(), Some("2.0.69"));
        assert_eq!(ran(&f, "2.0.70-beta.1").as_deref(), Some("2.0.69"), "updated in between");
        assert_eq!(ran(&f, "2.0.70-beta.1").as_deref(), Some("2.0.70-beta.1"));
        std::fs::write(&f, "no version").unwrap();
        assert_eq!(ran(&f, "2.0.70"), None);
        let _ = std::fs::remove_file(&f);
    }

    #[test]
    fn a_program_that_crashes_every_eleven_minutes_comes_back_three_times() {
        let (mut file, mut back) = (String::new(), 0);
        for i in 0..60 {
            let now = 1_800_000_000 + i * 660;
            let t: Vec<u64> = file.lines().map(|l| l.parse().unwrap()).collect();
            if wait(&t, now) == 0 {
                file = with(t, now);
                back += 1;
            }
        }
        assert_eq!(back, 3, "60 crashes in 11 hours");
        assert!(file.lines().count() <= A_DAY + 1);
    }

    #[test]
    fn reads_whom_it_comes_after() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(after(&a(&["echo", FLAG, "4242"])), Some(4242));
        assert_eq!(after(&a(&["echo", "--wait-pid", "4242"])), None);
        assert_eq!(after(&a(&["echo", FLAG])), None);
        assert_eq!(crate::adminrun::wait_pid(&a(&["echo", FLAG, "4242"])), None, "no restart for administrator rights");
    }

    #[test]
    fn a_restart_after_a_crash_is_a_plain_restart() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(without(a(&[FLAG, "4242"])), a(&[]));
        assert_eq!(without(a(&["--autostart", FLAG, "4242", "--to-tray"])), a(&["--autostart", "--to-tray"]));
        assert_eq!(without(a(&["--autostart"])), a(&["--autostart"]));
    }

    #[test]
    fn only_rusts_own_last_words_end_a_worker_and_echo() {
        assert!(gives_up("panic in a function that cannot unwind") && gives_up("panic in a destructor during cleanup"));
        assert!(!gives_up("index out of bounds") && !gives_up(""));
    }
}
