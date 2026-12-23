//! The library: reads the real clips folder + Echo's existing thumbnails (<clips>/.thumbs/<stem>.jpg, .dur,
//! .scrub.jpg) and Echo's favourites + tags/notes (favorites.json, meta.json - the same files Echo uses).
//! Writes ONLY favorites.json and meta.json (atomic tmp + rename, other fields kept). Rename / move / delete are
//! look-only until the real port calls recorder.rs (they also have to update cloud.json).
//! Thumbnails are decoded on a background thread and only for cards on (or near) the screen; at most CACHE_MAX
//! stay in memory, the least recently shown are dropped first.
use crate::{Card, FLine, FOpt, GridRow, NavItem};
use slint::{Image, Model, ModelNotify, ModelRc, ModelTracker, Rgb8Pixel, SharedPixelBuffer, SharedString, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::time::SystemTime;

// 40 (was 64): the card pictures are 720 px now (9 Nov) - still more than a screenful, about the same memory
const CACHE_MAX: usize = 40;

pub struct Clip {
    pub path: PathBuf,
    /// file name without extension = Echo's key for favourites / meta / thumbnails
    pub name: String,
    /// folder inside the clips folder ("" = top level, "FiveM/Heists" = sub-folder)
    pub folder: String,
    /// Echo's gameOf(): the folder, else the name before the date ("" = no game)
    pub game: String,
    pub shown: String,
    pub mtime: SystemTime,
    pub secs: i64,
    pub size: u64,
    pub dur: Option<f64>,
    pub thumbs: PathBuf,
    /// a picture made by the prototype itself (trimmed copies) instead of Echo's .thumbs/<name>.jpg
    pub own_thumb: Option<PathBuf>,
    pub edited: bool,
    pub rec: bool,
    pub sound: bool,
    /// the file was deleted outside Echo (file manager): kept as an id, never shown or counted
    pub gone: std::cell::Cell<bool>,
    /// a cloud-only clip (in Echo's cloud.json, not on this PC): its rel ("Valorant/x.mp4"); path = where
    /// it would be on this PC (missing). It plays from the cloud (cloud::play_path).
    pub cloud: Option<String>,
}

/// the newest clip for a drawing of a share link: its name, game, length and picture; all empty = no clips yet
pub fn newest_card(fps: u32) -> (String, String, String, String) {
    let Some(l) = crate::LIB.with(|l| l.borrow().clone()) else { return Default::default() };
    let all = l.all.borrow();
    let mut new: Vec<_> = all.iter().filter(|c| !c.gone.get() && !c.rec).collect();
    new.sort_unstable_by_key(|c| std::cmp::Reverse(c.mtime)); // only the newest ones are looked for on the disk, not a whole library
    let Some(c) = new.into_iter().take(30).find(|c| c.thumb().is_file()) else { return Default::default() };
    (c.shown.clone(), c.game.clone(), c.dur.map(|d| crate::community::clip::clock(d) + &if fps >= 90 { " · ".to_string() + &crate::i18n::tr("{} fps").replace("{}", &fps.to_string()) } else { String::new() }).unwrap_or_default(), c.thumb().to_string_lossy().into_owned())
}

impl Clip {
    pub fn thumb(&self) -> PathBuf {
        if let Some(t) = &self.own_thumb {
            return t.clone();
        }
        self.thumbs.join(format!("{}.jpg", self.name))
    }
    pub fn scrub(&self) -> PathBuf {
        self.thumbs.join(format!("{}.scrub.jpg", self.name))
    }
}

pub fn find_clips_dir() -> PathBuf {
    // a folder given on the command line (testing) - never a flag: "Start with Windows" runs Echo with
    // --autostart, which used to become the clips folder = 0 clips after a reboot until Echo was restarted by hand
    // (10 Nov 2026)
    if let Some(a) = std::env::args().skip(1).find(|a| !a.starts_with('-') && Path::new(a).is_dir()) {
        return PathBuf::from(a);
    }
    if let Ok(d) = std::env::var("ECHO_CLIPS") {
        return PathBuf::from(d);
    }
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_default();
    // Echo's own settings file (same place Echo reads it)
    let mut cands = vec![];
    if let Ok(p) = std::env::var("ECHO_SETTINGS") {
        cands.push(PathBuf::from(p));
    }
    // Echo's folder (EchoClip, or Clipper until it's renamed - echo_core::settings::data_dir), then the usual places
    // under both names
    cands.push(echo_core::settings::Settings::path());
    for name in [echo_core::settings::DIR_NAME, echo_core::settings::OLD_DIR_NAME] {
        if let Ok(x) = std::env::var("XDG_CONFIG_HOME") {
            cands.push(PathBuf::from(x).join(name).join("settings.json"));
        }
        cands.push(PathBuf::from(&home).join(".config").join(name).join("settings.json"));
    }
    for c in cands {
        if let Some(d) = read_text(&c)
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v.get("clips_dir").and_then(|d| d.as_str()).map(PathBuf::from))
        {
            if d.is_dir() {
                return d;
            }
        }
    }
    echo_core::settings::videos_dir().join("EchoClips")
}

/// Echo's DATE_RE: " YYYY-MM-DD HH-MM-SS..." at the end of a name -> where it starts
fn date_at(name: &str) -> Option<usize> {
    let b = name.as_bytes();
    // " dddd-dd-dd dd-dd-dd" = 20 bytes
    (0..b.len().saturating_sub(19)).find(|&i| {
        let p = &b[i..i + 20];
        let d = |k: usize| p[k].is_ascii_digit();
        p[0] == b' ' && d(1) && d(2) && d(3) && d(4) && p[5] == b'-' && d(6) && d(7) && p[8] == b'-' && d(9) && d(10) && p[11] == b' '
            && d(12) && d(13) && p[14] == b'-' && d(15) && d(16) && p[17] == b'-' && d(18) && d(19)
    })
}

fn is_edited(name: &str) -> bool {
    // /\((edit|trim)( \d+)?\)$/
    let Some(inner) = name.strip_suffix(')').and_then(|s| s.rfind('(').map(|i| &s[i + 1..])) else { return false };
    let (w, n) = inner.split_once(' ').unwrap_or((inner, ""));
    (w == "edit" || w == "trim") && (n.is_empty() || n.chars().all(|c| c.is_ascii_digit()))
}

/// The time in a clip's name ("FiveM 2026-11-26 11-59-35").
fn name_time(name: &str) -> Option<SystemTime> {
    let i = date_at(name)?;
    let t = name.get(i + 1..i + 20)?;
    let n = |r: std::ops::Range<usize>| t.get(r).and_then(|x| x.parse::<u32>().ok());
    let t = chrono::NaiveDate::from_ymd_opt(n(0..4)? as i32, n(5..7)?, n(8..10)?)?.and_hms_opt(n(11..13)?, n(14..16)?, n(17..19)?)?;
    let secs = t.and_local_timezone(chrono::Local).earliest()?.timestamp();
    (secs > 0).then(|| SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs as u64))
}

/// Newest or oldest first by (time, the edit's own time). An edit counts as made right after its original: with Newest
/// first it stands just before it (the newest edit first), with Oldest first just after it.
fn time_order(a: (SystemTime, Option<SystemTime>), b: (SystemTime, Option<SystemTime>), new: bool) -> std::cmp::Ordering {
    let o = a.0.cmp(&b.0).then(a.1.cmp(&b.1));
    if new { o.reverse() } else { o }
}

/// Where edits stand in the library: next to the clip they were made from, not at the day of the edit. The original's
/// time - or, when that clip is gone, the time in the edit's name. (clip, its time, the edit's own time)
fn edit_spots(all: &[&Clip]) -> HashMap<usize, (SystemTime, SystemTime)> {
    let edits: Vec<(usize, String)> =
        all.iter().enumerate().filter(|(_, c)| c.edited).filter_map(|(i, c)| crate::cleanup::edit_base(&c.name).map(|b| (i, b))).collect();
    if edits.is_empty() {
        return HashMap::new();
    }
    let mut orig: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, c) in all.iter().enumerate().filter(|(_, c)| !c.edited) {
        orig.entry(c.name.as_str()).or_default().push(i);
    }
    edits
        .into_iter()
        .filter_map(|(i, base)| {
            // the same name in another folder: the one in the edit's own folder wins
            let o = orig.get(base.as_str()).and_then(|v| v.iter().find(|&&o| all[o].folder == all[i].folder).or(v.first()));
            let t = o.map(|&o| all[o].mtime).or_else(|| name_time(&base))?;
            Some((i, (t, all[i].mtime)))
        })
        .collect()
}

pub fn scan(root: &Path) -> Vec<Clip> {
    let thumbs = root.join(".thumbs");
    let mut out = vec![];
    fn walk(dir: &Path, rel: &str, depth: u32, thumbs: &Path, out: &mut Vec<Clip>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let Ok(md) = e.metadata() else { continue };
            if md.is_dir() {
                if depth < 5 {
                    let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
                    walk(&p, &r, depth + 1, thumbs, out);
                }
                continue;
            }
            let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !matches!(ext.as_str(), "mp4" | "mkv" | "mov" | "webm") {
                continue;
            }
            if let Some(c) = make_clip(&p, rel, thumbs, &md) {
                out.push(c);
            }
        }
    }
    walk(root, "", 0, &thumbs, &mut out);
    out.sort_by(|a, b| b.mtime.cmp(&a.mtime));
    out
}

fn make_clip(p: &Path, rel: &str, thumbs: &Path, md: &std::fs::Metadata) -> Option<Clip> {
    let stem = p.file_stem()?.to_string_lossy().to_string();
    let dur = std::fs::read_to_string(thumbs.join(format!("{stem}.dur"))).ok().and_then(|s| s.trim().parse().ok());
    let dated = date_at(&stem);
    let game = if !rel.is_empty() {
        rel.to_string()
    } else {
        match dated {
            Some(i) if !matches!(&stem[..i], "Clip" | "Montage" | "Recording") => stem[..i].to_string(),
            _ => String::new(),
        }
    };
    let mtime = md.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    Some(Clip {
        shown: shown_name(&stem),
        edited: is_edited(&stem),
        rec: stem.starts_with("Recording"),
        sound: game.eq_ignore_ascii_case("sounds"),
        thumbs: thumbs.to_path_buf(),
        own_thumb: None,
        gone: Default::default(),
        cloud: None,
        name: stem,
        folder: rel.to_string(),
        game,
        secs: mtime.duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0),
        mtime,
        size: md.len(),
        dur,
        path: p.to_path_buf(),
    })
}

/// 12 Nov 2026: the game of a cloud clip "Valorant/x.mp4" like cloud_clip() works it out (its folder,
/// else the name before the date; "" = no game)
pub fn game_of_rel(rel: &str) -> String {
    if let Some((folder, _)) = rel.rsplit_once('/') {
        return folder.to_string();
    }
    let stem = Path::new(rel).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    match date_at(&stem) {
        Some(i) if !matches!(&stem[..i], "Clip" | "Montage" | "Recording") => stem[..i].to_string(),
        _ => String::new(),
    }
}

/// a cloud-only clip (Echo's cloud.json entry that isn't on this PC)
pub fn cloud_clip(root: &Path, rel: &str, size: u64, modified: u64) -> Option<Clip> {
    let p = root.join(rel);
    let stem = p.file_stem()?.to_string_lossy().to_string();
    let folder = rel.rsplit_once('/').map(|x| x.0.to_string()).unwrap_or_default();
    let thumbs = root.join(".thumbs");
    let dur = std::fs::read_to_string(thumbs.join(format!("{stem}.dur"))).ok().and_then(|s| s.trim().parse().ok());
    let game = if !folder.is_empty() {
        folder.clone()
    } else {
        match date_at(&stem) {
            Some(i) if !matches!(&stem[..i], "Clip" | "Montage" | "Recording") => stem[..i].to_string(),
            _ => String::new(),
        }
    };
    let mtime = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(modified);
    Some(Clip {
        shown: shown_name(&stem),
        edited: is_edited(&stem),
        rec: stem.starts_with("Recording"),
        sound: game.eq_ignore_ascii_case("sounds"),
        thumbs,
        own_thumb: None,
        gone: Default::default(),
        cloud: Some(rel.to_string()),
        name: stem,
        folder,
        game,
        secs: modified as i64,
        mtime,
        size,
        dur,
        path: p,
    })
}

/// Echo's shownName: the name without " (Echo)" (that part is only in the file name, for Discord). also for
/// renamed clips without a date - renaming keeps " (Echo)" in the file name, so it must not show up then either.
pub fn shown_name(stem: &str) -> String {
    if date_at(stem).is_some() {
        return stem.replace(" (Echo)", "");
    }
    stem.strip_suffix(" (Echo)").unwrap_or(stem).to_string()
}

/// a clip file that appeared after the scan (e.g. a trimmed copy), `root` = the clips folder
/// every real folder on disk under the clips folder, 5 levels deep (also empty ones, like Echo's sidebar)
fn walk_dirs(root: &Path) -> BTreeSet<String> {
    fn walk(dir: &Path, rel: &str, depth: u32, out: &mut BTreeSet<String>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            if !e.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_string();
            let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            if folder_reserved(&r) {
                continue;
            }
            out.insert(r.clone());
            if depth < 4 {
                walk(&e.path(), &r, depth + 1, out);
            }
        }
    }
    let mut set = BTreeSet::new();
    walk(root, "", 0, &mut set);
    set
}

/// what the disk sync reads from the disk - gathered on a worker, applied by `LibModel::sync_apply`
pub struct DiskScan {
    root_ok: bool,
    /// the folders on disk (the sidebar's folder list)
    dirs: BTreeSet<String>,
    on_disk: HashSet<PathBuf>,
    conly: Vec<(String, u64, u64)>,
    /// clip files the library doesn't know yet, already read (settled: not written to for 3 s)
    new_clips: Vec<Clip>,
}

/// the clips tree (depth 5), Echo's cloud-only files and the new clips (`known` = the library's
/// files, `LibModel::known_paths`). Blocking: run it on a worker.
pub fn disk_scan(root: &Path, known: HashSet<PathBuf>) -> DiskScan {
    let mut on_disk: HashSet<PathBuf> = HashSet::new();
    fn walk(dir: &Path, depth: u32, out: &mut HashSet<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let p = e.path();
            match e.file_type() {
                Ok(t) if t.is_dir() => {
                    if depth < 5 {
                        walk(&p, depth + 1, out);
                    }
                }
                Ok(_) => {
                    let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
                    if matches!(ext.as_str(), "mp4" | "mkv" | "mov" | "webm") {
                        out.insert(p);
                    }
                }
                _ => {}
            }
        }
    }
    if !root.is_dir() {
        return DiskScan { root_ok: false, dirs: BTreeSet::new(), on_disk, conly: vec![], new_clips: vec![] };
    }
    walk(root, 0, &mut on_disk);
    let conly = crate::cloud::cloud_only_files();
    let mut new_clips = vec![];
    for p in on_disk.difference(&known) {
        // a new file still being written (a recording / export) shows once it's settled
        let settled = std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() >= 3);
        if p.extension().is_some_and(|x| x == "tmp") || !settled {
            continue;
        }
        if let Some(c) = clip_from(p, root) {
            new_clips.push(c);
        }
    }
    DiskScan { root_ok: true, dirs: walk_dirs(root), on_disk, conly, new_clips }
}

pub fn clip_from(path: &Path, root: &Path) -> Option<Clip> {
    let md = std::fs::metadata(path).ok()?;
    let rel = path.parent()?.strip_prefix(root).ok()?.to_string_lossy().replace('\\', "/");
    make_clip(path, &rel, &root.join(".thumbs"), &md)
}

/// Echo's settings.json (hotkeys, storage limit), when it can be found
pub fn echo_settings() -> Option<serde_json::Value> {
    // the same file as the Settings page / Echo's settings.rs (settings::path)
    json_cached(&crate::settings::path()) // parsed again only when the file changed
}

/// a JSON file, parsed again only when its size / time changed (or it was written in the last
/// 2 s - coarse file times). Per thread.
pub fn json_cached(p: &Path) -> Option<serde_json::Value> {
    type Stamp = (Option<SystemTime>, u64);
    thread_local! {
        static CACHE: RefCell<HashMap<PathBuf, (Stamp, Option<serde_json::Value>)>> = RefCell::new(HashMap::new());
    }
    let md = std::fs::metadata(p).ok();
    let stamp: Stamp = (md.as_ref().and_then(|m| m.modified().ok()), md.as_ref().map_or(0, |m| m.len()));
    let settled = stamp.0.and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() >= 2);
    if md.is_some() && settled {
        if let Some(v) = CACHE.with(|c| c.borrow().get(p).filter(|x| x.0 == stamp).map(|x| x.1.clone())) {
            return v;
        }
    }
    let v: Option<serde_json::Value> = read_text(p).and_then(|s| serde_json::from_str(&s).ok());
    CACHE.with(|c| c.borrow_mut().insert(p.to_path_buf(), (stamp, v.clone())));
    v
}

