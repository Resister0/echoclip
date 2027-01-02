//! A save that finds nothing in the buffer: which of the reasons it is.
//!
//! An empty buffer said "recording isn't running" every time, also in the second after "Start fresh after each clip" emptied it or
//! while the recorder restarted (a new game, another screen). Those aren't failures, and the error reports couldn't tell them apart
//! from a recorder that died (21 Dec 2026). Still missing until 23 Dec 2026: why the last start failed (a key pressed while a start ran
//! that then failed got the general sentence), a question on the desktop nobody answered yet, and a recorder that runs and writes nothing.
//!
//! These are only words: nothing is started or stopped here, and a save that has something to join never asks.

use super::*;

/// a recorder this young, or a buffer emptied this short ago, may still have nothing: a piece takes about 2 s. In seconds
const YOUNG: u64 = 10;

/// when the buffer was last emptied, unix ms
static WIPED_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(super) fn wiped() {
    WIPED_MS.store(now_ms(), Ordering::Relaxed);
}

/// Seconds it has recorded since the last thing that emptied the buffer or kept it empty: its start, a wipe, and the desktop's question.
/// While that stands open nothing can come, and the seconds after the answer counted as minutes of a recorder that writes nothing.
fn records_for(now: u64, started: u64, wiped: u64, answered: Option<u64>) -> u64 {
    let since = now.saturating_sub(started.max(wiped)) / 1000;
    answered.map_or(since, |a| a.min(since))
}

/// A recorder that runs this long without one piece writes nothing any more. A piece takes about 2 s; the rest is for a slow PC
const NEVER: u64 = 30;

/// The health check goes by the age of the newest piece and saw nothing wrong when there was none at all: such a recorder ran on for
/// good, and every save found an empty buffer (1 Jan 2027).
fn wrote_nothing(pieces: bool, records: u64) -> Option<u64> {
    (!pieces && records >= NEVER).then_some(records)
}

/// in the Flatpak the usual cause is the screen-share dialog, often hidden behind Echo (17 Nov 2026)
const SHARE: &str = "Buffer is empty - recording hasn't started. Look for the \"share your screen\" dialog (it can be behind Echo's window), pick a screen and press Share.";

#[derive(Default)]
struct Now {
    /// the recorder ended by itself: its exit status
    ended: Option<String>,
    /// why the last start failed
    start_error: Option<String>,
    /// the desktop asks which screen, or for a password, and nobody answered yet
    asking: bool,
    /// it records: for how long (`records_for`)
    records: Option<u64>,
    /// a start or stop runs
    busy: bool,
    /// the screen comes from the desktop's share dialog
    portal: bool,
    /// bytes in the pieces that can't be used
    bytes: u64,
}

fn why(n: Now) -> String {
    if let Some(st) = n.ended {
        return format!("Buffer is empty - the recorder stopped ({st}). Check the recorder log.");
    }
    if let Some(e) = n.start_error {
        return e;
    }
    match n.records {
        _ if n.asking && n.portal => SHARE.into(),
        _ if n.asking => "Nothing to save yet - your desktop asks for permission to record the screen. Answer that first.".into(),
        Some(s) if s >= YOUNG => format!("Buffer is empty - the recorder runs but wrote nothing that can be saved ({} KB in {s} s). Restart it: Settings → Help → Restart recorder", n.bytes / 1000),
        None if !n.busy && n.portal => SHARE.into(),
        None if !n.busy => "Buffer is empty - recording isn't running. Check the ffmpeg log.".into(),
        _ => "Nothing to save yet - recording started a moment ago. Try again in a few seconds.".into(),
    }
}

/// What the recorder was doing, for the error report of a save that found nothing. In rough steps: the same fault stays one report
/// a day, and the admin page counts it as one.
fn state(runs: bool, busy: bool, started: Option<u64>, start_error: Option<&str>) -> String {
    let since = match started {
        None => "never started since Echo opened", // English for everybody
        Some(0..=14) => "started under 15 s ago", // English for everybody
        Some(15..=119) => "started under 2 min ago", // English for everybody
        Some(_) => "started longer ago", // English for everybody
    };
    let now = if busy { "a start or stop runs" } else if runs { "it runs" } else { "it's off" }; // English for everybody
    let last = start_error.map(|e| format!(", last start: {e}")).unwrap_or_default(); // English for everybody
    format!("recorder: {now}, {since}{last}")
}

impl Recorder {
    /// `state` as it is now
    pub fn run_state(&self) -> String {
        let at = REC_STARTED_MS.load(Ordering::Relaxed);
        state(self.is_recording(), self.busy(), (at > 0).then(|| now_ms().saturating_sub(at) / 1000), self.start_error().as_deref())
    }

