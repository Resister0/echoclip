//! Settings actions + the background storage jobs Echo runs:
//! - folder pickers: clips folder ("Choose…") and Import ("Choose folder…") - no more pasted paths
//! - Clean up now (Echo's cleanup_old on the library model; the 6-hourly one runs in rec_core)
//! - storage limit: picking a smaller limit removes the oldest clips right away (the recorder enforces it after
//!   every save, like Echo) - never favourites; its notes (what went, with Undo; a heads-up at 90 %) at the end
//! - sound previews + your own .wav per sound (Choose / Reset)
//! - Sort clips into game folders, Send feedback, Send log (Echo's server, lib_net).
//! - Settings > Games > Add a game: its two dialogs (the logic is add_game.rs).
//! - Settings > Audio > Add an app: its two dialogs (the logic is add_app.rs).
//! - Settings > Hotkeys > Voice: the box for a phrase and the test's bars (the logic is voice_phrases.rs, voicetest.rs).
use crate::settings::Store;
use crate::AppWindow;
use serde_json::{json, Value};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, SystemTime};

type Refresh = Rc<dyn Fn()>;

pub fn bin() -> &'static str {
    if cfg!(windows) {
        "Recycle Bin"
    } else {
        "Trash"
    }
}

fn lib() -> Option<Rc<crate::library::LibModel>> {
    crate::LIB.with(|l| l.borrow().clone())
}

/// after clips went away / moved: the library, Home and sidebar follow
fn lib_changed(a: &AppWindow) {
    if let Some(l) = lib() {
        l.refresh();
        crate::home_fill(a, &l);
    }
    crate::UI_SYNC.with(|f| {
        if let Some(f) = f.borrow().as_ref() {
            f(true)
        }
    });
}

thread_local! {
    /// FPS test: (running, line under the row)
    static FPS: RefCell<(bool, String)> = const { RefCell::new((false, String::new())) };
    static FPS_TIMER: RefCell<Option<slint::Timer>> = const { RefCell::new(None) };
    /// the Settings page refresh for the FPS test's result
    static FPS_REFRESH: RefCell<Option<Refresh>> = const { RefCell::new(None) };
    /// controller "Set…" waiting for the combo
    static PAD_BUSY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// the Settings page's redraw (main.rs), for when the Storage limit removed clips
    static PAGE_REFRESH: RefCell<Option<Refresh>> = const { RefCell::new(None) };
}
/// main.rs hands over the Settings page's redraw once
pub fn keep_refresh(r: Refresh) {
    PAGE_REFRESH.with(|p| *p.borrow_mut() = Some(r));
}
/// draw the Settings page again (something outside it changed a setting: the update check's channel reset)
pub fn refresh_page() {
    if let Some(f) = PAGE_REFRESH.with(|p| p.borrow().clone()) {
        f();
    }
}
/// for settings.rs: (running, progress / result line) of the FPS test
pub fn fps_state() -> (bool, String) {
    FPS.with(|f| f.borrow().clone())
}
/// for settings.rs: the controller's "Set…" is waiting for buttons
pub fn pad_busy() -> bool {
    PAD_BUSY.with(|b| b.get())
}

