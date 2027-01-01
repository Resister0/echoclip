//! A clip of the last moments of a game that closed or crashed (27 Dec 2026). With "only while a game runs" the recorder stops within a few
//! seconds then, and the save key said "no game is running", although all that was recorded is still in the buffer until the next start.
//! For two minutes the key saves from it. The clip ends where the recording did, not at the key.
//!
//! - Only after a pause because the game or its window is gone. Privacy mode, a break and a game that isn't recorded end it at once.
//! - A new start ends it too, also the self-test's: the buffer holds something else then.
//! - What an Echo from before left in the folder doesn't count: this one has to have recorded.
//!
//! Server switch `off:after_game`.

use super::{membuf, Recorder, REC_STARTED_MS};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub static OFF: AtomicBool = AtomicBool::new(false);
/// when the recorder stopped because the game was gone
static ENDED: Mutex<Option<Instant>> = Mutex::new(None);
const FOR: Duration = Duration::from_secs(120);

fn ended() -> MutexGuard<'static, Option<Instant>> {
    ENDED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The pause reason changes from `before` to `now`
fn next(was: Option<Instant>, before: &str, now: &str, at: Instant) -> Option<Instant> {
    let gone = |r: &str| matches!(r, "nogame" | "window");
    match (before, now) {
        ("", n) if gone(n) => Some(at),
        (b, n) if gone(b) && gone(n) => was, // the window first, then the game
        _ => None,
    }
}

pub(super) fn paused(before: &str, now: &str) {
    let mut e = ended();
    *e = next(*e, before, now, Instant::now()).filter(|_| REC_STARTED_MS.load(Ordering::Relaxed) > 0);
}

pub(super) fn started() {
    *ended() = None;
}

impl Recorder {
    /// Nothing records, but the last moments of the game can still be saved
    pub fn saves_after_game(&self) -> bool {
        self.since_game_end().is_some() && membuf::list(&self.buf_dir()).is_ok_and(|v| !v.is_empty())
    }

    /// How long ago the recording ended, while it can still be saved
    pub fn since_game_end(&self) -> Option<Duration> {
        ended().map(|t| t.elapsed()).filter(|d| *d < FOR && !OFF.load(Ordering::Relaxed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_game_that_is_gone_leaves_something_to_save() {
        let (t, later) = (Instant::now(), Instant::now() + Duration::from_secs(5));
        assert_eq!(next(None, "", "nogame", t), Some(t));
        assert_eq!(next(None, "", "window", t), Some(t));
        assert_eq!(next(Some(t), "window", "nogame", later), Some(t), "counted from the end of the recording");
        for (before, now) in [("", "privacy"), ("", "idle"), ("", "game"), ("nogame", "privacy"), ("privacy", "nogame"), ("nogame", "idle"), ("idle", "nogame"), ("nogame", "")] {
            assert_eq!(next(Some(t), before, now, later), None, "{before} -> {now}");
        }
    }
}
