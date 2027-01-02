//! An update on Windows that looks like a restart. Up to 2.0.63 the setup closed Echo first and then wrote 137 MB: up to 107 s
//! without Echo, behind the setup's window. Now:
//! 1. the setup runs without a window and only puts the new files into `update-<pid>` next to Echo (hooks.nsh, "/SWAP="). Echo stays
//!    open and records on;
//! 2. the new EchoClip.exe has to start there once (`--selftest`: it answers and ends). The virus scanner looks at it then, too,
//!    and not later while there is no Echo;
//! 3. unsaved edits are asked about and a clip being saved is waited for, then the files change places (updswap.rs);
//! 4. the new Echo starts, says that it got there (`here.txt`) and waits for this one to end (`--updated-from`). Only then this one
//!    ends, and the new one opens on the same page and place (updback.rs).
//!
//! Whatever goes wrong before that: the old files are in place and this Echo goes straight on the way updates always went, with the setup
//! that is on the drive already (autoupd.rs `swap::fall_back`): no second click, no second download. When the exchange itself failed, something holds a file, and
//! the setup would only close Echo and find the same: that waits for the next click or quiet moment. Not at all when the new version doesn't
//! start here or a virus scanner took it (then no way may bring it, and this version stays), nor on a full drive (`room`). A PC where
//! two versions in a row failed doesn't try any more, and `off:update_swap` on the server sends all of them the old way.
//! A Record that runs is waited for. The card, the questions and the order of these steps are in autoupd.rs `swap`; here is what each
//! step does.

use crate::updswap::{self, Fixed};
use echo_core::recorder::log_line;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// native_ui.json: the version whose exchange failed on this PC, or was never heard of again (Echo itself ended in the middle)
const FAILED: &str = "update_swap_failed";
/// how many versions in a row failed
const FAILS: &str = "update_swap_fails";
/// the version that doesn't start on this PC
const NO_START: &str = "update_no_start";
const FROM: &str = "--updated-from";
/// a slow drive took 107 s for all of it
const SETUP_MAX: Duration = Duration::from_secs(5 * 60);
const START_MAX: Duration = Duration::from_secs(120);
/// a file in use (a virus scanner looks at the new one) is waited for this long
const HELD_MAX: Duration = Duration::from_secs(20);
/// the old Echo waits for a clip being saved (twice 30 s at most, savewait.rs), stops its recorder and ends
#[cfg_attr(not(windows), allow(dead_code))]
const OLD_MAX: Duration = Duration::from_secs(100);

/// The files change places, or what an earlier update left is taken away: never both at once
static FILES: Mutex<()> = Mutex::new(());

/// a file couldn't go back after an exchange that failed here: this Echo is the old one, so mending means back
static BACK: AtomicBool = AtomicBool::new(false);

pub const STAYS_OPEN: &str = "Echo stays open and restarts by itself.";
pub const AFTER_RECORD: &str = "Echo restarts for the update when your recording has stopped.";
pub fn installing(version: &str) -> String {
    format!("Installing Echo {version}…")
}

