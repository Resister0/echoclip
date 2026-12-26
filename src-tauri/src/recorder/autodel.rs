//! The recorder's automatic deletes (Storage limit, "delete after N days"; Recorder::delete_clip / cleanup_old): how
//! old a clip really is, and keeping a clip they removed from being downloaded from the cloud again.

use super::*;

/// when a clip came to this PC (seconds): the latest of its date, its creation and its last change of details. An
/// import copies the source's old date onto the new file, so "delete clips older than N days" sent 200 imported
/// clips from 2024 to the Trash at its next run (15 Dec 2026); the copy's creation (Windows) / change time (Linux) is
/// the day it came in. A rename makes a clip look newer, which only keeps it longer.
pub fn came_in(p: &Path) -> u64 {
    let Ok(m) = fs::metadata(p) else { return u64::MAX }; // gone or unreadable: not this run's business
    let secs = |t: std::io::Result<SystemTime>| t.ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let mut t = secs(m.modified()).max(secs(m.created()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        t = t.max(m.ctime().max(0) as u64);
    }
    t
}

impl CloudState {
    /// this PC's copy of `rel` is gone: a clip the cloud has goes on keep_remote, so it isn't downloaded again.
    /// true = changed (save it)
    pub(super) fn forget_here(&mut self, rel: &str) -> bool {
        self.files.iter().any(|f| f.rel == rel) && self.keep_remote.insert(rel.to_string())
    }
}

/// What Echo makes again by itself goes with the clip. Its tags, note, bookmarks, captions and own thumbnail stay: Undo and the
/// Trash bring the clip back, and it came back bare (the library's own Delete keeps them too).
pub(super) fn drop_caches(thumbs: &Path, stem: &str) {
    let tracks = (0..6).map(|t| format!("a{t}.m4a"));
    for end in ["jpg", "dur", "strip.jpg", "strip3.jpg", "levels.json", "edsound.json"].map(String::from).into_iter().chain(tracks) {
        let _ = fs::remove_file(thumbs.join(format!("{stem}.{end}")));
    }
}

/// what the editor has open: the clip and the other files of the edit
static EDITING: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub fn editing(files: Vec<String>) {
    *EDITING.lock().unwrap_or_else(|e| e.into_inner()) = files;
}
/// is an edit open right now?
pub fn editor_open() -> bool {
    !EDITING.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
}
/// Clips a new file is about to take the place of ("Replace"), counted: like one that is open in the editor, they mustn't go
static SWAPPED: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub struct Held(String);
pub fn hold_clip(clip: &Path) -> Held {
    let p = clip.to_string_lossy().replace('\\', "/");
    SWAPPED.lock().unwrap_or_else(|e| e.into_inner()).push(p.clone());
    Held(p)
}
impl Drop for Held {
    fn drop(&mut self) {
        let mut l = SWAPPED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(i) = l.iter().position(|x| *x == self.0) {
            l.remove(i);
        }
    }
}
/// The edit needs this file. "Free up space after uploading" took it away under it, and with it the edit (23 Dec 2026).
pub(super) fn is_edited(path: &str) -> bool {
    let one = |p: &str| p.replace('\\', "/");
    [&EDITING, &SWAPPED].iter().any(|l| l.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|f| one(f) == one(path)))
}

/// Which of the waiting clips go now, and which keep waiting (still open in the editor). One that is gone, isn't in the cloud any
/// more or whose setting was switched off is forgotten: the next upload decides again.
fn sort_waiting(list: &std::collections::BTreeSet<String>, on: bool, ready: &dyn Fn(&str) -> bool, edited: &dyn Fn(&str) -> bool) -> (Vec<String>, std::collections::BTreeSet<String>) {
    let (mut now, mut wait) = (vec![], std::collections::BTreeSet::new());
    for rel in list.iter().filter(|r| on && ready(r)) {
        if edited(rel) { wait.insert(rel.clone()); } else { now.push(rel.clone()); }
    }
    (now, wait)
}

