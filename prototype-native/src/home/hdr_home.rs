//! Header + Home fixes (10 Nov 2026; the UI is in app.slint / home.slint /
//! otd.slint):
//! - KDE's shortcut portal (Linux): the header chips + Settings show the keys KDE really uses (Echo's loadKdeKeys)
//! - clip milestones + the "On this day" bar above the library (Echo's charm())
//! - the Record button: toasts, then the new recording opens in the player (Echo's #longbtn)
//! - error toasts go into Echo's log (Echo's toast() -> ui_log)

use crate::library::LibModel;
use crate::{AppWindow, Lib, Otd, S};
use chrono::Datelike;
use echo_core::recorder::recstart;
use slint::ComponentHandle;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

// ---------- KDE shortcut portal (Linux): KDE decides the keys ----------
pub const KDE_TIP: &str = "Your desktop sets Echo's keys. Change them in System Settings > Shortcuts > Echo";

thread_local! {
    /// Echo's key setting -> the key KDE uses ("" = none); None = not using KDE's portal (Windows: always None)
    static KDE: RefCell<Option<HashMap<String, String>>> = const { RefCell::new(None) };
    /// main.rs's Settings refresh (also redraws the header chips)
    static REFRESH: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
    static TIMERS: RefCell<Vec<slint::Timer>> = const { RefCell::new(Vec::new()) };
}