pub fn act(a: &AppWindow, store: &Rc<RefCell<Store>>, r: &Refresh, act: &str) -> bool {
    match act {
        "cleannow" => {
            let days = store.borrow().n("cleanup_days") as u64;
            if days == 0 {
                crate::toast(a, "First pick a time under Auto-delete old clips");
                return true;
            }
            crate::confirm_box(a, "Clean up now?", &format!("Clips older than {days} days go to the {}. Favourites are kept.", bin()), "Clean up", move |a| {
                let w = a.as_weak();
                cleanup(days, move |n, due, err| {
                    let Some(a) = w.upgrade() else { return };
                    lib_changed(&a);
                    crate::toast(&a, done_text(n, due, err, &format!("old clip{{s}} moved to the {}", bin()), "Nothing to clean up"));
                });
            });
        }
        "import" => {
            let clips = PathBuf::from(store.borrow().s("clips_dir"));
            let w = a.as_weak();
            crate::lib_pick::pick_folder_ui("Folder with your old clips", move |p| {
                if let Some(a) = w.upgrade() {
                    crate::lib_import::start(&a, p, crate::importplaces::Only::All, clips);
                }
            });
        }
        "pickclips" => {
            let (w, store, r) = (a.as_weak(), store.clone(), r.clone());
            crate::lib_pick::pick_folder_ui("Clips folder", move |p| {
                let Some(a) = w.upgrade() else { return };
                set_clips_dir(&a, &store, &r, &p.to_string_lossy());
            });
        }
        "pickbuffer" => {
            let (w, store, r) = (a.as_weak(), store.clone(), r.clone());
            crate::lib_pick::pick_folder_ui("Folder for the replay buffer", move |p| {
                let Some(a) = w.upgrade() else { return };
                let msg = store.borrow_mut().set("buffer_dir", &p.to_string_lossy());
                r();
                if let Some(m) = msg { crate::toast(&a, m) }
            });
        }
        "bufferreset" => {
            store.borrow_mut().set("buffer_dir", "");
            r();
        }
        "sortclips" => {
            // the files move on a worker
            let w = a.as_weak();
            sort_into_folders(&store.borrow(), move |n, due, err| {
                let Some(a) = w.upgrade() else { return };
                lib_changed(&a);
                crate::toast(&a, done_text(n, due, err, "clip{s} moved into game folders", "Nothing to sort"));
            });
        }
        "feedback" => feedback(a, &store.borrow().s("ec_email")),
        // Settings > Help > Rules for shared clips
        "guidelines" => crate::open_url("https://echoclip.link/guidelines"),
        "terms" => crate::open_url("https://echoclip.link/terms"),
        "privacypage" => crate::open_url("https://echoclip.link/privacy"),
        "sendlog" => send_log(a, &store.borrow()),
        // update channels (17 Nov 2026): Stable / Beta / Dev (dev = testers, the code is checked by the server first)
        "channel" => {
            let (store, r) = (store.clone(), r.clone());
            let save = move |a: &AppWindow, store: &Rc<RefCell<Store>>, r: &Refresh, ch: &str, pass: &str| {
                // the write's borrow must end before r() reads the store again (RefCell)
                let res = store.borrow_mut().write(&[("update_channel", json!(if ch == "stable" { "" } else { ch })), ("channel_pass", json!(pass))]);
                match res {
                    Ok(()) => {
                        crate::toast(a, format!("Update channel: {}", crate::setup::channel_label(ch)));
                        r();
                        crate::setup::check_updates(a, true);
                    }
                    Err(e) => crate::toast(a, e),
                }
            };
            crate::ask(
                a,
                "Update channel",
                "Stable is the normal Echo.\nBeta gets updates a bit sooner, but expect bugs.\nDev is for testers and needs a code.\n\nIf you go back to Stable, you keep your version until Stable has a newer one.",
                &[("Cancel", "", ""), ("Stable", "stable", ""), ("Beta", "beta", ""), ("Dev…", "dev", "primary")],
                None,
                "",
                move |a, v, _| match v.as_str() {
                    "stable" | "beta" => save(a, &store, &r, &v, ""),
                    "dev" => {
                        crate::ask(a, "Dev code", "Type the code you got from the developer.", &[("Cancel", "", ""), ("OK", "ok", "primary")], Some("code"), "ok", move |a, v, code| {
                            let code = code.trim().to_string();
                            if v != "ok" || code.is_empty() {
                                return;
                            }
                            crate::toast(a, "Checking the code…");
                            let c2 = code.clone();
                            crate::lib_net::call_ui(a, "POST", "/channel/check", String::new(), Some(json!({ "code": code })), move |a, res| match res {
                                Ok(j) if j["ok"].as_bool() == Some(true) => save(a, &store, &r, "dev", &c2),
                                Ok(_) => crate::toast(a, "That code isn't right. Ask the developer for it again."),
                                Err(e) => crate::toast(a, format!("Couldn't check the code: {e}")),
                            });
                        });
                    }
                    _ => {}
                },
            );
        }
        "selftest" => self_test(a, r),
        // Echo's themeReset - back to the normal theme, own colours cleared (quietly, like Echo)
        // Settings > Quality > Recording: back to the Clipping settings
        "recsame" => {
            match store.borrow_mut().write(&[("rec_resolution", json!("")), ("rec_fps", json!(0)), ("rec_kbps", json!(0)), ("rec_rc", json!(""))]) {
                Ok(()) => changed(false),
                Err(e) => crate::toast(a, e),
            }
            r();
        }
        "themereset" => {
            let e = || json!("");
            match store.borrow_mut().write(&[("theme", e()), ("theme_accent", e()), ("theme_bg", e()), ("theme_hi", e())]) {
                Ok(()) => changed(true),
                Err(e) => crate::toast(a, e),
            }
            r();
        }
        // Echo's drawCloudLock button
        "cloudlock" => {
            let (store, r) = (store.clone(), r.clone());
            crate::confirm_box(
                a,
                "Start over with the cloud?",
                "Echo signs out of every cloud and forgets the locked logins. You can then connect your clouds again. Nothing is deleted from them.",
                "Start over",
                move |a| {
                    let Some(rc) = crate::rec_core::rec() else { return };
                    let w = a.as_weak();
                    crate::lib_net::bg(
                        move || rc.cloud_disconnect(),
                        move |_| {
                            echo_core::recorder::CLOUD_LOCKED.store(false, std::sync::atomic::Ordering::Relaxed);
                            store.borrow_mut().reload();
                            r();
                            if let Some(a) = w.upgrade() {
                                crate::cloud::load_info(&a);
                                crate::toast(&a, "Signed out. Connect your clouds again.");
                            }
                        },
                    );
                },
            );
        }
        // Echo's [Move to FiveM] on the GTA V game row
        "fivem" => {
            let ids = gta_clips();
            if ids.is_empty() {
                return true;
            }
            let n = ids.len();
            let r = r.clone();
            crate::confirm_box(
                a,
                &format!("Move {n} GTA V clip{} to FiveM?", if n == 1 { "" } else { "s" }),
                "Use this for FiveM clips that ended up under GTA V. Other apps call FiveM \"Grand Theft Auto V Legacy\". Clips you make in GTA V later still go to GTA V.",
                "Move",
                move |a| {
                    let Some(l) = lib() else { return };
                    // the files move on a worker
                    let w = a.as_weak();
                    l.move_clips_bg(&ids, "FiveM", move |moved, err| {
                        let Some(a) = w.upgrade() else { return };
                        let a = &a;
                        lib_changed(a);
                        r();
                        match err {
                            Some(e) => crate::toast(a, e),
                            None => crate::toast(a, format!("Moved {moved} clip{} to FiveM", if moved == 1 { "" } else { "s" })),
                        }
                    });
                },
            );
        }
        // setup step 7 "Remind me later" (Echo's echo_impremind: 3 days, then once while Echo is open)
        "impremind" => {
            if !import_reminder_set() {
                let due = chrono::Utc::now().timestamp_millis() + 3 * 86_400_000;
                crate::lib_fx::ui_set("impremind", json!(due));
            }
            r();
        }
        _ if act.starts_with("sound:") => {
            crate::lib_sound::play(&act[6..], &store.borrow().v, true);
        }
        // Echo's restart(): stop + start the recorder (same as double-clicking the header pill)
        "restartrec" => {
            crate::toast(a, "Restarting recorder…");
            a.invoke_rec_act("restart".into());
        }
        // Echo's padSet: hold the combo on the controller, let go -> pad_buttons (at least 2 buttons)
        "padset" => {
            if PAD_BUSY.with(|b| b.replace(true)) {
                return true;
            }
            r();
            crate::toast(a, "Hold the buttons together on your controller, then let go");
            let (w, store, r) = (a.as_weak(), store.clone(), r.clone());
            crate::lib_net::bg(
                || {
                    let b = echo_core::pad::capture();
                    (b, echo_core::pad::names(b))
                },
                move |(bits, names)| {
                    PAD_BUSY.with(|b| b.set(false));
                    let Some(a) = w.upgrade() else { return };
                    if bits == 0 {
                        crate::toast(&a, "No controller buttons pressed. Check that an Xbox-style controller is connected.");
                    } else if bits & (bits - 1) == 0 {
                        crate::toast(&a, "Use at least 2 buttons together to avoid saving by accident");
                    } else {
                        let _ = store.borrow_mut().write(&[("pad_buttons", json!(bits))]);
                        changed(true); // the combo works at once
                        crate::toast(&a, format!("Controller: {names} saves a clip"));
                    }
                    r();
                },
            );
        }
        // Echo's fpsTest: progress lines under the row, "✓ result" / "✗ error" at the end
        "fpstest" => {
            if FPS.with(|f| f.borrow().0) {
                return true;
            }
            FPS.with(|f| *f.borrow_mut() = (true, "Starting…".into()));
            r();
            let line = std::sync::Arc::new(std::sync::Mutex::new(String::from("Starting…")));
            let (l2, r2) = (line.clone(), r.clone());
            // the page shows the newest line twice a second
            let t = slint::Timer::default();
            t.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(500), move || {
                let now = l2.lock().map(|s| s.clone()).unwrap_or_default();
                if FPS.with(|f| f.borrow().0 && f.borrow().1 != now) {
                    FPS.with(|f| f.borrow_mut().1 = now);
                    r2();
                }
            });
            FPS_TIMER.with(|x| *x.borrow_mut() = Some(t));
            // 11 Nov 2026: the result goes to the UI thread with invoke_from_event_loop (like the self-test - the bg
            // poll could leave a finished test showing "Running…" for a long while)
            FPS_REFRESH.with(|x| *x.borrow_mut() = Some(r.clone()));
            std::thread::spawn(move || {
                let l = line.clone();
                let res = crate::rec_core::fps_test(move |s| {
                    if let Ok(mut g) = l.lock() {
                        *g = s;
                    }
                });
                let _ = slint::invoke_from_event_loop(move || {
                    FPS_TIMER.with(|x| *x.borrow_mut() = None);
                    FPS.with(|f| *f.borrow_mut() = (false, match res { Ok(s) => format!("✓ {s}"), Err(e) => format!("× {e}") }));
                    if let Some(r) = FPS_REFRESH.with(|x| x.borrow().clone()) {
                        r();
                    }
                });
            });
        }
        // Echo's #sndfiles: "Choose .wav" / "Change" pick a file at once, "Reset" = built-in again (no dialog)
        _ if act.starts_with("soundreset:") => {
            set_sound(store, &act[11..], None);
            r();
        }
        _ if act.starts_with("soundpick:") => {
            let (w, store, r, k) = (a.as_weak(), store.clone(), r.clone(), act[10..].to_string());
            crate::lib_pick::pick_file_ui("Pick a sound", "Sounds (.wav)", &["wav"], move |p| {
                let Some(a) = w.upgrade() else { return };
                set_sound(&store, &k, Some(&p.to_string_lossy()));
                r();
                crate::lib_sound::play(&k, &store.borrow().v, true);
                crate::toast(&a, "Sound changed");
            });
        }
        _ => return crate::copy::privacy::act(a, act) || crate::cloud::act(a, store, r, act) || crate::setup::act(a, store, r, act),
    }
    true
}