/// A text file without its UTF-8 byte-order mark. Windows PowerShell 5's `Set-Content -Encoding utf8` and some
/// editors add one and serde_json refuses it (11 Nov 2026: settings.json with a BOM = "no settings" - the library
/// fell back to Videos\EchoClips; native_ui.json with a BOM lost every other key on the next save).
pub fn read_text(p: &Path) -> Option<String> {
    let s = std::fs::read_to_string(p).ok()?;
    Some(match s.strip_prefix('\u{feff}') {
        Some(t) => t.to_string(),
        None => s,
    })
}

/// Echo's fmtLen: 30 -> "30s", 180 -> "3m", 90 -> "1.5m"
pub fn fmt_len(s: u64) -> String {
    if s < 60 {
        format!("{s}s")
    } else if s % 60 == 0 {
        format!("{}m", s / 60)
    } else {
        // 29 Nov 2026: custom hotkey lengths ("1m 30s", was "1.5m")
        format!("{}m {}s", s / 60, s % 60)
    }
}

pub fn fmt_dur(s: f64) -> String {
    let s = s.max(0.0).round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Echo's ago()
pub fn ago(t: SystemTime) -> String {
    let d = SystemTime::now().duration_since(t).map(|d| d.as_secs()).unwrap_or(0);
    let dt: chrono::DateTime<chrono::Local> = t.into();
    if d < 60 {
        "just now".into()
    } else if d < 3600 {
        format!("{} min ago", d / 60)
    } else if d < 86400 {
        let h = d / 3600;
        format!("{h} hour{} ago", if h > 1 { "s" } else { "" })
    } else if d < 7 * 86400 {
        dt.format("%A").to_string()
    } else {
        dt.format("%-d %b %Y").to_string()
    }
}

/// Echo's fmtSize (decimal units)
pub fn fmt_size(b: u64) -> String {
    let b = b as f64;
    if b >= 1e9 {
        format!("{:.2} GB", b / 1e9)
    } else {
        format!("{:.1} MB", b / 1e6)
    }
}

fn day_start() -> i64 {
    let now = chrono::Local::now();
    now.date_naive().and_hms_opt(0, 0, 0).and_then(|d| d.and_local_timezone(chrono::Local).earliest()).map(|d| d.timestamp()).unwrap_or(0)
}

/// Echo's groupName(): Today / Yesterday / This week / "November 2026"
fn group_name(secs: i64, d0: i64) -> String {
    if secs >= d0 {
        "Today".into()
    } else if secs >= d0 - 86400 {
        "Yesterday".into()
    } else if secs >= d0 - 6 * 86400 {
        "This week".into()
    } else {
        chrono::DateTime::from_timestamp(secs, 0)
            .map(|d| crate::badge_when::in_lang(&d.with_timezone(&chrono::Local), false))
            .unwrap_or_default()
    }
}

/// natural order ("Clip 2" before "Clip 10"), case-insensitive - like localeCompare(..., {numeric: true})
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = a.peek().copied().filter(|c| c.is_ascii_digit()) {
                    na.push(c);
                    a.next();
                }
                let mut nb = String::new();
                while let Some(c) = b.peek().copied().filter(|c| c.is_ascii_digit()) {
                    nb.push(c);
                    b.next();
                }
                let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
                let o = ta.len().cmp(&tb.len()).then(ta.cmp(tb));
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
            }
            (Some(x), Some(y)) => {
                let o = x.to_lowercase().cmp(y.to_lowercase());
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
                a.next();
                b.next();
            }
        }
    }
}

/// the place of the only `true`
fn only(hits: impl Iterator<Item = bool>) -> Option<usize> {
    let mut at = hits.enumerate().filter(|h| h.1).map(|h| h.0);
    at.next().filter(|_| at.next().is_none())
}

/// write a small JSON file the way Echo can't half-read it: temp file + rename
pub(crate) fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let tmp = path.with_extension("json.proto-tmp");
    std::fs::write(&tmp, text).inspect_err(|_| drop(std::fs::remove_file(&tmp))).map_err(|e| e.to_string())?;
    // Windows: rename over an existing file can fail for a moment while Echo reads it - retry briefly
    let mut last = String::new();
    for _ in 0..20 {
        match std::fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last = e.to_string();
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
        }
    }
    let _ = std::fs::remove_file(&tmp);
    Err(last)
}

// ---------- folders (Echo's recorder.rs rules) ----------
/// Echo's own folders at the top level: never a game folder, never moved
const RESERVED_DIRS: [&str; 4] = ["Screenshots", "GIFs", "Audio", "Discord"];

/// Echo's clean_folder: "FiveM / Staff evidence\\" -> "FiveM/Staff evidence"
pub fn clean_folder(s: &str) -> String {
    s.split(|c| c == '/' || c == '\\')
        .map(|p| p.trim().chars().filter(|c| !r#":*?"<>|"#.contains(*c)).collect::<String>().trim().trim_end_matches('.').trim().to_string())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

/// hidden, or one of Echo's own folders at the top level
pub fn folder_reserved(rel: &str) -> bool {
    rel.split('/').any(|p| p.starts_with('.')) || rel.split('/').next().is_some_and(|f| RESERVED_DIRS.iter().any(|r| r.eq_ignore_ascii_case(f)))
}

/// "FiveM/Heists" -> "FiveM", "FiveM" -> ""
pub fn parent_of(f: &str) -> &str {
    f.rfind('/').map(|i| &f[..i]).unwrap_or("")
}

/// Windows: a folder with a clip open in a player / editor can't be moved for a moment (os error 5 / 32 / 33):
/// retry ~4 s like Echo's rename_patient, then a friendly message
fn rename_patient(from: &Path, to: &Path) -> Result<(), String> {
    let mut tries = 0;
    loop {
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if tries < 16 && matches!(e.raw_os_error(), Some(5) | Some(32) | Some(33)) => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            Err(e) => {
                return Err(if matches!(e.raw_os_error(), Some(5) | Some(32) | Some(33)) {
                    "A clip in this folder is open in another program (a video player or editor) - close it and try again".into()
                } else {
                    e.to_string()
                })
            }
        }
    }
}

/// to the Recycle Bin (Windows) / Trash (Linux: linux::trash - gio, else the Trash spec; never a plain delete) - Echo's delete_clip
fn recycle(p: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE, SHFILEOPSTRUCTW};
        // 16 Dec 2026: never a quiet delete for good with "Clip deleted - Undo" (recyclebin.rs)
        if let Some(why) = echo_core::recyclebin::bin_refuses(p) {
            return Err(why.into());
        }
        // pFrom must end with two NULs
        let mut from: Vec<u16> = p.as_os_str().to_string_lossy().replace('/', "\\").encode_utf16().collect(); // it takes no "/"
        from.extend([0, 0]);
        for k in 0..2 {
            let mut op = SHFILEOPSTRUCTW {
                hwnd: std::ptr::null_mut(),
                wFunc: FO_DELETE,
                pFrom: from.as_ptr(),
                pTo: std::ptr::null(),
                fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16,
                fAnyOperationsAborted: 0,
                hNameMappings: std::ptr::null_mut(),
                lpszProgressTitle: std::ptr::null(),
            };
            let r = unsafe { SHFileOperationW(&mut op) }; // SAFETY: the path list in `op` is double-NUL-terminated and lives through the call.
            if r == 0 && op.fAnyOperationsAborted == 0 && !p.exists() {
                return Ok(());
            }
            if k == 0 {
                // a preview / seek sheet of ours may still be reading it
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        }
        Err("Couldn't delete - the clip is open somewhere else (close the player / editor and try again)".into())
    }
    #[cfg(not(windows))]
    {
        // gio, else the Trash portal / the freedesktop Trash spec; never a permanent delete
        crate::linux::trash(p)
    }
}

/// Recycle Bin / Trash for any file (Screenshots page)
pub fn recycle_file(p: &Path) -> Result<(), String> {
    recycle(p)
}

/// one clip to move (`LibModel::move_many_bg`), plain data for the worker
pub struct MoveJob {
    idx: usize,
    from: PathBuf,
    /// the folder on disk it goes to / its name in the library ("" = the main folder)
    dir: PathBuf,
    folder: String,
    shown: String,
}

/// Echo's move_clip for one clip, on a worker. Err((the folder couldn't be made, message)).
fn move_file(j: &MoveJob, root: &Path) -> Result<PathBuf, (bool, String)> {
    std::fs::create_dir_all(&j.dir).map_err(|e| (true, e.to_string()))?;
    let new = j.dir.join(j.from.file_name().unwrap_or_default());
    if new.exists() {
        return Err((false, format!("{} already has a clip called \"{}\"", if j.folder.is_empty() { "The main folder" } else { &j.folder }, j.shown)));
    }
    rename_patient(&j.from, &new).map_err(|e| (false, e.replace("A clip in this folder is", &format!("\"{}\" is", j.shown))))?;
    // the old folder goes when it's empty now (Echo's remove_if_empty; an .echo-folder marker keeps it)
    if let Some(par) = j.from.parent().filter(|p| *p != root) {
        let _ = std::fs::remove_dir(par);
    }
    Ok(new)
}

/// what moving a folder's files did (on a worker)
pub struct FolderFiles {
    /// merge: which file went where (None = the folder itself was renamed)
    merged: Option<HashMap<PathBuf, PathBuf>>,
    /// clips renamed on a name clash ("x" -> "x (2)"): their tags / note / favourite follow on the UI thread
    renamed: Vec<(String, String)>,
    err: Option<String>,
}

/// Echo's folder merge, on a worker: every clip of `src` goes into `dst` (renamed "name (2)" on
/// clashes, their .thumbs files follow), its sub-folders come along unless `dst` has one with that name; `src`
/// goes when it's done
fn merge_files(src: &Path, dst: &Path, thumbs: &Path) -> FolderFiles {
    let mut ff = FolderFiles { merged: Some(HashMap::new()), renamed: vec![], err: None };
    let rd = match std::fs::read_dir(src) {
        Ok(rd) => rd,
        Err(e) => {
            ff.err = Some(e.to_string());
            return ff;
        }
    };
    for f in rd.flatten() {
        let p = f.path();
        if p.is_dir() {
            let to = dst.join(f.file_name());
            if !to.exists() {
                let _ = rename_patient(&p, &to);
            }
            continue;
        }
        if !p.is_file() || f.file_name() == ".echo-folder" || crate::savewait::in_the_making(&f.file_name().to_string_lossy()) {
            continue;
        }
        let stem = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let ext = p.extension().map(|x| format!(".{}", x.to_string_lossy())).unwrap_or_default();
        let mut to = dst.join(format!("{stem}{ext}"));
        let mut k = 2;
        while to.exists() {
            to = dst.join(format!("{stem} ({k}){ext}"));
            k += 1;
        }
        if let Err(e) = rename_patient(&p, &to) {
            ff.err = Some(e);
            return ff;
        }
        if let Some(m) = ff.merged.as_mut() {
            m.insert(p.clone(), to.clone());
        }
        let new_stem = to.file_stem().unwrap_or_default().to_string_lossy().to_string();
        if new_stem != stem {
            // a clip with this name was already there: both shared what's kept by name - the renamed one gets a copy,
            // the one that stayed keeps it (16 Dec 2026; it moved, and the clip that stayed lost its bookmarks / star)
            crate::lib_thumbs::copy_own_files(thumbs, &f.file_name().to_string_lossy(), &to.file_name().unwrap_or_default().to_string_lossy());
            ff.renamed.push((stem, new_stem));
        }
    }
    let _ = std::fs::remove_file(src.join(".echo-folder"));
    let _ = std::fs::remove_dir(src);
    ff
}

/// a checked clip rename (`LibModel::rename_prep`): the file move can run on a worker
pub struct RenamePrep {
    idx: usize,
    from: PathBuf,
    to: PathBuf,
    name: String,
    /// its cloud rel before (the cloud copy follows)
    follow: Option<String>,
}

/// one clip to delete (`LibModel::delete_plan`), plain data for the worker
pub struct DelJob {
    idx: usize,
    path: PathBuf,
    name: String,
    /// in the cloud / shared: its rel goes on cloud.json's keep_remote list
    cloud: bool,
    rel: String,
}

/// Echo's delete_clip for one clip, on a worker: Recycle Bin / Trash, an emptied folder goes, its
/// thumbnails go
fn delete_file(j: &DelJob, root: &Path, thumbs: &Path) -> Result<(), String> {
    recycle(&j.path)?;
    if let Some(par) = j.path.parent().filter(|p| *p != root) {
        let _ = std::fs::remove_dir(par);
    }
    // its .thumbs files (lib_thumbs: card720 / hero / frames too; the chosen picture moment, bookmarks, editor
    // project and captions stay for Undo)
    crate::lib_thumbs::remove_files(thumbs, &j.path.file_name().unwrap_or_default().to_string_lossy());
    Ok(())
}

/// Cloud clips deleted from this PC: on cloud.json's keep_remote list (like Echo's "Only from this PC") so they
/// aren't downloaded again
fn keep_remote(thumbs: &Path, keep: Vec<String>) {
    if keep.is_empty() {
        return;
    }
    let p = thumbs.join("cloud.json");
    if let Some(mut v) = std::fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()) {
        if let Some(o) = v.as_object_mut() {
            let list = o.entry("keep_remote").or_insert_with(|| serde_json::json!([]));
            if let Some(a) = list.as_array_mut() {
                for k in keep {
                    if !a.iter().any(|x| x.as_str() == Some(k.as_str())) {
                        a.push(k.into());
                    }
                }
            }
            let _ = write_atomic(&p, &serde_json::to_string(&v).unwrap_or_default());
        }
    }
}

/// Write keys into Echo's settings.json through the Settings page's own writer. 17 Dec 2026 (bug hunt 2, D2): this had a
/// copy without its guard - a folder reorder while the file was held or damaged wrote only the folder keys and wiped
/// every other setting.
fn settings_write(keys: &[(&str, serde_json::Value)]) -> Result<(), String> {
    crate::settings::Store::load().write(keys)
}

pub const WHERE: [(&str, &str); 4] = [("pc", "On this PC"), ("cloud", "In the cloud"), ("only", "Cloud only"), ("link", "Has a share link")];

pub const TYPES: [(&str, &str); 5] = [("clip", "Clips"), ("rec", "Recordings"), ("edit", "Edited"), ("sound", "Sounds"), ("fav", "Favourites")];

#[derive(Default, Clone)]
pub struct Meta {
    pub tags: Vec<String>,
    pub note: String,
    /// what was said (auto captions: <thumbs>/<name>.words.json, Echo's clip_meta) - search only
    pub said: String,
}

pub struct LibModel {
    /// every clip (index = stable id; new clips are appended)
    all: RefCell<Vec<Rc<Clip>>>,
    /// the first read of the clips folder is still running on a worker
    loading: Cell<bool>,
    pub thumbs_dir: PathBuf,
    view: RefCell<Vec<usize>>,
    spots: RefCell<HashMap<usize, (SystemTime, SystemTime)>>, // edits that stand next to their original (edit_spots)
    cache: RefCell<HashMap<usize, (Image, u64)>>,
    pending: RefCell<HashSet<usize>>,
    tick: Cell<u64>,
    notify: ModelNotify,
    tx: Sender<(usize, PathBuf, Option<PathBuf>)>,
    // state
    pub favs: RefCell<HashSet<String>>,
    pub meta: RefCell<HashMap<String, Meta>>,
    pub picked: RefCell<HashSet<usize>>,
    pub nav: RefCell<String>,
    pub search: RefCell<String>,
    pub sort: RefCell<String>,
    /// filter panel picks: group -> keys ("game" / "type" / "tag")
    pub fsel: RefCell<BTreeMap<String, Vec<String>>>,
    pub cols: Cell<usize>,
    pub rows: Rc<VecModel<GridRow>>,
    /// the grid card's width (Slint: Over.grid-card-w), for the tag lines
    pub card_w: Cell<f32>,
    /// window minimized for a while: no thumbnails held or decoded
    suspended: Cell<bool>,
    /// Home: the newest clips (Card.idx = HOME_BASE + position, so Lib's callbacks work for them too)
    home: RefCell<Vec<usize>>,
    home_notify: ModelNotify,
    /// sub-folder order per parent folder (settings.json "folder_order": {"FiveM": ["Heists", "Evidence"]}),
    /// set by dragging sub-folders in the sidebar; folders not listed follow A-Z
    pub folder_order: RefCell<BTreeMap<String, Vec<String>>>,
    /// game icons Echo saved (<Echo's data folder>/icons/<game>.png), decoded once per file version
    icon_cache: RefCell<HashMap<PathBuf, (SystemTime, Option<Image>)>>,
    /// card badges: clips in Echo's cloud.json / links.json (lower-case rel paths); re-read when
    /// one of the files changed (size / time per file), checked at most every 300 ms
    #[allow(clippy::type_complexity)]
    cloud_cache: RefCell<Option<(std::time::Instant, [Option<(Option<SystemTime>, u64)>; 2], HashSet<String>, HashSet<String>)>>,
    /// the folders on disk (sidebar), from the disk sync; None = walk once more (Echo changed folders)
    disk_dirs: RefCell<Option<BTreeSet<String>>>,
    /// Echo's savingPh: a "Saving clip…" card at the top while a clip is saved (until it is in the list). 24 Nov 2026
    /// (two quick clips showed only one card): one per save, oldest first, matched by id
    pub saving: RefCell<Vec<SavingPh>>,
    /// the shown cards' texts (Lib.savings), refreshed with the rows in rebuild_rows so they always match
    pub savings: Rc<VecModel<crate::SavingInfo>>,
    /// lengths ffprobe found for clips without a .dur file (sort "Longest", lib_prefs::probe_long)
    pub probed: RefCell<HashMap<usize, f64>>,
    /// the filter panel's "Search games and tags…" text
    pub fq: RefCell<String>,
}

