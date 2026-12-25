//! Windows: when the capture of one program's sound (its own track) ends by itself, when is it tried again? A Windows older than version
//! 2004 can't record single programs at all, and some programs' capture fails every time. The list of failed ones was filled after they
//! had been taken off it, so each was started again every 2 seconds with two lines in the log, about 3,600 lines an hour for one program
//! (K7 check, 23 Dec 2026). Now the pauses grow: 10 s, a minute, then every ten minutes, and only the first failure is told.
//!
//! A capture that ran for a while and then ended was only interrupted (another output device, Windows' sound service): that one starts
//! again at once, as before. A program that is gone is forgotten; Windows gives its number to another one.

use std::collections::HashMap;
use std::time::{Duration, Instant};

const PAUSES: [u64; 3] = [10, 60, 600];
/// it worked: what ended it now is something new
const WORKED: Duration = Duration::from_secs(60);

struct One {
    began: Instant,
    fails: u32,
}

#[derive(Default)]
pub(super) struct Retry(HashMap<u32, One>);

impl Retry {
    /// start the capture of `pid` now?
    pub(super) fn may(&self, pid: u32, now: Instant) -> bool {
        self.0.get(&pid).is_none_or(|o| match o.fails {
            0 => true,
            n => now.saturating_duration_since(o.began) >= Duration::from_secs(PAUSES[(n as usize - 1).min(PAUSES.len() - 1)]),
        })
    }

    /// It starts. true = worth a line in the log
    pub(super) fn starts(&mut self, pid: u32, now: Instant) -> bool {
        let o = self.0.entry(pid).or_insert(One { began: now, fails: 0 });
        o.began = now;
        o.fails == 0
    }

    /// it ended while it was still wanted
    pub(super) fn ended(&mut self, pid: u32, now: Instant) {
        if let Some(o) = self.0.get_mut(&pid) {
            o.fails = if now.saturating_duration_since(o.began) >= WORKED { 0 } else { o.fails + 1 };
            o.began = now;
        }
    }

    pub(super) fn keep(&mut self, alive: impl Fn(u32) -> bool) {
        self.0.retain(|pid, _| alive(*pid));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_cant_be_recorded_is_asked_less_and_less() {
        let (mut r, t0) = (Retry::default(), Instant::now());
        let at = |s: u64| t0 + Duration::from_secs(s);
        // a look every 2 s for an hour, each capture fails right away
        let (mut tries, mut told) = (vec![], 0);
        for s in (0..3600).step_by(2) {
            if r.may(7, at(s)) {
                told += r.starts(7, at(s)) as u32;
                r.ended(7, at(s));
                tries.push(s);
            }
        }
        assert_eq!(tries[..4], [0, 10, 70, 670]);
        assert_eq!((tries.len(), told), (8, 1));
    }

    #[test]
    fn a_capture_that_worked_is_back_at_once() {
        let (mut r, t0) = (Retry::default(), Instant::now());
        let at = |s: u64| t0 + Duration::from_secs(s);
        assert!(r.starts(7, t0));
        r.ended(7, at(600));
        assert!(r.may(7, at(600)) && r.starts(7, at(600)), "the headset was switched off and on");
        r.ended(7, at(601));
        assert!(!r.may(7, at(603)) && r.may(8, at(603)), "another program isn't held back");
        r.keep(|pid| pid != 7);
        assert!(r.may(7, at(603)), "its number belongs to a new program");
    }
}
