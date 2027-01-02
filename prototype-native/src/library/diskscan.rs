//! What the library reads from the clips folder: its folders and clip files, for files that came or went outside Echo. Every 3 seconds in front,
//! 15 behind another window. A folder's own time changes when a file or folder in it comes or goes, so while those times and cloud.json's are the
//! same nothing is read at all (24 Dec 2026): the whole tree was walked twice each time, cloud.json parsed and each cloud clip looked up.
//! A full read still comes every 30 s, for drives that don't keep a folder's time (exFAT, some network drives); one that is caught at it is
//! read fully each time from then on. No window here.

use crate::library::{clip_from, folder_reserved, Clip};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

/// what the disk sync reads from the disk - gathered on a worker, applied by `LibModel::sync_apply`
pub struct DiskScan {
    pub root_ok: bool,
    /// the folders on disk (the sidebar's folder list)
    pub dirs: BTreeSet<String>,
    pub on_disk: HashSet<PathBuf>,
    pub conly: Vec<(String, u64, u64)>,
    /// clip files the library doesn't know yet, already read (settled: not written to for 3 s)
    pub new_clips: Vec<Clip>,
}

/// One walk of the clips folder.
#[derive(Default)]
struct Tree {
    dirs: BTreeSet<String>,
    files: HashSet<PathBuf>,
    /// every folder that was read and its time from just before
    times: Vec<(PathBuf, Option<SystemTime>)>,
}

fn time_of(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// Folders 5 levels deep and the clips in them. A folder of Echo's own (Screenshots) isn't in the sidebar, but clips in it count.
fn tree(root: &Path) -> Tree {
    fn walk(dir: &Path, rel: &str, depth: u32, out: &mut Tree) {
        out.times.push((dir.to_path_buf(), time_of(dir)));
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let p = e.path();
            match e.file_type() {
                Ok(t) if t.is_dir() => {
                    let r = if rel.is_empty() { name } else { format!("{rel}/{name}") };
                    if depth < 5 {
                        if !folder_reserved(&r) {
                            out.dirs.insert(r.clone());
                        }
                        walk(&p, &r, depth + 1, out);
                    }
                }
                Ok(_) => {
                    let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
                    if matches!(ext.as_str(), "mp4" | "mkv" | "mov" | "webm") {
                        out.files.insert(p);
                    }
                }
                _ => {}
            }
        }
    }
    let mut t = Tree::default();
    walk(root, "", 0, &mut t);
    t
}

/// every real folder on disk under the clips folder, 5 levels deep (also empty ones, like Echo's sidebar)
pub fn walk_dirs(root: &Path) -> BTreeSet<String> {
    tree(root).dirs
}

/// the clips tree (depth 5), Echo's cloud-only files and the new clips (`known` = the library's
/// files, `LibModel::known_paths`). Blocking: run it on a worker.
pub fn disk_scan(root: &Path, known: HashSet<PathBuf>) -> DiskScan {
    scan(root, &known).0
}

/// + the folders' times, None = something is still on its way (a file being written), so the next look reads again
fn scan(root: &Path, known: &HashSet<PathBuf>) -> (DiskScan, Option<Vec<(PathBuf, Option<SystemTime>)>>) {
    if !root.is_dir() {
        return (DiskScan { root_ok: false, dirs: BTreeSet::new(), on_disk: HashSet::new(), conly: vec![], new_clips: vec![] }, None);
    }
    let list = root.join(".thumbs").join("cloud.json");
    let list = (list.clone(), time_of(&list));
    let mut t = tree(root);
    let conly = crate::cloud::cloud_only_files();
    let (mut new_clips, mut settled) = (vec![], true);
    for p in t.files.difference(known) {
        // a new file still being written (a recording / export) shows once it's settled
        let still = time_of(p).and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() >= 3);
        match clip_from(p, root).filter(|_| still) {
            Some(c) => new_clips.push(c),
            None => settled = false,
        }
    }
    t.times.push(list);
    // changed in the last seconds: some drives keep the time in steps of 2 s, a second change in the same step would look like none
    let calm = t.times.iter().all(|x| x.1.is_none_or(|t| t.elapsed().is_ok_and(|d| d >= Duration::from_secs(4))));
    let times = (settled && calm).then_some(t.times);
    (DiskScan { root_ok: true, dirs: t.dirs, on_disk: t.files, conly, new_clips }, times)
}

/// the last full read
struct Seen {
    root: PathBuf,
    at: Instant,
    known: HashSet<PathBuf>,
    files: HashSet<PathBuf>,
    times: Vec<(PathBuf, Option<SystemTime>)>,
}

#[derive(Default)]
pub struct Watch {
    seen: Option<Seen>,
    /// this drive changed without a folder's time saying so
    silent: bool,
}
const FULL: Duration = Duration::from_secs(30);