pub struct SavingPh {
    /// rec_core's save id (Ev::Saving / Ev::Saved carry it)
    pub id: u64,
    pub secs: u32,
    /// when the save started, then when it finished (the time-outs count from it)
    pub at: std::time::Instant,
    /// where the clip goes (recorder save_target: its folder, else its game name, else "")
    pub folder: String,
    /// set once it is saved ("Clip saved · Opens in a moment")
    pub path: Option<PathBuf>,
    /// a long recording being joined, and its line ("34 % · about 3 min left", saveprog.rs)
    pub rec: bool,
    pub progress: String,
}

/// a "Saving clip…" card's (done, text)
fn saving_line(s: &SavingPh) -> (bool, String) {
    if s.path.is_some() {
        (true, "Almost ready…".into())
    } else if s.rec {
        (false, s.progress.clone())
    } else {
        (false, format!("Saving the last {}…", fmt_len(s.secs as u64)))
    }
}

/// The library's rows: per group a header row, then rows of up to `cols` cards. The `saves` "Saving clip…" cards
/// go first in the top group (their own "Today" group when nothing is listed), as many per row as fit - more than a
/// row's worth spill into the next row. `extra(first, n)` = px for note lines of the cards first..first+n.
/// In the list view (cols 1) each saving card gets a row of its own.
fn grid_rows(groups: &[(String, usize, usize)], cols: usize, saves: usize, extra: impl Fn(usize, usize) -> i32) -> Vec<GridRow> {
    let cols = cols.max(1);
    let row = |first: usize, n: usize, extra: i32, last: bool, saving: usize, sfirst: usize| GridRow {
        header: "".into(),
        count: "".into(),
        first: first as i32,
        n: n as i32,
        extra,
        last,
        saving: saving as i32,
        // 0 when the row has none, so rows below the saving cards stay equal (patch_rows doesn't redraw them)
        sfirst: if saving > 0 { sfirst as i32 } else { 0 },
    };
    let head = |name: &str, count: &str, first: usize| GridRow {
        header: name.into(),
        count: count.into(),
        first: first as i32,
        n: 0,
        extra: 0,
        last: false,
        saving: 0,
        sfirst: 0,
    };
    let mut rows = vec![];
    let (mut left, mut sfirst) = (saves, 0usize);
    if left > 0 && groups.is_empty() {
        rows.push(head("Today", "", 0));
        while left > 0 {
            let s = left.min(cols);
            left -= s;
            rows.push(row(0, 0, 0, left == 0, s, sfirst));
            sfirst += s;
        }
    }
    for (name, first, n) in groups {
        let (first, n) = (*first, *n);
        rows.push(head(name, &n.to_string(), first));
        let mut k = 0;
        while k < n || left > 0 {
            let s = left.min(cols);
            let m = (cols - s).min(n - k);
            left -= s;
            // cards in a row line up: room for the note line when a card in the row has one (11 Nov 2026: tags
            // take no room any more - they sit on the picture, so a tagged clip doesn't make its row taller)
            let ex = if m > 0 { extra(first + k, m) } else { 0 };
            rows.push(row(first + k, m, ex, k + m >= n && left == 0, s, sfirst));
            sfirst += s;
            k += m;
        }
    }
    rows
}

/// Card.idx of Home's cards starts here (library view rows are below it)
pub const HOME_BASE: usize = 1_000_000;
/// 29 Nov 2026: the Storage window's small player opens a clip that isn't in the library view: STORE_BASE + its id
pub const STORE_BASE: usize = 2_000_000;

impl LibModel {
    pub fn new(all: Vec<Clip>, thumbs_dir: PathBuf, tx: Sender<(usize, PathBuf, Option<PathBuf>)>) -> Self {
        let view = (0..all.len()).collect();
        let all = RefCell::new(all.into_iter().map(Rc::new).collect());
        let m = LibModel {
            all,
            thumbs_dir,
            view: RefCell::new(view),
            spots: Default::default(),
            cache: Default::default(),
            pending: Default::default(),
            tick: Cell::new(0),
            notify: Default::default(),
            tx,
            favs: Default::default(),
            meta: Default::default(),
            picked: Default::default(),
            nav: RefCell::new("all".into()),
            search: Default::default(),
            sort: RefCell::new("new".into()),
            fsel: Default::default(),
            cols: Cell::new(4),
            rows: Rc::new(VecModel::default()),
            card_w: Cell::new(330.0),
            suspended: Cell::new(false),
            home: Default::default(),
            home_notify: Default::default(),
            icon_cache: Default::default(),
            cloud_cache: Default::default(),
            disk_dirs: Default::default(),
            loading: Cell::new(false),
            saving: Default::default(),
            savings: Rc::new(VecModel::default()),
            probed: Default::default(),
            fq: Default::default(),
            folder_order: RefCell::new(
                echo_settings().and_then(|v| v.get("folder_order").cloned()).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default(),
            ),
        };
        m.load_favs_meta();
        m
    }

    pub fn clip(&self, idx: usize) -> Rc<Clip> {
        self.all.borrow()[idx].clone()
    }
    pub fn len(&self) -> usize {
        self.all.borrow().len()
    }
    /// every clip still on disk (for counts / lists - NOT index-aligned)
    pub fn all(&self) -> Vec<Rc<Clip>> {
        self.all.borrow().iter().filter(|c| !c.gone.get()).cloned().collect()
    }
    /// every clip by id (index-aligned, incl. ones deleted outside Echo)
    fn by_id(&self) -> Vec<Rc<Clip>> {
        self.all.borrow().clone()
    }
    /// a clip's id by its file (only clips still on disk)
    pub fn index_of_path(&self, p: &Path) -> Option<usize> {
        self.all.borrow().iter().position(|c| c.path == p && !c.gone.get())
    }
    /// a clip that was moved to another folder: the only one with that file name
    pub fn index_moved(&self, p: &Path) -> Option<usize> {
        self.index_of_path(p).or_else(|| only(self.all.borrow().iter().map(|c| c.path.file_name() == p.file_name() && !c.gone.get())))
    }
    /// files deleted / added outside Echo (file manager, another app): the library follows. True = something changed.
    pub fn sync_disk(&self, root: &Path) -> bool {
        let scan = disk_scan(root, self.known_paths());
        self.sync_apply(root, scan)
    }
    /// every clip file Echo knows (incl. ones deleted outside Echo), for `disk_scan` on a worker
    pub fn known_paths(&self) -> HashSet<PathBuf> {
        self.all.borrow().iter().map(|c| c.path.clone()).collect()
    }
    /// the first read of the clips folder hasn't come back yet (the list is still empty)
    pub fn loading(&self) -> bool {
        self.loading.get()
    }
    pub fn set_loading(&self, on: bool) {
        self.loading.set(on);
    }
    /// the clips the first read found (on a worker); ones the library got meanwhile stay
    pub fn load_scanned(&self, clips: Vec<Clip>) {
        self.loading.set(false);
        let known = self.known_paths();
        let mut a = self.all.borrow_mut();
        a.extend(clips.into_iter().filter(|c| !known.contains(&c.path)).map(Rc::new));
    }
    /// the library follows a `disk_scan` (made on a worker). The scan is a moment old, so a clip
    /// file only flips (gone <-> here) when the disk still agrees now - what Echo did itself meanwhile wins.
    pub fn sync_apply(&self, root: &Path, scan: DiskScan) -> bool {
        let DiskScan { root_ok, dirs, on_disk, conly, new_clips } = scan;
        if !root_ok {
            return false; // folder unplugged / renamed: don't empty the library
        }
        let mut changed = false;
        // the sidebar's folders on disk; a folder that differs from what the sidebar knew is checked once more
        // (Echo may have made / removed it since the scan) - a folder made in the file manager shows up now too
        let old = self.disk_dirs.borrow().clone();
        let dirs = match old {
            Some(old) => {
                let mut d: BTreeSet<String> = old.intersection(&dirs).cloned().collect();
                d.extend(old.symmetric_difference(&dirs).filter(|f| root.join(f).is_dir()).cloned());
                changed |= d != old;
                d
            }
            None => dirs,
        };
        *self.disk_dirs.borrow_mut() = Some(dirs);
        let mut known: HashSet<PathBuf> = HashSet::new();
        // cloud-only clips (rel lower-case -> (rel, size, modified))
        let conly: HashMap<String, (String, u64, u64)> = conly.into_iter().map(|(r, s, m)| (r.to_lowercase(), (r, s, m))).collect();
        let mut promote: Vec<usize> = vec![];
        for (i, c) in self.all.borrow().iter().enumerate() {
            let on = on_disk.contains(&c.path);
            let mut here = if let Some(rel) = &c.cloud {
                if on {
                    promote.push(i); // downloaded: becomes a normal clip below
                    true
                } else {
                    conly.contains_key(&rel.to_lowercase())
                }
            } else {
                on
            };
            if c.gone.get() == here && (c.cloud.is_none() || on) {
                here = c.path.exists(); // only for a flip: one stat
            }
            if c.gone.get() == here {
                c.gone.set(!here);
                changed = true;
            }
            known.insert(c.path.clone());
        }
        for i in promote {
            let p = self.clip(i).path.clone();
            if let Some(c) = clip_from(&p, root) {
                self.all.borrow_mut()[i] = Rc::new(c);
                changed = true;
            }
        }
        // path (lower-case) -> index, to turn a clip that just left this PC into its cloud-only card in place
        let known_l: HashMap<String, usize> = self.all.borrow().iter().enumerate().map(|(i, c)| (c.path.to_string_lossy().replace('\\', "/").to_lowercase(), i)).collect();
        for (rel, size, m) in conly.values() {
            let p = root.join(rel);
            if let Some(&i) = known_l.get(&p.to_string_lossy().replace('\\', "/").to_lowercase()) {
                let c = self.clip(i);
                if c.cloud.is_none() && c.gone.get() {
                    if let Some(nc) = cloud_clip(root, rel, *size, *m) {
                        self.all.borrow_mut()[i] = Rc::new(nc);
                        changed = true;
                    }
                }
                continue;
            }
            if let Some(c) = cloud_clip(root, rel, *size, *m) {
                known.insert(c.path.clone());
                self.add(c);
                changed = true;
            }
        }
        // new files (read on the worker); one Echo added itself meanwhile is known by now
        for c in new_clips {
            if known.contains(&c.path) || !c.path.exists() {
                continue;
            }
            known.insert(c.path.clone());
            self.add(c);
            changed = true;
        }
        if changed {
            let gone: Vec<usize> = self.all.borrow().iter().enumerate().filter(|(_, c)| c.gone.get()).map(|(i, _)| i).collect();
            self.picked.borrow_mut().retain(|i| !gone.contains(i));
        }
        changed
    }
    /// a new clip file (e.g. a trimmed copy): added to the library
    pub fn add(&self, c: Clip) -> usize {
        let mut a = self.all.borrow_mut();
        a.push(Rc::new(c));
        a.len() - 1
    }
    /// clip `idx` was rewritten in place (player Replace): read its size / length / date again
    pub fn reload(&self, idx: usize, root: &Path) {
        let old = self.clip(idx);
        if let Some(mut c) = clip_from(&old.path, root) {
            c.shown = old.shown.clone();
            self.all.borrow_mut()[idx] = Rc::new(c);
        }
    }

    /// 26 Nov 2026: clips Echo rewrote in place in the background ("Shrink old clips") kept their old size on the
    /// cards - read size / date again for the clips on this PC whose file length changed. Returns how many.
    pub fn restat(&self) -> usize {
        let root = self.root();
        let changed: Vec<usize> = self
            .all
            .borrow()
            .iter()
            .enumerate()
            .filter(|(_, c)| !c.gone.get() && c.cloud.is_none())
            .filter(|(_, c)| std::fs::metadata(&c.path).is_ok_and(|m| m.len() != c.size))
            .map(|(i, _)| i)
            .collect();
        for &i in &changed {
            self.reload(i, &root);
        }
        changed.len()
    }

