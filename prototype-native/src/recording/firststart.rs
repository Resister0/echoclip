//! The recorder's first start failed: it's tried again by itself after 1, 2 and 5 minutes and then every 5, for an hour. With Start with your
//! PC on, the first start comes while the graphics driver, a drive or the desktop may not be ready yet, and the watchdog only starts
//! something again that ran before: nothing was recorded all session (K7 check, 23 Dec 2026).
//!
//! Who else meets the trigger: a PC where the recorder can never start tries 13 times and then stops, as before. Left out: everything
//! where a new start asks the person something or can't change the answer (`never`), and no monitor, which has its own tries
//! (noscreen.rs). A paused recorder isn't started, and nothing restarts that runs. The switch off:first_start stops it.

use std::sync::Mutex;
use std::time::{Duration, Instant};

const FOR: Duration = Duration::from_secs(3600);

/// minutes after the failed try before
fn wait(tries: u32) -> Duration {
    Duration::from_secs(60 * match tries { 0 => 1, 1 => 2, _ => 5 })
}

struct St {
    first: Instant,
    last: Instant,
    tries: u32,
}
static ST: Mutex<Option<St>> = Mutex::new(None);

/// a new start would ask which screen to share, or a program is missing or was told no
fn never() -> bool {
    #[cfg(target_os = "linux")]
    {
        use echo_core::gsrwatch::{end, End};
        echo_core::linuxutil::portal_capture() || echo_core::linuxutil::gsr_missing() || matches!(end(), Some(End::Cancelled | End::NoRights(_)))
    }
    #[cfg(not(target_os = "linux"))]
    false
}

/// The watch loop asks every 3 s, only while the recorder should run and never did. `err` = why the last start failed
pub fn retry(err: &str) -> bool {
    let mut st = ST.lock().unwrap_or_else(|e| e.into_inner());
    if err.is_empty() || crate::noscreen::is(err) || never() || crate::crashmark::off("first_start") {
        *st = None;
        return false;
    }
    if !due(&mut st, Instant::now()) {
        return false;
    }
    echo_core::recorder::log_line(&format!("recorder: its first start failed, try {} by itself", st.as_ref().map_or(0, |s| s.tries)));
    true
}

fn due(st: &mut Option<St>, now: Instant) -> bool {
    let s = st.get_or_insert(St { first: now, last: now, tries: 0 });
    if now - s.first > FOR || now - s.last < wait(s.tries) {
        return false;
    }
    (s.last, s.tries) = (now, s.tries + 1);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn after_1_2_and_5_minutes_and_not_for_ever() {
        let (mut st, t0) = (None, Instant::now());
        // a look every 3 s for three hours
        let at: Vec<u64> = (0..3600u64).map(|i| i * 3).filter(|s| due(&mut st, t0 + Duration::from_secs(*s))).collect();
        assert_eq!(at[..4], [60, 180, 480, 780]);
        assert!(at.len() == 13 && at.iter().all(|s| *s <= 3600), "{at:?}");
    }

    #[test]
    fn a_missing_monitor_and_a_recorder_that_runs_are_not_its_business() {
        assert!(!retry(""));
        assert!(!retry("Recorder failed to start: no usable output found"));
        assert!(ST.lock().unwrap().is_none());
    }
}
