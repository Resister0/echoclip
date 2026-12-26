//! card actions that are real now: drag cards onto sidebar folders, inline rename (click the name / F2),
//! the card menu's "Move to" (Echo's cardDrag / moveClips / rename_clip).
//! 10 Nov 2026: the card's right-click menu is Echo's own (ui/library.slint CardMenu) + Echo's clip jobs: Convert to
//! AV1 / Make smaller, asked first, run one at a time with one progress box (Echo's queueJobs / runJobs).
use crate::library::{self, Clip, LibModel};
use crate::{AppWindow, EdClips, EdLib, Lib, Play};
use echo_core::recorder;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

thread_local! {
    /// clip path -> already AV1? (Echo's av1Of: asked once per clip when its menu opens, ffprobe is quick)
    static AV1_OF: RefCell<HashMap<PathBuf, bool>> = RefCell::new(HashMap::new());
    /// bumps on every menu: a late ffprobe answer for an older menu is dropped
    static MENU_GEN: Cell<u64> = const { Cell::new(0) };
    static JOBS: RefCell<Jobs> = RefCell::new(Jobs::default());
}

/// the AV1 answer for this clip, if one was asked already (Copy skips its ffprobe then)
pub fn av1_known(p: &std::path::Path) -> Option<bool> {
    AV1_OF.with(|m| m.borrow().get(p).copied())
}

/// remember an AV1 answer (Copy's own ffprobe)
pub fn av1_note(p: &std::path::Path, is: bool) {
    AV1_OF.with(|m| m.borrow_mut().insert(p.to_path_buf(), is));
}

struct Job {
    path: PathBuf,
    name: String,
    factor: f64,
    av1: bool,
}

/// Echo's jobs map + jobBox: the clips still waiting, the one running, the totals for the last toast
#[derive(Default)]
struct Jobs {
    wait: VecDeque<Job>,
    running: Option<PathBuf>,
    run_name: String,
    run_av1: bool,
    done: usize,
    ok: usize,
    saved: i64,
    last: Option<(u64, u64)>,
    box_id: Option<i32>,
    /// 0..1000 of the running clip (the worker thread writes it)
    pct: Option<Arc<AtomicU32>>,
    poll: Option<slint::Timer>,
}

fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

/// after a clip was replaced: the library, Home and sidebar follow (sizes, thumbnails)
pub(crate) fn lib_changed(a: &AppWindow) {
    if let Some(l) = crate::LIB.with(|l| l.borrow().clone()) {
        l.refresh();
        crate::home_fill(a, &l);
    }
    crate::UI_SYNC.with(|f| {
        if let Some(f) = f.borrow().as_ref() {
            f(true)
        }
    });
}

/// what a clip's card shows on its picture (Echo's drawJob): ("Waiting…" | "Making smaller 42%",
/// percent, waiting). None = no job for it. Read by library.rs card_for.
pub fn job_of(path: &std::path::Path) -> Option<(String, f32, bool)> {
    JOBS.with(|j| {
        let j = j.borrow();
        if j.running.as_deref() == Some(path) {
            let f = j.pct.as_ref().map(|p| p.load(Ordering::Relaxed) as f32 / 10.0).unwrap_or(0.0);
            let label = if j.run_av1 { "Converting to AV1" } else { "Making smaller" };
            return Some((format!("{label} {}%", f.round() as u32), f, false));
        }
        j.wait.iter().any(|w| w.path == path).then(|| ("Waiting…".to_string(), 0.0, true))
    })
}

/// repaint the card(s) of this clip (library + Home)
fn touch(path: &std::path::Path) {
    if let Some(l) = crate::LIB.with(|l| l.borrow().clone()) {
        if let Some(i) = l.index_of_path(path) {
            l.changed(i);
        }
    }
}