fn read_kde() -> Option<HashMap<String, String>> {
    #[cfg(target_os = "linux")]
    {
        echo_core::hotkey::kde_keys() // ⚠ Linux: not compiled / run on this PC
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// Echo's keys go through KDE's portal (Settings shows "Keys are set in KDE")
pub fn kde_on() -> bool {
    KDE.with(|k| k.borrow().is_some())
}

/// The first clip key in the settings file. A new Echo hasn't written its keys down yet: then it's the one it starts with, and the empty
/// Home names it. Keys that were all taken out are a list with nothing in it.
pub fn first_key(hotkeys: Option<&serde_json::Value>) -> Option<String> {
    match hotkeys.and_then(|v| v.as_array()) {
        Some(l) => l.first().and_then(|h| h["keys"].as_str()).filter(|k| !k.is_empty()).map(String::from),
        None => echo_core::settings::Settings::default().hotkeys.first().map(|h| h.keys.clone()),
    }
}
/// the key on the empty Home: the one KDE really uses, like the one in the header
pub fn empty_key(key: Option<String>) -> String {
    key.map(|k| kde_show(&k).unwrap_or_else(|| crate::settings::key_parts(&k)).join("+")).filter(|k| !k.is_empty()).unwrap_or_else(|| "your clip hotkey".into())
}

/// What one of Echo's key settings shows: None = Echo's own setting counts; Some(parts) = the key KDE uses
/// (empty = "No key in KDE"). Echo's keyShow().
pub fn kde_show(keys: &str) -> Option<Vec<String>> {
    if keys.is_empty() {
        return None;
    }
    let t = KDE.with(|k| k.borrow().as_ref().and_then(|m| m.get(keys).cloned()))?;
    Some(t.split('+').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
}

/// "Click to change a key" (header chip or Settings row): with KDE's portal the desktop decides, so Echo only says
/// where to change it (Echo's listenHotkey). True = blocked (the toast is shown).
pub fn kde_blocks(a: &AppWindow, st: &crate::settings::Store, id: &str) -> bool {
    let cur = match id {
        "shot" => st.s("screenshot_key"),
        "mark" => st.s("bookmark_key"),
        "long" => st.s("session_key"),
        "mute" => st.s("mic_mute_key"),
        "show" => st.s("show_key"),
        "privacy" => st.s("privacy_key"),
        _ => id
            .strip_prefix("hk:")
            .and_then(|n| n.parse::<usize>().ok())
            .and_then(|n| st.v.get("hotkeys")?.as_array()?.get(n)?.get("keys")?.as_str().map(String::from))
            .unwrap_or_default(),
    };
    if kde_show(&cur).is_none() {
        return false;
    }
    crate::toast(a, KDE_TIP);
    true
}

/// re-read KDE's keys; a change redraws the header chips + Settings
pub fn kde_poll() {
    let new = read_kde();
    let changed = KDE.with(|k| {
        let mut k = k.borrow_mut();
        if *k == new {
            false
        } else {
            *k = new;
            true
        }
    });
    if changed {
        if let Some(r) = REFRESH.with(|r| r.borrow().clone()) {
            r();
        }
    }
}

/// the window came to the front: KDE's keys may have changed in System Settings (Echo: focus -> loadKdeKeys)
pub fn on_focus() {
    if cfg!(target_os = "linux") {
        kde_poll();
    }
}

/// once at start (after main.rs made its Settings refresh)
pub fn wire(a: &AppWindow, refresh: Rc<dyn Fn()>) {
    REFRESH.with(|r| *r.borrow_mut() = Some(refresh));
    START.with(|s| s.set(Some(Instant::now())));
    // Echo: first read 4 s after start, then every 15 s while Echo is in front
    if cfg!(target_os = "linux") {
        slint::Timer::single_shot(Duration::from_secs(4), kde_poll);
        let t = slint::Timer::default();
        t.start(slint::TimerMode::Repeated, Duration::from_secs(15), || {
            if crate::WIN_FOCUSED.with(|f| f.get()) {
                kde_poll();
            }
        });
        TIMERS.with(|v| v.borrow_mut().push(t));
    }
    // "On this day": Watch / Hide for today / Don't show again
    let w = a.as_weak();
    a.global::<Otd>().on_act(move |k| {
        let Some(a) = w.upgrade() else { return };
        match k.as_str() {
            "watch" => {
                if let (Some(idx), Some(lib)) = (OTD_IDX.with(|o| o.get()), crate::LIB.with(|l| l.borrow().clone())) {
                    open_clip(&a, &lib, idx);
                }
            }
            "today" => {
                crate::lib_fx::ui_set("otd_hidden", serde_json::json!(today_key()));
                a.global::<Otd>().set_show(false);
            }
            "never" => {
                a.global::<S>().invoke_set("on_this_day".into(), "false".into());
                a.global::<Otd>().set_show(false);
                crate::toast(&a, "Turned off. You can turn it on again in Settings → Appearance.");
            }
            _ => {}
        }
    });
}

// ---------- milestones + "On this day" (Echo's charm) ----------
const MILESTONES: [usize; 8] = [10, 50, 100, 250, 500, 1000, 2500, 5000];

thread_local! {
    static START: Cell<Option<Instant>> = const { Cell::new(None) };
    /// (clips, today, setting on) the last time charm() looked - it only works when one of them changes
    static CHARM_KEY: RefCell<(usize, String, bool)> = RefCell::new((usize::MAX, String::new(), true));
    static OTD_IDX: Cell<Option<usize>> = const { Cell::new(None) };
}

fn today_key() -> String {
    chrono::Local::now().date_naive().to_string()
}

/// after the library list changed (main.rs home_fill)
pub fn charm(a: &AppWindow, lib: &LibModel) {
    let n_all = lib.len();
    let on = crate::library::echo_settings().and_then(|s| s.get("on_this_day").and_then(|v| v.as_bool())) != Some(false);
    let today = today_key();
    let key = (lib.all().len(), today.clone(), on);
    if CHARM_KEY.with(|k| *k.borrow() == key) {
        return;
    }
    CHARM_KEY.with(|k| *k.borrow_mut() = key);
    let clips: Vec<_> = (0..n_all).map(|i| (i, lib.clip(i))).filter(|(_, c)| !c.gone.get()).collect();

    // milestones: a quiet note when the library passes 10, 50, 100… clips. Never at first start: the first look only
    // remembers where it is, and so does the first 15 s (the list is still filling: cloud clips join later).
    let n = clips.iter().filter(|(_, c)| !c.edited).count();
    let top = MILESTONES.iter().copied().filter(|&m| n >= m).last().unwrap_or(0);
    let early = START.with(|s| s.get().is_none_or(|t| t.elapsed() < Duration::from_secs(15)));
    match crate::lib_fx::ui_get("milestone").as_u64() {
        Some(had) if top as u64 > had && !early => {
            crate::lib_fx::ui_set("milestone", serde_json::json!(top));
            let w = a.as_weak();
            slint::Timer::single_shot(Duration::from_millis(1500), move || {
                if let Some(a) = w.upgrade() {
                    crate::toast(&a, format!("That's {top} clips saved with Echo. Nice."));
                }
            });
        }
        Some(had) if top as u64 <= had => {}
        _ => crate::lib_fx::ui_set("milestone", serde_json::json!(top)),
    }

    // on this day: a clip from the same date in an earlier year, once a day until it's closed (or switched off)
    let o = a.global::<Otd>();
    let hidden = crate::lib_fx::ui_get("otd_hidden").as_str() == Some(today.as_str());
    if !on || hidden {
        o.set_show(false);
        OTD_IDX.with(|x| x.set(None));
        return;
    }
    let now = chrono::Local::now();
    let favs = lib.favs.borrow();
    let hit = clips
        .iter()
        .filter_map(|(i, c)| {
            let d: chrono::DateTime<chrono::Local> = c.mtime.into();
            (d.month() == now.month() && d.day() == now.day() && d.year() < now.year()).then_some((*i, c, d.year()))
        })
        .max_by(|x, y| favs.contains(&x.1.name).cmp(&favs.contains(&y.1.name)).then(x.1.size.cmp(&y.1.size)));
    match hit {
        Some((i, c, year)) => {
            let yrs = now.year() - year;
            o.set_text(format!("{} ago: {}", if yrs == 1 { "A year".to_string() } else { format!("{yrs} years") }, c.shown).into());
            o.set_show(true);
            OTD_IDX.with(|x| x.set(Some(i)));
        }
        None => {
            o.set_show(false);
            OTD_IDX.with(|x| x.set(None));
        }
    }
}

/// open a clip (library id) in the player: at its spot in the library view, else from Home's list
pub fn open_clip(a: &AppWindow, lib: &LibModel, idx: usize) {
    let row = lib.view_row_of(idx).map(|r| r as i32).or_else(|| {
        (0..16).map(|i| crate::library::HOME_BASE + i).find(|&r| lib.index_at(r) == Some(idx)).map(|r| r as i32)
    });
    match row {
        Some(r) => a.global::<Lib>().invoke_open(r, false),
        None => {
            // not in the view (a filter / search hides it): show all clips, then open it
            a.invoke_pick_filter("all".into());
            if let Some(r) = lib.view_row_of(idx) {
                a.global::<Lib>().invoke_open(r as i32, false);
            }
        }
    }
}

// ---------- the Record button (Echo's #longbtn) ----------
static BUSY: AtomicBool = AtomicBool::new(false);
/// the newest click on Record; the work of an older one leaves the button alone
static CLICK: AtomicU32 = AtomicU32::new(0);
/// the button's own stop: rec_core's "Clip saved" toast stays quiet (this says "Recording saved")
static QUIET_SAVED: AtomicBool = AtomicBool::new(false);

/// rec_core's Ev::Saved: true = don't toast "Clip saved" (the Record button toasts "Recording saved" itself)
pub fn quiet_saved() -> bool {
    QUIET_SAVED.swap(false, Ordering::Relaxed)
}

/// a Record is starting or saving: the header's once-a-second redraw (rec_core) leaves "Starting…" / "Saving…" on the
/// button instead of its time or "Record"
pub fn busy() -> bool {
    BUSY.load(Ordering::Relaxed)
}

/// the Record button's words from the header's redraw: "Stop · 1:05" while a Record runs, "Record" otherwise - left
/// alone while it starts or saves ("Starting…" / "Saving…")
pub fn rec_label(a: &AppWindow, secs: Option<u64>) {
    if busy() {
        return;
    }
    match secs {
        Some(s) => a.set_rec_long(format!("Stop · {}:{:02}", s / 60, s % 60).into()),
        // started with the key: the button says so too, since a click now calls it off
        None if recstart::starting() => {
            a.set_rec_long_on(true);
            a.set_rec_long("Starting…".into());
        }
        None => {
            a.set_rec_long_on(false);
            a.set_rec_long("Record".into());
        }
    }
}

static AUTO_SHOWN: AtomicBool = AtomicBool::new(false);
/// the Record menu's "Record whole games" switch, from the header's redraw: only the first time - after that main.rs's
/// S.set follows the setting (7 Dec 2026: the recorder's copy is only updated after the save delay, so every second
/// the redraw switched the menu back for a moment)
pub fn first_auto(a: &AppWindow, on: bool) {
    if !AUTO_SHOWN.swap(true, Ordering::Relaxed) {
        a.set_rec_auto(on);
    }
}

static MIC_SHOWN: AtomicBool = AtomicBool::new(false);
/// the mic menu (record my mic, push-to-talk, mic volume), from the header's redraw: only the first time, like
/// first_auto - after that main.rs's S.set follows the settings (lib_set::after_set)
pub fn first_mic(a: &AppWindow, mic: bool, ptt: bool, vol: f32) {
    if !MIC_SHOWN.swap(true, Ordering::Relaxed) {
        a.set_rec_mic_use(mic);
        a.set_rec_ptt(ptt);
        a.set_rec_mic_vol(vol);
    }
}

/// the mic menu's "Audio settings…"
pub fn open_audio_settings(a: &AppWindow) {
    crate::cloud::open_settings_at(a, "audio");
}

/// the Record menu's "Recording settings…": Quality on its Recording tab (7 Dec 2026: it opened on Clipping, so the
/// Recording settings weren't where you landed)
pub fn open_rec_settings(a: &AppWindow) {
    a.global::<crate::S>().invoke_set("quality_tab".into(), "rec".into());
    crate::cloud::open_settings_at(a, "quality");
}

/// A Record that was starting was called off, by a click, the hotkey, the tray or privacy mode: the button is itself
/// again, and the next click starts a new one.
pub fn called_off() {
    CLICK.fetch_add(1, Ordering::Relaxed);
    BUSY.store(false, Ordering::Relaxed);
    let _ = slint::invoke_from_event_loop(|| {
        // pressed once more in the meantime: "Starting…" stays
        let Some(a) = crate::UI.with(|u| u.borrow().as_ref().and_then(|w| w.upgrade())).filter(|_| !BUSY.load(Ordering::Relaxed)) else { return };
        rec_label(&a, None);
    });
}

/// Record / Stop clicked: "Saving recording…" -> "Recording saved" + the recording opens in the player, or
/// "Recording - press Stop when you're done". A second click while it starts calls it off, at once: the recorder goes back
/// to the Clipping settings by itself, and a third click starts again. While it saves a click does nothing.
pub fn record_click(a: &AppWindow) {
    if BUSY.load(Ordering::Relaxed) || recstart::starting() {
        if recstart::call_off() {
            called_off();
            crate::toast(a, "Recording cancelled");
        }
        return;
    }
    BUSY.store(true, Ordering::Relaxed);
    let click = CLICK.fetch_add(1, Ordering::Relaxed) + 1;
    let stopping = crate::rec_core::rec().is_some_and(|r| r.session_secs().is_some());
    if stopping {
        QUIET_SAVED.store(true, Ordering::Relaxed);
        crate::toast(a, "Saving recording…");
    } else {
        // 7 Dec 2026: red with "Starting…" at once - with other Recording settings the recorder restarts first (about
        // a second), and the button sat there greyed out, which looked like nothing happened
        a.set_rec_long_on(true);
        a.set_rec_long("Starting…".into());
    }
    let w = a.as_weak();
    std::thread::spawn(move || {
        let r = crate::rec_core::do_session();
        let _ = slint::invoke_from_event_loop(move || {
            if CLICK.load(Ordering::Relaxed) != click {
                return; // called off by a click, which put the button right (and may have started a new one)
            }
            BUSY.store(false, Ordering::Relaxed);
            if !matches!(r, Ok(Some(_))) {
                QUIET_SAVED.store(false, Ordering::Relaxed);
            }
            let Some(a) = w.upgrade() else { return };
            // started: the running look now, not after the next once-a-second redraw
            if matches!(r, Ok(None)) && !stopping {
                rec_label(&a, Some(0));
            }
            match r {
                Ok(Some(p)) => {
                    let lib = crate::LIB.with(|l| l.borrow().clone());
                    if let Some(lib) = lib {
                        // Echo: refresh, then open the new recording (don't wait for the 3 s disk sync)
                        if lib.sync_disk(&lib.root()) {
                            lib.refresh();
                            crate::home_fill(&a, &lib);
                            if a.get_view() == "library" {
                                a.invoke_pick_filter(a.get_filter());
                            }
                            crate::UI_SYNC.with(|f| {
                                if let Some(f) = f.borrow().as_ref() {
                                    f(true)
                                }
                            });
                        }
                        crate::toast(&a, "Recording saved");
                        if let Some(idx) = lib.index_of_path(std::path::Path::new(&p)) {
                            open_clip(&a, &lib, idx);
                        }
                    } else {
                        crate::toast(&a, "Recording saved");
                    }
                }
                Ok(None) => crate::toast(&a, "Recording - press Stop when you're done"),
                Err(e) => {
                    rec_label(&a, None);
                    crate::toast(&a, e)
                }
            }
        });
    });
}

// ---------- toasts -> Echo's log ----------
/// Echo's toast(): messages that look like an error also go into the log, so "Send log" has them
pub fn log_toast(msg: &str) {
    let l = msg.to_lowercase();
    if ["os error", "error", "couldn't", "could not", "can't", "failed", "is open in"].iter().any(|k| l.contains(k)) {
        echo_core::recorder::log_line(&format!("ui: {}", msg.chars().take(400).collect::<String>()));
    }
}

/// Echo's window is shown, not minimized and has the focus (the player keeps mpv longer then: memtrim::player_idle)
pub fn in_front(a: &AppWindow) -> bool {
    let w = a.window();
    crate::WIN_FOCUSED.with(|f| f.get()) && w.is_visible() && !w.is_minimized()
}

/// The window looks whether a clip's first picture is there: 40 times a second. It asked for a new drawing of the whole window at the
/// screen's full rate, up to 180 of them for each clip that opens, which kept a slow PC busy at that very moment (24 Dec 2026).
pub fn look_again(a: &AppWindow) {
    thread_local!(static WAITS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    if WAITS.replace(true) {
        return;
    }
    let w = a.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(25), move || {
        WAITS.set(false);
        if let Some(a) = w.upgrade() {
            a.window().request_redraw();
        }
    });
}

/// how many pictures a second the screen Echo is on shows, 0 = nobody knows
pub fn screen_hz(a: &AppWindow) -> f64 {
    use slint::winit_030::WinitWindowAccessor;
    a.window().with_winit_window(|w| w.current_monitor().and_then(|m| m.refresh_rate_millihertz())).flatten().map_or(0.0, |m| m as f64 / 1000.0)
}

/// Echo hasn't been in front for a minute: Home lets its paused clip go then (home_play.rs)
pub fn long_behind(a: &AppWindow) -> bool {
    thread_local!(static SINCE: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) });
    if in_front(a) {
        SINCE.set(None);
        return false;
    }
    let t = SINCE.get().unwrap_or_else(std::time::Instant::now);
    SINCE.set(Some(t));
    t.elapsed() > std::time::Duration::from_secs(60)
}

/// what the stall watch (uistall.rs) asks the window on every tick: None = the window is gone, else whether it's in
/// front and which page it shows
pub fn stall_probe(a: &AppWindow) -> impl Fn() -> Option<(bool, String)> + 'static {
    let w = a.as_weak();
    move || {
        w.upgrade().map(|a| {
            // Community lies over Home
            let co = a.get_view() == "home" && a.global::<crate::Co>().get_page() != "";
            (crate::WIN_FOCUSED.with(|f| f.get()) && a.window().is_visible(), if co { "community".into() } else { a.get_view().to_string() })
        })
    }
}

