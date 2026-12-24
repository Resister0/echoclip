//! 29 Nov 2026: ONE Storage window. Every place sits at the top with its meter
//! (This PC, Echo Cloud, the other clouds view only); this file is the This PC place and the places row. Echo Cloud's
//! list stays in cloud.rs (the old space manager, same window). This PC uses the checks in tidy.rs:
//! tabs All · Biggest · Also in the cloud · Saved twice · Very short (only the ones that find something), a tip per
//! check with "Select them", Remove from this PC (the cloud keeps it) and Delete (lib_del's dialogs + Undo).
use crate::library::{self, LibModel};
use crate::{AppWindow, Ecm, EcmCat, EcmPlace, EcmRow, EcmTab};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

/// "Biggest": this many clips
const BIG_MAX: usize = 20;

/// what the checks found, by file (clip ids change when the library refreshes)
#[derive(Default)]
struct Pc {
    twice: Vec<PathBuf>,
    twice_tick: HashSet<PathBuf>,
    groups: usize,
    short: Vec<PathBuf>,
    durs: HashMap<PathBuf, f64>,
}

thread_local! {
    static PC: RefCell<Option<Pc>> = const { RefCell::new(None) };
    /// a tip's "Select them" ticks that check's clips on the next fill
    static PRESEL: RefCell<Option<String>> = const { RefCell::new(None) };
    /// the library as it was last checked (clips, bytes): a change re-runs the checks while the window shows This PC
    static SIG: Cell<(usize, u64)> = const { Cell::new((0, 0)) };
}


fn lib() -> Option<Rc<LibModel>> {
    crate::LIB.with(|l| l.borrow().clone())
}

/// what This PC shows: clips on this PC (a cloud-only card takes no room here). 17 Dec 2026 (bug hunt 2, H1): with the
/// cloud-only cards counted, "Remove from this PC" swapped a clip for a card of the same size and nothing refreshed
fn sig(l: &LibModel) -> (usize, u64) {
    let all = l.all();
    let local: Vec<_> = all.iter().filter(|c| !c.gone.get() && c.cloud.is_none()).collect();
    (local.len(), local.iter().map(|c| c.size).sum())
}

/// bytes of the clips on this PC - the sidebar meter, the status card, Settings' "Currently used" and the limit all
/// count these (17 Dec 2026, bug hunt 2 H2: cloud-only cards were counted, 60 GB "used" with 20 GB on disk)
pub fn on_this_pc(l: &LibModel) -> u64 {
    l.all().iter().filter(|c| !c.gone.get() && c.cloud.is_none()).map(|c| c.size).sum()
}

/// the storage limit in GB (0 = none), as set now - read at start, changed by Settings (bug hunt 2 H3: it stayed at
/// the value Echo started with until a restart)
pub static CAP_GB: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// the places row: This PC, then every connected cloud (Echo Cloud can be managed here, the others only looked at)
pub fn places(a: &AppWindow) {
    let cap = a.get_storage_cap().to_string();
    let mut v = vec![EcmPlace {
        key: "pc".into(),
        name: "This PC".into(),
        used: if cap.starts_with("of ") { format!("{} {cap}", a.get_storage_used()) } else { format!("{} used", a.get_storage_used()) }.into(),
        frac: a.get_storage_frac().clamp(0.0, 1.0),
        view_only: false,
    }];
    for c in a.get_cloud_uses().iter() {
        let ec = c.name == "Echo Cloud";
        v.push(EcmPlace { key: if ec { "ec".into() } else { c.name.clone() }, name: c.name.clone(), used: c.text.clone(), frac: c.frac.clamp(0.0, 1.0), view_only: !ec });
    }
    a.global::<Ecm>().set_places(ModelRc::new(VecModel::from(v)));
}