/// after a value changed on the page (main.rs on_set calls this)
pub fn after_set(a: &AppWindow, store: &Rc<RefCell<Store>>, key: &str) {
    match key {
        "clips_dir" => restart_offer(a),
        "community" => {
            crate::copy::home::changed(a);
            crate::copy::privacy::load(a);
        }
        k if crate::community::mode::is_want(k) => crate::copy::home::refresh(a),
        // the Record menu's switch and Settings' row are one setting (hdr_home::first_auto)
        "auto_record" => a.set_rec_auto(store.borrow().b("auto_record")),
        // the mic menu in the top bar and Settings > Audio are the same settings (hdr_home::first_mic)
        "mic" => a.set_rec_mic_use(store.borrow().b("mic")),
        "push_to_talk" => a.set_rec_ptt(store.borrow().b("push_to_talk")),
        "mic_volume" => a.set_rec_mic_vol(store.borrow().n("mic_volume") as f32),
        "lib_cols" | "hover_play" | "play_cpu" => crate::apply_theme(a, &store.borrow()),
        "max_storage_gb" => {
            let gb = store.borrow().n("max_storage_gb") as u64;
            crate::storage::CAP_GB.store(gb, std::sync::atomic::Ordering::Relaxed);
            lib_changed(a); // the meters show the new limit at once
            if gb > 0 {
                let (_, total) = over_limit(gb);
                if total > gb * 1_000_000_000 {
                    crate::toast(a, format!("Your clips use {}. The oldest go to the {} until they fit. Favourites stay.", crate::library::fmt_size(total), bin()));
                    let (w, store) = (a.as_weak(), store.clone());
                    slint::Timer::single_shot(Duration::from_secs(4), move || {
                        // 16 Dec 2026: changed again within the 4 s (25 GB, then Unlimited): this one is off - the
                        // newer choice has its own timer. It trashed clips for the first choice anyway
                        if store.borrow().n("max_storage_gb") as u64 != gb {
                            return;
                        }
                        if let Some(a) = w.upgrade() {
                            let w2 = a.as_weak();
                            enforce_storage(gb, move |r| {
                                if let Some(a) = w2.upgrade() {
                                    if !r.gone.is_empty() {
                                        lib_changed(&a);
                                        if let Some(f) = PAGE_REFRESH.with(|p| p.borrow().clone()) {
                                            f(); // "What's using space" with the new numbers
                                        }
                                    }
                                    storage_note(&a, r); // what went, with Undo
                                }
                            });
                        }
                    });
                }
            }
        }
        _ => {}
    }
}

fn set_clips_dir(a: &AppWindow, store: &Rc<RefCell<Store>>, r: &Refresh, p: &str) {
    let msg = store.borrow_mut().set("clips_dir", p);
    r();
    match msg {
        Some(m) => crate::toast(a, m),
        None => restart_offer(a),
    }
}

/// the library reads the clips folder at start: offer a restart so it shows the new one
/// Before Echo itself ends (Quit, an update, the window's X without a tray): asks about edits that would go with it. They went
/// without a word (23 Dec 2026). `show` brings the window up for the question.
pub fn leave_first(a: &AppWindow, show: impl FnOnce(&AppWindow), then: impl FnOnce(&AppWindow) + 'static) {
    if !crate::edui::unsaved().0 {
        return then(a);
    }
    show(a);
    crate::confirm_box(a, "Leave editor?", "Your edits haven't been exported and will be lost.", "Leave", then);
}

fn restart_offer(a: &AppWindow) {
    crate::ask(a, "Clips folder changed", "New clips are saved there from now on. Restart Echo to show the clips in that folder?", &[("Later", "", ""), ("Restart now", "go", "primary")], None, "go", |a, v, _| {
        if v == "go" {
            leave_first(a, crate::rec_core::show_window, |_| restart_app());
        }
    });
}

/// 12 Nov 2026: the file that starts the new Echo on a restart. Inside an AppImage that's the AppImage itself
/// ($APPIMAGE): the program file (current_exe) lives in THIS run's /tmp/.mount_Echo… folder, so the restarted Echo
/// ran from the old mount and kept the old AppImage runtime alive (Linux: an extra "Echo.AppImage" process).
/// The Flatpak keeps its own program file.
fn echo_to_start(appimage: Option<std::ffi::OsString>, flatpak: bool, exe: Option<PathBuf>) -> Option<PathBuf> {
    appimage.filter(|p| !p.is_empty() && !flatpak).map(PathBuf::from).or(exe)
}

pub fn restart_app() {
    crate::savewait::after_saves(restart_now);
}

pub fn echo_file() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    let (appimage, flatpak) = (crate::linux::own_appimage().map(|p| p.into_os_string()), echo_core::linuxutil::in_flatpak());
    #[cfg(not(target_os = "linux"))]
    let (appimage, flatpak) = (None, false);
    echo_to_start(appimage, flatpak, std::env::current_exe().ok())
}

pub fn restart_now() {
    if let Some(exe) = echo_file() {
        let args = crate::crashback::without(std::env::args().skip(1).collect());
        // 16 Dec 2026 (Linux): the new Echo waits for this one, and outlives it under systemd (linux::spawn_new_echo)
        #[cfg(target_os = "linux")]
        let args = crate::adminrun::restart_args(&args, std::process::id());
        crate::crashback::leaving(); // before the new one is there, or a crash in between starts a second one
        #[cfg(target_os = "linux")]
        let started = crate::linux::spawn_new_echo(&exe, &args);
        #[cfg(not(target_os = "linux"))]
        let started = std::process::Command::new(exe).args(args).spawn().is_ok();
        if started {
            crate::crashmark::start_done();
            let _ = slint::quit_event_loop();
            crate::popup::leave();
            std::process::exit(0);
        }
        crate::crashback::staying();
    }
}

fn set_sound(store: &Rc<RefCell<Store>>, k: &str, file: Option<&str>) {
    let mut m = store.borrow().v.get("sound_files").and_then(|x| x.as_object()).cloned().unwrap_or_default();
    match file {
        Some(f) => {
            m.insert(k.to_string(), json!(f));
        }
        None => {
            m.remove(k);
        }
    }
    if store.borrow_mut().write(&[("sound_files", Value::Object(m))]).is_ok() {
        changed(true); // the recorder plays the new sound from the next save on
    }
}

// ---------- storage jobs ----------
fn favs() -> std::collections::HashSet<String> {
    lib().map(|l| l.favs.borrow().clone()).unwrap_or_default()
}

/// Echo's cleanup_old: clips older than `days` (file time, and the day they came in: an imported clip keeps its old
/// date - 16 Dec 2026, as the 6-hourly one does since 15 Dec) to the Recycle Bin / Trash, favourites kept
/// the files go on a worker; `done(moved, due, first error)` on the UI thread
pub fn cleanup(days: u64, done: impl FnOnce(usize, usize, Option<String>) + 'static) {
    let Some(l) = lib() else { return done(0, 0, None) };
    if !l.favs_sure() { return done(0, 0, Some("Your favourites can't be read right now. Try again in a moment.".into())); }
    let cutoff = SystemTime::now() - Duration::from_secs(days * 86400);
    let cut = cutoff.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let favs = favs();
    let ids: Vec<usize> = (0..l.len()).filter(|&i| {
        let c = l.clip(i);
        !c.gone.get() && c.cloud.is_none() && c.mtime < cutoff && !favs.contains(&c.name) && !c.folder.eq_ignore_ascii_case("Screenshots")
            && echo_core::recorder::came_in(&c.path) < cut
    }).collect();
    if ids.is_empty() {
        return done(0, 0, None);
    }
    let due = ids.len();
    l.delete_clips_bg(&ids, |_, _| {}, move |n, err| {
        crate::lib_net::log_line(&format!("cleanup: {n} of {due} clips older than {days} days sent to the {}", bin()));
        done(n, due, err);
    });
}

/// (clip ids oldest first, total bytes) of the library
fn over_limit(_gb: u64) -> (Vec<usize>, u64) {
    let Some(l) = lib() else { return (vec![], 0) };
    // only files on this PC: a cloud-only card took room it doesn't use, and local clips went for it (16 Dec 2026; the
    // recorder's own check counts real files)
    let mut ids: Vec<usize> = (0..l.len()).filter(|&i| !l.clip(i).gone.get() && l.clip(i).cloud.is_none())
        .filter(|&i| !echo_core::recorder::sharedfile::takes_no_room(&l.clip(i).path)).collect();
    ids.sort_by_key(|&i| std::cmp::Reverse(l.clip(i).mtime)); // newest first, like the recorder's list
    let total = ids.iter().map(|&i| l.clip(i).size).sum();
    (ids, total)
}

