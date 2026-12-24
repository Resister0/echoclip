//! Windows: HDR switched on or off while Echo records (in the Windows settings, with Win+Alt+B, or by a game that turns it on for
//! itself). The recorder knew the monitor's state only from its start, so clips came out dark or washed out until it started
//! again. Windows takes the screen capture away at such a change; this says when it's worth asking the monitor again, and
//! hdrswitch.rs does it. Asking needs a new list of the graphics cards (1-3 ms), so it runs beside the capture and not at every
//! lost one: Valorant in exclusive fullscreen loses it on nearly every look. Tests run everywhere.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// the monitor needs a moment for the change
const AFTER: Duration = Duration::from_secs(1);
const GAP: Duration = Duration::from_secs(2);
const GAP_MAX: Duration = Duration::from_secs(60);

pub struct HdrWatch {
    /// what the monitor said last
    hdr: bool,
    next: Option<Instant>,
    asked: Option<Instant>,
    gap: Duration,
    /// 0 = no answer yet, 1 = off, 2 = on
    answer: Arc<AtomicU8>,
}

impl HdrWatch {
    pub fn new(hdr: bool) -> HdrWatch {
        HdrWatch { hdr, next: None, asked: None, gap: GAP, answer: Default::default() }
    }

    /// The capture was made again. Lost again and again = asked less and less often.
    pub fn lost(&mut self, now: Instant) {
        if self.next.is_some() {
            return;
        }
        let rested = self.asked.map(|t| now.saturating_duration_since(t));
        self.gap = match rested {
            Some(r) if r < GAP_MAX => (self.gap * 2).min(GAP_MAX),
            _ => GAP,
        };
        self.next = Some(self.asked.map_or(now + AFTER, |t| (now + AFTER).max(t + self.gap)));
    }

    /// Every look at the screen: `ask` starts the question when it's time. Some(on) = it changed.
    pub fn step(&mut self, now: Instant, ask: impl FnOnce(Arc<AtomicU8>)) -> Option<bool> {
        if self.next.is_some_and(|t| now >= t) {
            (self.next, self.asked) = (None, Some(now));
            ask(self.answer.clone());
        }
        let on = match self.answer.swap(0, Ordering::Relaxed) {
            0 => return None,
            a => a == 2,
        };
        if on == self.hdr {
            return None;
        }
        (self.hdr, self.gap) = (on, GAP);
        Some(on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Duration = Duration::from_secs(1);

    #[test]
    fn hdr_switched_while_it_records_is_seen_once() {
        let (mut w, t) = (HdrWatch::new(false), Instant::now());
        assert_eq!(w.step(t, |_| panic!("nothing was lost")), None);
        w.lost(t);
        assert_eq!(w.step(t + S / 2, |_| panic!("too soon")), None);
        assert_eq!(w.step(t + S, |a| a.store(2, Ordering::Relaxed)), Some(true));
        assert_eq!(w.step(t + 2 * S, |_| panic!("asked already")), None);
        // lost for another reason, the monitor says the same
        w.lost(t + 100 * S);
        assert_eq!(w.step(t + 101 * S, |a| a.store(2, Ordering::Relaxed)), None);
        w.lost(t + 200 * S);
        assert_eq!(w.step(t + 201 * S, |a| a.store(1, Ordering::Relaxed)), Some(false));
    }

    #[test]
    fn a_capture_lost_all_the_time_asks_less_and_less() {
        let (mut w, t, mut asked) = (HdrWatch::new(false), Instant::now(), 0);
        for i in 0..36_000u32 {
            let now = t + S / 60 * i; // ten minutes of a game that loses it at every look
            w.lost(now);
            w.step(now, |a| { asked += 1; a.store(1, Ordering::Relaxed) });
        }
        assert!((8..=16).contains(&asked), "{asked} times in 10 minutes");
    }
}