/// a place was clicked at the top
pub fn pick(a: &AppWindow, key: &str) {
    let e = a.global::<Ecm>();
    if e.get_place() == key || e.get_busy() {
        return;
    }
    pv_stop(a);
    e.set_show("all".into());
    match key {
        "pc" => open_pc(a),
        "ec" => crate::cloud::space_open(a),
        _ => {
            e.set_place(key.into());
            places(a);
            e.set_rows(ModelRc::new(VecModel::<EcmRow>::default()));
            e.set_view_text(
                format!("Clips in {key} are managed on {key} itself - Echo only shows them.").into(),
            );
            e.set_site_name(if site_of(key).is_some() { key.into() } else { "".into() });
            view_fill(a);
        }
    }
}

/// 29 Nov 2026: a view-only place lists the clips Echo
/// keeps there (the recorder's cloud list) - picture, name, where else it is, size; nothing to tick or delete
pub fn view_fill(a: &AppWindow) {
    let e = a.global::<Ecm>();
    let (Some(l), Some(r)) = (lib(), crate::rec_core::rec()) else { return };
    let root = l.root();
    let norm = |s: &str| s.replace('\\', "/").to_lowercase();
    let mut by_rel: HashMap<String, usize> = HashMap::new();
    for i in 0..l.len() {
        let c = l.clip(i);
        if c.gone.get() {
            continue;
        }
        if let Some(rel) = &c.cloud {
            by_rel.insert(norm(rel), i);
        } else if let Ok(p) = c.path.strip_prefix(&root) {
            by_rel.insert(norm(&p.to_string_lossy()), i);
        }
    }
    let mut files = r.cloud_files();
    match e.get_sort().as_str() {
        "big" => files.sort_by_key(|f| std::cmp::Reverse(f.size)),
        "old" => files.sort_by_key(|f| f.modified),
        _ => files.sort_by_key(|f| std::cmp::Reverse(f.modified)),
    }
    let rows: Vec<EcmRow> = files
        .iter()
        .map(|f| {
            let idx = by_rel.get(&norm(&f.rel)).copied();
            let c = idx.map(|i| l.clip(i));
            let mut bits = vec![];
            if let Some(d) = c.as_ref().and_then(|c| c.dur) {
                bits.push(library::fmt_dur(d));
            }
            bits.push(library::ago(std::time::UNIX_EPOCH + std::time::Duration::from_secs(f.modified)));
            if !f.folder.is_empty() {
                bits.push(f.folder.clone());
            }
            let name = c.as_ref().map(|c| c.shown.clone()).unwrap_or_else(|| {
                let n = if f.name.is_empty() { f.rel.rsplit('/').next().unwrap_or(&f.rel).to_string() } else { f.name.clone() };
                n.trim_end_matches(".mp4").to_string()
            });
            EcmRow {
                on: false,
                path: c.as_ref().map(|c| c.path.to_string_lossy().to_string()).unwrap_or_default().into(),
                rel: f.rel.clone().into(),
                name: name.into(),
                sub: bits.join(" · ").into(),
                size: f.size as f32,
                thumb: Default::default(),
                has_thumb: false,
                st: if f.local { "pc" } else { "only" }.into(),
                idx: idx.map(|i| i as i32).unwrap_or(-1),
                size_text: library::fmt_size(f.size).into(),
            }
        })
        .collect();
    let n = rows.len() as i32;
    e.set_tabs(ModelRc::new(VecModel::from(vec![EcmTab { key: "all".into(), label: "All".into(), n }])));
    e.set_tips(ModelRc::new(VecModel::<EcmCat>::default()));
    e.set_empty(if n == 0 { "No clips there yet.".into() } else { "".into() });
    e.set_rows(ModelRc::new(VecModel::from(rows)));
    pv_follow(a);
    pics::fresh(a);
}

/// "Manage on Google Drive ↗"
pub fn site_of(name: &str) -> Option<&'static str> {
    let base = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ');
    match base {
        "Google Drive" => Some("https://drive.google.com/"),
        "MEGA" => Some("https://mega.nz/fm"),
        "pCloud" => Some("https://my.pcloud.com/"),
        "Filen" => Some("https://app.filen.io/"),
        _ => None,
    }
}

