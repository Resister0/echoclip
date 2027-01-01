//! Home "Inbox" (11 Nov 2026): Home shows ONE clip big - the newest clip not
//! looked at yet ("new") - with a "3 of 5" pager through the new ones, buttons + the clip's details beside it, and
//! "Your games" shelves under it.
//!
//! The clip on show is Home card 0 (`LibModel::set_home(vec![it])`), so every existing Home action (Copy for Discord
//! + its size menu, Share link, Trim / edit straight into the editor, Captions, play, the sharp still, the hover
//! video sized by `HomeState.hero-w`) works on it unchanged.
//!
//! "Seen" (stored in native_ui.json, never in the clips): a time + the names of newer clips already looked at.
//! Everything saved before that time counts as seen; when no new clip is left the time moves up and the names are
//! dropped, so the list stays small. The first start with this Home marks everything older than a day as seen.
//! A clip becomes seen by Keep, Delete, Next / → or by sending / editing / playing it.

#[path = "home_later.rs"]
pub mod later;

use crate::library::{self, Clip, LibModel};
use crate::{AppWindow, HomeState, Play};
use slint::{ComponentHandle, Image, ModelRc, SharedString, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

const KEY_T: &str = "home_seen_t";
const KEY_N: &str = "home_seen";
const KEY_ROOT: &str = "home_seen_root"; //: the clips folder the seen state belongs to
const FIRST_RUN_BACK: u64 = 24 * 3600;

struct Seen {
    t: u64,
    names: HashSet<String>,
}

/// what ffprobe said about a clip's video (None = no video stream / not readable)
#[derive(Clone)]
struct Probe {
    w: u32,
    h: u32,
    fps: f64,
    codec: String,
    /// seconds (the library may not know a new clip's length yet)
    dur: f64,
}

thread_local! {
    static SEEN: RefCell<Option<Seen>> = const { RefCell::new(None) };
    /// the clips folder Home works on (set by fill): another folder = another seen state
    static ROOT: RefCell<String> = const { RefCell::new(String::new()) };
    /// clips looked at during this run: they stay in the "3 of 5" list (as done) while new ones are left
    static RUN: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    /// the clip on show (by name: ids change when the library reloads) + its place in the list
    static CUR: RefCell<String> = const { RefCell::new(String::new()) };
    static CUR_POS: Cell<usize> = const { Cell::new(0) };
    /// the list the pager goes through (clip ids, newest first) + whether those are new clips
    static LIST: RefCell<(Vec<usize>, bool)> = const { RefCell::new((Vec::new(), false)) };
    /// ffprobe results by file (Some(None) = probed, nothing found; missing = not probed yet)
    static DET: RefCell<HashMap<PathBuf, Option<Probe>>> = RefCell::new(HashMap::new());
    static PROBING: RefCell<HashSet<PathBuf>> = RefCell::new(HashSet::new());
    /// shelf pictures by file + its modification time
    static PICS: RefCell<HashMap<PathBuf, (SystemTime, Option<Image>)>> = RefCell::new(HashMap::new());
    /// the last fill's list (clip keys) + whether it was the new clips; None = no fill yet (E14)
    static PREV: RefCell<Option<(HashSet<String>, bool)>> = const { RefCell::new(None) };
    /// when you last paged (← → Keep) - new clips arriving don't move the pager while you page
    static LAST_ACT: Cell<Option<std::time::Instant>> = const { Cell::new(None) };
}

/// clips that arrive while you aren't paging: Home goes to the newest one
pub const PAGING_QUIET: std::time::Duration = std::time::Duration::from_secs(60);

fn secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn with_seen<R>(f: impl FnOnce(&mut Seen) -> R) -> R {
    SEEN.with(|s| {
        let mut s = s.borrow_mut();
        if s.is_none() {
            //: saved for another clips folder (the folder was changed) = start over for this one. A state saved
            // before the folder was stored (no home_seen_root yet) is taken for the current folder.
            let root = ROOT.with(|r| r.borrow().clone());
            let saved_root = crate::lib_fx::ui_get(KEY_ROOT).as_str().map(String::from);
            let same = saved_root.as_deref().is_none_or(|r| r == root);
            let t = crate::lib_fx::ui_get(KEY_T).as_u64().filter(|_| same);
            let names: HashSet<String> = if same {
                crate::lib_fx::ui_get(KEY_N).as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default()
            } else {
                HashSet::new()
            };
            let fresh = t.is_none() || saved_root.is_none();
            let t = t.unwrap_or_else(|| secs(SystemTime::now()).saturating_sub(FIRST_RUN_BACK));
            *s = Some(Seen { t, names });
            if fresh {
                let names: Vec<&String> = s.as_ref().map(|x| x.names.iter().collect()).unwrap_or_default();
                crate::lib_fx::ui_set(KEY_T, serde_json::json!(t));
                crate::lib_fx::ui_set(KEY_ROOT, serde_json::json!(root));
                crate::lib_fx::ui_set(KEY_N, if names.is_empty() { serde_json::Value::Null } else { serde_json::json!(names) });
            }
        }
        f(s.as_mut().unwrap())
    })
}

fn save_seen() {
    with_seen(|s| {
        let mut v: Vec<&String> = s.names.iter().collect();
        v.sort();
        crate::lib_fx::ui_set(KEY_T, serde_json::json!(s.t));
        crate::lib_fx::ui_set(KEY_ROOT, serde_json::json!(ROOT.with(|r| r.borrow().clone())));
        crate::lib_fx::ui_set(KEY_N, if v.is_empty() { serde_json::Value::Null } else { serde_json::json!(v) });
    });
}

/// clips that can be "new": real clips saved by Echo on this PC (not edited copies you made, not cloud-only
/// clips from another PC, not sound files)
fn can_be_new(c: &Clip) -> bool {
    !c.edited && !c.sound && c.cloud.is_none() && !c.gone.get()
}

/// a clip's key in the seen list and this run's list: "p:" + its place in the clips folder ("p:Valorant/Clip 1.mp4").
/// 11 Nov 2026: by name, two clips with one file name in two folders were one - seeing one hid the other.
fn key(c: &Clip) -> String {
    let file = c.path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| c.name.clone());
    if c.folder.is_empty() { format!("p:{file}") } else { format!("p:{}/{file}", c.folder) }
}

fn is_seen(c: &Clip) -> bool {
    // a bare name (no "p:") was saved by an older Echo: it still counts for clips of that name, until the list is
    // cleared (no new clip left)
    with_seen(|s| secs(c.mtime) <= s.t || s.names.contains(&key(c)) || s.names.contains(&c.name))
}

/// not looked at since it was saved (Home's "new since you last looked", the library's NEW tag)
pub fn is_new(c: &Clip) -> bool {
    can_be_new(c) && !is_seen(c)
}

/// mark one clip seen (and remember it for this run's list). Saves at once (a tiny file).
fn mark_seen(lib: &LibModel, idx: usize) {
    let c = lib.clip(idx);
    if !is_new(&c) {
        return;
    }
    with_seen(|s| {
        s.names.insert(key(&c));
    });
    RUN.with(|r| r.borrow_mut().insert(key(&c)));
    // no new clip left: move the time up to the newest clip and forget the names (keeps the file small)
    let all = lib.all();
    if !all.iter().any(|c| is_new(c)) {
        let newest = all.iter().map(|c| secs(c.mtime)).max().unwrap_or(0);
        with_seen(|s| {
            s.t = s.t.max(newest);
            s.names.clear();
        });
    }
    save_seen();
}

/// the pager's list (clip ids, newest first) and whether it is the new clips (else: every clip, newest first)
fn build_list(lib: &LibModel) -> (Vec<usize>, bool) {
    let n = lib.len();
    let mut ids: Vec<usize> = (0..n).filter(|&i| !lib.clip(i).gone.get()).collect();
    ids.sort_by(|&a, &b| lib.clip(b).mtime.cmp(&lib.clip(a).mtime).then(b.cmp(&a)));
    let any_new = ids.iter().any(|&i| is_new(&lib.clip(i)));
    if !any_new {
        RUN.with(|r| r.borrow_mut().clear());
        return (ids, false);
    }
    let run = RUN.with(|r| r.borrow().clone());
    let list: Vec<usize> = ids
        .into_iter()
        .filter(|&i| {
            let c = lib.clip(i);
            is_new(&c) || run.contains(&key(&c))
        })
        .collect();
    (list, true)
}

