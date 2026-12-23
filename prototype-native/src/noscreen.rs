//! Linux: gpu-screen-recorder found no screen to record ("no usable output found", exit status 51). The monitor was
//! off or asleep, or Echo started at login before the screen was there (21 Dec 2026, an error report from 2.0.60 on a
//! Nobara PC with an RX 7900). Before, a first start that failed this way waited for a double-click on the status:
//! the watchdog only tries again after one good start. Now the watch loop (rec_core.rs) tries again by itself while
//! that exact error stands - every 15 s for 5 minutes, then once a minute - and the error report waits those 5
//! minutes, because a screen that comes back isn't an error.
//!
//! Who else meets the trigger: the text is gpu-screen-recorder's own, written only when it finds no monitor. Every
//! other start error (no encoder, the program missing, the share-screen question closed, Windows, the Flatpak's
//! portal) never contains it and keeps what it did before: logged and reported at once, no retries from here.
//!
//! Windows has the same since 23 Dec 2026 ("No monitor found", Windows 11 with an RTX 5050 and an Intel UHD 630): capture.rs
//! gives its own error when not one monitor is on the desktop, and Echo looks as often as above whether one is there. Only
//! then the recorder is started again, and once after the 5 minutes, which sends the report: nothing is started over and
//! over on a PC that has none.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// the last one: the monitor is in gpu-screen-recorder's list, but asleep it has no picture (a CachyOS laptop, 22 Dec 2026)
const MARKS: [&str; 3] = [r"no usable output found", r"no monitor found", r"not found, expected one of"]; // raw: matched in an error, never shown (the translation extractor skips it)
/// how long Echo waits quietly before the error is reported (and the tries slow down)
const HOLD: Duration = Duration::from_secs(300);

#[derive(Default)]
struct St {
    /// the first start that found no screen, in this run of failures
    since: Option<Instant>,
    last_try: Option<Instant>,
    last_log: Option<Instant>,
    reported: bool,
}

static ST: Mutex<St> = Mutex::new(St { since: None, last_try: None, last_log: None, reported: false });

fn no_screen(err: &str) -> bool {
    MARKS.iter().any(|m| err.contains(m))
}

/// After a recorder start with its error ("" = it records): (write the error to the log, send the error report)
pub fn after_start(err: &str) -> (bool, bool) {
    after_start_at(&mut ST.lock().unwrap_or_else(|e| e.into_inner()), err, Instant::now())
}

fn after_start_at(st: &mut St, err: &str, now: Instant) -> (bool, bool) {
    if !no_screen(err) {
        // it records, or another error: start over, and that error goes out as before
        *st = St::default();
        return (!err.is_empty(), !err.is_empty());
    }
    let since = *st.since.get_or_insert(now);
    st.last_try = Some(now);
    // the first time, then once every 5 minutes (not a long error line every 15 s)
    let log = st.last_log.is_none_or(|t| now - t >= HOLD);
    if log {
        st.last_log = Some(now);
    }
    let report = now - since >= HOLD && !st.reported;
    st.reported |= report;
    (log, report)
}

/// The watch loop: is the last start's error "no screen", and is it time to try again?
pub fn retry(err: &str) -> bool {
    let (mut st, now) = (ST.lock().unwrap_or_else(|e| e.into_inner()), Instant::now());
    if !retry_at(&st, err, now) {
        return false;
    }
    #[cfg(windows)]
    if !due(&st, now) && echo_core::gpucap::no_monitor() {
        st.last_try = Some(now); // still none: look again later
        return false;
    }
    st.last_try = Some(now);
    true
}

/// the 5 minutes are over and nothing was reported yet: one start goes ahead anyway, its error is the report
#[cfg_attr(not(windows), allow(dead_code))]
fn due(st: &St, now: Instant) -> bool {
    !st.reported && st.since.is_some_and(|s| now - s >= HOLD)
}

