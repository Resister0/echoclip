//! The Storage window (ui/space.slint): on the left every place with its meter (This PC, Echo Cloud, the other clouds view only) and the
//! games there with what each one takes, on the right the clips with a search box. This file is the This PC place and what all places
//! share; Echo Cloud's list is in cloud.rs. This PC uses the checks in tidy.rs: a filter and a tip for each one that finds something,
//! Remove from this PC (the cloud keeps it) and Delete (lib_del's dialogs + Undo).
use crate::i18n::tr;
use crate::library::{self, LibModel};
use crate::{space_find, AppWindow, Ecm, EcmCat, EcmPlace, EcmRow, EcmTab};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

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
        note: match lib().map(|l| crate::lib_import::disk_free(&l.thumbs_dir)).unwrap_or(0) {
            0 => "".into(),
            free => format!("{} free", library::fmt_size(free)).into(),
        },
    }];
    for c in a.get_cloud_uses().iter() {
        let ec = c.name == "Echo Cloud";
        v.push(EcmPlace { key: if ec { "ec".into() } else { c.name.clone() }, name: c.name.clone(), used: c.text.clone(), frac: c.frac.clamp(0.0, 1.0), view_only: !ec, note: if ec { "" } else { "view only" }.into() });
    }
    if let Some(t) = crate::cloud::space_test() {
        for c in t["places"].as_array().into_iter().flatten() {
            let (s, view_only) = (|k: &str| c[k].as_str().unwrap_or(""), c["key"] != "ec");
            v.push(EcmPlace { key: s("key").into(), name: s("name").into(), used: s("used").into(), frac: c["frac"].as_f64().unwrap_or(0.0) as f32, view_only, note: if view_only { "view only" } else { "" }.into() });
        }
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
    side::start(a);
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
    let Some(l) = lib() else { return };
    let files: Vec<echo_core::recorder::CloudFile> = match (crate::cloud::space_test(), crate::rec_core::rec()) {
        (Some(v), _) => serde_json::from_value(v["files"].clone()).unwrap_or_default(),
        (_, Some(r)) => r.cloud_files(),
        _ => return,
    };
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
    let total = files.len();
    let shown = |f: &echo_core::recorder::CloudFile| {
        let name = if f.name.is_empty() { f.rel.rsplit('/').next().unwrap_or(&f.rel) } else { &f.name };
        name.trim_end_matches(".mp4").to_string()
    };
    let mut files = side::narrow(a, files, |f| library::game_of_rel(&f.rel), |f| f.size, |f| format!("{} {}", shown(f), f.rel));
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
            bits.push(tr(&library::ago(std::time::UNIX_EPOCH + std::time::Duration::from_secs(f.modified))));
            if !f.folder.is_empty() {
                bits.push(f.folder.clone());
            }
            let name = c.as_ref().map(|c| c.shown.clone()).unwrap_or_else(|| shown(f));
            let icon = side::icon(&library::game_of_rel(&f.rel));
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
                len: c.as_ref().and_then(|c| c.dur).map(library::fmt_dur).unwrap_or_default().into(),
                has_icon: icon.is_some(),
                icon: icon.unwrap_or_default(),
            }
        })
        .collect();
    e.set_tabs(ModelRc::new(VecModel::<EcmTab>::default()));
    e.set_tips(ModelRc::new(VecModel::<EcmCat>::default()));
    side::put(a, rows, vec![], if total == 0 { "No clips there yet." } else { "" });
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
    if !e.get_open() {
        side::start(a);
    }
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
    // only what is still on this PC: the checks may be older than a clip that was just removed here
    let here: HashSet<usize> = all.iter().copied().collect();
    let ids = |v: Vec<PathBuf>| -> Vec<usize> { v.iter().filter_map(|p| l.index_of_path(p)).filter(|i| here.contains(i)).collect() };
    let (twice_ids, short_ids) = (ids(twice), ids(short));
    let size = |ids: &[usize]| library::fmt_size(ids.iter().map(|&i| l.clip(i).size).sum());
    // the filter: All, and the ones that find something
    let mut tabs = vec![EcmTab { key: "all".into(), label: "All".into(), n: all.len() as i32 }];
    if !both.is_empty() {
        tabs.push(EcmTab { key: "both".into(), label: "In the cloud".into(), n: both.len() as i32 });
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
    let mut tip = |key: &str, n: usize, label: String, sub: String| tips.push(EcmCat { key: key.into(), label: label.into(), sub: sub.into(), n: n as i32 });
    let tick_twice = ids(twice_tick.into_iter().collect());
    if !both.is_empty() {
        let (n, fr) = (both.len(), size(&both));
        match n {
            1 => tip("both", 1, "1 clip is in the cloud too".into(), format!("Frees {fr} here. It stays in the cloud.")),
            _ => tip("both", n, format!("{n} clips are in the cloud too"), format!("Frees {fr} here. They stay in the cloud.")),
        }
    }
    if groups > 0 && !tick_twice.is_empty() {
        let fr = size(&tick_twice);
        match groups {
            1 => tip("twice", tick_twice.len(), "1 clip was saved twice".into(), format!("Frees {fr}. The latest one stays.")),
            _ => tip("twice", tick_twice.len(), format!("{groups} clips were saved twice"), format!("Frees {fr}. The latest of each stays.")),
        }
    }
    if !short_ids.is_empty() {
        let n = short_ids.len();
        tip("short", n, if n == 1 { "1 clip is under 5 seconds".into() } else { format!("{n} clips are under 5 seconds") }, format!("Frees {}.", size(&short_ids)));
    }
    // the list
    let mut v = side::narrow(a, all.clone(), |&i| l.clip(i).game.clone(), |&i| l.clip(i).size, |&i| l.search_text(&l.clip(i)));
    match show.as_str() {
        // the clips of a pair stay together, in the order they were found
        "twice" => v = { let left: HashSet<usize> = v.into_iter().collect(); twice_ids.iter().copied().filter(|i| left.contains(i)).collect() },
        "both" | "short" => {
            let these: HashSet<usize> = if show == "both" { &both } else { &short_ids }.iter().copied().collect();
            v.retain(|i| these.contains(i));
        }
        _ => {}
    }
    match (show.as_str(), sort.as_str()) {
        ("twice", _) => {} // a group stays together
        (_, "big") => v.sort_by_key(|&i| std::cmp::Reverse(l.clip(i).size)),
        (_, "old") => v.sort_by_key(|&i| l.clip(i).mtime),
        _ => v.sort_by_key(|&i| std::cmp::Reverse(l.clip(i).mtime)),
    }
    // what was ticked stays ticked whatever is searched or picked on the left; a tip's Select ticks that check's clips instead
    let presel = PRESEL.with(|p| p.take());
    let keep: HashSet<String> = if presel.is_some() { HashSet::new() } else { picked(a).into_iter().map(|r| r.path.to_string()).collect() };
    let tick: HashSet<usize> = match presel.as_deref() {
        Some("twice") => tick_twice.iter().copied().collect(),
        Some("short") => short_ids.iter().copied().collect(),
        Some("both") => both.iter().copied().collect(),
        _ => HashSet::new(),
    };
    let row = |i: usize| {
        let c = l.clip(i);
        let path = path_of(i).to_string_lossy().to_string();
        let d = c.dur.or_else(|| durs.get(&c.path).copied()).unwrap_or(0.0);
        let icon = side::icon(&c.game);
        EcmRow {
            on: if presel.is_some() { tick.contains(&i) } else { keep.contains(&path) },
            path: path.into(),
            rel: "".into(),
            name: c.shown.clone().into(),
            sub: if c.game.is_empty() { tr(&library::ago(c.mtime)) } else { format!("{} · {}", tr(&library::ago(c.mtime)), c.game) }.into(),
            size: c.size as f32,
            thumb: Default::default(),
            has_thumb: false,
            st: if l.backed_up(i) { "both" } else { "pconly" }.into(),
            idx: i as i32,
            size_text: library::fmt_size(c.size).into(),
            len: if d > 0.0 { library::fmt_dur(d) } else { String::new() }.into(),
            has_icon: icon.is_some(),
            icon: icon.unwrap_or_default(),
        }
    };
    let rows: Vec<EcmRow> = v.iter().map(|&i| row(i)).collect();
    let rest: Vec<EcmRow> = if keep.is_empty() {
        vec![]
    } else {
        let listed: HashSet<usize> = v.iter().copied().collect();
        all.iter().filter(|i| !listed.contains(i) && keep.contains(path_of(**i).to_string_lossy().as_ref())).map(|&i| row(i)).collect()
    };
    e.set_tabs(ModelRc::new(VecModel::from(tabs)));
    e.set_tips(ModelRc::new(VecModel::from(tips)));
    side::put(a, rows, rest, if all.is_empty() { "No clips on this PC yet." } else if !checked { "Looking through this PC…" } else { "" });
}

