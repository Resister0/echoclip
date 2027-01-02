//! Which clips Echo is working on right now, and where a clip's file is after it was renamed.
//! 26 Dec 2026: the question "Replace original?" takes the focus from the title box, so a name just typed was saved while the question
//! was open. Replace still had the old name then: "Replace failed: No such file or directory".
//! - A job that waits (a question, an upload) keeps a `Place`, never a path, and asks it for the file when it starts.
//! - A job that reads a clip for a while holds it (`Place::hold`): rename, move, delete and Replace wait for it (`cloud::when_free`).
//! - A rename holds it with `moves`: jobs that would read the file wait until it has its new name.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// clip (its path in the clips folder, lower case), and whether its file is getting another name
static WORK: Mutex<Vec<(String, bool)>> = Mutex::new(Vec::new());

fn list() -> MutexGuard<'static, Vec<(String, bool)>> {
    WORK.lock().unwrap_or_else(|e| e.into_inner())
}

/// counted: two jobs can hold the same clip. It's free again when all of them are dropped.
pub struct Work(String, bool);
impl Drop for Work {
    fn drop(&mut self) {
        let mut l = list();
        if let Some(i) = l.iter().position(|x| x.0 == self.0 && x.1 == self.1) {
            l.remove(i);
        }
    }
}
fn hold(rel: &str, moves: bool) -> Work {
    let k = rel.to_lowercase();
    list().push((k.clone(), moves));
    Work(k, moves)
}
/// a job reads the clip's file (or puts a new one in its place)
pub fn reads(rel: &str) -> Work {
    hold(rel, false)
}
/// the clip gets another name
pub fn moves(rel: &str) -> Work {
    hold(rel, true)
}
pub fn busy(rel: &str) -> bool {
    let k = rel.to_lowercase();
    list().iter().any(|x| x.0 == k)
}
pub fn moving(rel: &str) -> bool {
    let k = rel.to_lowercase();
    list().iter().any(|x| x.0 == k && x.1)
}

/// A clip, known by its number in the library: that stays when it's renamed or moved to another folder.
#[derive(Clone)]
pub struct Place {
    idx: Option<usize>,
    path: PathBuf,
}
impl Place {
    pub fn of(path: &Path) -> Place {
        Place { idx: crate::LIB.with(|l| l.borrow().as_ref().and_then(|l| l.index_of_path(path))), path: path.to_path_buf() }
    }
    fn clip(&self) -> Option<std::rc::Rc<crate::library::Clip>> {
        let i = self.idx?;
        crate::LIB.with(|l| l.borrow().as_ref().map(|l| l.clip(i)))
    }
    /// its file now; None = the clip was deleted
    pub fn now(&self) -> Option<PathBuf> {
        match self.clip() {
            Some(c) if c.gone.get() => None,
            Some(c) => Some(c.path.clone()),
            None => Some(self.path.clone()),
        }
    }
    /// its path in the clips folder, as the cloud and `busy` know it
    pub fn rel(&self) -> String {
        match self.clip() {
            Some(c) => crate::cloud::rel_of(&c),
            None => self.path.file_name().unwrap_or_default().to_string_lossy().to_string(),
        }
    }
    pub fn hold(&self) -> Work {
        reads(&self.rel())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_is_busy_until_every_job_is_done() {
        let (a, b) = (reads("Work/One.mp4"), reads("work/one.mp4"));
        assert!(crate::cloud::clip_busy("Work/One.mp4"), "rename, move and delete ask this");
        assert!(!moving("Work/One.mp4"), "two jobs may read it at once");
        drop(a);
        assert!(busy("Work/One.mp4") && !busy("Work/Two.mp4"));
        drop(b);
        assert!(!crate::cloud::clip_busy("Work/One.mp4"));
        let m = moves("Work/One.mp4");
        assert!(moving("work/one.mp4") && busy("Work/One.mp4"));
        drop(m);
        assert!(!busy("Work/One.mp4"));
    }

    /// a name typed right before Replace: the question was open while the file got its new name
    #[test]
    fn a_renamed_clip_is_found_under_its_new_name() {
        let d = std::env::temp_dir().join(format!("echo-place-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join(".thumbs")).unwrap();
        let old = d.join("Echo place test 1.mp4");
        std::fs::write(&old, "clip").unwrap();
        let (tx, _rx) = std::sync::mpsc::channel();
        let c = crate::library::clip_from(&old, &d).expect("a clip");
        let lib = std::rc::Rc::new(crate::library::LibModel::new(vec![c], d.join(".thumbs"), tx));
        crate::LIB.with(|l| *l.borrow_mut() = Some(lib.clone()));

        let asked = Place::of(&old);
        assert_eq!(asked.now().as_deref(), Some(old.as_path()));
        lib.rename_here(0, "Echo place test 2").unwrap();
        let now = asked.now().unwrap();
        assert!(!old.exists() && now.is_file(), "{now:?}");
        assert_eq!((now.clone(), asked.rel().as_str()), (d.join("Echo place test 2.mp4"), "Echo place test 2.mp4"));
        lib.clip(0).gone.set(true);
        assert_eq!(asked.now(), None, "deleted while the job waited");
        crate::LIB.with(|l| *l.borrow_mut() = None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
