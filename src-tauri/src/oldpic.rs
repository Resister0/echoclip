//! Windows' whole-monitor capture can hand over a picture that is older than the one before it. While a game draws
//! straight to the screen, Windows keeps its own last picture of that window, and a clip had it flash up 30 times in 25
//! seconds: the game's pause menu from the moment the player had tabbed out (Minecraft, Dec 2026). Windows says when each
//! picture was shown, so one from before the last picture taken is left out and the clip keeps the picture it had.
//! The log says how often, and how new the first picture of a capture made again is. Tests run everywhere.

use std::time::{Duration, Instant};

/// only old pictures for this long = the times can't be right: take what comes, a clip must never stand still for this
const TRUST: Duration = Duration::from_millis(500);

/// Windows counts these times in steps of 0.1 microseconds
fn ms(steps: i64) -> f64 {
    steps as f64 / 10_000.0
}

fn worth_a_line(n: u64) -> bool {
    matches!(n, 1 | 10 | 100 | 1000 | 10_000 | 100_000)
}

#[derive(Default)]
pub struct OldPic {
    /// when the newest picture taken so far was shown
    newest: i64,
    /// since when only old ones came
    old_since: Option<Instant>,
    left_out: u64,
    /// the capture was just made again, and how often a first picture came after that
    again: bool,
    firsts: u64,
}

impl OldPic {
    /// the capture was made again: the next picture is its first one
    pub fn made_again(&mut self) {
        self.again = true;
    }

    /// a picture shown at `shown`: true = take it
    pub fn take(&mut self, shown: i64, now: Instant, log: impl Fn(&str)) -> bool {
        let newer = shown - self.newest;
        if std::mem::take(&mut self.again) && self.newest != 0 {
            self.firsts += 1;
            if worth_a_line(self.firsts) {
                log(&format!("gpu: first picture after making the capture again is {:.1} ms newer than the last one ({} times)", ms(newer), self.firsts));
            }
        }
        if newer >= 0 {
            (self.newest, self.old_since) = (shown, None);
            return true;
        }
        if now.duration_since(*self.old_since.get_or_insert(now)) >= TRUST {
            (self.newest, self.old_since) = (shown, None);
            return true;
        }
        self.left_out += 1;
        if worth_a_line(self.left_out) {
            log(&format!("gpu: Windows gave a picture {:.0} ms older than the last one - left out ({} times)", ms(-newer), self.left_out));
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn a_picture_from_before_the_last_one_is_left_out() {
        let (t, lines) = (Instant::now(), RefCell::new(Vec::new()));
        let log = |s: &str| lines.borrow_mut().push(s.to_string());
        let mut o = OldPic::default();
        assert!(o.take(50_000_000, t, log));
        assert!(o.take(50_160_000, t, log));
        o.made_again();
        assert!(!o.take(20_000_000, t, log), "the pause menu from 3 s ago");
        assert!(o.take(50_330_000, t, log), "the game goes on");
        assert!(!o.take(20_000_000, t, log), "and it comes back");
        assert_eq!(*lines.borrow(), ["gpu: first picture after making the capture again is -3016.0 ms newer than the last one (1 times)",
            "gpu: Windows gave a picture 3016 ms older than the last one - left out (1 times)"]);
    }

    #[test]
    fn normal_pictures_are_all_taken() {
        let (t, mut o) = (Instant::now(), OldPic::default());
        // a game, a still desktop with minutes between two pictures, the same picture handed over twice, a capture made again
        for shown in [1, 166_667, 333_334, 333_334, 1_800_000_000, 1_800_166_667] {
            o.made_again();
            assert!(o.take(shown, t, |_| ()), "{shown}");
        }
    }

    #[test]
    fn a_clip_never_stands_still_for_it() {
        let (t, mut o) = (Instant::now(), OldPic::default());
        assert!(o.take(9_000_000_000, t, |_| ()));
        // times that went back for good: half a second later they are taken again
        assert!(!o.take(1_000, t, |_| ()));
        assert!(!o.take(2_000, t + Duration::from_millis(400), |_| ()));
        assert!(o.take(3_000, t + Duration::from_millis(520), |_| ()));
        assert!(o.take(4_000, t + Duration::from_millis(536), |_| ()));
    }
}