    /// Why the last start failed, None = it didn't. `start()` keeps it before it lets the next save go on, so a save that waited for a
    /// start says the same. An error with this text is reported by whoever started the recorder, not once more by the save.
    pub fn start_error(&self) -> Option<String> {
        self.start_err.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// It runs and there's no piece at all: for how many seconds. None = all is well, or it's too early to say
    pub(super) fn never_wrote(&self) -> Option<u64> {
        let started = REC_STARTED_MS.load(Ordering::Relaxed);
        if started == 0 || self.busy() { return None; }
        let secs = records_for(now_ms(), started, WIPED_MS.load(Ordering::Relaxed), crate::gsrwatch::answered());
        wrote_nothing(self.buffer_age().is_some(), secs).filter(|_| !super::drivewait::holds())
    }

    pub(super) fn keep_start_error(&self, r: &Result<(), String>) {
        *self.start_err.lock().unwrap_or_else(|e| e.into_inner()) = r.as_ref().err().cloned();
    }

    /// The sentence for a save without anything to join; `bytes` = what the pieces hold that it can't use
    pub(super) fn empty_buffer(&self, bytes: u64) -> String {
        let ended = match self.child.lock().unwrap().as_mut().map(|c| c.try_wait()) {
            Some(Ok(Some(st))) => Some(st.to_string()),
            _ => None,
        };
        let (started, wiped) = (REC_STARTED_MS.load(Ordering::Relaxed), WIPED_MS.load(Ordering::Relaxed));
        #[cfg(target_os = "linux")]
        let portal = crate::linuxutil::portal_capture();
        #[cfg(not(target_os = "linux"))]
        let portal = false;
        why(Now {
            ended,
            start_error: self.start_error(),
            asking: crate::gsrwatch::asking(),
            records: self.is_recording().then(|| records_for(now_ms(), started, wiped, crate::gsrwatch::answered())),
            busy: self.busy(),
            portal,
            bytes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_buffer_says_why() {
        let young = "Nothing to save yet - recording started";
        assert!(why(Now { records: Some(0), ..Default::default() }).starts_with(young));
        assert!(why(Now { records: Some(YOUNG - 1), bytes: 40_000, ..Default::default() }).starts_with(young));
        assert!(why(Now { busy: true, ..Default::default() }).starts_with(young), "it starts right now");
        assert!(why(Now { busy: true, portal: true, ..Default::default() }).starts_with(young));
        assert_eq!(why(Now::default()), "Buffer is empty - recording isn't running. Check the ffmpeg log.");
        assert_eq!(why(Now { portal: true, ..Default::default() }), SHARE);
        // it runs and stands still: that one is a fault, and it says so
        let still = why(Now { records: Some(95), bytes: 40_000, ..Default::default() });
        assert!(still.starts_with("Buffer is empty") && still.contains("40 KB in 95 s"), "{still}");
    }

    #[test]
    fn a_recorder_that_died_or_never_started_says_that_first() {
        let died = Now { ended: Some("exit status: 51".into()), busy: true, portal: true, ..Default::default() };
        assert_eq!(why(died), "Buffer is empty - the recorder stopped (exit status: 51). Check the recorder log.");
        let no = "Recorder failed to start: no monitor found";
        for busy in [true, false] {
            assert_eq!(why(Now { start_error: Some(no.into()), busy, portal: true, ..Default::default() }), no);
        }
    }

    #[test]
    fn the_report_says_what_the_recorder_was_doing() {
        assert_eq!(state(false, false, None, None), "recorder: it's off, never started since Echo opened", "the key came before the first start");
        assert_eq!(state(true, false, Some(14), None), "recorder: it runs, started under 15 s ago");
        assert_eq!(state(true, false, Some(16), None), state(true, false, Some(110), None), "one report for the same fault");
        assert_eq!(state(true, true, Some(9000), None), "recorder: a start or stop runs, started longer ago");
        assert_eq!(state(false, false, Some(300), Some("no")), "recorder: it's off, started longer ago, last start: no");
    }

    #[test]
    fn a_recorder_without_one_piece_is_noticed() {
        assert_eq!(wrote_nothing(false, 40), Some(40));
        assert_eq!(wrote_nothing(true, 400), None, "there are pieces: their age says the rest");
        assert_eq!(wrote_nothing(false, NEVER - 1), None, "a slow PC");
        assert_eq!(wrote_nothing(false, records_for(500_000, 380_000, 497_000, None)), None, "emptied a moment ago");
    }

    #[test]
    fn the_seconds_count_from_the_answer() {
        assert_eq!(records_for(500_000, 380_000, 0, None), 120);
        assert_eq!(records_for(500_000, 380_000, 497_000, None), 3, "emptied a moment ago");
        // the question stood open for two minutes, the first piece isn't written yet
        let s = records_for(500_000, 380_000, 0, Some(1));
        assert!(s == 1 && why(Now { records: Some(s), portal: true, ..Default::default() }).starts_with("Nothing to save yet"));
        // answered long ago and still nothing: that's the fault again
        assert!(why(Now { records: Some(records_for(500_000, 380_000, 0, Some(90))), ..Default::default() }).contains("in 90 s"));
        assert_eq!(records_for(500_000, 380_000, 497_000, Some(90)), 3);
    }

    #[test]
    fn an_open_question_comes_before_a_moment_ago() {
        // nobody answers for minutes: "started a moment ago" was untrue all that time
        for records in [Some(1), Some(300)] {
            assert_eq!(why(Now { asking: true, portal: true, records, ..Default::default() }), SHARE);
            assert!(why(Now { asking: true, records, ..Default::default() }).contains("asks for permission"));
        }
    }
}
