//! The first picture of a clip that was just loaded: has this way of drawing (mpv's own window, OpenGL, the processor) failed, or is mpv
//! only slow? And the picture a paused clip still has to be asked for. No window code in here, and no question to mpv: it goes by what mpv
//! sent by itself.
//!
//! Up to 2.0.62 a clip without a picture 3 s after loading made Echo give up the way it drew with until the next start. A PC that stood
//! still for 5 s (right after an update, with a slow drive) lost the normal video window that way, though it worked at every other start.
//! The same moment froze Echo's window for 6 s: after 1.5 s it asked mpv whether the clip is paused, and mpv answers nobody while it opens
//! a file (22 and 23 Dec 2026).
//! What counts now is mpv's own word: it plays the file and has no picture = the way doesn't work here, the next one at once. It hasn't
//! begun to play = still opening. That gets 10 s, counted from the start again after a moment in which Echo itself stood still.
//! Those 10 s are no proof either (a drive that wakes up, a full PC): the next way then shows this clip only, and the clip after it gets the
//! usual way again. A clip that streams from the cloud has its own limit (cloud_live.rs downloads it after 15 s), so its time isn't counted.
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// a file that hasn't begun to play by then counts as failed
const PATIENCE: Duration = Duration::from_secs(10);
/// and at the latest then, however often Echo itself stood still meanwhile
const LONGEST: Duration = Duration::from_secs(30);
/// the look comes every 250 ms: a gap over this says that the PC or Echo's window stood still
const LATE: Duration = Duration::from_secs(1);
/// mpv's values come a moment after its "it plays": only this many looks in a row without a picture are proof
const LOOKS: u32 = 3;

/// what mpv sent about the file that was just loaded
#[derive(Clone, Copy, Default)]
struct Seen {
    /// it has begun to play
    played: bool,
    /// the file has a video that mpv decodes
    video: bool,
    /// mpv has something to draw on
    drawing: bool,
    /// it comes from the cloud while it plays
    stream: bool,
}

#[derive(Debug, PartialEq)]
enum Say {
    /// nothing is known yet
    Wait,
    /// settled: a picture, or a file without one
    Fine,
    /// this way of drawing doesn't work here
    Failed(&'static str),
}

#[derive(Default)]
pub struct FirstPic {
    /// when the file was loaded and from when its time counts; None = settled
    since: Option<(Instant, Instant)>,
    /// the last look
    looked: Option<Instant>,
    /// looks in a row in which mpv played and had nothing to draw on
    without: u32,
    /// the redraw a clip loaded paused needs is still to come
    owed: bool,
    /// the last failure was only the time, mpv never said that this way doesn't work
    slow: bool,
    /// the clip that is shown another way because of that
    only: Option<PathBuf>,
}

impl FirstPic {
    /// a file was just loaded
    pub fn loaded(&mut self, now: Instant) {
        *self = FirstPic { since: Some((now, now)), looked: Some(now), only: self.only.take(), ..Default::default() };
    }

    /// `mode` failed for `clip`, which gets the `next` one. The answer is the usual way from now on: `next`, or still `base` when the clip
    /// was only slow, or when what failed was a way only this clip had.
    pub fn usual_after<M: PartialEq>(&mut self, clip: Option<&Path>, mode: M, base: M, next: M) -> M {
        if std::mem::take(&mut self.slow) {
            self.only = clip.map(Path::to_path_buf);
            return base;
        }
        if mode == base { next } else { base }
    }

    /// `coming` is about to be loaded: the usual way to go back to, when the clip before it had another one for itself
    pub fn back_to<M: PartialEq>(&self, mode: M, base: M, coming: Option<&Path>) -> Option<M> {
        (mode != base && coming.is_some_and(|c| self.only.as_deref() != Some(c))).then_some(base)
    }

    /// The player's look every 250 ms. Ok(true) = go on, Ok(false) = mpv still opens the file, Err = the next way of drawing has to try.
    /// `stream`: the clip is only in the cloud. `test`: does this way pretend to fail? After 3 s then (ECHO_FAIL)
    pub fn tick(&mut self, m: &crate::mpv::Mpv, stream: bool, test: impl FnOnce() -> bool) -> Result<bool, &'static str> {
        let Some((loaded, _)) = self.since else { return Ok(true) };
        if loaded.elapsed() > Duration::from_secs(3) && test() {
            self.since = None;
            return Err("ECHO_FAIL test"); // English for everybody
        }
        let seen = Seen {
            played: m.has_played(),
            video: m.sent("video-codec").is_some_and(|v| !v.is_empty()),
            drawing: m.sent("vo-configured").as_deref() == Some("yes"),
            stream,
        };
        match self.look(Instant::now(), seen) {
            Say::Failed(why) => Err(why),
            Say::Wait => Ok(seen.drawing),
            Say::Fine => Ok(true),
        }
    }

