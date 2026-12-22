//! Updates that install themselves (Settings > About, on unless switched off): Echo sits in the tray, no game, voice
//! call, Record, save or upload for ten minutes, and the version has been out long enough. Echo then restarts into
//! the tray. Only copies that can replace themselves do it (setup::can_self_update).
//! The replay buffer starts empty after the restart, so while Echo records nobody may use the PC in those ten minutes.
use crate::{AppWindow, Ed, Upd};
use serde_json::json;
use slint::ComponentHandle;
use std::cell::{Cell, RefCell};
use std::time::Duration;

const QUIET_MIN: u32 = 10;
/// a new version waits this long after it came out: a broken one can be taken back before everyone has it. (Counted
/// from when this PC noticed it, the two hours between checks came on top.)
const WAIT_STABLE: u64 = 4 * 3600;
const WAIT_TEST: u64 = 3600;
/// ... but never longer than this in all, when newer ones keep coming
const WAIT_MOST: u64 = 12 * 3600;
const TRIES: u64 = 3;

thread_local! {
    static QUIET: Cell<u32> = const { Cell::new(0) };
    static WHY: Cell<&'static str> = const { Cell::new("") };
    static ASKING: Cell<bool> = const { Cell::new(false) };
    static TIMER: RefCell<Option<slint::Timer>> = const { RefCell::new(None) };
}

fn unix() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn enabled() -> bool {
    crate::lib_fx::ui_get("auto_update").as_bool() != Some(false)
}

/// S.set hook (main.rs): true = it was ours
pub fn set(key: &str, val: &str) -> bool {
    if key != "auto_update" {
        return false;
    }
    crate::lib_fx::ui_set("auto_update", if val == "true" { serde_json::Value::Null } else { json!(false) });
    true
}

/// When the server says the version came out ("2026-12-01T00:03:52Z"), in unix seconds. A date I can't read = now.
fn out_at(date: &str, now: u64) -> u64 {
    chrono::DateTime::parse_from_rfc3339(date).ok().and_then(|t| u64::try_from(t.timestamp()).ok()).map_or(now, |t| t.min(now))
}

/// What is remembered about the waiting update, with `version` as the newest one, out since `out`: (v, out or first seen,
/// waiting since, tries).
fn seen(old: &serde_json::Value, version: &str, out: u64, now: u64) -> serde_json::Value {
    let same = old["v"].as_str() == Some(version);
    let since = old["since"].as_u64().unwrap_or(now).min(now);
    json!({
        "v": version,
        "seen": if same { old["seen"].as_u64().unwrap_or(now).min(out).min(now) } else { out.min(now) },
        "since": since,
        "tries": if same { old["tries"].as_u64().unwrap_or(0) } else { 0 },
    })
}

/// Long enough out, and not tried too often?
fn due(s: &serde_json::Value, now: u64, channel: &str) -> bool {
    let wait = if channel == "stable" { WAIT_STABLE } else { WAIT_TEST };
    let (seen, since) = (s["seen"].as_u64().unwrap_or(now), s["since"].as_u64().unwrap_or(now));
    s["tries"].as_u64().unwrap_or(0) < TRIES && (now.saturating_sub(seen) >= wait || now.saturating_sub(since) >= WAIT_MOST)
}

/// setup::check_updates: a newer version is there (`date` = when it came out)
pub fn found(version: &str, date: &str) {
    let now = unix();
    crate::lib_fx::ui_set("auto_upd", seen(&crate::lib_fx::ui_get("auto_upd"), version, out_at(date, now), now));
}

/// setup::check_updates: nothing newer
pub fn none() {
    if !crate::lib_fx::ui_get("auto_upd").is_null() {
        crate::lib_fx::ui_set("auto_upd", serde_json::Value::Null);
    }
}

/// Was this start the restart of an update that installed itself? (once; rec_core::run then starts in the tray)
pub fn quiet_start() -> bool {
    let at = crate::lib_fx::ui_get("quiet_update");
    if at.is_null() {
        return false;
    }
    crate::lib_fx::ui_set("quiet_update", serde_json::Value::Null);
    at.as_u64().is_some_and(|t| unix().saturating_sub(t) < 15 * 60)
}

pub fn start(app: &AppWindow) {
    if !crate::setup::can_self_update() {
        return;
    }
    // not right at the start: the installer that started this Echo may still be closing
    slint::Timer::single_shot(Duration::from_secs(15 * 60), || crate::lib_net::bg(crate::setup::clear_old_downloads, |_| ()));
    let w = app.as_weak();
    let t = slint::Timer::default();
    t.start(slint::TimerMode::Repeated, Duration::from_secs(60), move || {
        if let Some(a) = w.upgrade() {
            tick(&a);
        }
    });
    TIMER.with(|x| *x.borrow_mut() = Some(t));
}