/// Echo's queueJobs: adds clips (on this PC, not queued yet) and starts the queue if it isn't running
fn queue_jobs(a: &AppWindow, list: Vec<Rc<Clip>>, factor: f64, av1: bool) {
    let added = JOBS.with(|j| {
        let mut j = j.borrow_mut();
        let mut n = vec![];
        for c in list {
            if c.cloud.is_some() || j.running.as_ref() == Some(&c.path) || j.wait.iter().any(|w| w.path == c.path) {
                continue;
            }
            j.wait.push_back(Job { path: c.path.clone(), name: c.shown.clone(), factor, av1 });
            n.push(c.path.clone());
        }
        n
    });
    // their cards show "Waiting…" (outside the borrow: a repaint reads JOBS)
    added.iter().for_each(|p| touch(p));
    let added = added.len();
    let running = JOBS.with(|j| j.borrow().box_id.is_some());
    if added > 0 && running {
        crate::toast(a, if added > 1 { format!("{added} clips added to the queue") } else { "Added to the queue - it starts after the current one".to_string() });
        return;
    }
    if added > 1 {
        crate::toast(a, format!("{added} clips queued - each one shows its progress"));
    }
    if added == 0 {
        return;
    }
    // one box for the whole queue: "2 of 5: name · 40%", Cancel = drop the clips still waiting
    let id = crate::prog_box(if av1 { "Converting to AV1" } else { "Making clips smaller" });
    crate::prog_set(id, None, Some("Starting…"), Some(0.0));
    let w = a.as_weak();
    crate::prog_btn(id, "Cancel", move || {
        let n = JOBS.with(|j| {
            let mut j = j.borrow_mut();
            let n = j.wait.len();
            let gone: Vec<PathBuf> = j.wait.drain(..).map(|w| w.path).collect();
            drop(j);
            gone.iter().for_each(|p| touch(p));
            n
        });
        if let Some(a) = w.upgrade() {
            crate::toast(&a, if n > 0 { format!("Cancelled {n} waiting clip{} - the one in progress still finishes", plural(n)) } else { "The clip in progress still finishes".to_string() });
        }
    });
    JOBS.with(|j| {
        let mut j = j.borrow_mut();
        j.box_id = Some(id);
        j.done = 0;
        j.ok = 0;
        j.saved = 0;
        j.last = None;
        let t = slint::Timer::default();
        t.start(slint::TimerMode::Repeated, Duration::from_millis(400), || {
            JOBS.with(|j| {
                let j = j.borrow();
                let (Some(id), Some(p)) = (j.box_id, j.pct.as_ref()) else { return };
                let f = p.load(Ordering::Relaxed) as f32 / 1000.0;
                let all = j.done + 1 + j.wait.len();
                crate::prog_set(id, None, Some(&format!("{} of {all}: {} · {}%", j.done + 1, j.run_name, (f * 100.0) as u32)), Some((j.done as f32 + f) / all as f32 * 100.0));
                if let Some(p) = j.running.clone() {
                    drop(j);
                    touch(&p);
                }
            });
        });
        j.poll = Some(t);
    });
    next_job(a);
}

/// Echo's runJobs loop: the next waiting clip, or the end (toast + the box goes)
fn next_job(a: &AppWindow) {
    let Some(r) = crate::rec_core::rec() else { return };
    let job = JOBS.with(|j| {
        let mut j = j.borrow_mut();
        let job = j.wait.pop_front();
        j.running = job.as_ref().map(|x| x.path.clone());
        j.run_name = job.as_ref().map(|x| x.name.clone()).unwrap_or_default();
        j.run_av1 = job.as_ref().is_some_and(|x| x.av1);
        j.pct = job.as_ref().map(|_| Arc::new(AtomicU32::new(0)));
        job
    });
    let Some(job) = job else {
        let (id, ok, saved, last) = JOBS.with(|j| {
            let mut j = j.borrow_mut();
            j.poll = None;
            (j.box_id.take(), j.ok, j.saved, j.last)
        });
        match (ok, last) {
            (n, _) if n > 1 => crate::toast(a, format!("{n} clips done · {} saved", library::fmt_size(saved.max(0) as u64))),
            (1, Some((b, af))) => crate::toast(a, format!("{} → {}", library::fmt_size(b), library::fmt_size(af))),
            _ => {}
        }
        // 21 Dec 2026: "Done" with the tick only when a clip was done; each failure has its own message already
        match id {
            Some(id) if ok > 0 => {
                crate::prog_set(id, None, Some("Done"), Some(100.0));
                crate::prog_done(id, 1200);
            }
            Some(id) => crate::prog_end(id, 0, crate::notes::Kind::Info),
            None => {}
        }
        return;
    };
    touch(&job.path);
    let pct = JOBS.with(|j| j.borrow().pct.clone()).unwrap_or_default();
    let (path, factor, av1, name) = (job.path.to_string_lossy().to_string(), job.factor, job.av1, job.name);
    let w = a.as_weak();
    crate::lib_net::bg(
        move || r.compress_clip(&path, factor, av1, &|f| pct.store((f.clamp(0.0, 1.0) * 1000.0) as u32, Ordering::Relaxed)),
        move |res| {
            let Some(a) = w.upgrade() else { return };
            let p = JOBS.with(|j| {
                let mut j = j.borrow_mut();
                j.done += 1;
                if let Ok((b, af)) = res {
                    j.ok += 1;
                    j.saved += b as i64 - af as i64;
                    j.last = Some((b, af));
                }
                j.running.take()
            });
            // 26 Nov 2026 (2.0.26, a 352 MB -> 96 MB AV1 copy): the card kept showing 352.1 MB - the file is
            // replaced in place, so read its size / date again (like the player's Replace)
            if res.is_ok() {
                if let (Some(p), Some(l)) = (p.as_ref(), crate::LIB.with(|l| l.borrow().clone())) {
                    if let Some(i) = l.index_of_path(p) {
                        l.reload(i, &l.root());
                    }
                }
            }
            match res {
                Ok(_) if av1 => {
                    if let Some(p) = p {
                        AV1_OF.with(|m| m.borrow_mut().insert(p, true));
                    }
                }
                Ok(_) => {}
                Err(e) => crate::toast(&a, format!("{name}: {e}")),
            }
            lib_changed(&a);
            next_job(&a);
        },
    );
}

/// the player holds the file open (mpv): Windows then refuses to replace it - close it first (not the editor)
fn let_go(a: &AppWindow) -> u64 {
    crate::hover_vid::stop(a);
    if a.get_player_open() && !a.global::<crate::Ed>().get_open() {
        a.global::<Play>().invoke_close();
        250
    } else {
        0
    }
}

