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

impl Recorder {
    /// Auto-cleanup: send clips older than `days` to the Recycle Bin (favourites are kept). Returns how many.
    pub fn cleanup_old(&self, days: u32) -> u32 {
        if days == 0 {
            return 0;
        }
        let favs = self.favorites();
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
    use super::came_in;
    use crate::recorder::{CloudFile, CloudState};
    #[test]
    fn an_imported_old_clip_is_not_cleaned_up() {
        let p = std::env::temp_dir().join(format!("echo-came-in-{}.mp4", std::process::id()));
        std::fs::write(&p, b"x").unwrap();
        // what an import does: the source's date from 2024
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_704_067_200);
        std::fs::File::options().write(true).open(&p).unwrap().set_modified(old).unwrap();
        let now = std::time::SystemTime::now().duration_since(std::time::SystemTime::UNIX_EPOCH).unwrap().as_secs();
        assert!(came_in(&p) + 60 >= now, "it came in just now, not in 2024");
        let _ = std::fs::remove_file(&p);
        assert_eq!(came_in(&p), u64::MAX, "a clip that's gone is left alone");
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