/// open the window on This PC (the library's own Storage entry can call this too)
pub fn open_pc(a: &AppWindow) {
    let Some(l) = lib() else { return };
    let e = a.global::<Ecm>();
    e.set_open(true);
    e.set_place("pc".into());
    e.set_site_name("".into());
    places(a);
    fill(a);
    check(a, &l);
}

/// run the checks (durations read once in the background), then fill again
fn check(a: &AppWindow, l: &LibModel) {
    SIG.with(|s| s.set(sig(l)));
    tidy_checks(a, l);
}

fn tidy_checks(a: &AppWindow, l: &LibModel) {
    crate::tidy::checks(a, l, |a, c| {
        let Some(l) = lib() else { return };
        let p = |i: &usize| (*i < l.len()).then(|| l.clip(*i).path.clone());
        let pc = Pc {
            twice: c.twice.iter().filter_map(p).collect(),
            twice_tick: c.twice_tick.iter().filter_map(p).collect(),
            groups: c.twice_groups,
            short: c.short.iter().filter_map(p).collect(),
            durs: c.durs.iter().filter_map(|(i, d)| p(i).map(|p| (p, *d))).collect(),
        };
        PC.with(|x| *x.borrow_mut() = Some(pc));
        let e = a.global::<Ecm>();
        if e.get_open() && e.get_place() == "pc" {
            fill(a);
        }
    });
}

/// the library changed (main.rs sync): clip ids may have moved - refill, and check again when clips came or went
pub fn lib_changed(a: &AppWindow, l: &LibModel) {
    let e = a.global::<Ecm>();
    if !e.get_open() || e.get_place() != "pc" || e.get_busy() {
        return;
    }
    if SIG.with(|s| s.get()) != sig(l) {
        places(a);
        check(a, l);
    }
}

/// the clips on this PC (favourites too - only the checks leave them out)
fn on_pc(l: &LibModel) -> Vec<usize> {
    (0..l.len()).filter(|&i| {
        let c = l.clip(i);
        !c.gone.get() && c.cloud.is_none()
    }).collect()
}