impl Watch {
    /// None = nothing changed since the last look
    pub fn look(&mut self, root: &Path, known: HashSet<PathBuf>) -> Option<DiskScan> {
        let same = self.seen.as_ref().is_some_and(|s| s.root == root && s.known == known && s.times.iter().all(|(p, t)| time_of(p) == *t));
        if same && !self.silent && self.seen.as_ref().is_some_and(|s| s.at.elapsed() < FULL) {
            return None;
        }
        let (d, times) = scan(root, &known);
        if same && !self.silent && self.seen.as_ref().is_some_and(|s| s.files != d.on_disk) && times.is_some() {
            self.silent = true;
        }
        self.seen = times.map(|times| Seen { root: root.to_path_buf(), at: Instant::now(), known, files: d.on_disk.clone(), times });
        Some(d)
    }
}

static WATCH: Mutex<Watch> = Mutex::new(Watch { seen: None, silent: false });
pub fn look(root: &Path, known: HashSet<PathBuf>) -> Option<DiskScan> {
    WATCH.lock().unwrap_or_else(|e| e.into_inner()).look(root, known)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn old(p: &Path) {
        let t = SystemTime::now() - Duration::from_secs(60);
        std::fs::File::open(p).unwrap().set_modified(t).unwrap();
    }
    fn place(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("echo-diskscan-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("Minecraft/Best")).unwrap();
        std::fs::create_dir_all(d.join(".thumbs")).unwrap();
        d
    }
    /// all folders were last changed a minute ago
    fn calm(d: &Path) {
        for p in ["Minecraft/Best", "Minecraft", ""] {
            old(&d.join(p));
        }
    }

    #[test]
    #[cfg(unix)] // Windows needs another handle to set a folder's time
    fn an_unchanged_folder_is_not_read_again() {
        let d = place("same");
        let clip = d.join("Minecraft/a.mp4");
        std::fs::write(&clip, b"x").unwrap();
        old(&clip);
        calm(&d);
        let mut w = Watch::default();
        let a = w.look(&d, HashSet::new()).unwrap();
        assert_eq!((a.new_clips.len(), a.dirs.len()), (1, 2));
        let known: HashSet<PathBuf> = [clip.clone()].into();
        assert!(w.look(&d, known.clone()).is_some(), "the library took the clip: once more");
        assert!(w.look(&d, known.clone()).is_none(), "nothing happened");
        // a clip two folders down that goes, and one that comes
        std::fs::write(d.join("Minecraft/Best/b.mp4"), b"x").unwrap();
        let b = w.look(&d, known.clone()).unwrap();
        assert!(b.new_clips.is_empty() && b.on_disk.len() == 2, "still being written");
        calm(&d);
        assert!(w.look(&d, known.clone()).is_some(), "until it's settled each look reads");
        old(&d.join("Minecraft/Best/b.mp4"));
        assert_eq!(w.look(&d, known.clone()).unwrap().new_clips.len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    #[cfg(unix)]
    fn a_drive_that_keeps_no_folder_times_is_read_each_time() {
        let d = place("exfat");
        calm(&d);
        let mut w = Watch::default();
        assert!(w.look(&d, HashSet::new()).is_some() && w.look(&d, HashSet::new()).is_none());
        // a clip comes and the folder's time stays what it was
        let was = time_of(&d).unwrap();
        std::fs::write(d.join("c.mp4"), b"x").unwrap();
        old(&d.join("c.mp4"));
        std::fs::File::open(&d).unwrap().set_modified(was).unwrap();
        assert!(w.look(&d, HashSet::new()).is_none(), "not seen yet");
        w.seen.as_mut().unwrap().at = Instant::now() - FULL;
        assert_eq!(w.look(&d, HashSet::new()).unwrap().on_disk.len(), 1);
        assert!(w.silent);
        assert!(w.look(&d, HashSet::new()).is_some() && w.look(&d, HashSet::new()).is_some());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn folders_and_clips_are_found_five_levels_deep() {
        let d = place("deep");
        for p in ["1/2/3/4/5/6", "Screenshots/x", ".hidden/y"] {
            std::fs::create_dir_all(d.join(p)).unwrap();
        }
        for p in ["1/2/3/4/5/in.mp4", "1/2/3/4/5/6/too deep.mp4", "Screenshots/shot.mp4", ".hidden/no.mp4", "top.MKV", "note.txt"] {
            std::fs::write(d.join(p), b"x").unwrap();
        }
        let t = tree(&d);
        let names: BTreeSet<String> = t.files.iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect();
        assert_eq!(names, ["in.mp4", "shot.mp4", "top.MKV"].map(String::from).into());
        assert_eq!(t.dirs, ["1", "1/2", "1/2/3", "1/2/3/4", "1/2/3/4/5", "Minecraft", "Minecraft/Best"].map(String::from).into());
        let _ = std::fs::remove_dir_all(&d);
    }
}