/// the card menu's Convert to AV1 / Make smaller / Make much smaller: Echo asks first, then queues it
fn shrink_one(a: &AppWindow, c: Rc<Clip>, what: &str) {
    if c.cloud.is_some() {
        crate::toast(a, "This clip is only in the cloud - download it first");
        return;
    }
    let av1 = what == "av1";
    let factor = match what {
        "third" => 0.33,
        _ => 0.5,
    };
    let (title, msg, btn) = if av1 {
        (
            "Convert this clip to AV1?".to_string(),
            format!("\"{}\" is re-encoded with your graphics card's AV1 encoder and replaced: about half the size, same quality, all audio tracks kept. When you copy or share it, Echo sends an H.264 version.", c.shown),
            "Convert",
        )
    } else {
        (
            "Make this clip smaller?".to_string(),
            format!("\"{}\" is re-encoded at {}% of its quality budget and replaced. Same length, all audio tracks kept.", c.shown, (factor * 100.0f64).round()),
            "Make smaller",
        )
    };
    crate::ask(a, &title, &msg, &[("Cancel", "", ""), (btn, "ok", "delb")], None, "ok", move |a, v, _| {
        if v != "ok" {
            return;
        }
        let wait = let_go(a);
        let w = a.as_weak();
        slint::Timer::single_shot(Duration::from_millis(wait), move || {
            if let Some(a) = w.upgrade() {
                queue_jobs(&a, vec![c], factor, av1);
            }
        });
    });
}

/// Echo's #pickav1: the picked clips (on this PC) to AV1, asked once for all of them
fn av1_picked(a: &AppWindow, lib: &Rc<LibModel>) {
    let mut ids: Vec<usize> = lib.picked.borrow().iter().cloned().collect();
    ids.sort();
    let sel: Vec<Rc<Clip>> = ids.into_iter().filter(|&i| i < lib.len()).map(|i| lib.clip(i)).filter(|c| c.cloud.is_none() && !c.gone.get()).collect();
    if sel.is_empty() {
        crate::toast(a, "Pick clips that are on this PC");
        return;
    }
    let total: u64 = sel.iter().map(|c| c.size).sum();
    let n = sel.len();
    let msg = format!(
        "About {} becomes roughly {}. Each clip is replaced when it's done (same quality, all audio tracks kept); copies and share links still go out as H.264. They run one at a time - you can keep using Echo.",
        library::fmt_size(total),
        library::fmt_size(total / 2)
    );
    crate::ask(a, &format!("Convert {n} clip{} to AV1?", plural(n)), &msg, &[("Cancel", "", ""), ("Convert", "ok", "delb")], None, "ok", move |a, v, _| {
        if v != "ok" {
            return;
        }
        a.invoke_pick_clear();
        let wait = let_go(a);
        let w = a.as_weak();
        slint::Timer::single_shot(Duration::from_millis(wait), move || {
            if let Some(a) = w.upgrade() {
                queue_jobs(&a, sel, 0.5, true);
            }
        });
    });
}

/// the clips a card action works on: the whole selection when the card is part of it, else just that card
fn targets(lib: &LibModel, idx: usize) -> Vec<usize> {
    let p = lib.picked.borrow();
    if p.contains(&idx) && p.len() > 1 {
        let mut v: Vec<usize> = p.iter().cloned().collect();
        v.sort();
        v
    } else {
        vec![idx]
    }
}

/// the card menu's "Move to" list (sidebar order). Called whenever the sidebar is rebuilt.
pub fn fill_folders(a: &AppWindow, lib: &LibModel) {
    let v: Vec<SharedString> = lib.move_targets().into_iter().map(|(f, _)| SharedString::from(f)).collect();
    let l = a.global::<Lib>();
    let cur = l.get_folders();
    use slint::Model;
    if cur.row_count() == v.len() && (0..v.len()).all(|i| cur.row_data(i).as_ref() == Some(&v[i])) {
        return;
    }
    l.set_folders(ModelRc::new(VecModel::from(v)));
}

/// Echo's moveClips: stop previews / close the player on these clips first (Windows os error 32), then move.
pub fn move_ui(a: &AppWindow, lib: &Rc<LibModel>, ids: Vec<usize>, folder: String, sync: Rc<dyn Fn(bool)>) {
    let to = library::clean_folder(&folder);
    let todo: Vec<usize> = ids.into_iter().filter(|&i| i < lib.len() && !lib.clip(i).gone.get() && lib.clip(i).folder != to).collect();
    if todo.is_empty() {
        crate::toast(a, "Already in that folder");
        return;
    }
    // 12 Nov 2026: one of them is being uploaded for a share link right now (Windows won't move an open file): moved
    // once that's done (move_ui again then: the checks above run fresh)
    let busy: Vec<String> = todo.iter().map(|&i| crate::cloud::rel_of(&lib.clip(i))).filter(|r| crate::cloud::clip_busy(r)).collect();
    if !busy.is_empty() {
        let msg = if todo.len() == 1 { "Moving it once its upload is done - the share link keeps working" } else { "Moving them once the upload is done - share links keep working" };
        let lib = lib.clone();
        crate::cloud::when_free(a, busy, msg, move |a| move_ui(a, &lib, todo, folder, sync));
        return;
    }
    // the player (mpv) holds the file: let go of it first
    let wait = if a.get_player_open() && !a.global::<crate::Ed>().get_open() {
        a.global::<Play>().invoke_close();
        250
    } else {
        60
    };
    let (w, lib) = (a.as_weak(), lib.clone());
    let was = crate::undo::before_move(&lib, &todo); // 2.0.2: Undo moves them back
    // the files move on a worker
    let l2 = lib.clone();
    slint::Timer::single_shot(Duration::from_millis(wait), move || l2.move_clips_bg(&todo, &to.clone(), move |n, err| {
        let Some(a) = w.upgrade() else { return };
        if n > 0 {
            lib.clear_picks();
            crate::undo::moved(&a, &lib, was, n, &to, err); // Echo's "Moved N clips to X" + Undo
        } else if let Some(e) = err {
            crate::toast(&a, e);
        }
        lib.refresh();
        sync(true);
    }));
}