pub enum No {
    /// it didn't work on this PC: on with the other way
    Broken(String),
    /// the new version was started here and ended with an error, or Windows or a virus scanner won't have it: no other way may bring it
    DoesNotStart(String),
    /// an update nobody clicked waits for another quiet moment
    NotNow(&'static str),
}

impl No {
    /// for the log, and for the person who clicked ("" = nothing to say)
    pub fn says(&self) -> (String, &'static str) {
        match self {
            No::NotNow(why) => (why.to_string(), ""),
            No::DoesNotStart(e) => (
                format!("the new Echo doesn't start here ({e})"), // English for everybody
                "The update doesn't start on this PC. Echo stays on this version.",
            ),
            No::Broken(e) => (e.clone(), "The update couldn't be installed right now. Try again in a moment."),
        }
    }
}

/// What this PC remembers about `version`, before a step that Echo may not survive (`going`) and after it. An Echo that ends in the middle
/// never says so: the mark is there already, and the next try goes the old way.
pub fn note(version: &str, how: Option<&No>, going: bool) {
    let set = |k: &str, v: serde_json::Value| {
        if crate::lib_fx::ui_get(k) != v {
            crate::lib_fx::ui_set(k, v);
        }
    };
    match how {
        Some(No::Broken(_)) => {
            set(FAILED, version.into());
            set(FAILS, (crate::lib_fx::ui_get(FAILS).as_u64().unwrap_or(0) + 1).into());
        }
        Some(No::DoesNotStart(_)) => {
            set(FAILED, serde_json::Value::Null);
            set(NO_START, version.into());
        }
        Some(No::NotNow(_)) => set(FAILED, serde_json::Value::Null),
        None if going => set(FAILED, version.into()),
        None => {
            for k in [FAILED, FAILS, NO_START] {
                set(k, serde_json::Value::Null);
            }
        }
    }
}

/// this version was tried here and doesn't start
pub fn no_start(version: &str) -> bool {
    crate::lib_fx::ui_get(NO_START).as_str() == Some(version)
}

/// Room for a setup, whichever way it goes? (Windows only)
pub fn room() -> bool {
    !cfg!(windows) || updswap::fits([home().map_or(0, |d| free(&d)), free(&std::env::temp_dir())])
}

/// Echo's folder
pub fn home() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

/// switched off on the server
pub fn off() -> bool {
    crate::crashmark::off("update_swap")
}

/// The folder for the new files, if this setup may go this way; else the caller starts it as always
pub fn way(setup: &Path, version: &str) -> Option<PathBuf> {
    let dir = home().filter(|_| cfg!(windows))?;
    let failed_before = crate::lib_fx::ui_get(FAILED).as_str() == Some(version) || crate::lib_fx::ui_get(FAILS).as_u64().unwrap_or(0) >= 2;
    let crashes = crate::crashmark::crash_loop();
    if let Err(why) = updswap::way(updswap::knows(setup), off(), failed_before, updswap::open(&dir), crashes, free(&dir)) {
        log_line(&format!("update: the setup closes Echo and writes over it - {why}"));
        return None;
    }
    log_line(&format!("update: {version} is made ready next to this Echo"));
    Some(dir.join(format!("{}{}", updswap::STAGE, std::process::id())))
}

/// main(), first thing on Windows: a new version that is only tried answers and ends, and an exchange that a power cut ended in the
/// middle is mended before anything of Echo is used.
pub fn early() {
    if !cfg!(windows) {
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("--selftest") {
        std::process::exit(0);
    }
    if let Some(d) = home() {
        mend(&d);
    }
}

fn mend(dir: &Path) {
    match updswap::repair(dir, BACK.load(Ordering::Relaxed)) {
        Ok(Fixed::Nothing) => {}
        Ok(f) => log_line(&format!("update: an update was cut off in the middle, now it's {f:?}")),
        Err(e) => log_line(&format!("update: an update was cut off in the middle and couldn't be mended yet: {e}")),
    }
}

/// After an exchange that failed: the new version's folder goes. When a file couldn't go back (a virus scanner still holds it), the list
/// and that folder stay for the next start, and I try again while this Echo runs: until then a tool may be missing.
fn put_away(stage: &Path) {
    let (dir, stage) = (stage.parent().unwrap_or(stage).to_path_buf(), stage.to_path_buf());
    list_right(&dir);
    if updswap::drop_stage(&dir, &stage) {
        return;
    }
    BACK.store(true, Ordering::Relaxed);
    let _ = std::thread::Builder::new().spawn(move || {
        for _ in 0..30 {
            std::thread::sleep(Duration::from_secs(10));
            mend(&dir);
            if updswap::drop_stage(&dir, &stage) {
                BACK.store(false, Ordering::Relaxed);
                return;
            }
        }
    });
}

/// On a worker: the setup's files in `stage`, tried and really on the drive. Anything else than Ok takes the folder away again.
pub fn make_ready(setup: &Path, stage: &Path) -> Result<(), No> {
    let r = written(setup, stage);
    if r.is_err() {
        let _ = std::fs::remove_dir_all(stage);
        // a setup that was ended in its last moment left that folder in Windows' list of programs
        list_right(stage.parent().unwrap_or(stage));
    }
    r
}

fn written(setup: &Path, stage: &Path) -> Result<(), No> {
    let t = Instant::now();
    let dir = stage.parent().unwrap_or(stage);
    let _ = std::fs::remove_dir_all(stage);
    // 450 MB each, of an Echo that ended in the middle of this
    clean(dir);
    let mut c = Command::new(setup);
    c.args(["/S", "/UPDATE"]).arg(format!("/SWAP={}", stage.file_name().unwrap_or_default().to_string_lossy()));
    // this Echo's folder, whatever Windows' list of programs says. NSIS wants it last and without quotes, also with a space in it
    #[cfg(windows)]
    std::os::windows::process::CommandExt::raw_arg(&mut c, format!("/D={}", dir.display()));
    #[cfg(not(windows))]
    c.arg(format!("/D={}", dir.display()));
    let st = run(c, SETUP_MAX).map_err(|e| No::Broken(format!("the setup {e}")))?; // English for everybody
    if !st.success() {
        return Err(No::Broken(format!("the setup stopped ({st})"))); // English for everybody
    }
    let v = updswap::whole(stage).map_err(|e| if updswap::taken(stage) { No::DoesNotStart(e) } else { No::Broken(e) })?;
    let written = t.elapsed().as_secs_f32();
    let mut c = Command::new(stage.join(updswap::EXE));
    c.arg("--selftest");
    // no answer is an answer too: Windows shows its own box when a DLL is missing, and nobody may be there to close it
    // first nobody holds the new files any more, then the new Echo is tried
    let settled = || updswap::settle(stage, Duration::from_secs(60)).map_err(|e| if updswap::taken(stage) { No::DoesNotStart(e) } else { No::Broken(e) });
    settled()?;
    without_boxes(|| tried(c, START_MAX))?;
    settled()?;
    log_line(&format!("update: {v} is ready after {:.0} s (its files after {written:.0} s)", t.elapsed().as_secs_f32()));
    Ok(())
}

/// The new version answers and ends. One that hangs counts as one that doesn't start: written over this Echo it would hang there, too.
/// A file that is held for a moment says nothing about the version.
fn tried(mut c: Command, max: Duration) -> Result<(), No> {
    let mut child = spawn(&mut c)?;
    match ended(&mut child, max) {
        Some(st) if st.success() => Ok(()),
        Some(st) => Err(No::DoesNotStart(st.to_string())),
        None => {
            let _ = child.kill();
            let _ = child.wait();
            Err(No::DoesNotStart(format!("no answer in {} s", max.as_secs()))) // English for everybody
        }
    }
}

/// A file in use is tried again for a while
fn spawn(c: &mut Command) -> Result<Child, No> {
    let mut waited = Duration::ZERO;
    loop {
        match c.spawn() {
            Ok(child) => return Ok(child),
            Err(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33)) && waited < HELD_MAX => waited += step(500),
            Err(e) => return Err(not_started(&e)),
        }
    }
}

/// Windows didn't start it. In use, or no memory for it right now: that passes. Everything else (blocked by a virus scanner, a company's
/// rules or Smart App Control, no program at all) would be the same once it's installed.
fn not_started(e: &std::io::Error) -> No {
    let text = format!("didn't start: {e}"); // English for everybody
    match e.raw_os_error() {
        Some(8 | 14 | 32 | 33 | 1450 | 1455) => No::Broken(text),
        _ => No::DoesNotStart(text),
    }
}

/// What `f` starts ends at once when Windows can't load it, instead of showing a box and staying (a program takes this over from
/// the one that starts it)
fn without_boxes<T>(f: impl FnOnce() -> T) -> T {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Diagnostics::Debug::{SetErrorMode, SEM_FAILCRITICALERRORS};
        // SAFETY: only a setting of this process, a number each time.
        let was = unsafe {
            let was = SetErrorMode(SEM_FAILCRITICALERRORS);
            SetErrorMode(was | SEM_FAILCRITICALERRORS);
            was
        };
        let r = f();
        // SAFETY: as above; the value it had.
        unsafe { SetErrorMode(was) };
        r
    }
    #[cfg(not(windows))]
    {
        f()
    }
}

