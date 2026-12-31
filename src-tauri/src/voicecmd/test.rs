//! Test mode: Settings > Hotkeys > "Test Echo Clip It" (18 Dec 2026): one short listening window that
//! reports what was heard instead of saving a clip. Runs even while the switch is off.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::listen::Listen;
use super::*;

/// Settings > Hotkeys > "Test Echo Clip It" (18 Dec 2026): one short listening window that reports what was
/// heard instead of saving a clip. Runs even while the switch is off.
pub(super) struct Test {
    pub(super) deadline: Instant,
    pub(super) heard: bool,
    pub(super) done: Option<Result<String, String>>,
}
pub(super) static TEST: Mutex<Option<Test>> = Mutex::new(None);
pub(super) static TESTING: AtomicBool = AtomicBool::new(false);
/// incremented at each test start: utterances carry their test's generation so an earlier answer can't count
pub(super) static GEN: AtomicU32 = AtomicU32::new(0);

/// Start test ... Stop: several listening windows after each other. Between two of them the mic stays open and no clip is saved.
pub(super) static SESSION: AtomicBool = AtomicBool::new(false);
/// how loud the mic is right now, for the bars next to the test (f32 bits, 0..1)
static LEVEL: AtomicU32 = AtomicU32::new(0);

pub fn test_session(on: bool) {
    SESSION.store(on, Ordering::SeqCst);
    LEVEL.store(0, Ordering::Relaxed);
    if !on {
        test_cancel();
    }
}

/// one 20 ms frame's loudness: -60 dB is an empty row of bars, -12 dB a full one (speech into a headset is about -35 to -15).
/// Up at once, down over about half a second, so a word can be seen.
pub(super) fn note_level(db: f32) {
    if SESSION.load(Ordering::Relaxed) {
        let was = f32::from_bits(LEVEL.load(Ordering::Relaxed));
        LEVEL.store(((db + 60.0) / 48.0).clamp(0.0, 1.0).max(was - 0.04).to_bits(), Ordering::Relaxed);
    }
}

pub fn level() -> f32 {
    f32::from_bits(LEVEL.load(Ordering::Relaxed))
}

/// the test's listening time ran out before anything was said
pub(super) fn test_tick() {
    if !TESTING.load(Ordering::Relaxed) {
        return;
    }
    let mut g = TEST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = g.as_mut() {
        if t.done.is_none() && !t.heard && Instant::now() >= t.deadline {
            t.done = Some(Ok(String::new()));
            TESTING.store(false, Ordering::Relaxed);
        }
    }
}

/// the next utterance goes to the running test (Some(generation)) - once one is on its way, later ones are dropped
pub(super) fn test_claim_gen() -> Option<u32> {
    let mut g = TEST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = g.as_mut() {
        if t.done.is_none() && !t.heard {
            t.heard = true;
            return Some(GEN.load(Ordering::SeqCst));
        }
    }
    None
}

#[cfg(test)]
pub(super) fn test_claim() -> bool {
    test_claim_gen().is_some()
}

/// whisper's answer for that test generation; true = the test took it (never saves a clip)
pub(super) fn test_report_from(gen: u32, res: Result<&str, &str>) -> bool {
    if !TESTING.load(Ordering::SeqCst) || gen != GEN.load(Ordering::SeqCst) {
        return false;
    }
    let mut g = TEST.lock().unwrap_or_else(|e| e.into_inner());
    if !TESTING.load(Ordering::SeqCst) || gen != GEN.load(Ordering::SeqCst) {
        return false;
    }
    let Some(t) = g.as_mut() else { return false };
    if t.done.is_some() {
        return false;
    }
    t.done = Some(res.map(str::to_string).map_err(str::to_string));
    TESTING.store(false, Ordering::SeqCst);
    true
}

#[cfg(test)]
pub(super) fn test_report(res: Result<&str, &str>) -> bool {
    test_report_from(GEN.load(Ordering::SeqCst), res)
}

