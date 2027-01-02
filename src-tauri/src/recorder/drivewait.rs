//! Windows: the buffer's drive stands still for 15-22 s now and then on some PCs (an RTX 5060 PC, Dec 2026: nine stops in 55 minutes, 2-22 s)
//! and ffmpeg goes on by itself afterwards. Echo's checks took 15 s without a sign of life for a hang and started the recorder again,
//! which empties the buffer: the minutes before the stop were whole on the drive, and the next clip had only the seconds after it. Now
//! picture and sound wait in memory for up to 40 s while there is proof that it's the drive.
//!
//! The proof (STANDARDS K7) comes from drivestop.rs, 20 times a second: a small file I write to the same drive waits as well, for over
//! 0.7 s, while a thread that only sleeps wakes up on time. Who else stands still, and why each is treated as before:
//! - ffmpeg itself hangs, or a virus scan holds only ffmpeg: my file goes through, so the 15 s count;
//! - the PC slept or has no processor time left: the sleeping thread is late too;
//! - the buffer is in memory: nothing is written to a drive and nothing is measured;
//! - the backups and Linux: their pictures don't carry their own times, so after such a wait the picture would lie beside the sound. Only
//!   a new start puts that right (`pictures_have_times`).
//!
//! It costs memory only during such a stop: about 1.3 MB of sound a second, and never more than MOST_BYTES. Server switch `off:drive_wait`.

use super::{log_later, now_ms};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

pub static OFF: AtomicBool = AtomicBool::new(false);

/// so long the recorder waits for one stop, from its first proof on
const MOST_MS: u64 = 40_000;
/// and so long after the drive answers again: ffmpeg has to write and read what waited
const AFTER_MS: u64 = 10_000;
const MOST_BYTES: usize = 128 << 20;

/// unix ms of this stop's first and last proof (0 = none)
static FIRST: AtomicU64 = AtomicU64::new(0);
static LAST: AtomicU64 = AtomicU64::new(0);
static TIMED: AtomicBool = AtomicBool::new(false);

/// a recorder started: does each picture carry the time it was taken?
pub(super) fn pictures_have_times(yes: bool) {
    TIMED.store(yes, Ordering::Relaxed);
}

/// drivestop.rs: the test file has been waiting for `test` ms, the sleeping thread was `late` ms late at worst
pub(super) fn look(test: u64, late: u64) {
    if !super::drivestop::drive_waits(test, late) {
        return;
    }
    let now = now_ms();
    if now.saturating_sub(LAST.swap(now, Ordering::Relaxed)) > AFTER_MS {
        FIRST.store(now, Ordering::Relaxed);
        if holds() {
            log_later("buffer: the drive stands still - picture and sound wait in memory for it, up to 40 s");
        }
    }
}

/// The drive is why nothing goes on right now: no reason to start the recorder again yet
pub(super) fn holds() -> bool {
    TIMED.load(Ordering::Relaxed) && !OFF.load(Ordering::Relaxed)
        && holds_at(now_ms(), FIRST.load(Ordering::Relaxed), LAST.load(Ordering::Relaxed))
}

fn holds_at(now: u64, first: u64, last: u64) -> bool {
    last > 0 && now.saturating_sub(last) < AFTER_MS && now.saturating_sub(first) < MOST_MS
}

/// how many bytes of sound may wait: `usual` holds `secs` seconds
pub(super) fn room(usual: usize, secs: usize) -> usize {
    room_for(holds(), usual, secs)
}

fn room_for(holds: bool, usual: usize, secs: usize) -> usize {
    if holds { (usual / secs.max(1) * (MOST_MS / 1000) as usize).min(MOST_BYTES).max(usual) } else { usual }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: u64 = 1_797_900_000_000;

    #[test]
    fn a_drive_that_stands_still_for_22_s_costs_no_buffer() {
        // proof from 1 s to 22 s after the stop began
        assert!((1..22).all(|s| holds_at(T + s * 1000, T + 1000, T + s * 1000)));
        assert!(holds_at(T + 25_000, T + 1000, T + 22_000), "ffmpeg writes what waited, its newest piece is still old");
        assert!(!holds_at(T + 32_000, T + 1000, T + 22_000), "10 s later it has to be back");
        assert!(!holds_at(T + 41_000, T + 1000, T + 41_000), "a drive that never answers");
    }

    #[test]
    fn without_proof_nothing_waits_longer_than_before() {
        assert!(!holds_at(T, 0, 0), "ffmpeg hangs by itself: no test file ever waited");
        assert!(!holds_at(T + 60_000, T, T + 2000), "a stop a minute ago is no reason now");
        assert_eq!(room_for(false, 14 * 1_344_000, 14), 14 * 1_344_000);
    }

    #[test]
    fn the_sound_that_waits_has_room_for_the_whole_stop_and_a_limit() {
        assert_eq!(room_for(true, 14 * 1_344_000, 14), 40 * 1_344_000);
        assert_eq!(room_for(true, 14 * 20_000_000, 14), 14 * 20_000_000, "never less than usual");
        assert_eq!(room_for(true, 14 * 5_000_000, 14), MOST_BYTES);
    }
}