/// the clip on show: the remembered one if it is still in the list, else (new clips) the first new one from where it
/// was, else the one now at its old place
fn pick_current(lib: &LibModel, list: &[usize], new_mode: bool) -> Option<usize> {
    if list.is_empty() {
        return None;
    }
    let cur = CUR.with(|c| c.borrow().clone());
    // by full path, not name: two clips can share a file name (a copy in another folder) - matching by name sent the
    // pager back to the first one, so Next stopped there ("25 of 34", 11 Nov 2026)
    if let Some(p) = list.iter().position(|&i| lib.clip(i).path.to_string_lossy() == cur) {
        return Some(p);
    }
    let from = CUR_POS.with(|p| p.get()).min(list.len() - 1);
    if new_mode {
        let unseen = |p: &usize| is_new(&lib.clip(list[*p]));
        if let Some(p) = (from..list.len()).find(unseen).or_else(|| (0..from).find(unseen)) {
            return Some(p);
        }
    }
    Some(if cur.is_empty() { 0 } else { from })
}

fn set_current(lib: &LibModel, list: &[usize], pos: usize) {
    if let Some(&i) = list.get(pos) {
        CUR.with(|c| *c.borrow_mut() = lib.clip(i).path.to_string_lossy().to_string());
        CUR_POS.with(|p| p.set(pos));
    }
}

/// most clips "Up next" can show under Clip details (it shows as many as fit the panel)
const UP_NEXT_MAX: usize = 12;

/// Home's cards: the clip on show, then "Up next" (29 Nov 2026):
/// the clips the pager goes to next - in a list of new clips the still-new ones after it (then from the top, like
/// Next), in the list of all clips the next older ones. A short list of new clips carries on with the latest other
/// clips, so the panel stays full.
fn with_up_next(lib: &LibModel, list: &[usize], p: usize, new_mode: bool) -> Vec<usize> {
    let mut v = vec![list[p]];
    let order = (p + 1..list.len()).chain(0..p);
    for k in order {
        if v.len() > UP_NEXT_MAX {
            break;
        }
        if !new_mode && k < p {
            break; // the list of all clips doesn't wrap around
        }
        if !new_mode || is_new(&lib.clip(list[k])) {
            v.push(list[k]);
        }
    }
    if new_mode && v.len() <= UP_NEXT_MAX {
        let mut ids: Vec<usize> = (0..lib.len()).filter(|&i| !lib.clip(i).gone.get() && !v.contains(&i)).collect();
        ids.sort_by(|&a, &b| lib.clip(b).mtime.cmp(&lib.clip(a).mtime).then(b.cmp(&a)));
        v.extend(ids.into_iter().take(UP_NEXT_MAX + 1 - v.len()));
    }
    v
}

/// the clip on show (clip id)
pub fn current(lib: &LibModel) -> Option<usize> {
    lib.index_at(library::HOME_BASE)
}

/// Home's data: the clip on show (as card 0), label, pager, details, shelves. Cheap; ffprobe runs on a thread once
/// per file. `refill` is called when a probe finished (it fills Home again).
pub fn fill(a: &AppWindow, lib: &Rc<LibModel>, refill: Rc<dyn Fn()>) {
    // a slow Home (it felt laggy the first time after a while) shows in the log with where the time went
    let t0 = std::time::Instant::now();
    later::fills(refill);
    //: the clips folder changed (Settings) -> its own seen state; this run's list starts over
    let root = lib.root().to_string_lossy().to_string();
    if ROOT.with(|r| *r.borrow() != root) {
        ROOT.with(|r| *r.borrow_mut() = root);
        SEEN.with(|s| *s.borrow_mut() = None);
        RUN.with(|r| r.borrow_mut().clear());
        CUR.with(|c| c.borrow_mut().clear());
        CUR_POS.with(|p| p.set(0));
        PREV.with(|p| *p.borrow_mut() = None);
    }
    let (list, new_mode) = build_list(lib);
    let keys: HashSet<String> = list.iter().map(|&i| key(&lib.clip(i))).collect();
    if let Some((prev_keys, prev_new)) = PREV.with(|p| p.borrow_mut().take()) {
        //: the new clips ran out without Keep / → (the last one deleted or moved): back to the latest clip, as
        // after Keep on the last one - was: the old place in the list of all clips ("YOUR CLIPS · 2 of 12")
        // (only when the clip on show left the list - Copy / Share on the last new clip keep it on show)
        let cur = CUR.with(|c| c.borrow().clone());
        let cur_gone = !list.iter().any(|&i| lib.clip(i).path.to_string_lossy() == cur);
        let ran_out = prev_new && !new_mode && cur_gone;
        // new clips arrived (saved while Echo sat in the back): start at the newest one - was: the pager stayed
        // on the first one that came in ("3 of 3" = the oldest). Not while you are paging.
        let quiet = LAST_ACT.with(|t| t.get().is_none_or(|t| t.elapsed() > PAGING_QUIET));
        let came = new_mode && keys.iter().any(|k| !prev_keys.contains(k));
        let arrived = new_mode && later::now(came, !quiet || a.global::<Play>().get_inline_active());
        if ran_out || arrived {
            CUR.with(|c| c.borrow_mut().clear());
            CUR_POS.with(|p| p.set(0));
        }
    }
    PREV.with(|p| *p.borrow_mut() = Some((keys, new_mode)));
    let pos = pick_current(lib, &list, new_mode);
    let h = a.global::<HomeState>();
    match pos {
        Some(p) => {
            set_current(lib, &list, p);
            lib.set_home(with_up_next(lib, &list, p, new_mode));
        }
        None => lib.set_home(vec![]),
    }
    LIST.with(|l| *l.borrow_mut() = (list.clone(), new_mode));
    let pos = pos.unwrap_or(0);
    h.set_new_mode(new_mode);
    h.set_test_hover(std::env::var_os("ECHO_HOME_HOVER").is_some());
    h.set_label(
        if new_mode {
            "NEW SINCE YOU LAST LOOKED"
        } else if pos == 0 {
            "YOUR LATEST CLIP"
        } else {
            "YOUR CLIPS"
        }
        .into(),
    );
    h.set_pos(pos as i32);
    h.set_count(list.len() as i32);
    h.set_can_prev(pos > 0);
    h.set_can_next(pos + 1 < list.len() || (new_mode && list.iter().any(|&i| is_new(&lib.clip(i)))));
    // dots (only for a short list of new clips): 0 = done, 1 = on show, 2 = still new
    let dots: Vec<i32> = if new_mode && list.len() <= 12 {
        list.iter().enumerate().map(|(k, &i)| if k == pos { 1 } else if is_new(&lib.clip(i)) { 2 } else { 0 }).collect()
    } else {
        vec![]
    };
    h.set_dots(ModelRc::new(VecModel::from(dots)));
    let t1 = t0.elapsed();
    if let Some(i) = current(lib) {
        details(a, lib, i);
    }
    let t2 = t0.elapsed();
    shelves(a, lib);
    let t3 = t0.elapsed();
    if t3.as_millis() > 150 {
        crate::log_to(
            &mut Vec::new(),
            format!("home: filled in {} ms (list {} ms, clip details {} ms, game cards {} ms)", t3.as_millis(), t1.as_millis(), (t2 - t1).as_millis(), (t3 - t2).as_millis()),
        );
    }
}

/// another video took this clip's place (Replace): its length, size and format are asked again. Home kept showing the old ones
pub fn new_file(path: &std::path::Path) {
    DET.with(|d| d.borrow_mut().remove(path));
    later::fill();
}