fn run(mut c: Command, max: Duration) -> Result<ExitStatus, String> {
    let mut child = c.spawn().map_err(|e| format!("didn't start: {e}"))?; // English for everybody
    match ended(&mut child, max) {
        Some(st) => Ok(st),
        None => {
            let _ = child.kill();
            let _ = child.wait();
            Err(format!("took over {} s", max.as_secs())) // English for everybody
        }
    }
}

/// None = it took longer. The time a PC sleeps doesn't count (Windows' clock goes on meanwhile): a setup that was fine was ended when the
/// PC woke up.
fn ended(c: &mut Child, max: Duration) -> Option<ExitStatus> {
    let mut waited = Duration::ZERO;
    loop {
        match c.try_wait() {
            Ok(Some(st)) => return Some(st),
            Ok(None) if waited < max => waited += step(100),
            _ => return None,
        }
    }
}

/// waits, and says how long; a PC that slept in between counts as one second
fn step(ms: u64) -> Duration {
    let t = Instant::now();
    std::thread::sleep(Duration::from_millis(ms));
    t.elapsed().min(Duration::from_secs(1))
}

/// Held on the worker from the exchange until the new Echo is there, or the old files are
pub fn files_turn() -> MutexGuard<'static, ()> {
    FILES.lock().unwrap_or_else(|e| e.into_inner())
}

