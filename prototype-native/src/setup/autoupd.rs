//! Updates that install themselves (Settings > App Settings, on unless switched off): Echo sits in the tray, no game, voice
//! call, Record, save or upload for ten minutes, and the version has been out long enough. Echo then restarts into
//! the tray. Only copies that can replace themselves do it (setup::can_self_update).
//! The replay buffer starts empty after the restart, so while Echo records nobody may use the PC in those ten minutes.
use crate::{AppWindow, Ed, Upd};
use echo_core::recorder::lastlook;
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
    swap::hook(app);
    slint::Timer::single_shot(Duration::from_secs(20), || crate::lib_net::bg(crate::oldicon::tell, |_| ()));
    if !crate::setup::can_self_update() {
        return;
    }
    // not right at the start: the installer that started this Echo may still be closing
    slint::Timer::single_shot(Duration::from_secs(15 * 60), || crate::lib_net::bg(crate::setup::clear_old_downloads, |_| ()));
    slint::Timer::single_shot(Duration::from_secs(90), || crate::lib_net::bg(crate::updrun::tidy, |_| ()));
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
    // before the quiet minutes are counted, not after them: they started over each time, and each time the server was asked again
    if crate::updrun::no_start(&v) {
        return waits("this version doesn't start here");
    }
    if !crate::updrun::room() {
        return waits("the drive is nearly full");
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
    if recording() {
        return Some("a recording is running");
    }
    if rec.busy() || recorder::upload_running() || crate::perf::jobs_running() {
        return Some("Echo is working on something");
    }
    // the recorder loop writes this every few seconds as long as a game is open, in front or not
    if rec.last_game.lock().is_ok_and(|g| g.as_ref().is_some_and(|g| g.1.elapsed() < Duration::from_secs(60))) || recorder::detect_game().is_some() {
        return Some("a game is open");
    }
    if recorder::callkeep::look() {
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

/// a Record runs, starts, or is being finished (lastlook.rs)
fn recording() -> bool {
    crate::rec_core::rec().is_some_and(lastlook::at_work)
}

/// The last question before Echo ends for an update, and from a yes on no Record starts any more: the questions before that lie some seconds
/// back, and a Record that began meanwhile was cut
fn may_end() -> bool {
    crate::rec_core::rec().is_none_or(|r| lastlook::close(r, crate::crashmark::looping()))
}

/// ... but this Echo goes on
fn goes_on() {
    lastlook::open();
    crate::updback::keep_pause(false);
}

/// Right before an update nobody clicked: a game or a call may have started since, or somebody came back
pub fn not_quiet() -> Option<&'static str> {
    pc_quiet((QUIET_MIN as u64 - 1) * 60)
}

/// Nothing went wrong, it only wasn't the moment (somebody came back, a clip was being saved): that is none of the three tries. After three
/// of those a version was never tried again.
fn no_try() {
    let mut s = crate::lib_fx::ui_get("auto_upd");
    if let Some(n) = s["tries"].as_u64().filter(|n| *n > 0) {
        s["tries"] = json!(n - 1);
        crate::lib_fx::ui_set("auto_upd", s);
    }
}

fn install(a: &AppWindow) {
    let mut s = crate::lib_fx::ui_get("auto_upd");
    let Some(u) = crate::setup::pending() else { return };
    s["tries"] = json!(s["tries"].as_u64().unwrap_or(0) + 1);
    crate::lib_fx::ui_set("auto_upd", s);
    echo_core::recorder::log_line(&format!("update: {} installs itself now (Echo is in the tray, nothing is running)", u.version));
    swap::quietly();
    a.global::<Upd>().set_busy(true);
    if swap::resume(a, &u.version, true) {
        return;
    }
    let (w, version) = (a.as_weak(), u.version.clone());
    crate::lib_net::bg(
        move || {
            let f = crate::setup::fetch(&u)?;
            if let Some(why) = not_quiet() {
                return Ok((f, Some(why)));
            }
            crate::setup::report_on_quit();
            Ok((f, None))
        },
        move |r: Result<(std::path::PathBuf, Option<&'static str>), String>| {
            let Some(a) = w.upgrade() else { return };
            // a line in the log, and the button works again. A click that came meanwhile goes on from here, with the file that is loaded
            let not_now = |why: &str| {
                echo_core::recorder::log_line(&format!("update: not installed - {why}"));
                a.global::<Upd>().set_busy(false);
                no_try();
                if swap::clicked() {
                    crate::setup::install(&a);
                }
            };
            match r {
                Err(e) => {
                    echo_core::recorder::log_line(&format!("update: not installed - {e}"));
                    a.global::<Upd>().set_busy(false);
                    // 16 Dec 2026: the offer may be old (taken back, or the file replaced by a newer build with another
                    // signature): the next try works from a fresh answer
                    if swap::clicked() {
                        crate::setup::install(&a);
                    } else {
                        crate::setup::check_updates(&a, false);
                    }
                }
                Ok((_, Some(why))) => not_now(why),
                Ok(_) if a.window().is_visible() => not_now("the window was opened"),
                Ok(_) if recording() => not_now("a recording is running"),
                // (the installer closes Echo: not in the middle of a save - the next quiet try installs it; bug hunt 2 W4)
                Ok(_) if crate::rec_core::rec().is_some_and(|r| r.saving()) => not_now("a clip is being saved"),
                // Windows: made ready while this Echo goes on, then it restarts into the tray (updrun.rs)
                Ok((f, _)) if swap::go(&a, &f, &version, true) => {}
                Ok((f, _)) => over(&a, &f),
            }
        },
    );
}

/// The way updates always went, by a click: a clip being saved is waited for, then Echo ends and the setup (or the new AppImage) goes on
pub fn install_over(a: &AppWindow, f: &std::path::Path) {
    a.global::<Upd>().set_busy(true);
    a.global::<Upd>().set_btn("Updating…".into());
    let (w, f) = (a.as_weak(), f.to_path_buf());
    crate::savewait::when_saved(move || {
        // a Record that began while the clip was saved
        if let Some(a) = w.upgrade().filter(|_| !may_end()) {
            return swap::once_free(&a, move |a| install_over(a, &f));
        }
        w.upgrade().iter().for_each(back::remember);
        if !crate::setup::run_update(&f, false) {
            goes_on();
            if let Some(a) = w.upgrade() {
                let card = a.global::<Upd>();
                card.set_busy(false);
                card.set_btn("Try again".into());
                crate::toast(&a, crate::updrun::NOT_INSTALLED);
            }
        }
    });
}

/// The old way without a click: the setup closes Echo, writes over it and starts it again in the tray
fn over(a: &AppWindow, f: &std::path::Path) {
    if !may_end() {
        echo_core::recorder::log_line("update: not installed - a recording is running");
        a.global::<Upd>().set_busy(false);
        return no_try();
    }
    back::remember(a);
    crate::lib_fx::ui_set("quiet_update", json!(unix()));
    if !crate::setup::run_update(f, true) {
        crate::lib_fx::ui_set("quiet_update", serde_json::Value::Null);
        goes_on();
        echo_core::recorder::log_line("update: not installed - the update couldn't start");
        return a.global::<Upd>().set_busy(false);
    }
    // Windows: the installer closes Echo. Its tray icon goes first: the icon of a program that was closed stays
    // next to the new one until the mouse is over it.
    crate::tray::stop();
    // Still here after three minutes = it didn't work; Echo just goes on.
    let w = a.as_weak();
    slint::Timer::single_shot(Duration::from_secs(180), move || {
        crate::lib_fx::ui_set("quiet_update", serde_json::Value::Null);
        goes_on();
        echo_core::recorder::log_line("update: the installer didn't replace Echo");
        crate::crashback::staying();
        crate::tray::start();
        if let Some(a) = w.upgrade() {
            a.global::<Upd>().set_busy(false);
        }
    });
}

/// An update on Windows that looks like a restart, by a click or by itself: the card, the questions, and the order of the steps in
/// updrun.rs. (Texts for people are there: this file has only log lines, i18n/extract.py leaves it out.)
pub mod swap {
    use super::*;
    use crate::updrun::{self, No};
    use std::path::{Path, PathBuf};

    /// a new version that lies ready
    #[derive(Clone)]
    struct Ready {
        version: String,
        stage: PathBuf,
        /// where it came from, for the old way
        setup: PathBuf,
    }

    thread_local! {
        /// It stays when "Leave editor?" was answered with Cancel, or somebody came back to the PC
        static READY: RefCell<Option<Ready>> = const { RefCell::new(None) };
        /// an update nobody clicked is at work / somebody clicked meanwhile
        static QUIETLY: Cell<bool> = const { Cell::new(false) };
        static CLICKED: Cell<bool> = const { Cell::new(false) };
        static LATER: RefCell<Option<slint::Timer>> = const { RefCell::new(None) };
    }

    /// Update was clicked while Echo is busy with one: when that is the quiet one, it goes on as a clicked one
    pub fn click(a: &AppWindow) {
        if QUIETLY.with(|q| q.get()) {
            CLICKED.with(|c| c.set(true));
            a.global::<Upd>().set_btn("Updating…".into());
        }
    }

    /// was there one? (once)
    pub fn clicked() -> bool {
        QUIETLY.with(|q| q.set(false));
        CLICKED.with(|c| c.replace(false))
    }

    /// an update starts now, with a click or without one
    fn begins(quiet: bool) {
        QUIETLY.with(|q| q.set(quiet));
        CLICKED.with(|c| c.set(false));
    }

    /// `install` above: nobody clicked
    pub fn quietly() {
        begins(true);
    }

    /// The downloaded setup, if it may go this way (else false, and the caller starts it as always). Everything after that is done
    /// here, the card's button too. `quiet` = nobody clicked.
    pub fn go(a: &AppWindow, setup: &Path, version: &str, quiet: bool) -> bool {
        let Some(stage) = updrun::way(setup, version) else {
            if !updrun::no_start(version) {
                return false;
            }
            // the old way would bring it all the same, over the Echo that works
            failed(a, version, quiet, &No::DoesNotStart("it was tried before".into())); // English for everybody
            return true;
        };
        if !quiet {
            begins(false);
        }
        a.global::<Upd>().set_busy(true);
        let id = (!quiet).then(|| {
            a.global::<Upd>().set_btn("Updating…".into());
            let id = crate::prog_box(&updrun::installing(version));
            crate::prog_set(id, None, Some(updrun::STAYS_OPEN), Some(-1.0));
            id
        });
        updrun::note(version, None, true);
        let ready = Ready { version: version.to_string(), stage, setup: setup.to_path_buf() };
        let (w, new) = (a.as_weak(), ready.clone());
        crate::lib_net::bg(
            // without a click nobody may have started a game or a call meanwhile, or come back
            move || (updrun::make_ready(&new.setup, &new.stage), quiet.then(not_quiet).flatten()),
            move |(r, busy)| {
                if let Some(id) = id {
                    crate::prog_done(id, 400);
                }
                let Some(a) = w.upgrade() else { return };
                let quiet = quiet && !CLICKED.with(|c| c.get());
                match r {
                    Ok(()) => {
                        // it may lie there for hours now
                        updrun::note(&ready.version, Some(&No::NotNow("")), false);
                        let version = ready.version.clone();
                        READY.with(|x| *x.borrow_mut() = Some(ready));
                        match busy.filter(|_| quiet) {
                            Some(why) => failed(&a, &version, true, &No::NotNow(why)),
                            None => finish(&a, quiet),
                        }
                    }
                    Err(no) => fall_back(&a, ready, quiet, no),
                }
            },
        );
        true
    }

    /// This version lies ready already: no second download. Not when the server switched this way off since: then it's loaded again and
    /// goes the other one.
    pub fn resume(a: &AppWindow, version: &str, quiet: bool) -> bool {
        let fits = |r: &Ready| r.version == version && !updrun::off() && crate::updswap::whole(&r.stage).is_ok();
        let there = READY.with(|x| x.borrow().as_ref().is_some_and(fits));
        if there {
            finish(a, quiet);
        } else if let Some(old) = READY.with(|x| x.borrow_mut().take()) {
            crate::lib_net::bg(move || std::fs::remove_dir_all(old.stage), |_| ());
        }
        there
    }

    /// Everything lies ready. Asked again about edits when there are new ones (a clip may have been opened meanwhile), and what runs is
    /// waited for.
    fn finish(a: &AppWindow, quiet: bool) {
        if quiet {
            let why = if a.window().is_visible() {
                "the window was opened"
            } else if recording() {
                "a recording is running"
            } else if crate::rec_core::rec().is_some_and(|r| r.saving()) {
                "a clip is being saved"
            } else {
                return exchange(a, true);
            };
            let Some(version) = READY.with(|x| x.borrow().as_ref().map(|r| r.version.clone())) else { return };
            // the files stay where they are: the next quiet moment or a click only has to exchange them
            return failed(a, &version, true, &No::NotNow(why));
        }
        once_free(a, |a| exchange(a, false));
    }

    /// Echo ends for a clicked update as soon as it may: first the question about edits, then what runs is waited for. The button works until
    /// the answer: after Cancel nothing else would free it.
    pub fn once_free(a: &AppWindow, then: impl FnOnce(&AppWindow) + 'static) {
        let card = a.global::<Upd>();
        card.set_busy(false);
        card.set_btn(crate::setup::install_label().into());
        leave_once(a, |a| when_free(a, then));
    }

    thread_local! {
        /// the edits "Leave editor?" got a yes for
        static LEFT: RefCell<Option<(PathBuf, usize)>> = const { RefCell::new(None) };
    }

    /// nothing to ask about: no edits, or the ones that were asked about
    fn asked() -> bool {
        let now = crate::edui::edits();
        now.is_none() || LEFT.with(|l| *l.borrow() == now)
    }

    /// "Leave editor?" once for the same edits: asked at the click, it came again when everything was ready
    pub fn leave_once(a: &AppWindow, then: impl FnOnce(&AppWindow) + 'static) {
        if asked() {
            return then(a);
        }
        let now = crate::edui::edits();
        crate::lib_set::leave_first(a, crate::rec_core::show_window, move |a| {
            LEFT.with(|l| *l.borrow_mut() = now);
            then(a)
        });
    }

    /// Echo stayed usable for the minute or two since the click. A Record that runs is never cut, however long it takes; an upload, an
    /// export and the like get two minutes, a clip being saved its 30 seconds. Edits made meanwhile are asked about.
    fn when_free(a: &AppWindow, then: impl FnOnce(&AppWindow) + 'static) {
        a.global::<Upd>().set_busy(true);
        a.global::<Upd>().set_btn("Updating…".into());
        let at_work = || crate::notes::working() || !crate::cloud::idle() || echo_core::recorder::upload_running() || crate::perf::jobs_running();
        // an Echo that dies in its first minute, again and again, may not live to the end of a wait: this update is its way out
        let most = if crate::crashmark::looping() { 0u32 } else { 120 };
        let recording = || if crate::crashmark::looping() { crate::rec_core::rec().is_some_and(|r| r.session_secs().is_some()) } else { recording() };
        let (w, then, left, told) = (a.as_weak(), Cell::new(Some(then)), Cell::new(most), Cell::new(false));
        let look = move || {
            let Some(a) = w.upgrade() else { return true };
            if recording() {
                if !told.replace(true) {
                    echo_core::recorder::log_line("update: a recording runs - the update waits for it");
                    crate::toast(&a, updrun::AFTER_RECORD);
                }
                return false;
            }
            if at_work() && left.get() > 0 {
                left.set(left.get() - 1);
                return false;
            }
            if let Some(then) = then.take() {
                if !asked() {
                    once_free(&a, then);
                    return true;
                }
                let w = a.as_weak();
                crate::savewait::when_saved(move || {
                    // not from inside this timer: a wait that starts anew has one of its own, and this one would stop it
                    slint::Timer::single_shot(Duration::ZERO, move || {
                        if let Some(a) = w.upgrade() {
                            then(&a)
                        }
                    });
                });
            }
            true
        };
        if look() {
            return;
        }
        let t = slint::Timer::default();
        t.start(slint::TimerMode::Repeated, Duration::from_secs(1), move || {
            if look() {
                LATER.with(|l| l.borrow().iter().for_each(|t| t.stop()));
            }
        });
        LATER.with(|l| *l.borrow_mut() = Some(t));
    }

    fn exchange(a: &AppWindow, quiet: bool) {
        let Some(ready) = READY.with(|x| x.borrow_mut().take()) else {
            return a.global::<Upd>().set_busy(false);
        };
        updrun::note(&ready.version, None, true);
        // it stands there until the new Echo opens
        let id = (!quiet).then(|| {
            let id = crate::prog_box(&updrun::installing(&ready.version));
            crate::prog_set(id, None, Some(updrun::STAYS_OPEN), Some(-1.0));
            id
        });
        let (w, stage) = (a.as_weak(), ready.stage.clone());
        crate::lib_net::bg(
            move || {
                let _turn = updrun::files_turn();
                let busy = || {
                    crate::savewait::wait_for_saves("update: a clip is being saved - the update waits for it");
                    (!may_end()).then_some("a recording started")
                };
                updrun::exchange(&stage).map_err(No::Broken).and_then(|files| updrun::start_new(files, &stage, busy))
            },
            move |r| match r {
                // Echo recorded on and took clips until here: one that is being saved is waited for
                Ok(new) => {
                    updrun::note(&ready.version, None, false);
                    crate::crashback::leaving(); // the new Echo waits already: a crash until then needs no second one
                    crate::savewait::when_saved(move || leave(&w, new));
                }
                Err(no) => {
                    if let Some(id) = id {
                        crate::prog_done(id, 0);
                    }
                    // the setup would close Echo and find the same file held: it's for the next try
                    updrun::note(&ready.version, Some(&no), false);
                    let Some(a) = w.upgrade() else { return };
                    let quiet = quiet && !CLICKED.with(|c| c.get());
                    if let No::NotNow(why) = no {
                        // the files lie ready as before: the next quiet moment takes them, a clicked update the end of the recording
                        READY.with(|x| *x.borrow_mut() = Some(ready.clone()));
                        if !quiet {
                            echo_core::recorder::log_line(&format!("update: {why} - this Echo goes on until it's over"));
                            return once_free(&a, |a| exchange(a, false));
                        }
                    }
                    failed(&a, &ready.version, quiet, &no);
                }
            },
        );
    }

    /// The new Echo is there and only waits for this one to end: where it goes on is written down in this moment
    fn leave(w: &slint::Weak<AppWindow>, new: std::process::Child) {
        if let Some(a) = w.upgrade() {
            // in the tray it stays there (quiet_start)
            let tray = !a.window().is_visible() && crate::tray::exists();
            crate::lib_fx::ui_set("quiet_update", if tray { json!(unix()) } else { serde_json::Value::Null });
            back::remember(&a);
        }
        crate::crashmark::start_done(); // the update ends this start on purpose
        updrun::leave(new)
    }

    /// Making it ready didn't work here: straight on with the old way and the setup that is on the drive, in the same click. Only when the version itself
    /// is to blame this Echo stays as it is.
    fn fall_back(a: &AppWindow, ready: Ready, quiet: bool, no: No) {
        updrun::note(&ready.version, Some(&no), false);
        let No::Broken(why) = &no else { return failed(a, &ready.version, quiet, &no) };
        echo_core::recorder::log_line(&format!("update: {why} - the setup does it the way it always did"));
        if !updrun::room() {
            return failed(a, &ready.version, quiet, &No::NotNow("the drive is nearly full"));
        }
        if !quiet {
            begins(false);
            return once_free(a, move |a| install_over(a, &ready.setup));
        }
        // nobody may have come back while this was tried
        let w = a.as_weak();
        crate::lib_net::bg(not_quiet, move |busy| {
            let Some(a) = w.upgrade() else { return };
            let busy = busy.or_else(|| a.window().is_visible().then_some("the window was opened")).or_else(|| recording().then_some("a recording is running"));
            match busy.or_else(|| crate::rec_core::rec().is_some_and(|r| r.saving()).then_some("a clip is being saved")) {
                Some(why) => failed(&a, &ready.version, true, &No::NotNow(why)),
                None => over(&a, &ready.setup),
            }
        });
    }

    /// This Echo goes on as if nothing had been. A click that came during a quiet update starts its own.
    fn failed(a: &AppWindow, version: &str, quiet: bool, no: &No) {
        let (why, text) = no.says();
        echo_core::recorder::log_line(&format!("update: {version} not installed, this Echo goes on - {why}"));
        let card = a.global::<Upd>();
        card.set_busy(false);
        let click = clicked();
        if quiet && matches!(no, No::NotNow(_)) {
            no_try();
            if click {
                return crate::setup::install(a);
            }
        }
        if !quiet || click {
            card.set_btn("Try again".into());
            // (only a full drive has no text of its own for a click)
            crate::toast(a, if text.is_empty() { updrun::NO_ROOM } else { text });
        }
    }

    /// Test hook for ci/test-update.ps1: ECHO_UPDATE_CLICK="2 audio" opens Settings > Audio and clicks Update as soon as one is offered,
    /// in this Echo and in the next one it becomes.
    pub fn hook(app: &AppWindow) {
        let Ok(v) = std::env::var("ECHO_UPDATE_CLICK") else { return };
        let Some((n, page)) = v.split_once(' ').and_then(|(n, p)| Some((n.parse::<u32>().ok()?, p.to_string()))).filter(|x| x.0 > 0) else { return };
        let w = app.as_weak();
        let t: &'static slint::Timer = Box::leak(Box::new(slint::Timer::default()));
        t.start(slint::TimerMode::Repeated, Duration::from_secs(3), move || {
            let Some(a) = w.upgrade() else { return };
            if crate::setup::pending().is_none() || a.global::<Upd>().get_busy() {
                return;
            }
            t.stop();
            std::env::set_var("ECHO_UPDATE_CLICK", format!("{} {page}", n - 1));
            crate::focus::go(&a, crate::navstep::Place::Settings(page.clone()));
            // the page is open a moment later
            let w = a.as_weak();
            slint::Timer::single_shot(Duration::from_secs(1), move || w.upgrade().iter().for_each(crate::setup::install));
        });
    }
}

/// After an update Echo is where it was (updback.rs): what the window has to do for it
pub mod back {
    use crate::navstep::Place;
    use crate::updback::{community, now, read, write, Back, Win, KEY};
    use crate::{AppWindow, Co, Su};
    use slint::winit_030::WinitWindowAccessor;
    use slint::ComponentHandle;
    use std::cell::Cell;
    use std::time::Duration;

    thread_local! {
        /// Echo was minimised and its window hasn't opened yet (`open_small`)
        static SMALL: Cell<Option<Win>> = const { Cell::new(None) };
        static PAGE: slint::Timer = slint::Timer::default();
        static WINDOW: slint::Timer = slint::Timer::default();
    }

    /// right before the old Echo ends for an update
    pub fn remember(a: &AppWindow) {
        let w = a.window();
        let window = w.is_visible().then(|| {
            // in the taskbar Windows says 160x28 far off the screen: that is no place to come back to
            if crate::uiscale::minimized(w) {
                return crate::uiscale::small::get(w);
            }
            let (p, s) = (w.position(), w.size());
            // a clip over the whole screen: the window comes back maximized
            Win { x: p.x, y: p.y, w: s.width, h: s.height, max: w.is_maximized() || w.is_fullscreen(), min: false }
        });
        crate::lib_fx::ui_set(KEY, write(&Back { at: now(), page: crate::focus::here(), window }));
        crate::updback::keep_pause(crate::rec_core::paused_by_hand());
    }

    /// rec_core::run, before the window shows: brings the page back, and the window. True = the window's place is taken care of here.
    pub fn after(a: &AppWindow, hidden: bool) -> bool {
        let v = crate::lib_fx::ui_get(KEY);
        if v.is_null() {
            return false;
        }
        crate::lib_fx::ui_set(KEY, serde_json::Value::Null);
        let Some(b) = read(&v, now()) else { return false };
        // a Community page loads what is on it, and a clip starts to play: not where nobody sees it
        if b.page != Place::Home && !(hidden && matches!(b.page, Place::Page(_))) {
            page(a, b.page.clone());
        }
        let win = b.window.filter(|_| !hidden);
        SMALL.with(|s| s.set(win.filter(|w| w.min)));
        window(a, win, b.at, if hidden { "the tray" } else if win.is_some_and(|w| w.min) { "the taskbar" } else { "its window" });
        win.is_some()
    }

    /// rec_core::run instead of `show()`: a minimised window goes into the taskbar before it is on the screen for the first time. Opened first
    /// and minimised then, it stood over a game for a moment. (Not with winit's `with_active(false)`: that one is asked for when the
    /// window is made, before Echo knows this, and it opens a minimised window again with every later change.) False = open it as always.
    pub fn open_small(a: &AppWindow) -> bool {
        let Some(to) = SMALL.with(|s| s.take()).filter(|_| cfg!(windows)) else { return false };
        let (w, tries) = (a.as_weak(), Cell::new(0u32));
        let t: &'static slint::Timer = Box::leak(Box::new(slint::Timer::default()));
        // Slint makes the window as soon as the event loop runs
        t.start(slint::TimerMode::Repeated, Duration::from_millis(5), move || {
            let Some(a) = w.upgrade() else { return t.stop() };
            tries.set(tries.get() + 1);
            let made = crate::uiscale::small::made(a.window());
            if !made && tries.get() < 400 {
                return;
            }
            t.stop();
            if made {
                crate::uiscale::small::put(a.window(), to);
            }
            let _ = a.show();
        });
        true
    }

    /// A folder is there once the library was read, Community once it's on: tried for five seconds, unless somebody went elsewhere
    fn page(a: &AppWindow, to: Place) {
        let (w, tries) = (a.as_weak(), Cell::new(0u32));
        PAGE.with(|t| {
            t.start(slint::TimerMode::Repeated, Duration::from_millis(100), move || {
                let Some(a) = w.upgrade() else { return };
                tries.set(tries.get() + 1);
                let open = crate::focus::here() == Place::Home && !a.global::<Su>().get_open();
                if open && !crate::focus::there(&a, &to) && tries.get() < 50 {
                    return;
                }
                PAGE.with(|t| t.stop());
                if !open || !crate::focus::there(&a, &to) {
                    return;
                }
                // a folder's or a clip's name stays out of the log
                echo_core::recorder::log_line(&format!("update: back on {}", if let Place::Settings(s) = &to { format!("settings {s}") } else { to.parts().0.to_string() }));
                match &to {
                    // this Echo hasn't had a Community page open yet, so `go` finds none to go back to
                    Place::Page(p) => {
                        if let Some((what, arg)) = community(p) {
                            a.global::<Co>().invoke_act(what.into(), arg.into());
                        }
                    }
                    _ => crate::focus::go(&a, to.clone()),
                }
            });
        });
    }

    /// The window once it's really on the screen: placed before that, Windows put it somewhere else (as rec_core's open_maximized).
    /// First the place, then the size: on another screen Echo has another size of its own (uiscale.rs), and that is worked out anew with
    /// the window's size. Set too early, the window grew or shrank a bit with every update.
    fn window(a: &AppWindow, win: Option<Win>, gone: u64, how: &'static str) {
        let (w, tries, placed) = (a.as_weak(), Cell::new(0u32), Cell::new(None::<u32>));
        WINDOW.with(|t| {
            t.start(slint::TimerMode::Repeated, Duration::from_millis(20), move || {
                let Some(a) = w.upgrade() else { return };
                let n = tries.get() + 1;
                tries.set(n);
                if let Some(to) = win {
                    let shown = a.window().with_winit_window(|w| w.is_visible() != Some(false)).unwrap_or(false) && a.window().size().width > 0;
                    if !shown && n < 150 {
                        return;
                    }
                    if shown && placed.get().is_none() {
                        place(a.window(), to);
                        placed.set(Some(n));
                    }
                    if shown && !to.max && !to.min {
                        // two seconds at most: Wayland says late which screen it is
                        if !crate::uiscale::settled(a.window()) && placed.get().is_some_and(|p| n < p + 100) {
                            return;
                        }
                        a.window().set_size(slint::PhysicalSize::new(to.w, to.h));
                        place(a.window(), to);
                    }
                }
                WINDOW.with(|t| t.stop());
                // what Windows says, not what was asked for
                let open = cfg!(windows) && win.is_some_and(|w| w.min) && !crate::uiscale::small::is(a.window());
                let how = if open { "its window, although it was minimised," } else { how };
                echo_core::recorder::log_line(&format!("update: Echo is back in {how} after {:.1} s", now().saturating_sub(gone) as f64 / 1000.0));
            });
        });
    }

    fn place(w: &slint::Window, to: Win) {
        if to.min {
            crate::uiscale::small::put(w, to);
        } else if to.max {
            // only so it fills the same screen; un-maximized it has the size every start gives it
            w.set_position(slint::PhysicalPosition::new(to.x + 60, to.y + 60));
            w.set_maximized(true);
        } else {
            w.set_position(slint::PhysicalPosition::new(to.x, to.y));
        }
    }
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