    /// one look at `now`
    fn look(&mut self, now: Instant, seen: Seen) -> Say {
        let Some((loaded, mut from)) = self.since else { return Say::Fine };
        // the PC or Echo stood still: neither the time nor what was seen before it counts
        let late = self.looked.replace(now).is_some_and(|t| now.saturating_duration_since(t) > LATE);
        if late {
            from = now;
            self.since = Some((loaded, now));
            self.without = 0;
        }
        let say = if seen.played {
            self.without += 1;
            match (seen.drawing, self.without < LOOKS, seen.video) {
                (true, ..) | (_, false, false) => Say::Fine,
                (_, true, _) => Say::Wait,
                (_, _, true) => Say::Failed("there is no picture"),
            }
        } else if late || ((seen.stream || now.saturating_duration_since(from) < PATIENCE) && now.saturating_duration_since(loaded) < LONGEST) {
            Say::Wait
        } else if seen.video && !seen.drawing && !seen.stream {
            self.slow = true;
            Say::Failed("no picture after 10 s")
        } else {
            Say::Fine
        };
        if say != Say::Wait {
            self.since = None;
        }
        say
    }

    /// The video is shown from this frame on (`shown`): should mpv draw its picture once more? A clip loaded paused may never send one by
    /// itself (Home's stayed black, 13 Nov 2026). Before mpv has a picture there is nothing to draw again, so it waits for that.
    pub fn redraw(&mut self, shown: bool, played: impl FnOnce() -> bool) -> bool {
        self.owed |= shown;
        let now = self.owed && played();
        self.owed &= !now;
        now
    }

