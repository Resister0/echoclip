//! Windows: a pause of half a second or more between two finished pictures gets a line in the log, at once and then one in ten minutes
//! (hiccups.rs). The minute line only had the longest pause and the slowest step. On a PC with an RX 9060 XT the encoder stood still for
//! 1 to 5 seconds when the player switched out of the full-screen game, on one with an RX 580 the whole PC seemed to (23 Dec 2026), and
//! neither log could show it. So the line says when it was, which step waited, whether the screen capture was made again just before,
//! what Windows says about full screen, what Echo did besides, and how much memory was free. Nothing else happens here.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

const LONG_MS: u64 = 500;
/// a minute and more is a PC that slept (encsteps.rs)
const SLEPT_MS: u64 = 60_000;
/// the capture made again this long before the pause began still belongs to it
const BEFORE_MS: u64 = 3000;

/// when the screen capture was made again (ms on this file's own clock, 0 = never)
static AGAIN: AtomicU64 = AtomicU64::new(0);

fn now() -> u64 {
    static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    T0.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

/// the last pause: its length, and when it ended
static LAST_MS: AtomicU64 = AtomicU64::new(0);
static LAST_END: AtomicU64 = AtomicU64::new(0);

/// How long the picture stood still, when that ended in the last three seconds (the "ui: held" lines, uistall.rs)
pub fn lately() -> Option<u64> {
    recent(LAST_MS.load(Ordering::Relaxed), LAST_END.load(Ordering::Relaxed), now())
}
fn recent(ms: u64, end: u64, now: u64) -> Option<u64> {
    (end > 0 && now.saturating_sub(end) < 3000).then_some(ms)
}

/// The screen capture was lost or went stale and is made again: a full-screen game does that when it comes or goes
pub fn capture_again() {
    AGAIN.store(now(), Ordering::Relaxed);
}

/// After each finished picture; `gap` = microseconds since the one before (framecount.rs)
pub fn look(gap: Option<u64>, log: fn(&str)) {
    let Some(us) = gap else { return };
    let (step, held) = crate::encsteps::held();
    if let Some(ms) = pause(us) {
        LAST_MS.store(ms, Ordering::Relaxed);
        LAST_END.store(now(), Ordering::Relaxed);
        crate::hiccups::note("picture-pause", ms, LONG_MS, log, || {
            let again = AGAIN.load(Ordering::Relaxed);
            let ago = (again > 0).then(|| now().saturating_sub(again)).filter(|a| *a < ms + BEFORE_MS);
            let free = crate::recorder::membuf::ram().map(|r| r.1);
            text(ms, &crate::recorder::clock(), (step, held / 1000), ago, screen(), &crate::recorder::jobs_now(), free)
        });
    }
}

/// milliseconds, when it's a pause worth a line
fn pause(us: u64) -> Option<u64> {
    Some(us / 1000).filter(|ms| (LONG_MS..SLEPT_MS).contains(ms))
}

/// what Windows says the player is doing ("busy (fullscreen app)")
fn screen() -> &'static str {
    #[cfg(windows)]
    {
        crate::notifystate::name(crate::winutil::notify_state())
    }
    #[cfg(not(windows))]
    {
        ""
    }
}

/// `ago` = the capture was made again this many ms before the pause ended
fn text(ms: u64, at: &str, step: (&str, u64), ago: Option<u64>, screen: &str, jobs: &str, free: Option<u64>) -> String {
    let mut t = format!("gpu: the picture stood still for {ms} ms until {at}, longest step {} {} ms", step.0, step.1); // English for everybody
    if let Some(a) = ago {
        t += &format!(", the capture was made again {a} ms before that"); // English for everybody
    }
    if !screen.is_empty() {
        t += &format!(", Windows says {screen}"); // English for everybody
    }
    t += &format!(", Echo besides: {}", if jobs.is_empty() { "nothing" } else { jobs }); // English for everybody
    if let Some(f) = free {
        t += &format!(", {:.1} GB of memory free", f as f64 / 1e9); // English for everybody
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_says_what_was_going_on() {
        assert_eq!(text(5053, "23:41:07", ("waiting for the encoder", 5003), Some(5400), "busy (fullscreen app)", "a save, an upload", Some(5_700_000_000)),
            "gpu: the picture stood still for 5053 ms until 23:41:07, longest step waiting for the encoder 5003 ms, the capture was made again 5400 ms before that, \
            Windows says busy (fullscreen app), Echo besides: a save, an upload, 5.7 GB of memory free");
        assert_eq!(text(700, "23:41:07", ("frame in", 427), None, "", "", None), "gpu: the picture stood still for 700 ms until 23:41:07, longest step frame in 427 ms, Echo besides: nothing");
    }

    #[test]
    fn a_normal_step_and_a_pc_that_slept_say_nothing() {
        assert_eq!((pause(16_667), pause(499_999), pause(1_800_000_000)), (None, None, None));
        assert_eq!(pause(500_000), Some(500));
        assert_eq!((recent(0, 0, 50), recent(1689, 10_000, 10_400), recent(1689, 10_000, 14_000)), (None, Some(1689), None));
    }
}