pub fn fill(a: &AppWindow) {
    let Some(l) = lib() else { return };
    let e = a.global::<Ecm>();
    let mut show = e.get_show().to_string();
    let sort = e.get_sort().to_string();
    let all = on_pc(&l);
    let pc = PC.with(|x| x.borrow().as_ref().map(|p| (p.twice.clone(), p.twice_tick.clone(), p.groups, p.short.clone(), p.durs.clone())));
    let checked = pc.is_some();
    let (twice, twice_tick, groups, short, durs) = pc.unwrap_or_default();
    let both: Vec<usize> = all.iter().copied().filter(|&i| l.backed_up(i)).collect();
    let path_of = |i: usize| l.clip(i).path.clone();
    let twice_ids: Vec<usize> = twice.iter().filter_map(|p| l.index_of_path(p)).collect();
    let short_ids: Vec<usize> = short.iter().filter_map(|p| l.index_of_path(p)).collect();
    let size = |ids: &[usize]| library::fmt_size(ids.iter().map(|&i| l.clip(i).size).sum());
    // tabs: All and Biggest always, the others only when they find something
    let mut tabs = vec![EcmTab { key: "all".into(), label: "All".into(), n: all.len() as i32 }, EcmTab { key: "big".into(), label: "Biggest".into(), n: -1 }];
    if !both.is_empty() {
        tabs.push(EcmTab { key: "both".into(), label: "Also in the cloud".into(), n: both.len() as i32 });
    }
    if !twice_ids.is_empty() {
        tabs.push(EcmTab { key: "twice".into(), label: "Saved twice".into(), n: twice_ids.len() as i32 });
    }
    if !short_ids.is_empty() {
        tabs.push(EcmTab { key: "short".into(), label: "Very short".into(), n: short_ids.len() as i32 });
    }
    if !tabs.iter().any(|t| t.key.as_str() == show) {
        show = "all".into();
        e.set_show("all".into());
    }
    // tips: whole sentences (each language says it its own way)
    let mut tips = vec![];
    let tick_twice: Vec<usize> = twice_tick.iter().filter_map(|p| l.index_of_path(p)).collect();
    if groups > 0 {
        let fr = size(&tick_twice);
        tips.push(EcmCat {
            key: "twice".into(),
            label: if groups == 1 { format!("1 clip was saved twice - the latest is kept. Frees {fr}.") } else { format!("{groups} clips were saved twice - the latest of each is kept. Frees {fr}.") }.into(),
            n: tick_twice.len() as i32,
        });
    }
    if !short_ids.is_empty() {
        let (n, fr) = (short_ids.len(), size(&short_ids));
        tips.push(EcmCat {
            key: "short".into(),
            label: if n == 1 { format!("1 clip is under 5 seconds - often saved by accident. Frees {fr}.") } else { format!("{n} clips are under 5 seconds - often saved by accident. Frees {fr}.") }.into(),
            n: n as i32,
        });
    }
    if !both.is_empty() {
        let (n, fr) = (both.len(), size(&both));
        tips.push(EcmCat {
            key: "both".into(),
            label: if n == 1 { format!("1 clip is also in the cloud - remove it from this PC and it stays there. Frees {fr}.") } else { format!("{n} clips are also in the cloud - remove them from this PC and they stay there. Frees {fr}.") }.into(),
            n: n as i32,
        });
    }
    // the list
    let mut v: Vec<usize> = match show.as_str() {
        "both" => both.clone(),
        "twice" => twice_ids.clone(),
        "short" => short_ids.clone(),
        _ => all.clone(),
    };
    match (show.as_str(), sort.as_str()) {
        ("twice", _) => {} // a group stays together
        ("big", _) | (_, "big") => v.sort_by_key(|&i| std::cmp::Reverse(l.clip(i).size)),
        (_, "old") => v.sort_by_key(|&i| l.clip(i).mtime),
        _ => v.sort_by_key(|&i| std::cmp::Reverse(l.clip(i).mtime)),
    }
    if show == "big" {
        v.truncate(BIG_MAX);
    }
    // keep what was ticked across a tab / sort change; "Select them" ticks that check's clips instead
    let presel = PRESEL.with(|p| p.take());
    let keep: HashSet<String> = if presel.is_some() { HashSet::new() } else { picked(a).into_iter().map(|r| r.path.to_string()).collect() };
    let tick: HashSet<usize> = match presel.as_deref() {
        Some("twice") => tick_twice.iter().copied().collect(),
        Some("short") => short_ids.iter().copied().collect(),
        Some("both") => both.iter().copied().collect(),
        _ => HashSet::new(),
    };
    let rows: Vec<EcmRow> = v
        .iter()
        .map(|&i| {
            let c = l.clip(i);
            let path = path_of(i).to_string_lossy().to_string();
            let d = c.dur.or_else(|| durs.get(&c.path).copied()).unwrap_or(0.0);
            let mut bits = vec![];
            if d > 0.0 {
                bits.push(library::fmt_dur(d));
            }
            bits.push(library::ago(c.mtime));
            if !c.game.is_empty() {
                bits.push(c.game.clone());
            }
            EcmRow {
                on: if presel.is_some() { tick.contains(&i) } else { keep.contains(&path) },
                path: path.into(),
                rel: "".into(),
                name: c.shown.clone().into(),
                sub: bits.join(" · ").into(),
                size: c.size as f32,
                thumb: Default::default(),
                has_thumb: false,
                st: if l.backed_up(i) { "both" } else { "pconly" }.into(),
                idx: i as i32,
                size_text: library::fmt_size(c.size).into(),
            }
        })
        .collect();
    e.set_tabs(ModelRc::new(VecModel::from(tabs)));
    e.set_tips(ModelRc::new(VecModel::from(tips)));
    e.set_empty(if !rows.is_empty() { "".into() } else if !all.is_empty() { (if checked { "Nothing here." } else { "Looking through this PC…" }).into() } else { "No clips on this PC yet.".into() });
    e.set_rows(ModelRc::new(VecModel::from(rows)));
    pv_follow(a);
    sum(a);
    pics::fresh(a);
}

