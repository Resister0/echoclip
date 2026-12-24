//! One line in the log about how a Community clip plays: how many pictures the player made and how many the window drew in the first seconds, and
//! what each step took. A player's log (24 Dec 2026) said that the window stood still, but not which step held it. No window here.
use super::play::Made;
use std::cell::Cell;
use std::time::{Duration, Instant};

/// so long a clip is watched
const LONG: Duration = Duration::from_secs(5);
/// so many clips a run get a line
const CLIPS: u32 = 8;

thread_local! {
    static SAID: Cell<u32> = const { Cell::new(0) };
}
/// is there room for one more clip in this run's log?
pub fn another() -> bool {
    SAID.replace(SAID.get().saturating_add(1)) < CLIPS
}

/// how often something was done and what it took
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Took {
    pub n: u32,
    pub sum: Duration,
    pub most: Duration,
}
impl Took {
    pub fn add(&mut self, d: Duration) {
        self.n += 1;
        self.sum += d;
        self.most = self.most.max(d);
    }
    fn said(&self) -> String {
        format!("{:.1} ms, at most {:.0}", self.sum.as_secs_f64() * 1000.0 / self.n.max(1) as f64, self.most.as_secs_f64() * 1000.0) // English for everybody
    }
}

/// the window's side of it
#[derive(Default)]
pub struct Shown {
    /// since when it plays, and how many pictures the player had made by then
    since: Option<(Instant, u32)>,
    sent: Took,
    draw: Took,
    /// from one drawn window to the next
    gap: Took,
    last: Option<Instant>,
}
impl Shown {
    /// a picture went to the graphics card
    pub fn sent(&mut self, d: Duration) {
        if self.since.is_some() {
            self.sent.add(d);
        }
    }
    /// the window was drawn
    pub fn drew(&mut self, from: Instant, now: Instant) {
        if self.since.is_none() {
            return;
        }
        self.draw.add(now - from);
        if let Some(l) = self.last.replace(from) {
            self.gap.add(from - l);
        }
    }
    /// the line, once the clip has played for long enough; a pause starts the count anew
    pub fn line(&mut self, m: &Made, playing: bool, now: Instant) -> Option<String> {
        if !playing || m.draw.n == 0 {
            *self = Shown::default();
            return None;
        }
        let (since, had) = *self.since.get_or_insert((now, m.draw.n));
        let long = now - since;
        if long < LONG {
            return None;
        }
        let a_second = |n: u32| n as f64 / long.as_secs_f64();
        Some(format!(
            "community: a clip of {:.0} FPS at {} x {}, decodes with {} - {:.0} pictures/s made ({}), {:.0}/s shown (to the graphics card {}), window drawn {:.0} times/s ({}), longest pause {} ms", // English for everybody
            m.fps, m.size.0, m.size.1, m.decoder, a_second(m.draw.n - had), m.draw.said(), a_second(self.sent.n), self.sent.said(), a_second(self.draw.n), self.draw.said(), self.gap.most.as_millis()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_gets_one_line_after_five_seconds_of_playing() {
        let (t, ms) = (Instant::now(), Duration::from_millis);
        let mut m = Made { fps: 60.0, size: (1280, 720), decoder: "d3d11va-copy".into(), ..Default::default() };
        let mut s = Shown::default();
        assert_eq!(s.line(&m, true, t), None, "no picture yet");
        m.draw.add(ms(4));
        assert_eq!(s.line(&m, true, t), None);
        for i in 1..=50u64 {
            m.draw.add(ms(4));
            s.sent(ms(2));
            s.drew(t + ms(i * 100), t + ms(i * 100 + 10));
        }
        let l = s.line(&m, true, t + ms(5000)).unwrap();
        assert_eq!(l, "community: a clip of 60 FPS at 1280 x 720, decodes with d3d11va-copy - 10 pictures/s made (4.0 ms, at most 4), 10/s shown (to the graphics card 2.0 ms, at most 2), window drawn 10 times/s (10.0 ms, at most 10), longest pause 100 ms");
    }

    #[test]
    fn a_pause_starts_the_count_anew() {
        let (t, ms) = (Instant::now(), Duration::from_millis);
        let mut m = Made::default();
        m.draw.add(ms(1));
        let mut s = Shown::default();
        assert_eq!(s.line(&m, true, t), None);
        assert_eq!(s.line(&m, false, t + ms(4900)), None);
        assert_eq!(s.line(&m, true, t + ms(5100)), None);
        assert_eq!(s.line(&m, true, t + ms(9000)), None);
        assert!(s.line(&m, true, t + ms(10_200)).is_some());
    }
}