    // ---------- Echo's files ----------
    fn favs_path(&self) -> PathBuf {
        self.thumbs_dir.join("favorites.json")
    }
    fn meta_path(&self) -> PathBuf {
        self.thumbs_dir.join("meta.json")
    }
    pub fn load_favs_meta(&self) {
        let f: Vec<String> = std::fs::read_to_string(self.favs_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        *self.favs.borrow_mut() = f.into_iter().collect();
        let v: serde_json::Map<String, serde_json::Value> =
            std::fs::read_to_string(self.meta_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let mut m = HashMap::new();
        for (k, e) in v {
            let tags = e.get("tags").and_then(|t| t.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
            let note = e.get("note").and_then(|n| n.as_str()).unwrap_or("").to_string();
            m.insert(k, Meta { tags, note, said: String::new() });
        }
        // Echo's clip_meta: the words auto captions heard (<name>.words.json = one JSON string)
        if let Ok(rd) = std::fs::read_dir(&self.thumbs_dir) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if let Some(stem) = n.strip_suffix(".words.json") {
                    let said: String = std::fs::read_to_string(e.path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
                    m.entry(stem.to_string()).or_default().said = said;
                }
            }
        }
        *self.meta.borrow_mut() = m;
    }

    /// star / unstar clips (Echo's set_favorite: by name, list order = when starred)
    pub fn set_favs(&self, names: &[String], on: bool) -> Result<(), String> {
        // read the file again: Echo may have changed it since
        let mut f: Vec<String> = std::fs::read_to_string(self.favs_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        f.retain(|x| !names.contains(x));
        if on {
            f.extend(names.iter().cloned());
        }
        std::fs::create_dir_all(&self.thumbs_dir).map_err(|e| e.to_string())?;
        write_atomic(&self.favs_path(), &serde_json::to_string(&f).map_err(|e| e.to_string())?)?;
        *self.favs.borrow_mut() = f.into_iter().collect();
        // Echo's set_favorite command: a new favourite syncs soon (Upload automatically = Favourites uploads it now,
        // not at the next 5-minute sync)
        if on {
            crate::rec_core::sync_soon();
        }
        Ok(())
    }

    /// Echo's set_meta: tags trimmed + deduped, entry removed when both are empty; any other field Echo keeps there
    /// (e.g. future ones) stays as it is
    pub fn set_meta(&self, name: &str, tags: Vec<String>, note: String) -> Result<(), String> {
        let mut v: serde_json::Map<String, serde_json::Value> =
            std::fs::read_to_string(self.meta_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let mut clean: Vec<String> = vec![];
        for t in tags.into_iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) {
            if !clean.contains(&t) {
                clean.push(t);
            }
        }
        let note = note.trim().to_string();
        if clean.is_empty() && note.is_empty() {
            v.remove(name);
        } else {
            let e = v.entry(name.to_string()).or_insert_with(|| serde_json::json!({}));
            if !e.is_object() {
                *e = serde_json::json!({});
            }
            e["tags"] = serde_json::json!(clean);
            e["note"] = serde_json::json!(note);
        }
        std::fs::create_dir_all(&self.thumbs_dir).map_err(|e| e.to_string())?;
        write_atomic(&self.meta_path(), &serde_json::to_string(&v).map_err(|e| e.to_string())?)?;
        let mut m = self.meta.borrow_mut();
        let said = m.get(name).map(|x| x.said.clone()).unwrap_or_default();
        if clean.is_empty() && note.is_empty() && said.is_empty() {
            m.remove(name);
        } else {
            m.insert(name.to_string(), Meta { tags: clean, note, said });
        }
        Ok(())
    }

    pub fn meta_of(&self, name: &str) -> Meta {
        self.meta.borrow().get(name).cloned().unwrap_or_default()
    }

    // ---------- filtering ----------
    fn in_folder(c: &Clip, g: &str) -> bool {
        c.game == g || c.folder.starts_with(&format!("{g}/"))
    }

    fn type_ok(&self, c: &Clip, k: &str) -> bool {
        match k {
            "clip" => !c.edited && !c.rec && !c.sound,
            "rec" => c.rec,
            "edit" => c.edited,
            "sound" => c.sound,
            "fav" => self.favs.borrow().contains(&c.name),
            _ => true,
        }
    }

    /// Echo's "Where" filter
    fn where_ok(&self, c: &Clip, k: &str) -> bool {
        let (inc, shared) = self.cloud_flags(c);
        match k {
            "pc" => c.cloud.is_none(),
            "cloud" => c.cloud.is_some() || inc,
            "only" => c.cloud.is_some(),
            "link" => shared,
            _ => true,
        }
    }

    fn nav_ok(&self, c: &Clip, nav: &str, d0: i64) -> bool {
        match nav {
            "today" => c.secs >= d0,
            "week" => c.secs >= d0 - 6 * 86400,
            "fav" => self.favs.borrow().contains(&c.name),
            "edited" => c.edited,
            "cloud" => c.cloud.is_some() || self.cloud_flags(c).0,
            n if n.starts_with("game:") => Self::in_folder(c, &n[5..]),
            n if n.starts_with("tag:") => self.meta.borrow().get(&c.name).map(|m| m.tags.iter().any(|t| t == &n[4..])).unwrap_or(false),
            _ => true,
        }
    }

    fn fpass(&self, c: &Clip) -> bool {
        for (g, keys) in self.fsel.borrow().iter() {
            if keys.is_empty() {
                continue;
            }
            let ok = keys.iter().any(|k| match g.as_str() {
                "game" => {
                    if k.is_empty() {
                        c.game.is_empty()
                    } else {
                        Self::in_folder(c, k)
                    }
                }
                "type" => self.type_ok(c, k),
                "where" => self.where_ok(c, k),
                "tag" => self.meta.borrow().get(&c.name).map(|m| m.tags.contains(k)).unwrap_or(false),
                _ => true,
            });
            if !ok {
                return false;
            }
        }
        true
    }

    fn search_text(&self, c: &Clip) -> String {
        let m = self.meta.borrow();
        let mut s = format!("{} {} {}", c.name, c.folder, c.game);
        if let Some(m) = m.get(&c.name) {
            for t in &m.tags {
                s.push(' ');
                s.push_str(t);
            }
            s.push(' ');
            s.push_str(&m.note);
            s.push(' ');
            s.push_str(&m.said);
        }
        s.to_lowercase()
    }

    /// recompute the view (nav + filter panel + search + sort) and the rows
    pub fn refresh(&self) {
        let d0 = day_start();
        let nav = self.nav.borrow().clone();
        let q = self.search.borrow().to_lowercase();
        let words: Vec<&str> = q.split_whitespace().collect();
        let all = self.by_id();
        let mut v: Vec<usize> = (0..all.len())
            .filter(|&i| {
                let c = &all[i];
                !c.gone.get() && self.nav_ok(c, &nav, d0) && self.fpass(c) && (words.is_empty() || {
                    let st = self.search_text(c);
                    words.iter().all(|w| st.contains(w))
                })
            })
            .collect();
        // Today / This week / Edited are about when something was made: edits keep their own time there
        let spots = if matches!(nav.as_str(), "today" | "week" | "edited") {
            HashMap::new()
        } else {
            edit_spots(&all.iter().map(|c| &**c).collect::<Vec<_>>())
        };
        let at = |i: usize| (spots.get(&i).map_or(all[i].mtime, |s| s.0), spots.get(&i).map(|s| s.1));
        match self.sort.borrow().as_str() {
            "old" => v.sort_by(|&a, &b| time_order(at(a), at(b), false)),
            "big" => v.sort_by(|&a, &b| all[b].size.cmp(&all[a].size)),
            "long" => {
                // clips without a .dur use the length ffprobe found (lib_prefs::probe_long)
                let pr = self.probed.borrow();
                let d = |i: usize| all[i].dur.or_else(|| pr.get(&i).copied()).unwrap_or(0.0);
                v.sort_by(|&a, &b| d(b).total_cmp(&d(a)))
            }
            "name" => v.sort_by(|&a, &b| natural_cmp(&all[a].name, &all[b].name)),
            _ => v.sort_by(|&a, &b| time_order(at(a), at(b), true)),
        }
        *self.spots.borrow_mut() = spots;
        *self.view.borrow_mut() = v;
        self.notify.reset();
        self.saving_expire();
        self.rebuild_rows();
    }

    /// Echo's savingHere(): the cards whose clip belongs in what the library shows now, newest first (the newest
    /// save sits left, like the newest clip). Old Echo showed the card in ANY folder for a moment (seen in a folder
    /// unrelated to the game, until it fixed itself).
    fn saving_shown(&self) -> Vec<(bool, String, bool)> {
        let nav = self.nav.borrow();
        let here = |s: &SavingPh| match nav.as_str() {
            "all" | "today" | "week" => true,
            n if n.starts_with("game:") => {
                let g = &n[5..];
                s.folder == g || s.folder.starts_with(&format!("{g}/"))
            }
            _ => false, // favourites, edited, cloud, tags: a new clip isn't in them
        };
        self.saving.borrow().iter().rev().filter(|s| here(s)).map(|s| { let (d, l) = saving_line(s); (d, l, s.rec) }).collect()
    }

    /// drops each card once its clip is in the list (disk sync, every 3 s) or is gone from the disk (a 2nd save that
    /// covers the same moments replaces it - Echo's "saved twice keeps the latest"), after 90 s once saved, or 10 min
    /// after its save started without an answer (a save that never reports back); true = one was dropped
    pub fn saving_expire(&self) -> bool {
        let all = self.all.borrow();
        let norm = |p: &Path| p.to_string_lossy().replace('\\', "/").to_lowercase();
        let mut v = self.saving.borrow_mut();
        let before = v.len();
        v.retain(|s| match &s.path {
            None => s.at.elapsed().as_secs() <= 600,
            Some(p) => {
                let key = norm(p);
                s.at.elapsed().as_secs() <= 90 && p.exists() && !all.iter().any(|c| !c.gone.get() && norm(&c.path) == key)
            }
        });
        v.len() != before
    }

    /// the cards' texts in the order they show (Echo: "Saving the last 3 min…" -> "Almost ready…")
    pub fn saving_infos(&self) -> Vec<crate::SavingInfo> {
        self.saving_shown().into_iter().map(|(done, line, rec)| crate::SavingInfo { line: line.into(), done, rec }).collect()
    }

    /// a save that hasn't finished yet: the header line ("Saving the last 3 min…") shows the newest one
    pub fn saving_pending(&self) -> Option<String> {
        self.saving.borrow().iter().rev().find(|s| s.path.is_none()).map(|s| saving_line(s).1)
    }

    /// header rows + rows of `cols` cards (Slint calls set_cols when the window width changes the column count)
    pub fn rebuild_rows(&self) {
        let cols = self.cols.get().max(1);
        let d0 = day_start();
        let sort = self.sort.borrow().clone();
        let view = self.view.borrow();
        let mut groups: Vec<(String, usize, usize)> = vec![]; // name, first, n
        for (i, &ci) in view.iter().enumerate() {
            let name = match sort.as_str() {
                "big" => "Largest first".to_string(),
                "long" => "Longest first".to_string(),
                "name" => "By name".to_string(),
                _ => group_name(
                    self.spots.borrow().get(&ci).map_or_else(|| self.all.borrow()[ci].secs, |s| s.0.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)),
                    d0,
                ),
            };
            match groups.last_mut() {
                Some(g) if g.0 == name => g.2 += 1,
                _ => groups.push((name, i, 1)),
            }
        }
        // Echo prepends the "Saving clip…" cards to the top group (grid_rows); their texts first, so a new row
        // never shows a card without its text (patched in place: an unchanged card isn't redrawn)
        let infos = self.saving_infos();
        let saves = infos.len();
        patch_rows(&self.savings, infos);
        let rows = {
            let meta = self.meta.borrow();
            let all = self.all.borrow();
            let note = |first: usize, m: usize| {
                let has = view[first..first + m].iter().any(|&ci| meta.get(&all[ci].name).is_some_and(|e| !e.note.trim().is_empty()));
                if has { 18 } else { 0 }
            };
            grid_rows(&groups, cols, saves, note)
        };
        // 10 Nov 2026: patch the rows in place - set_vec resets the model and Slint's ListView then throws away every
        // row (new cards, pictures drawn again, its scroll estimate redone): after "Free up space", an upload, a
        // rename or a delete the list jumped up and the pictures went blank for a moment
        patch_rows(&self.rows, rows);
    }

    pub fn set_cols(&self, cols: usize) {
        if cols != self.cols.get() {
            self.cols.set(cols);
            self.rebuild_rows();
        }
    }

    /// the grid card's width (Slint: Over.grid-card-w). Since 11 Nov 2026 the rows don't depend on it (the tags moved
    /// onto the picture), so a resize no longer rebuilds rows.
    pub fn set_card_w(&self, w: f32) {
        self.card_w.set(w);
    }

    pub fn clip_at(&self, row: usize) -> Option<Rc<Clip>> {
        self.index_at(row).map(|i| self.clip(i))
    }
    pub fn index_at(&self, row: usize) -> Option<usize> {
        if row >= STORE_BASE {
            return (row - STORE_BASE < self.len()).then_some(row - STORE_BASE);
        }
        if row >= HOME_BASE {
            return self.home.borrow().get(row - HOME_BASE).copied();
        }
        self.view.borrow().get(row).copied()
    }
    /// where a clip is in the library view (Home's cards open the player at that spot, so prev / next work)
    pub fn view_row_of(&self, idx: usize) -> Option<usize> {
        self.view.borrow().iter().position(|&i| i == idx)
    }

    // ---------- Home ----------
    /// 11 Nov 2026 (home_inbox.rs): Home shows exactly these clips (card 0 = the clip on show)
    pub fn set_home(&self, v: Vec<usize>) {
        if *self.home.borrow() != v {
            *self.home.borrow_mut() = v;
            self.home_notify.reset();
        }
    }
    /// px for tag / note lines under the recent cards' names (all cards in the row line up, like the grid)
    pub fn home_extra(&self) -> i32 {
        let (mut tags, mut note) = (false, false);
        let meta = self.meta.borrow();
        let all = self.all.borrow();
        for &ci in self.home.borrow().iter().skip(1) {
            if let Some(e) = meta.get(&all[ci].name) {
                tags |= !e.tags.is_empty();
                note |= !e.note.trim().is_empty();
            }
        }
        (if tags { 24 } else { 0 }) + if note { 18 } else { 0 }
    }
    /// Echo's drawStrip: clips this week, total, bytes on this PC, games, clips per week for the last 6 weeks (oldest first)
    pub fn home_stats(&self) -> (usize, usize, u64, usize, [usize; 6]) {
        let now = SystemTime::now();
        let age = |c: &Clip| now.duration_since(c.mtime).map(|d| d.as_secs()).unwrap_or(0);
        let wk = 7 * 86400;
        let all = self.all();
        let week = all.iter().filter(|c| age(c) < wk).count();
        let bytes = all.iter().map(|c| c.size).sum();
        let games: HashSet<String> = all.iter().filter(|c| !c.game.is_empty()).map(|c| c.game.split('/').next().unwrap_or("").to_string()).collect();
        let mut bars = [0usize; 6];
        for c in all.iter() {
            let w = (age(c) / wk) as usize;
            if w < 6 {
                bars[5 - w] += 1;
            }
        }
        (week, all.len(), bytes, games.len(), bars)
    }
    pub fn view_len(&self) -> usize {
        self.view.borrow().len()
    }

    /// a card's data changed (favourite, selection, tags): repaint just that card
    pub fn changed(&self, idx: usize) {
        if let Some(row) = self.view.borrow().iter().position(|&i| i == idx) {
            self.notify.row_changed(row);
        }
        if let Some(k) = self.home.borrow().iter().position(|&i| i == idx) {
            self.home_notify.row_changed(k);
        }
    }
    pub fn changed_all(&self) {
        for r in 0..self.view.borrow().len() {
            self.notify.row_changed(r);
        }
        for k in 0..self.home.borrow().len() {
            self.home_notify.row_changed(k);
        }
    }

    // ---------- selection ----------
    pub fn toggle_pick(&self, row: usize) {
        let Some(i) = self.index_at(row) else { return };
        {
            let mut p = self.picked.borrow_mut();
            if !p.remove(&i) {
                p.insert(i);
            }
        }
        let _ = row;
        self.changed(i);
    }
    pub fn pick_all(&self) {
        let v = self.view.borrow().clone();
        self.picked.borrow_mut().extend(v);
        self.changed_all();
    }
    pub fn clear_picks(&self) {
        self.picked.borrow_mut().clear();
        self.changed_all();
    }

    // ---------- sidebar + filter panel ----------
    /// top-level games (first part of the folder / name), biggest first
    fn games(&self) -> Vec<(String, usize)> {
        let mut g: Vec<(String, usize)> = vec![];
        for c in self.all().iter() {
            if c.game.is_empty() {
                continue;
            }
            let top = c.game.split('/').next().unwrap_or("").to_string();
            match g.iter_mut().find(|x| x.0 == top) {
                Some(x) => x.1 += 1,
                None => g.push((top, 1)),
            }
        }
        g
    }
    fn tag_counts(&self) -> Vec<(String, usize)> {
        let mut n: HashMap<String, usize> = HashMap::new();
        let m = self.meta.borrow();
        for c in self.all().iter() {
            if let Some(e) = m.get(&c.name) {
                for t in &e.tags {
                    *n.entry(t.clone()).or_default() += 1;
                }
            }
        }
        let mut v: Vec<(String, usize)> = n.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(natural_cmp(&a.0, &b.0)));
        v
    }

    // ---------- folders ----------
    /// the clips folder
    pub fn root(&self) -> PathBuf {
        self.thumbs_dir.parent().map(|p| p.to_path_buf()).unwrap_or_default()
    }
    /// every folder the sidebar lists: real folders on disk (also empty ones, like Echo), folders of clips,
    /// and games that only exist as a name prefix ("FiveM 2026-..." in the main folder)
    fn folder_set(&self) -> BTreeSet<String> {
        // the folders on disk come from the disk sync's worker (every 3 s); walked here only
        // the first time and after Echo changed folders itself
        let cached = self.disk_dirs.borrow().clone();
        let mut set: BTreeSet<String> = match cached {
            Some(s) => s,
            None => {
                let s = walk_dirs(&self.root());
                *self.disk_dirs.borrow_mut() = Some(s.clone());
                s
            }
        };
        for c in self.all().iter() {
            if !c.folder.is_empty() {
                let parts: Vec<&str> = c.folder.split('/').collect();
                for k in 1..=parts.len() {
                    set.insert(parts[..k].join("/"));
                }
            } else if !c.game.is_empty() {
                set.insert(c.game.clone());
            }
        }
        set
    }
    /// the sub-folders of `parent`, in the remembered order (the rest A-Z after them)
    fn kids_sorted(&self, parent: &str, set: &BTreeSet<String>) -> Vec<String> {
        let mut kids: Vec<String> = set.iter().filter(|f| parent_of(f) == parent && f.len() > parent.len() && !parent.is_empty()).cloned().collect();
        kids.sort_by(|a, b| natural_cmp(a, b));
        if let Some(order) = self.folder_order.borrow().get(parent) {
            let pos = |f: &String| {
                let leaf = f.rsplit('/').next().unwrap_or(f);
                order.iter().position(|o| o.eq_ignore_ascii_case(leaf)).unwrap_or(usize::MAX)
            };
            kids.sort_by_key(|f| pos(f)); // stable: unlisted ones keep A-Z at the end
        }
        kids
    }
    /// while a sidebar folder is dragged: what a drop on folder `f` would do
    /// ("into" = becomes its sub-folder, "sort" = reorder among siblings, "" = nothing)
    pub fn drop_mode(&self, src: &str, f: &str) -> &'static str {
        if src.is_empty() || f.is_empty() || f == src || f.starts_with(&format!("{src}/")) || folder_reserved(f) {
            return "";
        }
        let sp = parent_of(src);
        if !sp.is_empty() && parent_of(f) == sp {
            return "sort";
        }
        if f == sp {
            return ""; // already in there
        }
        "into"
    }
    /// Drag a sub-folder above / below a sibling: the new order is remembered (settings.json "folder_order")
    pub fn reorder_folder(&self, src: &str, target: &str, after: bool) -> Result<(), String> {
        let parent = parent_of(src).to_string();
        if parent.is_empty() || parent_of(target) != parent || src == target {
            return Ok(());
        }
        let leaf = |f: &str| f.rsplit('/').next().unwrap_or(f).to_string();
        let mut kids: Vec<String> = self.kids_sorted(&parent, &self.folder_set()).iter().map(|f| leaf(f)).collect();
        let s = leaf(src);
        kids.retain(|k| k != &s);
        let t = kids.iter().position(|k| *k == leaf(target)).unwrap_or(kids.len());
        kids.insert(if after { (t + 1).min(kids.len()) } else { t }, s);
        self.folder_order.borrow_mut().insert(parent, kids);
        self.save_folder_order(None)
    }
    fn save_folder_order(&self, alias: Option<serde_json::Value>) -> Result<(), String> {
        let order = serde_json::to_value(&*self.folder_order.borrow()).unwrap_or_default();
        let mut keys = vec![("folder_order", order)];
        if let Some(a) = alias {
            keys.push(("folder_alias", a));
        }
        settings_write(&keys)
    }
    /// clips of this folder that are in the cloud or have a share link (Echo's cloud.json / links.json):
    /// moving those needs the cloud copies moved too - that comes with the real port
    fn folder_in_cloud(&self, f: &str) -> bool {
        let pre = format!("{}/", f.replace('\\', "/").to_lowercase());
        // the cached sets (already lower-case with '/')
        self.cloud_sets(|cl, li| cl.iter().chain(li.iter()).any(|r| r.starts_with(&pre)))
    }
    /// Is there already a folder with this name (any upper / lower case)? Returns its real name.
    pub fn folder_exists(&self, f: &str) -> Option<String> {
        let mut dir = self.root();
        let mut real: Vec<String> = vec![];
        for part in f.split('/') {
            let hit = std::fs::read_dir(&dir).ok()?.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.file_name().to_string_lossy().to_string()).find(|n| n.eq_ignore_ascii_case(part))?;
            dir = dir.join(&hit);
            real.push(hit);
        }
        Some(real.join("/"))
    }
    /// Echo's create_folder: an empty folder ("Parent/Child" too); a hidden .echo-folder marker keeps it when its
    /// last clip moves out. Returns the folder.
    pub fn create_folder(&self, name: &str) -> Result<String, String> {
        let rel = clean_folder(name);
        if rel.is_empty() {
            return Err("Type a folder name".into());
        }
        if folder_reserved(&rel) {
            return Err("That folder name is reserved".into());
        }
        if self.folder_exists(&rel).is_some() {
            return Err("That folder already exists".into());
        }
        let dir = self.root().join(&rel);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let _ = std::fs::write(dir.join(".echo-folder"), "");
        *self.disk_dirs.borrow_mut() = None;
        Ok(rel)
    }
    /// Echo's delete_folder: only a folder without clips (its empty sub-folders go too)
    pub fn delete_folder(&self, name: &str) -> Result<(), String> {
        let rel = clean_folder(name);
        if rel.is_empty() || folder_reserved(&rel) {
            return Err("pick a folder".into());
        }
        let dir = self.root().join(&rel);
        fn has_files(d: &Path) -> bool {
            std::fs::read_dir(d).map(|rd| rd.flatten().any(|e| {
                let p = e.path();
                if p.is_dir() { has_files(&p) } else { e.file_name() != ".echo-folder" }
            })).unwrap_or(false)
        }
        if has_files(&dir) {
            return Err("Move or delete the clips in it first".into());
        }
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
        *self.disk_dirs.borrow_mut() = None;
        let par = parent_of(&rel).to_string();
        let leaf = rel.rsplit('/').next().unwrap_or(&rel).to_string();
        let mut ord = self.folder_order.borrow_mut();
        if let Some(v) = ord.get_mut(&par) {
            v.retain(|x| !x.eq_ignore_ascii_case(&leaf));
        }
        ord.remove(&rel);
        drop(ord);
        let _ = self.save_folder_order(None);
        Ok(())
    }

    /// Echo's rename_folder: move / rename folder `old` to `new` (sub-folders come along); if `new` already exists
    /// the two are merged (clips renamed "name (2)" on clashes, their thumbnails / tags / favourite follow).
    /// New clips of that game follow too (settings.json folder_alias). Clips keep their ids (open player,
    /// selection). Returns the new folder.
    /// the files move on a worker (a locked clip waits up to ~4 s there); `done` on the UI thread
    pub fn move_folder_bg(self: &Rc<Self>, old: &str, new: &str, done: impl FnOnce(Result<String, String>) + 'static) {
        let (old, new) = (clean_folder(old), clean_folder(new));
        let follow = match self.move_folder_check(&old, &new) {
            Ok(f) => f,
            Err(e) => return done(Err(e)),
        };
        let (root, thumbs, o2, n2) = (self.root(), self.thumbs_dir.clone(), old.clone(), new.clone());
        let lib = self.clone();
        crate::lib_net::bg(
            move || {
                let (src, dst) = (root.join(&o2), root.join(&n2));
                crate::savewait::until_saved(); // a save into the folder finishes first (L8)
                if n2.eq_ignore_ascii_case(&o2) || !dst.exists() {
                    if let Some(par) = dst.parent() {
                        let _ = std::fs::create_dir_all(par);
                    }
                    FolderFiles { merged: None, renamed: vec![], err: rename_patient(&src, &dst).err() }
                } else {
                    // merge: move every clip over, renaming on name clashes
                    merge_files(&src, &dst, &thumbs)
                }
            },
            move |ff| {
                let r = lib.move_folder_after(&old, &new, ff);
                if r.is_ok() {
                    crate::cloud::follow_move(follow.into_iter().map(|(i, o)| (o, crate::cloud::rel_of(&lib.clip(i)))).filter(|(o, n)| o != n).collect());
                }
                done(r);
            },
        );
    }
    /// move_folder's checks; Ok = the clips whose cloud copies follow (id, rel before)
    fn move_folder_check(&self, old: &str, new: &str) -> Result<Vec<(usize, String)>, String> {
        let (old, new) = (old.to_string(), new.to_string());
        if old.is_empty() || new.is_empty() {
            return Err("pick a folder".into());
        }
        if folder_reserved(&new) || folder_reserved(&old) {
            return Err("that folder name is reserved".into());
        }
        if new.to_lowercase().starts_with(&format!("{}/", old.to_lowercase())) {
            return Err("a folder can't go inside itself".into());
        }
        let root = self.root();
        let src = root.join(&old);
        if !src.is_dir() {
            return Err(format!("\"{old}\" isn't a folder yet - its clips are in the main folder"));
        }
        // clips in the cloud follow (cloud_follow_move after the move)
        let follow: Vec<(usize, String)> = if self.folder_in_cloud(&old) {
            let pre = format!("{}/", old.to_lowercase());
            (0..self.len())
                .filter(|&i| {
                    let c = self.clip(i);
                    !c.gone.get() && c.cloud.is_none() && (c.folder.eq_ignore_ascii_case(&old) || c.folder.to_lowercase().starts_with(&pre)) && self.in_cloud(i)
                })
                .map(|i| (i, crate::cloud::rel_of(&self.clip(i))))
                .collect()
        } else {
            vec![]
        };
        Ok(follow)
    }
    /// after a merge on the worker: renamed clips' tags / note / favourite follow (their .thumbs files moved there)
    /// a merge renamed clips whose name was already taken: both clips had the tags / note / star (kept by name), so
    /// the renamed one gets them too and the one that stayed keeps them (16 Dec 2026: they moved)
    fn apply_renamed(&self, renamed: &[(String, String)]) {
        for (stem, new_stem) in renamed {
            let m = self.meta.borrow().get(stem).cloned();
            if let Some(m) = m {
                let _ = self.set_meta(new_stem, m.tags, m.note);
            }
            if self.favs.borrow().contains(stem) {
                let _ = self.set_favs(std::slice::from_ref(new_stem), true);
            }
        }
    }
    /// Echo's "Merge into the main folder" (rename_folder with new = ""): the folder's clips go
    /// to the top of the clips folder (renamed on name clashes), its sub-folders become top folders, new clips of it
    /// go there too (folder_alias old -> ""), cloud copies follow. The moved clips come back through sync_disk.
    /// the files move on a worker (then the clips folder is read there too); `done` on the UI thread
    pub fn merge_into_main_bg(self: &Rc<Self>, old: &str, done: impl FnOnce(Result<(), String>) + 'static) {
        let old = clean_folder(old);
        if old.is_empty() {
            return done(Err("pick a folder".into()));
        }
        if folder_reserved(&old) {
            return done(Err("that folder name is reserved".into()));
        }
        let root = self.root();
        let src = root.join(&old);
        if !src.is_dir() {
            return done(Err(format!("\"{old}\" isn't a folder yet - its clips are in the main folder")));
        }
        let lo = old.to_lowercase();
        let pre = format!("{lo}/");
        let under = |f: &str| {
            let f = f.to_lowercase();
            f == lo || f.starts_with(&pre)
        };
        // clips in the cloud follow (their path before, their rel before)
        let follow: Vec<(PathBuf, String)> = (0..self.len())
            .filter(|&i| {
                let c = self.clip(i);
                !c.gone.get() && c.cloud.is_none() && under(&c.folder) && self.in_cloud(i)
            })
            .map(|i| (self.clip(i).path.clone(), crate::cloud::rel_of(&self.clip(i))))
            .collect();
        let (known, thumbs) = (self.known_paths(), self.thumbs_dir.clone());
        let lib = self.clone();
        crate::lib_net::bg(
            move || {
                // sub-folders come along (unless the main folder already has one with that name)
                crate::savewait::until_saved();
                let ff = merge_files(&src, &root, &thumbs);
                let scan = disk_scan(&root, known);
                (ff, scan)
            },
            move |(ff, scan)| done(lib.merge_after(old, follow, ff, scan)),
        );
    }
    fn merge_after(&self, old: String, follow: Vec<(PathBuf, String)>, ff: FolderFiles, scan: DiskScan) -> Result<(), String> {
        *self.disk_dirs.borrow_mut() = None; // folders may have changed - the sidebar walks again
        self.apply_renamed(&ff.renamed);
        if let Some(e) = ff.err {
            return Err(e);
        }
        let moved = ff.merged.unwrap_or_default();
        let root = self.root();
        let src = root.join(&old);
        let lo = old.to_lowercase();
        let pre = format!("{lo}/");
        let under = |f: &str| {
            let f = f.to_lowercase();
            f == lo || f.starts_with(&pre)
        };
        let pairs: Vec<(String, String)> = follow
            .into_iter()
            .filter_map(|(p, orel)| {
                let np = moved.get(&p).cloned().or_else(|| p.strip_prefix(&src).ok().map(|r| root.join(r)).filter(|n| n.is_file()))?;
                let nrel = np.strip_prefix(&root).ok()?.to_string_lossy().replace('\\', "/");
                (nrel != orel).then_some((orel, nrel))
            })
            .collect();
        crate::cloud::follow_move(pairs);
        // the remembered sub-folder order: "old/x" keys move up one level, the old parent forgets it
        {
            let mut ord = self.folder_order.borrow_mut();
            let keys: Vec<String> = ord.keys().filter(|k| under(k)).cloned().collect();
            for k in keys {
                if let Some(v) = ord.remove(&k) {
                    let nk = k[old.len()..].trim_start_matches('/').to_string();
                    if !nk.is_empty() {
                        ord.insert(nk, v);
                    }
                }
            }
            let (op, ol) = (parent_of(&old).to_string(), old.rsplit('/').next().unwrap_or(&old).to_string());
            if let Some(v) = ord.get_mut(&op) {
                v.retain(|x| !x.eq_ignore_ascii_case(&ol));
            }
        }
        // new clips of this game go to the main folder too (Echo's folder_alias old -> "")
        let mut alias: BTreeMap<String, String> =
            echo_settings().and_then(|v| v.get("folder_alias").cloned()).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        for v in alias.values_mut() {
            if v.eq_ignore_ascii_case(&old) {
                v.clear();
            }
        }
        alias.insert(old.clone(), String::new());
        if let Err(e) = self.save_folder_order(Some(serde_json::to_value(&alias).unwrap_or_default())) {
            eprintln!("folders: settings.json not saved: {e}");
        }
        {
            let mut nav = self.nav.borrow_mut();
            if nav.strip_prefix("game:").is_some_and(|f| under(f)) {
                *nav = "all".into();
            }
        }
        self.sync_apply(&root, scan); // read on the worker
        Ok(())
    }
    /// move_folder after the files moved on the worker: the clips follow in place, the folder order / alias / filter too
    fn move_folder_after(&self, old: &str, new: &str, ff: FolderFiles) -> Result<String, String> {
        *self.disk_dirs.borrow_mut() = None; // folders may have changed - the sidebar walks again
        let (old, new) = (old.to_string(), new.to_string());
        let root = self.root();
        self.apply_renamed(&ff.renamed);
        if let Some(e) = ff.err {
            return Err(e);
        }
        // merge: which file went where (a clip with the same name may already be there)
        let merged = ff.merged;
        // the clips follow in place (same ids); merged clips that got a new name are picked up by sync_disk
        let lo = old.to_lowercase();
        {
            let mut all = self.all.borrow_mut();
            for slot in all.iter_mut() {
                let c = slot.clone();
                let fl = c.folder.to_lowercase();
                if c.gone.get() || !(fl == lo || fl.starts_with(&format!("{lo}/"))) {
                    continue;
                }
                let folder = format!("{new}{}", &c.folder[old.len()..]);
                let path = match &merged {
                    // merged: only clips that kept their name stay the same entry; renamed ones ("x (2)") are
                    // dropped here and come back through sync_disk under their new name
                    Some(map) if fl == lo => match map.get(&c.path) {
                        Some(to) if to.file_stem() == c.path.file_stem() => to.clone(),
                        _ => {
                            c.gone.set(true);
                            continue;
                        }
                    },
                    // sub-folders of a merged folder that already existed in the target stay where they were
                    Some(_) if !root.join(&folder).join(c.path.file_name().unwrap_or_default()).is_file() || c.path.is_file() => continue,
                    _ => root.join(&folder).join(c.path.file_name().unwrap_or_default()),
                };
                if !path.is_file() {
                    continue;
                }
                *slot = Rc::new(Clip {
                    path,
                    name: c.name.clone(),
                    game: folder.clone(),
                    folder,
                    shown: c.shown.clone(),
                    mtime: c.mtime,
                    secs: c.secs,
                    size: c.size,
                    dur: c.dur,
                    thumbs: c.thumbs.clone(),
                    own_thumb: c.own_thumb.clone(),
                    edited: c.edited,
                    rec: c.rec,
                    sound: c.sound,
                    gone: Default::default(),
                    cloud: None,
                });
            }
        }
        // the remembered sub-folder order follows: keys under the old folder move, the old parent forgets it
        {
            let mut ord = self.folder_order.borrow_mut();
            let moved: Vec<String> = ord.keys().filter(|k| k.to_lowercase() == lo || k.to_lowercase().starts_with(&format!("{lo}/"))).cloned().collect();
            for k in moved {
                if let Some(v) = ord.remove(&k) {
                    ord.insert(format!("{new}{}", &k[old.len()..]), v);
                }
            }
            let (op, ol) = (parent_of(&old).to_string(), old.rsplit('/').next().unwrap_or(&old).to_string());
            if parent_of(&new) != op {
                if let Some(v) = ord.get_mut(&op) {
                    v.retain(|x| !x.eq_ignore_ascii_case(&ol));
                }
            } else if let Some(v) = ord.get_mut(&op) {
                // plain rename inside the same parent: keep its place
                let nl = new.rsplit('/').next().unwrap_or(&new).to_string();
                for x in v.iter_mut() {
                    if x.eq_ignore_ascii_case(&ol) {
                        *x = nl.clone();
                    }
                }
            }
        }
        // new clips of this game go to the new folder too (Echo's folder_alias rules)
        let mut alias: BTreeMap<String, String> =
            echo_settings().and_then(|v| v.get("folder_alias").cloned()).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        for v in alias.values_mut() {
            if v.eq_ignore_ascii_case(&old) {
                *v = new.clone();
            }
        }
        alias.retain(|k, _| !k.eq_ignore_ascii_case(&new));
        alias.insert(old.clone(), new.clone());
        if let Err(e) = self.save_folder_order(Some(serde_json::to_value(&alias).unwrap_or_default())) {
            eprintln!("folders: settings.json not saved: {e}");
        }
        // the open filter follows the folder
        {
            let mut nav = self.nav.borrow_mut();
            if let Some(f) = nav.strip_prefix("game:").map(|f| f.to_string()) {
                if f.to_lowercase() == lo || f.to_lowercase().starts_with(&format!("{lo}/")) {
                    *nav = format!("game:{new}{}", &f[old.len()..]);
                }
            }
        }
        eprintln!("folders: '{old}' -> '{new}'");
        Ok(new)
    }

    /// Echo's move_clip for the picked clips: into `folder` ("" = the main folder). Clips keep their ids.
    /// the files move on a worker (a locked clip waits up to ~4 s there); `done(moved, message
    /// for the clips that couldn't move)` on the UI thread.
    pub fn move_clips_bg(self: &Rc<Self>, ids: &[usize], folder: &str, done: impl FnOnce(usize, Option<String>) + 'static) {
        self.move_many_bg(vec![(ids.to_vec(), folder.to_string())], done);
    }
    /// several moves in one go (Sort into folders: one batch per game folder), one worker
    pub fn move_many_bg(self: &Rc<Self>, batches: Vec<(Vec<usize>, String)>, done: impl FnOnce(usize, Option<String>) + 'static) {
        let root = self.root();
        let mut err = None::<String>;
        let mut jobs: Vec<MoveJob> = vec![];
        // the moved cloud clips' cloud copies follow (cloud_follow_move)
        let mut follow: Vec<(usize, String)> = vec![];
        for (ids, folder) in batches {
            let folder = clean_folder(&folder);
            if folder_reserved(&folder) {
                err = Some("that folder name is reserved".into());
                continue;
            }
            let folder = self.folder_exists(&folder).unwrap_or(folder);
            let dir = if folder.is_empty() { root.clone() } else { root.join(&folder) };
            for &i in &ids {
                let c = self.clip(i);
                if c.gone.get() || c.folder == folder {
                    continue;
                }
                // clips in the cloud / with a share link: their cloud copy follows (cloud_follow_move)
                if c.cloud.is_some() {
                    err = Some(format!("\"{}\" is only in the cloud - download it first to move it", c.shown));
                    continue;
                }
                let file = c.path.file_name().unwrap_or_default().to_string_lossy().to_string();
                let rel = if c.folder.is_empty() { file } else { format!("{}/{file}", c.folder) };
                if self.rel_in_cloud(&rel) {
                    follow.push((i, rel));
                }
                jobs.push(MoveJob { idx: i, from: c.path.clone(), dir: dir.clone(), folder: folder.clone(), shown: c.shown.clone() });
            }
        }
        let lib = self.clone();
        let r0 = root.clone();
        let state = Rc::new(RefCell::new((0usize, err)));
        let (s1, s2) = (state.clone(), state);
        crate::bgwork::stream(
            move |tx| {
                let mut broken: Option<PathBuf> = None;
                for j in jobs {
                    if broken.as_ref() == Some(&j.dir) {
                        continue; // the folder couldn't be made (Echo: the rest of that move stops)
                    }
                    let r = move_file(&j, &r0);
                    if r.as_ref().is_err_and(|e| e.0) {
                        broken = Some(j.dir.clone());
                    }
                    let _ = tx.send((j, r.map_err(|e| e.1)));
                }
            },
            move |(j, r): (MoveJob, Result<PathBuf, String>)| {
                let mut s = s1.borrow_mut();
                match r {
                    Ok(new) => {
                        lib.moved(&j, new);
                        s.0 += 1;
                    }
                    Err(e) => s.1 = Some(e),
                }
            },
            move || {
                if let Some(l) = crate::LIB.with(|l| l.borrow().clone()) {
                    let pairs: Vec<(String, String)> = follow.into_iter().map(|(i, o)| (o, crate::cloud::rel_of(&l.clip(i)))).filter(|(o, n)| o != n).collect();
                    crate::cloud::follow_move(pairs);
                }
                let (n, e) = s2.borrow_mut().clone();
                done(n, e);
            },
        );
    }
    /// clip `j.idx` is in its new folder now (`new` = its file): the library entry follows
    fn moved(&self, j: &MoveJob, new: PathBuf) {
        *self.disk_dirs.borrow_mut() = None; // folders may have changed - the sidebar walks again
        let i = j.idx;
        let c = self.clip(i);
        if c.path != j.from {
            return; // changed meanwhile: the disk sync sorts it out
        }
        let folder = j.folder.clone();
        {
            let game = if folder.is_empty() {
                match date_at(&c.name) {
                    Some(k) if !matches!(&c.name[..k], "Clip" | "Montage" | "Recording") => c.name[..k].to_string(),
                    _ => String::new(),
                }
            } else {
                folder.clone()
            };
            self.all.borrow_mut()[i] = Rc::new(Clip {
                path: new,
                name: c.name.clone(),
                folder: folder.clone(),
                sound: game.eq_ignore_ascii_case("sounds"),
                game,
                shown: c.shown.clone(),
                mtime: c.mtime,
                secs: c.secs,
                size: c.size,
                dur: c.dur,
                thumbs: c.thumbs.clone(),
                own_thumb: c.own_thumb.clone(),
                edited: c.edited,
                rec: c.rec,
                gone: Default::default(),
                cloud: None,
            });
        }
    }
    /// Echo's rename_clip: new file name in the same folder, " (Echo)" kept, favourite + tags/note + Echo's
    /// .thumbs files follow. The clip keeps its id. Cloud clips refuse (their cloud copy must follow - real port).
    /// the file rename (it waits up to ~4 s on a locked file) on a worker;
    /// `done` on the UI thread with the shown name or the error
    pub fn rename_clip_bg(self: &Rc<Self>, idx: usize, name: &str, done: impl FnOnce(Result<String, String>) + 'static) {
        let prep = match self.rename_prep(idx, name) {
            Err(e) => return done(Err(e)),
            Ok(Err(shown)) => return done(Ok(shown)),
            Ok(Ok(p)) => p,
        };
        let (from, to) = (prep.from.clone(), prep.to.clone());
        let lib = self.clone();
        crate::lib_net::bg(
            move || rename_patient(&from, &to).map_err(|e| e.replace("A clip in this folder is", "The clip is")),
            move |r| {
                // the clip changed meanwhile (moved / deleted / renamed again): the file went, the library follows
                // on the next disk sync
                done(r.and_then(|_| lib.rename_finish(prep)));
            },
        );
    }
    /// the checks of rename_clip: Ok(Err(shown)) = nothing to do (same name)
    fn rename_prep(&self, idx: usize, name: &str) -> Result<Result<RenamePrep, String>, String> {
        let c = self.clip(idx);
        if c.gone.get() {
            return Err("that clip isn't there any more".into());
        }
        let mut name = crate::file_name::clip_name(name);
        if name.is_empty() {
            return Err("The name can't be empty".into());
        }
        if c.name.ends_with(" (Echo)") && !name.ends_with(" (Echo)") {
            name.push_str(" (Echo)");
        }
        if name == c.name {
            return Ok(Err(c.shown.clone()));
        }
        // tags, star, bookmarks and the editor project are kept by name: a clip with this name in another folder
        // would hand them over (16 Dec 2026: the rename overwrote that clip's)
        if let Some(o) = self.all.borrow().iter().enumerate().find(|(i, o)| *i != idx && !o.gone.get() && o.name == name).map(|(_, o)| o.clone()) {
            let at = if o.folder.is_empty() { "the main folder".to_string() } else { format!("\"{}\"", o.folder) };
            return Err(format!("A clip with that name is in {at} - pick another name"));
        }
        if c.cloud.is_some() {
            return Err(format!("\"{}\" is only in the cloud - download it first to rename it", c.shown));
        }
        let follow = self.in_cloud(idx).then(|| crate::cloud::rel_of(&c));
        let ext = c.path.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_else(|| "mp4".into());
        let new = c.path.with_file_name(format!("{name}.{ext}"));
        // only the clip itself may be there (a change of upper / lower case on Windows); file_name.rs
        if crate::file_name::taken_by_another(&new, &c.path) {
            return Err("A clip with that name already exists".into());
        }
        Ok(Ok(RenamePrep { idx, from: c.path.clone(), to: new, name, follow }))
    }
    /// after the file was renamed: favourite, tags / note, Echo's .thumbs files and the cloud copy follow
    fn rename_finish(&self, prep: RenamePrep) -> Result<String, String> {
        let RenamePrep { idx, from, to: new, name, follow } = prep;
        let c = self.clip(idx);
        if c.path != from || c.gone.get() {
            return Err("That clip changed meanwhile - try again".into());
        }
        let r = self.rename_clip_inner(idx, name, new);
        if let (Ok(_), Some(o)) = (&r, follow) {
            let n = crate::cloud::rel_of(&self.clip(idx));
            if n != o {
                crate::cloud::follow_move(vec![(o, n)]);
            }
        }
        r
    }
    fn rename_clip_inner(&self, idx: usize, name: String, new: PathBuf) -> Result<String, String> {
        let c = self.clip(idx);
        let old = c.name.clone();
        if self.favs.borrow().contains(&old) {
            let _ = self.set_favs(std::slice::from_ref(&old), false);
            let _ = self.set_favs(std::slice::from_ref(&name), true);
        }
        let m = self.meta.borrow().get(&old).cloned();
        if let Some(m) = m {
            let _ = self.set_meta(&old, vec![], String::new());
            let _ = self.set_meta(&name, m.tags, m.note);
        }
        // every .thumbs file of the clip follows (lib_thumbs: also card720 / hero / frames, were left behind)
        let old_file = c.path.file_name().unwrap_or_default().to_string_lossy().to_string();
        crate::lib_thumbs::rename_files(&c.thumbs, &old_file, &new.file_name().unwrap_or_default().to_string_lossy());
        // a picture already in .thumbs (editor export / Save copy) was renamed just above: the normal path finds it
        let own_thumb = c.own_thumb.as_ref().filter(|t| t.parent() != Some(c.thumbs.as_path())).map(|t| {
            let f = t.file_name().map(|f| f.to_string_lossy().replace(&old, &name)).unwrap_or_default();
            let to = t.with_file_name(f);
            if std::fs::rename(t, &to).is_ok() { to } else { t.clone() }
        });
        let shown = shown_name(&name);
        let root_game = match date_at(&name) {
            Some(k) if !matches!(&name[..k], "Clip" | "Montage" | "Recording") => name[..k].to_string(),
            _ => String::new(),
        };
        self.all.borrow_mut()[idx] = Rc::new(Clip {
            path: new,
            edited: is_edited(&name),
            rec: name.starts_with("Recording"),
            shown: shown.clone(),
            name,
            folder: c.folder.clone(),
            game: if !c.folder.is_empty() { c.game.clone() } else { root_game },
            mtime: c.mtime,
            secs: c.secs,
            size: c.size,
            dur: c.dur,
            thumbs: c.thumbs.clone(),
            own_thumb,
            sound: c.sound,
            gone: Default::default(),
            cloud: None,
        });
        self.changed(idx);
        Ok(shown)
    }

    /// is this clip in the cloud / has a share link (Echo's cloud.json / links.json)?
    pub fn in_cloud(&self, idx: usize) -> bool {
        let c = self.clip(idx);
        let file = c.path.file_name().unwrap_or_default().to_string_lossy().to_string();
        self.rel_in_cloud(&if c.folder.is_empty() { file } else { format!("{}/{file}", c.folder) })
    }
    /// is a full copy of this clip in the cloud (cloud.json's files)? A share link alone isn't one: an AV1 clip's link
    /// plays a share copy the server deletes when the link ends. 17 Dec 2026 (bug hunt 2, D1): "Only from this PC",
    /// "Backed up", "Free up space" and the Storage window counted any link as a backup.
    pub fn backed_up(&self, idx: usize) -> bool {
        let c = self.clip(idx);
        let file = c.path.file_name().unwrap_or_default().to_string_lossy().to_string();
        let r = if c.folder.is_empty() { file } else { format!("{}/{file}", c.folder) }.replace('\\', "/").to_lowercase();
        self.cloud_sets(|cl, _| cl.contains(&r))
    }
    /// Echo's delete_clip for these clips: Recycle Bin / Trash, its thumbnails + favourite go, an emptied folder goes.
    /// Cloud clips: only the copy on this PC goes; the clip is put on cloud.json's keep_remote list (like Echo's
    /// "Only from this PC") so it isn't downloaded again. Returns (deleted, first error).
    /// the files go on a worker (`delete_clips_bg`, a clip at a time: Recycle Bin / Trash can wait
    /// on a locked file); `each(done, total)` after every clip and `done(deleted, first error)` run on the UI thread.
    pub fn delete_clips_bg(self: &Rc<Self>, ids: &[usize], mut each: impl FnMut(usize, usize) + 'static, done: impl FnOnce(usize, Option<String>) + 'static) {
        let jobs = self.delete_plan(ids);
        let total = jobs.len();
        let (root, thumbs) = (self.root(), self.thumbs_dir.clone());
        let lib = self.clone();
        let (mut i, mut n, mut err) = (0usize, 0usize, None::<String>);
        let res = Rc::new(RefCell::new((0usize, None::<String>)));
        let r2 = res.clone();
        crate::bgwork::stream(
            move |tx| {
                let mut keep = vec![];
                for j in jobs {
                    let r = delete_file(&j, &root, &thumbs);
                    if r.is_ok() && j.cloud {
                        keep.push(j.rel.clone());
                    }
                    let _ = tx.send((j, r));
                }
                keep_remote(&thumbs, keep);
            },
            move |(j, r): (DelJob, Result<(), String>)| {
                i += 1;
                match r {
                    Ok(()) => {
                        lib.deleted(&j);
                        n += 1;
                    }
                    Err(e) => {
                        err.get_or_insert(e);
                    }
                }
                *r2.borrow_mut() = (n, err.clone());
                each(i, total);
            },
            move || {
                let (n, e) = res.borrow_mut().clone();
                done(n, e);
            },
        );
    }
    /// the clips to delete, as plain data a worker can take (gone ones skipped)
    pub fn delete_plan(&self, ids: &[usize]) -> Vec<DelJob> {
        ids.iter()
            .filter(|&&i| i < self.len() && !self.clip(i).gone.get())
            .map(|&i| {
                let c = self.clip(i);
                let file = c.path.file_name().unwrap_or_default().to_string_lossy().to_string();
                DelJob { idx: i, path: c.path.clone(), name: c.name.clone(), cloud: self.backed_up(i), rel: if c.folder.is_empty() { file } else { format!("{}/{file}", c.folder) } }
            })
            .collect()
    }
    /// the clip's file went (delete_file on a worker): its favourite goes, the library forgets it
    pub fn deleted(&self, j: &DelJob) {
        *self.disk_dirs.borrow_mut() = None; // folders may have changed - the sidebar walks again
        if self.favs.borrow().contains(&j.name) {
            let _ = self.set_favs(std::slice::from_ref(&j.name), false);
        }
        if j.idx < self.len() {
            self.clip(j.idx).gone.set(true);
        }
        self.picked.borrow_mut().remove(&j.idx);
    }

    /// one clip (rel = "Valorant/x.mp4") in Echo's cloud.json / links.json
    fn rel_in_cloud(&self, rel: &str) -> bool {
        let r = rel.replace('\\', "/").to_lowercase();
        self.cloud_sets(|cl, li| cl.contains(&r) || li.contains(&r)) // cached
    }
    /// the folders the Move menu offers (sidebar order, sub-folders indented): (folder, depth)
    pub fn move_targets(&self) -> Vec<(String, usize)> {
        self.nav_items().iter().filter(|n| !n.folder.is_empty()).map(|n| (n.folder.to_string(), n.depth as usize)).collect()
    }

    /// this PC's own icon files for a top folder: <Echo's data folder>/icons/<safe name>.png of the folder's own name,
    /// then of games whose new clips go to this folder (settings.json folder_alias)
    fn local_icon_files(folder: &str, alias: &BTreeMap<String, String>) -> Vec<PathBuf> {
        let Some(dir) = crate::settings::path().parent().map(|p| p.join("icons")) else { return vec![] };
        let safe = |s: &str| s.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' }).collect::<String>();
        let mut names = vec![folder.to_string()];
        names.extend(alias.iter().filter(|(_, v)| v.eq_ignore_ascii_case(folder)).map(|(k, _)| k.clone()));
        names.into_iter().map(|n| dir.join(format!("{}.png", safe(&n)))).collect()
    }
    /// Settings > Games > Your games (29 Nov 2026 - it listed every top folder, so a folder made by hand ("Mixed")
    /// showed up as a game): the games Echo saw (games.json), the top folders that are games by Home's test (:
    /// a game icon, a game's clips go there, or Echo named its clips after it), and games of clips in the main folder
    /// ("Counter-Strike 2 2026-11-05 …" - it has no folder). Sorted, each once.
    pub fn game_names(&self) -> Vec<String> {
        let seen: Vec<String> = json_cached(&crate::settings::path().with_file_name("games.json"))
            .and_then(|v| v.as_object().map(|m| m.keys().cloned().collect()))
            .unwrap_or_default();
        let alias: BTreeMap<String, String> = echo_settings()
            .and_then(|v| v.get("folder_alias").and_then(|m| m.as_object().map(|m| m.iter().filter_map(|(k, x)| Some((k.clone(), x.as_str()?.to_string()))).collect())))
            .unwrap_or_default();
        let mut out: Vec<String> = vec![];
        let mut add = |n: &str| if !n.is_empty() && !out.iter().any(|x| x.eq_ignore_ascii_case(n)) { out.push(n.to_string()) };
        for n in &seen { add(n); }
        let all = self.all();
        let mut tops: Vec<String> = vec![];
        for c in all.iter() {
            match c.folder.split('/').next().unwrap_or("") {
                "" => add(&c.game),
                t if t != "Screenshots" && t != "Exported Clips" && !tops.iter().any(|x| x == t) => tops.push(t.to_string()),
                _ => {}
            }
        }
        for t in tops {
            let tl = t.to_lowercase();
            let named = all.iter().any(|c| (c.folder == t || c.folder.starts_with(&format!("{t}/")))
                && c.name.to_lowercase().strip_prefix(&tl).is_some_and(|rest| date_at(rest) == Some(0)));
            let game = seen.iter().any(|g| g.eq_ignore_ascii_case(&t))
                || alias.values().any(|v| v.eq_ignore_ascii_case(&t))
                || Self::game_icon_path(&t).is_some()
                || named;
            if game { add(&t); }
        }
        out.sort_by_key(|g| g.to_lowercase());
        out
    }
    /// a game's icon file: this PC's own (also of games whose clips go to that folder), else the account's (game_sync)
    pub fn game_icon_path(folder: &str) -> Option<PathBuf> {
        let alias: BTreeMap<String, String> = echo_settings()
            .and_then(|v| v.get("folder_alias").and_then(|m| m.as_object().map(|m| m.iter().filter_map(|(k, x)| Some((k.clone(), x.as_str()?.to_string()))).collect())))
            .unwrap_or_default();
        Self::local_icon_file(folder, &alias).or_else(|| Some(crate::game_sync::icon_file(folder)).filter(|p| p.is_file()))
    }
    /// cloud-games: the first of local_icon_files that exists (the one Echo sends to the account)
    pub fn local_icon_file(folder: &str, alias: &BTreeMap<String, String>) -> Option<PathBuf> {
        Self::local_icon_files(folder, alias).into_iter().find(|p| p.is_file())
    }

    /// Echo's game icon for a top folder (the old sidebar's gameIcons): this PC's own (local_icon_files), else the
    /// Echo Cloud account's icon of that game (cloud-games, 12 Nov 2026: a game played on another PC - game_sync.rs)
    fn game_icon(&self, folder: &str, alias: &BTreeMap<String, String>) -> Option<Image> {
        let mut paths = Self::local_icon_files(folder, alias);
        paths.push(crate::game_sync::icon_file(folder));
        for p in paths {
            let Ok(t) = std::fs::metadata(&p).and_then(|m| m.modified()) else { continue };
            let mut cache = self.icon_cache.borrow_mut();
            if let Some((t0, img)) = cache.get(&p) {
                if *t0 == t {
                    if img.is_some() {
                        return img.clone();
                    }
                    continue;
                }
            }
            let img = Image::load_from_path(&p).ok().filter(|i| i.size().width > 0);
            cache.insert(p, (t, img.clone()));
            if img.is_some() {
                return img;
            }
        }
        None
    }

    pub fn nav_items(&self) -> Vec<NavItem> {
        let d0 = day_start();
        let cnt = |n: usize| SharedString::from(if n > 0 { n.to_string() } else { String::new() });
        let all = self.all();
        let count = |f: &str| all.iter().filter(|c| self.nav_ok(c, f, d0)).count();
        let item = |id: &str, label: &str, n: usize, icon: &str, section: &str| NavItem {
            id: id.into(),
            label: label.into(),
            count: cnt(n),
            initial: "".into(),
            icon: icon.into(),
            section: section.into(),
            depth: 0,
            folder: "".into(),
            real: false,
            drop: "".into(),
            ..Default::default()
        };
        // Echo's sidebar: CLIPS (Cloud + Screenshots come with the real port), FOLDERS, TAGS
        let mut nav = vec![
            item("all", "All clips", all.len(), crate::icons::GRID, "CLIPS"),
            item("today", "Today", count("today"), crate::icons::CLOCK, ""),
            item("week", "This week", count("week"), crate::icons::CAL, ""),
            item("fav", "Favourites", count("fav"), crate::icons::STAR, ""),
            item("edited", "Edited", count("edited"), crate::icons::EDIT, ""),
            item("cloud", "Cloud", count("cloud"), crate::icons::CLOUD, ""),
            item("shots", "Screenshots", crate::lib_shots::count(&self.root()), crate::icons::SHOTS, ""),
        ];
        // folders: real folders on disk (also empty ones) + folders of clips + games that only exist as a name
        // prefix; each top folder (A-Z), then its sub-folders in the remembered order (drag to reorder)
        let set = self.folder_set();
        // top folders: most clips first, like Echo's sidebar (ties A-Z)
        let all_c = self.all();
        let n_in = |f: &str| all_c.iter().filter(|c| Self::in_folder(c, f)).count();
        let mut tops: Vec<(String, usize)> = set.iter().filter(|f| !f.contains('/')).map(|f| (f.clone(), n_in(f))).collect();
        tops.sort_by(|a, b| b.1.cmp(&a.1).then(natural_cmp(&a.0, &b.0)));
        let tops: Vec<String> = tops.into_iter().map(|t| t.0).collect();
        let mut folders: Vec<String> = vec![];
        fn add(f: &str, set: &BTreeSet<String>, m: &LibModel, out: &mut Vec<String>) {
            out.push(f.to_string());
            for k in m.kids_sorted(f, set) {
                add(&k, set, m, out);
            }
        }
        for t in &tops {
            add(t, &set, self, &mut folders);
        }
        let root = self.root();
        let alias: BTreeMap<String, String> =
            echo_settings().and_then(|v| v.get("folder_alias").cloned()).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        for (k, f) in folders.iter().enumerate() {
            let icon = if f.contains('/') { None } else { self.game_icon(f, &alias) };
            let lit = crate::navlight::of_icon(icon.as_ref());
            let depth = f.matches('/').count();
            let label = f.rsplit('/').next().unwrap_or(f);
            let n = all.iter().filter(|c| Self::in_folder(c, f)).count();
            nav.push(NavItem {
                id: format!("game:{f}").into(),
                label: label.into(),
                count: cnt(n),
                initial: if depth > 0 { "".into() } else { label.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default().into() },
                icon: crate::icons::FOLDER.into(),
                section: if k == 0 { "FOLDERS".into() } else { "".into() },
                depth: depth as i32,
                folder: f.as_str().into(),
                real: root.join(f).is_dir() && !folder_reserved(f),
                drop: "".into(),
                has_img: icon.is_some(),
                img: icon.unwrap_or_default(),
                lit: lit.is_some(),
                lit_a: lit.unwrap_or_default().0,
                lit_b: lit.unwrap_or_default().1,
                // the right-click menu's "Merge into <folder>" (every other real folder)
                merge: ModelRc::new(VecModel::from(
                    folders
                        .iter()
                        .filter(|o| *o != f && !o.starts_with(&format!("{f}/")) && root.join(o.as_str()).is_dir() && !folder_reserved(o))
                        .map(|o| SharedString::from(o.as_str()))
                        .collect::<Vec<_>>(),
                )),
            });
        }
        for (k, (t, n)) in self.tag_counts().iter().enumerate() {
            nav.push(NavItem {
                id: format!("tag:{t}").into(),
                label: t.as_str().into(),
                count: cnt(*n),
                initial: "#".into(),
                icon: "".into(),
                section: if k == 0 { "TAGS".into() } else { "".into() },
                depth: 0,
                folder: "".into(),
                real: false,
                drop: "".into(),
                ..Default::default()
            });
        }
        nav
    }

    /// filter panel: sections as lines of chips (Slint has no flow layout: ~ `width` characters per line)
    pub fn filter_lines(&self) -> Vec<FLine> {
        let fsel = self.fsel.borrow();
        let on = |g: &str, k: &str| fsel.get(g).map(|v| v.iter().any(|x| x == k)).unwrap_or(false);
        let all = self.all();
        let cnt = |f: &dyn Fn(&Clip) -> bool| all.iter().filter(|c| f(c)).count() as i32;
        // Echo's #fmenu - Game / Where / Type / Tags (Where always listed); the search box
        // filters the Game and Tags chips by name; Game chips carry the game's icon
        let q = self.fq.borrow().trim().to_lowercase();
        let hit = |label: &str| q.is_empty() || label.to_lowercase().contains(&q);
        let mut sections: Vec<(&str, &str, Vec<FOpt>)> = vec![];
        let mut games = self.games();
        games.sort_by(|a, b| natural_cmp(&a.0, &b.0));
        let alias: BTreeMap<String, String> =
            echo_settings().and_then(|v| v.get("folder_alias").cloned()).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        let mut g: Vec<FOpt> = games
            .iter()
            .filter(|(n, _)| hit(n))
            .map(|(n, c)| {
                let icon = self.game_icon(n, &alias);
                FOpt { group: "game".into(), key: n.as_str().into(), label: n.as_str().into(), count: *c as i32, on: on("game", n), has_img: icon.is_some(), img: icon.unwrap_or_default() }
            })
            .collect();
        let none = cnt(&|c| c.game.is_empty());
        if none > 0 && hit("No game") {
            g.push(FOpt { group: "game".into(), key: "".into(), label: "No game".into(), count: none, on: on("game", ""), ..Default::default() });
        }
        sections.push(("game", "GAME", g));
        sections.push((
            "where",
            "WHERE",
            WHERE
                .iter()
                .map(|(k, l)| FOpt { group: "where".into(), key: (*k).into(), label: (*l).into(), count: cnt(&|c| self.where_ok(c, k)), on: on("where", k), ..Default::default() })
                .collect(),
        ));
        sections.push((
            "type",
            "TYPE",
            TYPES
                .iter()
                .map(|(k, l)| FOpt { group: "type".into(), key: (*k).into(), label: (*l).into(), count: cnt(&|c| self.type_ok(c, k)), on: on("type", k), ..Default::default() })
                .collect(),
        ));
        let tags: Vec<FOpt> = self
            .tag_counts()
            .into_iter()
            .filter(|(t, _)| hit(&format!("#{t}")))
            .map(|(t, n)| FOpt { group: "tag".into(), key: t.as_str().into(), label: format!("#{t}").into(), count: n as i32, on: on("tag", &t), ..Default::default() })
            .collect();
        sections.push(("tag", "TAGS", tags));
        let mut lines = vec![];
        for (_, head, opts) in sections {
            if opts.is_empty() {
                continue;
            }
            let mut cur: Vec<FOpt> = vec![];
            let mut width = 0usize;
            let mut first = true;
            for o in opts {
                // chip width in "characters": label + count + padding
                let w = o.label.chars().count() + o.count.to_string().len() + 6 + if o.on { 2 } else { 0 } + if o.has_img { 3 } else { 0 };
                if !cur.is_empty() && width + w > 64 {
                    lines.push(FLine { head: if first { head.into() } else { "".into() }, opts: ModelRc::new(VecModel::from(std::mem::take(&mut cur))) });
                    first = false;
                    width = 0;
                }
                width += w;
                cur.push(o);
            }
            lines.push(FLine { head: if first { head.into() } else { "".into() }, opts: ModelRc::new(VecModel::from(cur)) });
        }
        lines
    }

    pub fn factive(&self) -> Vec<FOpt> {
        let mut v = vec![];
        for (g, keys) in self.fsel.borrow().iter() {
            for k in keys {
                let label = match g.as_str() {
                    "game" => if k.is_empty() { "No game".to_string() } else { k.clone() },
                    "tag" => format!("#{k}"),
                    "where" => WHERE.iter().find(|t| t.0 == k).map(|t| t.1.to_string()).unwrap_or(k.clone()),
                    _ => TYPES.iter().find(|t| t.0 == k).map(|t| t.1.to_string()).unwrap_or(k.clone()),
                };
                v.push(FOpt { group: g.as_str().into(), key: k.as_str().into(), label: label.into(), count: 0, on: true, ..Default::default() });
            }
        }
        v
    }

    pub fn ftoggle(&self, g: &str, k: &str) {
        let mut f = self.fsel.borrow_mut();
        let v = f.entry(g.to_string()).or_default();
        if let Some(p) = v.iter().position(|x| x == k) {
            v.remove(p);
        } else {
            v.push(k.to_string());
        }
    }

    // ---------- thumbnails ----------
    /// a thumbnail finished decoding (called on the UI thread)
    pub fn thumb_ready(&self, idx: usize, img: Image) {
        self.pending.borrow_mut().remove(&idx);
        if self.suspended.get() {
            return;
        }
        let t = self.tick.get() + 1;
        self.tick.set(t);
        {
            let mut c = self.cache.borrow_mut();
            c.insert(idx, (img, t));
            while c.len() > CACHE_MAX {
                let oldest = c.iter().min_by_key(|(_, (_, t))| *t).map(|(k, _)| *k).unwrap();
                c.remove(&oldest);
            }
        }
        self.changed(idx);
    }

    /// minimized: let go of every thumbnail (cards show empty until the window is back)
    pub fn suspend(&self) {
        if self.suspended.replace(true) {
            return;
        }
        self.cache.borrow_mut().clear();
        self.pending.borrow_mut().clear();
        self.notify.reset();
        self.home_notify.reset();
    }
    pub fn resume(&self) {
        if self.suspended.replace(false) {
            self.notify.reset();
            self.home_notify.reset();
        }
    }
    pub fn is_suspended(&self) -> bool {
        self.suspended.get()
    }

    /// the clip's thumbnail if it's loaded (shown in the player until the video's first picture)
    pub fn thumb_img(&self, idx: usize) -> Option<Image> {
        self.cache.borrow().get(&idx).map(|e| e.0.clone())
    }

}