/// why the update waits, in the log - only when that changes
fn waits(why: &'static str) {
    QUIET.with(|q| q.set(0));
    if WHY.with(|w| w.replace(why)) != why && !why.is_empty() {
        echo_core::recorder::log_line(&format!("update: waits - {why}"));
    }
}

fn tick(a: &AppWindow) {
    let Some(v) = crate::setup::pending_version() else { return waits("") };
    let s = crate::lib_fx::ui_get("auto_upd");
    if !enabled() {
        return waits("switched off");
    }
    if s["tries"].as_u64().unwrap_or(0) >= TRIES {
        return waits("tried three times");
    }
    if s["v"].as_str() != Some(v.as_str()) || !due(&s, unix(), &crate::setup::channel().0) {
        return waits("not out long enough");
    }
    // in the tray only: an open window, the player or an editor with work in it is never closed
    if !crate::tray::exists() || a.window().is_visible() || a.global::<Ed>().get_open() {
        return waits("Echo is open");
    }
    if a.global::<Upd>().get_busy() || crate::notes::working() || !crate::cloud::idle() {
        return waits("Echo is working on something");
    }
    if ASKING.with(|c| c.replace(true)) {
        return;
    }
    let w = a.as_weak();
    // the sound devices and the processes are asked on a worker
    // a minute without keys or mouse is enough each time: ten of these in a row are the ten minutes
    crate::lib_net::bg(|| pc_quiet(60), move |why| {
        ASKING.with(|c| c.set(false));
        let Some(a) = w.upgrade() else { return };
        if let Some(why) = why {
            return waits(why);
        }
        let n = QUIET.with(|q| q.get()) + 1;
        QUIET.with(|q| q.set(n));
        // not at the first minute: every short break would be a line in the log
        if n == QUIET_MIN / 2 {
            WHY.with(|w| w.set(""));
            echo_core::recorder::log_line(&format!("update: everything is quiet, {v} installs itself in {} minutes", QUIET_MIN - n));
        }
        // asked once more just before, in case the version was taken back or replaced meanwhile
        if n + 1 == QUIET_MIN {
            crate::setup::check_updates(&a, false);
        }
        if n >= QUIET_MIN && !a.window().is_visible() {
            QUIET.with(|q| q.set(0));
            install(&a);
        }
    });
}

/// No game, call, Record, save, upload or other job of Echo's - and, while it records, nobody at the PC for `idle_s`
/// seconds. Else what it is.
fn pc_quiet(idle_s: u64) -> Option<&'static str> {
    use echo_core::recorder;
    let Some(rec) = crate::rec_core::rec() else { return Some("no recorder") };
    if rec.session_secs().is_some() {
        return Some("a recording is running");
    }
    if rec.busy() || recorder::upload_running() || crate::perf::jobs_running() {
        return Some("Echo is working on something");
    }
    // the recorder loop writes this every few seconds as long as a game is open, in front or not
    if rec.last_game.lock().is_ok_and(|g| g.as_ref().is_some_and(|g| g.1.elapsed() < Duration::from_secs(60))) || recorder::detect_game().is_some() {
        return Some("a game is open");
    }
    if recorder::discord_call() {
        return Some("a voice call is running");
    }
    #[cfg(windows)]
    let idle = echo_core::winutil::idle_seconds;
    #[cfg(target_os = "linux")]
    let idle = echo_core::linuxutil::idle_seconds;
    #[cfg(not(any(windows, target_os = "linux")))]
    let idle = || 0u64;
    if rec.is_recording() && idle() < idle_s {
        return Some("Echo records and the PC is in use");
    }
    None
}

