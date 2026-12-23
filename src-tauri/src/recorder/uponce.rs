//! One upload of a clip at a time. A share link pressed while the clip was being backed up (or Post while its link was made)
//! sent it a second time: the server starts over for the same name and drops the parts that came so far, so both kept
//! failing and starting again (23 Dec 2026). Now the second one waits, and has nothing left to do when the first one sent
//! this very file.

use super::copyonce::{making, Making};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Instant, SystemTime};

/// a file as it is now: a trim that replaced it while the old one went up has other numbers
type Stamp = (u64, Option<SystemTime>);

/// the last clips that went up, with the file that was sent
static SENT: Mutex<Vec<(String, Stamp)>> = Mutex::new(Vec::new());
const KEEP: usize = 32;

fn stamp(p: &Path) -> Stamp {
    std::fs::metadata(p).map_or((0, None), |m| (m.len(), m.modified().ok()))
}

/// this clip's turn; the next one may go when it's dropped
pub(super) struct Turn {
    _one: Making,
    rel: String,
    file: Stamp,
    /// the one I waited for sent this very file
    pub done: bool,
}

/// waits while the clip is going up already (Err when `cancel` says stop meanwhile)
pub(super) fn turn(rel: &str, path: &Path, cancel: &dyn Fn() -> bool) -> Result<Turn, String> {
    let start = Instant::now();
    let one = making(&format!("up|{rel}"), cancel)?;
    let waited = start.elapsed().as_millis() > 100;
    // Cancel while I waited: the first upload took it, or it's still there for me
    if waited && (cancel() || super::upcancel::cancelled_since(rel, start)) {
        return Err("cancelled".into());
    }
    let file = stamp(path);
    let sent = SENT.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(r, f)| r == rel && *f == file);
    Ok(Turn { _one: one, rel: rel.into(), file, done: waited && sent })
}

impl Turn {
    /// it's in the cloud now
    pub fn sent(&self) {
        let mut s = SENT.lock().unwrap_or_else(|e| e.into_inner());
        s.retain(|(r, _)| *r != self.rel);
        s.push((self.rel.clone(), self.file));
        if s.len() > KEEP {
            s.remove(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_second_upload_waits_and_has_nothing_left_to_do() {
        let f = std::env::temp_dir().join(format!("echo_uponce_{}.mp4", std::process::id()));
        std::fs::write(&f, b"clip").unwrap();
        let second = |f: &Path| {
            let f = f.to_path_buf();
            std::thread::spawn(move || turn("CS2/one.mp4", &f, &|| false).unwrap().done)
        };
        let first = turn("CS2/one.mp4", &f, &|| false).unwrap();
        assert!(!first.done);
        let t = second(&f);
        std::thread::sleep(Duration::from_millis(250));
        assert!(!t.is_finished(), "it waits");
        first.sent();
        drop(first);
        assert!(t.join().unwrap(), "the first one sent it");

        // on its own later: sent again, as always (it may be gone from the cloud by then)
        assert!(!turn("CS2/one.mp4", &f, &|| false).unwrap().done);

        // trimmed while the old one went up: the new one still has to go
        let first = turn("CS2/one.mp4", &f, &|| false).unwrap();
        std::fs::write(&f, b"shorter clip").unwrap();
        let t = second(&f);
        std::thread::sleep(Duration::from_millis(250));
        first.sent();
        drop(first);
        assert!(!t.join().unwrap());

        // Cancel while it waits, taken by the first one: the second one stops too
        let first = turn("CS2/three.mp4", &f, &|| false).unwrap();
        let g = f.clone();
        let t = std::thread::spawn(move || turn("CS2/three.mp4", &g, &|| false).is_err());
        std::thread::sleep(Duration::from_millis(250));
        let turns = super::super::upcancel::TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        super::super::cancel_upload_of("CS2/three.mp4");
        assert!(super::super::take_cancel("CS2/three.mp4"));
        drop(turns);
        drop(first);
        assert!(t.join().unwrap());

        // the first one failed; and Cancel ends the wait
        let first = turn("CS2/two.mp4", &f, &|| false).unwrap();
        assert!(turn("CS2/two.mp4", &f, &|| true).is_err());
        drop(first);
        assert!(!turn("CS2/two.mp4", &f, &|| false).unwrap().done);
        let _ = std::fs::remove_file(&f);
    }
}