/// On a worker: the files change places
pub fn exchange(stage: &Path) -> Result<updswap::Swap, String> {
    let r = updswap::swap(stage.parent().unwrap_or(stage), stage, std::process::id());
    if r.is_err() {
        put_away(stage);
    }
    r
}

/// On a worker: the new Echo starts, and has to get as far as waiting for this one (`wait_for_old`). An error = the old files are back
/// (or come back, `put_away`) and this Echo goes on. `busy` = what this Echo mustn't end for, asked when the new one is there: a Record that
/// started in these seconds was cut. Then the new files lie ready again as before.
pub fn start_new(files: updswap::Swap, stage: &Path, busy: impl FnOnce() -> Option<&'static str>) -> Result<Child, No> {
    let exe = stage.parent().unwrap_or(stage).join(updswap::EXE);
    let mut c = Command::new(exe);
    c.args([FROM, &std::process::id().to_string()]);
    let there = got_there(c, &stage.join(updswap::HERE), START_MAX).and_then(|mut child| {
        let Some(why) = busy() else { return Ok(child) };
        let _ = child.kill();
        let _ = child.wait();
        Err(No::NotNow(why))
    });
    match there {
        Ok(child) => {
            registry_version(&files.version);
            files.keep();
            Ok(child)
        }
        Err(no) => {
            let undone = files.undo();
            if undone.is_ok() && matches!(no, No::NotNow(_)) {
                return Err(no);
            }
            let back = undone.err().map(|b| format!(", and not all old files are back yet: {b}")).unwrap_or_default(); // English for everybody
            put_away(stage);
            Err(match no {
                No::DoesNotStart(e) => No::DoesNotStart(e + &back),
                No::Broken(e) => No::Broken(e + &back),
                No::NotNow(why) => No::Broken(why.to_string() + &back),
            })
        }
    }
}

