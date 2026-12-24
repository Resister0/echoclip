//! Automatic uploads that can't go on (23 Dec 2026). The newest clip goes first, and the round used to end at the first error: a
//! long Record bigger than the space left kept every older clip out of the cloud for good, and nothing said so. Now a clip that
//! can't go up waits for some hours and the others go on. And a cloud that hasn't answered for a day is said in the sidebar:
//! it read "Healthy" there while a login had ended weeks ago.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const AGAIN: Duration = Duration::from_secs(6 * 3600);
const DAY: u64 = 86_400;

struct Held {
    at: Instant,
    /// the space that was left when it didn't fit
    left: Option<u64>,
}

static HELD: Mutex<Option<HashMap<String, Held>>> = Mutex::new(None);
static LOST: AtomicBool = AtomicBool::new(false);
/// clips that failed once while others went up: a short break in the connection looks the same, so only the second time counts
static ONCE: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn hold(rel: &str, left: Option<u64>) {
    HELD.lock().unwrap().get_or_insert_default().insert(rel.to_string(), Held { at: Instant::now(), left });
}

/// This clip couldn't go up a while ago: not again yet, unless there is more room now
pub(super) fn waits(rel: &str, left: Option<u64>) -> bool {
    let mut g = HELD.lock().unwrap();
    let Some(m) = g.as_mut() else { return false };
    let Some(h) = m.get(rel) else { return false };
    let over = h.at.elapsed() > AGAIN || matches!((h.left, left), (Some(a), Some(b)) if b > a);
    if over {
        m.remove(rel);
    }
    !over
}

/// Before each round: a clip that is in the cloud by now, was deleted or renamed, or isn't wanted there doesn't wait any more
pub(super) fn keep(still: impl Fn(&str) -> bool) {
    // asked without a lock: `still` looks at the clips drive, which may be asleep, and the window asks for waiting() every second
    let mut all: Vec<String> = HELD.lock().unwrap().iter().flat_map(|m| m.keys().cloned()).collect();
    all.extend(ONCE.lock().unwrap().iter().cloned());
    let gone: Vec<String> = all.into_iter().filter(|rel| !still(rel)).collect();
    if let Some(m) = HELD.lock().unwrap().as_mut() {
        m.retain(|rel, _| !gone.contains(rel));
    }
    ONCE.lock().unwrap().retain(|rel| !gone.contains(rel));
}

/// No cloud is connected (any more): nothing waits and nothing is lost
pub(super) fn none() {
    keep(|_| false);
    *LISTING.lock().unwrap() = Listing::new();
    LOST.store(false, Ordering::Relaxed);
}

/// How many clips wait like that, for the sidebar
pub fn waiting() -> usize {
    HELD.lock().unwrap().as_ref().map_or(0, |m| m.values().filter(|h| h.at.elapsed() <= AGAIN).count())
}

/// The cloud's list was read (or not). `seen` = when that last worked (0 = not known), `now` in seconds
pub(super) struct Listing {
    fails: u32,
    first: u64,
}

impl Listing {
    pub const fn new() -> Self {
        Listing { fails: 0, first: 0 }
    }
    /// true = the cloud is lost: a day without an answer, and three tries in a row now. One failed try is a PC that just woke up
    pub fn heard(&mut self, ok: bool, seen: u64, now: u64) -> bool {
        if ok {
            *self = Self::new();
            return false;
        }
        if self.fails == 0 {
            self.first = now;
        }
        self.fails += 1;
        let since = if seen > 0 { seen } else { self.first };
        self.fails >= 3 && now.saturating_sub(since) > DAY
    }
}

static LISTING: Mutex<Listing> = Mutex::new(Listing::new());

pub(super) fn listed(ok: bool, seen: u64, now: u64) {
    let lost = LISTING.lock().unwrap().heard(ok, seen, now);
    if lost != LOST.swap(lost, Ordering::Relaxed) {
        super::log_line(if lost { "cloud: no answer for a day, nothing is uploaded - the sidebar says so" } else { "cloud: it answers again" });
    }
}

/// No answer from the cloud for a day
pub fn lost() -> bool {
    LOST.load(Ordering::Relaxed)
}

/// The answer is about this one clip, whatever the others do. The words are ours: shares.rs (no room) and the server's /upload
fn about_the_clip(e: &str) -> bool {
    e.contains("this clip needs") || e.contains("Clips over 5 GB")
}

/// One round of automatic uploads
#[derive(Default)]
pub(super) struct Round {
    /// a clip didn't fit into this much room: only smaller ones are tried after it
    room: Option<u64>,
    /// failed for a reason that may be the connection: the next clip tells
    open: Option<String>,
    /// one went up in this round, so the connection works
    any: bool,
}

impl Round {
    /// Not worth a try: its copy would be made first, and that costs the PC more than it helps
    pub fn too_big(&self, size: u64) -> bool {
        self.room.is_some_and(|r| size > r)
    }

    pub fn sent(&mut self) {
        self.any = true;
        self.blame();
    }

    /// No more clips in this round. The newest goes first, so a broken clip is mostly the last one, with nothing after it
    pub fn end(mut self) {
        if self.any || self.open.as_ref().is_some_and(|rel| ONCE.lock().unwrap().contains(rel)) {
            self.blame();
        }
    }