impl Model for LibModel {
    type Data = Card;
    fn row_count(&self) -> usize {
        self.view.borrow().len()
    }
    fn row_data(&self, row: usize) -> Option<Card> {
        let idx = *self.view.borrow().get(row)?;
        Some(self.card_for(idx, row))
    }
    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

/// Home's cards: the same Card data as the library, for LibModel's `home` list (idx = HOME_BASE + position)
pub struct HomeCards(pub Rc<LibModel>);

impl Model for HomeCards {
    type Data = Card;
    fn row_count(&self) -> usize {
        self.0.home.borrow().len()
    }
    fn row_data(&self, row: usize) -> Option<Card> {
        let idx = *self.0.home.borrow().get(row)?;
        Some(self.0.card_for(idx, HOME_BASE + row))
    }
    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.0.home_notify
    }
}

impl LibModel {
    /// one card's data (`row` = what Card.idx says: a view row, or HOME_BASE + Home position)
    fn card_for(&self, idx: usize, row: usize) -> Card {
        let c = self.clip(idx);
        let t = self.tick.get() + 1;
        self.tick.set(t);
        let thumb = match self.cache.borrow_mut().get_mut(&idx) {
            Some(e) => {
                e.1 = t;
                Some(e.0.clone())
            }
            None => None,
        };
        let has = thumb.is_some();
        // a picture made later (cloud-only clips get theirs from the cloud) is picked up on the next draw
        let p = c.thumb();
        if !has && !self.suspended.get() && p.exists() && self.pending.borrow_mut().insert(idx) {
            // + the clip file (local clips): the loader makes a sharper 720 px still of the same moment once
            let _ = self.tx.send((idx, p, if c.cloud.is_none() { Some(c.path.clone()) } else { None }));
        } else if !has && !self.suspended.get() && c.cloud.is_none() && !c.gone.get() && !p.exists() {
            // 10 Nov: a clip on this PC with no card picture at all: make it (lib_thumbs; once per run)
            crate::lib_thumbs::missing(idx, &c.path, &c.thumbs);
        } else if has && c.dur.is_none() && c.cloud.is_none() && !c.gone.get() && !self.suspended.get() && !self.probed.borrow().contains_key(&idx) {
            // a picture but no length (exports from before the editor saved it): read it once
            crate::lib_thumbs::missing(idx, &c.path, &c.thumbs);
        }
        let (in_cloud, shared) = self.cloud_flags(&c);
        let m = self.meta.borrow();
        let (tags, note): (Vec<SharedString>, String) = match m.get(&c.name) {
            Some(e) => (e.tags.iter().map(|t| SharedString::from(t.as_str())).collect(), e.note.replace('\n', " ")),
            None => (vec![], String::new()),
        };
        // 9 Nov: Echo's .gico - the game's icon top-left on the picture (gameIcons[gameOf(c)]); the same
        // icons/<game>.png + cache as the sidebar folders
        let game_top = c.game.split('/').next().unwrap_or("").to_string();
        let gicon = if game_top.is_empty() { None } else { self.game_icon(&game_top, &BTreeMap::new()) };
        let job = crate::lib_cards::job_of(&c.path);
        Card {
            has_gicon: gicon.is_some(),
            gicon: gicon.unwrap_or_default(),
            idx: row as i32,
            title: SharedString::from(c.shown.as_str()),
            when: ago(c.mtime).into(),
            size: fmt_size(c.size).into(),
            dur: c.dur.or_else(|| self.probed.borrow().get(&idx).copied()).filter(|d| *d > 0.0).map(fmt_dur).unwrap_or_default().into(),
            // Echo's per-card job ("Waiting…" / "Making smaller 42%")
            job: job.as_ref().map(|j| j.0.as_str()).unwrap_or("").into(),
            job_pct: job.as_ref().map(|j| j.1).unwrap_or(0.0),
            job_wait: job.as_ref().is_some_and(|j| j.2),
            game: SharedString::from(c.game.split('/').next().unwrap_or("")),
            thumb: thumb.unwrap_or_default(),
            has_thumb: has,
            fav: self.favs.borrow().contains(&c.name),
            picked: self.picked.borrow().contains(&idx),
            edited: c.edited,
            fresh: crate::home_inbox::is_new(&c),
            tags: ModelRc::new(VecModel::from(tags)),
            note: note.into(),
            cloud: in_cloud && c.cloud.is_none(),
            shared,
            cloud_only: c.cloud.is_some(),
            views: if shared {
                match crate::cloud::views_of(&crate::cloud::rel_of(&c)) {
                    // the chip has a link icon in front, so "Shared" only when nobody watched it yet
                    0 => "Shared".into(),
                    1 => "1 view".into(),
                    n => format!("{n} views").into(),
                }
            } else {
                "".into()
            },
            nviews: if shared { crate::cloud::views_of(&crate::cloud::rel_of(&c)) as i32 } else { 0 },
            // Echo's title on the Shared badge
            views_tip: if shared {
                match crate::cloud::views_of(&crate::cloud::rel_of(&c)) {
                    0 => "Shared - link copied before".into(),
                    n => format!("Shared - watched {n} time{} on its share page", if n == 1 { "" } else { "s" }).into(),
                }
            } else {
                "".into()
            },
        }
    }
    /// (in the cloud, has a share link) for badges - from the cache of cloud.json / links.json
    fn cloud_flags(&self, c: &Clip) -> (bool, bool) {
        let file = c.path.file_name().unwrap_or_default().to_string_lossy().to_string();
        let rel = if c.folder.is_empty() { file } else { format!("{}/{file}", c.folder) }.to_lowercase();
        self.cloud_sets(|cl, li| (cl.contains(&rel), li.contains(&rel)))
    }
    /// a link ran out: the marks are worked out again although neither file changed
    pub fn links_again(&self) {
        *self.cloud_cache.borrow_mut() = None;
    }
    /// Echo's cloud.json rels + links.json keys (lower-case, '/'), parsed again only when one of
    /// the two files changed (size / time, looked at no more than every 300 ms) - was a parse on every lookup
    fn cloud_sets<T>(&self, f: impl FnOnce(&HashSet<String>, &HashSet<String>) -> T) -> T {
        let recent = self.cloud_cache.borrow().as_ref().is_some_and(|x| x.0.elapsed() < std::time::Duration::from_millis(300));
        if !recent {
            let stamp = |n: &str| std::fs::metadata(self.thumbs_dir.join(n)).ok().map(|m| (m.modified().ok(), m.len()));
            let key = [stamp("cloud.json"), stamp("links.json")];
            let same = self.cloud_cache.borrow().as_ref().is_some_and(|x| x.1 == key);
            if same {
                if let Some(x) = self.cloud_cache.borrow_mut().as_mut() {
                    x.0 = std::time::Instant::now();
                }
            } else {
                let read = |n: &str| std::fs::read_to_string(self.thumbs_dir.join(n)).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
                let norm = |x: &str| x.replace('\\', "/").to_lowercase();
                let cloud: HashSet<String> = read("cloud.json")
                    .and_then(|v| v.get("files").and_then(|f| f.as_array()).cloned())
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|x| x.get("rel").and_then(|r| r.as_str()).map(norm))
                    .collect();
                let links = crate::cloud::links::rels(&self.thumbs_dir);
                *self.cloud_cache.borrow_mut() = Some((std::time::Instant::now(), key, cloud, links));
            }
        }
        let cc = self.cloud_cache.borrow();
        let (_, _, cl, li) = cc.as_ref().unwrap();
        f(cl, li)
    }
}

