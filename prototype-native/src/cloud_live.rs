//! 10 Nov 2026: the cloud things that run by themselves, ported from
//! Echo's ui/index.html:
//! - the player while a cloud-only clip streams in: "Loading from the cloud…" / "Starting the stream…" /
//!   "<size> clip · buffering" with a bar; a broken stream or no picture after 15 s = "Couldn't stream this clip -
//!   downloading it instead", the download's progress inside the video, then the local copy plays (cloudLoading)
//! - background uploads (auto uploads, favourites, Save in the cloud): the card's bar + "☁ Uploading 40%", one box
//!   at the bottom with ETA + Cancel, the player's "☁ Uploading 40% · 1 min left", the cloud badge when done
//!   (Echo's cloud_up_progress poll)
//! - "Echo Cloud is almost full" / "Echo Cloud is full" popups with Echo's timing rules (ecFullCheck) and the
//!   once-a-day "over your plan" reminder (a data-loss warning)
//! - the sidebar's extra health lines: GPU busy, cloud busy %, cloud usage (drawHealth)
use crate::cloud::{cloud_only, rel_of};
use crate::{AppWindow, Lib, Play};
use echo_core::recorder::{uphold, Recorder, UP_PROGRESS};
use slint::ComponentHandle;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

fn lib() -> Option<Rc<crate::library::LibModel>> {
    crate::LIB.with(|l| l.borrow().clone())
}

/// "30 s" / "2 min" (Echo's ETA text)
fn left_text(secs: f64) -> String {
    if secs < 60.0 {
        format!("{} s", secs.round() as u64)
    } else {
        format!("{} min", (secs / 60.0).round() as u64)
    }
}

/// a cloud-only clip opening in the player
struct Stream {
    idx: usize,
    t0: Instant,
    /// the streaming address mpv was given (cloud::play_path) - mpv's "path" tells when THIS clip is loaded
    url: String,
    seen: bool,
    done: bool,
    fallback: bool,
    /// the buffering bar so far: it never goes back (mpv's cache end moves back a little when it drops old data)
    best: f32,
}

#[derive(Default)]
struct UpState {
    last: String,
    t0: Option<Instant>,
    idle_at: Option<Instant>,
    boxid: Option<i32>,
    idx: Option<usize>,
    /// UpProgress.stage last seen: a new step restarts the "(N s)" count and the time-left guess
    stage: String,
    /// where the copy made first left the bar (recorder::up_line)
    from: f64,
}

thread_local! {
    /// main.rs's play(row): opens the player on a view row
    static PLAY: RefCell<Option<Rc<dyn Fn(i32)>>> = const { RefCell::new(None) };
    /// the clip open in the player (from main.rs's tick)
    static OPEN: Cell<Option<usize>> = const { Cell::new(None) };
    static PS: RefCell<Option<Stream>> = const { RefCell::new(None) };
    static UP: RefCell<UpState> = RefCell::new(UpState::default());
    /// (frames, late) at the last sidebar draw (GPU busy line)
    static FRAMES: Cell<Option<(u64, u64)>> = const { Cell::new(None) };
    static TIMERS: RefCell<Vec<slint::Timer>> = const { RefCell::new(vec![]) };
}

/// main.rs hands over its play(row) once
pub fn set_play(f: Rc<dyn Fn(i32)>) {
    PLAY.with(|p| *p.borrow_mut() = Some(f));
}

/// 29 Nov 2026: the Storage window's small player - this clip in the player (its library row when it has one)
pub fn play_idx(idx: usize) {
    let Some(l) = lib() else { return };
    let row = l.view_row_of(idx).unwrap_or(crate::library::STORE_BASE + idx);
    if let Some(f) = PLAY.with(|p| p.borrow().clone()) {
        f(row as i32);
    }
}

/// the clip open in the player right now (None = closed)
pub fn open_clip() -> Option<usize> {
    OPEN.with(|o| o.get())
}

/// open the player on this clip again (its file is on this PC now): its row in the library view, else on Home
fn replay(idx: usize) {
    let Some(l) = lib() else { return };
    let row = l.view_row_of(idx).or_else(|| (0..16).map(|k| crate::library::HOME_BASE + k).find(|&r| l.index_at(r) == Some(idx)));
    if let (Some(row), Some(f)) = (row, PLAY.with(|p| p.borrow().clone())) {
        f(row as i32);
    }
}

fn overlay(pl: &Play, title: &str, sub: &str, pct: f32) {
    pl.set_cl_title(title.into());
    pl.set_cl_sub(sub.into());
    pl.set_cl_pct(pct);
    if !pl.get_cl_on() {
        pl.set_cl_on(true);
    }
}

fn overlay_off(pl: &Play) {
    if pl.get_cl_on() {
        pl.set_cl_on(false);
    }
}

// ---------- the player and cloud-only clips ----------
/// The buttons that need a cloud-only clip's file, so it's downloaded first. Share isn't one: the link is made from the copy in
/// the cloud. It was until 22 Dec 2026, and pressing it on a long clip that was playing fetched all of it, over the picture, and
/// then opened the menu in the middle of the window.
pub fn fetches(what: &str) -> bool {
    what.starts_with("copy") || matches!(what, "folder" | "edit" | "cap" | "frame" | "thumb" | "audio" | "wav" | "gif" | "trim")
}