/// Echo's enforce_storage when a smaller limit is picked: the oldest clips go while the folder is over it - never a
/// favourite, never the newest (echo_core::storagecap::pick, the same as the recorder after a save). The files go on
/// a worker; `done(report)` on the UI thread (storagenote.rs shows it).
pub fn enforce_storage(gb: u64, done: impl FnOnce(echo_core::storagecap::Report) + 'static) {
    use echo_core::storagecap::{pick, Clip, Report};
    let limit = gb * 1_000_000_000;
    let Some(l) = lib().filter(|l| gb > 0 && l.favs_sure()) else { return done(Report { limit, ..Default::default() }) };
    let (ids, _) = over_limit(gb);
    let favs = l.favs.borrow().clone();
    let clips: Vec<Clip> = ids.iter().map(|&i| Clip { size: l.clip(i).size, fav: favs.contains(&l.clip(i).name) }).collect();
    let (out, _) = pick(&clips, limit);
    let del: Vec<usize> = out.iter().map(|&k| ids[k]).collect();
    if del.is_empty() {
        let (_, total) = over_limit(gb);
        return done(Report { gone: vec![], total, limit, stuck: 0 });
    }
    let before = crate::undo::before_delete(&l, &del);
    l.delete_clips_bg(&del, |_, _| {}, move |n, _| {
        crate::lib_net::log_line(&format!("storage: {n} oldest clips removed (limit {gb} GB, favourites kept)"));
        let all = before.len();
        let gone: Vec<(String, String)> = before.into_iter().filter(|g| !g.path.exists()).map(|g| (g.path.to_string_lossy().into_owned(), g.name)).collect();
        let (_, total) = over_limit(gb);
        done(Report { stuck: all - gone.len(), gone, total, limit });
    });
}

/// Echo's sort_into_folders: clips in the main folder / "Exported Clips"… with a game in their name move into
/// that game's folder (folder_alias followed)
fn sort_into_folders(st: &Store, done: impl FnOnce(usize, usize, Option<String>) + 'static) {
    const LOOSE: &[&str] = &["", "exported clips", "shared clips", "clips", "videos", "highlights", "exports"];
    let Some(l) = lib() else { return done(0, 0, None) };
    let alias = st.v.get("folder_alias").and_then(|v| v.as_object()).cloned().unwrap_or_default();
    let not: Vec<String> = st.v.get("not_games").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_lowercase())).collect()).unwrap_or_default();
    let mut by: std::collections::BTreeMap<String, Vec<usize>> = Default::default();
    for i in 0..l.len() {
        let c = l.clip(i);
        // (cloud-only clips can't be moved here: they were tried, and failed quietly, at every click)
        if c.gone.get() || c.cloud.is_some() || !LOOSE.contains(&c.folder.to_lowercase().as_str()) || c.game.is_empty() || not.contains(&c.game.to_lowercase()) {
            continue;
        }
        let g = alias.iter().find(|(k, _)| k.eq_ignore_ascii_case(&c.game)).and_then(|(_, v)| v.as_str()).unwrap_or(&c.game).to_string();
        let g = crate::library::clean_folder(&g);
        if g.is_empty() || g.eq_ignore_ascii_case(&c.folder) {
            continue;
        }
        by.entry(g).or_default().push(i);
    }
    // one worker for all the game folders
    let due = by.values().map(Vec::len).sum();
    l.move_many_bg(by.into_iter().map(|(g, ids)| (ids, g)).collect(), move |n, err| done(n, due, err));
}

/// the toast after Clean up now / Sort clips: says what stayed and why. 17 Dec 2026 (bug hunt 2, P2 / P3): a clip on a
/// drive without a Bin, a locked one or a name clash said "Nothing to clean up" / "Nothing to sort". `what` has
/// "{s}" where the plural s goes.
fn done_text(n: usize, due: usize, err: Option<String>, what: &str, nothing: &str) -> String {
    let what = |k: usize| what.replace("{s}", if k == 1 { "" } else { "s" });
    match (n, due) {
        (_, 0) => nothing.to_string(),
        (n, due) if n == due => format!("{n} {}", what(n)),
        (n, due) => {
            let why = err.map(|e| format!(": {e}")).unwrap_or_default();
            if n == 0 { format!("None of the {due} could be moved{why}") } else { format!("{n} {} - {} couldn't be{why}", what(n), due - n) }
        }
    }
}

#[cfg(test)]
mod done_text_tests {
    #[test]
    fn a_failed_cleanup_says_why() {
        let t = |n, due, e: Option<&str>| super::done_text(n, due, e.map(String::from), "old clip{s} moved to the Trash", "Nothing to clean up");
        assert_eq!(t(0, 0, None), "Nothing to clean up");
        assert_eq!(t(3, 3, None), "3 old clips moved to the Trash");
        assert_eq!(t(1, 1, None), "1 old clip moved to the Trash");
        assert_eq!(t(0, 40, Some("This drive has no Trash")), "None of the 40 could be moved: This drive has no Trash");
        assert_eq!(t(3, 40, None), "3 old clips moved to the Trash - 37 couldn't be");
    }
}

/// Background jobs (auto-delete every 6 h, shrink old clips while idle, start with Windows) run in
/// rec_core.rs with Echo's own recorder.rs code (cleanup_old / shrink_old_clips / autostart) - not here.
/// the window for the "Settings saved" toasts + the import reminder (main.rs calls this twice: once)
pub fn wire(app: &AppWindow, _store: Rc<RefCell<Store>>) {
    if APP.with(|x| x.borrow().is_some()) {
        return;
    }
    APP.with(|x| *x.borrow_mut() = Some(app.as_weak()));
    // Echo's "Remind me later" (setup step 7): 60 s after a start once it's due, a question while Echo is open
    let w = app.as_weak();
    slint::Timer::single_shot(Duration::from_secs(60), move || {
        let Some(a) = w.upgrade() else { return };
        let due = crate::lib_fx::ui_get("impremind").as_i64().unwrap_or(0);
        if due == 0 || chrono::Utc::now().timestamp_millis() < due || !a.window().is_visible() {
            return;
        }
        crate::lib_fx::ui_set("impremind", Value::Null);
        crate::ask(
            &a,
            "Bring in your old clips?",
            "You asked Echo to remind you: clips from Medal, SteelSeries Moments, Outplayed or any folder can be copied in, with their dates and game folders.",
            &[("Not now", "", ""), ("Show me", "go", "primary")],
            None,
            "go",
            |a, v, _| {
                if v == "go" {
                    a.invoke_page("Settings".into());
                    a.global::<crate::S>().invoke_pick("storage".into());
                }
            },
        );
    });
}

thread_local! {
    static APP: RefCell<Option<slint::Weak<AppWindow>>> = const { RefCell::new(None) };
    /// Echo's changed(): 450 ms after the last change, one apply + one toast
    static SAVE_TIMER: RefCell<Option<slint::Timer>> = const { RefCell::new(None) };
    /// a save is waiting: Some(quiet) - quiet = no toast unless the recorder restarts
    static SAVE_QUIET: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    /// self-test: running, last result (rows of (name, ok, detail) / error)
    static SELFTEST: RefCell<(bool, Option<Result<Vec<(String, bool, String)>, String>>)> = const { RefCell::new((false, None)) };
    /// which self-test run is the newest (the watchdog of an older run does nothing) + the Settings page refresh
    static SELFTEST_RUN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static SELFTEST_REFRESH: RefCell<Option<Refresh>> = const { RefCell::new(None) };
    /// when the running self-test started + its once-a-second refresh (the countdown)
    static SELFTEST_AT: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
    static SELFTEST_TICK: RefCell<Option<slint::Timer>> = const { RefCell::new(None) };
}

/// a setting was written - the recorder takes it at once (new hotkeys work right
/// away, no wait for its 3 s look at the file) and a toast says "Settings saved" or "Saved · recorder restarting with
/// new settings". Changes within 450 ms are one save (sliders). `quiet` = no toast unless the recorder restarts.
pub fn changed(quiet: bool) {
    SAVE_QUIET.with(|q| q.set(Some(q.get().map_or(quiet, |p| p && quiet))));
    SAVE_TIMER.with(|t| {
        // the same timer, started again: changes within 450 ms are one save
        t.borrow_mut().get_or_insert_with(slint::Timer::default).start(slint::TimerMode::SingleShot, Duration::from_millis(450), || {
            let quiet = SAVE_QUIET.with(|q| q.take()).unwrap_or(true);
            crate::lib_net::bg(crate::rec_core::apply_settings_now, move |restarted| {
                let Some(a) = APP.with(|x| x.borrow().as_ref().and_then(|w| w.upgrade())) else { return };
                if restarted {
                    crate::toast(&a, "Saved · recorder restarting with new settings");
                } else if !quiet {
                    crate::toast(&a, "Settings saved");
                }
            });
        });
    });
}