/// the sharper card picture next to Echo's 480 px one: <name>.jpg -> <name>.card720.jpg
pub fn card_hi_path(thumb: &Path) -> PathBuf {
    let stem = thumb.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    thumb.with_file_name(format!("{stem}.card720.jpg"))
}

/// made, and not older than Echo's picture (a new "Use as thumbnail" makes it again)
pub fn card_hi_fresh(thumb: &Path, hi: &Path) -> bool {
    let m = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    match (m(hi), m(thumb)) {
        (Some(h), Some(t)) => h >= t,
        (Some(_), None) => true,
        _ => false,
    }
}

/// 720 px still of the moment Echo's thumbnail shows (<name>.thumbt, else 0.5 s like Echo's thumb())
pub fn make_card_hi(clip: &Path, thumb: &Path, hi: &Path) -> bool {
    if !clip.exists() {
        return false;
    }
    let Some(ff) = crate::sheets::ffmpeg() else { return false };
    let stem = thumb.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let at = std::fs::read_to_string(thumb.with_file_name(format!("{stem}.thumbt"))).ok().and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(0.5);
    let tmp = hi.with_extension("tmp.jpg");
    let ok = crate::edrender::hidden_cmd(&ff)
        .args(["-hide_banner", "-loglevel", "error", "-y", "-ss", &format!("{at:.3}"), "-i"])
        .arg(clip)
        .args(["-frames:v", "1", "-vf", "scale=720:-2:flags=lanczos", "-q:v", "3"])
        .arg(&tmp)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    ok && std::fs::rename(&tmp, hi).is_ok()
}