    /// that redraw waits for mpv: a page that stands still has to be drawn for it once mpv is ready
    pub fn owed(&self) -> bool {
        self.owed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPENING: Seen = Seen { played: false, video: true, drawing: false, stream: false };
    const GOOD: Seen = Seen { played: true, video: true, drawing: true, stream: false };
    const BLIND: Seen = Seen { played: true, video: true, drawing: false, stream: false };

    /// looks every 250 ms from `from` to `to` (ms after loading); the first answer that isn't "wait", and when it came
    fn run(f: &mut FirstPic, t0: Instant, from: u64, to: u64, seen: Seen) -> Option<(u64, Say)> {
        (from..=to).step_by(250).find_map(|ms| match f.look(t0 + Duration::from_millis(ms), seen) {
            Say::Wait => None,
            s => Some((ms, s)),
        })
    }

    fn new(t0: Instant) -> FirstPic {
        let mut f = FirstPic::default();
        f.loaded(t0);
        f
    }

    #[test]
    fn a_slow_file_is_waited_for() {
        let t0 = Instant::now();
        let mut f = new(t0);
        assert_eq!(run(&mut f, t0, 250, 7000, OPENING), None, "3 s without a picture prove nothing");
        assert_eq!(f.look(t0 + Duration::from_millis(7250), GOOD), Say::Fine);
        assert!(f.since.is_none());
        assert_eq!(f.look(t0 + Duration::from_secs(60), BLIND), Say::Fine, "asked once per file");
    }

    #[test]
    fn a_way_that_fails_is_left_as_soon_as_mpv_says_so() {
        let t0 = Instant::now();
        let mut f = new(t0);
        assert_eq!(run(&mut f, t0, 250, 500, OPENING), None);
        assert!(matches!(run(&mut f, t0, 750, 5000, BLIND), Some((1250, Say::Failed(_)))));
        // its "I draw" comes a look later than its "I play": nothing failed
        let mut f = new(t0);
        assert_eq!(f.look(t0 + Duration::from_millis(250), BLIND), Say::Wait);
        assert_eq!(f.look(t0 + Duration::from_millis(500), GOOD), Say::Fine);
    }

    #[test]
    fn mpv_that_never_answers_costs_ten_seconds() {
        let t0 = Instant::now();
        assert!(matches!(run(&mut new(t0), t0, 250, 60_000, OPENING), Some((10_000, Say::Failed(_)))));
        // nothing known about a video: nothing to blame
        assert_eq!(run(&mut new(t0), t0, 250, 60_000, Seen::default()), Some((10_000, Say::Fine)));
    }

    #[test]
    fn a_way_is_left_for_good_only_when_mpv_said_so() {
        let t0 = Instant::now();
        let (a, b) = (Path::new("/clips/a.mp4"), Path::new("/clips/b.mp4"));
        let mut f = new(t0);
        assert!(run(&mut f, t0, 250, 60_000, OPENING).is_some());
        // the ways are 1, 2, 3
        assert_eq!(f.usual_after(Some(a), 1, 1, 2), 1, "10 s without a word: this clip only");
        assert_eq!((f.back_to(2, 1, Some(a)), f.back_to(2, 1, Some(b)), f.back_to(2, 1, None), f.back_to(1, 1, Some(b))), (None, Some(1), None, None));
        f.loaded(t0);
        assert_eq!(f.back_to(2, 1, Some(a)), None, "loaded again, the next way");
        assert!(run(&mut f, t0, 250, 5000, BLIND).is_some());
        assert_eq!(f.usual_after(Some(a), 2, 1, 3), 1, "that says nothing about the usual one");
        assert_eq!((f.back_to(3, 1, Some(a)), f.back_to(3, 1, Some(b))), (None, Some(1)));
        // mpv said it, or didn't even start (no look at all)
        let mut f = new(t0);
        assert!(run(&mut f, t0, 250, 5000, BLIND).is_some());
        assert_eq!((f.usual_after(Some(a), 1, 1, 2), FirstPic::default().usual_after(Some(b), 1, 1, 2)), (2, 2));
    }

    #[test]
    fn a_stream_has_the_clouds_own_limit() {
        let t0 = Instant::now();
        let slow = Seen { stream: true, ..OPENING };
        assert_eq!(run(&mut new(t0), t0, 250, 16_000, slow), None, "the cloud downloads it after 15 s");
        assert_eq!(run(&mut new(t0), t0, 250, 60_000, slow), Some((30_000, Say::Fine)), "and the way of drawing isn't blamed");
        assert!(matches!(run(&mut new(t0), t0, 250, 5000, Seen { stream: true, ..BLIND }), Some((750, Say::Failed(_)))));
    }

    #[test]
    fn a_file_with_only_sound_is_no_failure() {
        let t0 = Instant::now();
        let sound = Seen { played: true, ..Seen::default() };
        assert_eq!(run(&mut new(t0), t0, 250, 60_000, sound), Some((750, Say::Fine)));
    }

    #[test]
    fn time_in_which_echo_stood_still_doesnt_count() {
        let t0 = Instant::now();
        let mut f = new(t0);
        assert_eq!(run(&mut f, t0, 250, 9000, OPENING), None);
        // the window was held for 5 s: the 10 s begin again
        assert_eq!(f.look(t0 + Duration::from_millis(14_000), OPENING), Say::Wait);
        assert!(matches!(run(&mut f, t0, 14_250, 60_000, OPENING), Some((24_000, Say::Failed(_)))));
        // held again and again: 30 s in all
        let mut f = new(t0);
        let mut at = 0;
        while at < 28_000 {
            at += 4000;
            assert_eq!(f.look(t0 + Duration::from_millis(at), OPENING), Say::Wait);
        }
        assert!(matches!(run(&mut f, t0, at + 250, 60_000, OPENING), Some((30_000, Say::Failed(_)))));
        // and proof from before such a moment is looked at again
        let mut f = new(t0);
        assert_eq!(run(&mut f, t0, 250, 500, BLIND), None);
        assert_eq!(f.look(t0 + Duration::from_millis(5000), BLIND), Say::Wait);
        assert_eq!(f.look(t0 + Duration::from_millis(5250), GOOD), Say::Fine);
    }

    #[test]
    fn a_paused_clip_is_drawn_again_once_mpv_has_a_picture() {
        let mut f = new(Instant::now());
        assert!(!f.redraw(false, || true), "the video isn't shown yet");
        // shown after 1.5 s without a word from mpv: owed, not asked
        assert!(!f.redraw(true, || false));
        assert!(f.owed() && !f.redraw(false, || false));
        assert!(f.redraw(false, || true));
        assert!(!f.owed() && !f.redraw(false, || true), "once");
        // the usual case: the picture is there when the video is shown
        f.loaded(Instant::now());
        assert!(f.redraw(true, || true));
    }
}