/// this PC's graphics card encodes AV1 (lib_cards probes Echo's av1_ready 15 s after start)
pub fn av1_ok() -> bool {
    APP.with(|x| x.borrow().as_ref().and_then(|w| w.upgrade())).is_some_and(|a| a.global::<crate::Lib>().get_av1_ok())
}

/// the clips filed as GTA V on this PC (Echo's Move to FiveM)
pub fn gta_clips() -> Vec<usize> {
    let Some(l) = lib() else { return vec![] };
    (0..l.len())
        .filter(|&i| {
            let c = l.clip(i);
            !c.gone.get() && c.cloud.is_none() && c.folder == "GTA V"
        })
        .collect()
}

/// "Remind me later" was clicked and the reminder hasn't come yet
pub fn import_reminder_set() -> bool {
    crate::lib_fx::ui_get("impremind").as_i64().is_some_and(|d| d > chrono::Utc::now().timestamp_millis())
}

/// for settings.rs: (running, last result) of the self-test
pub fn self_test_state() -> (bool, Option<Result<Vec<(String, bool, String)>, String>>) {
    SELFTEST.with(|s| s.borrow().clone())
}

/// for settings.rs: seconds since the running self-test started (0 when none runs)
pub fn self_test_secs() -> u64 {
    SELFTEST_AT.with(|t| t.get()).map_or(0, |t| t.elapsed().as_secs())
}

// ---------- feedback + log ----------
pub fn app_version() -> String {
    option_env!("ECHO_VERSION").unwrap_or(env!("CARGO_PKG_VERSION")).to_string()
}

/// Echo's sendFeedback - message (several lines), "Your email if you want an answer (optional)"
/// (filled with the Echo Cloud email) and "Attach Echo's log…" (on). dialog.slint's form fields.
fn feedback(a: &AppWindow, email: &str) {
    crate::ask(
        a,
        "Send feedback",
        "What happened, or what would make Echo better?",
        &[("Cancel", "", ""), ("Send", "ok", "primary")],
        Some("e.g. the share link didn't work for a clip from Google Drive…"),
        // Enter is never Send here (Echo's textarea: Enter = new line; the email field: nothing)
        "",
        |a, v, text| {
            let d = a.global::<crate::Dlg>();
            d.set_form(false);
            let (contact, with_log) = (d.get_text2().trim().to_string(), d.get_checked());
            if v != "ok" {
                return;
            }
            let msg = text.trim().to_string();
            if msg.is_empty() {
                // Echo keeps the form open on an empty Send (focus back in the message); the email and the
                // log box stay as they were
                let raw = d.get_text2().to_string();
                feedback(a, &raw);
                a.global::<crate::Dlg>().set_checked(with_log);
                return;
            }
            let tail = if with_log { crate::lib_net::log_tail(400, 150_000) } else { String::new() };
            let body = json!({ "message": msg.chars().take(4000).collect::<String>(), "contact": contact.chars().take(200).collect::<String>(), "version": app_version(),
                "os": if cfg!(windows) { "Windows" } else { "Linux" }, "log": tail });
            let token = crate::cloud::token();
            crate::lib_net::call_ui(a, "POST", "/feedback", token, Some(body), |a, r| match r {
                Ok(_) => crate::toast(a, "Thanks, your feedback was sent"),
                Err(e) => crate::toast(a, e),
            });
        },
    );
    let d = a.global::<crate::Dlg>();
    d.set_form(true);
    d.set_placeholder2("Your email if you want an answer (optional)".into());
    d.set_text2(email.into());
    d.set_checked(true);
    d.set_check_text("Attach Echo's log. It has the last few hundred lines of what Echo did, with clip and file names but without passwords or keys.".into());
}

fn send_log(a: &AppWindow, st: &Store) {
    // audit (9 Nov): Echo's own send_log - support_file (recorder log + settings, secrets left out) + the native UI's
    // proto.log tail, upload_log, and Echo's fallback when the upload fails: the FILE goes on the clipboard instead
    if let Some(r) = crate::rec_core::rec() {
        crate::toast(a, "Sending the log…");
        let w = a.as_weak();
        crate::lib_net::bg(
            move || -> Result<String, String> {
                let f = r.support_file()?;
                let native = crate::lib_net::redact_emails(&crate::lib_net::log_tail(400, 120_000));
                if let Ok(mut fh) = std::fs::OpenOptions::new().append(true).open(&f) {
                    use std::io::Write;
                    let _ = write!(fh, "\n--- this PC ---\n{}", crate::pcinfo::summary());
                    let _ = write!(fh, "\n--- native app log (Echo {} native) ---\n{native}\n", app_version());
                }
                match r.upload_log(&f) {
                    // 8 Dec 2026: the log was sent but copying the link failed (no wl-clipboard), and Echo said
                    // "Couldn't send the log" with no link at all - now the link opens in the browser instead
                    Ok(url) => match echo_core::recorder::copy_text(&url) {
                        Ok(()) => Ok(url),
                        Err(e) => {
                            echo_core::recorder::log_line(&format!("log: sent, but the link couldn't be copied ({e}) - opened in the browser"));
                            Ok(format!("open:{url}"))
                        }
                    },
                    Err(e) => {
                        echo_core::recorder::log_line(&format!("log: upload failed ({e}) - copying the file"));
                        echo_core::recorder::copy_to_clipboard(&f)?;
                        Ok(String::new())
                    }
                }
            },
            move |res| {
                let Some(a) = w.upgrade() else { return };
                match res {
                    Ok(u) if u.starts_with("open:") => {
                        let url = &u["open:".len()..];
                        // 16 Dec 2026: no wl-copy / xclip (the Flatpak): Echo's own window copies it (lib_net::copy_text).
                        // Else the browser - and the link in the message itself, since the browser may not open either
                        // (a desktop without the portal: a Void Linux XFCE PC sent its log six times, seeing nothing)
                        if crate::lib_net::copy_text(url).is_ok() {
                            crate::lib_net::log_line("log: link copied through Echo's window");
                            crate::toast(&a, "Log sent and link copied. Paste it into Discord.");
                        } else {
                            crate::lib_net::log_line("log: the link couldn't be copied at all - shown in the message");
                            crate::open_url(url);
                            crate::toast(&a, crate::i18n::tr_with("Log sent. Copy this link into Discord: {}", url));
                        }
                    }
                    Ok(u) if !u.is_empty() => crate::toast(&a, "Log sent and link copied. Paste it into Discord."),
                    Ok(_) => crate::toast(&a, "Couldn't upload the log. The file is copied instead. Paste it into Discord."),
                    Err(e) => crate::toast(&a, format!("Couldn't send the log: {e}")),
                }
            },
        );
        return;
    }
    // (fallback without Echo's recorder) log + settings, passwords / keys / tokens / emails left out
    let mut cfg = Value::Object(st.v.clone());
    if let Some(m) = cfg.as_object_mut() {
        for (k, v) in m.iter_mut() {
            let k = k.to_lowercase();
            if (k.contains("secret") || k.contains("token") || k.contains("pass") || k.contains("email") || (k.contains("key") && k.starts_with("r2"))) && v.as_str().is_some_and(|s| !s.is_empty()) {
                *v = json!("***");
            }
        }
    }
    let text = format!(
        "Echo {} (native) - {}\n\n--- settings ---\n{}\n\n--- log ---\n{}\n",
        app_version(),
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        serde_json::to_string_pretty(&cfg).unwrap_or_default(),
        crate::lib_net::log_tail(800, 380_000)
    );
    let text = echo_core::logprivacy::hide_home(&crate::lib_net::redact_emails(&text));
    let body = json!({ "text": text, "version": app_version(), "os": if cfg!(windows) { "Windows" } else { "Linux" } });
    crate::toast(a, "Sending the log…");
    crate::lib_net::call_ui(a, "POST", "/log", String::new(), Some(body), |a, r| match r.and_then(|v| v["url"].as_str().filter(|u| !u.is_empty()).map(|u| u.to_string()).ok_or_else(|| "no link".to_string())) {
        Ok(url) => {
            let _ = crate::lib_net::copy_text(&url);
            crate::toast(a, "Log sent and link copied. Paste it into Discord.");
        }
        Err(e) => crate::toast(a, format!("Couldn't send the log: {e}")),
    });
}