fn details(a: &AppWindow, lib: &LibModel, idx: usize) {
    let c = lib.clip(idx);
    let h = a.global::<HomeState>();
    let probe = DET.with(|d| d.borrow().get(&c.path).cloned());
    let local = c.cloud.is_none() || c.path.exists();
    if probe.is_none() && local {
        start_probe(c.path.clone());
    }
    let waiting = probe.is_none() && local;
    let p = probe.flatten();
    let dash = if waiting { "…" } else { "-" };
    let dur = c.dur.or(p.as_ref().map(|p| p.dur).filter(|d| *d > 0.0)).map(library::fmt_dur).unwrap_or_else(|| dash.into());
    let size = library::fmt_size(c.size);
    let ext = c.path.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default();
    let res = p.as_ref().filter(|p| p.w > 0).map(|p| format!("{} × {}", p.w, p.h)).unwrap_or_else(|| dash.into());
    let fps = p.as_ref().filter(|p| p.fps > 0.5).map(|p| format!("{} fps", fps_text(p.fps))).unwrap_or_else(|| dash.into());
    let fmt = match p.as_ref().map(|p| codec_text(&p.codec)) {
        Some(cd) if !cd.is_empty() && !ext.is_empty() => format!("{ext} ({cd})"),
        _ if !ext.is_empty() => ext.clone(),
        _ => dash.into(),
    };
    let folder = if c.folder.is_empty() { crate::i18n::tr("Clips folder") } else { c.folder.rsplit('/').next().unwrap_or(&c.folder).to_string() };
    let pic = p.as_ref().filter(|p| p.h > 0).map(|p| format!("{} · {} fps", res_short(p.w, p.h), fps_text(p.fps))).unwrap_or_else(|| dash.into());
    let rows_l = ["Duration", "Size", "Resolution", "Frame rate", "Format", "Folder"];
    let rows_v = [dur.clone(), size.clone(), res, fps, fmt.clone(), folder.clone()];
    let short_l = ["Length", "Picture", "Format", "Folder"];
    let short_v = [format!("{dur} · {size}"), pic, fmt, folder];
    let ss = |v: &[&str]| ModelRc::new(VecModel::from(v.iter().map(|s| SharedString::from(*s)).collect::<Vec<_>>()));
    let so = |v: &[String]| ModelRc::new(VecModel::from(v.iter().map(|s| SharedString::from(s.as_str())).collect::<Vec<_>>()));
    h.set_det_l(ss(&rows_l));
    h.set_det_v(so(&rows_v));
    h.set_det_sl(ss(&short_l));
    h.set_det_sv(so(&short_v));
    // "FiveM · 32 min ago" under the title. The age by itself: as one text "{} hours ago" took the game's name with it ("vor FiveM · 3 Std.")
    let game = c.game.split('/').next().unwrap_or("").to_string();
    h.set_hero_meta([game, crate::i18n::tr(&library::ago(c.mtime))].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ").into());
}

///: ffprobe's AVERAGE frame rate of a 60 fps recording is often 59.6-59.9 (uneven frames): show the usual rate
/// it was recorded at when it is within 2 % of one (59.94 / 29.97 shown as 60 / 30, like games do), else the number
pub fn fps_text(f: f64) -> String {
    const STD: [f64; 12] = [23.976, 24.0, 25.0, 29.97, 30.0, 48.0, 50.0, 59.94, 60.0, 120.0, 144.0, 240.0];
    let near = STD.iter().copied().filter(|s| (f - s).abs() / s < 0.02).min_by(|a, b| (f - a).abs().total_cmp(&(f - b).abs()));
    match near {
        Some(s) if (s - 23.976).abs() < 0.001 => "23.976".into(),
        Some(s) => format!("{:.0}", s.round()),
        None if (f - f.round()).abs() < 0.05 => format!("{:.0}", f.round()),
        None => format!("{f:.2}"),
    }
}

pub fn res_short(w: u32, h: u32) -> String {
    let s = w.min(h);
    match s {
        2160 => "4K".into(),
        0 => "-".into(),
        _ => format!("{s}p"),
    }
}

fn codec_text(c: &str) -> String {
    match c {
        "h264" => "H.264".into(),
        "hevc" | "h265" => "HEVC".into(),
        "av1" => "AV1".into(),
        "vp9" => "VP9".into(),
        "" => String::new(),
        x => x.to_uppercase(),
    }
}

fn start_probe(path: PathBuf) {
    if !PROBING.with(|p| p.borrow_mut().insert(path.clone())) {
        return;
    }
    std::thread::spawn(move || {
        // looked up here, not on the UI thread: the first lookup runs 'ffmpeg -version' (200-300 ms on Home's first fill)
        let Some(ff) = crate::sheets::ffmpeg() else {
            let _ = slint::invoke_from_event_loop(move || {
                DET.with(|d| d.borrow_mut().insert(path.clone(), None));
                PROBING.with(|p| p.borrow_mut().remove(&path));
            });
            return;
        };
        let o = crate::edrender::hidden_cmd(&crate::edrender::ffprobe(&ff))
            .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=codec_name,width,height,avg_frame_rate:format=duration", "-of", "default=nw=1"])
            .arg(&path)
            .stdin(std::process::Stdio::null())
            .output();
        let mut p = Probe { w: 0, h: 0, fps: 0.0, codec: String::new(), dur: 0.0 };
        if let Ok(o) = o {
            for l in String::from_utf8_lossy(&o.stdout).lines() {
                let Some((k, v)) = l.split_once('=') else { continue };
                match k.trim() {
                    "codec_name" => p.codec = v.trim().to_string(),
                    "width" => p.w = v.trim().parse().unwrap_or(0),
                    "height" => p.h = v.trim().parse().unwrap_or(0),
                    "duration" => p.dur = v.trim().parse().unwrap_or(0.0),
                    "avg_frame_rate" => {
                        let (n, d) = v.trim().split_once('/').unwrap_or((v.trim(), "1"));
                        let (n, d) = (n.parse::<f64>().unwrap_or(0.0), d.parse::<f64>().unwrap_or(0.0));
                        p.fps = if d > 0.0 { n / d } else { 0.0 };
                    }
                    _ => {}
                }
            }
        }
        let found = (p.w > 0 || !p.codec.is_empty()).then_some(p);
        let _ = slint::invoke_from_event_loop(move || {
            DET.with(|d| d.borrow_mut().insert(path.clone(), found));
            PROBING.with(|p| p.borrow_mut().remove(&path));
            // fill Home again (the details show up); only if Home still shows this clip is not checked: a refill is cheap
            later::fill();
        });
    });
}

/// "Your games": every top folder with clips (the library's FOLDERS list), the most recently played first, each with
/// its icon, "N clips · size" and its newest 1-3 pictures. Open = the library on that folder.
fn shelves(a: &AppWindow, lib: &LibModel) {
    let h = a.global::<HomeState>();
    let all = lib.all();
    struct Sh {
        id: String,
        name: String,
        sub: String,
        icon: Option<Image>,
        newest: SystemTime,
        pics: Vec<Image>,
        game: bool,
    }
    // which top folders are games - Echo detected the game (games.json), it has a game icon, a game's clips go
    // there (folder_alias), or Echo named its clips after it ("FiveM 2026-11-08 ..."). Others ("Mixed", "escape") are
    // plain folders: a folder icon and "folder · N clips", like a game shelf.
    let games: HashSet<String> = library::json_cached(&crate::settings::path().with_file_name("games.json"))
        .and_then(|v| v.as_object().map(|m| m.keys().map(|k| k.to_lowercase()).collect()))
        .unwrap_or_default();
    let alias: HashSet<String> = library::echo_settings()
        .and_then(|v| v.get("folder_alias").and_then(|m| m.as_object().map(|m| m.values().filter_map(|x| x.as_str().map(|s| s.to_lowercase())).collect())))
        .unwrap_or_default();
    let mut out: Vec<Sh> = vec![];
    for n in lib.nav_items().into_iter().filter(|n| n.id.starts_with("game:") && n.depth == 0) {
        let f = n.folder.to_string();
        let mut clips: Vec<&Rc<Clip>> = all.iter().filter(|c| c.game == f || c.folder == f || c.folder.starts_with(&format!("{f}/"))).collect();
        if clips.is_empty() {
            continue;
        }
        clips.sort_by(|x, y| y.mtime.cmp(&x.mtime));
        let bytes: u64 = clips.iter().map(|c| c.size).sum();
        let k = clips.len();
        // the card shows one picture (the newest clip's); decoding three per card tripled the wait
        let pics: Vec<Image> = clips.iter().filter_map(|c| pic(&c.thumb())).take(1).collect();
        let fl = f.to_lowercase();
        // "<folder> 2026-..." = a clip Echo named after this game
        let named = |c: &&Rc<Clip>| {
            let nl = c.name.to_lowercase();
            nl.strip_prefix(&fl).is_some_and(|rest| rest.starts_with(" 20") && rest.chars().nth(5).is_some_and(|d| d == '-'))
        };
        let game = n.game_img || games.contains(&fl) || alias.contains(&fl) || clips.iter().any(named);
        let many = format!("{k} clip{}", if k == 1 { "" } else { "s" });
        out.push(Sh {
            id: n.id.to_string(),
            name: n.label.to_string(),
            sub: if game { format!("{many} · {}", library::fmt_size(bytes)) } else { format!("folder · {many}") },
            icon: n.has_img.then(|| n.img.clone()),
            newest: clips[0].mtime,
            pics,
            game,
        });
    }
    // games first (most recently played first), then plain folders (newest first)
    out.sort_by(|x, y| y.game.cmp(&x.game).then(y.newest.cmp(&x.newest)));
    let s = |v: Vec<String>| ModelRc::new(VecModel::from(v.into_iter().map(SharedString::from).collect::<Vec<_>>()));
    h.set_sh_id(s(out.iter().map(|x| x.id.clone()).collect()));
    h.set_sh_name(s(out.iter().map(|x| x.name.clone()).collect()));
    h.set_sh_sub(s(out.iter().map(|x| x.sub.clone()).collect()));
    h.set_sh_has_icon(ModelRc::new(VecModel::from(out.iter().map(|x| x.icon.is_some()).collect::<Vec<_>>())));
    h.set_sh_icon(ModelRc::new(VecModel::from(out.iter().map(|x| x.icon.clone().unwrap_or_default()).collect::<Vec<_>>())));
    h.set_sh_initial(s(out.iter().map(|x| x.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()).collect()));
    h.set_sh_game(ModelRc::new(VecModel::from(out.iter().map(|x| x.game).collect::<Vec<_>>())));
    //: when they don't all fit, the last place says "+N more" with the names from that place on
    // (sh-tail[i] = the names of shelves i.. joined)
    let tail: Vec<String> = (0..out.len()).map(|i| out[i..].iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(" · ")).collect();
    h.set_sh_tail(s(tail));
    // three pictures per shelf, flattened (a missing one = an empty image; sh-npics says how many are real)
    h.set_sh_npics(ModelRc::new(VecModel::from(out.iter().map(|x| x.pics.len() as i32).collect::<Vec<_>>())));
    let mut flat: Vec<Image> = vec![];
    for x in &out {
        for k in 0..3 {
            flat.push(x.pics.get(k).cloned().unwrap_or_default());
        }
    }
    h.set_sh_pics(ModelRc::new(VecModel::from(flat)));
}

fn pic(p: &std::path::Path) -> Option<Image> {
    let t = std::fs::metadata(p).and_then(|m| m.modified()).ok()?;
    if let Some((t0, img)) = PICS.with(|c| c.borrow().get(p).cloned()) {
        if t0 == t {
            return img;
        }
    }
    let img = library::decode(p).map(Image::from_rgb8);
    PICS.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 64 {
            c.clear();
        }
        c.insert(p.to_path_buf(), (t, img.clone()));
    });
    img
}

