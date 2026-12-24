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
//!
//! A screen that sleeps is no fault, and neither is a locked one (23 Dec 2026). So the 5 minutes to the report count from the moment a
//! screen is there: on Linux the kernel says whether a monitor is on (linuxmon.rs), on Windows whether the normal desktop is in front
//! (`lockstart::TEXT`, a start behind the lock screen). The first look that finds it again tries at once. Linux goes on trying meanwhile,
//! because a driver may say "off" for a screen that is on, and one that says nothing at all is treated as before. A screen
//! that is called off at every look while somebody uses the PC for an hour is reported too (`St::in_use`). Who else meets that: a PC
//! played on from another one, its own monitor off. It sends one report, "no monitor is on", and nothing else changes. Windows waits for the
//! unlock: behind the lock screen, an administrator question or another person's session no way of recording gets a picture.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// the third: the monitor is in gpu-screen-recorder's list, but asleep it has no picture (a CachyOS laptop, 22 Dec 2026)
const MARKS: [&str; 4] = [r"no usable output found", r"no monitor found", r"not found, expected one of", LOCKED]; // raw: matched in an error, never shown (the translation extractor skips it)
/// the words of `lockstart::TEXT`
const LOCKED: &str = r"the screen is locked";
/// how long Echo waits quietly before the error is reported (and the tries slow down)
const HOLD: Duration = Duration::from_secs(300);
/// this long in use with a screen that is "off" the whole time: then it's reported too
const IN_USE: Duration = Duration::from_secs(3600);

#[derive(Default)]
struct St {
    /// the first start that found no screen, in this run of failures
    since: Option<Instant>,
    last_try: Option<Instant>,
    last_log: Option<Instant>,
    reported: bool,
    /// since when there is a screen (or nobody can say), in this run of failures; None = it's off or locked
    lit: Option<Instant>,
    /// it was off or locked at the last look
    dark: bool,
    /// how long somebody used the PC while it was off at every look, and when that was last asked
    used: Duration,
    asked: Option<Instant>,
    /// the desktop does count the time since the last key press: a counter that doesn't work is always 0, like somebody typing
    counts: bool,
}

static ST: Mutex<St> = Mutex::new(St { since: None, last_try: None, last_log: None, reported: false, lit: None, dark: false, used: Duration::ZERO, asked: None, counts: false });

impl St {
    /// a look at the screen (`screen_there`); true = it's back since the look before
    fn look(&mut self, screen: Option<bool>, now: Instant) -> bool {
        let back = self.dark && screen == Some(true);
        self.dark = screen == Some(false);
        if self.dark {
            self.lit = None;
        } else {
            self.lit.get_or_insert(now);
            (self.used, self.asked) = (Duration::ZERO, None);
        }
        back
    }

    /// The screen is "off" and the last key press or mouse move was `idle` seconds ago. A monitor that sleeps wakes up with the first one.
    fn in_use(&mut self, idle: u64, now: Instant) {
        const MINUTE: Duration = Duration::from_secs(60);
        self.counts |= idle > 0;
        let before = self.asked.replace(now);
        if let Some(t) = before.filter(|_| idle < MINUTE.as_secs()) {
            self.used += now.saturating_duration_since(t).min(MINUTE); // a longer gap was the PC asleep
        }
    }
}

/// Is there a screen Echo could record right now? None = nothing says so
fn screen_there(err: &str) -> Option<bool> {
    #[cfg(windows)]
    {
        err.contains(LOCKED).then(echo_core::gpucap::input_desktop_normal)
    }
    #[cfg(not(windows))]
    {
        no_screen(err).then(echo_core::linuxmon::screen_on).flatten()
    }
}

/// Seconds since the last key press or mouse move, asked only where a screen is "off" (Linux: on Windows no start runs then)
fn idle(screen: Option<bool>) -> Option<u64> {
    #[cfg(target_os = "linux")]
    if screen == Some(false) {
        return Some(echo_core::linuxutil::idle_seconds());
    }
    let _ = screen;
    None
}

/// for the error report on Linux: a screen that is on and isn't found is another case than one nobody knows about
pub fn monitor(err: &str) -> Option<&'static str> {
    if cfg!(windows) || !no_screen(err) {
        return None;
    }
    Some(match screen_there(err) {
        Some(true) => "a monitor is on", // English for everybody
        Some(false) => "no monitor is on", // English for everybody
        None => "nothing says whether a monitor is on", // English for everybody
    })
}

fn no_screen(err: &str) -> bool {
    MARKS.iter().any(|m| err.contains(m))
}