/// test hook (11 Nov 2026): ECHO_CARD_SNAP=<folder> - every 1.5 s the window is drawn with take_snapshot (no screen
/// needed: works for a test copy kept off screen) into <folder>/snap.png; a file <folder>/move.txt with "x y" (logical
/// px, window coordinates) moves Slint's pointer there first (card hover without real input), "leave" = pointer out,
/// "key l" presses a key, "drag x y x2 y2" presses at one spot and lets go at another.
fn snap_hook(app: &AppWindow) {
    let Some(dir) = std::env::var_os("ECHO_CARD_SNAP").map(std::path::PathBuf::from) else { return };
    let w = app.as_weak();
    let t = Box::leak(Box::new(slint::Timer::default()));
    t.start(slint::TimerMode::Repeated, Duration::from_millis(1500), move || {
        let Some(a) = w.upgrade() else { return };
        let win = a.window();
        if let Ok(m) = std::fs::read_to_string(dir.join("move.txt")) {
            let _ = std::fs::remove_file(dir.join("move.txt"));
            let v: Vec<f32> = m.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            // 12 Nov 2026: "click x y" / "rclick x y" / "wheel x y dy" too (menus + scrolling without real input)
            let verb = m.split_whitespace().next().unwrap_or("");
            if let ("click" | "rclick", [x, y]) = (verb, &v[..]) {
                use slint::platform::{PointerEventButton as B, WindowEvent as E};
                let (position, button) = (slint::LogicalPosition::new(*x, *y), if verb == "click" { B::Left } else { B::Right });
                win.dispatch_event(E::PointerMoved { position });
                win.dispatch_event(E::PointerPressed { position, button });
                let t0 = std::time::Instant::now();
                win.dispatch_event(E::PointerReleased { position, button });
                eprintln!("click {x} {y}: {:.1} ms", t0.elapsed().as_secs_f64() * 1000.0);
            } else if let ("drag", [x, y, x2, y2]) = (verb, &v[..]) {
                use slint::platform::{PointerEventButton as B, WindowEvent as E};
                let at = |k: f32| slint::LogicalPosition::new(x + (x2 - x) * k, y + (y2 - y) * k);
                win.dispatch_event(E::PointerMoved { position: at(0.0) });
                win.dispatch_event(E::PointerPressed { position: at(0.0), button: B::Left });
                for i in 1..=10 {
                    win.dispatch_event(E::PointerMoved { position: at(i as f32 / 10.0) });
                }
                win.dispatch_event(E::PointerReleased { position: at(1.0), button: B::Left });
            } else if let ("clickshot", [x, y, ms]) = (verb, &v[..]) {
                // 7 Dec 2026: "clickshot x y ms" = a click, then a picture exactly ms later into shot-<ms>.png
                // (what shows in the moment after a click - the 1.5 s pictures miss it)
                use slint::platform::{PointerEventButton as B, WindowEvent as E};
                let position = slint::LogicalPosition::new(*x, *y);
                win.dispatch_event(E::PointerMoved { position });
                win.dispatch_event(E::PointerPressed { position, button: B::Left });
                win.dispatch_event(E::PointerReleased { position, button: B::Left });
                let (w2, d2, ms) = (w.clone(), dir.clone(), *ms as u64);
                slint::Timer::single_shot(Duration::from_millis(ms), move || {
                    let Some(a) = w2.upgrade() else { return };
                    if let Ok(b) = a.window().take_snapshot() {
                        let _ = image::RgbaImage::from_raw(b.width(), b.height(), b.as_bytes().to_vec()).map(|im| im.save(d2.join(format!("shot-{ms}.png"))));
                    }
                });
            } else if let ("key", Some(k)) = (verb, m.split_whitespace().nth(1)) {
                // 12 Dec 2026: "key l" = a key press + release (Home's one-letter keys without real input), "key enter" = Enter
                let text: slint::SharedString = if k == "enter" { "\n" } else { k }.into();
                win.dispatch_event(slint::platform::WindowEvent::KeyPressed { text: text.clone() });
                win.dispatch_event(slint::platform::WindowEvent::KeyReleased { text });
            } else if let ("clickback", [x, y, ms]) = (verb, &v[..]) {
                // "clickback x y ms" = a click, then the mouse's back button exactly ms later
                use slint::platform::{PointerEventButton as B, WindowEvent as E};
                let (position, w2) = (slint::LogicalPosition::new(*x, *y), w.clone());
                win.dispatch_event(E::PointerMoved { position });
                win.dispatch_event(E::PointerPressed { position, button: B::Left });
                win.dispatch_event(E::PointerReleased { position, button: B::Left });
                slint::Timer::single_shot(Duration::from_millis(*ms as u64), move || w2.upgrade().iter().for_each(|a| crate::focus::step(a, true)));
            } else if let ("hover", [x, y]) = (verb, &v[..]) {
                win.dispatch_event(slint::platform::WindowEvent::PointerMoved { position: slint::LogicalPosition::new(*x, *y) });
            } else if let ("twice", [x, y, ms]) = (verb, &v[..]) {
                // "twice x y ms" = two clicks with ms between them
                use slint::platform::{PointerEventButton as B, WindowEvent as E};
                let (position, w2) = (slint::LogicalPosition::new(*x, *y), w.clone());
                let one = move |win: &slint::Window| [E::PointerMoved { position }, E::PointerPressed { position, button: B::Left }, E::PointerReleased { position, button: B::Left }].into_iter().for_each(|e| win.dispatch_event(e));
                one(win);
                slint::Timer::single_shot(Duration::from_millis(*ms as u64), move || w2.upgrade().iter().for_each(|a| one(a.window())));
            } else if let ("step", Some(k)) = (verb, m.split_whitespace().nth(1)) {
                // "step back" / "step forward" = the mouse's side buttons
                crate::focus::step(&a, k == "back");
            } else if let ("size", [w, h]) = (verb, &v[..]) {
                // 13 Nov 2026: "size w h" = window size in physical px (ECHO_OFFSCREEN test copies)
                win.set_size(slint::PhysicalSize::new(*w as u32, *h as u32));
            } else if let ("glide", [x, y, dy]) = (verb, &v[..]) {
                // 30 Nov 2026: a wheel turn through Echo's own glide (what a real mouse wheel does)
                win.dispatch_event(slint::platform::WindowEvent::PointerMoved { position: slint::LogicalPosition::new(*x, *y) });
                crate::glide_push(*x, *y, *dy);
                win.request_redraw();
            } else if let ("wheel", [x, y, dy]) = (verb, &v[..]) {
                let position = slint::LogicalPosition::new(*x, *y);
                win.dispatch_event(slint::platform::WindowEvent::PointerMoved { position });
                win.dispatch_event(slint::platform::WindowEvent::PointerScrolled { position, delta_x: 0.0, delta_y: *dy });
            } else if let [x, y] = v[..] {
                win.dispatch_event(slint::platform::WindowEvent::PointerMoved { position: slint::LogicalPosition::new(x, y) });
            } else if m.trim() == "leave" {
                win.dispatch_event(slint::platform::WindowEvent::PointerExited);
            }
            return; // draw on the next tick (the hover lift / preview have started)
        }
        if let Ok(b) = win.take_snapshot() {
            let tmp = dir.join("snap.tmp.png");
            if image::RgbaImage::from_raw(b.width(), b.height(), b.as_bytes().to_vec()).is_some_and(|im| im.save(&tmp).is_ok()) {
                let _ = std::fs::rename(&tmp, dir.join("snap.png"));
            }
        }
    });
}