/// 4x a second from main.rs (after mpv's events are read): the cloud overlay, the stream fallback, the read-only title
pub fn player_tick(a: &AppWindow, m: Option<&crate::mpv::Mpv>, open: Option<usize>) {
    OPEN.with(|o| o.set(open));
    let pl = a.global::<Play>();
    let (Some(idx), Some(l)) = (open, lib()) else {
        overlay_off(&pl);
        PS.with(|s| *s.borrow_mut() = None);
        return;
    };
    if idx >= l.len() {
        overlay_off(&pl);
        return;
    }
    let c = l.clip(idx);
    let only = cloud_only(&c);
    if pl.get_cloud_only() != only {
        pl.set_cloud_only(only); // Echo: the side panel's Title is read-only for cloud clips
    }
    // a download of this clip is running (the fallback, or an action that needs the file): its progress in the video
    // - not over a stream that is playing, the box at the bottom shows it too
    let playing = PS.with(|s| s.borrow().as_ref().is_some_and(|x| x.idx == idx && x.done && !x.fallback));
    if playing {
        overlay_off(&pl);
    } else if let Some((f, txt)) = crate::cloud::DL_SHOWN.with(|d| d.borrow().get(&rel_of(&c).to_lowercase()).cloned()) {
        overlay(&pl, "Downloading from the cloud…", &txt, f);
        return;
    }
    if !only {
        overlay_off(&pl);
        PS.with(|s| *s.borrow_mut() = None);
        return;
    }
    crate::cloud::keep_stream_alive(); // Echo's 2-minute ensureBase while it's open
    let fresh = PS.with(|s| s.borrow().as_ref().is_none_or(|x| x.idx != idx));
    if fresh {
        // the stream address is worked out on a worker (rclone start-up) - until then this box
        let w = a.as_weak();
        if !crate::cloud::play_ready(&c.path, move || if let Some(a) = w.upgrade() { a.window().request_redraw() }) {
            overlay(&pl, "Loading from the cloud…", "Starting the stream…", -1.0);
            return;
        }
        let url = crate::cloud::play_path(&c.path).to_string_lossy().to_string();
        PS.with(|s| *s.borrow_mut() = Some(Stream { idx, t0: Instant::now(), url, seen: false, done: false, fallback: false, best: 0.0 }));
    }
    let (done, fallback) = PS.with(|s| s.borrow().as_ref().map(|x| (x.done, x.fallback)).unwrap_or((true, true)));
    if done || fallback {
        overlay_off(&pl);
        return;
    }
    let Some(m) = m else {
        overlay(&pl, "Loading from the cloud…", "Starting the stream…", -1.0);
        return;
    };
    // is mpv on THIS clip yet? (right after opening, its state still describes the previous clip)
    let (seen, elapsed) = PS.with(|s| {
        let mut s = s.borrow_mut();
        let x = s.as_mut().unwrap();
        if !x.seen && m.val("path").is_some_and(|p| p == x.url) {
            x.seen = true;
        }
        (x.seen, x.t0.elapsed())
    });
    // (a stream that fails at once may never show its path: after 1 s an error is this clip's - each load resets it)
    let failed = (seen || elapsed > Duration::from_secs(1)) && m.take_failed();
    let played = seen && m.has_played();
    if played && !failed && m.val("paused-for-cache").as_deref() != Some("yes") {
        PS.with(|s| s.borrow_mut().as_mut().map(|x| x.done = true));
        overlay_off(&pl);
        return;
    }
    // the stream broke, or no picture 15 s after the address was ready (the server already answers by then - Echo
    // waits for that - but the first look-up searches every connected cloud): download the clip instead and play
    // the local copy
    if failed || (!played && elapsed > Duration::from_secs(15)) {
        PS.with(|s| s.borrow_mut().as_mut().map(|x| x.fallback = true));
        m.command(&["stop"]);
        overlay(&pl, "Downloading from the cloud…", "Starting…", 0.0);
        crate::toast(a, "Couldn't stream this clip - downloading it instead");
        // later, not inside main.rs's tick (it holds the player)
        let w = a.as_weak();
        slint::Timer::single_shot(Duration::from_millis(1), move || {
            let Some(a) = w.upgrade() else { return };
            crate::cloud::ensure_local(&a, idx, |a, i| {
                // still this clip in the player: play the downloaded copy (closed meanwhile: just keep the download)
                if a.get_player_open() && open_clip() == Some(i) {
                    replay(i);
                }
            });
        });
        return;
    }
    let dur = m.val_f64("duration").filter(|d| *d > 0.0);
    match dur.filter(|_| seen) {
        Some(d) => {
            let pos = m.val_f64("time-pos").unwrap_or(0.0);
            let end = m.val_f64("demuxer-cache-time").unwrap_or(pos);
            let need = d.min(pos + 3.0).max(0.1);
            let f = PS.with(|s| s.borrow_mut().as_mut().map_or(0.0, |x| {
                x.best = x.best.max((end / need).clamp(0.0, 1.0) as f32);
                x.best
            }));
            overlay(&pl, "Loading from the cloud…", &format!("{} clip · buffering", crate::library::fmt_size(c.size)), f);
        }
        None => overlay(&pl, "Loading from the cloud…", "Starting the stream…", -1.0),
    }
}

// ---------- background upload progress ----------
/// 10 Nov 2026: what happens before the upload itself (UpProgress.stage), for the boxes.
/// `dest` = the cloud ("Google Drive"). None = no such step (uploading / getting ready).
pub fn stage_text(stage: &str, dest: &str) -> Option<String> {
    match stage {
        "h264" | "convert" => Some("Converting AV1 to H.264".into()),
        "smaller" => Some("Making a smaller copy for Echo Cloud".into()),
        "fetch" => Some(format!("Downloading from {} to make a share copy", if dest.is_empty() { "the cloud" } else { dest })),
        _ => None,
    }
}

/// stage_text() for small places (card, player, sidebar)
fn stage_short(stage: &str) -> &'static str {
    match stage {
        "fetch" => "Downloading",
        "smaller" => "Making copy",
        _ => "Converting",
    }
}

/// How far a clip's bar is. A link's box has the last word: it knows the steps that come after the upload, and links that need a copy of
/// their own go through others than a plain upload
fn shown(whole: f64, linking: bool, link_at: Option<f64>) -> f64 {
    if linking { link_at.unwrap_or(whole * echo_core::recorder::LINK_UP) } else { whole }
}