/// Home's own actions (main.rs passes on what it doesn't handle). Returns true if Home must be filled again.
pub fn act(a: &AppWindow, lib: &Rc<LibModel>, what: &str) -> bool {
    let (list, new_mode) = LIST.with(|l| l.borrow().clone());
    let pos = CUR_POS.with(|p| p.get());
    let cur = current(lib);
    if matches!(what, "prev" | "next" | "keep") {
        LAST_ACT.with(|t| t.set(Some(std::time::Instant::now())));
    }
    match what {
        "prev" => {
            if pos > 0 && pos - 1 < list.len() {
                set_current(lib, &list, pos - 1);
            }
            true
        }
        "next" | "keep" => {
            let Some(i) = cur else { return false };
            // "keep": main.rs has already starred it (the same toggle as a card's star: toast + sidebar counts)
            mark_seen(lib, i);
            // the next clip: in a list of new clips the next still-new one after this (else from the top); when none
            // is left Home goes back to the latest clip; in the list of all clips simply the next older one
            if new_mode {
                let still = |k: &usize| is_new(&lib.clip(list[*k]));
                match ((pos + 1)..list.len()).find(still).or_else(|| (0..pos).find(still)) {
                    Some(k) => set_current(lib, &list, k),
                    None => {
                        CUR.with(|c| c.borrow_mut().clear());
                        CUR_POS.with(|p| p.set(0));
                    }
                }
            } else if pos + 1 < list.len() {
                set_current(lib, &list, pos + 1);
            }
            true
        }
        // a clip in "Up next" (Home card k) becomes the clip on show; false = not in the list of all clips either
        // (main.rs then opens it in the player)
        w if w.starts_with("up:") => {
            let Some(i) = w[3..].parse::<usize>().ok().and_then(|k| lib.index_at(library::HOME_BASE + k)) else { return false };
            match list.iter().position(|&x| x == i) {
                Some(q) => {
                    LAST_ACT.with(|t| t.set(Some(std::time::Instant::now())));
                    set_current(lib, &list, q);
                    true
                }
                // 7 Dec 2026: an older clip after the new ones joins the list (like a clip seen this run) and shows on
                // Home as well - it opened the full player, so one list had two players
                None if new_mode => {
                    LAST_ACT.with(|t| t.set(Some(std::time::Instant::now())));
                    let c = lib.clip(i);
                    RUN.with(|r| r.borrow_mut().insert(key(&c)));
                    CUR.with(|x| *x.borrow_mut() = c.path.to_string_lossy().to_string());
                    true
                }
                None => false,
            }
        }
        "del" => {
            if let Some(i) = cur {
                crate::lib_del::delete_ui(a, lib.clone(), vec![i]);
            }
            false
        }
        _ => false,
    }
}

/// you did something with the clip on show (sent it, made a link, opened it): it isn't new any more
/// a clip played anywhere (Library, player) has been looked at: not new on Home any more
pub fn seen_idx(lib: &LibModel, idx: usize) {
    if idx < lib.len() {
        mark_seen(lib, idx);
    }
}

/// 11 Nov 2026: the clip `idx` is about to be rewritten in place (player Trim > Replace): the new file gets a
/// new date, which made an old, already seen clip "NEW SINCE YOU LAST LOOKED" again. Call BEFORE the library reloads
/// it (its old date still decides whether it was seen); a seen clip stays seen under its place in the folder.
pub fn keep_seen(lib: &LibModel, idx: usize) {
    if idx >= lib.len() {
        return;
    }
    let c = lib.clip(idx);
    if !can_be_new(&c) || is_new(&c) {
        return;
    }
    with_seen(|s| {
        s.names.insert(key(&c));
    });
    save_seen();
}

/// a button on a clip card: on Home's picture everything but the star counts as looking at the clip on show (11 Nov
/// 2026); on a Library card, sending or editing it does (7 Dec 2026: a clip copied to Discord from the Library still
/// said "NEW SINCE YOU LAST LOOKED" on Home)
pub fn card_act(lib: &LibModel, row: usize, what: &str) {
    if row >= library::HOME_BASE {
        if what != "fav" {
            touched(lib);
        }
    } else if what.starts_with("copy") || matches!(what, "link" | "cloud" | "edit" | "cap") {
        if let Some(i) = lib.index_at(row) {
            seen_idx(lib, i);
        }
    }
}

pub fn touched(lib: &LibModel) {
    LAST_ACT.with(|t| t.set(Some(std::time::Instant::now())));
    if let Some(i) = current(lib) {
        mark_seen(lib, i);
    }
}

/// open the library on a shelf's folder
pub fn open_shelf(a: &AppWindow, id: &str) {
    a.invoke_pick_filter(id.into());
}

// ---------- a Community clip ----------
/// The window side of an open clip: its player, asking for it and its comments, and everything that is pressed on its page.
pub mod clip {
    use crate::copy::home::{refresh, sign_in, swap, token, SITE};
    use crate::community::clip::{self, chat, clock, door, full, parse, Press, Stop};
    use crate::community::play::{Do, Now, Player};
    use crate::community::state::{with, CLIP};
    use crate::community::turns::{self, After};
    use crate::community::{clip_draw, draw, onscreen};
    use crate::hover_vid::shown;
    use crate::i18n::tr;
    use crate::{AppWindow, Cc, CcSaid, CcSide, Play};
    use serde_json::{json, Value};
    use slint::{ComponentHandle, Model, VecModel};
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::time::Instant;

    thread_local! {
        static ON: RefCell<Option<Player>> = const { RefCell::new(None) };
        /// one more with every clip: an answer or a picture of the one before is dropped
        static GEN: Cell<u64> = const { Cell::new(0) };
        static SAID: Rc<VecModel<CcSaid>> = Rc::default();
        /// the player was let go while the window was hidden, at this second
        static SLEPT: Cell<Option<f64>> = const { Cell::new(None) };
        static HOLD: RefCell<clip::Hold> = RefCell::default();
    }

    /// the server's word for a clip that was taken down or never was on the page
    const GONE: &str = "This clip isn't public";

    fn go(d: Do) {
        ON.with(|p| if let Some(p) = p.borrow().as_ref() { p.go(d) });
    }
    fn still(gen: u64) -> bool {
        GEN.with(|g| g.get()) == gen
    }

    pub fn wire(a: &AppWindow) {
        crate::hover_vid::feed::setup(a);
        a.global::<crate::Emo>().on_find(|t| crate::pl_sticker::over(&t));
        super::suggest::wire(a);
        let g = a.global::<Cc>();
        g.set_said(SAID.with(|s| s.clone()).into());
        let w = a.as_weak();
        g.on_act(move |what, arg| {
            if let (Some(a), Some(x)) = (w.upgrade(), parse(&what, &arg)) {
                press(&a, x);
            }
        });
        let w = a.as_weak();
        g.on_seek(move |f, rough| {
            if let Some(a) = w.upgrade() {
                let g = a.global::<Cc>();
                let to = (f * g.get_dur()) as f64;
                g.set_at(f);
                g.set_now(clock(to).into());
                // like on the website: it stands still while the line is dragged and plays on after it
                if rough && HOLD.with(|h| h.borrow_mut().grab(!g.get_paused() && !g.get_ended())) {
                    go(Do::Pause(true));
                }
                go(Do::Seek(to, rough));
                if !rough && HOLD.with(|h| h.borrow_mut().drop_at(to, Instant::now())) {
                    go(Do::On);
                }
            }
        });
        let w = a.as_weak();
        g.on_wide(move |px, round| {
            if let Some(a) = w.upgrade() {
                let real = a.window().scale_factor();
                go(Do::Wide((px * real) as u32, (round * real) as u32));
                go(Do::Screen(crate::hdr_home::screen_hz(&a)));
            }
        });
        g.on_sight(|on| {
            SIGHT.set(on);
            go(Do::Sight(on));
        });
    }