/// It starts and leaves its sign. One that ends before that, or takes longer, is ended.
fn got_there(mut c: Command, sign: &Path, max: Duration) -> Result<Child, No> {
    let _ = std::fs::remove_file(sign);
    let mut child = spawn(&mut c)?;
    let mut waited = Duration::ZERO;
    loop {
        match child.try_wait() {
            // it gave way to another Echo: no fault of this version
            Ok(Some(st)) if st.success() => return Err(No::Broken("the new Echo ended by itself".into())), // English for everybody
            Ok(Some(st)) => return Err(No::DoesNotStart(format!("ended at its start ({st})"))), // English for everybody
            Ok(None) if sign.exists() => return Ok(child),
            Ok(None) if waited < max => waited += step(50),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(No::DoesNotStart(format!("no sign of it in {} s", max.as_secs()))); // English for everybody
            }
        }
    }
}

/// The new Echo runs and waits for this one to be gone. One that ended meanwhile (a clip was still being saved here) is started again:
/// the files are the new ones now.
pub fn leave(mut new: Child) -> ! {
    crate::crashback::leaving();
    if let (Ok(Some(st)), Some(d)) = (new.try_wait(), home()) {
        log_line(&format!("update: the new Echo ended while it waited ({st}), it's started again"));
        let _ = Command::new(d.join(updswap::EXE)).args([FROM, &std::process::id().to_string()]).spawn();
    }
    if let Some(r) = crate::rec_core::rec() {
        r.shutdown();
    }
    crate::tray::stop();
    let _ = slint::quit_event_loop();
    crate::popup::leave();
    log_line("update: this Echo ends, the new one takes over");
    echo_core::recorder::log_flush();
    // Everything is stopped. An ordinary exit asks every loaded library to say goodbye, and a graphics driver that hangs there kept
    // the old Echo around: the setup had to end it
    #[cfg(windows)]
    // SAFETY: ends this process, with the handle Windows has for "myself".
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
        TerminateProcess(GetCurrentProcess(), 0);
    }
    std::process::exit(0)
}

/// rec_core::wire in the new Echo: the recorder and the keys belong to one Echo at a time. The old one only stops its recorder; one
/// that hangs there for longer (`OLD_MAX`) is ended (its clips and a running Record are on the drive already).
#[cfg(windows)]
pub fn wait_for_old() {
    let args: Vec<String> = std::env::args().collect();
    let Some(pid) = from(&args) else { return };
    // the old Echo ends as soon as it sees this
    if let Some(d) = home() {
        let _ = std::fs::write(d.join(format!("{}{pid}", updswap::STAGE)).join(updswap::HERE), b"");
    }
    // it's the one that started me, or it's gone and its number may belong to another program by now. No list at all = Windows couldn't
    // make one: that says nothing
    let runs = || {
        let all = echo_core::winutil::processes();
        all.is_empty() || all.iter().any(|p| p.0 == std::process::id() && p.1 == pid) && all.iter().any(|p| p.0 == pid && p.2.starts_with("echoclip.exe"))
    };
    let (t, mut waited) = (Instant::now(), Duration::ZERO);
    while runs() {
        if waited > OLD_MAX {
            log_line("update: the old Echo doesn't end, so it's ended now");
            // SAFETY: a handle opened, checked and closed here.
            unsafe {
                use windows_sys::Win32::Foundation::CloseHandle;
                use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
                let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
                if !h.is_null() {
                    TerminateProcess(h, 1);
                    CloseHandle(h);
                }
            }
            std::thread::sleep(Duration::from_secs(1));
            break;
        }
        waited += step(50);
    }
    log_line(&format!("update: waited {:.1} s for the old Echo", t.elapsed().as_secs_f32()));
}