fn up_tick(a: &AppWindow) {
    if !a.window().is_visible() || !crate::cloud::on() {
        return; // in the tray: nothing to draw
    }
    let idle_wait = UP.with(|u| {
        let u = u.borrow();
        u.last.is_empty() && u.idle_at.is_some_and(|t| t.elapsed() < Duration::from_secs(2))
    });
    if idle_wait {
        return; // nothing uploading: ask every 2 s instead of twice a second
    }
    let p = UP_PROGRESS.lock().map(|p| p.clone()).unwrap_or_default();
    let (finished_one, t0) = UP.with(|u| {
        let mut u = u.borrow_mut();
        if p.rel.is_empty() {
            u.idle_at = Some(Instant::now());
        }
        let mut fin = false;
        if p.rel != u.last {
            fin = !u.last.is_empty();
            u.last = p.rel.clone();
            u.t0 = Some(Instant::now());
            u.idx = None;
            u.from = 0.0;
        }
        if p.stage != u.stage {
            u.stage = p.stage.clone();
            u.t0 = Some(Instant::now());
        }
        (fin, u.t0.unwrap_or_else(Instant::now))
    });
    // a clip finished (or the next one started): refresh, so it gets its cloud badge
    if finished_one {
        if let Some(l) = lib() {
            l.sync_disk(&l.root());
            l.refresh();
            crate::home_fill(a, &l);
        }
        crate::UI_SYNC.with(|f| {
            if let Some(f) = f.borrow().as_ref() {
                f(true)
            }
        });
    }
    let lb = a.global::<Lib>();
    let pl = a.global::<Play>();
    if p.rel.is_empty() {
        if let Some(id) = UP.with(|u| u.borrow_mut().boxid.take()) {
            crate::prog_set(id, None, None, Some(100.0));
            crate::prog_done(id, 600);
        }
        lb.set_up_row(-1);
        lb.set_up_home(-1);
        pl.set_up_on(false);
        return;
    }
    // 10 Nov 2026: while a copy is made the bar shows how far that is (it sat at 0 % for ~40 s
    // as "Getting ready (22 s)…", which looked like a slow server)
    let making = p.got == 0 && stage_text(&p.stage, "").is_some();
    let f = if making {
        (p.stage_f as f64).clamp(0.0, 1.0)
    } else if p.total > 0 {
        (p.got as f64 / p.total as f64).min(1.0)
    } else {
        0.0
    };
    // 3 Dec 2026: one line for copy + upload (it ran 0-100 % for the copy and then started again from 0 for the upload). The clip's card, the
    // player and the box all show `bpc` since 24 Dec 2026: the box had each step's own percent, 50 where the card said 90
    let whole = UP.with(|u| echo_core::recorder::up_line(making.then_some(f), Some(f), &mut u.borrow_mut().from)).unwrap_or(0.0);
    // a share link's upload has its own box, and that one knows how far the link is
    let key = p.rel.to_lowercase();
    let linking = crate::cloud::LINKING.with(|s| s.borrow().contains(&key));
    let bar = shown(whole, linking, crate::cloud::LINK_AT.with(|l| l.borrow().get(&key).copied()));
    let bpc = (bar * 100.0).round();
    let secs = t0.elapsed().as_secs_f64();
    let left = (f > 0.03).then(|| secs * (1.0 - f) / f).filter(|l| *l > 1.0);
    let name = p.rel.rsplit('/').next().unwrap_or(&p.rel);
    let name = name.strip_suffix(".mp4").or_else(|| name.strip_suffix(".MP4")).unwrap_or(name).to_string();
    let dest = if p.dest.is_empty() { "the cloud".to_string() } else { p.dest.clone() };
    let dest = dest.strip_prefix("the ").unwrap_or(&dest).to_string();
    let fsz = crate::library::fmt_size;
    let txt = format!(
        "{}{}",
        if p.count > 1 { format!("{} of {} · ", p.idx, p.count) } else { String::new() },
        if p.got > 0 && p.got >= p.total {
            format!("All sent - waiting for {dest} to finish…")
        } else if p.got > 0 {
            // 2.0.2: speed + time left on the box ("4.2 MB/s · 12 s left"); before that (or with no box) as it was
            let rate = UP.with(|u| u.borrow().boxid).and_then(|id| crate::notes::rate(id, p.got, p.total));
            format!("{} of {} · {}", fsz(p.got), fsz(p.total), rate.unwrap_or_else(|| format!("{bpc:.0}%{}", left.map(|l| format!(" · about {} left", left_text(l))).unwrap_or_default())))
        } else if making {
            let what = stage_text(&p.stage, &dest).unwrap_or_default();
            let time = left.map(|l| format!(" · about {} left", left_text(l))).unwrap_or_default();
            format!("{what}… {}", if f > 0.0 { format!("{bpc:.0}%{time}") } else { format!("({} s)", secs.round() as u64) })
        } else {
            let waited = if secs > 8.0 { format!(" ({} s)", secs.round() as u64) } else { String::new() };
            if p.stage == "send" {
                format!("Starting the upload to {dest}{waited}… · {}", fsz(p.total))
            } else {
                format!("Getting ready{waited}… · {}", fsz(p.total))
            }
        }
    );
    // the clip's card (library view and Home)
    let idx = UP.with(|u| u.borrow().idx).or_else(|| {
        let l = lib()?;
        let i = (0..l.len()).find(|&i| {
            let c = l.clip(i);
            !c.gone.get() && rel_of(&c).eq_ignore_ascii_case(&p.rel)
        })?;
        UP.with(|u| u.borrow_mut().idx = Some(i));
        Some(i)
    });
    let l = lib();
    let row = idx.zip(l.as_ref()).and_then(|(i, l)| l.view_row_of(i)).map(|r| r as i32).unwrap_or(-1);
    let home = idx
        .zip(l.as_ref())
        .and_then(|(i, l)| (0..16).map(|k| crate::library::HOME_BASE + k).find(|&r| l.index_at(r) == Some(i)))
        .map(|r| r as i32)
        .unwrap_or(-1);
    lb.set_up_row(row);
    lb.set_up_home(home);
    lb.set_up_pct(bar as f32);
    lb.set_up_label(
        if p.got > 0 {
            format!("☁ Uploading {bpc:.0}%")
        } else if making {
            format!("☁ {} {bpc:.0}%", stage_short(&p.stage))
        } else {
            "☁ Getting ready…".to_string()
        }
        .into(),
    );
    // its own box at the bottom - not for a share link's upload (that one has its own box already)
    let boxid = UP.with(|u| u.borrow().boxid);
    match (boxid, linking) {
        (Some(id), true) => {
            crate::prog_done(id, 0);
            UP.with(|u| u.borrow_mut().boxid = None);
        }
        (None, false) => {
            let id = crate::prog_box("");
            let w = a.as_weak();
            crate::prog_btn(id, "Cancel", move || {
                crate::prog_btn(id, "Cancelling…", || {});
                if !UP_PROGRESS.lock().map(|p| p.rel.is_empty()).unwrap_or(true) {
                    echo_core::recorder::cancel_upload(); // the clip this box shows; other uploads go on
                }
                if let Some(a) = w.upgrade() {
                    crate::toast(&a, "Upload cancelled - the clip stays on this PC (upload it any time from its cloud menu)");
                }
            });
            UP.with(|u| u.borrow_mut().boxid = Some(id));
        }
        _ => {}
    }
    if let Some(id) = UP.with(|u| u.borrow().boxid) {
        let title = format!("Uploading {name}{}", if p.dest.is_empty() { String::new() } else { format!(" to {}", p.dest) });
        crate::prog_set(id, Some(&title), Some(&txt), Some(bpc as f32));
    }
    // the player, when that clip is open
    let here = a.get_player_open() && idx.is_some() && open_clip() == idx;
    pl.set_up_on(here);
    if here {
        pl.set_up_pct(bar as f32);
        pl.set_up_text(
            if making {
                format!("☁ {} {bpc:.0}%", stage_short(&p.stage))
            } else {
                format!("☁ Uploading {bpc:.0}%{}", left.map(|l| format!(" · {} left", left_text(l))).unwrap_or_default())
            }
            .into(),
        );
    }
}