/// the clips list's scrollbar asks how high its rows really are (lib_bar.rs)
fn wire_bar(app: &AppWindow) {
    use slint::Model;
    let g = app.global::<crate::ListPos>();
    let w = app.as_weak();
    g.on_top(move |n, card, gap| w.upgrade().map_or(0.0, |a| crate::lib_bar::top(a.get_rows().iter(), n.max(0) as usize, card, gap)));
    let w = app.as_weak();
    g.on_row_at(move |p, card, gap| w.upgrade().map_or(0, |a| crate::lib_bar::row_at(a.get_rows().iter(), p, card, gap) as i32));
}

/// A start into the tray asks once somebody sees the window: the answer is only for menus, and it starts up to six programs (24 Dec 2026)
fn ask_av1(w: slint::Weak<AppWindow>) {
    slint::Timer::single_shot(Duration::from_secs(15), move || {
        let Some(a) = w.upgrade() else { return };
        if !crate::on_screen(&a) {
            return ask_av1(w);
        }
        crate::lib_net::bg(recorder::av1_ready, move |ok| {
            if let Some(a) = w.upgrade() {
                a.global::<Lib>().set_av1_ok(ok);
            }
        });
    });
}

pub fn wire(app: &AppWindow, lib: Rc<LibModel>, sync: Rc<dyn Fn(bool)>) {
    snap_hook(app);
    wire_bar(app);
    wire_clips(app, &lib);
    // Echo's av1_support, 15 s after start like Echo: does this PC's graphics card encode AV1? (a tiny test encode,
    // once) - only then the menus offer "Convert to AV1". rec_core sets AV1_PLAYS (mpv decodes it in hardware).
    {
        ask_av1(app.as_weak());
    }
    {
        // the menu is about to show: how many clips it works on + whether this one is AV1 already
        let (w, lib) = (app.as_weak(), lib.clone());
        app.global::<Lib>().on_menu_open(move |row| {
            let Some(a) = w.upgrade() else { return };
            let l = a.global::<Lib>();
            let gen = MENU_GEN.with(|g| {
                g.set(g.get() + 1);
                g.get()
            });
            let Some(idx) = lib.index_at(row as usize) else {
                l.set_menu_n(1);
                l.set_menu_av1(false);
                return;
            };
            l.set_menu_n(targets(&lib, idx).len() as i32);
            let c = lib.clip(idx);
            // read from the file's header right here (no flash of the wrong rows); ffprobe below only for the rest
            let known = AV1_OF.with(|m| m.borrow().get(&c.path).copied()).or_else(|| {
                let is = c.cloud.is_none().then(|| recorder::av1_from_header(&c.path)).flatten()?;
                AV1_OF.with(|m| m.borrow_mut().insert(c.path.clone(), is));
                Some(is)
            });
            l.set_menu_av1(known.unwrap_or(false));
            if known.is_none() && c.cloud.is_none() {
                let (w, p) = (a.as_weak(), c.path.clone());
                let p2 = p.clone();
                crate::lib_net::bg(
                    move || recorder::is_av1(&p2.to_string_lossy()),
                    move |is| {
                        AV1_OF.with(|m| m.borrow_mut().insert(p, is));
                        if let Some(a) = w.upgrade() {
                            if MENU_GEN.with(|g| g.get()) == gen {
                                a.global::<Lib>().set_menu_av1(is);
                            }
                        }
                    },
                );
            }
        });
    }
    {
        let (w, lib) = (app.as_weak(), lib.clone());
        app.global::<Lib>().on_shrink(move |row, what| {
            let (Some(a), Some(c)) = (w.upgrade(), lib.clip_at(row as usize)) else { return };
            shrink_one(&a, c, what.as_str());
        });
    }
    {
        // several clips picked: the selection bar's actions (Echo's .pickbar), from the right-click menu
        let (w, lib) = (app.as_weak(), lib.clone());
        app.global::<Lib>().on_sel_act(move |what| {
            let Some(a) = w.upgrade() else { return };
            use crate::ed_library::SelAct;
            match SelAct::parse(what.as_str()) {
                Some(SelAct::Combine | SelAct::Delete) => a.invoke_pick_act(what),
                Some(SelAct::Fav) => a.invoke_pick_fav(),
                Some(SelAct::Clear) => a.invoke_pick_clear(),
                Some(SelAct::Av1) => av1_picked(&a, &lib),
                Some(SelAct::Together) => together(&a, &lib),
                Some(SelAct::Montage) => crate::pl_actions::montage_start(&a, &lib),
                None => {}
            }
        });
    }
    // the card being dragged, by its file: a clip saved in the middle of it moves every card by one, and the neighbour was moved
    let dragged: Rc<RefCell<Option<PathBuf>>> = Rc::default();
    {
        let (w, lib) = (app.as_weak(), lib.clone());
        let dragged = dragged.clone();
        app.global::<Lib>().on_drag_start(move |row| {
            let Some(a) = w.upgrade() else { return };
            // a hover preview keeps the file open - Windows then refuses rename / move / delete (Echo: stopPreviews)
            crate::hover_vid::stop(&a);
            let Some(idx) = lib.index_at(row as usize) else { return };
            *dragged.borrow_mut() = Some(lib.clip(idx).path.clone());
            let ids = targets(&lib, idx);
            let label = if ids.len() > 1 { format!("{} clips", ids.len()) } else { lib.clip(idx).shown.clone() };
            a.global::<crate::CDrag>().set_label(label.into());
            a.invoke_ctrl_off();
        });
    }
    {
        let (w, lib, sync) = (app.as_weak(), lib.clone(), sync.clone());
        app.global::<Lib>().on_drop_to(move |row, folder| {
            let Some(a) = w.upgrade() else { return };
            // a hover preview keeps the file open - Windows then refuses rename / move / delete (Echo: stopPreviews)
            crate::hover_vid::stop(&a);
            let picked = dragged.borrow_mut().take();
            let Some(idx) = picked.map_or_else(|| lib.index_at(row as usize), |p| lib.index_of_path(&p)) else { return };
            move_ui(&a, &lib, targets(&lib, idx), folder.to_string(), sync.clone());
        });
    }
    {
        let (w, lib, sync) = (app.as_weak(), lib.clone(), sync.clone());
        app.global::<Lib>().on_move_to(move |row, folder| {
            let Some(a) = w.upgrade() else { return };
            // a hover preview keeps the file open - Windows then refuses rename / move / delete (Echo: stopPreviews)
            crate::hover_vid::stop(&a);
            let Some(idx) = lib.index_at(row as usize) else { return };
            let ids = targets(&lib, idx);
            if folder == "?" {
                let n = ids.len();
                let title = if n == 1 { "Move to a new folder".to_string() } else { format!("Move {n} clips to a new folder") };
                let (lib, sync) = (lib.clone(), sync.clone());
                crate::ask(&a, &title, "A new folder, or a sub-folder like FiveM/Heists.", &[("Cancel", "", ""), ("Move", "ok", "primary")], Some("Name or Folder/Sub"), "ok", move |a, v, text| {
                    if v == "ok" && !library::clean_folder(&text).is_empty() {
                        move_ui(a, &lib, ids, text, sync);
                    }
                });
                return;
            }
            move_ui(&a, &lib, ids, folder.to_string(), sync.clone());
        });
    }
    {
        let (w, lib, sync) = (app.as_weak(), lib.clone(), sync.clone());
        // the clip whose name is edited. A clip saved meanwhile moves every card by one, and the neighbour got the name (23 Dec 2026)
        let from: Rc<RefCell<Option<PathBuf>>> = Rc::default();
        let (l2, f2) = (lib.clone(), from.clone());
        app.global::<Lib>().on_rename_from(move |row| *f2.borrow_mut() = l2.index_at(row as usize).map(|i| l2.clip(i).path.clone()));
        app.global::<Lib>().on_rename(move |row, name| {
            let Some(a) = w.upgrade() else { return };
            // a hover preview keeps the file open - Windows then refuses rename / move / delete (Echo: stopPreviews)
            crate::hover_vid::stop(&a);
            let picked = from.borrow_mut().take();
            let Some(idx) = picked.map_or_else(|| lib.index_at(row as usize), |p| lib.index_of_path(&p)) else { return };
            let c = lib.clip(idx);
            let v = name.trim();
            if v.is_empty() || v == c.name || v == c.shown {
                return;
            }
            // 12 Nov 2026: a share link / upload is sending this clip right now (Windows won't rename an open file):
            // renamed once it's done - the link keeps working
            let (lib, sync, v) = (lib.clone(), sync.clone(), v.to_string());
            let msg = format!("Renaming \"{}\" once its upload is done - the share link keeps working", c.shown);
            crate::cloud::when_free(&a, vec![crate::cloud::rel_of(&c)], &msg, move |a| {
                // the player / editor holds the file: close the player first (not the editor - it has its own project)
                if a.get_player_open() && a.global::<crate::Ed>().get_open() {
                    crate::toast(a, "Close the editor first, then rename the clip");
                    return;
                }
                let reopen = a.get_player_open();
                if reopen {
                    a.global::<Play>().invoke_close();
                }
                let w = a.as_weak();
                // the file rename (it waits up to ~4 s on a locked file) runs on a worker
                let l2 = lib.clone();
                slint::Timer::single_shot(Duration::from_millis(if reopen { 250 } else { 0 }), move || l2.rename_clip_bg(idx, &v, move |res| {
                    let Some(a) = w.upgrade() else { return };
                    match res {
                        Ok(_) => crate::toast(&a, "Renamed"),
                        Err(e) => crate::toast(&a, e),
                    }
                    lib.refresh();
                    sync(false);
                }));
            });
        });
    }
}