    /// starts playing it at once and asks what it is meanwhile
    pub fn open(a: &AppWindow, id: &str) {
        if ON.with(|p| p.borrow().is_some()) && with(|s| s.watch.id == id) {
            return;
        }
        let gen = GEN.with(|g| g.replace(g.get() + 1) + 1);
        with(|s| {
            s.watch.open(id);
            s.watch.played.insert(id.into());
            s.came(CLIP, true);
        });
        let g = a.global::<Cc>();
        g.set_has_frame(false);
        shown::clear(a, onscreen::Place::Page);
        for f in [Cc::set_paused, Cc::set_ended, Cc::set_failed, Cc::set_held, Cc::set_has_next, Cc::set_sending] {
            f(&g, false);
        }
        g.set_wait(true);
        g.set_at(0.0);
        g.set_ahead(0.0);
        g.set_now(clock(0.0).into());
        HOLD.with(|h| *h.borrow_mut() = Default::default());
        // the speed that was picked last, also after a restart
        let speed = with(|s| {
            s.watch.speed = s.watch.speed.or_else(|| crate::lib_fx::ui_get("community_speed").as_f64().filter(|v| (0.1..=4.0).contains(v)));
            s.watch.speed()
        });
        g.set_speed(speed as f32);
        g.set_talk("".into());
        g.set_talk_missing(false); // the clip before may have had none to load
        g.set_draft("".into());
        g.set_reply("".into());
        g.set_answer("".into());
        SAID.with(|s| s.set_vec(vec![]));
        SLEPT.set(None);
        // back from the Library or Settings: it stands where it was
        let from = with(|s| s.left_at.take()).filter(|l| l.0 == id).map(|l| l.1);
        begin(a, gen, from.unwrap_or(0.0));
        if from.is_some() { go(Do::Pause(true)) }
        load(a);
    }

    thread_local!(static SIGHT: std::cell::Cell<bool> = const { std::cell::Cell::new(true) });

    fn begin(a: &AppWindow, gen: u64, from: f64) {
        let w = a.as_weak();
        let p = Player::start(move || {
            let _ = w.upgrade_in_event_loop(move |a| frame(&a, gen));
        });
        crate::uistall::mark("a Community clip opened");
        onscreen::begins();
        let (id, speed) = with(|s| (s.watch.id.clone(), s.watch.speed()));
        p.go(Do::Sight(SIGHT.get()));
        p.go(Do::Screen(crate::hdr_home::screen_hz(a)));
        p.go(Do::Volume(volume(a)));
        p.go(Do::Speed(speed));
        p.go(Do::From(from));
        p.go(Do::Load(format!("{}/s/{id}.mp4", crate::lib_net::ec_api())));
        ON.with(|x| *x.borrow_mut() = Some(p));
    }

    /// the window was hidden for a while: the player and its picture go from memory, `beat` brings them back where it was
    pub fn rest() {
        let Some(p) = ON.with(|p| p.borrow_mut().take()) else { return };
        SLEPT.set(Some(p.take().1.at));
        if let Some(a) = crate::UI.with(|u| u.borrow().as_ref().and_then(|w| w.upgrade())) {
            a.global::<Cc>().set_has_frame(false);
            shown::clear(&a, onscreen::Place::Page);
        }
    }

    pub fn stop(a: &AppWindow) {
        let at = ON.with(|p| p.borrow_mut().take()).map(|p| p.take().1).map(|n| if n.end { 0.0 } else { n.at });
        let Some(at) = at.or(SLEPT.take()) else { return };
        if a.get_view() != "home" { with(|s| s.left_at = Some((s.watch.id.clone(), at))) }
        GEN.with(|g| g.set(g.get() + 1));
        let g = a.global::<Cc>();
        if g.get_full() {
            screen(a, false);
        }
        g.set_has_frame(false);
        shown::clear(a, onscreen::Place::Page);
        with(|s| {
            s.watch.open("");
            // a new round: a clip may come up again the next time somebody watches
            s.watch.played.clear();
        });
    }

    /// once a second: Echo's own player and a hidden window have the sound to themselves
    pub fn beat(a: &AppWindow) {
        let g = a.global::<Cc>();
        if a.window().is_visible() && !a.window().is_minimized() {
            if let Some(at) = SLEPT.take() {
                begin(a, GEN.with(|g| g.get()), at);
                go(Do::Pause(true));
            }
        }
        if ON.with(|p| p.borrow().is_some()) && !g.get_paused() && (a.get_player_open() && !crate::focus::under_community(a) || !a.window().is_visible()) {
            go(Do::Pause(true));
        }
    }

    fn volume(a: &AppWindow) -> f64 {
        let p = a.global::<Play>();
        if p.get_muted() { 0.0 } else { p.get_volume() as f64 * 100.0 }
    }

    /// there is a new picture, or the time moved
    fn frame(a: &AppWindow, gen: u64) {
        if !still(gen) {
            return;
        }
        let Some((pic, now)) = ON.with(|p| p.borrow().as_ref().map(|p| p.take())) else { return };
        let g = a.global::<Cc>();
        if let Some(b) = pic {
            shown::put(a, onscreen::Place::Page, b);
            g.set_has_frame(true);
        }
        if let Some(m) = ON.with(|p| p.borrow().as_ref().map(|p| p.made())) { onscreen::made(&m, !now.paused && !now.wait && !now.end && SIGHT.get()) }
        let Now { at, dur, ahead, paused, wait, end, failed } = now;
        if dur > 0.0 {
            g.set_dur(dur as f32);
            g.set_len(clock(dur).into());
            g.set_ahead((ahead / dur) as f32);
        }
        if HOLD.with(|h| h.borrow_mut().free(at, Instant::now())) {
            g.set_now(clock(at).into());
            if dur > 0.0 {
                g.set_at((at / dur) as f32);
            }
        }
        // while the line is dragged neither the button changes nor does the end card come up
        if HOLD.with(|h| h.borrow().dragging()) {
            return;
        }
        g.set_paused(paused && !end);
        g.set_wait(wait || !g.get_has_frame());
        g.set_failed(failed);
        if end && !g.get_ended() {
            let next = with(|s| clip::next(&s.watch.sides, &s.watch.played).cloned());
            g.set_has_next(next.is_some());
            if let Some(n) = next {
                g.set_next(clip_draw::mini(&n).c);
            }
            g.set_next_in(0.0);
            g.set_held(a.global::<crate::Po>().get_step() > 0 || !crate::community::mode::wants("co_next") || with(|s| s.picked()));
        }
        g.set_ended(end);
        if with(|s| s.watch.seen(at)) {
            let url = format!("{}/s/{}/view", crate::lib_net::ec_api(), with(|s| s.watch.id.clone()));
            crate::lib_net::bg(move || crate::lib_net::request("POST", &url, vec![], None, 15), |_| {});
        }
    }

    pub fn load(a: &AppWindow) {
        let gen = GEN.with(|g| g.get());
        let id = with(|s| s.watch.id.clone());
        crate::lib_net::call_ui(a, "GET", &format!("/app/clip?id={id}"), String::new(), None, move |a, r| {
            if !still(gen) {
                return;
            }
            // gone only when the server says so. Any other no leaves a clip that is here alone
            let (gone, v) = match r {
                Ok(v) => (false, full(&v)),
                Err(e) => (e.starts_with(GONE), None),
            };
            with(|s| {
                s.watch.gone = gone;
                s.came(CLIP, v.is_some() || gone || s.watch.full.is_some());
                if let Some((f, mut sides)) = v {
                    let blocked = s.mine.as_ref().map(|m| m.blocked.clone()).unwrap_or_default();
                    for x in &mut sides {
                        x.clips.retain(|c| !blocked.contains(&c.by.h));
                    }
                    sides.retain(|x| !x.clips.is_empty());
                    (s.watch.full, s.watch.sides) = (Some(f), sides);
                }
            });
            if gone {
                stop(a);
                with(|s| s.watch.gone = true);
            }
            refresh(a);
        });
        talk(a);
    }