// ---------- Echo Cloud space warnings ----------
fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Echo's front-and-quiet test: Echo is in front and nothing else is open (player, editor, a dialog, the manager)
fn quiet(a: &AppWindow) -> bool {
    a.window().is_visible()
        && !a.window().is_minimized()
        && crate::WIN_FOCUSED.with(|f| f.get())
        && !a.get_player_open()
        && !a.global::<crate::Ed>().get_open()
        && !a.global::<crate::Dlg>().get_open()
        && !a.global::<crate::Ecm>().get_open()
}

thread_local! {
    /// when the account was last asked by full_check (ms)
    static ASKED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Echo's ecFullCheck: 90 % = almost full, 100 % = full. Again only when it gets fuller, or after 3 days (full: 1 day).
fn full_check(a: &AppWindow) {
    let Some(r) = crate::rec_core::rec() else { return };
    if !crate::cloud::has_ec() {
        return invites::heard(a, None);
    }
    // behind a game or in the tray for days: the account is still asked twice a day, so the server knows Echo is in use
    // (an invite counts the days a friend uses it)
    let (calm, now) = (quiet(a), now_ms());
    if !calm && now.saturating_sub(ASKED.with(|x| x.get())) < 12 * 3_600_000 {
        return;
    }
    ASKED.with(|x| x.set(now));
    let w = a.as_weak();
    crate::lib_net::bg(move || r.echocloud_me().ok(), move |me| {
        let (Some(a), Some(me)) = (w.upgrade(), me) else { return };
        invites::heard(&a, Some(&me));
        if !calm {
            return;
        }
        let (used, quota) = (me["used"].as_u64().unwrap_or(0), me["quota"].as_u64().unwrap_or(0));
        if quota == 0 {
            return;
        }
        let p = used as f64 / quota as f64;
        let level = if p >= 1.0 { 2 } else if p >= 0.9 { 1 } else { 0 };
        let seen = crate::lib_fx::ui_get("ecfull");
        if level == 0 {
            if !seen.is_null() {
                crate::lib_fx::ui_set("ecfull", serde_json::Value::Null);
            }
            return;
        }
        let wait = if level == 2 { 1 } else { 3 } * 86_400_000u64;
        if seen["level"].as_u64().unwrap_or(0) >= level && now_ms().saturating_sub(seen["at"].as_u64().unwrap_or(0)) < wait {
            return;
        }
        if !quiet(&a) {
            return; // something opened while asking the server: next time
        }
        crate::lib_fx::ui_set("ecfull", serde_json::json!({ "level": level, "at": now_ms() }));
        let full = level == 2;
        let fsz = crate::library::fmt_size;
        crate::ask(
            &a,
            if full { "Echo Cloud is full" } else { "Echo Cloud is almost full" },
            &format!(
                "{} of {} used. {} See everything in Echo Cloud, download what you want to keep to this PC, and delete the rest from the cloud.",
                fsz(used),
                fsz(quota),
                if full { "New clips can't be uploaded until you make room." } else { "New uploads stop once it's full." }
            ),
            if me["invites"] == true { &[("Not now", "", ""), ("Invite a friend", "invite", ""), ("Manage space", "go", "primary")] } else { &[("Not now", "", ""), ("Manage space", "go", "primary")] },
            None,
            "", // Echo's choiceBox - Enter does nothing on purpose
            |a, v, _| {
                match v.as_str() {
                    "go" => {
                        crate::cloud::open_settings(a);
                        crate::cloud::space_open(a);
                    }
                    "invite" => crate::web_hand::open("/invite"),
                    _ => {}
                }
            },
        );
    });
}

/// the server has "Invite a friend" on (its last answer about this account), and it wasn't hidden here
pub fn has_invites() -> bool {
    crate::cloud::ME.with(|m| m.borrow().as_ref().is_some_and(|v| v["invites"] == true)) && !invites::hidden()
}
/// a new account that can still say who invited it
pub fn can_be_invited() -> bool {
    crate::cloud::ME.with(|m| m.borrow().as_ref().is_some_and(|v| v["invites"] == true && v["invite_ask"] == true))
}

/// "Invite a friend": the row in my picture's menu (Community), and the card at the bottom of Home's sidebar, with Community on
/// or off. The server says when the card is due (a profile of 5 days that shared something) and hears when it was closed or used:
/// then it never comes back, on any PC. This PC remembers it too, for a close without internet. Left alone it goes after a week.
pub mod invites {
    use crate::community::state::with;
    use crate::{AppWindow, Co, Inv};
    use serde_json::{json, Value};
    use slint::ComponentHandle;

    const WEEK: u64 = 7 * 86_400_000;

    #[derive(Debug, PartialEq)]
    enum Card {
        First,
        Show,
        Over,
    }
    /// `kept` = what this PC noted, { who, at }: at = when the card was on screen first (ms), or "done". Another account's
    /// note says nothing about this one.
    fn card(kept: &Value, who: &str, now: u64) -> Card {
        let at = if kept["who"] == who { &kept["at"] } else { &Value::Null };
        match at.as_u64() {
            Some(t) if now.saturating_sub(t) > WEEK => Card::Over,
            Some(_) => Card::Show,
            None if at.is_null() => Card::First,
            None => Card::Over,
        }
    }
    /// the account signed in here, for that note
    fn who() -> String {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        crate::cloud::cfg().ec_email.trim().to_lowercase().hash(&mut h);
        format!("{:x}", h.finish())
    }
    thread_local! {
        /// whose card is up
        static SHOWN: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
        static LINK: std::cell::RefCell<Link> = const { std::cell::RefCell::new(Link { who: String::new(), url: String::new(), no: false }) };
    }

    /// Community has my account's answer (or lost it: signed out)
    pub fn show(a: &AppWindow) {
        let (on, due) = with(|s| s.mine.as_ref().map_or((false, false), |m| (m.invites, m.invite_note)));
        a.global::<Co>().set_invites(on && !hidden());
        if on {
            put(a, due);
        }
    }

    /// the account's own answer, asked for with Community off too; None = signed out
    pub fn heard(a: &AppWindow, me: Option<&Value>) {
        put(a, me.is_some_and(|m| m["invites"] == true && m["invite_note"] == true));
    }

    /// the text under "Invite a friend" in Settings > Cloud. Friends who joined but don't count yet: how many and what is missing,
    /// or a friend who came without the badge moving looks like a mistake. Never who, and the same words as on the website
    pub fn about() -> String {
        about_for(crate::cloud::ME.with(|m| m.borrow().as_ref().and_then(|v| v["invite"]["waiting"].as_u64())).unwrap_or(0))
    }
    fn about_for(waiting: u64) -> String {
        match waiting {
            0 => "Once your friend really uses Echo, you both get 1 GB more in Echo Cloud, up to 10 GB each".into(),
            1 => "1 friend is on the way. A friend counts after using Echo for a few days while signed in and sharing a clip or saving one to Echo Cloud".into(),
            n => format!("{n} friends are on the way. A friend counts after using Echo for a few days while signed in and sharing a clip or saving one to Echo Cloud"),
        }
    }

    /// My invite link. The server gives it (GET /my/invites) and it stays the same as long as the account lives, so it's asked for once
    struct Link {
        who: String,
        url: String,
        /// the last answer had none: no internet, or the account is paused. The website's page says why
        no: bool,
    }
    /// the link in the server's answer: only an address of the web, it goes on the clipboard
    fn url_of(v: &Value) -> &str {
        v["url"].as_str().filter(|u| u.starts_with("https://") && u.contains("/i/") && !u.contains(char::is_whitespace)).unwrap_or("")
    }
    /// what Settings > Cloud has at the end of the row: nothing next to the box with the link, the way to the website without one
    pub fn button() -> &'static str {
        if LINK.with(|l| l.borrow().no) { "Get your link" } else { "" }
    }
    /// `then` gets the link, "" when there is none
    pub fn link(a: &AppWindow, then: impl FnOnce(&AppWindow, &str) + 'static) {
        let (who, token) = (who(), crate::cloud::token());
        if token.is_empty() || hidden() {
            return then(a, "");
        }
        let kept = LINK.with(|l| Some(l.borrow()).filter(|l| l.who == who).map(|l| l.url.clone())).unwrap_or_default();
        if !kept.is_empty() {
            return then(a, &kept);
        }
        // the box of the account before says nothing about this one
        if LINK.with(|l| l.borrow().who != who) {
            a.global::<Inv>().set_link(Default::default());
        }
        crate::lib_net::call_ui(a, "GET", "/my/invites", token, None, move |a, r| {
            if self::who() != who {
                return;
            }
            let url = r.as_ref().map(url_of).unwrap_or_default().to_string();
            let (g, no) = (a.global::<Inv>(), url.is_empty());
            g.set_link(url.trim_start_matches("https://").into());
            g.set_link_room(!no);
            let was = LINK.with(|l| std::mem::replace(&mut *l.borrow_mut(), Link { who, url: url.clone(), no }).no);
            if was != no {
                crate::cloud::redraw(); // the row has a button now, or none anymore
            }
            then(a, &url);
        });
    }
    /// on the clipboard. True = it is. That somebody copied is counted like on the website: a total, not who
    fn copy(a: &AppWindow, url: &str) -> bool {
        if let Err(e) = crate::lib_net::copy_text(url) {
            crate::toast(a, e);
            return false;
        }
        crate::lib_net::call_ui(a, "POST", "/hit", String::new(), Some(json!({ "t": "click", "k": "invite" })), |_, _| {});
        true
    }

    /// one step to a badge: is it reached, "2 / 3", how much of the way from the one before is done
    fn step(joined: u64, before: u64, need: u64) -> (bool, String, f32) {
        let part = if joined >= need { 1.0 } else { joined.saturating_sub(before) as f32 / need.saturating_sub(before).max(1) as f32 };
        (joined >= need, format!("{} / {need}", joined.min(need)), part.min(1.0))
    }
    /// the badges for bringing friends, for Settings > Cloud
    pub fn steps(a: &AppWindow, me: Option<&Value>) {
        let Some((v, l)) = me.and_then(|m| Some((&m["invite"], m["invite"]["badges"].as_array()?))) else { return };
        let (joined, mut before) = (v["joined"].as_u64().unwrap_or(0), 0);
        let (mut counts, mut line, mut at, mut marks) = (vec![], vec![], 0, vec![]);
        for b in l.iter().take(5) {
            let need = b["n"].as_u64().unwrap_or(0);
            let (on, count, part) = step(joined, before, need);
            before = need;
            at += i32::from(on);
            counts.push(slint::SharedString::from(count));
            line.push(part);
            marks.push(b.clone()); // in its own colours before I have it too, like on echoclip.link/invite: the check says which ones are mine
        }
        let g = a.global::<Inv>();
        crate::lib_badges::fill(&marks, 0, 0, |m| g.set_steps(m));
        g.set_counts(slint::ModelRc::new(slint::VecModel::from(counts)));
        g.set_line(slint::ModelRc::new(slint::VecModel::from(line)));
        g.set_at(at);
    }

    /// "Invite a friend" was taken out of Echo with the cross in Settings, for the account that is signed in: the one place that
    /// knows it. The row there, the one in my picture's menu and the card on Home ask here.
    pub fn hidden() -> bool {
        crate::lib_fx::ui_get("inviteoff") == json!(who())
    }
    fn hide(a: &AppWindow) {
        crate::lib_fx::ui_set("inviteoff", json!(who()));
        if a.global::<Inv>().get_on() {
            done(a);
        }
        a.global::<Co>().set_invites(false);
        crate::cloud::redraw();
    }

    fn put(a: &AppWindow, due: bool) {
        let due = due && !hidden();
        if due {
            let who = who();
            if card(&crate::lib_fx::ui_get("invitecard"), &who, super::now_ms()) == Card::Over {
                return done(a); // the server hasn't heard yet
            }
            SHOWN.with(|s| *s.borrow_mut() = who);
        }
        a.global::<Inv>().set_on(due);
    }

    /// Once a second. The week starts when the card is really on screen, not in the tray, under a new version's card or in a
    /// low window. And it goes with the account: signed out or somebody else signed in = no card until the server says so.
    pub fn beat(a: &AppWindow) {
        let g = a.global::<Inv>();
        if !g.get_on() {
            return;
        }
        let who = who();
        if crate::cloud::token().is_empty() || SHOWN.with(|s| *s.borrow() != who) {
            return g.set_on(false);
        }
        if g.get_drawn() && a.get_view() == "home" && a.window().is_visible() && !a.window().is_minimized() {
            let now = super::now_ms();
            if card(&crate::lib_fx::ui_get("invitecard"), &who, now) == Card::First {
                crate::lib_fx::ui_set("invitecard", json!({ "who": who, "at": now }));
            }
        }
    }

    fn done(a: &AppWindow) {
        with(|s| s.mine.iter_mut().for_each(|m| m.invite_note = false));
        a.global::<Inv>().set_on(false);
        crate::lib_fx::ui_set("invitecard", json!({ "who": who(), "at": "done" }));
        crate::lib_net::call_ui(a, "POST", "/invite/note", crate::cloud::token(), Some(json!({})), |_, _| {});
    }

    #[derive(Debug, PartialEq)]
    enum Do {
        Link,
        Copy,
        Close,
        Hide,
    }
    fn parse(what: &str) -> Option<Do> {
        match what {
            "link" => Some(Do::Link),
            "copy" => Some(Do::Copy),
            "close" => Some(Do::Close),
            "hide" => Some(Do::Hide),
            _ => None,
        }
    }

    pub fn wire(a: &AppWindow) {
        let w = a.as_weak();
        a.global::<Inv>().on_act(move |what| {
            let (Some(a), Some(x)) = (w.upgrade(), parse(&what)) else { return };
            match x {
                // the card goes once the link is copied. None to get: the website's page has it, or says why not
                Do::Link => return link(&a, |a, url| match url {
                    "" => { crate::web_hand::open("/invite"); done(a); }
                    url => if copy(a, url) { crate::toast(a, "Link copied"); done(a); },
                }),
                Do::Copy => return link(&a, |a, url| if !url.is_empty() && copy(a, url) { a.global::<Inv>().set_copied(true); }),
                Do::Close => {}
                Do::Hide => return crate::confirm_box(&a, "Hide invites?", "Echo on this PC stops showing \"Invite a friend\". Your link and your badges stay on echoclip.link/invite.", "Hide", hide),
            }
            done(&a);
        });
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn friends_on_the_way_are_a_number_and_what_is_missing() {
            assert!(about_for(0).starts_with("Once your friend"));
            assert!(about_for(1).starts_with("1 friend is on the way."));
            assert!(about_for(4).starts_with("4 friends are on the way."));
            // how many friends is the only number in it
            assert!((1..5).all(|n| about_for(n).chars().filter(char::is_ascii_digit).count() == 1));
        }
        #[test]
        fn the_way_to_a_badge_starts_at_the_one_before() {
            assert_eq!(step(0, 0, 3), (false, "0 / 3".into(), 0.0));
            assert_eq!(step(3, 0, 3), (true, "3 / 3".into(), 1.0));
            assert_eq!(step(3, 3, 10), (false, "3 / 10".into(), 0.0));
            assert_eq!(step(40, 10, 25), (true, "25 / 25".into(), 1.0));
            assert_eq!(step(3, 3, 3).2, 1.0); // two badges for the same number
        }
        #[test]
        fn the_card_shows_once_and_goes_after_a_week() {
            let kept = |at: Value| json!({ "who": "a", "at": at });
            assert_eq!(card(&Value::Null, "a", WEEK * 9), Card::First);
            assert_eq!(card(&kept(json!(1000)), "a", 1000 + WEEK), Card::Show);
            assert_eq!(card(&kept(json!(1000)), "a", 1001 + WEEK), Card::Over);
            assert_eq!(card(&kept(json!(5000)), "a", 1000), Card::Show, "a clock that was set back");
            assert_eq!(card(&kept(json!("done")), "a", 1000), Card::Over, "closed without internet");
            assert_eq!(card(&kept(json!("done")), "b", 1000), Card::First, "another account on this PC hasn't seen it");
            assert_eq!((parse("link"), parse("close"), parse("x")), (Some(Do::Link), Some(Do::Close), None));
            assert_eq!((parse("hide"), parse("copy")), (Some(Do::Hide), Some(Do::Copy)));
        }
        #[test]
        fn only_an_invite_link_is_copied() {
            assert_eq!(url_of(&json!({ "on": true, "url": "https://echoclip.link/i/abcd2345" })), "https://echoclip.link/i/abcd2345");
            // paused, switched off, an older server without a profile, nonsense
            for v in [json!({ "paused": "Sharing and your profile are paused" }), json!({ "on": false }), json!({ "profile": false }), json!({ "url": "file:///etc/i/x" }), json!({ "url": "https://x/i/a b" }), Value::Null] {
                assert_eq!(url_of(&v), "", "{v}");
            }
        }
    }
}