/// a tip's "Select" (again = back to All)
pub fn cat(a: &AppWindow, key: &str) {
    let e = a.global::<Ecm>();
    let off = e.get_show() == key;
    side::whole(a);
    e.set_show(if off { "all".into() } else { key.into() });
    if !off {
        PRESEL.with(|p| *p.borrow_mut() = Some(key.to_string()));
    }
    fill(a);
}

/// every ticked clip, also the ones the search or the picked game leaves out of the list
pub fn picked(a: &AppWindow) -> Vec<EcmRow> {
    let rows = a.global::<Ecm>().get_rows();
    let mut v: Vec<EcmRow> = (0..rows.row_count()).filter_map(|i| rows.row_data(i)).filter(|r| r.on).collect();
    v.extend(side::unlisted());
    v
}

/// the line at the bottom: how many are ticked and what each button does with them. The first button: This PC removes the ones the
/// cloud has too, Echo Cloud downloads the ones that are only there
pub fn sum(a: &AppWindow) {
    let e = a.global::<Ecm>();
    let rows = e.get_rows();
    let (all, away) = (rows.row_count(), side::unlisted().len());
    let sel = picked(a);
    let n = sel.len();
    let bytes = |v: &[&EcmRow]| library::fmt_size(v.iter().map(|r| r.size as u64).sum());
    let pc = e.get_place() == "pc";
    let first: Vec<&EcmRow> = sel.iter().filter(|r| r.st == if pc { "both" } else { "only" }).collect();
    let f = first.len();
    e.set_n_on(n as i32);
    e.set_all_on(space_find::ticked(n - away, all).max(i32::from(away > 0)));
    e.set_sel_text(if n == 0 { "Select all".into() } else if away > 0 { format!("{n} selected, {away} not in this list").into() } else { format!("{n} selected").into() });
    e.set_a_text(if f == 0 { "".into() } else if pc { format!("Remove {f} from this PC").into() } else { format!("Download {f}").into() });
    e.set_a_size(bytes(&first).into());
    e.set_d_text(format!("Delete {n}").into());
    e.set_d_size(bytes(&sel.iter().collect::<Vec<_>>()).into());
    // "Download cloud-only ones first" only matters when some of them are
    e.set_show_dl(!pc && f > 0);
}