    fn talk(a: &AppWindow) {
        let gen = GEN.with(|g| g.get());
        let id = with(|s| s.watch.id.clone());
        // a Like that is on its way: what the server says now is from before it
        let busy = turns::busy(&id);
        crate::lib_net::call_ui(a, "GET", &format!("/s/{id}/talk"), token(), None, move |a, r| {
            if !still(gen) {
                return;
            }
            let c = r.ok().as_ref().and_then(chat);
            a.global::<Cc>().set_talk_missing(c.is_none() && with(|s| s.watch.chat.is_none()));
            let Some(mut c) = c else { return };
            with(|s| {
                if let Some(old) = s.watch.chat.as_ref().filter(|_| busy || turns::busy(&id)) {
                    (c.liked, c.likes) = (old.liked, old.likes);
                }
                s.watch.chat = Some(c);
            });
            refresh(a);
        });
    }

    /// what is known about the clip, into its page
    pub fn draw(a: &AppWindow) {
        let g = a.global::<Cc>();
        let signed = !token().is_empty();
        with(|s| {
            let Some(f) = s.watch.full.as_ref() else { return };
            let c = draw::cell(&crate::community::pages::Cell::Clip(f.card.clone(), 0), 960, false, false);
            let me = s.mine.as_ref().and_then(|m| m.me.as_ref()).is_some_and(|m| m.h == f.card.by.h);
            g.set_follows(s.follows(&f.card.by.h));
            g.set_mine(me || s.watch.chat.as_ref().is_some_and(|c| c.owner));
            if g.get_len().is_empty() || !g.get_has_frame() {
                g.set_len(c.dur.clone());
            }
            // the badges once per clip: each one with a picture of its own fetches that
            if g.get_c().id != c.id {
                crate::lib_badges::fill(&f.marks, f.premium, f.made, |m| g.set_badges(m));
            }
            g.set_c(c);
            g.set_icon(crate::community::pics::at(&f.card.icon, 28, 0.0));
            g.set_about(f.about.clone().into());
            g.set_link_only(!f.public);
            g.set_stats(clip_draw::stats(&f.card).into());
            g.set_fans(if f.fans > 0 { crate::pagelook::counted(f.fans, "{} follower", "{} followers") } else { format!("@{}", f.card.by.h) }.into());
            set(&g.get_facts(), clip::facts(f).into_iter().map(Into::into).collect(), |m| g.set_facts(m));
            let sides = s.watch.sides.iter().map(|x| CcSide { title: clip_draw::heading(x, &s.watch).into(), clips: Rc::new(VecModel::from(x.clips.iter().map(clip_draw::mini).collect::<Vec<_>>())).into() }).collect::<Vec<_>>();
            // the same clips stay as they are, or every picture would come up again
            let ids = |v: &[CcSide]| v.iter().flat_map(|x| x.clips.iter().map(|m| (m.c.id, m.c.pic))).collect::<Vec<_>>();
            if ids(&sides) != ids(&g.get_sides().iter().collect::<Vec<_>>()) {
                g.set_sides(Rc::new(VecModel::from(sides)).into());
            }
            let Some(c) = s.watch.chat.as_ref() else {
                g.set_likes(if f.card.likes > 0 { f.card.likes.to_string() } else { String::new() }.into());
                return;
            };
            g.set_likes(if c.likes > 0 { c.likes.to_string() } else { String::new() }.into());
            g.set_liked(c.liked);
            g.set_talk(if c.talk { "on" } else { "off" }.into());
            g.set_talk_on(c.talk);
            g.set_signed(signed);
            let door = door(signed, c);
            g.set_door(door.into());
            g.set_can_write(door.is_empty());
            g.set_likes_first(s.watch.by_likes);
            g.set_hint(match (door, &c.stop) {
                ("signin", _) => tr("Sign in to write a comment"),
                ("profile", _) => tr("Make a profile to write a comment"),
                ("said", Stop::Said(s)) => tr(s),
                _ => tr("Only people the clip's owner follows can comment here."),
            }.into());
            g.set_count(clip_draw::count(c).into());
            let blocked = s.mine.as_ref().map(|m| m.blocked.clone()).unwrap_or_default();
            SAID.with(|m| draw::sync(m, clip_draw::said(c, signed, &blocked, s.watch.by_likes)));
        });
    }
    /// a small list that is only handed over when it changed
    fn set(old: &slint::ModelRc<slint::SharedString>, new: Vec<slint::SharedString>, f: impl FnOnce(slint::ModelRc<slint::SharedString>)) {
        if old.iter().collect::<Vec<_>>() != new {
            f(Rc::new(VecModel::from(new)).into());
        }
    }

    fn screen(a: &AppWindow, on: bool) {
        a.global::<Cc>().set_full(on);
        a.window().set_fullscreen(on);
        if !on {
            crate::focus::back(a);
        }
    }

    fn press(a: &AppWindow, x: Press) {
        let g = a.global::<Cc>();
        let id = with(|s| s.watch.id.clone());
        match x {
            Press::Play => go(Do::Pause(!g.get_paused())),
            Press::Replay => {
                g.set_ended(false);
                if g.get_failed() {
                    // it broke off in the middle: on from there, with a new player (the old one may never have started)
                    let at = if g.get_has_frame() { g.get_at() as f64 * g.get_dur() as f64 } else { 0.0 };
                    g.set_failed(false);
                    begin(a, GEN.with(|g| g.get()), at);
                } else {
                    go(Do::Seek(0.0, false));
                    go(Do::Pause(false));
                }
            }
            Press::Speed(v) => {
                with(|s| s.watch.speed = Some(v));
                crate::lib_fx::ui_set("community_speed", v.into());
                g.set_speed(v as f32);
                go(Do::Speed(v));
            }
            Press::Volume => go(Do::Volume(volume(a))),
            Press::Full => screen(a, !g.get_full()),
            Press::Next(auto) => {
                // Echo went to the tray while it counted down, or a game lies over it: nobody sees the next clip, and it would go on clip after clip. A click always counts
                if !a.window().is_visible() || (auto && crate::showkey::covered(a)) {
                    a.global::<Cc>().set_held(true);
                } else if let Some(n) = with(|s| clip::next(&s.watch.sides, &s.watch.played).map(|c| c.id.clone())) {
                    swap(a, n);
                }
            }
            Press::Link => {
                if let Some(l) = with(|s| s.watch.full.as_ref().map(clip::link)) {
                    let ok = crate::lib_net::copy_text(&l).is_ok();
                    crate::toast(a, tr(if ok { "Link copied" } else { "Couldn't copy" }));
                }
            }
            Press::Web => {
                go(Do::Pause(true));
                crate::open_url(&format!("{SITE}/s/{id}"));
            }
            Press::Get => {
                let title = with(|s| s.watch.full.as_ref().map(|f| f.card.title.clone())).unwrap_or_default();
                crate::getclip::start(format!("{}/s/{id}.mp4", crate::lib_net::ec_api()), title);
            }
            Press::Report(0) => crate::open_url(&format!("{SITE}/report?s={id}")),
            Press::Report(n) => crate::open_url(&format!("{SITE}/report?c={n}")),
            Press::Like => {
                let on = !g.get_liked();
                if token().is_empty() {
                    return sign_in(a);
                }
                // whether I like it already isn't known yet
                if with(|s| s.watch.chat.is_none()) {
                    return talk(a);
                }
                like(a, id, on);
            }
            Press::LikeWord(n) => {
                if token().is_empty() {
                    return sign_in(a);
                }
                let on = with(|s| s.watch.chat.as_ref().and_then(|c| c.said.iter().find(|s| s.id == n)).is_some_and(|s| !s.liked));
                like_word(a, n, on);
            }
            Press::TalkAgain => talk(a),
            Press::Order => {
                with(|s| s.watch.by_likes = !s.watch.by_likes);
                draw(a);
            }
            Press::Answer(n) => {
                g.set_fail("".into());
                if !g.get_can_write() {
                    return sign_in(a);
                }
                let shut = with(|s| {
                    s.watch.answer = if s.watch.answer == n { 0 } else { n };
                    s.watch.answer == 0
                });
                let who = with(|s| s.watch.chat.as_ref().and_then(|c| c.said.iter().find(|s| s.id == n)).map(|s| s.by.name.clone())).unwrap_or_default();
                g.set_reply("".into());
                g.set_answer_hint(crate::i18n::tr_with("Answer {}", &who).into());
                g.set_answer(if shut { String::new() } else { n.to_string() }.into());
                if shut {
                    crate::focus::back(a);
                }
            }
            Press::Say(t) => say(a, id, t, 0),
            Press::Reply(t) => say(a, id, t, with(|s| s.watch.answer)),
            Press::Delete(n) => {
                let mine = with(|s| s.watch.chat.as_ref().and_then(|c| c.said.iter().find(|s| s.id == n)).is_some_and(|s| s.mine));
                crate::confirm_box(a, "Delete this comment?", if mine { "It's gone for everybody, answers to it too." } else { "The comment is gone for everybody, answers to it too." }, "Delete", move |a| {
                    write(a, format!("/c/{n}/remove"), json!({}), |a, r| if r.is_ok() { talk(a) });
                });
            }
            Press::Block(h) => {
                let title = crate::i18n::tr_with("Block {}?", &format!("@{h}"));
                crate::confirm_box(a, &title, "They can't like or comment on your clips or your wall anymore and stop following you. You can undo it on their profile page.", "Block", move |a| {
                    write(a, "/block".into(), json!({ "handle": h.clone(), "on": true }), move |a, r| {
                        if r.is_ok() {
                            crate::home_inbox::people::blocked(a, &h, true);
                        }
                    });
                });
            }
            Press::Talk => {
                let on = !g.get_talk_on();
                write(a, "/my/public".into(), json!({ "id": id, "talk": on }), |a, r| if r.is_ok() { talk(a) });
            }
            Press::Edit => {
                if let Some(f) = with(|s| s.watch.full.clone()) {
                    crate::copy::post::edit(a, &f, g.get_talk_on());
                }
            }
            Press::Off => crate::confirm_box(a, "Take this clip off the Community page?", "Its link keeps working for everybody who has it.", "Take it off", move |a| {
                let gen = GEN.with(|g| g.get());
                write(a, "/my/public".into(), json!({ "id": id, "public": false }), move |a, r| {
                    if r.is_ok() {
                        with(|s| s.lapse());
                        leave(a, gen);
                    }
                });
            }),
            Press::End => crate::confirm_box(a, "Stop sharing this clip?", "The link stops working for everybody, and the clip leaves the Community page with its likes and comments. The clip itself stays in Echo.", "Stop sharing", move |a| {
                let gen = GEN.with(|g| g.get());
                write(a, "/share/remove".into(), json!({ "id": id }), move |a, r| {
                    if r.is_ok() {
                        crate::cloud::refresh_views(); // the server says it's gone, and the Shared marks go
                        with(|s| s.lapse());
                        leave(a, gen);
                    }
                });
            }),
        }
    }