/// Background decoder: JPEG -> RGB pixels (Send), turned into a Slint Image on the UI thread.
pub fn decode(path: &Path) -> Option<SharedPixelBuffer<Rgb8Pixel>> {
    let img = image::open(path).ok()?.to_rgb8();
    Some(SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(img.as_raw(), img.width(), img.height()))
}

/// What `patch_rows` did (for the tests).
#[derive(Debug, Default, PartialEq)]
pub struct Patch {
    pub changed: usize,
    pub added: usize,
    pub removed: usize,
    pub reset: bool,
}

/// 10 Nov 2026: `m` becomes `new` with as few model changes as possible: rows that differ are changed in place
/// (Slint's ListView keeps the row and only gives it the new data), only the rows in between the same start and
/// the same end are added / removed. `VecModel::set_vec` would reset the model, and a ListView drops every row on a
/// reset - the list jumped up and every card's picture was drawn again. A very big change (another folder with
/// hundreds of rows less / more) still resets: one reset is cheaper than hundreds of single adds / removes, and the
/// list jumps to the top for another folder anyway (lib-top-seq).
pub fn patch_rows<T: Clone + PartialEq + 'static>(m: &VecModel<T>, new: Vec<T>) -> Patch {
    const MAX_ADD_REMOVE: usize = 300;
    let (old_n, new_n) = (m.row_count(), new.len());
    let same = |i: usize, j: usize| m.row_data(i).is_some_and(|r| r == new[j]);
    let mut pre = 0;
    while pre < old_n.min(new_n) && same(pre, pre) {
        pre += 1;
    }
    let mut suf = 0;
    while suf < (old_n - pre).min(new_n - pre) && same(old_n - 1 - suf, new_n - 1 - suf) {
        suf += 1;
    }
    let (om, nm) = (old_n - pre - suf, new_n - pre - suf);
    let mut p = Patch::default();
    if om.abs_diff(nm) > MAX_ADD_REMOVE {
        m.set_vec(new);
        p.reset = true;
        return p;
    }
    let both = om.min(nm);
    for i in pre..pre + both {
        if !same(i, i) {
            m.set_row_data(i, new[i].clone());
            p.changed += 1;
        }
    }
    // the extra old rows go from the end of the middle (each remove shifts less); new ones go in order
    for i in (pre + both..pre + om).rev() {
        m.remove(i);
        p.removed += 1;
    }
    for i in pre + both..pre + nm {
        m.insert(i, new[i].clone());
        p.added += 1;
    }
    p
}

