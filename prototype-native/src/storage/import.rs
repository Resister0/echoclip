//! Settings > Storage > "Bring in clips from other apps": Medal / SteelSeries Moments / Outplayed / Insights
//! folders found on this PC (port of Echo's recorder.rs import_sources), and since 26 Dec 2026 NVIDIA, AMD, Xbox Game Bar, OBS and
//! Segra (importplaces.rs).
//! in the old Echo the Medal line kept showing the OLD number of clips / GB after most
//! of the Medal clips were deleted in Explorer. Here the folders are read again every time the page shows them and
//! every few seconds while it's open, files that are gone are simply not counted, and clips Echo already imported
//! (Echo's .thumbs/imported.json) are counted apart - so the line always says what an import would bring in now.
//! The import itself stays look-only in the prototype; the real port re-reads the folder when Import is clicked
//! (a file deleted in between is skipped, not an error).
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use crate::importplaces::Only;
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq)]
pub struct Source {
    pub app: String,
    pub path: PathBuf,
    pub only: Only,
    /// clips an import would copy now
    pub new: usize,
    pub new_bytes: u64,
    /// clips still there that Echo already imported
    pub done: usize,
}

const VIDEO_EXTS: [&str; 12] = ["mp4", "mov", "m4v", "mkv", "webm", "avi", "ts", "flv", "wmv", "mpg", "mpeg", "3gp"];

/// Medal keeps clips in <capture folder>\Clips next to Editor / Thumbnails: start there when it exists
pub fn import_root(p: &Path) -> PathBuf {
    let c = p.join("Clips");
    if c.is_dir() {
        c
    } else {
        p.to_path_buf()
    }
}

/// every video under `dir` that is there NOW, with its size (a file deleted while we look is skipped)
fn collect_videos(dir: &Path, depth: u32, only: Only, out: &mut Vec<(PathBuf, u64)>) {
    if depth > only.depth() {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let n = e.file_name().to_string_lossy().to_lowercase();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            // "Shared Clips" (SteelSeries) are extra copies made for sharing - skip them
            if n.starts_with('.') || ["thumbnails", "thumbs", "editor", "cache", "temp", "tmp", "screenshots", "logs", "shared clips"].contains(&n.as_str()) {
                continue;
            }
            collect_videos(&p, depth + 1, only, out);
        } else {
            let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !VIDEO_EXTS.contains(&ext.as_str()) || n.contains(".tmp") || n.contains(".part") || !only.takes(&e.file_name().to_string_lossy()) {
                continue;
            }
            // metadata fails for a file deleted a moment ago / a broken shortcut: not counted
            if let Ok(md) = std::fs::metadata(&p) {
                if md.is_file() {
                    out.push((p, md.len()));
                }
            }
        }
    }
}

/// the clips an import from `root` would look at. The Settings line and the import itself (lib_import.rs) both ask here, so
/// the number on the line is the number that comes in
pub fn videos(root: &Path, only: Only, clips_dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut v = Vec::new();
    collect_videos(root, 0, only, &mut v);
    v.retain(|(f, _)| !f.starts_with(clips_dir));
    v
}

/// nothing may come from the clips folder itself. A folder around it is fine only where the file names say whose they are
pub fn allowed(root: &Path, only: Only, clips_dir: &Path) -> bool {
    !root.starts_with(clips_dir) && (only.shared() || !clips_dir.starts_with(root))
}

/// folder paths ("D:\Clips") written inside small settings files of another app (covers a moved capture folder)
fn paths_in_settings(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    if depth > 3 || out.len() > 40 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            paths_in_settings(&p, depth + 1, out);
            continue;
        }
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if !["json", "ini", "cfg", "config", "xml"].contains(&ext.as_str()) || std::fs::metadata(&p).map_or(true, |m| m.len() > 2_000_000) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&p) else { continue };
        let b = text.as_bytes();
        for i in 1..b.len().saturating_sub(2) {
            if b[i] == b':' && b[i + 1] == b'\\' && b[i - 1].is_ascii_alphabetic() && (i < 2 || !b[i - 2].is_ascii_alphanumeric()) {
                let rest = &text[i - 1..];
                let end = rest.find(|c: char| c == '"' || c == '\'' || c == '\n' || c == '\r' || c == '<' || c == ',').unwrap_or(rest.len());
                let q = PathBuf::from(settings_path(&rest[..end]));
                // a clip file (Medal's list of clips, also ones deleted since) -> its folder; folders that are
                // gone are dropped later (is_dir)
                let q = if q.extension().is_some_and(|x| VIDEO_EXTS.contains(&x.to_string_lossy().to_lowercase().as_str())) {
                    q.parent().map(|p| p.to_path_buf()).unwrap_or(q)
                } else {
                    q
                };
                if !out.contains(&q) && out.len() <= 40 {
                    out.push(q);
                }
            }
        }
    }
}