/// Is there another Echo? Started by an update I ask for 20 s: the old one is told to end already, and when I ended too because it still
/// held the lock for a moment, there was no Echo at all.
#[cfg(windows)]
pub fn another_runs() -> bool {
    let mut left = if from(&std::env::args().collect::<Vec<_>>()).is_some() || crate::crashback::came_back() { 100 } else { 0 };
    while echo_core::winutil::already_running() {
        if left == 0 {
            return true;
        }
        left -= 1;
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

#[cfg_attr(not(windows), allow(dead_code))]
fn from(args: &[String]) -> Option<u32> {
    args.iter().position(|a| a == FROM).and_then(|i| args.get(i + 1)?.parse().ok())
}

/// the drive with Echo or the temp folder is full (`room`)
pub const NO_ROOM: &str = "Not enough space on this PC";
/// What a person reads when the download gave up. It was "download of https://github.com/... broke off: 41943040 of 131000000 bytes";
/// that stands in the log now
pub fn didnt_load(e: String) -> String {
    crate::lib_net::log_line(&format!("update: {e}"));
    let full = e.contains("os error 28") || !room();
    if full { NO_ROOM } else { "The update didn't finish downloading. Check your internet and try again." }.into()
}

/// the old way: the setup didn't even start
pub const NOT_INSTALLED: &str = "The update couldn't be installed. Download Echo from echoclip.link.";

/// On a worker, a while after the start: what the version before left behind
pub fn tidy() {
    let Some(dir) = home().filter(|_| cfg!(windows)) else { return };
    let _turn = files_turn();
    // the old Echo was ended before it took its list away, or a file was held at the start
    mend(&dir);
    clean(&dir);
    list_right(&dir);
}

fn clean(dir: &Path) {
    // by the list of programs: another account's Echo can't be opened, and looked gone
    #[cfg(windows)]
    let all = echo_core::winutil::processes();
    #[cfg(not(windows))]
    let all: Vec<(u32, u32, String)> = Vec::new();
    // no list at all = Windows couldn't make one
    if all.is_empty() {
        return;
    }
    let n = updswap::clean(dir, |pid| all.iter().any(|p| p.0 == pid && p.2.starts_with("echoclip.exe")));
    if n > 0 {
        log_line(&format!("update: {n} files of the version before are gone"));
    }
}

/// Windows' list of programs names this folder and the version that runs (updswap.rs `listed_wrong`)
fn list_right(dir: &Path) {
    #[cfg(windows)]
    registry::mend(dir);
    #[cfg(not(windows))]
    let _ = dir;
}

#[cfg(windows)]
fn free(dir: &Path) -> u64 {
    echo_core::winutil::disk_free(&dir.to_string_lossy())
}
#[cfg(not(windows))]
fn free(_: &Path) -> u64 {
    0
}

/// Windows' list of programs (and winget) shows the version that is really there
fn registry_version(v: &str) {
    #[cfg(windows)]
    registry::set("DisplayVersion", v);
    #[cfg(not(windows))]
    let _ = v;
}

/// the entry the setup makes (Tauri's installer.nsi, UNINSTKEY)
#[cfg(windows)]
mod registry {
    use std::path::Path;
    use windows_sys::Win32::System::Registry::{RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ};

    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Echo";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    fn get(name: &str) -> Option<String> {
        let (key, name, mut buf) = (wide(KEY), wide(name), [0u16; 1024]);
        let mut bytes = std::mem::size_of_val(&buf) as u32;
        // SAFETY: NUL-terminated names; `bytes` tells Windows how long `buf` is.
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut bytes) };
        (r == 0).then(|| String::from_utf16_lossy(&buf[..(bytes as usize / 2).min(buf.len())]).trim_end_matches('\0').to_string())
    }

    /// only in an entry that is there: a copy without a setup gets none
    pub fn set(name: &str, value: &str) {
        if get("UninstallString").is_none() {
            return;
        }
        let (key, name, value) = (wide(KEY), wide(name), wide(value));
        // SAFETY: NUL-terminated names and text, with the text's length in bytes.
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, value.as_ptr().cast(), (value.len() * 2) as u32) };
    }

    pub fn mend(dir: &Path) {
        let (Some(uninstaller), mine) = (get("UninstallString"), crate::lib_set::app_version()) else { return };
        let d = dir.display();
        let (folder, version) = crate::updswap::listed_wrong(&uninstaller, &get("DisplayVersion").unwrap_or_default(), &d.to_string(), &mine);
        if folder {
            set("UninstallString", &format!("\"{d}\\uninstall.exe\""));
            set("InstallLocation", &format!("\"{d}\""));
            set("DisplayIcon", &format!("\"{d}\\EchoClip.exe\""));
        }
        // an own build has no version of its own (0.1.0)
        if version && option_env!("ECHO_VERSION").is_some() {
            set("DisplayVersion", &mine);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_that_gave_up_says_so_in_plain_words() {
        let said = didnt_load("download of https://github.com/x broke off: 9 of 20 bytes".into());
        assert!(said.contains("Check your internet") && !said.contains("http"));
        assert_eq!(didnt_load("No space left on device (os error 28)".into()), NO_ROOM);
    }

    #[test]
    fn the_new_echo_knows_whom_to_wait_for() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(from(&a(&["EchoClip.exe", FROM, "4242"])), Some(4242));
        assert_eq!(from(&a(&["EchoClip.exe", "--autostart"])), None);
        assert_eq!(from(&a(&["EchoClip.exe", FROM])), None);
        // the switch for admin rights has a meaning of its own on Windows (adminrun.rs `apply`)
        assert_eq!(crate::adminrun::wait_pid(&a(&["EchoClip.exe", FROM, "4242"])), None);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn a_setup_that_hangs_is_ended() {
        let c = |s: &str| { let mut c = Command::new("sh"); c.args(["-c", s]); c };
        assert!(run(c("exit 0"), START_MAX).unwrap().success());
        assert!(!run(c("exit 2"), START_MAX).unwrap().success());
        assert!(run(c("sleep 5"), Duration::from_millis(200)).unwrap_err().starts_with("took over"));
        assert!(run(Command::new("/no/such/setup"), START_MAX).unwrap_err().starts_with("didn't start"));
    }

    /// the old way may bring a version that was only slow here, never one that can't start
    #[test]
    #[cfg(target_os = "linux")]
    fn only_proof_says_that_a_version_does_not_start() {
        let c = |s: &str| { let mut c = Command::new("sh"); c.args(["-c", s]); c };
        assert!(tried(c("exit 0"), START_MAX).is_ok());
        assert!(matches!(tried(c("exit 53"), START_MAX), Err(No::DoesNotStart(_))));
        assert!(matches!(tried(c("exec sleep 5"), Duration::from_millis(200)), Err(No::DoesNotStart(_))), "a version that hangs would hang there, too");
        let win = |n: i32| not_started(&std::io::Error::from_raw_os_error(n));
        assert!(matches!(win(32), No::Broken(_)) && matches!(win(1455), No::Broken(_)), "in use, or no memory for it: that passes");
        for blocked in [5, 193, 225, 226, 1260, 4551] {
            assert!(matches!(win(blocked), No::DoesNotStart(_)), "{blocked}: it would be blocked in Echo's folder, too");
        }
    }

    /// the old Echo ends only for a new one that got there
    #[test]
    #[cfg(target_os = "linux")]
    fn a_new_echo_that_dies_or_hangs_at_its_start_is_noticed() {
        let sign = std::env::temp_dir().join(format!("echo-updrun-{}-here", std::process::id()));
        let c = |s: &str| { let mut c = Command::new("sh"); c.args(["-c", s]).env("SIGN", &sign); c };
        let max = Duration::from_secs(20);
        std::fs::write(&sign, "").unwrap(); // from a try before this one
        assert!(matches!(got_there(c("exit 3"), &sign, max), Err(No::DoesNotStart(e)) if e.starts_with("ended at its start")));
        assert!(matches!(got_there(c("exec sleep 5"), &sign, Duration::from_millis(400)), Err(No::DoesNotStart(_))), "it hangs");
        assert!(matches!(got_there(c("exit 0"), &sign, max), Err(No::Broken(_))), "it gave way to another Echo");
        assert!(matches!(got_there(Command::new("/no/such/echo"), &sign, max), Err(No::DoesNotStart(e)) if e.starts_with("didn't start")));
        assert!(got_there(c(": > \"$SIGN\"; exec sleep 1"), &sign, max).is_ok());
        let _ = std::fs::remove_file(&sign);
    }
}