/// said when the list of favourites is there and can't be read
pub const NO_FAVS: &str = "Your favourites can't be read right now. Try again in a moment.";
/// favorites.json: nothing yet = empty, None = it's there and can't be read (a sync program holds it, or it's damaged). Written back as
/// empty then, one star later every other favourite was gone and the Storage limit could delete them (K7 check, 23 Dec 2026)
pub fn read_favs(p: &Path) -> Option<Vec<String>> {
    match fs::read_to_string(p) {
        Ok(s) => serde_json::from_str(&s).ok(),
        Err(e) => (e.kind() == std::io::ErrorKind::NotFound).then(Vec::new),
    }
}

/// The list for a click on a star. A damaged one (cut off by a power cut) would refuse every star for ever: it's put aside, and the new one
/// starts with `have` (what Echo still knows) and every name that can be read in the old one. One that is only held right now stays an error.
pub fn favs_to_change(p: &Path, have: Vec<String>) -> Result<Vec<String>, String> {
    if let Some(l) = read_favs(p) {
        return Ok(l);
    }
    let old = match fs::read(p) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(_) => return Err(NO_FAVS.into()),
    };
    let secs = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    fs::rename(p, p.with_file_name(format!("favorites.damaged-{secs}.json"))).map_err(|_| NO_FAVS.to_string())?;
    let mut all = names_in(&old);
    let more: Vec<String> = have.into_iter().filter(|h| !all.contains(h)).collect();
    all.extend(more);
    log_line(&format!("favorites.json was damaged - put aside, {} favourites kept", all.len()));
    Ok(all)
}
/// the whole strings in a piece of a JSON list
fn names_in(s: &str) -> Vec<String> {
    let (mut out, mut at) = (vec![], 0);
    while let Some(i) = s[at..].find('"') {
        let mut one = serde_json::Deserializer::from_str(&s[at + i..]).into_iter::<String>();
        let Some(Ok(name)) = one.next() else { break };
        at += i + one.byte_offset();
        out.push(name);
    }
    out
}

impl Recorder {
    /// "Free up space after uploading": this PC's copy goes, with a later sync when the editor has it open. true = it went
    pub(super) fn free_or_later(&self, rel: &str, path: &str) -> bool {
        if !is_edited(path) {
            let born = super::cloudlimit::born_here(Path::new(path));
            match self.cloud_remove_local(path) {
                Ok(()) => {
                    self.went_by_itself(rel, born);
                    return true;
                }
                Err(_) if !is_edited(path) => return false,
                Err(_) => {} // the editor opened it while the cloud answered: later, like the others
            }
        }
        let _held = super::statelock::hold();
        let mut st = self.cloud_state();
        if st.free_later.insert(rel.to_string()) {
            self.save_cloud_state(&st);
        }
        false
    }
    /// every sync: the ones that were open last time. It stayed on the PC for good (23 Dec 2026). true = one went
    pub(super) fn free_waiting(&self, on: bool, in_cloud: &std::collections::HashSet<String>) -> bool {
        let list = self.cloud_state().free_later;
        if list.is_empty() {
            return false;
        }
        let root = self.clips_dir();
        let at = |rel: &str| root.join(rel).to_string_lossy().to_string();
        let (now, wait) = sort_waiting(&list, on, &|r| in_cloud.contains(r) && root.join(r).exists(), &|r| is_edited(&at(r)));
        // the ones that go stay on the list until they're gone: a file in use or no connection, and the next sync tries again
        let stay: std::collections::BTreeSet<String> = wait.into_iter().chain(now.iter().cloned()).collect();
        if stay != list {
            let _held = super::statelock::hold();
            let mut st = self.cloud_state();
            st.free_later = stay;
            self.save_cloud_state(&st);
        }
        let mut any = false;
        for r in &now {
            let born = super::cloudlimit::born_here(&root.join(r));
            let ok = self.cloud_remove_local(&at(r)).is_ok();
            any |= ok;
            if ok {
                self.went_by_itself(r, born);
            }
            if ok || !root.join(r).exists() {
                let _held = super::statelock::hold();
                let mut st = self.cloud_state();
                st.free_later.remove(r);
                self.save_cloud_state(&st);
            }
        }
        any
    }

    /// The favourites for anything that deletes or shrinks by itself. None = the list is there and can't be read: then nothing goes,
    /// a favourite could be among them.
    pub(super) fn favorites_sure(&self) -> Option<Vec<String>> {
        let p = self.favs_path();
        let list = read_favs(&p);
        if list.is_none() {
            log_line("favorites.json can't be read - no clip is deleted or made smaller by itself");
        }
        list
    }

