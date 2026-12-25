//! Back to the graphics card. Windows Update or the maker's app installs a graphics driver while Echo runs: the driver starts again, the
//! capture ends, and the recorder starts anew while no encoder answers yet. It came down to a slower way, often the processor at 720p,
//! and stayed there for the evening although the card worked again a minute later (K7 check, 23 Dec 2026; a driver that crashes in a game
//! does the same). Now the zero-copy way is tried again 2 minutes after such a start, then 10 and 30 minutes after the next ones, and
//! after that not any more.
//!
//! Proof (STANDARDS K7): that way recorded a picture earlier in this very run. A PC on which it never did isn't asked, whatever the reason
//! was. Each try empties the replay buffer, so the watch loop (rec_core.rs) only asks with no game open, no call and no Record. A card
//! that records again counts as well after half an hour; one that keeps dropping out doesn't get three new tries each time.
//! H.264 in place of an AV1 or HEVC that recorded earlier in this run (plaincodec.rs) is a slower way too, also with the graphics card: the
//! driver came back in the middle of that start, and without a new one H.264 would stay for the evening.
//! Server switch `off:gpu_again`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub static OFF: AtomicBool = AtomicBool::new(false);

const WAITS: [u64; 3] = [2, 10, 30];
const WELL: Duration = Duration::from_secs(30 * 60);

struct State {
    /// the zero-copy way gave a picture in this run
    worked: bool,
    /// H.264 records now in place of a format that recorded earlier in this run
    lost: bool,
    /// it records now, since when
    on: Option<Instant>,
    /// a slower way records, since when
    slower: Option<Instant>,
    tries: usize,
}

static STATE: Mutex<State> = Mutex::new(State { worked: false, lost: false, on: None, slower: None, tries: 0 });

impl State {
    fn started(&mut self, gpu: bool, lost: bool, now: Instant) {
        if self.on.is_some_and(|t| now.saturating_duration_since(t) >= WELL) {
            self.tries = 0;
        }
        if lost && !self.lost {
            self.slower = None; // counted from here, however long a backup had recorded the picked format
        }
        self.lost = lost;
        if gpu && !lost {
            self.worked = true;
            // (a setting that is saved starts the recorder too: it goes on counting)
            self.on = self.on.or(Some(now));
            self.slower = None;
        } else {
            self.on = None;
            self.slower = self.slower.or(Some(now));
        }
    }

    /// another card was picked in Settings: this way is no stand-in
    fn chosen(&mut self) {
        (self.on, self.slower) = (None, None);
    }

    fn ready(&self, now: Instant) -> bool {
        let (Some(since), Some(wait), true) = (self.slower, WAITS.get(self.tries), self.worked || self.lost) else { return false };
        now.saturating_duration_since(since) >= Duration::from_secs(wait * 60)
    }

    fn take(&mut self) {
        self.tries += 1;
        self.slower = None; // counted anew from the start that comes now
    }
}

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// a start went through (ways.rs), with a picture
pub(super) fn started(mode: &str, gpu_first: bool, lost: bool) {
    if gpu_first || lost { state().started(mode == "gpu", lost, Instant::now()) } else { state().chosen() }
}

/// a slower way records, and the graphics card gets another try in a while
#[cfg(test)]
pub(super) fn waits() -> bool {
    let s = state();
    s.slower.is_some() && (s.worked || s.lost)
}

/// True = start the recorder again now, with the graphics card first. `quiet` = it costs nobody anything (asked only when it's time)
pub fn due(quiet: impl Fn() -> bool) -> bool {
    if OFF.load(Ordering::Relaxed) || !state().ready(Instant::now()) || !quiet() {
        return false;
    }
    state().take();
    super::ways::try_gpu();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new() -> State {
        State { worked: false, lost: false, on: None, slower: None, tries: 0 }
    }
    fn due(s: &mut State, now: Instant) -> bool {
        let yes = s.ready(now);
        if yes { s.take(); }
        yes
    }
    fn at(min: u64) -> Instant {
        static T: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        *T.get_or_init(Instant::now) + Duration::from_secs(min * 60)
    }

    #[test]
    fn a_card_that_never_recorded_isnt_asked() {
        let mut s = new();
        s.started(false, false, at(0));
        assert!((0..600).all(|m| !due(&mut s, at(m))));
    }

    #[test]
    fn a_card_that_recorded_gets_three_more_tries() {
        let mut s = new();
        s.started(true, false, at(0));
        assert!((0..60).all(|m| !due(&mut s, at(m))), "it records: nothing to do");
        // another card picked in Settings: that way is slower on purpose
        let mut other = new();
        other.started(true, false, at(0));
        other.started(false, false, at(1));
        other.chosen();
        assert!((0..60).all(|m| !due(&mut other, at(m))));
        // the driver is replaced, the recorder comes back with the processor; every try fails
        s.started(false, false, at(5));
        let mut tried = vec![];
        for m in 5..300 {
            if due(&mut s, at(m)) {
                tried.push(m);
                s.started(false, false, at(m));
            }
        }
        assert_eq!(tried, [7, 17, 47]);
    }

    #[test]
    fn a_card_that_keeps_dropping_out_doesnt_start_over() {
        let mut s = new();
        s.started(true, false, at(0));
        let mut m = 1;
        for wait in WAITS {
            s.started(false, false, at(m));
            assert!(!due(&mut s, at(m + wait - 1)) && due(&mut s, at(m + wait)));
            m += wait;
            s.started(true, false, at(m)); // it works, for a minute
            m += 1;
        }
        s.started(false, false, at(m));
        assert!(!due(&mut s, at(m + 200)));
        // half an hour of recording: the next driver update counts from the start again
        s.started(true, false, at(300));
        s.started(true, false, at(310));
        s.started(false, false, at(331));
        assert!(due(&mut s, at(333)));
    }

    #[test]
    fn h264_in_place_of_a_format_that_recorded_is_a_slower_way() {
        // HEVC records, the driver is replaced, and it is back in time for the same start's H.264
        let mut s = new();
        s.started(true, false, at(0));
        s.started(true, true, at(60));
        assert!(!due(&mut s, at(61)) && due(&mut s, at(62)));
        s.started(true, false, at(62));
        assert!((62..200).all(|m| !due(&mut s, at(m))), "HEVC again: nothing left to do");
        // HEVC only ever recorded with a backup: tried again as well, and done once it's back there
        let mut s = new();
        s.started(false, false, at(0));
        s.started(true, true, at(60));
        assert!(!due(&mut s, at(61)) && due(&mut s, at(62)));
        s.started(false, false, at(62));
        assert!((62..200).all(|m| !due(&mut s, at(m))));
        // a card that never recorded the format: H.264 is its best way
        let mut s = new();
        s.started(true, false, at(0));
        assert!((0..200).all(|m| !due(&mut s, at(m))));
    }
}