/// After a recorder start with its error ("" = it records): (write the error to the log, send the error report)
pub fn after_start(err: &str) -> (bool, bool) {
    let screen = screen_there(err);
    let idle = idle(screen); // before the lock: it asks the desktop
    let (mut st, now) = (ST.lock().unwrap_or_else(|e| e.into_inner()), Instant::now());
    if let Some(s) = idle {
        st.in_use(s, now);
    }
    after_start_at(&mut st, err, screen, now)
}

fn after_start_at(st: &mut St, err: &str, screen: Option<bool>, now: Instant) -> (bool, bool) {
    if !no_screen(err) {
        // it records, or another error: start over, and that error goes out as before
        *st = St::default();
        return (!err.is_empty(), !err.is_empty());
    }
    st.since.get_or_insert(now);
    st.last_try = Some(now);
    // it came back while this start ran: the watch loop's next look still has to see that
    let dark = st.dark;
    st.look(screen, now);
    st.dark |= dark;
    // the first time, then once every 5 minutes (not a long error line every 15 s)
    let log = st.last_log.is_none_or(|t| now - t >= HOLD);
    if log {
        st.last_log = Some(now);
    }
    let report = (st.lit.is_some_and(|t| now - t >= HOLD) || (st.counts && st.used >= IN_USE)) && !st.reported;
    st.reported |= report;
    (log, report)
}

/// the last start found no screen: these tries are from here, not the watchdog's
pub fn is(err: &str) -> bool {
    no_screen(err)
}