    /// Auto-cleanup: send clips older than `days` to the Recycle Bin (favourites are kept). Returns how many.
    pub fn cleanup_old(&self, days: u32) -> u32 {
        if days == 0 {
            return 0;
        }
        let Some(favs) = self.favorites_sure() else { return 0 };
        let cutoff = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
            .saturating_sub(days as u64 * 86400);
        let (mut n, mut kept) = (0, None);
        for c in self.list_clips() {
            if c.modified < cutoff && autodel::came_in(Path::new(&c.path)) < cutoff && !favs.contains(&c.name) {
                match self.delete_clip(&c.path) {
                    Ok(()) => n += 1,
                    Err(e) => kept = Some(e), // in use, or the Bin would delete it for good: stays for now
                }
            }
        }
        if n > 0 {
            log_line(&format!("cleanup: {n} clips older than {days} days sent to the Recycle Bin"));
        }
        if let Some(e) = kept {
            log_line(&format!("cleanup: some old clips stay: {e}"));
        }
        n
    }

    /// a clip the cloud also has lost only this PC's copy (Storage limit, "delete after N days"), so "Get clips from my
    /// other PCs" mustn't bring it back - it was downloaded and deleted again in a loop (15 Dec 2026). The library's
    /// Delete does the same (library.rs keep_remote)
    pub(super) fn keep_off_downloads(&self, path: &str, born: bool) {
        if let Some(rel) = self.rel_of(path) {
            let _held = super::statelock::hold();
            let mut st = self.cloud_state();
            if st.forget_here(&rel) {
                st.own.freed(&rel, born);
                self.save_cloud_state(&st);
            }
        }
    }
}

#[cfg(test)]
mod delete_tests {
    use super::*;

