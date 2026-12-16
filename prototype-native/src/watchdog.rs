//! What the watch loop does when the recorder should record but doesn't (16 Dec 2026, bug hunt R8). It played the
//! "Recorder stopped" sound and showed a toast every ~6 s for the whole session when a restart kept failing (NVIDIA after
//! a Linux suspend), with a retry each minute. Now: loud once, then quiet retries every minute, one message after the
//! third, and every 5 minutes after that. Two minutes of recording again makes the next stop loud again.

use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Watchdog {
    /// retries since it last recorded for two minutes
    fails: u32,
    up_since: Option<Instant>,
    said: bool,
}

#[derive(Debug, PartialEq)]
pub enum Act {
    /// too soon after the last restart
    Wait,
    /// start it again; `loud` = the sound + "Restarting it…" toast, `say` = the one "keeps failing" message
    Retry { loud: bool, say: bool },
}

impl Watchdog {
    /// every look of the watch loop: is it recording now?
    pub fn seen(&mut self, recording: bool, now: Instant) {
        if !recording {
            self.up_since = None;
            return;
        }
        let t = *self.up_since.get_or_insert(now);
        if now.duration_since(t) >= Duration::from_secs(120) {
            self.fails = 0;
            self.said = false;
        }
    }

    /// it should record but hasn't for two looks; `since_fix` = time since the last restart of any kind
    pub fn down(&mut self, since_fix: Duration) -> Act {
        let wait = if self.fails < 3 { 60 } else { 300 };
        if since_fix <= Duration::from_secs(wait) {
            return Act::Wait;
        }
        let loud = self.fails == 0;
        let say = self.fails >= 3 && !self.said;
        self.said |= say;
        self.fails += 1;
        Act::Retry { loud, say }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_watchdog_gives_up_loudly_once() {
        let mut w = Watchdog::default();
        let t0 = Instant::now();
        let long = Duration::from_secs(61);
        assert_eq!(w.down(long), Act::Retry { loud: true, say: false }, "the first stop: sound + toast, as before");
        assert_eq!(w.down(Duration::from_secs(6)), Act::Wait, "every 6 s: nothing (it played the sound each time)");
        assert_eq!(w.down(long), Act::Retry { loud: false, say: false });
        assert_eq!(w.down(long), Act::Retry { loud: false, say: false });
        assert_eq!(w.down(long), Act::Wait, "after 3 tries: every 5 minutes");
        let five = Duration::from_secs(301);
        assert_eq!(w.down(five), Act::Retry { loud: false, say: true }, "one message");
        assert_eq!(w.down(five), Act::Retry { loud: false, say: false }, "only once");
        // a start that dies within two minutes doesn't count as working again
        w.seen(true, t0);
        w.seen(true, t0 + Duration::from_secs(30));
        w.seen(false, t0 + Duration::from_secs(33));
        assert_eq!(w.down(five), Act::Retry { loud: false, say: false });
        // two minutes of recording: the next stop is loud again
        w.seen(true, t0);
        w.seen(true, t0 + Duration::from_secs(121));
        assert_eq!(w.down(long), Act::Retry { loud: true, say: false });
    }
}