// ---------- library clips into one video (16 Dec 2026, logic: ed_library.rs) ----------

thread_local! {
    /// the editor's Media panel: the files behind its rows (a click adds row i)
    static CLIP_ROWS: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
    static CLIP_MODEL: RefCell<Option<Rc<VecModel<EdLib>>>> = const { RefCell::new(None) };
    /// rows' pictures already made small, by file (while the editor is open)
    static CLIP_PICS: RefCell<HashMap<PathBuf, slint::Image>> = RefCell::new(HashMap::new());
    /// bumped by every new list: pictures for an older one are dropped
    static CLIP_GEN: Cell<u64> = const { Cell::new(0) };
}

/// the selection menu's "Edit together": the editor on the oldest picked clip, the others after it
fn together(a: &AppWindow, lib: &Rc<LibModel>) {
    let ids: Vec<usize> = lib.picked.borrow().iter().cloned().collect();
    let clips = crate::ed_library::together_order(ids.iter().map(|i| lib.clip(*i)).collect());
    let Some(first) = clips.first().and_then(|c| lib.index_of_path(&c.path)) else {
        crate::toast(a, "Select clips on this PC to edit together");
        return;
    };
    crate::ed_library::queue(clips.iter().skip(1).map(|c| c.path.clone()).collect());
    a.invoke_pick_clear();
    if let Some(open) = crate::OPEN_EDITOR.with(|o| o.borrow().clone()) {
        open(first);
    }
}