/// Settings > Test Echo Clip It: listen up to `seconds` for one utterance even while the switch is off; whisper's
/// text goes to `test_take` instead of saving a clip. `mic_name` is the microphone chosen in Settings ("" = default).
/// false = the speech model isn't downloaded yet.
pub fn test_start(seconds: u32, mic_name: &str) -> bool {
    if !crate::recorder::voice_ready(&lang_now()) {
        return false;
    }
    ensure_started();
    *MIC_NAME.lock().unwrap_or_else(|e| e.into_inner()) = mic_name.to_string();
    let mut listen = LISTEN.lock().unwrap_or_else(|e| e.into_inner());
    GEN.fetch_add(1, Ordering::SeqCst);
    clear_listen_state(&mut listen);
    let mut g = TEST.lock().unwrap_or_else(|e| e.into_inner());
    *g = Some(Test { deadline: Instant::now() + Duration::from_secs(seconds.max(1) as u64), heard: false, done: None });
    TESTING.store(true, Ordering::SeqCst);
    drop(g);
    drop(listen);
    wake_loops();
    true
}

/// the test's outcome once there is one: Ok(text) ("" = nothing heard in time) or Err(why); None = still listening
pub fn test_take() -> Option<Result<String, String>> {
    let mut g = TEST.lock().unwrap_or_else(|e| e.into_inner());
    let res = g.as_ref().and_then(|t| t.done.clone());
    if res.is_some() {
        *g = None;
        TESTING.store(false, Ordering::SeqCst);
    }
    res
}

/// stop a test that is still listening (the UI stopped waiting)
pub fn test_cancel() {
    TESTING.store(false, Ordering::SeqCst);
    *TEST.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_shows_how_loud_the_mic_is_only_while_it_runs() {
        let _one = crate::voicecmd::ONE_TEST.lock().unwrap_or_else(|e| e.into_inner());
        note_level(-10.0);
        assert_eq!(level(), 0.0, "no test, no level");
        test_session(true);
        assert!(active(), "the mic stays open between two tries");
        note_level(-10.0);
        assert_eq!(level(), 1.0);
        note_level(-120.0);
        assert!(level() > 0.9 && level() < 1.0, "falls slowly");
        test_session(false);
        assert!(level() == 0.0 && !TESTING.load(Ordering::SeqCst));
    }

    #[test]
    fn test_mode_hears_one_utterance_and_reports_it() {
        let _one = crate::voicecmd::ONE_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let arm = |heard: bool, secs: i64| {
            *TEST.lock().unwrap_or_else(|e| e.into_inner()) =
                Some(Test { deadline: Instant::now() + Duration::from_secs(secs.unsigned_abs()), heard, done: None });
            TESTING.store(true, Ordering::SeqCst);
        };
        // nothing said before the deadline: ends with an empty transcript
        arm(false, 5);
        test_tick();
        assert!(TESTING.load(Ordering::SeqCst), "still listening before the deadline");
        assert!(test_take().is_none());
        {
            let mut g = TEST.lock().unwrap();
            g.as_mut().unwrap().deadline = Instant::now() - Duration::from_millis(1);
        }
        test_tick();
        assert!(!TESTING.load(Ordering::SeqCst));
        assert_eq!(test_take(), Some(Ok(String::new())));
        assert!(test_take().is_none());

        // the first utterance is the test's; once it's on its way to whisper the deadline doesn't cut it off
        arm(false, 5);
        assert!(test_claim());
        assert!(!test_claim(), "a second utterance during the test is dropped");
        assert!(TESTING.load(Ordering::SeqCst));
        {
            let mut g = TEST.lock().unwrap();
            g.as_mut().unwrap().deadline = Instant::now() - Duration::from_millis(1);
        }
        test_tick();
        assert!(TESTING.load(Ordering::SeqCst), "waiting for whisper's answer");
        let gen = GEN.load(Ordering::SeqCst);
        assert!(!test_report_from(gen.wrapping_sub(1), Ok("from an older test")));
        assert!(TESTING.load(Ordering::SeqCst), "a stale answer doesn't end the test");
        assert!(test_report(Ok("Okay Echo, clip it.")));
        assert!(!test_report(Ok("echo clip that")), "only the first answer belongs to the test");
        let got = test_take().unwrap().unwrap();
        assert_eq!(got, "Okay Echo, clip it.");
        assert!(is_clip_command(&got, "en"));
        assert!(!TESTING.load(Ordering::SeqCst));
        assert!(test_take().is_none());

        // whisper's error comes back as the test's answer, not as a normal log line
        arm(false, 5);
        assert!(test_claim());
        assert!(test_report(Err::<&str, &str>("speech recognition failed - see the log")));
        assert_eq!(test_take(), Some(Err("speech recognition failed - see the log".into())));
        assert!(test_take().is_none());
        test_cancel();
    }
}