/// Echo Cloud over the plan (a paid plan ended): the server removes the oldest clips on delete_at - say so once a day.
/// A plan that ends within a week and clips that are only in the cloud: the same, pointing at Download all.
fn over_plan(a: &AppWindow) {
    let Some(r) = crate::rec_core::rec() else { return };
    if !crate::cloud::has_ec() {
        return;
    }
    let w = a.as_weak();
    crate::lib_net::bg(move || r.echocloud_me().ok(), move |me| {
        let (Some(a), Some(me)) = (w.upgrade(), me) else { return };
        crate::cloud::ME.with(|m| *m.borrow_mut() = Some(me.clone()));
        let now = chrono::Utc::now().timestamp();
        let over = me["delete_at"].as_i64().filter(|t| *t > 0);
        let ends = me["ends"].as_i64().filter(|t| *t > now && *t - now < 7 * 86400 && crate::cloud::cloud_only_sum().0 > 0);
        let Some(at) = over.or(ends) else { return };
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        if crate::lib_fx::ui_get("overwarn").as_str() == Some(today.as_str()) {
            return;
        }
        crate::lib_fx::ui_set("overwarn", serde_json::json!(today));
        let d = crate::badge_when::long_at(at);
        crate::toast(&a, if over.is_some() {
            format!("Echo Cloud is over your plan - oldest clips are removed on {d}. See Settings → Cloud.")
        } else {
            format!("Your Echo Cloud plan ends on {d}. Some clips are only in the cloud - Settings → Cloud → Download all.")
        });
    });
}

