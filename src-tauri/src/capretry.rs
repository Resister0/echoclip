//! Windows, the whole-monitor capture: what to do while Windows refuses to make a lost capture again. grab_dup (gpucap.rs) asked the same
//! monitor object for ever. That object is from the start of the recording: a monitor that was away for a moment (switched off, a
//! cable, a KVM switch, a TV that slept) can be a new one afterwards, and the clips held one still picture until Echo restarted.
//!
//! After two seconds of refusals the list of monitors is asked anew (freshout.rs), then less and less often. Only a capture that works on the
//! new object replaces the old one, so a wrong guess changes nothing, and the replay buffer stays (24 Dec 2026, STANDARDS K7). These
//! refusals say nothing about the monitor and don't count: the lock screen or an administrator question, another user's
//! session, four programs capturing at once. A game that loses the capture at every look isn't one either, there the next one works.
//!
//! A recorder that starts behind the lock screen waits for the unlock with its picture (lockstart.rs `waits`). If Windows still
//! refuses on the normal desktop then, it's a PC where this capture never works (two graphics chips): the capture ends and the
//! new start takes Windows' other one, as it would have at once without the lock screen. Tests run everywhere.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Server switch `off:fresh_output`
pub static OFF: AtomicBool = AtomicBool::new(false);

pub const DENIED: i32 = 0x8007_0005_u32 as i32;
const OTHER_SESSION: i32 = 0x887A_0028_u32 as i32;
const TOO_MANY: i32 = 0x887A_0022_u32 as i32;

#[derive(Debug, PartialEq)]
pub enum Act {
    Wait,
    /// ask for the monitors anew; refused for this long
    Look(Duration),
    /// it never captured anything: another way has to
    GiveUp,
}

#[derive(Default)]
pub struct Retry {
    since: Option<Instant>,
    next: Option<Instant>,
    looks: usize,
    /// started behind the lock screen, no capture yet
    waited: bool,
}

impl Retry {
    pub fn new(locked: bool) -> Retry {
        Retry { waited: locked, ..Default::default() }
    }

    pub fn worked(&mut self) {
        *self = Retry::default();
    }

    /// Windows refused with `code`; `locked` = the normal desktop isn't in front
    pub fn failed(&mut self, now: Instant, code: i32, locked: bool) -> Act {
        if locked || code == DENIED || code == OTHER_SESSION {
            (self.since, self.next, self.looks) = (None, None, 0);
            return Act::Wait;
        }
        let long = now.saturating_duration_since(*self.since.get_or_insert(now));
        if self.waited {
            return if long >= Duration::from_secs(3) { Act::GiveUp } else { Act::Wait };
        }
        if OFF.load(Ordering::Relaxed) || code == TOO_MANY || long < Duration::from_secs(2) || self.next.is_some_and(|t| now < t) {
            return Act::Wait;
        }
        self.next = Some(now + Duration::from_secs([5, 10, 20, 30][self.looks.min(3)]));
        self.looks += 1;
        Act::Look(long)
    }

    /// The first look's result goes into the log, not each one's
    pub fn first_look(&self) -> bool {
        self.looks == 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const GONE: i32 = 0x887A_0004_u32 as i32;

    /// asks every 200 ms for `secs`, like the capture. Gives back the seconds at which it wanted to look, or gave up (as 999)
    fn run(r: &mut Retry, t0: Instant, secs: u64, code: i32, locked: bool) -> Vec<u64> {
        (0..secs * 5).filter_map(|i| match r.failed(t0 + Duration::from_millis(i * 200), code, locked) {
            Act::Wait => None,
            Act::Look(d) => Some(d.as_secs()),
            Act::GiveUp => Some(999),
        }).collect()
    }

    #[test]
    fn a_monitor_that_was_away_is_looked_for_less_and_less_often() {
        assert_eq!(run(&mut Retry::default(), Instant::now(), 130, GONE, false), [2, 7, 17, 37, 67, 97, 127]);
    }

    #[test]
    fn what_says_nothing_about_the_monitor_changes_nothing() {
        let t = Instant::now();
        assert!(run(&mut Retry::default(), t, 1, GONE, false).is_empty(), "a game switches the screen mode");
        assert!(run(&mut Retry::default(), t, 600, GONE, true).is_empty(), "the lock screen");
        for code in [DENIED, OTHER_SESSION, TOO_MANY] {
            assert!(run(&mut Retry::default(), t, 600, code, false).is_empty(), "{code:#x}");
        }
        // Valorant in exclusive fullscreen: lost at every look, the next one works
        let mut r = Retry::default();
        for i in 0..6000 {
            assert_eq!(r.failed(t + Duration::from_millis(i * 16), GONE, false), Act::Wait);
            r.worked();
        }
        // an administrator question in between: it's counted from its end
        let mut r = Retry::default();
        assert!(run(&mut r, t, 1, GONE, false).is_empty());
        assert!(run(&mut r, t + Duration::from_secs(1), 60, DENIED, true).is_empty());
        assert_eq!(run(&mut r, t + Duration::from_secs(61), 4, GONE, false), [2]);
    }

    #[test]
    fn behind_the_lock_screen_it_waits_and_afterwards_only_shortly() {
        let t = Instant::now();
        let mut r = Retry::new(true);
        assert!(run(&mut r, t, 3600, DENIED, true).is_empty());
        assert!(run(&mut r, t, 60, DENIED, false).is_empty(), "the screen is only just coming back");
        assert_eq!(run(&mut r, t, 4, GONE, false)[0], 999, "two graphics chips: Windows' other capture has to do it");
        assert_eq!(run(&mut Retry::new(true), t, 4, TOO_MANY, false)[0], 999);
        let mut r = Retry::new(true);
        r.worked();
        assert_eq!(run(&mut r, t, 4, GONE, false), [2], "it captured: from then on it never gives up");
    }
}