#[cfg(test)]
mod patch_tests {
    use super::*;

    fn run(old: &[i32], new: &[i32]) -> Patch {
        let m = VecModel::from(old.to_vec());
        let p = patch_rows(&m, new.to_vec());
        assert_eq!(m.iter().collect::<Vec<_>>(), new, "{old:?} -> {new:?}");
        p
    }

    #[test]
    fn edits_stand_next_to_their_original() {
        let t = |s: u64| SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(s);
        let clip = |name: &str, folder: &str, s: u64| {
            let f = std::env::temp_dir().join("echo-spot-test");
            std::fs::write(&f, b"x").unwrap();
            let md = std::fs::metadata(&f).unwrap();
            let mut c = make_clip(&PathBuf::from(format!("/nowhere/{name}.mp4")), folder, Path::new("/nowhere"), &md).unwrap();
            (c.mtime, c.secs) = (t(s), s as i64);
            c
        };
        let all = vec![
            clip("A 2026-11-02 10-00-00 (Echo)", "A", 100),
            clip("A 2026-11-02 10-00-00 (Echo) (trim)", "A", 900),
            clip("A 2026-11-02 10-00-00 (Echo) (trim) (edit 2)", "A", 950),
            clip("B 2026-11-03 10-00-00", "B", 300),
            clip("Gone 2026-11-01 09-00-00 (edit)", "A", 990),
            clip("no date (edit)", "A", 991),
            clip("same", "B", 10),
            clip("same", "A", 20),
            clip("same (edit)", "A", 992),
        ];
        let s = edit_spots(&all.iter().collect::<Vec<_>>());
        assert_eq!(s.get(&1), Some(&(t(100), t(900))));
        assert_eq!(s.get(&2), Some(&(t(100), t(950))), "an edit of an edit");
        assert_eq!(s.get(&4).map(|x| x.0), name_time("Gone 2026-11-01 09-00-00"), "the original is gone: the time in the name");
        assert!(s.get(&4).is_some());
        assert_eq!(s.get(&5), None, "no original and no time: where it was");
        assert_eq!(s.get(&8), Some(&(t(20), t(992))), "the original in its own folder");
        assert_eq!(s.len(), 4);
        let order = |new: bool| {
            let mut v: Vec<usize> = (0..4).collect();
            let at = |i: usize| (s.get(&i).map_or(all[i].mtime, |x| x.0), s.get(&i).map(|x| x.1));
            v.sort_by(|&a, &b| time_order(at(a), at(b), new));
            v
        };
        assert_eq!(order(true), [3, 2, 1, 0], "Newest: the edits just before their original, the newest edit first");
        assert_eq!(order(false), [0, 1, 2, 3]);
    }
    #[test]
    fn same_rows_change_nothing() {
        // "Free up space" in All clips: the rows stay the same - nothing is touched, the ListView keeps every row
        assert_eq!(run(&[1, 2, 3, 4], &[1, 2, 3, 4]), Patch::default());
        assert_eq!(run(&[], &[]), Patch::default());
    }

    #[test]
    fn one_row_changes_in_place() {
        assert_eq!(run(&[1, 2, 3, 4], &[1, 9, 3, 4]), Patch { changed: 1, ..Default::default() });
    }

    #[test]
    fn delete_shifts_without_reset() {
        // a clip deleted: later rows' `first` shift by one (all differ) and the last row goes
        let p = run(&[10, 20, 30, 40, 50], &[10, 21, 31, 41]);
        assert!(!p.reset);
        assert_eq!((p.changed, p.removed, p.added), (3, 1, 0));
        let p = run(&[1, 2, 3], &[1, 2, 3, 4, 5]);
        assert_eq!((p.changed, p.removed, p.added, p.reset), (0, 0, 2, false));
        let p = run(&[1, 2, 3, 4, 5], &[1, 5]);
        assert_eq!((p.changed, p.removed, p.added, p.reset), (0, 3, 0, false));
        let p = run(&[1, 2, 3], &[]);
        assert_eq!((p.changed, p.removed, p.added, p.reset), (0, 3, 0, false));
        let p = run(&[], &[7, 8]);
        assert_eq!((p.changed, p.removed, p.added, p.reset), (0, 0, 2, false));
    }

    #[test]
    fn huge_change_resets() {
        let big: Vec<i32> = (0..1000).collect();
        assert!(run(&big, &[5]).reset);
        assert!(run(&[5], &big).reset);
    }

    #[test]
    fn grid_rows_compare_by_value() {
        // GridRow (Slint struct) must compare by value for the patch to see "same row"
        let r = |first: i32| GridRow { header: "".into(), count: "".into(), first, n: 4, extra: 0, last: false, saving: 0, sfirst: 0 };
        let m = VecModel::from(vec![r(0), r(4), r(8)]);
        assert_eq!(patch_rows(&m, vec![r(0), r(4), r(8)]), Patch::default());
    }

    /// rows as (header, first, n, saving, sfirst, last) for the grid_rows tests
    fn shape(rows: &[GridRow]) -> Vec<(String, i32, i32, i32, i32, bool)> {
        rows.iter().map(|r| (r.header.to_string(), r.first, r.n, r.saving, r.sfirst, r.last)).collect()
    }

    /// 24 Nov 2026: two quick saves = two "Saving clip…" cards; the cards in the rows still add up to every clip
    #[test]
    fn grid_rows_saving_cards() {
        let g = |v: &[(&str, usize, usize)]| v.iter().map(|(a, b, c)| (a.to_string(), *b, *c)).collect::<Vec<_>>();
        let none = |_: usize, _: usize| 0;
        let h = |s: &str, first: i32| (s.to_string(), first, 0, 0, 0, false);
        let today = g(&[("Today", 0, 3), ("November 2026", 3, 5)]);
        // no saves: as before
        assert_eq!(
            shape(&grid_rows(&today, 4, 0, none)),
            vec![h("Today", 0), ("".into(), 0, 3, 0, 0, true), h("November 2026", 3), ("".into(), 3, 4, 0, 0, false), ("".into(), 7, 1, 0, 0, true)]
        );
        // one save: first in the top row, one clip less in that row
        assert_eq!(
            shape(&grid_rows(&today, 4, 1, none))[..3],
            [h("Today", 0), ("".into(), 0, 3, 1, 0, true), h("November 2026", 3)]
        );
        // two saves, 4 columns: both in the first row, then the clips that don't fit go to a 2nd row
        assert_eq!(
            shape(&grid_rows(&today, 4, 2, none))[..3],
            [h("Today", 0), ("".into(), 0, 2, 2, 0, false), ("".into(), 2, 1, 0, 0, true)]
        );
        // five saves in 4 columns: a full row of saving cards, then 1 + 3 clips
        assert_eq!(
            shape(&grid_rows(&today, 4, 5, none))[..3],
            [h("Today", 0), ("".into(), 0, 0, 4, 0, false), ("".into(), 0, 3, 1, 4, true)]
        );
        // nothing listed yet: a "Today" group of saving cards only
        assert_eq!(shape(&grid_rows(&[], 4, 2, none)), vec![h("Today", 0), ("".into(), 0, 0, 2, 0, true)]);
        assert_eq!(shape(&grid_rows(&[], 2, 3, none)), vec![h("Today", 0), ("".into(), 0, 0, 2, 0, false), ("".into(), 0, 0, 1, 2, true)]);
        // list view (1 column): a row per saving card, then the clips
        assert_eq!(
            shape(&grid_rows(&g(&[("Today", 0, 2)]), 1, 2, none)),
            vec![h("Today", 0), ("".into(), 0, 0, 1, 0, false), ("".into(), 0, 0, 1, 1, false), ("".into(), 0, 1, 0, 0, false), ("".into(), 1, 1, 0, 0, true)]
        );
        // every clip is in exactly one row and every saving card once, whatever the counts
        for cols in 1..6 {
            for saves in 0..9 {
                let rows = grid_rows(&today, cols, saves, none);
                let cards: Vec<i32> = rows.iter().filter(|r| r.header.is_empty()).flat_map(|r| r.first..r.first + r.n).collect();
                assert_eq!(cards, (0..8).collect::<Vec<_>>(), "cols {cols} saves {saves}");
                let s: Vec<i32> = rows.iter().flat_map(|r| r.sfirst..r.sfirst + r.saving).collect();
                assert_eq!(s, (0..saves as i32).collect::<Vec<_>>(), "cols {cols} saves {saves}");
                assert!(rows.iter().all(|r| (r.n + r.saving) as usize <= cols), "row too full: cols {cols} saves {saves}");
            }
        }
    }
}