// ---------- the sidebar's extra health lines ----------
/// (kind 0 ok / 1 warn, text): "GPU busy - N% of frames late …", "☁ <busy> NN%", "☁ 3.1 GB of 10 GB in the cloud"
pub fn health_lines(a: &AppWindow, r: &Recorder) -> Vec<(i32, String)> {
    let mut out = vec![];
    // late frames since the last draw (Windows GPU capture counts them; Linux has no counter, like Echo)
    #[cfg(windows)]
    let now = { use std::sync::atomic::Ordering; (echo_core::gpucap::FRAMES.load(Ordering::Relaxed), echo_core::gpucap::LATE.load(Ordering::Relaxed)) };
    #[cfg(not(windows))]
    let now = (0u64, 0u64);
    if let Some((f0, l0)) = FRAMES.with(|p| p.get()) {
        if now.0 > f0 {
            let pct = now.1.saturating_sub(l0) as f64 / (now.0 - f0) as f64 * 100.0;
            if pct >= 5.0 {
                out.push((1, format!("GPU busy - {}% of frames late (try a lower resolution / FPS)", pct.round())));
            }
        }
    }
    FRAMES.with(|p| p.set(Some(now)));
    let busy = r.cloud_busy.lock().map(|b| b.clone()).unwrap_or_default();
    if !busy.is_empty() {
        let p = UP_PROGRESS.lock().map(|p| p.clone()).unwrap_or_default();
        // while the copy is made, how far that is (it said 0 %)
        let pct = if !p.rel.is_empty() && p.got == 0 && stage_text(&p.stage, "").is_some() {
            format!(" - {} {}%", stage_short(&p.stage).to_lowercase(), (p.stage_f * 100.0).round())
        } else if !p.rel.is_empty() && p.total > 0 {
            format!(" {}%", (p.got as f64 / p.total as f64 * 100.0).round())
        } else {
            String::new()
        };
        out.push((0, format!("☁ {busy}{pct}")));
    }
    if uphold::lost() {
        out.push((1, "☁ Your cloud hasn't answered for a day, new clips aren't uploaded - Settings → Cloud".into()));
    }
    match uphold::waiting() {
        0 => {}
        1 => out.push((1, "☁ 1 clip couldn't be uploaded, Echo tries it again later".into())),
        n => out.push((1, format!("☁ {n} clips couldn't be uploaded, Echo tries them again later"))),
    }
    // 10 Nov: the usage is the status card's bar now - a line only for a cloud that's almost full, each
    // connected cloud on its own (they were added together)
    for (name, used, total, _) in crate::cloud::usages_for_sidebar(a).unwrap_or_default() {
        if total > 0 && used as f64 / total as f64 > 0.9 {
            let fsz = crate::library::fmt_size;
            out.push((1, format!("☁ {name} almost full - {} of {}", fsz(used), fsz(total))));
        }
    }
    out
}