/// a tip's "Select them" (again = back to All)
pub fn cat(a: &AppWindow, key: &str) {
    let e = a.global::<Ecm>();
    let off = e.get_show() == key;
    e.set_show(if off { "all".into() } else { key.into() });
    if !off {
        PRESEL.with(|p| *p.borrow_mut() = Some(key.to_string()));
    }
    fill(a);
}

fn picked(a: &AppWindow) -> Vec<EcmRow> {
    let rows = a.global::<Ecm>().get_rows();
    (0..rows.row_count()).filter_map(|i| rows.row_data(i)).filter(|r| r.on).collect()
}

/// the footer: "3 selected", "Remove 2 from this PC · 1.1 GB", "Delete 3 · 1.6 GB"
pub fn sum(a: &AppWindow) {
    let e = a.global::<Ecm>();
    let rows = e.get_rows();
    let all: Vec<EcmRow> = (0..rows.row_count()).filter_map(|i| rows.row_data(i)).collect();
    let sel: Vec<&EcmRow> = all.iter().filter(|r| r.on).collect();
    let b: u64 = sel.iter().map(|r| r.size as u64).sum();
    let both: Vec<&&EcmRow> = sel.iter().filter(|r| r.st == "both").collect();
    let bb: u64 = both.iter().map(|r| r.size as u64).sum();
    let n = sel.len();
    e.set_sel_text(if n > 0 { format!("{n} selected") } else { String::new() }.into());
    let free = lib().map(|l| crate::lib_import::disk_free(&l.thumbs_dir)).unwrap_or(0);
    e.set_free_text(if free > 0 { format!("{} free on this PC", library::fmt_size(free)) } else { String::new() }.into());
    let any_both = all.iter().any(|r| r.st == "both");
    e.set_a_text(if !any_both { String::new() } else if both.is_empty() { "Remove from this PC".into() } else { format!("Remove {} from this PC", both.len()) }.into());
    e.set_a_size(if both.is_empty() { String::new() } else { library::fmt_size(bb) }.into());
    e.set_a_on(!both.is_empty());
    e.set_d_text(if n > 0 { format!("Delete {n}") } else { "Delete".into() }.into());
    e.set_d_size(if n > 0 { library::fmt_size(b) } else { String::new() }.into());
    e.set_d_on(n > 0);
    e.set_all_on(!all.is_empty() && n == all.len());
    e.set_show_dl(false);
}

