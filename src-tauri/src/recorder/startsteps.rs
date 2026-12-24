//! Which step the recorder's start is in. A start holds the lock a save needs, and it asks other programs. On a Debian PC (22 Dec 2026)
//! one of them never answered: nothing was recorded for half an hour, 17 presses of the save key all waited, and the log's last line was
//! "start:". Now the log names the step after 30 seconds, and a save or a Record pressed meanwhile says that the recorder still starts.
//! Who else meets it: a Windows PC where several ways of recording fail one after the other. There the buffer is empty as well.

use super::*;

/// what a save says while a start hangs. "Nothing to save yet": no fault of the save, so it isn't sent as an error
pub const SAVE: &str = "Nothing to save yet - the recorder is still starting. Try again in a moment.";
/// and a Record
pub const RECORD: &str = "The recorder is still starting. Try again in a moment.";
/// a start this long isn't over in a moment; a normal one takes 1-4 s
const LONG: Duration = Duration::from_secs(10);
const SAY: Duration = Duration::from_secs(30);

struct Step {
    id: u64,
    began: Instant,
    at: String,
}
static NOW: Mutex<Option<Step>> = Mutex::new(None);

/// one start; dropped = it's over
pub(super) struct Running;

pub(super) fn begin() -> Running {
    static IDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = IDS.fetch_add(1, Ordering::Relaxed);
    *NOW.lock().unwrap_or_else(|e| e.into_inner()) = Some(Step { id, began: Instant::now(), at: "the end of the old recorder".into() }); // English for everybody
    // no thread to spare: the start runs without the line
    let _ = std::thread::Builder::new().spawn(move || {
        std::thread::sleep(SAY);
        let at = NOW.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|s| s.id == id).map(|s| s.at.clone());
        if let Some(at) = at {
            log_line(&format!("start: takes over {} s, it's at: {at}", SAY.as_secs()));
        }
    });
    Running
}

impl Drop for Running {
    fn drop(&mut self) {
        *NOW.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// what the start does next, for that line
pub(super) fn at(step: &str) {
    if let Some(s) = NOW.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        s.at = step.into();
    }
}

/// Err with `text` while a start takes unusually long
pub(super) fn not_hanging(text: &str) -> Result<(), String> {
    let runs = NOW.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.began.elapsed());
    if hangs(runs) { Err(text.into()) } else { Ok(()) }
}
fn hangs(runs: Option<Duration>) -> bool {
    runs.is_some_and(|d| d > LONG)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_doesnt_wait_for_a_start_that_hangs() {
        assert!(!hangs(None), "no start runs");
        assert!(!hangs(Some(Duration::from_secs(4))), "a normal start: the save waits for it as before");
        assert!(hangs(Some(Duration::from_secs(11))));
        assert!(SAVE.starts_with("Nothing to save yet"), "errsend.rs leaves those out");
        let r = begin();
        at("the monitors");
        assert_eq!(NOW.lock().unwrap().as_ref().map(|s| s.at.clone()), Some("the monitors".into()));
        assert_eq!(not_hanging(SAVE), Ok(()));
        drop(r);
        assert!(NOW.lock().unwrap().is_none());
    }
}