/// a Windows path as a settings file writes it (JSON doubles each backslash, some use "/") -> D:\Medal. 21 Dec 2026:
/// a drive on its own keeps its backslash - D:\ became "D:", which Windows reads as "the current folder on D:", and
/// the import card said "D:Clips"
fn settings_path(raw: &str) -> String {
    let p = raw.replace("\\\\", "\\").replace('/', "\\");
    let p = p.trim_end_matches('\\');
    if p.len() == 2 && p.ends_with(':') { format!("{p}\\") } else { p.to_string() }
}

/// Echo's imported.json: "path in lower case|size" of every file it already copied
fn imported(clips_dir: &Path) -> HashSet<String> {
    std::fs::read_to_string(clips_dir.join(".thumbs").join("imported.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// read the folders now (no cache)
pub fn scan(clips_dir: &Path) -> Vec<Source> {
    let env = |k: &str| std::env::var(k).map(PathBuf::from).unwrap_or_default();
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).map(PathBuf::from).unwrap_or_default();
    let (appdata, progdata) = (env("APPDATA"), env("ProgramData"));
    let vids = echo_core::settings::videos_dir();
    let mut cands: Vec<(String, PathBuf, Only)> = [
        ("Medal", vids.join("Medal")),
        ("Medal", home.join("Medal")),
        ("SteelSeries Moments", vids.join("SteelSeries Moments")),
        ("SteelSeries Moments", vids.join("SteelSeries")),
        ("SteelSeries Moments", vids.join("Moments")),
        ("SteelSeries Moments", home.join("SteelSeries Moments")),
        ("Outplayed", vids.join("Overwolf").join("Outplayed")),
        ("Outplayed", vids.join("Outplayed")),
        ("Insights", vids.join("Insights Capture")),
    ]
    .into_iter()
    .map(|(a, p)| (a.to_string(), p, Only::All))
    .collect();
    cands.extend(crate::importplaces::more(&vids, &home, &appdata).into_iter().map(|(a, p, o)| (a.to_string(), p, o)));
    if cfg!(windows) {
        for d in ["C", "D", "E"] {
            cands.insert(0, ("Medal".into(), PathBuf::from(format!(r"{d}:\Medal")), Only::All));
        }
        for (app, d) in [("Medal", appdata.join("Medal")), ("SteelSeries Moments", progdata.join("SteelSeries").join("GG"))] {
            let mut found = Vec::new();
            if !d.as_os_str().is_empty() {
                paths_in_settings(&d, 0, &mut found);
            }
            cands.extend(found.into_iter().map(|p| (app.to_string(), p, Only::All)));
        }
    }
    // test hook: ECHO_IMPORT_DIRS="Medal=/some/folder;Outplayed=/other"
    if let Ok(t) = std::env::var("ECHO_IMPORT_DIRS") {
        for part in t.split(';') {
            if let Some((app, p)) = part.split_once('=') {
                let only = match app { "NVIDIA" => Only::Nvidia, "OBS" => Only::Obs, _ => Only::All };
                cands.insert(0, (app.to_string(), PathBuf::from(p), only));
            }
        }
    }
    // the apps with a folder of their own first: what lies in one of those is theirs, whoever else looks around it
    cands.sort_by_key(|(_, _, o)| o.shared());
    let seen = imported(clips_dir);
    let mut out: Vec<Source> = Vec::new();
    for (app, p, only) in cands {
        let p = import_root(&p);
        if !p.is_dir() || !allowed(&p, only, clips_dir) {
            continue;
        }
        if out.iter().any(|s| if only.shared() { s.only == only && s.path == p } else { p.starts_with(&s.path) || s.path.starts_with(&p) }) {
            continue;
        }
        let v = videos(&p, only, clips_dir);
        if v.is_empty() {
            continue; // everything deleted: the line goes
        }
        let (mut new, mut new_bytes, mut done) = (0, 0u64, 0);
        for (f, n) in &v {
            if seen.contains(&format!("{}|{}", f.to_string_lossy().to_lowercase(), n)) {
                done += 1;
            } else {
                new += 1;
                new_bytes += n;
            }
        }
        out.push(Source { app, path: p, only, new, new_bytes, done });
    }
    out
}

thread_local! {
    static LAST: RefCell<Option<(Instant, PathBuf, Vec<Source>)>> = const { RefCell::new(None) };
    /// a scan is running on a worker
    static BUSY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// redraws the Settings page when a scan found something new (main.rs)
    static REFRESH: RefCell<Option<std::rc::Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

/// who redraws the Settings page when the other apps' folders changed
pub fn set_refresh(f: std::rc::Rc<dyn Fn()>) {
    REFRESH.with(|r| *r.borrow_mut() = Some(f));
}

/// read the folders again on a worker; the page is redrawn when the answer changed
fn rescan(clips_dir: &Path) {
    if BUSY.with(|b| b.replace(true)) {
        return;
    }
    let (d, d2) = (clips_dir.to_path_buf(), clips_dir.to_path_buf());
    crate::lib_net::bg(
        move || scan(&d),
        move |v| {
            BUSY.with(|b| b.set(false));
            let same = LAST.with(|l| l.borrow().as_ref().is_some_and(|x| x.1 == d2 && x.2 == v));
            LAST.with(|l| *l.borrow_mut() = Some((Instant::now(), d2, v)));
            if !same {
                if let Some(f) = REFRESH.with(|r| r.borrow().clone()) {
                    f();
                }
            }
        },
    );
}

/// the folders as last read (never waits); read again on a worker when that was more than 1.5 s ago
/// (the Settings page rebuilds on every change)
pub fn sources(clips_dir: &Path) -> Vec<Source> {
    let (v, fresh) = LAST.with(|l| match l.borrow().as_ref().filter(|x| x.1 == clips_dir) {
        Some((t, _, v)) => (v.clone(), t.elapsed() < Duration::from_millis(1500)),
        None => (vec![], false),
    });
    if !fresh {
        rescan(clips_dir);
    }
    v
}

/// the app a line's button was for
pub fn picked(clips_dir: &Path, act: &str) -> Option<Source> {
    sources(clips_dir).into_iter().find(|s| act == format!("import:{}:{}", s.app, s.path.to_string_lossy()))
}

/// read again (on a worker); the page is redrawn by `set_refresh`'s callback when something changed (clips deleted
/// / added in the other app). Always false now - kept for the Settings timer in main.rs.
pub fn changed(clips_dir: &Path) -> bool {
    rescan(clips_dir);
    false
}

/// one Settings line per app: (label, sub, button, the button's action). The action names the folder: the list is read again every
/// few seconds, and a place in it could have become another app's by the click
/// 21 Dec 2026: each label and sub is one whole text the packs have (the page translates it as it is), with the app
/// name, the folder and the numbers filled in - the folder glued in front of "all 3 clips are already in Echo" kept
/// every pattern from matching, so these lines stayed English
pub fn lines(clips_dir: &Path) -> Vec<(String, String, String, String)> {
    let one = |s: Source| {
        let path = s.path.to_string_lossy().to_string();
        let (label, sub, btn) = line(&s.app, &path, s.new, &crate::library::fmt_size(s.new_bytes), s.done);
        (label, sub, btn, format!("import:{}:{path}", s.app))
    };
    sources(clips_dir).into_iter().map(one).collect()
}

/// (label, sub, button) of one app's line; `done` = clips Echo already has
fn line(app: &str, path: &str, new: usize, size: &str, done: usize) -> (String, String, String) {
    if new == 0 {
        let sub = if done == 1 { format!("{path} · its 1 clip is already in Echo") } else { format!("{path} · all {done} clips are already in Echo") };
        return (format!("{app}: nothing new"), sub, String::new());
    }
    let label = if new == 1 { format!("{app}: 1 clip ({size})") } else { format!("{app}: {new} clips ({size})") };
    let sub = match done {
        0 => path.to_string(),
        1 => format!("{path} · 1 clip already in Echo"),
        d => format!("{path} · {d} clips already in Echo"),
    };
    (label, sub, "Import".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_whole_pack_texts() {
        let t = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        assert_eq!(line("Medal", "D:\\Medal\\Clips", 0, "0.0 MB", 1), t("Medal: nothing new", "D:\\Medal\\Clips · its 1 clip is already in Echo", ""));
        assert_eq!(line("Medal", "D:\\Medal\\Clips", 0, "0.0 MB", 7), t("Medal: nothing new", "D:\\Medal\\Clips · all 7 clips are already in Echo", ""));
        assert_eq!(line("Outplayed", "/v/Outplayed", 1, "12.0 MB", 0), t("Outplayed: 1 clip (12.0 MB)", "/v/Outplayed", "Import"));
        assert_eq!(line("Outplayed", "/v/Outplayed", 5, "1.20 GB", 1), t("Outplayed: 5 clips (1.20 GB)", "/v/Outplayed · 1 clip already in Echo", "Import"));
        assert_eq!(line("Outplayed", "/v/Outplayed", 5, "1.20 GB", 3), t("Outplayed: 5 clips (1.20 GB)", "/v/Outplayed · 3 clips already in Echo", "Import"));
    }

    #[test]
    fn a_drive_on_its_own_keeps_its_backslash() {
        assert_eq!(super::settings_path("D:\\\\"), "D:\\");
        assert_eq!(super::settings_path("D:/"), "D:\\");
        assert_eq!(super::settings_path("D:\\\\Medal\\\\Clips\\\\"), "D:\\Medal\\Clips");
        assert_eq!(super::settings_path("E:/Videos/Medal"), "E:\\Videos\\Medal");
    }
}
