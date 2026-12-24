//! Echo Cloud copies (cloudsave.rs small_copy): one copy of a clip is made at a time. A share link made while the
//! sync converted the same clip wrote the same .tmp, and a cut-off or mixed file could go up as complete (15 Dec 2026).

use std::time::Duration;

/// the copies being made now (by name in cloudup/)
static MAKING: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
static MADE: std::sync::Condvar = std::sync::Condvar::new();

/// holds `name` while its copy is made; dropped = the next one may go
pub struct Making(String);
impl Drop for Making {
    fn drop(&mut self) {
        let mut m = MAKING.lock().unwrap_or_else(|e| e.into_inner());
        m.retain(|n| *n != self.0);
        MADE.notify_all();
    }
}

/// waits while another copy of `name` is being made (Err when `cancel` says stop meanwhile), then takes it
pub fn making(name: &str, cancel: &dyn Fn() -> bool) -> Result<Making, String> {
    let mut m = MAKING.lock().unwrap_or_else(|e| e.into_inner());
    while m.iter().any(|n| n == name) {
        if cancel() {
            return Err("cancelled".into());
        }
        m = MADE.wait_timeout(m, Duration::from_millis(500)).unwrap_or_else(|e| e.into_inner()).0;
    }
    m.push(name.to_string());
    Ok(Making(name.to_string()))
}

/// for the log: (a copy is made, a clip goes up) right now; a list somebody holds this very moment counts as nothing
pub fn now() -> (bool, bool) {
    let Ok(m) = MAKING.try_lock() else { return (false, false) };
    let up = |n: &String| n.starts_with("up|"); // uponce.rs
    (m.iter().any(|n| !up(n)), m.iter().any(up))
}

#[cfg(test)]
mod making_tests {
    use super::making;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    #[test]
    fn a_link_waits_for_the_running_copy_of_that_clip() {
        let first = making("CS2~a.mp4", &|| false).unwrap();
        let other = making("CS2~b.mp4", &|| false).unwrap(); // another clip doesn't wait
        drop(other);
        let got = Arc::new(AtomicBool::new(false));
        let g = got.clone();
        let t = std::thread::spawn(move || {
            let _second = making("CS2~a.mp4", &|| false).unwrap();
            g.store(true, Ordering::SeqCst);
        });
        std::thread::sleep(Duration::from_millis(300));
        assert!(!got.load(Ordering::SeqCst), "the second waits while the first makes it");
        drop(first);
        t.join().unwrap();
        assert!(got.load(Ordering::SeqCst));
        // Cancel while waiting stops the wait
        let _held = making("CS2~c.mp4", &|| false).unwrap();
        assert!(making("CS2~c.mp4", &|| true).is_err());
    }
}