/// The watch loop: is the last start's error "no screen", and is it time to try again?
pub fn retry(err: &str) -> bool {
    if !no_screen(err) {
        return false;
    }
    let screen = screen_there(err);
    let (mut st, now) = (ST.lock().unwrap_or_else(|e| e.into_inner()), Instant::now());
    let back = st.look(screen, now);
    if cfg!(windows) && screen == Some(false) {
        return false; // still locked
    }
    if !back && !retry_at(&st, err, now) {
        return false;
    }
    #[cfg(windows)]
    if screen.is_none() && !due(&st, now) && echo_core::gpucap::no_monitor() {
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
        assert_eq!(after_start_at(&mut st, NO_SCREEN, None, t0), (true, false), "logged once, not reported");
        assert!(!retry_at(&st, NO_SCREEN, t0 + Duration::from_secs(5)));
        assert!(retry_at(&st, NO_SCREEN, t0 + Duration::from_secs(15)), "tried again after 15 s");
        assert_eq!(after_start_at(&mut st, NO_SCREEN, None, t0 + Duration::from_secs(15)), (false, false), "quiet");
        let late = t0 + Duration::from_secs(301);
        assert_eq!(after_start_at(&mut st, NO_SCREEN, None, late), (true, true), "still no screen after 5 min: reported");
        assert!(!retry_at(&st, NO_SCREEN, late + Duration::from_secs(30)), "then once a minute");
        assert!(retry_at(&st, NO_SCREEN, late + Duration::from_secs(60)));
        assert!(!after_start_at(&mut st, NO_SCREEN, None, late + Duration::from_secs(60)).1, "reported once");
    }

    #[test]
    fn a_windows_pc_without_a_monitor_is_tried_again_too() {
        let mut st = St::default();
        let (t0, e) = (Instant::now(), "Recorder failed to start: no monitor found - Echo starts recording by itself once one is on");
        assert_eq!(after_start_at(&mut st, e, None, t0), (true, false));
        assert!(retry_at(&st, e, t0 + Duration::from_secs(15)));
        // still none after 5 minutes: one start, which reports it, then only looks again
        let late = t0 + Duration::from_secs(301);
        assert!(!due(&st, t0 + Duration::from_secs(299)) && due(&st, late));
        assert!(after_start_at(&mut st, e, None, late).1 && !due(&st, late + Duration::from_secs(600)));
    }

    /// the watch loop's look every 3 s; true = it starts the recorder
    fn look(st: &mut St, screen: Option<bool>, now: Instant) -> bool {
        st.look(screen, now) || retry_at(st, NO_SCREEN, now)
    }

    #[test]
    fn a_monitor_that_sleeps_is_tried_and_not_reported() {
        let mut st = St::default();
        let (t0, s) = (Instant::now(), Duration::from_secs);
        assert_eq!(after_start_at(&mut st, NO_SCREEN, Some(false), t0), (true, false));
        let mut tries = 0;
        for i in 1..1200 {
            let now = t0 + s(i * 3);
            if look(&mut st, Some(false), now) {
                tries += 1;
                assert!(!after_start_at(&mut st, NO_SCREEN, Some(false), now).1, "asleep for {} s", i * 3);
            }
        }
        assert!(tries > 60, "a driver may be wrong about it, so Echo goes on trying: {tries}");
        // it's on again: tried at once, not after up to a minute, and only once
        let on = t0 + s(3600);
        st.last_try = Some(on - s(1));
        assert!(look(&mut st, Some(true), on));
        assert!(!after_start_at(&mut st, NO_SCREEN, Some(true), on).1);
        assert!(!look(&mut st, Some(true), on + s(3)));
        // on for 5 minutes and still not found: that is one
        assert!(!after_start_at(&mut st, NO_SCREEN, Some(true), on + s(299)).1);
        assert!(after_start_at(&mut st, NO_SCREEN, Some(true), on + s(301)).1);
        assert!(!after_start_at(&mut st, NO_SCREEN, Some(true), on + s(361)).1, "reported once");
    }

    /// Two hours of one try a minute with a screen that is "off"; `idle` = seconds since the last key press at minute i. How many reports
    fn two_hours_off(idle: impl Fn(u64) -> u64, screen: impl Fn(u64) -> bool) -> u32 {
        let (mut st, t0) = (St::default(), Instant::now());
        (0..120).filter(|&i| {
            let now = t0 + Duration::from_secs(60 * i);
            if !screen(i) {
                st.in_use(idle(i), now);
            }
            after_start_at(&mut st, NO_SCREEN, Some(screen(i)), now).1
        }).count() as u32
    }

    #[test]
    fn a_screen_that_is_off_while_the_pc_is_used_is_reported_once() {
        let off = |_| false;
        assert_eq!(two_hours_off(|i| i % 7, off), 1, "somebody plays: the driver is wrong about it");
        assert_eq!(two_hours_off(|i| if i == 30 { 90 } else { 0 }, off), 1, "a desktop that only counts from a minute on");
        assert_eq!(two_hours_off(|i| i * 60, off), 0, "nobody is there");
        assert_eq!(two_hours_off(|_| 0, off), 0, "a counter that never moves proves nothing");
        assert_eq!(two_hours_off(|i| if i < 40 { 5 } else { 60 * i }, off), 0, "used for less than an hour");
        assert_eq!(two_hours_off(|i| i % 7, |i| i % 50 == 49), 0, "it comes on now and then: that monitor sleeps");
    }

    #[test]
    fn a_screen_back_during_a_start_is_still_seen() {
        let mut st = St::default();
        let t0 = Instant::now();
        after_start_at(&mut st, NO_SCREEN, Some(false), t0);
        after_start_at(&mut st, NO_SCREEN, Some(true), t0 + Duration::from_secs(15));
        assert!(look(&mut st, Some(true), t0 + Duration::from_secs(18)));
        st.last_try = Some(t0 + Duration::from_secs(18));
        assert!(!look(&mut st, Some(true), t0 + Duration::from_secs(21)));
    }

    #[test]
    fn behind_the_lock_screen_it_waits_here() {
        let e = echo_core::lockstart::TEXT;
        assert!(is(e), "the watchdog and the first start's tries leave it alone");
        let mut st = St::default();
        let (t0, s) = (Instant::now(), Duration::from_secs);
        assert_eq!(after_start_at(&mut st, e, Some(false), t0), (true, false));
        assert!(!st.look(Some(false), t0 + s(3000)));
        assert!(!after_start_at(&mut st, e, Some(false), t0 + s(3000)).1, "away for an hour is no fault");
        assert!(st.look(Some(true), t0 + s(3003)), "unlocked: at once");
    }

    #[test]
    fn a_screen_that_comes_back_ends_it() {
        let mut st = St::default();
        let t0 = Instant::now();
        after_start_at(&mut st, NO_SCREEN, None, t0);
        assert_eq!(after_start_at(&mut st, "", None, t0 + Duration::from_secs(15)), (false, false), "recording: nothing to say");
        assert!(!retry_at(&st, "", t0 + Duration::from_secs(60)));
        // a later failure starts its own 5 minutes
        assert_eq!(after_start_at(&mut st, NO_SCREEN, None, t0 + Duration::from_secs(400)), (true, false));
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
            assert_eq!(after_start_at(&mut st, e, None, t0), (true, true), "{e}");
            assert!(!retry_at(&st, e, t0 + Duration::from_secs(600)), "no retries from here: {e}");
        }
    }
}
