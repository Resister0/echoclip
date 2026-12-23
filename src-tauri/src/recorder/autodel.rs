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
    for end in ["jpg", "dur", "strip.jpg", "strip3.jpg", "levels.json"].map(String::from).into_iter().chain(tracks) {
        let _ = fs::remove_file(thumbs.join(format!("{stem}.{end}")));
    }
}

/// what the editor has open: the clip and the other files of the edit
static EDITING: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub fn editing(files: Vec<String>) {
    *EDITING.lock().unwrap_or_else(|e| e.into_inner()) = files;
}
/// The edit needs this file. "Free up space after uploading" took it away under it, and with it the edit (23 Dec 2026).
pub(super) fn is_edited(path: &str) -> bool {
    let one = |p: &str| p.replace('\\', "/");
    EDITING.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|f| one(f) == one(path))
}

impl Recorder {
    /// The favourites for anything that deletes or shrinks by itself. None = the list is there and can't be read: then nothing goes,
    /// a favourite could be among them.
    pub(super) fn favorites_sure(&self) -> Option<Vec<String>> {
        let p = self.favs_path();
        let list = match fs::read_to_string(&p) {
            Ok(s) => serde_json::from_str(&s).ok(),
            Err(e) => (e.kind() == std::io::ErrorKind::NotFound).then(Vec::new),
        };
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
    pub(super) fn keep_off_downloads(&self, path: &str) {
        if let Some(rel) = self.rel_of(path) {
            let _held = super::statelock::hold();
            let mut st = self.cloud_state();
            if st.forget_here(&rel) {
                self.save_cloud_state(&st);
            }
        }
    }
}

#[cfg(test)]
mod delete_tests {
    use super::*;

    /// 23 Dec 2026: a list that is there and can't be read counted as "no favourites", and they went to the Bin
    #[test]
    fn a_damaged_favourites_list_stops_the_automatic_deletes() {
        let root = std::env::temp_dir().join(format!("echo-favs-{}", std::process::id()));
        let rec = Recorder::new(Settings { clips_dir: root.to_string_lossy().into(), ..Default::default() });
        fs::create_dir_all(rec.thumbs_dir()).unwrap();
        assert_eq!(rec.favorites_sure(), Some(vec![]), "none yet");
        rec.set_favorite("Clip 1", true).unwrap();
        assert_eq!(rec.favorites_sure(), Some(vec!["Clip 1".to_string()]));
        fs::write(rec.favs_path(), "").unwrap();
        assert_eq!(rec.favorites_sure(), None);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_clip_open_in_the_editor_is_left_alone() {
        editing(vec!["D:\\Clips\\CS2\\a.mp4".into(), "/c/b.mp4".into()]);
        assert!(is_edited("D:/Clips/CS2/a.mp4") && is_edited("/c/b.mp4") && !is_edited("/c/c.mp4"));
        editing(vec![]);
        assert!(!is_edited("/c/b.mp4"));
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