/// "Remove N from this PC": only the ticked clips that are also in the cloud; the cloud keeps them
pub fn remove_local(a: &AppWindow) {
    let Some(r) = crate::rec_core::rec() else { return };
    let paths: Vec<(String, u64)> = picked(a).into_iter().filter(|x| x.st == "both").map(|x| (x.path.to_string(), x.size as u64)).collect();
    if paths.is_empty() {
        return;
    }
    let n = paths.len();
    let bytes: u64 = paths.iter().map(|p| p.1).sum();
    let msg = format!(
        "{} is freed on this PC. {}",
        library::fmt_size(bytes),
        if n == 1 { "The clip stays in the cloud and still plays from the library." } else { "The clips stay in the cloud and still play from the library." }
    );
    let title = if n == 1 { "Remove 1 clip from this PC?".to_string() } else { format!("Remove {n} clips from this PC?") };
    crate::confirm_box(a, &title, &msg, "Remove", move |a| {
        if a.get_player_open() {
            a.global::<crate::Play>().invoke_close();
        }
        crate::hover_vid::stop(a);
        let e = a.global::<Ecm>();
        e.set_busy(true);
        sum(a);
        let w = a.as_weak();
        crate::lib_net::bg(
            move || {
                let mut ok = 0usize;
                let mut err = None;
                for (p, _) in &paths {
                    match r.cloud_remove_local(p) {
                        Ok(_) => ok += 1,
                        Err(e) => err = Some(e),
                    }
                }
                (ok, err)
            },
            move |(ok, err)| {
                let Some(a) = w.upgrade() else { return };
                a.global::<Ecm>().set_busy(false);
                if let Some(e) = err {
                    crate::toast(&a, e);
                }
                if ok > 0 {
                    crate::toast(&a, if ok == 1 { "Removed 1 clip from this PC - still in the cloud".to_string() } else { format!("Removed {ok} clips from this PC - still in the cloud") });
                }
                crate::cloud::sync_ui(&a);
                if let Some(l) = lib() {
                    l.refresh();
                    crate::UI_SYNC.with(|f| {
                        if let Some(f) = f.borrow().as_ref() {
                            f(true)
                        }
                    });
                    lib_changed(&a, &l);
                }
            },
        );
    });
}

/// "Delete N": Echo's own delete (asks "Only from this PC / Everywhere" for clips in the cloud, Undo on the note)
pub fn delete(a: &AppWindow) {
    let Some(l) = lib() else { return };
    let ids: Vec<usize> = picked(a).into_iter().filter_map(|r| l.index_of_path(std::path::Path::new(r.path.as_str()))).collect();
    crate::lib_del::delete_ui(a, l, ids);
}

/// The rows' pictures; which rows get one is decided in space_pics.rs
pub mod pics {
    use crate::{space_pics, AppWindow, Ecm, EcmRow};
    use slint::{ComponentHandle, Model};
    use std::cell::{Cell, RefCell};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;

    /// one more = the thread before stops at its next picture
    static GEN: AtomicU32 = AtomicU32::new(0);
    thread_local! {
        static SIGHT: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
        /// the rows that have one
        static HAVE: RefCell<Vec<usize>> = const { RefCell::new(vec![]) };
    }

    enum Pic {
        File(PathBuf),
        /// a clip's place in Echo Cloud
        Cloud(String),
    }
    fn pic(r: &EcmRow) -> Option<Pic> {
        if r.idx >= 0 {
            let l = crate::LIB.with(|l| l.borrow().clone())?;
            return ((r.idx as usize) < l.len()).then(|| Pic::File(l.clip(r.idx as usize).thumb()));
        }
        (!r.rel.is_empty()).then(|| Pic::Cloud(r.rel.to_string()))
    }

    /// (file, place in the cloud): which clip a row is
    type Key = (String, String);
    fn key(r: &EcmRow) -> Key {
        (r.path.to_string(), r.rel.to_string())
    }

    /// the list was filled again: its rows have no pictures yet
    pub fn fresh(a: &AppWindow) {
        HAVE.with(|h| h.borrow_mut().clear());
        fetch(a);
    }

    /// scrolled: these rows are in sight. While it goes on nothing is read, the pictures come once it rests for a moment
    pub fn near(a: &AppWindow, first: i32, n: i32) {
        SIGHT.with(|s| s.set((first.max(0) as usize, n.max(0) as usize)));
        let gen = GEN.fetch_add(1, Ordering::SeqCst) + 1;
        let w = a.as_weak();
        slint::Timer::single_shot(Duration::from_millis(60), move || {
            if GEN.load(Ordering::SeqCst) == gen {
                if let Some(a) = w.upgrade() {
                    fetch(&a);
                }
            }
        });
    }

