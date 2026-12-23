//! Did the graphics card's encoder go silent in the middle of a recording? The capture asks the encoder what's next (a
//! new frame, or a finished picture) and waits for the answer. A working encoder always owes one: it either has room or
//! has a frame in it. When one and the same question stays open for 30 seconds the driver hangs: ffmpeg goes on with only
//! sound, and Echo saw that no sooner than at the next save, which failed.
//!
//! Who else could meet the check, and why each is safe (STANDARDS K7):
//! - a still screen, a paused or minimised game: the capture feeds the last picture again, so questions come and go;
//! - a graphics card that's full: an RX 9060 XT answered after 5 s at most (22 Dec 2026), 30 s is six times that;
//! - ffmpeg or the disk is slow: the capture waits in the write then, not here (writewatch.rs);
//! - the PC slept: looks are counted, not the clock, and nobody looks while it sleeps;
//! - the backup modes and Linux never ask here; an encoder that gives nothing from the start is left to the start itself.
//!
//! A restart empties the buffer, so it never comes from a guess. An encoder that hangs again and again gets longer and
//! longer pauses between restarts. Server switch: `off:enc_silent`.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

/// Looks in a row (the health check comes every 3 seconds) that have to find the same question open: 30 s.
const LOOKS: u32 = 10;
/// Seconds that have to lie between two restarts for this: the first at once, then more and more.
const PAUSES: [u64; 4] = [0, 120, 600, 1800];
/// So long without one and it counts from the start again.
const FORGET: u64 = 7200;

/// the server switch `off:enc_silent`
pub static OFF: AtomicBool = AtomicBool::new(false);
/// a number for each question; the open one (0 = none)
static NEXT: AtomicU64 = AtomicU64::new(0);
static OPEN: AtomicU64 = AtomicU64::new(0);
static WATCH: Mutex<Watch> = Mutex::new(Watch { open: 0, looks: 0, restarts: 0, last: 0 });

/// Runs one question to the encoder and notes that it's open. `sent` = bytes of picture so far: before the first one
/// the recorder's start does the watching.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn asking<T>(sent: u64, ask: impl FnOnce() -> T) -> T {
    if sent == 0 {
        return ask();
    }
    let id = NEXT.fetch_add(1, Ordering::Relaxed) + 1;
    OPEN.store(id, Ordering::Relaxed);
    let r = ask();
    // an old recorder's question that gets its answer late must not close the new one's
    let _ = OPEN.compare_exchange(id, 0, Ordering::Relaxed, Ordering::Relaxed);
    r
}

/// A new recorder starts: the old one's open question is no reason to restart it.
pub(super) fn reset() {
    OPEN.store(0, Ordering::Relaxed);
}

/// One look, called by the health check. True = the encoder hangs and it's time to start the recorder again.
pub(super) fn hangs() -> bool {
    if OFF.load(Ordering::Relaxed) {
        return false;
    }
    let now = super::now_ms() / 1000;
    WATCH.lock().unwrap_or_else(|e| e.into_inner()).look(OPEN.load(Ordering::Relaxed), now)
}

struct Watch {
    /// the question the last look found open
    open: u64,
    /// looks in a row that found it
    looks: u32,
    /// restarts so far, and when the last one was (unix s)
    restarts: usize,
    last: u64,
}

impl Watch {
    fn look(&mut self, open: u64, now: u64) -> bool {
        if open == 0 || open != self.open {
            self.open = open;
            self.looks = 0;
            return false;
        }
        self.looks += 1;
        if self.looks < LOOKS {
            return false;
        }
        let since = now.saturating_sub(self.last);
        if since > FORGET {
            self.restarts = 0;
        }
        if since < PAUSES[self.restarts.min(PAUSES.len() - 1)] {
            return false;
        }
        self.restarts += 1;
        self.last = now;
        self.open = 0;
        self.looks = 0;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: u64 = 1_797_900_000;
    fn fresh() -> Watch {
        Watch { open: 0, looks: 0, restarts: 0, last: 0 }
    }
    /// looks every 3 s from `from` on; the seconds after which it wanted a restart
    fn run(w: &mut Watch, from: u64, secs: u64, open: impl Fn(u64) -> u64) -> Vec<u64> {
        (0..secs / 3).map(|i| i * 3).filter(|&s| w.look(open(s), from + s)).collect()
    }

    #[test]
    fn the_same_open_question_for_30_seconds_is_a_hang() {
        assert_eq!(run(&mut fresh(), T, 60, |_| 7), vec![30]);
    }

    #[test]
    fn a_working_encoder_never_is() {
        // every look finds another question open, or none: two hours of it
        assert!(run(&mut fresh(), T, 7200, |s| 1 + s * 60).is_empty());
        assert!(run(&mut fresh(), T, 7200, |_| 0).is_empty());
        // a full graphics card: pauses of 5, 12 and 27 seconds, again and again
        for pause in [5, 12, 27] {
            assert!(run(&mut fresh(), T, 7200, |s| 1 + s / pause).is_empty(), "{pause} s");
        }
    }

    #[test]
    fn a_pc_that_slept_is_not_a_hang() {
        let mut w = fresh();
        assert!(run(&mut w, T, 9, |_| 7).is_empty());
        // eight hours later the same question is still open for a moment, then it goes on
        assert!(!w.look(7, T + 28_800));
        assert!(!w.look(8, T + 28_803));
    }

    #[test]
    fn a_driver_that_keeps_hanging_gets_longer_pauses() {
        // it hangs again right after each restart (the question's number changes with every one)
        let mut w = fresh();
        let (mut at, mut id) = (vec![], 1);
        for s in (0..7200).step_by(3) {
            if w.look(id, T + s) {
                at.push(s);
                id += 1;
            }
        }
        assert_eq!(at.len(), 6, "{at:?}");
        let gaps: Vec<u64> = at.windows(2).map(|x| x[1] - x[0]).collect();
        assert!(gaps[0] >= 120 && gaps[1] >= 600 && gaps[2..].iter().all(|g| *g >= 1800), "{gaps:?}");
        // a good while later it's quick again
        assert_eq!(run(&mut w, T + 7200 + FORGET, 60, |_| 99), vec![30]);
    }

    #[test]
    fn a_question_is_open_only_while_it_is_asked() {
        // (one test for the shared numbers, so nothing runs next to it)
        assert_eq!(asking(0, || OPEN.load(Ordering::Relaxed)), 0, "before the first picture the start watches");
        let old = asking(1, || OPEN.load(Ordering::Relaxed));
        assert!(old > 0 && OPEN.load(Ordering::Relaxed) == 0);
        // the old recorder's question comes back after the new one asked: the new one stays open
        asking(1, || {
            reset();
            OPEN.store(old + 100, Ordering::Relaxed);
        });
        assert_eq!(OPEN.load(Ordering::Relaxed), old + 100);
        reset();
        assert_eq!(OPEN.load(Ordering::Relaxed), 0);
    }
}
