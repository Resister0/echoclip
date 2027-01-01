//! Settings > App Settings > "Run as administrator" (Windows). Windows hides the keys pressed in a game that runs as administrator
//! from a program that doesn't, so Echo's save keys did nothing there (a user's mail, Dec 2026). Turned on, Echo starts
//! itself again with admin rights (Windows asks once) and the old copy quits; the new one waits for it (--wait-pid).
//! "Start with Windows" then uses a scheduled task with the highest rights instead of the Run entry, because Windows
//! skips Run entries that need admin rights without asking. Turned off, the task goes and the Run entry is back.

/// the scheduled task's name
#[cfg_attr(not(windows), allow(dead_code))]
const TASK: &str = "Echo (administrator)";

#[cfg_attr(not(windows), allow(dead_code))]
/// `--wait-pid <pid>` from the command line
pub fn wait_pid(args: &[String]) -> Option<u32> {
    args.iter().position(|a| a == "--wait-pid").and_then(|i| args.get(i + 1)?.parse().ok())
}

/// 16 Dec 2026: the command line of the Echo a restart or update starts: this one's (without an old --wait-pid) +
/// --wait-pid <this pid>, so the new Echo waits for this one instead of finding it still closing, handing over to it
/// and quitting (then neither was left). Linux only: on Windows --wait-pid also marks the copy started for admin rights
/// (apply below), so a Windows restart passes none.
#[cfg_attr(windows, allow(dead_code))]
pub fn restart_args(old: &[String], pid: u32) -> Vec<String> {
    let mut out = Vec::new();
    let mut skip = false;
    for a in old {
        if skip {
            skip = false;
            continue;
        }
        if a == "--wait-pid" {
            skip = true;
            continue;
        }
        out.push(a.clone());
    }
    out.push("--wait-pid".into());
    out.push(pid.to_string());
    out
}

#[cfg_attr(not(windows), allow(dead_code))]
/// schtasks' arguments: make the task (at sign-in, highest rights, replaces an old one) or remove it
pub fn task_args(exe: &str, on: bool) -> Vec<String> {
    if on {
        ["/Create", "/TN", TASK, "/TR", &format!("\"{exe}\" --autostart"), "/SC", "ONLOGON", "/RL", "HIGHEST", "/F"].map(String::from).to_vec()
    } else {
        ["/Delete", "/TN", TASK, "/F"].map(String::from).to_vec()
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
/// may Echo start itself again with admin rights? Only for an administrator UAC holds back (`held_back`): a standard
/// user would get another account's Echo (16 Dec 2026, bug hunt A8). Already elevated = nothing to do.
pub fn may_elevate(elevated: bool, held_back: bool) -> bool {
    !elevated && held_back
}

/// 18 Dec 2026: what `auto_elevate` did when a game that runs as administrator was seen in front.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Auto {
    /// a new Echo with admin rights was started; this copy is quitting
    Started,
    /// Windows asked and the answer was no (or it failed) - not asked again for that game process
    Declined,
    /// a standard Windows account: UAC would start another account's Echo, so nothing was tried
    NotAdmin,
    /// nothing to do (a Record runs, already elevated, already leaving, or already declined for this game)
    Idle,
}

/// 18 Dec 2026: the command line of the Echo an automatic restart starts: in the tray (so the game stays in front)
/// and waiting for this copy to quit.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn lift_args(pid: u32) -> String {
    format!("--to-tray --wait-pid {pid}")
}

/// 18 Dec 2026: should a game that runs as administrator make Echo restart itself with admin rights?
/// Only when Echo isn't elevated yet, this Windows account is an administrator UAC holds back, we aren't already
/// leaving, no Record runs (a restart would cut the match in two), and the user hasn't declined that same game process.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn auto_allowed(elevated: bool, held_back: bool, leaving: bool, record: bool, declined_pid: Option<u32>, pid: u32) -> bool {
    !elevated && held_back && !leaving && !record && declined_pid != Some(pid)
}

