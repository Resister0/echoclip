//! Keeps the Windows screen capture's clock between the monitor's refreshes. The capture looks for a new picture at a
//! fixed 60 a second; on a 60 Hz monitor that clock and the refresh drift against each other, and while a look lands
//! right at a refresh one picture is missed and the next look repeats the old one (Dec 2026: an RX 580 and an RTX 4060
//! both got only 42-51 new pictures a second, and a clip had 17 % repeated frames). When a look finds nothing new,
//! the capture waits up to 2 ms for the refresh; if one comes, the look was just early, so the whole clock moves to
//! half a frame after that refresh, where timer jitter can't push it over either side. A game that didn't draw
//! (no picture within 2 ms) moves nothing. Tests run everywhere.

use std::time::Duration;

/// how long a look may wait for a refresh that is about to come
pub const WAIT_MS: u32 = 2;

#[derive(Default)]
pub struct VsyncLock {
    /// added to every look's time from now on
    pub shift: Duration,
    /// the last look found a new picture: the screen is moving, so waiting can pay off
    moving: bool,
    /// looks since the clock last moved: at most once a second, so a fast monitor (where a look often lands near
    /// some refresh) can't slow the looks down
    since: u32,
}

impl VsyncLock {
    /// how long the next look may wait (0 = just look): nothing to wait for on a still screen
    pub fn wait_ms(&self) -> u32 {
        if self.moving { WAIT_MS } else { 0 }
    }

    /// after a look: `new_pic` = it got a new picture, `waited` = how long it waited for it (None = it was there)
    pub fn after(&mut self, new_pic: bool, waited: Option<Duration>, frame: Duration) {
        self.moving = new_pic;
        self.since = self.since.saturating_add(1);
        let once_a_second = (Duration::from_secs(1).as_secs_f64() / frame.as_secs_f64().max(1e-4)) as u32;
        if let (true, Some(w)) = (new_pic, waited) {
            if self.since >= once_a_second || self.shift.is_zero() {
                self.shift += w + frame / 2;
                self.since = 0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 60 fps clock against a monitor at `hz`, with up to `jitter_ms` of timer jitter; the game draws on every
    /// refresh. Returns (pictures missed, repeated looks) over `secs`.
    fn run(hz: f64, jitter_ms: f64, secs: f64, lock: bool) -> (u32, u32) {
        let frame = Duration::from_secs_f64(1.0 / 60.0);
        let refresh = 1.0 / hz;
        let mut l = VsyncLock::default();
        let (mut missed, mut repeats, mut last_k) = (0u32, 0u32, -1i64);
        let mut seed = 7u64;
        let mut rnd = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as f64 / (1u64 << 31) as f64
        };
        let n_max = (secs * 60.0) as u64;
        for n in 0..n_max {
            let t = n as f64 / 60.0 + l.shift.as_secs_f64() + (rnd() - 0.5) * jitter_ms / 1000.0 + 0.0031;
            // the newest refresh at or before the look
            let mut k = (t / refresh).floor() as i64;
            let mut waited = None;
            if k == last_k && lock && l.wait_ms() > 0 {
                let next = (k + 1) as f64 * refresh;
                if next - t <= l.wait_ms() as f64 / 1000.0 {
                    k += 1;
                    waited = Some(Duration::from_secs_f64(next - t));
                }
            }
            let new_pic = k != last_k;
            if !new_pic {
                repeats += 1;
            } else if last_k >= 0 {
                missed += (k - last_k - 1) as u32;
            }
            last_k = k;
            l.after(new_pic, waited, frame);
        }
        (missed, repeats)
    }

    #[test]
    fn without_the_lock_a_60_hz_screen_misses_and_repeats_pictures() {
        // a monitor a touch off 60 Hz, with 1.5 ms of timer jitter: the clock crosses a refresh every so often and
        // jitters back and forth over it
        let (m, r) = run(59.94, 3.0, 120.0, false);
        assert!(m > 20 && r > 20, "missed {m}, repeated {r}");
    }

    #[test]
    fn with_the_lock_hardly_any() {
        for hz in [59.8, 59.94, 60.0] {
            let (m, r) = run(hz, 3.0, 120.0, true);
            assert!(m <= 3 && r <= 3, "{hz} Hz: missed {m}, repeated {r}");
        }
        // a screen a touch faster than the clock crosses from the other side, where nothing repeats to show it: far
        // fewer, not none
        let ((m0, r0), (m, r)) = (run(60.05, 3.0, 120.0, false), run(60.05, 3.0, 120.0, true));
        assert!(m * 5 < m0 && r * 5 < r0, "missed {m} / {m0}, repeated {r} / {r0}");
    }

    #[test]
    fn faster_monitors_are_left_as_they_are() {
        for hz in [75.0, 144.0] {
            assert_eq!(run(hz, 3.0, 60.0, true), run(hz, 3.0, 60.0, false), "{hz} Hz");
        }
    }

    #[test]
    fn a_still_screen_or_a_slow_game_moves_nothing() {
        let mut l = VsyncLock::default();
        assert_eq!(l.wait_ms(), 0);
        l.after(false, None, Duration::from_millis(16));
        assert_eq!((l.wait_ms(), l.shift), (0, Duration::ZERO));
        l.after(true, None, Duration::from_millis(16));
        assert_eq!((l.wait_ms(), l.shift), (2, Duration::ZERO));
        l.after(true, Some(Duration::from_millis(1)), Duration::from_millis(16));
        assert_eq!(l.shift, Duration::from_millis(9));
        // not again within a second
        l.after(true, Some(Duration::from_millis(1)), Duration::from_millis(16));
        assert_eq!(l.shift, Duration::from_millis(9));
    }
}