    fn blame(&mut self) {
        // the one before failed and this one went through: that clip, or the connection broke off for a moment. It's tried again with
        // the next round, and waits when the same happens again
        let Some(rel) = self.open.take() else { return };
        let mut once = ONCE.lock().unwrap();
        if once.contains(&rel) {
            hold(&rel, None);
        } else {
            once.push(rel);
        }
    }

    /// true = go on with the next clip
    pub fn failed(&mut self, rel: &str, e: &str, left: Option<u64>) -> bool {
        if e == "Upload cancelled" {
            self.open = None;
            return false; // stopped by hand: the others wait for the next round, as before
        }
        if about_the_clip(e) {
            // over 5 GB: more room doesn't change that
            let room = left.filter(|_| e.contains("this clip needs"));
            hold(rel, room);
            self.room = room.or(self.room);
            return true;
        }
        if self.open.take().is_some() {
            return false; // two in a row: the connection, the account or the cloud itself
        }
        self.open = Some(rel.to_string());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_that_does_not_fit_lets_the_smaller_ones_go() {
        let mut r = Round::default();
        assert!(r.failed("uh/big.mp4", "Echo Cloud is full - this clip needs 3.0 GB but only 0.6 GB is left.", Some(600)));
        assert!(r.too_big(601) && !r.too_big(600));
        assert!(waits("uh/big.mp4", Some(600)) && waits("uh/big.mp4", Some(500)));
        // room was made: at once again
        assert!(!waits("uh/big.mp4", Some(601)) && !waits("uh/big.mp4", Some(600)));
    }

    #[test]
    fn over_5_gb_holds_only_itself() {
        let mut r = Round::default();
        assert!(r.failed("uh/long.mp4", "Clips over 5 GB can't be uploaded to Echo Cloud yet", Some(9)));
        assert!(!r.too_big(1 << 40) && waits("uh/long.mp4", Some(1 << 40)));
    }

    #[test]
    fn two_in_a_row_are_the_connection_and_nobody_waits() {
        let mut r = Round::default();
        assert!(r.failed("uh/a.mp4", "timed out", None));
        assert!(!r.failed("uh/b.mp4", "timed out", None));
        assert!(!waits("uh/a.mp4", None) && !waits("uh/b.mp4", None));
    }

    #[test]
    fn one_that_fails_between_good_ones_waits() {
        let mut r = Round::default();
        r.sent();
        assert!(r.failed("uh/odd.mp4", "file is broken", None));
        r.sent();
        assert!(!waits("uh/odd.mp4", None), "once can be the connection");
        let mut r = Round::default();
        assert!(r.failed("uh/odd.mp4", "file is broken", None));
        r.sent();
        assert!(waits("uh/odd.mp4", None));
        // the next failure starts from the beginning
        assert!(r.failed("uh/c.mp4", "timed out", None));
    }

    #[test]
    fn a_broken_clip_waits_when_nothing_comes_after_it() {
        let bad = || {
            let mut r = Round::default();
            assert!(r.failed("uh/last.mp4", "file is broken", None));
            r
        };
        bad().end();
        assert!(!waits("uh/last.mp4", None), "alone, the first time: it can be the connection");
        // a new clip went up before it
        let mut r = Round::default();
        r.sent();
        assert!(r.failed("uh/last.mp4", "file is broken", None));
        r.end();
        assert!(!waits("uh/last.mp4", None), "once");
        bad().end();
        assert!(waits("uh/last.mp4", None), "and again, all by itself");
    }

    #[test]
    fn a_clip_that_went_up_by_hand_or_was_deleted_does_not_wait() {
        hold("uh/gone.mp4", None);
        hold("uh/there.mp4", None);
        keep(|rel| rel != "uh/gone.mp4");
        assert!(!waits("uh/gone.mp4", None) && waits("uh/there.mp4", None));
    }

    #[test]
    fn cancelled_ends_the_round() {
        assert!(!Round::default().failed("uh/x.mp4", "Upload cancelled", None));
        assert!(!waits("uh/x.mp4", None));
    }

    #[test]
    fn a_cloud_is_lost_after_a_day_and_three_tries() {
        let now = 10 * DAY;
        // off for two days, then the first tries before the network is up
        let mut l = Listing::new();
        assert!(!l.heard(false, now - 2 * DAY, now) && !l.heard(false, now - 2 * DAY, now + 300));
        assert!(!l.heard(true, now - 2 * DAY, now + 600));
        assert!(!l.heard(false, now + 600, now + 900));
        // an hour without internet
        for i in 0..12 {
            assert!(!l.heard(false, now + 600, now + 900 + i * 300));
        }
        // a login that ended
        let mut l = Listing::new();
        assert!(!l.heard(false, now - 2 * DAY, now) && !l.heard(false, now - 2 * DAY, now + 300) && l.heard(false, now - 2 * DAY, now + 600));
        // never read since this version: from the first failure on
        let mut l = Listing::new();
        assert!((0..280).all(|i| !l.heard(false, 0, now + i * 300)));
        assert!(l.heard(false, 0, now + 2 * DAY));
        assert!(!l.heard(true, 0, now + 2 * DAY));
    }
}
