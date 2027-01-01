//! The last look for a Record before Echo ends for an update (31 Dec 2026).
//!
//! A Record that runs always held an update back. But between that look and the end of Echo the files change places and the new Echo
//! starts, seconds in which a Record could begin and was cut. Now the update closes a door in the same step as its last look: closed,
//! no Record starts any more; while one runs, starts or is being finished, the door can't be closed.

use super::Recorder;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A start or an end that shows no progress for longer hangs (a network drive that is gone, a program that never answers). An update is the way out of
/// that and mustn't wait for it for ever; what the Record has is on the drive, and the next start saves it.
const HANGS: Duration = Duration::from_secs(5 * 60);

struct Door {
    closed: bool,
    n: u64,
    /// Records that start or end right now: number, last sign of progress
    moments: Vec<(u64, Instant)>,
}
static DOOR: Mutex<Door> = Mutex::new(Door::new());

impl Door {
    const fn new() -> Door {
        Door { closed: false, n: 0, moments: Vec::new() }
    }
    fn begin(&mut self, now: Instant) -> u64 {
        self.n += 1;
        self.moments.push((self.n, now));
        self.n
    }
    fn start(&mut self, now: Instant) -> Result<u64, String> {
        if self.closed { Err("Updating…".into()) } else { Ok(self.begin(now)) }
    }
    fn end(&mut self, id: u64) {
        self.moments.retain(|m| m.0 != id);
    }
    fn alive(&mut self, id: u64, now: Instant) {
        self.moments.iter_mut().filter(|m| m.0 == id).for_each(|m| m.1 = now);
    }
    /// `runs` = a Record runs: that is waited for however long it takes
    fn at_work(&self, runs: bool, now: Instant) -> bool {
        runs || self.moments.iter().any(|m| now.saturating_duration_since(m.1) < HANGS)
    }
    fn close(&mut self, at_work: bool) -> bool {
        self.closed = !at_work;
        self.closed
    }
}

fn door() -> std::sync::MutexGuard<'static, Door> {
    DOOR.lock().unwrap_or_else(|e| e.into_inner())
}

/// a Record that starts or ends, from its first line to its last
pub(super) struct Moment(u64);
impl Moment {
    pub(super) fn starts() -> Result<Moment, String> {
        door().start(Instant::now()).map(Moment)
    }
    pub(super) fn ends() -> Moment {
        Moment(door().begin(Instant::now()))
    }
    /// The file grows: hours of recording on a slow drive take longer than `HANGS`
    pub(super) fn alive(&self) {
        door().alive(self.0, Instant::now());
    }
}
impl Drop for Moment {
    fn drop(&mut self) {
        door().end(self.0);
    }
}

/// a Record runs, starts, or is being finished
pub fn at_work(rec: &Recorder) -> bool {
    let d = door();
    d.at_work(rec.session_secs().is_some(), Instant::now())
}

/// Echo ends now: no Record from here on. false = there is one, and the door stays open. `only_running`: an Echo that dies in its first
/// minute again and again doesn't live to see a start or an end through.
pub fn close(rec: &Recorder, only_running: bool) -> bool {
    let mut d = door();
    let runs = rec.session_secs().is_some();
    let busy = if only_running { runs } else { d.at_work(runs, Instant::now()) };
    d.close(busy)
}

/// it didn't end after all
pub fn open() {
    door().closed = false;
}

pub fn closed() -> bool {
    door().closed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_and_the_end_of_echo_never_meet() {
        let (mut d, t) = (Door::new(), Instant::now());
        assert!(!d.at_work(false, t));
        assert!(d.at_work(true, t + HANGS * 100), "one that runs for hours is waited for");
        let start = d.begin(t);
        let busy = d.at_work(false, t + Duration::from_secs(4));
        assert!(!d.close(busy) && !d.closed, "it starts: the update waits, and the start isn't refused");
        d.end(start);
        let (a, b) = (d.begin(t), d.begin(t));
        d.end(a);
        assert!(d.at_work(false, t), "one is over, the other isn't");
        d.end(b);
        let busy = d.at_work(false, t);
        assert!(d.close(busy) && d.closed);
    }

    #[test]
    fn a_start_or_an_end_that_hangs_holds_no_update_for_ever() {
        let (mut d, t) = (Door::new(), Instant::now());
        let id = d.begin(t);
        assert!(d.at_work(false, t + HANGS - Duration::from_secs(1)), "a slow drive takes minutes");
        assert!(!d.at_work(false, t + HANGS));
        d.alive(id, t + HANGS);
        assert!(d.at_work(false, t + HANGS + Duration::from_secs(60)), "it takes long, but the file grows");
        assert!(!d.at_work(false, t + HANGS * 2));
    }

    #[test]
    fn closed_means_no_record_starts() {
        // (a door of its own: the real one would refuse the Records of the tests next to this one)
        let mut d = Door::new();
        assert!(d.close(false));
        assert!(d.start(Instant::now()).is_err());
        d.closed = false;
        assert!(d.start(Instant::now()).is_ok() && d.moments.len() == 1);
    }
}