    #[test]
    fn a_damaged_list_of_favourites_is_put_aside_with_what_can_be_read() {
        let d = std::env::temp_dir().join(format!("echo-favs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let p = d.join("favorites.json");
        assert_eq!(favs_to_change(&p, vec!["x".into()]), Ok(vec![]), "none yet");
        fs::write(&p, r#"["Clip 1","Say \"hi\" 2","Cut o"#).unwrap();
        assert_eq!(read_favs(&p), None);
        assert_eq!(favs_to_change(&p, vec!["Clip 1".into(), "Clip 9".into()]), Ok(vec!["Clip 1".into(), "Say \"hi\" 2".into(), "Clip 9".into()]));
        assert!(!p.exists() && fs::read_dir(&d).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("favorites.damaged-")));
        fs::write(&p, "").unwrap();
        assert_eq!(favs_to_change(&p, vec!["a".into()]), Ok(vec!["a".into()]), "emptied by a power cut");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_clip_that_was_open_in_the_editor_goes_with_a_later_sync() {
        let list: std::collections::BTreeSet<String> = ["CS2/a.mp4", "b.mp4", "gone.mp4"].map(String::from).into();
        let ready = |r: &str| r != "gone.mp4";
        let (now, wait) = sort_waiting(&list, true, &ready, &|r| r == "b.mp4");
        assert_eq!((now, wait.iter().cloned().collect::<Vec<_>>()), (vec!["CS2/a.mp4".to_string()], vec!["b.mp4".to_string()]));
        assert_eq!(sort_waiting(&list, false, &ready, &|_| false), (vec![], Default::default()), "switched off meanwhile: they stay");
    }

    /// 23 Dec 2026: a list that is there and can't be read counted as "no favourites", and they went to the Bin
    #[test]
    fn a_damaged_favourites_list_stops_the_automatic_deletes() {
        let root = std::env::temp_dir().join(format!("echo-favs-auto-{}", std::process::id()));
        let rec = Recorder::new(Settings { clips_dir: root.to_string_lossy().into(), ..Default::default() });
        fs::create_dir_all(rec.thumbs_dir()).unwrap();
        assert_eq!(rec.favorites_sure(), Some(vec![]), "none yet");
        rec.set_favorite("Clip 1", true).unwrap();
        assert_eq!(rec.favorites_sure(), Some(vec!["Clip 1".to_string()]));
        fs::write(rec.favs_path(), "").unwrap();
        assert_eq!(rec.favorites_sure(), None);
        let was = fs::read(rec.favs_path()).unwrap();
        assert_eq!(rec.set_favorite("Clip 2", true), Err(NO_FAVS.to_string()));
        assert_eq!(fs::read(rec.favs_path()).unwrap(), was, "a star over a list that can't be read leaves it alone");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_clip_open_in_the_editor_is_left_alone() {
        editing(vec!["D:\\Clips\\CS2\\a.mp4".into(), "/c/b.mp4".into()]);
        assert!(is_edited("D:/Clips/CS2/a.mp4") && is_edited("/c/b.mp4") && !is_edited("/c/c.mp4"));
        editing(vec![]);
        assert!(!is_edited("/c/b.mp4") && !editor_open());
    }
    #[test]
    fn a_clip_that_gets_replaced_is_left_alone_until_the_last_one_is_done() {
        let (one, two) = (hold_clip(Path::new("/held/a.mp4")), hold_clip(Path::new("/held/a.mp4")));
        editing(vec![]);
        assert!(is_edited("/held/a.mp4") && !is_edited("/held/b.mp4"));
        drop(one);
        assert!(is_edited("/held/a.mp4"));
        drop(two);
        assert!(!is_edited("/held/a.mp4"));
    }
    #[test]
    fn a_clip_that_comes_back_still_has_its_captions() {
        let dir = std::env::temp_dir().join(format!("echo-caches-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let all = ["Clip 1.jpg", "Clip 1.a5.m4a", "Clip 1.strip3.jpg", "Clip 1.thumbt", "Clip 1.marks.json", "Clip 1.words.json", "Clip 10.jpg", "meta.json"];
        for f in all {
            fs::write(dir.join(f), "x").unwrap();
        }
        drop_caches(&dir, "Clip 1");
        let left: Vec<_> = all.into_iter().filter(|f| dir.join(f).exists()).collect();
        assert_eq!(left, ["Clip 1.thumbt", "Clip 1.marks.json", "Clip 1.words.json", "Clip 10.jpg", "meta.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_imported_old_clip_is_not_cleaned_up() {
        use super::super::shrink::{old_enough, unchanged};
        let p = std::env::temp_dir().join(format!("echo-came-in-{}.mp4", std::process::id()));
        std::fs::write(&p, b"x").unwrap();
        // what an import does: the source's date from 2024
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_704_067_200);
        std::fs::File::options().write(true).open(&p).unwrap().set_modified(old).unwrap();
        let now = std::time::SystemTime::now().duration_since(std::time::SystemTime::UNIX_EPOCH).unwrap().as_secs();
        assert!(came_in(&p) + 60 >= now, "it came in just now, not in 2024");
        assert!(!old_enough(1_704_067_200, &p, now - 86400) && old_enough(1_704_067_200, &p, now + 60), "nor made smaller the day it came");
        // "Make smaller" only replaces the file it read
        let m = std::fs::metadata(&p).unwrap();
        assert!(unchanged(&p, m.len(), m.modified().ok()) && !unchanged(&p, m.len() + 1, m.modified().ok()) && !unchanged(&p, m.len(), Some(std::time::SystemTime::now())));
        let _ = std::fs::remove_file(&p);
        assert_eq!(came_in(&p), u64::MAX, "a clip that's gone is left alone");
        assert!(!unchanged(&p, m.len(), m.modified().ok()), "deleted meanwhile: it doesn't come back");
    }
    // 15 Dec 2026: a clip the Storage limit removed came back from the cloud at the next sync and was removed again
    #[test]
    fn a_clip_removed_by_the_limit_is_not_downloaded_again() {
        let mut st = CloudState { files: vec![CloudFile { rel: "CS2/a.mp4".into(), ..Default::default() }], ..Default::default() };
        assert!(st.forget_here("CS2/a.mp4"));
        assert!(st.keep_remote.contains("CS2/a.mp4"));
        assert!(!st.forget_here("CS2/a.mp4"), "already there: nothing to save");
        assert!(!st.forget_here("CS2/only-here.mp4"), "a clip the cloud doesn't have isn't listed");
        assert!(!st.keep_remote.contains("CS2/only-here.mp4"));
    }
}