/// 18 Dec 2026: a game that runs as administrator hides its keys from Echo. Restart Echo with admin rights (Windows
/// asks once); the new copy starts in the tray and waits for this one (--to-tray --wait-pid). This copy then quits.
/// Nothing is saved to settings: the next normal launch runs as usual. A declined prompt is remembered for that game
/// process until Echo restarts, so the watch loop doesn't ask every few seconds.
#[cfg(windows)]
pub fn auto_elevate(game: &str, pid: u32, record: bool) -> Auto {
    use std::sync::atomic::{AtomicBool, Ordering};
    use echo_core::recorder::log_line;
    use echo_core::winutil::{admin_held_back, echo_elevated, run_elevated_shown};
    static LEAVING: AtomicBool = AtomicBool::new(false);
    static DECLINED: std::sync::Mutex<Option<u32>> = std::sync::Mutex::new(None);
    let elevated = echo_elevated();
    let leaving = LEAVING.load(Ordering::Relaxed);
    let declined = *DECLINED.lock().unwrap_or_else(|e| e.into_inner());
    // an open edit would be gone with this copy, and nobody sees a question behind the game
    if elevated || leaving || record || declined == Some(pid) || echo_core::recorder::editor_open() {
        return Auto::Idle;
    }
    if !auto_allowed(elevated, admin_held_back(), leaving, record, declined, pid) {
        return Auto::NotAdmin;
    }
    let exe = std::env::current_exe().unwrap_or_default().to_string_lossy().to_string();
    if run_elevated_shown(&exe, &lift_args(std::process::id())).is_some() {
        LEAVING.store(true, Ordering::Relaxed);
        log_line(&format!("admin: {game} runs as administrator - started Echo again as administrator, this copy quits"));
        let _ = slint::invoke_from_event_loop(crate::rec_core::quit);
        Auto::Started
    } else {
        *DECLINED.lock().unwrap_or_else(|e| e.into_inner()) = Some(pid);
        log_line(&format!("admin: {game} runs as administrator - Windows didn't allow the restart (prompt declined?)"));
        Auto::Declined
    }
}

/// How long the copy with admin rights waits for the old one. It quits by itself, but first it finishes a running save, stops
/// the recorder and sends its numbers: 15 s wasn't always enough (21 Dec 2026, Echo gone after the prompt was allowed) - the
/// new one then found the old one's lock, handed over to it and quit, and a moment later the old one was gone too.
#[cfg_attr(not(windows), allow(dead_code))]
fn keep_waiting(old_runs: bool, secs: u64) -> bool {
    old_runs && secs < 120
}

/// At start: a copy started by "Run as administrator" waits until the old one has quit, so it gets the single-instance
/// lock instead of showing the old window and quitting.
#[cfg(windows)]
pub fn wait_for_old() {
    crate::updrun::wait_for_old(); // started by an update instead
    use echo_core::{recorder::log_line, winutil::pid_alive};
    let args: Vec<String> = std::env::args().collect();
    let Some(pid) = wait_pid(&args) else { return };
    let t = std::time::Instant::now();
    while keep_waiting(pid_alive(pid), t.elapsed().as_secs()) {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    log_line(&format!("admin: this copy waited {:.1} s for the old Echo, still there: {}", t.elapsed().as_secs_f32(), pid_alive(pid)));
}

/// A game that runs as administrator is in front and Echo's keys don't reach it: restart Echo with admin rights when
/// that's switched on (`auto`), else say what helps. The watch loop calls it once per game, and once more after a Record.
#[cfg(windows)]
pub fn game_hides_keys(game: &str, pid: u32, auto: bool, record: bool) {
    use crate::rec_core::toast;
    use echo_core::recorder::log_line;
    match if auto { auto_elevate(game, pid, record) } else { Auto::Idle } {
        Auto::Started => {}
        Auto::Declined => {
            log_line(&format!("hotkey: {game} runs as administrator - the admin restart was declined"));
            toast("Echo still runs normally", &format!("{game} runs as administrator. Turn on Settings > App Settings > Run as administrator."), false);
        }
        Auto::NotAdmin => {
            log_line(&format!("hotkey: {game} runs as administrator - this Windows account can't become administrator"));
            toast("Echo still runs normally", "Run as administrator needs a Windows account that is an administrator.", false);
        }
        Auto::Idle => {
            log_line(&format!("hotkey: {game} runs as administrator - its keys don't reach Echo"));
            toast("Save keys can't reach this game", &format!("{game} runs as administrator. Turn on Settings > App Settings > Run as administrator."), false);
        }
    }
}

/// Whether the task was ever made is kept in this file in Echo's folder: "yes" or "no", nothing = not known yet. Until 24 Dec 2026
/// every start ran `schtasks` to ask, also on all the PCs where "Run as administrator" was never on, and a program that asks about
/// tasks each time it starts looks worse than it is.
#[cfg(windows)]
fn note() -> std::path::PathBuf {
    echo_core::settings::data_dir().join("admin-task.txt")
}
/// ask Windows about the task? Only a clear "no" saves the question
#[cfg_attr(not(windows), allow(dead_code))]
fn must_ask(noted: Option<&str>) -> bool {
    noted.map(str::trim) != Some("no")
}
/// What to note after a try, None = leave it as it is. `there` = Windows' answer, None = it couldn't be asked. "No" only when
/// Windows says so or the task was just removed: somebody who declines the removal is asked again at the next start, as before.
#[cfg_attr(not(windows), allow(dead_code))]
fn to_note(want: bool, ok: bool, there: Option<bool>) -> Option<&'static str> {
    match (want, ok) {
        (true, true) => Some("yes"),
        (true, false) => None,
        (false, true) => Some("no"),
        (false, false) => (there == Some(false)).then_some("no"),
    }
}