/// edui.rs: the editor finished opening
pub fn after_editor_open(a: &AppWindow) {
    crate::pl_actions::montage_after_open(a);
    let rest = crate::ed_library::take_queue();
    if !rest.is_empty() {
        add_files(a, rest);
    }
}

/// edui.rs: the editor closed
pub fn editor_closed(a: &AppWindow) {
    close_clips(a);
    CLIP_PICS.with(|p| p.borrow_mut().clear());
    crate::ed_library::forget();
}

/// videos (after the video track's end) and sounds (at the playhead) onto the timeline, in this order
pub(crate) fn add_files(a: &AppWindow, files: Vec<PathBuf>) {
    let Some(ff) = crate::sheets::ffmpeg() else {
        crate::toast(a, "Adding files needs ffmpeg (Echo's copy wasn't found)");
        return;
    };
    let w = a.as_weak();
    std::thread::spawn(move || {
        let probed = crate::ed_library::probe_all(&ff, files);
        let _ = slint::invoke_from_event_loop(move || {
            let Some(a) = w.upgrade() else { return };
            let n = probed.len();
            let mut last = None;
            for (p, vw, au, dur) in probed {
                let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
                let r = match dur {
                    Some(d) => crate::edui::with_ed(|e| e.add_media(&p, au, vw > 0, d)).unwrap_or(Err(String::new())),
                    None => Err(format!("{name}: couldn't read it")),
                };
                crate::edui::elog(format!("editor: clip added {} ({})", p.display(), if r.is_ok() { "ok" } else { "failed" }));
                last = Some(r);
            }
            crate::edui::repush(&a);
            match last {
                Some(Ok(_)) if n > 1 => crate::toast(&a, format!("Added {n} clips to the timeline")),
                Some(Ok(m)) | Some(Err(m)) if !m.is_empty() => crate::toast(&a, m),
                _ => {}
            }
        });
    });
}