// ---------- Self-test ----------
/// Settings > Troubleshooting > Self-test and setup step 6: Echo's self_test (records ~6 s, checks video + every audio
/// track). like Echo the button reads "Testing… (6 s)" and the result shows under the row
/// (settings.rs self_test_row), no dialog.
pub fn self_test(a: &AppWindow, refresh: &Refresh) {
    let Some(rc) = crate::rec_core::rec() else { return };
    // test hook: ECHO_FAKE_SELFTEST=1 = a pretend run (9 s, two rows) - tests the window side in a copy that can't record
    let fake = std::env::var("ECHO_FAKE_SELFTEST").is_ok();
    if !fake && !crate::rec_core::can_record() {
        crate::toast(a, "Another Echo is recording. Close it, then run the self-test here.");
        return;
    }
    if SELFTEST.with(|s| s.borrow().0) {
        return;
    }
    SELFTEST.with(|s| *s.borrow_mut() = (true, None));
    let run = SELFTEST_RUN.with(|n| {
        n.set(n.get() + 1);
        n.get()
    });
    SELFTEST_REFRESH.with(|x| *x.borrow_mut() = Some(refresh.clone()));
    // 11 Nov 2026: the label stayed on "(6 s)" - now it counts down once a second (settings.rs
    // self_test_row), then says "Checking…" while the clip is checked
    SELFTEST_AT.with(|t| t.set(Some(std::time::Instant::now())));
    SELFTEST_TICK.with(|t| {
        t.borrow_mut().get_or_insert_with(slint::Timer::default).start(slint::TimerMode::Repeated, Duration::from_secs(1), || {
            if let Some(r) = SELFTEST_REFRESH.with(|x| x.borrow().clone()) {
                r();
            }
        })
    });
    refresh();
    crate::lib_net::log_line("selftest: started");
    // 11 Nov 2026 (2.0.4 bug: stayed on "Testing… (6 s)" although the recorder finished): the result goes to the UI
    // thread with invoke_from_event_loop, and a watchdog ends a run that never reports
    std::thread::spawn(move || {
        let rows = if fake {
            std::thread::sleep(Duration::from_secs(9));
            vec![("Recorder running".into(), true, "pretend run".into()), ("Audio: Microphone".into(), false, "Silent - say something while testing".into())]
        } else {
            crate::rec_core::self_test(rc)
        };
        let res = if rows.is_empty() { Err("The self-test couldn't run. See the log.".to_string()) } else { Ok(rows) };
        if let Err(e) = slint::invoke_from_event_loop(move || self_test_done(run, res)) {
            crate::lib_net::log_line(&format!("selftest: couldn't hand the result to the window: {e}"));
        }
    });
    slint::Timer::single_shot(Duration::from_secs(90), move || {
        self_test_done(run, Err("The self-test didn't finish within 90 seconds. Press Send log so we can see why.".into()));
    });
}

/// the self-test's result (or the watchdog) reaches the UI thread; only the newest run counts, only once
fn self_test_done(run: u64, res: Result<Vec<(String, bool, String)>, String>) {
    if SELFTEST_RUN.with(|n| n.get()) != run || !SELFTEST.with(|s| s.borrow().0) {
        return;
    }
    let secs = SELFTEST_AT.with(|t| t.take()).map_or(0.0, |t| t.elapsed().as_secs_f32());
    crate::lib_net::log_line(&format!("selftest: result shown after {secs:.1} s ({})", if res.is_ok() { "checks done" } else { "error" }));
    SELFTEST_TICK.with(|t| {
        if let Some(t) = t.borrow().as_ref() {
            t.stop();
        }
    });
    SELFTEST.with(|s| *s.borrow_mut() = (false, Some(res)));
    if let Some(r) = SELFTEST_REFRESH.with(|x| x.borrow().clone()) {
        r();
    }
}

/// Settings > Games > Add a game (8 Dec 2026): pick the game from the programs open now or type its program name,
/// then name it - add_game.rs is the logic, echo-core's Recorder::add_game remembers it
pub fn add_game_dialog(a: &AppWindow, store: Rc<RefCell<Store>>, refresh: Rc<dyn Fn()>) {
    use slint::{ModelRc, VecModel};
    let progs = echo_core::recorder::open_programs();
    let rows = crate::add_game::rows(&progs);
    crate::ask(a, "Add a game", crate::add_game::intro(progs.is_empty()), &[("Cancel", "", ""), ("Next", "typed", "primary")], Some("mygame.exe"), "typed", move |a, v, text| {
        if let Some((exe, guess)) = crate::add_game::pick(&v, &text, &progs) {
            name_game_dialog(a, exe, guess, store, refresh);
        }
    });
    let items: Vec<crate::DItem> = rows.into_iter().map(|(l, s, v)| crate::DItem { label: l.into(), sub: s.into(), value: v.into() }).collect();
    a.global::<crate::Dlg>().set_items(ModelRc::new(VecModel::from(items)));
}

/// Add a game, second step: the name clips and the folder get, filled in with Echo's guess
fn name_game_dialog(a: &AppWindow, exe: String, guess: String, store: Rc<RefCell<Store>>, refresh: Rc<dyn Fn()>) {
    crate::ask(a, "Name the game", "Its clips get this name and a folder of their own.", &[("Cancel", "", ""), ("Add game", "ok", "primary")], Some("Game name"), "ok", move |a, v, text| {
        if v != "ok" {
            return;
        }
        let Some(rc) = crate::rec_core::rec() else {
            crate::toast(a, "This window isn't the Echo that records. Add the game in the other Echo window.");
            return;
        };
        match rc.add_game(&exe, &text) {
            Ok(name) => {
                {
                    let mut st = store.borrow_mut();
                    st.reload();
                    if !st.games.iter().any(|g| g.eq_ignore_ascii_case(&name)) {
                        st.games.push(name.clone());
                    }
                }
                refresh();
                crate::toast(a, format!("Added {name}. Echo now treats it as a game, even in a window."));
            }
            Err(e) => crate::toast(a, e),
        }
    });
    a.global::<crate::Dlg>().set_text(guess.into());
}

/// Settings > Audio: Add an app, or Remove next to one you added
pub fn app_act(a: &AppWindow, act: crate::add_app::Act, store: Rc<RefCell<Store>>, refresh: Rc<dyn Fn()>) {
    let Some(rc) = crate::rec_core::rec() else {
        return crate::toast(a, "This window isn't the Echo that records. Change this in the other Echo window.");
    };
    match act {
        crate::add_app::Act::Remove(key) => {
            rc.remove_app(&key);
            store.borrow_mut().reload();
            refresh();
        }
        // asking what plays right now can take a moment: not on the window's thread
        crate::add_app::Act::Add => {
            let w = a.as_weak();
            crate::lib_net::bg(echo_core::recorder::apps_playing, move |apps| {
                if let Some(a) = w.upgrade() {
                    add_app_dialog(&a, apps, store, refresh);
                }
            });
        }
    }
}

/// Pick the app from those playing sound now, or type its program name; then its track
fn add_app_dialog(a: &AppWindow, apps: Vec<crate::add_app::Playing>, store: Rc<RefCell<Store>>, refresh: Rc<dyn Fn()>) {
    let items: Vec<crate::DItem> = crate::add_app::rows(&apps).into_iter().map(|(l, s, v)| crate::DItem { label: l.into(), sub: s.into(), value: v.into() }).collect();
    crate::ask(a, "Add an app", crate::add_app::intro(apps.is_empty()), &[("Cancel", "", ""), ("Next", "typed", "primary")], Some("myplayer"), "typed", move |a, v, text| {
        if let Some((program, name)) = crate::add_app::pick(&v, &text, &apps) {
            app_track_dialog(a, program, name, store, refresh);
        }
    });
    a.global::<crate::Dlg>().set_items(slint::ModelRc::new(slint::VecModel::from(items)));
}