/// `schtasks` in a command that never opens a console window: it is a console program, and called from this GUI app
/// (every start and after the automatic restart) Windows showed a cmd window for a moment (19 Dec 2026).
#[cfg(windows)]
fn schtasks(args: &[&str]) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new("schtasks");
    c.args(args).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    c
}

/// After the settings changed: start again with admin rights when asked and not there yet, and keep the task in step
/// with the two switches. Returns true when the Run entry should be off (the task starts Echo).
#[cfg(windows)]
pub fn apply(on: bool, with_windows: bool) -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};
    use echo_core::recorder::log_line;
    use echo_core::winutil::{admin_held_back, echo_elevated, run_elevated, run_elevated_shown};
    static ASKED: AtomicBool = AtomicBool::new(false);
    let exe = std::env::current_exe().unwrap_or_default().to_string_lossy().to_string();
    let admin = echo_elevated();
    if on && !admin {
        // this copy was started for it and still has no admin rights (a standard account): no second try, or it loops
        let again = wait_pid(&std::env::args().collect::<Vec<_>>()).is_some();
        if !ASKED.swap(true, Ordering::Relaxed) {
            let pid = std::process::id();
            if !may_elevate(admin, admin_held_back()) {
                log_line("admin: this Windows account isn't an administrator - Echo stays as it is, the switch goes back off");
                let mut s = echo_core::settings::Settings::load();
                s.run_as_admin = false;
                let _ = s.save();
                ASKED.store(false, Ordering::Relaxed);
                crate::rec_core::toast("Echo still runs normally", "Run as administrator needs a Windows account that is an administrator.", false);
            } else if !again && run_elevated_shown(&exe, &format!("--wait-pid {pid}")).is_some() {
                log_line("admin: started again as administrator - this copy quits");
                let _ = slint::invoke_from_event_loop(crate::rec_core::quit);
            } else {
                log_line("admin: Windows didn't allow it - the switch goes back off");
                let mut s = echo_core::settings::Settings::load();
                s.run_as_admin = false;
                let _ = s.save();
                ASKED.store(false, Ordering::Relaxed);
                crate::rec_core::toast("Echo still runs normally", "Windows didn't give it administrator rights.", false);
            }
        }
        return false;
    }
    let want = on && with_windows;
    static DONE: std::sync::Mutex<Option<bool>> = std::sync::Mutex::new(None);
    let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
    if *done != Some(want) {
        let args = task_args(&exe, want);
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        let run = |a: &[&str]| schtasks(a).status().is_ok_and(|s| s.success());
        let noted = std::fs::read_to_string(note()).ok();
        let mut there = None;
        let ok = if want {
            let whole = crate::admintask::make(TASK, &exe, run);
            if !whole { log_line("admin: Windows didn't take the task's full description - made with its defaults"); }
            whole || run(&a)
        } else if must_ask(noted.as_deref()) {
            there = task_exists();
            // removing an admin task needs admin rights too: then Windows asks
            there == Some(true) && if admin { run(&a) } else { run_elevated("schtasks", &format!("/Delete /TN \"{TASK}\" /F"), true) == Some(0) }
        } else {
            false
        };
        if let Some(t) = to_note(want, ok, there).filter(|t| noted.as_deref() != Some(*t)) {
            let _ = std::fs::write(note(), t);
        }
        if want || ok {
            log_line(&format!("admin: start-with-Windows task {}", if want { if ok { "made" } else { "couldn't be made" } } else { "removed" }));
        }
        if want && !ok {
            // the normal start entry stays (it was taken away, and Echo no longer started with Windows at all). Tried again with the next
            // change of a setting
            return false;
        }
        *done = Some(want);
    }
    want
}