/// What the places share: the games on the left, the search, and the ticked clips that aren't in the list right now
pub mod side {
    use crate::library;
    use crate::space_find::{self, Search, NO_GAME};
    use crate::{AppWindow, Ecm, EcmGroup, EcmRow};
    use slint::{ComponentHandle, Image, Model, ModelRc, VecModel};
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        static UNLISTED: RefCell<Vec<EcmRow>> = const { RefCell::new(vec![]) };
        /// the games' pictures of the place that shows, for its rows
        static ICONS: RefCell<HashMap<String, Image>> = RefCell::new(HashMap::new());
    }

    pub fn unlisted() -> Vec<EcmRow> {
        UNLISTED.with(|u| u.borrow().clone())
    }

    /// a question about ticked clips says how many of them the list doesn't show (`of` = the ones it is about)
    pub fn with_note(msg: String, of: impl Fn(&EcmRow) -> bool) -> String {
        match crate::lib_del::hid_note(unlisted().iter().filter(|r| of(r)).count()) {
            n if n.is_empty() => msg,
            n => format!("{} {}", crate::i18n::tr(&n), crate::i18n::tr(&msg)),
        }
    }

    /// no search and no game picked
    pub fn whole(a: &AppWindow) {
        let e = a.global::<Ecm>();
        e.set_query("".into());
        e.set_game("".into());
    }

    /// another place, or the window opens: everything shown, nothing ticked
    pub fn start(a: &AppWindow) {
        let e = a.global::<Ecm>();
        whole(a);
        e.set_show("all".into());
        e.set_groups(ModelRc::new(VecModel::<EcmGroup>::default()));
        e.set_rows(ModelRc::new(VecModel::<EcmRow>::default()));
        UNLISTED.with(|u| u.borrow_mut().clear());
    }

    /// the box in front of "Select all": ticks every clip in the list; when some are ticked it takes all of them off, unlisted ones too
    pub fn all(a: &AppWindow) {
        let e = a.global::<Ecm>();
        let on = e.get_all_on() == 0;
        let rows = e.get_rows();
        for i in 0..rows.row_count() {
            if let Some(mut r) = rows.row_data(i).filter(|r| r.on != on) {
                r.on = on;
                rows.set_row_data(i, r);
            }
        }
        UNLISTED.with(|u| u.borrow_mut().clear());
        super::sum(a);
    }

    /// a game's picture, there once narrow() ran
    pub fn icon(game: &str) -> Option<Image> {
        ICONS.with(|i| i.borrow().get(&space_find::group_of(game)).cloned())
    }

    /// puts the games on the left (of all the clips at the place) and leaves over what the picked game and the search let through
    pub fn narrow<C>(a: &AppWindow, clips: Vec<C>, game: impl Fn(&C) -> String, size: impl Fn(&C) -> u64, text: impl Fn(&C) -> String) -> Vec<C> {
        let e = a.global::<Ecm>();
        let groups = space_find::groups(clips.iter().map(|c| (space_find::group_of(&game(c)), size(c))));
        if let Some(l) = super::lib() {
            ICONS.with(|i| *i.borrow_mut() = l.icons_of(groups.iter().map(|g| g.key.as_str())));
        }
        if !groups.iter().any(|g| e.get_game() == g.key) {
            e.set_game("".into()); // its last clip went
        }
        let picked = e.get_game().to_string();
        let total: u64 = groups.iter().map(|g| g.size).sum();
        let name = |k: &str| if k == NO_GAME { "No game".to_string() } else { k.to_string() };
        let mut v = vec![EcmGroup { key: "".into(), name: "All clips".into(), size: library::fmt_size(total).into(), ..Default::default() }];
        v.extend(groups.iter().map(|g| {
            let icon = icon(&g.key);
            EcmGroup { key: g.key.clone().into(), name: name(&g.key).into(), size: library::fmt_size(g.size).into(), has_icon: icon.is_some(), icon: icon.unwrap_or_default() }
        }));
        e.set_groups(ModelRc::new(VecModel::from(v)));
        e.set_title(if picked.is_empty() { "All clips".into() } else { name(&picked).into() });
        let q = Search::new(&e.get_query());
        clips.into_iter().filter(|c| (picked.is_empty() || space_find::group_of(&game(c)) == picked) && (q.is_empty() || q.finds(&text(c).to_lowercase()))).collect()
    }

    /// the clips into the list. `rest` = ticked ones that aren't in it, `none` = why the place has no clips at all ("" = it has some)
    pub fn put(a: &AppWindow, rows: Vec<EcmRow>, rest: Vec<EcmRow>, none: &str) {
        let e = a.global::<Ecm>();
        e.set_empty(if !rows.is_empty() { "" } else if !none.is_empty() { none } else if !e.get_query().trim().is_empty() { "No clips match this search or filter." } else { "Nothing here with this filter." }.into());
        e.set_biggest(rows.iter().map(|r| r.size).fold(1.0, f32::max));
        e.set_rows(ModelRc::new(VecModel::from(rows)));
        UNLISTED.with(|u| *u.borrow_mut() = rest);
        super::pv_follow(a);
        super::sum(a);
        super::pics::fresh(a);
    }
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
    let msg = side::with_note(msg, |r| r.st == "both");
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
                crate::cloud::space_forget(); // its list says which clips are on this PC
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
    crate::lib_del::delete_from(a, l, ids, side::unlisted().len());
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
