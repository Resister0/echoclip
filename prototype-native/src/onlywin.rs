//! "Only the game window" with "Games only": Settings promises that the desktop stays out of the clip. Two starts of the recorder broke
//! that until 24 Dec 2026: Echo's own start, which recorded the monitor until the watch loop had looked for a game, and one with a window
//! that is gone (a game makes a new one when it switches to full screen). Both wait now, the same way as for a minimised game, and the watch
//! loop goes on with the right window at its next look. A window that goes in the second between that question and the capture's start is
//! still recorded as the monitor until the watch loop has the new one.
//! A window that lives but that Windows doesn't hand over is still recorded with the whole monitor, because no clip at all would be
//! worse. Echo says so once and tries the window again during the first minute.
//! Windows only: Linux has no window capture. Server switch `off:only_window`. Tests run everywhere.

#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
use echo_core::recorder;
use echo_core::recorder::{wholewin, Recorder};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

struct Start {
    /// "Only the game window", and nothing is recorded without a game
    only: bool,
    /// the window to record, 0 = none is known
    window: isize,
    alive: bool,
    /// a voice call is recorded without a game, and one is running
    call: bool,
    /// a Record starts or runs, or the self-test: that isn't stopped for a wrong picture
    held: bool,
}

/// The reason to wait with a start, None = go
fn waits(s: &Start) -> Option<&'static str> {
    if !s.only || s.held {
        None
    } else if s.window == 0 {
        (!s.call).then_some("nogame")
    } else {
        (!s.alive).then_some("window")
    }
}

/// Every start of the recorder asks (wholewin.rs `WAITS`). It waits then as for a minimised game, and the watch loop starts it
pub fn hold(r: &Recorder) -> Option<&'static str> {
    #[cfg(not(windows))]
    let _ = r;
    #[cfg(windows)]
    {
        let (cfg, window) = (r.settings(), r.window.load(Ordering::Relaxed));
        let s = Start {
            only: cfg.capture == "game" && cfg.only_while_game && !wholewin::OFF.load(Ordering::Relaxed),
            window,
            alive: echo_core::winutil::window_alive(window),
            call: cfg.record_discord_calls && recorder::callkeep::any(),
            held: crate::rec_core::SELFTEST_ON.load(Ordering::Relaxed) || r.session_secs().is_some() || recorder::REC_MODE.load(Ordering::Relaxed),
        };
        let why = waits(&s);
        if why.is_some() {
            recorder::log_line(if window == 0 { "recorder: waits for a game's window" } else { "recorder: the game's window is gone - waiting for its new one" });
        }
        return why;
    }
    #[cfg(not(windows))]
    None
}

/// A Record whose game made itself a new window: the old one gives no picture any more, so the rest of the Record stood still. The
/// recorder starts again on the new window and the Record goes on over it. `seen` = looks in a row at which `want` was the one
#[cfg(windows)]
pub fn follow(r: &Recorder, want: isize, seen: u32, game: u32) {
    use echo_core::winutil::{window_alive, window_pid};
    let now = r.window.load(Ordering::Relaxed);
    if new_window(r.session_secs().is_some(), (now, window_alive(now)), want, seen, want != 0 && window_pid(want) == game) && !wholewin::OFF.load(Ordering::Relaxed) {
        recorder::log_line("capture: the game has a new window - the Record goes on with it");
        r.window.store(want, Ordering::Relaxed);
        recorder::RESTART_REC.store(true, Ordering::Relaxed);
    }
}
fn new_window(record: bool, (now, alive): (isize, bool), want: isize, seen: u32, same_game: bool) -> bool {
    record && now != 0 && !alive && want != 0 && want != now && seen >= 2 && same_game
}

#[derive(Debug, PartialEq)]
enum Next {
    Nothing,
    /// would Windows hand the window over now?
    Ask,
    Tell,
}