#[cfg(windows)]
fn task_exists() -> Option<bool> {
    schtasks(&["/Query", "/TN", TASK]).status().ok().map(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_as_admin_is_off_for_a_standard_user() {
        assert!(!may_elevate(false, false), "a standard user: another account's Echo");
        assert!(may_elevate(false, true), "an administrator UAC holds back");
        assert!(!may_elevate(true, false), "already elevated");
    }

    #[test]
    fn auto_elevate_only_restarts_when_needed_and_not_declined() {
        assert!(auto_allowed(false, true, false, false, None, 100), "normal case: admin held back, first time");
        assert!(!auto_allowed(true, true, false, false, None, 100), "already elevated");
        assert!(!auto_allowed(false, false, false, false, None, 100), "standard user: another account's Echo");
        assert!(!auto_allowed(false, true, true, false, None, 100), "already leaving");
        assert!(!auto_allowed(false, true, false, true, None, 100), "a Record runs: the match stays in one piece");
        assert!(!auto_allowed(false, true, false, false, Some(100), 100), "the user declined this game");
        assert!(auto_allowed(false, true, false, false, Some(100), 200), "another game asks on its own");
        assert_eq!(lift_args(4242), "--to-tray --wait-pid 4242");
    }

    #[test]
    fn reads_the_old_copy_to_wait_for() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(wait_pid(&a(&["echo.exe", "--wait-pid", "4242"])), Some(4242));
        assert_eq!(wait_pid(&a(&["echo.exe", "--autostart"])), None);
        assert_eq!(restart_args(&[], 42), a(&["--wait-pid", "42"]));
        assert_eq!(restart_args(&a(&["--autostart"]), 42), a(&["--autostart", "--wait-pid", "42"]));
        assert_eq!(restart_args(&a(&["--wait-pid", "7", "--autostart"]), 42), a(&["--autostart", "--wait-pid", "42"]), "an old one isn't passed on");
        assert_eq!(wait_pid(&a(&["echo.exe", "--wait-pid"])), None);
        // a save of a long recording takes more than 15 s: the new one is still waiting then
        assert!(keep_waiting(true, 60) && !keep_waiting(false, 0) && !keep_waiting(true, 120));
    }

    #[test]
    fn windows_is_asked_about_the_task_until_the_answer_is_no() {
        assert!(must_ask(None), "an Echo that never noted it: once");
        assert!(must_ask(Some("yes")) && must_ask(Some("")) && must_ask(Some("n")), "made, or a file that can't be read right");
        assert!(!must_ask(Some("no")) && !must_ask(Some("no\r\n")));
        assert_eq!(to_note(true, true, None), Some("yes"));
        assert_eq!(to_note(true, false, None), None, "it couldn't be made: an older one may still be there");
        assert_eq!(to_note(false, true, Some(true)), Some("no"));
        assert_eq!(to_note(false, false, Some(false)), Some("no"), "never made: the usual PC");
        assert_eq!(to_note(false, false, Some(true)), None, "the removal was declined");
        assert_eq!(to_note(false, false, None), None, "no answer isn't a no");
        // turned on, made, turned off, removed: asked in between, then never again
        let mut noted = to_note(true, true, None);
        assert!(must_ask(noted));
        noted = to_note(false, true, Some(true)).or(noted);
        assert!(!must_ask(noted) && to_note(false, false, None).or(noted) == Some("no"));
    }

    #[test]
    fn the_task_starts_echo_at_sign_in_with_the_highest_rights() {
        let on = task_args(r"C:\Echo\EchoClip.exe", true).join(" ");
        assert!(on.contains(r#""C:\Echo\EchoClip.exe" --autostart"#) && on.contains("ONLOGON") && on.contains("HIGHEST"), "{on}");
        assert_eq!(task_args("x", false), ["/Delete", "/TN", "Echo (administrator)", "/F"]);
    }
}
