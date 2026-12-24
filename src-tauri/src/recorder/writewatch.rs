//! Is ffmpeg still taking the picture? The capture says when a write to ffmpeg's pipe begins and ends; one that never
//! returns means ffmpeg stopped reading the picture while the sound still flows. On a Windows PC (19 Dec 2026) that went
//! on for 47 minutes: one 5 GB piece with only sound, and every save failed with "dimensions not set".
//!
//! Who else meets the check, and why each is safe (STANDARDS K7): a still screen (a paused game, a menu) sends no
//! picture, so no write is waiting; a slow encoder or disk lets a write wait for a moment, not for 15 seconds; the backup
//! modes without a pipe never write here, and neither does Linux.
use super::now_ms;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// A write that has waited this long isn't coming back.
const STUCK_MS: u64 = 15_000;
/// unix ms when the write that is going on began (0 = none)
static STARTED: AtomicU64 = AtomicU64::new(0);

/// ffmpeg opened the picture's pipe in this try
static OPENED: AtomicBool = AtomicBool::new(false);

/// a try begins: nobody opened its pipe yet
pub(super) fn new_try() {
    OPENED.store(false, Ordering::Relaxed);
}
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn opened() {
    OPENED.store(true, Ordering::Relaxed);
}
pub(super) fn was_opened() -> bool {
    OPENED.load(Ordering::Relaxed)
}

/// A try ran 13 s without a first picture: which side stood still. The log couldn't say it (four Windows PCs, error reports of
/// 21-23 December 2026).
pub(super) fn who_stood_still(mode: &str) -> &'static str {
    stood_still(mode == "gpu", was_opened())
}
fn stood_still(own_encoder: bool, opened: bool) -> &'static str {
    match (opened, own_encoder) {
        (false, false) => "ffmpeg never opened the pipe", // English for everybody
        (false, true) => "the encoder wasn't ready or ffmpeg never opened the pipe", // the same thread sets it up first // English for everybody
        (true, true) => "the graphics card's encoder gave nothing", // English for everybody
        (true, false) => "the capture stood still", // English for everybody
    }
}

/// Runs one write to ffmpeg's pipe and notes how long it's been going on.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn in_flight<T>(write: impl FnOnce() -> T) -> T {
    STARTED.store(now_ms(), Ordering::Relaxed);
    let r = write();
    STARTED.store(0, Ordering::Relaxed);
    r
}

/// A new recorder starts: the old one's write is no reason to restart it.
pub(super) fn reset() {
    STARTED.store(0, Ordering::Relaxed);
}

/// Seconds the write has been stuck, None = all fine.
pub(super) fn stuck() -> Option<u64> {
    stuck_for(now_ms(), STARTED.load(Ordering::Relaxed))
}

fn stuck_for(now: u64, started: u64) -> Option<u64> {
    let ms = now.saturating_sub(started);
    (started > 0 && ms > STUCK_MS).then_some(ms / 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_still_screen_is_not_a_stuck_recorder() {
        let t = 1_766_000_000_000u64;
        assert_eq!(stuck_for(t + 60_000, 0), None, "no write is going on");
        assert_eq!(stuck_for(t, t), None);
        assert_eq!(stuck_for(t + 15_000, t), None, "the limit itself is still fine");
        assert_eq!(stuck_for(t - 5_000, t), None, "a clock that jumped back");
    }

    #[test]
    fn thirteen_seconds_without_a_picture_name_the_side_that_stood_still() {
        assert_eq!(stood_still(false, false), "ffmpeg never opened the pipe");
        assert!(stood_still(true, false).contains("wasn't ready"));
        assert_eq!(stood_still(false, true), "the capture stood still");
        assert!(stood_still(true, true).contains("encoder"));
        opened();
        assert_eq!(who_stood_still("cpu-x264"), "the capture stood still");
        new_try();
        assert!(who_stood_still("cpu-x264").contains("never opened"), "the try before doesn't count");
    }

    #[test]
    fn a_write_that_never_returns_is_caught_after_15_s() {
        let t = 1_766_000_000_000u64;
        assert_eq!(stuck_for(t + 15_001, t), Some(15));
        assert_eq!(stuck_for(t + 120_000, t), Some(120));
    }

    #[test]
    fn a_write_that_returns_leaves_nothing_behind() {
        assert_eq!(in_flight(|| 7), 7);
        assert_eq!(STARTED.load(Ordering::Relaxed), 0);
    }
}