pub fn wire(app: &AppWindow) {
    let up = slint::Timer::default();
    {
        let w = app.as_weak();
        up.start(slint::TimerMode::Repeated, Duration::from_millis(500), move || {
            if let Some(a) = w.upgrade() {
                up_tick(&a);
            }
        });
    }
    // full / almost full: 25 s after start, then every 15 min
    let full = slint::Timer::default();
    {
        let w = app.as_weak();
        full.start(slint::TimerMode::Repeated, Duration::from_secs(15 * 60), move || {
            if let Some(a) = w.upgrade() {
                full_check(&a);
            }
        });
    }
    {
        let w = app.as_weak();
        slint::Timer::single_shot(Duration::from_secs(25), move || {
            if let Some(a) = w.upgrade() {
                full_check(&a);
            }
        });
    }
    {
        let w = app.as_weak();
        slint::Timer::single_shot(Duration::from_secs(40), move || {
            if let Some(a) = w.upgrade() {
                over_plan(&a);
            }
        });
    }
    TIMERS.with(|t| t.borrow_mut().extend([up, full]));
}

/// The plan cards in Settings > Cloud: fills them, opens the payment page in the browser and notices when the plan changed. Somebody signed
/// out sees them too and signs in when they pick one. The rules are in ec_plan.rs, the look in ui/plans.slint.
pub mod plans {
    use crate::ec_plan::{self, After, Ask, Go};
    use crate::{AppWindow, EcPlan, EcPlans};
    use serde_json::Value;
    use slint::{ComponentHandle, ModelRc, VecModel};
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    /// what the cards are made from, as the server said it when they were opened
    #[derive(Default)]
    struct Shown {
        plans: Value,
        /// None = not signed in
        me: Option<Value>,
    }

    thread_local! {
        static STATE: RefCell<String> = const { RefCell::new(String::new()) }; // "" hidden / "loading" / "shown"
        static SHOWN: RefCell<Shown> = RefCell::new(Shown::default());
        static YEAR: Cell<bool> = const { Cell::new(false) };
        /// the plan a signed-out person clicked, and when: paying goes on with it after signing in
        static WANT: Cell<Option<(u64, Instant)>> = const { Cell::new(None) };
        /// Settings' reload, for the sign-in boxes
        static RELOAD: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
        static WAIT: RefCell<Option<slint::Timer>> = const { RefCell::new(None) };
    }

    /// for settings.rs: are the plans shown ("" = no)
    pub fn state() -> String {
        STATE.with(|p| p.borrow().clone())
    }

    fn set_state(a: &AppWindow, st: &str) {
        STATE.with(|p| *p.borrow_mut() = st.to_string());
        a.global::<EcPlans>().set_state(st.into());
        crate::cloud::redraw();
    }

    pub fn wire(app: &AppWindow) {
        let g = app.global::<EcPlans>();
        let w = app.as_weak();
        g.on_pick(move |year| {
            YEAR.set(year);
            if let Some(a) = w.upgrade() {
                draw(&a);
            }
        });
        let w = app.as_weak();
        g.on_buy(move |gb| {
            if let (Some(a), Ok(gb)) = (w.upgrade(), u64::try_from(gb)) {
                buy(&a, gb);
            }
        });
    }

    fn cards() -> Vec<ec_plan::Card> {
        SHOWN.with_borrow(|s| ec_plan::cards(&s.plans, s.me.as_ref(), YEAR.get()))
    }

    fn draw(a: &AppWindow) {
        let g = a.global::<EcPlans>();
        let rows: Vec<EcPlan> = cards()
            .into_iter()
            .map(|c| EcPlan { gb: c.gb as i32, size: c.size.into(), about: c.about.into(), price: c.price.into(), per: c.per.into(), monthly: c.monthly.into(), mine: c.mine, label: c.label.into() })
            .collect();
        g.set_plans(ModelRc::new(VecModel::from(rows)));
        SHOWN.with(|s| {
            let s = s.borrow();
            g.set_year(YEAR.get());
            g.set_save(ec_plan::year_saves(&s.plans).map(|n| format!("-{n}%")).unwrap_or_default().into());
            g.set_note(ec_plan::note(s.me.as_ref(), YEAR.get()).into());
        });
    }