fn retry_at(st: &St, err: &str, now: Instant) -> bool {
    if !no_screen(err) {
        return false;
    }
    let every = if st.since.is_some_and(|s| now - s >= HOLD) { 60 } else { 15 };
    st.last_try.is_none_or(|t| now - t >= Duration::from_secs(every))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// as capture.rs writes it (gsrwatch.rs puts the recorder's own words in, its test holds them)
    const NO_SCREEN: &str = "Recorder failed to start: gpu-screen-recorder stopped (exit status: 51: no usable output found)";

    #[test]
    fn a_monitor_that_sleeps_counts_as_no_screen() {
        assert!(no_screen(r#"Recorder failed to start: gpu-screen-recorder stopped (exit status: 51: display "eDP-1" not found, expected one of:)"#));
        assert!(!no_screen("Recorder failed to start: gpu-screen-recorder stopped (exit status: 1: invalid argument '-x')"));
    }

    #[test]
    fn no_screen_is_tried_again_quietly_and_reported_after_five_minutes() {
        let mut st = St::default();
        let t0 = Instant::now();
        assert_eq!(after_start_at(&mut st, NO_SCREEN, t0), (true, false), "logged once, not reported");
        assert!(!retry_at(&st, NO_SCREEN, t0 + Duration::from_secs(5)));
        assert!(retry_at(&st, NO_SCREEN, t0 + Duration::from_secs(15)), "tried again after 15 s");
        assert_eq!(after_start_at(&mut st, NO_SCREEN, t0 + Duration::from_secs(15)), (false, false), "quiet");
        let late = t0 + Duration::from_secs(301);
        assert_eq!(after_start_at(&mut st, NO_SCREEN, late), (true, true), "still no screen after 5 min: reported");
        assert!(!retry_at(&st, NO_SCREEN, late + Duration::from_secs(30)), "then once a minute");
        assert!(retry_at(&st, NO_SCREEN, late + Duration::from_secs(60)));
        assert!(!after_start_at(&mut st, NO_SCREEN, late + Duration::from_secs(60)).1, "reported once");
    }

    #[test]
    fn a_windows_pc_without_a_monitor_is_tried_again_too() {
        let mut st = St::default();
        let (t0, e) = (Instant::now(), "Recorder failed to start: no monitor found - Echo starts recording by itself once one is on");
        assert_eq!(after_start_at(&mut st, e, t0), (true, false));
        assert!(retry_at(&st, e, t0 + Duration::from_secs(15)));
        // still none after 5 minutes: one start, which reports it, then only looks again
        let late = t0 + Duration::from_secs(301);
        assert!(!due(&st, t0 + Duration::from_secs(299)) && due(&st, late));
        assert!(after_start_at(&mut st, e, late).1 && !due(&st, late + Duration::from_secs(600)));
    }

    #[test]
    fn a_screen_that_comes_back_ends_it() {
        let mut st = St::default();
        let t0 = Instant::now();
        after_start_at(&mut st, NO_SCREEN, t0);
        assert_eq!(after_start_at(&mut st, "", t0 + Duration::from_secs(15)), (false, false), "recording: nothing to say");
        assert!(!retry_at(&st, "", t0 + Duration::from_secs(60)));
        // a later failure starts its own 5 minutes
        assert_eq!(after_start_at(&mut st, NO_SCREEN, t0 + Duration::from_secs(400)), (true, false));
    }

    #[test]
    fn other_start_errors_keep_what_they_did() {
        let mut st = St::default();
        let t0 = Instant::now();
        for e in [
            "Recorder failed to start: gpu-screen-recorder isn't installed",
            "Recorder failed to start: the question which screen to share was closed",
            "Recorder failed to start: no video encoder worked on this PC - update your graphics drivers (NVIDIA / AMD / Intel) and restart the PC",
            "Recorder failed to start: gpu-screen-recorder stopped (signal: 6 (SIGABRT))",
        ] {
            assert_eq!(after_start_at(&mut st, e, t0), (true, true), "{e}");
            assert!(!retry_at(&st, e, t0 + Duration::from_secs(600)), "no retries from here: {e}");
        }
    }
}