    /// this clip isn't on the page any more: back to where it was opened from, or the list that is open by now is asked again
    fn leave(a: &AppWindow, gen: u64) {
        if still(gen) { crate::copy::home::back(a) } else { crate::copy::home::changed_there(a) }
    }

    /// a moderator did something about clip `id` ("" = a comment under it); off = it isn't on the page any more
    pub fn moderated(a: &AppWindow, id: &str, off: bool) {
        if !off { return talk(a) }
        with(|s| s.lapse());
        if with(|s| s.watch.id == id) { leave(a, GEN.with(|g| g.get())) }
    }

    /// shown at once; `turns` sends one at a time, and a no takes it back
    fn like(a: &AppWindow, id: String, on: bool) {
        show_like(a, &id, on);
        if turns::press(&id, on) {
            send_like(a, id, on);
        }
    }
    fn show_like(a: &AppWindow, id: &str, on: bool) {
        if with(|s| s.watch.id == id && { s.watch.like(on); true }) {
            draw(a);
        }
    }
    fn send_like(a: &AppWindow, id: String, on: bool) {
        write(a, format!("/s/{id}/like"), json!({ "on": on }), move |a, r| match turns::back(&id, r.is_ok()) {
            After::Send(on) => send_like(a, id, on),
            After::Undo(was) => show_like(a, &id, was),
            After::Same => {}
        });
    }
    fn like_word(a: &AppWindow, n: i64, on: bool) {
        with(|s| s.watch.like_word(n, on));
        draw(a);
        if turns::press(&n.to_string(), on) {
            send_word(n, on, a, |a, n, on| {
                with(|s| s.watch.like_word(n, on));
                draw(a);
            }, talk);
        }
    }
    /// a like on a comment, under a clip or on a wall; `show` puts it back, `again` asks for the comments anew
    pub fn send_word(n: i64, on: bool, a: &AppWindow, show: fn(&AppWindow, i64, bool), again: fn(&AppWindow)) {
        write_then(a, format!("/c/{n}/like"), json!({ "on": on }), true, move |a, r| match turns::back(&n.to_string(), r.is_ok()) {
            After::Send(on) => send_word(n, on, a, show, again),
            After::Undo(was) => show(a, n, was),
            After::Same => {}
        }, again);
    }

    fn say(a: &AppWindow, id: String, text: String, parent: i64) {
        if a.global::<Cc>().get_sending() {
            return;
        }
        let gen = GEN.with(|g| g.get());
        a.global::<Cc>().set_sending(true);
        write(a, format!("/s/{id}/comment"), json!({ "text": text, "parent": parent }), move |a, r| {
            if !still(gen) {
                return;
            }
            let g = a.global::<Cc>();
            g.set_sending(false);
            g.set_fail(r.as_ref().err().map(|e| tr(e)).unwrap_or_default().into());
            if r.is_ok() {
                sent(a, Some(parent > 0));
                crate::focus::back(a);
                talk(a);
            }
        });
    }

    /// the words are on the page now: their field is empty again, the other one keeps what's in it
    fn sent(a: &AppWindow, answer: Option<bool>) {
        let g = a.global::<Cc>();
        match answer {
            Some(true) => {
                with(|s| s.watch.answer = 0);
                g.set_answer("".into());
                g.set_reply("".into());
            }
            Some(false) => g.set_draft("".into()),
            None => {}
        }
    }

    /// asks the server to keep something of mine. What it says no to is shown here; the two questions it may have (a profile, 13 or
    /// older) are asked, and after a yes it goes once more
    fn write(a: &AppWindow, path: String, body: Value, done: impl FnOnce(&AppWindow, Result<Value, String>) + 'static) {
        // what was written says so itself, under the words that weren't taken
        let loud = !path.ends_with("/comment");
        let answer = clip::is_answer(&body);
        write_then(a, path, body, loud, done, move |a| {
            sent(a, answer);
            talk(a);
        });
    }
    /// `loud` = a no is shown at the bottom of the window; `again` = after the yes to a question it went once more and the server took it
    pub fn write_then(a: &AppWindow, path: String, body: Value, loud: bool, done: impl FnOnce(&AppWindow, Result<Value, String>) + 'static, again: impl Fn(&AppWindow) + Clone + 'static) {
        let t = token();
        if t.is_empty() {
            done(a, Err(String::new()));
            return sign_in(a);
        }
        let (p, b) = (path.clone(), body.clone());
        crate::lib_net::call_ui(a, "POST", &path, t.clone(), Some(body), move |a, r| match r {
            Err(e) if e.contains("or older?") => {
                // taken back now, done after the yes
                done(a, Err(String::new()));
                crate::ask(a, &tr(&e), "It's asked once, before your first comment.", &[("No", "", ""), ("Yes, I am", "ok", "primary")], None, "ok", move |a, v, _| {
                    if v != "ok" {
                        return;
                    }
                    let (p, b, t, again) = (p.clone(), b.clone(), t.clone(), again.clone());
                    crate::lib_net::call_ui(a, "POST", "/my/age", t.clone(), Some(json!({})), move |a, r| match r {
                        Ok(_) => crate::lib_net::call_ui(a, "POST", &p, t, Some(b), move |a, r| match r {
                            Ok(_) => again(a),
                            Err(e) => crate::toast(a, tr(&e)),
                        }),
                        Err(e) => crate::toast(a, tr(&e)),
                    });
                });
            }
            Err(e) if e.starts_with("You need a profile first") => {
                done(a, Err(String::new()));
                crate::ask(a, "Make your profile first", "Your comments have your name next to them, so it takes a profile. It's free and takes a minute.", &[("Cancel", "", ""), ("Make my profile", "ok", "primary")], None, "ok", |a, v, _| {
                    if v == "ok" {
                        sign_in(a);
                    }
                });
            }
            r => {
                if let (Err(e), true) = (&r, loud) {
                    crate::toast(a, tr(e));
                }
                done(a, r);
            }
        });
    }
}

// ---------- the one question ----------
/// "Do you want Community in Echo?" over Home, once, for people who had Echo before it. community/choice.rs decides when.
pub mod choice {
    use crate::community::{choice, mode};
    use crate::{AppWindow, Ch, Dlg, DropG, Ecm, Ed, Play, Po, Shots, Su, Tour, Upd, S};
    use slint::ComponentHandle;
    use std::cell::Cell;

    thread_local! {
        static CALM: Cell<u32> = const { Cell::new(0) };
        /// what the open setup knew about it
        static OFFERED: Cell<bool> = const { Cell::new(false) };
        /// and how many games its Auto-clips step has (Valorant comes with the server's answer)
        static GAMES: Cell<usize> = const { Cell::new(0) };
        /// "What's new" had its turn at this start
        static NEWS: Cell<bool> = const { Cell::new(false) };
    }
    pub fn after_news() {
        NEWS.with(|n| n.set(true));
    }