    /// Upgrade: show the cards (loading first) or hide them again
    pub fn toggle(a: &AppWindow, reload: Rc<dyn Fn()>) {
        RELOAD.with(|r| *r.borrow_mut() = Some(reload));
        if !state().is_empty() {
            set_state(a, "");
            return;
        }
        set_state(a, "loading");
        load(a, None);
    }

    /// Asks the server for the plans and this account. `want` = the plan to go on paying for once it's known what they have
    fn load(a: &AppWindow, want: Option<u64>) {
        let Some(rc) = crate::rec_core::rec() else { return };
        let signed_in = crate::cloud::has_ec();
        let w = a.as_weak();
        let ask = move || match ec_plan::test_answer() {
            Some(t) => Ok(t),
            None => rc.echocloud_plans().and_then(|p| Ok((p, if signed_in { Some(rc.echocloud_me()?) } else { None }))),
        };
        crate::lib_net::bg(ask, move |res| {
            let Some(a) = w.upgrade() else { return };
            // closed again while it loaded
            if state().is_empty() {
                return;
            }
            match res {
                Ok((plans, me)) => {
                    SHOWN.with(|s| *s.borrow_mut() = Shown { plans, me });
                    if cards().is_empty() {
                        set_state(&a, "");
                        crate::toast(&a, "No plans for sale right now");
                        return;
                    }
                    draw(&a);
                    set_state(&a, "shown");
                    if let Some(gb) = want {
                        match ec_plan::after_sign_in(cards().iter().find(|c| c.gb == gb)) {
                            After::Pay => buy(&a, gb),
                            After::HasPlan => crate::toast(&a, "You have a plan on this account already, so nothing was bought."),
                        }
                    }
                }
                Err(e) => {
                    set_state(&a, "");
                    crate::toast(&a, e);
                }
            }
        });
    }

    /// a card's button: the payment page in the browser, then watch for the plan to change
    fn buy(a: &AppWindow, gb: u64) {
        let Some(rc) = crate::rec_core::rec() else { return };
        let Some(c) = cards().into_iter().find(|c| c.gb == gb) else { return };
        if c.go == Go::None || a.global::<EcPlans>().get_busy() != 0 {
            return;
        }
        if SHOWN.with(|s| s.borrow().me.is_none()) {
            sign_in_first(a, gb, &c.size);
            return;
        }
        let (go, before) = (c.go, SHOWN.with(|s| s.borrow().me.as_ref().and_then(ec_plan::marks)));
        a.global::<EcPlans>().set_busy(gb as i32);
        let w = a.as_weak();
        let open = move || if go == Go::Polar { rc.echocloud_manage() } else { rc.echocloud_buy(&c.id) };
        crate::lib_net::bg(open, move |res| {
            let Some(a) = w.upgrade() else { return };
            a.global::<EcPlans>().set_busy(0);
            match res {
                Ok(()) => {
                    crate::toast(&a, if go == Go::Polar { "Change your plan on the page that opened. Your space follows by itself." } else { "Finish paying in your browser. Echo Cloud upgrades by itself." });
                    set_state(&a, "");
                    if let Some(b) = before {
                        wait(&a, b);
                    }
                }
                Err(e) => crate::toast(&a, e),
            }
        });
    }

    /// Signed out: how to sign in, then signed_in() goes on with this plan
    fn sign_in_first(a: &AppWindow, gb: u64, size: &str) {
        let Some(reload) = RELOAD.with(|r| r.borrow().clone()) else { return };
        crate::link_gate::waiting(); // the plan goes first, no link menu over the payment
        let msg = "Your plan belongs to your Echo account. If you don't have one yet, signing in makes it.";
        crate::ask(a, &format!("Sign in to get {size}"), msg, &[("Cancel", "", ""), ("Sign in with email", "mail", ""), ("Continue with Discord", "discord", "primary")], None, "discord", move |a, v, _| {
            if v != "mail" && v != "discord" {
                return;
            }
            WANT.set(Some((gb, Instant::now())));
            if v == "mail" { crate::cloud::ec_email(a, None, reload) } else { crate::cloud::ec_discord(a, reload) }
        });
    }

    /// A sign-in that has nothing to do with the plans started
    pub fn forget() {
        WANT.set(None);
    }

    /// Signed in: open cards show what this account has, and the plan that was clicked goes on to the payment. A click from
    /// more than a quarter of an hour ago is forgotten
    pub fn signed_in(a: &AppWindow) {
        let want = WANT.take().filter(|(_, at)| at.elapsed() < Duration::from_secs(900)).map(|(gb, _)| gb);
        if !state().is_empty() {
            load(a, want);
        }
    }

    /// Asks now and then whether the plan changed, then says so and draws the page again
    fn wait(a: &AppWindow, before: (u64, i64)) {
        let Some(rc) = crate::rec_core::rec() else { return };
        let tries = Cell::new(0u32);
        let t = slint::Timer::default();
        let w = a.as_weak();
        t.start(slint::TimerMode::Repeated, Duration::from_secs(10), move || {
            let n = tries.get() + 1;
            tries.set(n);
            match ec_plan::ask(n) {
                Ask::Now => {}
                Ask::Skip => return,
                Ask::Stop => return WAIT.with(|x| *x.borrow_mut() = None),
            }
            let w = w.clone();
            crate::lib_net::bg(move || rc.echocloud_me().ok().and_then(|m| ec_plan::marks(&m)), move |now| {
                let (Some(a), Some(now)) = (w.upgrade(), now) else { return };
                let Some(c) = ec_plan::change(before, now) else { return };
                if WAIT.with(|x| x.borrow_mut().take()).is_none() {
                    return;
                }
                crate::toast(&a, ec_plan::paid_text(&c));
                crate::cloud::load_info(&a);
            });
        });
        WAIT.with(|x| *x.borrow_mut() = Some(t));
    }
}

#[cfg(test)]
mod tests {
    use super::fetches;

    #[test]
    fn a_links_card_says_what_its_box_says() {
        assert_eq!(super::shown(0.72, true, Some(0.45)), 0.45, "the box's own number, whatever steps the link has");
        assert_eq!(super::shown(1.0, true, None), echo_core::recorder::LINK_UP, "no box yet: the link itself comes after the upload");
        assert_eq!(super::shown(0.9, false, Some(0.45)), 0.9, "an upload without a link has the whole bar");
    }

    #[test]
    fn a_link_never_downloads_the_clip_first() {
        for what in ["share", "cloud", "link", "delete", "speed:1"] {
            assert!(!fetches(what), "{what}");
        }
        for what in ["copy", "copy:10", "edit", "frame", "trim", "folder"] {
            assert!(fetches(what), "{what}");
        }
    }
}