fn install(a: &AppWindow) {
    let mut s = crate::lib_fx::ui_get("auto_upd");
    let Some(u) = crate::setup::pending() else { return };
    s["tries"] = json!(s["tries"].as_u64().unwrap_or(0) + 1);
    crate::lib_fx::ui_set("auto_upd", s);
    echo_core::recorder::log_line(&format!("update: {} installs itself now (Echo is in the tray, nothing is running)", u.version));
    a.global::<Upd>().set_busy(true);
    let w = a.as_weak();
    crate::lib_net::bg(
        move || {
            let f = crate::setup::fetch(&u)?;
            // a game or a call may have started during the download, or somebody came back
            if let Some(why) = pc_quiet((QUIET_MIN as u64 - 1) * 60) {
                return Err(why.to_string());
            }
            crate::setup::report_on_quit();
            Ok(f)
        },
        move |r: Result<std::path::PathBuf, String>| {
            let Some(a) = w.upgrade() else { return };
            // a line in the log, and the button works again
            let log = |why: &str| {
                echo_core::recorder::log_line(&format!("update: not installed - {why}"));
                a.global::<Upd>().set_busy(false);
            };
            match r {
                Err(e) => {
                    log(&e);
                    // 16 Dec 2026: the offer may be old (taken back, or the file replaced by a newer build with another
                    // signature): the next try works from a fresh answer
                    crate::setup::check_updates(&a, false);
                }
                Ok(_) if a.window().is_visible() => log("the window was opened"),
                // (the installer closes Echo: not in the middle of a save - the next quiet try installs it; bug hunt 2 W4)
                Ok(_) if crate::rec_core::rec().is_some_and(|r| r.saving()) => log("a clip is being saved"),
                Ok(f) => {
                    crate::lib_fx::ui_set("quiet_update", json!(unix()));
                    if !crate::setup::run_update(&f, true) {
                        crate::lib_fx::ui_set("quiet_update", serde_json::Value::Null);
                        return log("the update couldn't start");
                    }
                    // Windows: the installer closes Echo. Its tray icon goes first: the icon of a program that was closed stays
                    // next to the new one until the mouse is over it.
                    crate::tray::stop();
                    // Still here after three minutes = it didn't work; Echo just goes on.
                    let w = a.as_weak();
                    slint::Timer::single_shot(Duration::from_secs(180), move || {
                        crate::lib_fx::ui_set("quiet_update", serde_json::Value::Null);
                        echo_core::recorder::log_line("update: the installer didn't replace Echo");
                        crate::tray::start();
                        if let Some(a) = w.upgrade() {
                            a.global::<Upd>().set_busy(false);
                        }
                    });
                }
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_then_goes() {
        let h = 3600;
        let s = seen(&serde_json::Value::Null, "2.0.31", 1000 * h, 1000 * h);
        assert!(!due(&s, 1000 * h, "stable") && !due(&s, 1003 * h, "stable") && due(&s, 1004 * h, "stable"));
        assert!(due(&s, 1001 * h, "beta"), "testers get it after an hour");
        let again = seen(&s, "2.0.31", 1002 * h, 1002 * h);
        assert_eq!(again["seen"], s["seen"], "the same version keeps its time");
        let newer = seen(&s, "2.0.32", 1003 * h, 1003 * h);
        assert!(!due(&newer, 1006 * h, "stable") && due(&newer, 1007 * h, "stable"), "a newer one waits its own time");
        let last = seen(&seen(&newer, "2.0.33", 1006 * h, 1006 * h), "2.0.34", 1009 * h, 1009 * h);
        assert!(!due(&last, 1011 * h, "stable") && due(&last, 1012 * h, "stable"), "12 hours at most, however many come");
    }

    #[test]
    fn counts_from_the_day_it_came_out() {
        let (h, now) = (3600, 1_800_000_000);
        // noticed two hours after it came out: two more to go; noticed days later: right away
        let s = seen(&serde_json::Value::Null, "2.0.31", now - 2 * h, now);
        assert!(!due(&s, now + h, "stable") && due(&s, now + 2 * h, "stable") && due(&s, now, "dev"));
        assert!(due(&seen(&serde_json::Value::Null, "2.0.31", now - 72 * h, now), now, "stable"));
        // the server's date: read, never later than now, and no date = from now on
        assert_eq!(out_at("2026-12-01T00:03:52Z", now), 1_796_083_432);
        assert_eq!(out_at("2099-01-01T00:00:00Z", now), now);
        assert_eq!((out_at("", now), out_at("soon", now)), (now, now));
    }

    #[test]
    fn three_tries_per_version() {
        let mut s = seen(&serde_json::Value::Null, "2.0.31", 0, 0);
        s["tries"] = json!(3);
        assert!(!due(&s, 100 * 3600, "stable"));
        assert!(due(&seen(&s, "2.0.32", 80 * 3600, 80 * 3600), 110 * 3600, "stable"), "a new version starts over");
    }

    #[test]
    fn a_clock_set_back_waits_again() {
        let s = seen(&json!({"v": "2.0.31", "seen": 9_000_000, "since": 9_000_000}), "2.0.31", 1000, 1000);
        assert!(!due(&s, 1000, "stable") && due(&s, 1000 + WAIT_STABLE, "stable"));
    }
}