/// Add an app, second step: the track its sound goes on
fn app_track_dialog(a: &AppWindow, program: String, name: String, store: Rc<RefCell<Store>>, refresh: Rc<dyn Fn()>) {
    let mut tracks = vec![("Cancel", "", "")];
    tracks.extend(crate::add_app::TRACKS.map(|(label, word)| (label, word, "")));
    crate::ask(a, "Which track?", "The app's sound goes on this track in your clips.", &tracks, None, "", move |a, v, _| {
        if v.is_empty() {
            return;
        }
        let Some(rc) = crate::rec_core::rec() else { return };
        match rc.add_app(&program, &name, &v) {
            Ok(name) => {
                store.borrow_mut().reload();
                refresh();
                crate::toast(a, format!("Added {name}"));
            }
            Err(e) => crate::toast(a, e),
        }
    });
}

/// a pick in a sound's list (Settings > Notifications): the built-in one, or a file, which is a button's work. true = it was one
pub fn sound_row(app: &AppWindow, store: &Rc<RefCell<Store>>, redraw: &dyn Fn(), key: &str, val: &str) -> bool {
    let pick = store.borrow_mut().sound_pick(key, val);
    let Some(act) = pick else { return false };
    redraw();
    if !act.is_empty() {
        app.global::<crate::S>().invoke_act(act.as_str().into());
    }
    true
}

/// a hotkey button in Settings waits for its keys (a window that is gone gets no key either)
pub fn hotkey_waits(w: &slint::Weak<AppWindow>) -> bool {
    w.upgrade().is_none_or(|a| a.global::<crate::S>().get_listening())
}

/// main.rs's winit hook: Caps Lock goes to the hotkey button that waits for keys, as Slint's own key (Slint never
/// sends it: ownkeys::caps_lock, 9 Dec 2026)
pub fn caps_to_settings(ev: &slint::winit_030::winit::event::WindowEvent, w: &slint::Weak<AppWindow>) {
    if let (Some((c, al, sh, su)), Some(a)) = (crate::ownkeys::caps_lock(ev), w.upgrade()) {
        if a.global::<crate::S>().get_listening() {
            a.global::<crate::S>().invoke_key(slint::SharedString::from(slint::platform::Key::CapsLock), c, al, sh, su);
        }
    }
}

/// main.rs's winit hook: a numpad key pressed while a hotkey button waits for keys becomes that numpad key (ownkeys.rs
/// numpad), not the main keyboard key that types the same character. true = it was taken (Slint doesn't get it).
pub fn numpad_to_settings(ev: &slint::winit_030::winit::event::WindowEvent, w: &slint::Weak<AppWindow>) -> bool {
    // + the main block's keys by place / key code (16 Dec 2026, ownkeys::placed)
    let (Some((name, (c, al, sh, su))), Some(a)) = (crate::ownkeys::numpad(ev).or_else(|| crate::ownkeys::placed(ev)), w.upgrade()) else { return false };
    if !a.global::<crate::S>().get_listening() {
        return false;
    }
    a.global::<crate::S>().invoke_key(name.into(), c, al, sh, su);
    true
}

/// main.rs's winit hook: a mouse button pressed while a hotkey button waits for keys becomes that key ("Mouse4",
/// mousekeys.rs), with the modifiers held. true = it was taken (no Back / Forward page step, no click then).
pub fn mouse_to_settings(ev: &slint::winit_030::winit::event::WindowEvent, w: &slint::Weak<AppWindow>) -> bool {
    use slint::winit_030::winit::event::{ElementState, WindowEvent};
    let WindowEvent::MouseInput { state: ElementState::Pressed, button, .. } = ev else { return false };
    let (Some(name), Some(a)) = (crate::mousekeys::button_name(*button), w.upgrade()) else { return false };
    if !a.global::<crate::S>().get_listening() {
        return false;
    }
    let (c, al, sh, su) = crate::ownkeys::mods();
    a.global::<crate::S>().invoke_key(name.into(), c, al, sh, su);
    true
}

#[cfg(test)]
mod tests {
    use super::echo_to_start;
    use std::path::PathBuf;

    // 12 Nov 2026: a restart inside the AppImage starts the AppImage file, never the program in the old mount
    #[test]
    fn restart_starts_the_appimage() {
        let exe = Some(PathBuf::from("/tmp/.mount_EchoAb12/usr/bin/echo-clips"));
        assert_eq!(echo_to_start(Some("/home/u/Applications/Echo.AppImage".into()), false, exe.clone()), Some(PathBuf::from("/home/u/Applications/Echo.AppImage")));
        assert_eq!(echo_to_start(Some("".into()), false, exe.clone()), exe);
        assert_eq!(echo_to_start(None, false, exe.clone()), exe);
        // the Flatpak keeps its own program
        assert_eq!(echo_to_start(Some("/x/Echo.AppImage".into()), true, exe.clone()), exe);
    }
}

// ---------------------------------------------------------------- the Storage limit's notes (7 Dec 2026)
// "N oldest clips went to the Trash · Undo" after the limit made room (the recorder after a save, or a smaller
// limit picked above), and one heads-up when the clips folder reaches 90 % of the limit or only favourites are left
// over it. Which clips go and the levels: echo_core::storagecap.

thread_local! {
    static LIMIT_PICK: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}
/// Settings > Cloud > Cloud limit. Turning it on asks first, and so does one that deletes clips now; it's stored only on the yes: the
/// recorder keeps to whatever is stored (recorder/cloudlimit.rs). true = it was this row
pub fn cloud_limit(a: &AppWindow, store: &Rc<RefCell<Store>>, key: &str, val: &str) -> bool {
    let gb: u32 = val.parse().unwrap_or(0);
    // off deletes nothing: an ordinary setting
    if key != "cloud_max_gb" || gb == 0 {
        if key == "cloud_max_gb" {
            LIMIT_PICK.with(|p| p.set(p.get() + 1)); // an older pick still being worked out doesn't count any more
        }
        return false;
    }
    let Some(r) = crate::rec_core::rec() else { return true };
    // the cloud's list can take a while: only the last pick counts
    let (mine, had) = (LIMIT_PICK.with(|p| { p.set(p.get() + 1); p.get() }), r.settings().cloud_max_gb);
    let (w, store, val) = (a.as_weak(), store.clone(), val.to_string());
    crate::toast(a, "Looking at your cloud…");
    crate::lib_net::bg(move || r.cloud_limit_would(gb), move |would| {
        let Some(a) = w.upgrade().filter(|_| LIMIT_PICK.with(|p| p.get()) == mine) else { return };
        let set = move || {
            store.borrow_mut().set("cloud_max_gb", &val);
            refresh_page();
        };
        match would {
            // another limit was on already, and this one takes nothing now
            Ok(x) if x.clips == 0 && had > 0 && x.total <= gb as u64 * 1_000_000_000 => set(),
            // seconds later: somebody can be on another page or in another question by now
            Ok(_) if a.global::<crate::Dlg>().get_open() || a.get_view() != "settings" => {
                crate::toast(&a, "The Cloud limit wasn't changed. Pick it again under Settings > Cloud.");
            }
            Ok(x) => crate::ask(&a, if x.clips > 0 { "Delete the oldest clips?" } else if had > 0 { "Change the Cloud limit?" } else { "Turn on the Cloud limit?" }, &crate::cloudtext::limit(gb, &x, crate::cloud_bin::comes_back() && x.bytes <= crate::cloud_bin::HOLDS), &[("Cancel", "", ""), if x.clips > 0 { ("Delete", "yes", "delb") } else if had > 0 { ("Change", "yes", "primary") } else { ("Turn on", "yes", "primary") }], None, if x.clips > 0 { "" } else { "yes" }, move |_, v, _| {
                if v == "yes" {
                    set();
                    crate::rec_core::sync_soon();
                }
            }),
            Err(e) => {
                crate::lib_net::log_line(&format!("cloud limit: not set: {e}"));
                crate::toast(&a, "Echo can't read your cloud right now, so the limit stays as it was. Try again in a moment.");
            }
        }
    });
    refresh_page(); // the row shows what is stored until then
    true
}