/// The whole monitor has been recorded for `secs` instead of the window. A window that was only just being made is ready within seconds,
/// so nobody is told before that; a restart later would cost a full buffer
fn next(secs: u64, backup: bool, record: bool, told: bool) -> Next {
    if !backup && !record && (3..60).contains(&secs) && !(10..13).contains(&secs) {
        Next::Ask
    } else if !told && secs >= 10 {
        Next::Tell
    } else {
        Next::Nothing
    }
}

/// Every look of the watch loop while it records. true = start again, Windows hands the window over now
pub fn look(r: &Recorder) -> bool {
    static TOLD: AtomicBool = AtomicBool::new(false);
    #[cfg(windows)]
    static TRIED: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
    let Some(w) = wholewin::now() else { return false };
    match next(Instant::now().saturating_duration_since(w.since).as_secs(), w.backup, r.session_secs().is_some(), TOLD.load(Ordering::Relaxed)) {
        Next::Nothing => {}
        Next::Ask => {
            #[cfg(windows)]
            if w.window != TRIED.load(Ordering::Relaxed) && echo_core::gpucap::takes(w.window) {
                TRIED.store(w.window, Ordering::Relaxed); // once for a window: one that is refused again would start it over and over
                recorder::log_line("capture: Windows hands the game's window over now - starting again with it");
                return true;
            }
        }
        Next::Tell => {
            TOLD.store(true, Ordering::Relaxed);
            crate::rec_core::toast("Recording the whole screen", "Windows doesn't let Echo record only this game's window, so other windows can be in your clips", false);
        }
    }
    false
}

/// for the status card
pub fn whole() -> bool {
    wholewin::now().is_some_and(|w| w.since.elapsed() >= Duration::from_secs(10))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(only: bool, window: isize, alive: bool, call: bool, held: bool) -> Option<&'static str> {
        waits(&Start { only, window, alive, call, held })
    }

    #[test]
    fn the_desktop_is_not_recorded_in_place_of_a_game() {
        assert_eq!(s(true, 0, false, false, false), Some("nogame"), "Echo's own start");
        assert_eq!(s(true, 7, false, false, false), Some("window"), "the game made itself a new window");
        assert_eq!(s(true, 7, true, false, false), None, "there it is");
        assert_eq!(s(true, 0, false, true, false), None, "a voice call is recorded with the monitor");
    }

    #[test]
    fn everybody_else_starts_as_before() {
        for (window, alive) in [(0, false), (7, false), (7, true)] {
            assert_eq!(s(false, window, alive, false, false), None, "the whole monitor picked, or always recording");
            assert_eq!(s(true, window, alive, false, true), None, "a Record and the self-test");
        }
    }

    #[test]
    fn a_record_follows_the_games_new_window() {
        assert!(new_window(true, (7, false), 8, 2, true));
        assert!(!new_window(true, (7, true), 8, 9, true), "the old one is still there: a launcher or an error box next to it");
        assert!(!new_window(true, (7, false), 8, 1, true), "it may be gone again at the next look");
        assert!(!new_window(true, (7, false), 8, 9, false), "another program's");
        assert!(!new_window(true, (0, false), 8, 9, true), "the monitor is recorded");
        assert!(!new_window(true, (7, false), 0, 9, false) && !new_window(false, (7, false), 8, 9, true));
    }

    #[test]
    fn a_refused_window_is_asked_for_a_minute_and_told_once() {
        assert_eq!([3, 9, 13, 59].map(|t| next(t, false, false, false)), [const { Next::Ask }; 4]);
        assert_eq!([10, 11, 12].map(|t| next(t, false, false, false)), [const { Next::Tell }; 3], "the loop looks every 3 s");
        assert_eq!([10, 60, 9000].map(|t| next(t, false, false, true)), [const { Next::Nothing }; 3]);
        assert_eq!([3, 9].map(|t| next(t, true, false, false)), [const { Next::Nothing }; 2], "ffmpeg's own grab: asking changes nothing");
        assert_eq!([10, 30].map(|t| next(t, true, false, false)), [const { Next::Tell }; 2]);
        assert_eq!(next(30, false, true, true), Next::Nothing, "a Record isn't interrupted for it");
    }
}
