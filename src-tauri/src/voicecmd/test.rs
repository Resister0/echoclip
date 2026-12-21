//! Test mode: Settings > Capture Hotkeys > "Test Echo Clip It" (18 Dec 2026): one short listening window that
//! reports what was heard instead of saving a clip. Runs even while the switch is off.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::listen::Listen;
use super::*;

/// Settings > Capture Hotkeys > "Test Echo Clip It" (18 Dec 2026): one short listening window that reports what was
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