/// The moment Home shows of a clip: its still and the paused video wait on the same picture, the first one (0:00, since
/// 12 Nov 2026). Until 23 Dec 2026 the still was taken half a second in while the video rested at 0:00, so the picture jumped
/// when the video was ready. A clip that starts black shows black in both.
pub const HOME_AT: f64 = 0.0;

/// mpv's option for a clip that doesn't start at the beginning; under half a second it plays from the start
pub fn start_opt(at: f64) -> Option<String> {
    (at > 0.5).then(|| format!("start={at:.3}"))
}

thread_local! {
    /// the newest home_still_later; a newer one (or home_still_cancel) makes an older timer do nothing
    static STILL_GEN: Cell<u32> = const { Cell::new(0) };
}

/// Home's paused clip goes into mpv a moment after Home opened instead of at once (7 Dec 2026). Loading a file holds
/// the window while mpv sets up the decoder and draws the first frame - measured ~100-190 ms with hardware decoding on
/// an RX 9070 XT (none with software decoding; ⚠ NVIDIA / Intel not measured) - and in the same instant as the click
/// that was a hitch on every Settings -> Home. A later moment helps on any PC: nothing moves then, and Home shows the
/// clip's sharp still meanwhile (play() set it), so the picture doesn't change. Playing it (or any clip) first cancels.
pub fn home_still_later(a: &AppWindow, p: &Rc<RefCell<crate::Player>>, path: std::path::PathBuf, at: f64) {
    p.borrow_mut().pending = None;
    let g = STILL_GEN.with(|x| {
        x.set(x.get().wrapping_add(1));
        x.get()
    });
    let (w, p) = (a.as_weak(), p.clone());
    slint::Timer::single_shot(Duration::from_millis(350), move || {
        let Some(a) = w.upgrade() else { return };
        if STILL_GEN.with(|x| x.get()) != g || a.get_view() != "home" || a.global::<crate::Play>().get_inline_active() {
            return;
        }
        let mut pb = p.borrow_mut();
        if !pb.open || pb.pending.is_some() {
            return; // closed, or another clip on its way meanwhile
        }
        pb.pending = Some((path, at));
        pb.start_paused = true;
        drop(pb);
        a.window().request_redraw();
    });
}

/// a clip is played for real: a waiting home_still_later does nothing
pub fn home_still_cancel() {
    STILL_GEN.with(|x| x.set(x.get().wrapping_add(1)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_empty_home_names_the_key_of_a_new_echo() {
        assert_eq!(first_key(None).as_deref(), Some("Alt+F10"));
        assert_eq!(first_key(Some(&serde_json::json!([{ "keys": "F8", "seconds": 30 }]))).as_deref(), Some("F8"));
        assert_eq!(first_key(Some(&serde_json::json!([]))), None, "all taken out");
        assert_eq!(first_key(Some(&serde_json::json!([{ "keys": "" }]))), None);
    }
    #[test]
    fn homes_still_and_its_waiting_video_are_the_same_picture() {
        // the still is taken at HOME_AT with ffmpeg; the video must really wait there, also when it plays from the start
        let video = start_opt(HOME_AT).map_or(0.0, |s| s.trim_start_matches("start=").parse().unwrap());
        assert_eq!(video, HOME_AT);
        assert_eq!(start_opt(12.5).as_deref(), Some("start=12.500"));
        assert_eq!(start_opt(0.2), None);
    }
}