/// the Media panel for the current search
fn fill_clips(a: &AppWindow, lib: &LibModel) {
    let g = a.global::<EdClips>();
    let open = crate::edui::with_ed(|e| e.clip.clone());
    let clips = crate::ed_library::rows_for(lib.all(), open.as_deref(), g.get_query().as_str());
    let gen = CLIP_GEN.with(|x| {
        x.set(x.get() + 1);
        x.get()
    });
    let mut missing = Vec::new();
    let rows: Vec<EdLib> = clips.iter().enumerate().map(|(i, c)| {
        let pic = CLIP_PICS.with(|p| p.borrow().get(&c.path).cloned());
        if pic.is_none() {
            missing.push((i, c.path.clone(), c.thumb()));
        }
        EdLib { name: c.shown.clone().into(), game: crate::ed_library::game_line(&c.shown, &c.game).into(), when: library::ago(c.mtime).into(), dur: c.dur.map(crate::ed_library::dur_text).unwrap_or_default().into(), has_pic: pic.is_some(), pic: pic.unwrap_or_default() }
    }).collect();
    CLIP_ROWS.with(|r| *r.borrow_mut() = clips.iter().map(|c| c.path.clone()).collect());
    let m = Rc::new(VecModel::from(rows));
    CLIP_MODEL.with(|x| *x.borrow_mut() = Some(m.clone()));
    g.set_rows(ModelRc::from(m));
    g.set_open(true);
    if missing.is_empty() {
        return;
    }
    // the card pictures, made small on a worker, eight rows at a time
    std::thread::spawn(move || {
        for chunk in missing.chunks(8) {
            let done: Vec<_> = chunk.iter().filter_map(|(i, clip, jpg)| crate::ed_library::small_pic(jpg).map(|px| (*i, clip.clone(), px))).collect();
            let gone = slint::invoke_from_event_loop(move || {
                if CLIP_GEN.with(|x| x.get()) != gen {
                    return;
                }
                let Some(m) = CLIP_MODEL.with(|x| x.borrow().clone()) else { return };
                for (i, clip, px) in done {
                    let im = slint::Image::from_rgb8(px);
                    CLIP_PICS.with(|p| p.borrow_mut().insert(clip, im.clone()));
                    if let Some(mut r) = slint::Model::row_data(&*m, i) {
                        r.pic = im;
                        r.has_pic = true;
                        slint::Model::set_row_data(&*m, i, r);
                    }
                }
            });
            if gone.is_err() {
                break;
            }
        }
    });
}

fn close_clips(a: &AppWindow) {
    let g = a.global::<EdClips>();
    let was = g.get_open();
    g.set_open(false);
    // the search box goes away with the focus on it: the editor's keys (Space, arrows) come back
    if was {
        crate::focus::back(a);
    }
    g.set_rows(ModelRc::default());
    CLIP_MODEL.with(|x| *x.borrow_mut() = None);
    CLIP_GEN.with(|x| x.set(x.get() + 1));
}

fn wire_clips(app: &AppWindow, lib: &Rc<LibModel>) {
    let g = app.global::<EdClips>();
    let (w, l) = (app.as_weak(), lib.clone());
    g.on_show(move || {
        if let Some(a) = w.upgrade() {
            a.global::<EdClips>().set_query("".into());
            fill_clips(&a, &l);
        }
    });
    let (w, l) = (app.as_weak(), lib.clone());
    g.on_search(move || {
        if let Some(a) = w.upgrade() {
            fill_clips(&a, &l);
        }
    });
    let w = app.as_weak();
    g.on_close(move || {
        if let Some(a) = w.upgrade() {
            close_clips(&a);
        }
    });
    let w = app.as_weak();
    g.on_from_file(move || {
        if let Some(a) = w.upgrade() {
            close_clips(&a);
            crate::edui::media_pick(&a);
        }
    });
    let w = app.as_weak();
    g.on_add(move |i| {
        let Some(a) = w.upgrade() else { return };
        let file = CLIP_ROWS.with(|r| r.borrow().get(i.max(0) as usize).cloned());
        close_clips(&a);
        if let Some(f) = file {
            add_files(&a, vec![f]);
        }
    });
}