    fn fetch(a: &AppWindow) {
        let gen = GEN.fetch_add(1, Ordering::SeqCst) + 1;
        let (rows, sight) = (a.global::<Ecm>().get_rows(), SIGHT.with(|s| s.get()));
        let mut have = HAVE.with(|h| h.take());
        have.retain(|&i| {
            let go = space_pics::far(i, sight);
            if let (true, Some(mut r)) = (go, rows.row_data(i)) {
                (r.thumb, r.has_thumb) = (slint::Image::default(), false);
                rows.set_row_data(i, r);
            }
            !go
        });
        HAVE.with(|h| h.replace(have));
        let list: Vec<(usize, Key, Pic)> = space_pics::wanted(sight, rows.row_count())
            .filter_map(|i| rows.row_data(i).filter(|r| !r.has_thumb).and_then(|r| Some((i, key(&r), pic(&r)?))))
            .collect();
        if list.is_empty() {
            return;
        }
        let w = a.as_weak();
        std::thread::spawn(move || {
            for (i, k, p) in list {
                if GEN.load(Ordering::SeqCst) != gen {
                    return;
                }
                let file = match p {
                    Pic::File(p) => Some(p),
                    Pic::Cloud(rel) => crate::cloud::thumb_file(&rel),
                };
                let Some(px) = file.and_then(|f| space_pics::small(&f)) else { continue };
                let w = w.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(a) = w.upgrade() else { return };
                    let rows = a.global::<Ecm>().get_rows();
                    // the list may be another one by now: the row still has to be the same clip
                    let Some(mut row) = rows.row_data(i).filter(|r| key(r) == k && !r.has_thumb) else { return };
                    (row.thumb, row.has_thumb) = (slint::Image::from_rgb8(px), true);
                    rows.set_row_data(i, row);
                    HAVE.with(|h| h.borrow_mut().push(i));
                });
            }
        });
    }
}

// ---------- 29 Nov 2026: the small player under a row ----------

thread_local! {
    /// the clip open in the small player (its file path / cloud rel): rows rebuilt -> it follows its row
    static PV: RefCell<Option<String>> = const { RefCell::new(None) };
    /// the big player was opened from here: closing it brings the window back as it was (place, tab, ticks)
    static BACK: Cell<bool> = const { Cell::new(false) };
}

/// the big player closed: back to the Storage window when the clip was opened from it
pub fn player_closed(a: &AppWindow) {
    if BACK.with(|b| b.replace(false)) {
        a.global::<Ecm>().set_open(true);
    }
}

fn row_key(r: &EcmRow) -> String {
    if r.path.is_empty() { r.rel.to_string() } else { r.path.to_string() }
}

/// close the small player (the window closed, another place / tab / sort)
pub fn pv_stop(a: &AppWindow) {
    let e = a.global::<Ecm>();
    if e.get_pv_row() < 0 {
        return;
    }
    e.set_pv_row(-1);
    PV.with(|p| *p.borrow_mut() = None);
    if a.get_player_open() {
        a.global::<crate::Play>().invoke_close();
    }
}

/// the rows were filled again: the open clip keeps its player at its new row, or it closes when it's gone
pub fn pv_follow(a: &AppWindow) {
    let e = a.global::<Ecm>();
    let Some(k) = PV.with(|p| p.borrow().clone()) else { return };
    let rows = e.get_rows();
    match (0..rows.row_count()).find(|&i| rows.row_data(i).is_some_and(|r| row_key(&r) == k)) {
        Some(i) => e.set_pv_row(i as i32),
        None => pv_stop(a),
    }
}