/// favourites and clips with a link are over the limit by themselves, so nothing goes any more. Said once for each limit
fn cloud_limit_full(stays: u64) {
    let Some(gb) = crate::rec_core::rec().map(|r| r.settings().cloud_max_gb).filter(|gb| *gb > 0) else { return };
    let Some(a) = crate::UI.with(|u| u.borrow().as_ref().and_then(|w| w.upgrade())) else { return };
    if crate::lib_fx::ui_get("cloudfull").as_u64() == Some(gb as u64) {
        return;
    }
    crate::lib_fx::ui_set("cloudfull", gb.into());
    let w = a.as_weak();
    crate::notes::say_act(crate::notes::Kind::Info, crate::cloudtext::limit_full(gb, stays), "Settings", move || {
        if let Some(a) = w.upgrade() {
            crate::cloud::open_settings_at(&a, "cloud");
        }
    });
}

/// after a sync: clips that went for the cloud limit
pub fn cloud_limit_went() {
    use echo_core::recorder::cloudlimit;
    let stays = cloudlimit::FULL.load(std::sync::atomic::Ordering::Relaxed);
    if stays > 0 {
        let _ = slint::invoke_from_event_loop(move || cloud_limit_full(stays));
    }
    let Some(n) = cloudlimit::take() else { return };
    let _ = slint::invoke_from_event_loop(move || {
        crate::notes::merge("cloudlimit", crate::notes::Kind::Info, n, crate::cloudtext::limit_went, None);
        if let Some(a) = crate::UI.with(|u| u.borrow().as_ref().and_then(|w| w.upgrade())) {
            crate::cloud::sync_ui(&a);
        }
    });
}

/// after a save (rec_core's Ev::Saved): what the recorder's limit check did
pub fn storage_after_save(a: &AppWindow) {
    if let Some(r) = echo_core::storagecap::take() {
        storage_note(a, r);
    }
}

/// one limit check on screen
pub fn storage_note(a: &AppWindow, r: echo_core::storagecap::Report) {
    let level = echo_core::storagecap::level(r.total, r.limit);
    let gb = r.limit / 1_000_000_000;
    // clips that had to go but couldn't (no Trash on that drive, a file in use): nothing was deleted for good. Said
    // once per run - the next saves try again and would say it each time; "favourites are over" would be wrong here
    static STUCK_SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if r.stuck > 0 && !STUCK_SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
        let msg = format!("Echo couldn't move {} clip{} to the {} for the {gb} GB Storage limit, so nothing was deleted. Free up space by hand, or raise the limit", r.stuck, if r.stuck == 1 { "" } else { "s" }, bin());
        let w = a.as_weak();
        crate::notes::say_act(crate::notes::Kind::Info, msg, "Settings", move || {
            if let Some(a) = w.upgrade() {
                crate::cloud::open_settings_at(&a, "storage");
            }
        });
    }
    if !r.gone.is_empty() {
        let items: Vec<crate::undo::Gone> = r.gone.into_iter().map(|(path, name)| crate::undo::Gone { path: path.into(), name, fav: false }).collect();
        let text = move |t: usize| {
            if t == 1 {
                format!("The oldest clip went to the {} because your clips reached the {gb} GB Storage limit", bin())
            } else {
                format!("The {t} oldest clips went to the {} because your clips reached the {gb} GB Storage limit", bin())
            }
        };
        match crate::LIB.with(|l| l.borrow().clone()) {
            Some(lib) => crate::undo::deleted_as(a, &lib, items, "cap", text),
            None => {
                crate::notes::merge("cap", crate::notes::Kind::Done, items.len(), text, None);
            }
        }
        if level < 2 {
            // the note just said it: no heads-up on top, and none again until the folder gets fuller
            cap_remember(level);
            return;
        }
    }
    if r.stuck > 0 {
        cap_remember(level); // said above (once); the favourites message would be wrong
        return;
    }
    cap_heads_up(a, level, r.total, gb);
}

fn cap_remember(level: u8) {
    crate::lib_fx::ui_set("capwarn", serde_json::json!(level));
}

/// once per step up (90 %, then over with only favourites left); a step down is remembered quietly, so the next
/// time the folder fills up it says so again
fn cap_heads_up(a: &AppWindow, level: u8, total: u64, gb: u64) {
    let last = crate::lib_fx::ui_get("capwarn").as_u64().unwrap_or(0) as u8;
    if level == last {
        return;
    }
    cap_remember(level);
    if level < last {
        return;
    }
    let used = crate::library::fmt_size(total);
    let msg = if level == 2 {
        format!("Your favourites are over the {gb} GB Storage limit ({used}). Echo keeps them. Raise the limit or unstar clips you don't need.")
    } else {
        format!("Your clips use {used} of the {gb} GB Storage limit. Once it's full, the oldest go to the {}. Favourites stay.", bin())
    };
    let w = a.as_weak();
    crate::notes::say_act(crate::notes::Kind::Info, msg, "Settings", move || {
        if let Some(a) = w.upgrade() {
            crate::cloud::open_settings_at(&a, "storage");
        }
    });
}

// ---------- Settings > Hotkeys > Voice ----------

thread_local! { static VOICE_BARS: slint::Timer = slint::Timer::default(); }

/// "voicetest", "voice_add", "voice_edit:N". true = handled.
pub fn voice_act(a: &AppWindow, store: &Rc<RefCell<Store>>, r: &Refresh, act: &str) -> bool {
    match act {
        "voicetest" => {
            crate::voicetest::start(store, r);
            voice_bars(a);
        }
        "voice_add" => ask_phrase(a, store, r, usize::MAX, ""),
        _ => {
            let Some(i) = act.strip_prefix("voice_edit:").and_then(|i| i.parse::<usize>().ok()) else { return false };
            let now = store.borrow().phrases().get(i).map(|p| p.say.clone()).unwrap_or_default();
            ask_phrase(a, store, r, i, &now);
        }
    }
    true
}

/// the window that asks for the words; one that can't be a phrase says why and asks again with what was typed
fn ask_phrase(a: &AppWindow, store: &Rc<RefCell<Store>>, r: &Refresh, i: usize, typed: &str) {
    let new = i == usize::MAX;
    let (store2, r2) = (store.clone(), r.clone());
    let (cancel, remove, save) = (("Cancel", "", ""), ("Remove", "drop", ""), (if new { "Add" } else { "Save" }, "ok", "primary"));
    let both = [cancel, remove, save];
    let choices = if new { vec![cancel, save] } else { both.to_vec() };
    crate::ask(
        a,
        if new { "Add a phrase" } else { "Change the phrase" },
        "What do you want to say? Use two words or more, for example \"Echo save the round\".",
        &choices,
        Some("Echo save the round"),
        "ok",
        move |a, v, text| {
            let res = match v.as_str() {
                "ok" => store2.borrow_mut().name_phrase(i, &text),
                "drop" => store2.borrow_mut().drop_phrase(i),
                _ => return,
            };
            r2();
            match res {
                Ok(()) => changed(false),
                Err(e) => {
                    crate::toast(a, e);
                    if v == "ok" {
                        ask_phrase(a, &store2, &r2, i, &text);
                    }
                }
            }
        },
    );
    a.global::<crate::Dlg>().set_text(typed.into());
}

/// The bars, 20 times a second while the test runs; the timer ends with it
fn voice_bars(a: &AppWindow) {
    let w = a.as_weak();
    VOICE_BARS.with(|t| {
        t.start(slint::TimerMode::Repeated, Duration::from_millis(50), move || {
            let on = crate::voicetest::running();
            if let Some(a) = w.upgrade() {
                let v = a.global::<crate::Voice>();
                v.set_on(on);
                v.set_level(echo_core::voicecmd::level());
            }
            if !on {
                VOICE_BARS.with(|t| t.stop());
            }
        });
    });
}
