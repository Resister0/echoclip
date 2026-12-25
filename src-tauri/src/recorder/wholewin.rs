//! Only the game's window was asked for and the whole monitor is recorded instead: Windows refused the window (winask.rs), or the card
//! can't hand pictures back and ffmpeg grabs the screen itself, which knows no windows. Echo said that in its log only. The app
//! asks here, says it once and tries the window again (onlywin.rs there).
//! Server switch `off:only_window`: nobody is told and nothing is tried, as before 24 Dec 2026.

use super::*;

pub static OFF: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Whole {
    pub window: isize,
    pub since: Instant,
    /// ffmpeg's own grab: asking for the window again changes nothing
    pub backup: bool,
}

/// Must a start wait for the game's window? The app knows (onlywin.rs there). Asked by every start, after it waited for a running save: a
/// window that was there when the save key was pressed can be gone by then
pub static WAITS: std::sync::OnceLock<fn(&Recorder) -> Option<&'static str>> = std::sync::OnceLock::new();

static NOW: Mutex<Option<Whole>> = Mutex::new(None);

fn put(w: Option<Whole>) {
    *NOW.lock().unwrap_or_else(|e| e.into_inner()) = w;
}

/// a new start
pub(super) fn begin() {
    put(None);
}
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn refused(window: isize) {
    put(Some(Whole { window, since: Instant::now(), backup: false }));
}
/// a later way of recording got the window after all
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn taken() {
    put(None);
}
pub(super) fn backup(cfg: &Settings, window: isize) {
    if cfg.capture == "game" && window != 0 {
        put(Some(Whole { window, since: Instant::now(), backup: true }));
    }
}

/// what is recorded instead of a window right now
pub fn now() -> Option<Whole> {
    NOW.lock().unwrap_or_else(|e| e.into_inner()).filter(|_| !OFF.load(Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_window_that_is_still_missing_is_told_about() {
        let game = Settings { capture: "game".into(), ..Default::default() };
        refused(7);
        assert_eq!(now().map(|w| (w.window, w.backup)), Some((7, false)));
        taken();
        assert_eq!(now(), None, "the next way of recording got it");
        backup(&game, 7);
        assert_eq!(now().map(|w| w.backup), Some(true));
        begin();
        backup(&game, 0);
        backup(&Settings { capture: "screen".into(), ..Default::default() }, 7);
        assert_eq!(now(), None, "nobody asked for a window");
        refused(7);
        OFF.store(true, Ordering::Relaxed);
        assert_eq!(now(), None, "switched off");
        OFF.store(false, Ordering::Relaxed);
        begin();
    }
}