    pub fn wire(a: &AppWindow) {
        let w = a.as_weak();
        a.global::<Ch>().on_done(move |yes| {
            let Some(a) = w.upgrade() else { return };
            // a yes that can't be written leaves the window open, so the click isn't lost (a no is what Echo does anyway)
            if let (Err(e), true) = (keep(yes), yes) {
                crate::edui::elog(format!("community: the answer couldn't be saved: {e}"));
                return crate::toast(&a, crate::i18n::tr("Couldn't save that. Try again in a moment."));
            }
            a.global::<Ch>().set_open(false);
            super::super::copy::home::changed(&a);
            crate::cloud::redraw();
            crate::focus::back(&a);
        });
    }

    fn keep(yes: bool) -> Result<(), String> {
        let Some(st) = crate::setup::store() else { return Err(String::new()) };
        st.borrow_mut().write(&[("community", yes.into())])?;
        // the recorder writes the same file: a save of its own in the same moment could have put the old one back
        slint::Timer::single_shot(std::time::Duration::from_secs(2), move || {
            if !mode::chosen(crate::library::echo_settings().as_ref()) {
                let _ = st.borrow_mut().write(&[("community", yes.into())]);
            }
        });
        Ok(())
    }
    /// the setup is done or was skipped: its step counts as an answer, so the question never comes on top of it
    pub fn setup_done() {
        if mode::offered() && !mode::chosen(crate::library::echo_settings().as_ref()) {
            let _ = keep(false);
        }
    }

    fn look(a: &AppWindow) -> choice::Look {
        let (su, play, upd) = (a.global::<Su>(), a.global::<Play>(), a.global::<Upd>());
        let open = a.get_player_open();
        choice::Look {
            chosen: mode::chosen(crate::library::echo_settings().as_ref()),
            offered: true,
            home: a.get_view() == "home",
            front: crate::hover_vid::may_play(a),
            game: !a.get_rec_game().is_empty(),
            playing: open && !play.get_paused(),
            other: su.get_open() || su.get_pick_open() || a.global::<Tour>().get_step() >= 0 || upd.get_on() && upd.get_btn() == "Got it"
                || a.global::<Dlg>().get_open() || a.global::<Ed>().get_open() || a.global::<Po>().get_step() > 0
                || open && (!play.get_inline() || play.get_full()) || !NEWS.with(|n| n.get()) || a.global::<S>().get_listening() || a.global::<Ecm>().get_open()
                || a.global::<Shots>().get_view_open() || a.global::<DropG>().get_on() || crate::over::any_menu(a),
        }
    }

    /// once a second
    pub fn beat(a: &AppWindow) {
        let offered = mode::offered();
        // the server's answer came while the setup is open: its step comes too
        if a.global::<Su>().get_open() {
            let games = crate::autopick::offered().count();
            let (o, g) = (OFFERED.with(|o| o.replace(offered)) != offered, GAMES.with(|g| g.replace(games)) != games);
            if o || g {
                crate::setup::redraw();
            }
        }
        if !offered || a.global::<Ch>().get_open() {
            return;
        }
        let l = look(a);
        let mut calm = CALM.with(|c| c.get());
        let now = choice::ask(&mut calm, &l, || crate::lib_fx::once("community_choice"));
        CALM.with(|c| c.set(calm));
        if now {
            a.global::<Ch>().set_picked(false);
            a.global::<Ch>().set_open(true);
        }
    }
}

/// Who I follow and who I blocked: every button for it - on a clip, in the lists, on a person's page, on a wall - ends here,
/// so the other pages show it at once too.
pub mod people {
    use crate::community::state::with;
    use crate::community::turns::{self, After};
    use crate::AppWindow;
    use serde_json::json;
    use std::rc::Rc;

    /// Follow or not. `show` draws the button that was pressed: right away, and again if the server says no
    pub fn follow(a: &AppWindow, token: String, h: &str, on: bool, show: Rc<dyn Fn(&AppWindow, bool)>) {
        set(a, h, on);
        show(a, on);
        if turns::press(&format!("@{h}"), on) {
            send(a, token, h.into(), on, show);
        }
    }

    fn send(a: &AppWindow, token: String, h: String, on: bool, show: Rc<dyn Fn(&AppWindow, bool)>) {
        crate::lib_net::call_ui(a, "POST", "/follow", token.clone(), Some(json!({ "handle": h, "on": on })), move |a, r| match turns::back(&format!("@{h}"), r.is_ok()) {
            After::Send(on) => send(a, token, h, on, show),
            After::Same => with(|s| s.asked = None),
            After::Undo(was) => {
                set(a, &h, was);
                show(a, was);
                if let Err(e) = r {
                    crate::toast(a, crate::i18n::tr(&e));
                }
            }
        });
    }

    fn set(a: &AppWindow, h: &str, on: bool) {
        with(|s| s.set_follow(h, on));
        crate::copy::home::refresh(a);
    }

    /// the server has blocked @h, or let them be again
    pub fn blocked(a: &AppWindow, h: &str, on: bool) {
        with(|s| {
            s.set_block(h, on);
            s.asked = None;
        });
        crate::copy::home::refresh(a);
    }
}

/// The Community search box while somebody types: asks for what fits and fills the list under it.
pub mod suggest {
    use crate::community::state::{find_path, with};
    use crate::community::suggest::{rows, step, words, Row};
    use crate::community::{draw, pics};
    use crate::i18n::tr;
    use crate::pagelook::counted;
    use crate::{AppWindow, Sug, SugRow};
    use slint::{ComponentHandle, ModelRc, VecModel};
    use std::cell::RefCell;

    thread_local! {
        /// the newest words (an answer for older ones comes too late) and the rows that are shown
        static LAST: RefCell<(String, Vec<Row>)> = RefCell::default();
    }

    pub fn wire(a: &AppWindow) {
        let g = a.global::<Sug>();
        let w = a.as_weak();
        g.on_step(move |down| {
            let Some(a) = w.upgrade() else { return };
            let g = a.global::<Sug>();
            let to = LAST.with(|l| step(&l.borrow().1, usize::try_from(g.get_on()).ok(), down));
            g.set_on(to.map_or(-1, |i| i as i32));
        });
        let w = a.as_weak();
        g.on_ask(move |typed| {
            let Some(a) = w.upgrade() else { return };
            let q = words(&typed).unwrap_or_default();
            LAST.with(|l| l.borrow_mut().0 = q.clone());
            if q.is_empty() || show(&a, &q) {
                return a.global::<Sug>().set_open(!q.is_empty());
            }
            crate::lib_net::call_ui(&a, "GET", &find_path(&q), String::new(), None, move |a, r| {
                let Ok(v) = r else { return };
                with(|s| s.finds(&q, v));
                if LAST.with(|l| l.borrow().0 == q) {
                    a.global::<Sug>().set_open(show(a, &q));
                }
            });
        });
    }

    fn show(a: &AppWindow, q: &str) -> bool {
        let Some(found) = with(|s| s.found(q).map(|l| rows(q, l, s.mine.as_ref().map_or(&[], |m| &m.blocked)))) else { return false };
        let g = a.global::<Sug>();
        g.set_on(-1);
        g.set_rows(ModelRc::new(VecModel::from(found.iter().cloned().map(row).collect::<Vec<_>>())));
        LAST.with(|l| l.borrow_mut().1 = found);
        true
    }

    fn row(r: Row) -> SugRow {
        let clips = |n: u64| if n > 0 { counted(n, "{} clip", "{} clips") } else { String::new() };
        let base = SugRow { pic: -1, ..Default::default() };
        match r {
            Row::Head(h) => SugRow { k: "head".into(), title: tr(h).into(), ..base },
            Row::Game(g) => SugRow { k: "game".into(), id: g.name.clone().into(), pic: pics::at(if g.icon.is_empty() { &g.pic } else { &g.icon }, 64, 0.0), title: g.name.into(), n: clips(g.n).into(), ..base },
            Row::Person(p) => {
                let by = draw::by(&p.by);
                SugRow { k: "person".into(), id: p.by.h.clone().into(), title: by.name.clone(), sub: format!("@{}", p.by.h).into(), n: clips(p.n).into(), by, ..base }
            }
            Row::Clip(c) => {
                let c = draw::cell(&crate::community::pages::Cell::Clip(c, 0), 160, false, false);
                let sub = if c.game.is_empty() { c.by.name.to_string() } else { format!("{} · {}", c.by.name, c.game) };
                SugRow { k: "clip".into(), id: c.id, title: c.title, sub: sub.into(), pic: c.pic, ..base }
            }
            Row::All(q) => SugRow { k: "all".into(), title: crate::i18n::tr_with("See everything for “{}”", &q).into(), id: q.into(), ..base },
            Row::None(q) => SugRow { k: "none".into(), title: crate::i18n::tr_with("Nothing found for “{}”.", &q).into(), ..base },
        }
    }
}