pub fn wire(app: &AppWindow) {
    let e = app.global::<Ecm>();
    let w = app.as_weak();
    e.on_near(move |first, n| {
        if let Some(a) = w.upgrade() {
            pics::near(&a, first, n);
        }
    });
    {
        let w = app.as_weak();
        e.on_play_row(move |i| {
            let Some(a) = w.upgrade() else { return };
            let e = a.global::<Ecm>();
            if e.get_pv_row() == i {
                pv_stop(&a);
                return;
            }
            let Some(r) = e.get_rows().row_data(i as usize) else { return };
            let Some(l) = lib() else { return };
            // the library's clip for this row, tried in turn: its index, its file on this PC, then (an Echo Cloud row:
            // `path` is the cloud's own key) the clip at the same place on this PC, a cloud-only clip with that rel
            // (it streams, cloud::play_path), or a clip on this PC with the same file name
            let rel = r.rel.to_string();
            let name = std::path::Path::new(&rel).file_name().map(|f| f.to_string_lossy().to_lowercase());
            let idx = (r.idx >= 0 && (r.idx as usize) < l.len())
                .then_some(r.idx as usize)
                .or_else(|| (!r.path.is_empty()).then(|| l.index_of_path(std::path::Path::new(r.path.as_str()))).flatten())
                .or_else(|| (!rel.is_empty()).then(|| l.index_of_path(&l.root().join(&rel))).flatten())
                .or_else(|| (!rel.is_empty()).then(|| (0..l.len()).find(|&i| l.clip(i).cloud.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(&rel)))).flatten())
                .or_else(|| {
                    name.as_ref()?;
                    (0..l.len()).find(|&i| {
                        let c = l.clip(i);
                        !c.gone.get() && c.path.file_name().map(|f| f.to_string_lossy().to_lowercase()) == name
                    })
                });
            let Some(idx) = idx else {
                crate::toast(&a, "Echo can't find this clip in your library yet - try again in a moment.".to_string());
                return;
            };
            let pl = a.global::<crate::Play>();
            pl.set_inline(false);
            pl.set_inline_active(false);
            PV.with(|p| *p.borrow_mut() = Some(row_key(&r)));
            e.set_pv_row(i);
            crate::cloud_live::play_idx(idx);
            e.set_refocus(e.get_refocus() + 1); // the window keeps the keys (Space, Esc)
        });
    }
    {
        let w = app.as_weak();
        e.on_pv_close(move || {
            if let Some(a) = w.upgrade() {
                pv_stop(&a);
            }
        });
    }
    {
        let w = app.as_weak();
        e.on_pv_toggle(move || {
            if let Some(a) = w.upgrade() {
                a.global::<crate::Play>().invoke_toggle_pause();
            }
        });
    }
    {
        let w = app.as_weak();
        e.on_pv_big(move || {
            let Some(a) = w.upgrade() else { return };
            let e = a.global::<Ecm>();
            e.set_pv_row(-1);
            PV.with(|p| *p.borrow_mut() = None);
            e.set_open(false);
            e.invoke_closed();
            BACK.with(|b| b.set(true));
            a.invoke_focus_player();
        });
    }
}

/// Settings > Clips & Storage "What's using space": size per top folder (game, or "Main folder"), biggest first, at
/// most 8 rows (the rest as "Other"), and the total
pub fn usage(lib: &crate::library::LibModel) -> (Vec<(String, u64)>, u64) {
    let mut per: std::collections::BTreeMap<String, u64> = Default::default();
    for c in lib.all().iter().filter(|c| !c.gone.get() && c.cloud.is_none()) {
        *per.entry(if c.folder.is_empty() { "Main folder".to_string() } else { c.folder.split('/').next().unwrap_or("").to_string() }).or_default() += c.size;
    }
    let mut usage: Vec<(String, u64)> = per.into_iter().collect();
    usage.sort_by(|a, b| b.1.cmp(&a.1));
    if usage.len() > 8 {
        let rest: u64 = usage[7..].iter().map(|x| x.1).sum();
        usage.truncate(7);
        usage.push(("Other".into(), rest));
    }
    let total = usage.iter().map(|x| x.1).sum();
    (usage, total)
}
