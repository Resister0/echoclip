//! Why nothing is being recorded, in one place: the save key, Record, the status card and the self-test all ask here.
//! Each looked for itself before. Record only said "the recorder isn't running", also while Echo waited for a game or while the program that
//! records was missing: somebody pressed it 46 times in five minutes (22 Dec 2026). And the card said "Waiting for a game" over an error
//! that no game would have changed.
//!
//! An error stays from the last start, and nothing starts while Echo waits for a game. So it may be long gone by then. Only a missing
//! program can be looked for again without a start: still missing = the error, there by now = just the wait. Any other error is
//! told together with the wait.

use echo_core::recorder::{self, startsteps, Recorder, Sound};
use echo_core::settings::Settings;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

/// the last start's error ("" = it worked, or there was none yet)
struct Last {
    err: String,
    /// the program that records was missing at that start
    program: bool,
}
static LAST: Mutex<Last> = Mutex::new(Last { err: String::new(), program: false });

fn last() -> MutexGuard<'static, Last> {
    LAST.lock().unwrap_or_else(|e| e.into_inner())
}

/// a start is over ("" = it records)
pub fn set(err: String) {
    let program = !err.is_empty() && program_missing();
    *last() = Last { err, program };
}

pub fn err() -> String {
    last().err.clone()
}

/// Linux: no gpu-screen-recorder, and this isn't a screen that ffmpeg records without it
fn program_missing() -> bool {
    #[cfg(target_os = "linux")]
    {
        echo_core::linuxutil::gsr_missing() && !echo_core::linuxutil::x11_grab()
    }
    #[cfg(not(target_os = "linux"))]
    false
}

#[derive(Debug, PartialEq)]
pub enum Why {
    /// on purpose
    Paused(&'static str),
    /// Echo waits for a game, and its last start failed
    Waits(String),
    /// the last start failed
    Failed(String),
    /// the first start isn't over
    Starting,
}

/// what the answer depends on
struct Now<'a> {
    /// the recorder's pause reason ("" = none)
    paused: &'a str,
    err: &'a str,
    program: bool,
    /// that program is still missing
    missing: bool,
    recording: bool,
    /// it starts or stops right now
    busy: bool,
    /// it recorded once since Echo started
    started: bool,
}

/// None = it records, or it did a moment ago: what was recorded is still in the buffer
fn why(n: &Now) -> Option<Why> {
    match n.paused {
        "privacy" => Some(Why::Paused("privacy mode is on")),
        "idle" => Some(Why::Paused("you were away")),
        "game" => Some(Why::Paused("this game is set to not record")),
        "window" => Some(Why::Paused("the game is minimised")),
        "" if n.recording => None,
        "" if n.err.is_empty() => (!n.started).then_some(Why::Starting),
        "" => (!n.busy).then(|| Why::Failed(n.err.into())),
        // it waits for a game
        _ if n.err.is_empty() || (n.program && !n.missing) => Some(Why::Paused("no game is running")),
        _ if n.program => Some(Why::Failed(n.err.into())),
        _ => Some(Why::Waits(n.err.into())),
    }
}

impl Why {
    /// the whole sentence; `record` = Record was pressed, not the save key
    pub fn text(&self, record: bool) -> String {
        match self {
            Why::Paused(w) => format!("Recording is paused ({w})"),
            Why::Waits(e) => format!("Waiting for a game. Last time: {e}"),
            Why::Failed(e) => e.clone(),
            Why::Starting if record => startsteps::RECORD.into(),
            Why::Starting => startsteps::SAVE.into(),
        }
    }
}

pub fn now(r: &Recorder) -> Option<Why> {
    let (err, program) = { let l = last(); (l.err.clone(), l.program) };
    let started = r.mode.lock().is_ok_and(|m| !m.is_empty());
    why(&Now { paused: &r.pause_reason(), err: &err, program, missing: program && program_missing(), recording: r.is_recording(), busy: r.busy(), started })
}

/// The save key while there is nothing to save: the failed sound and the reason (its chime and "Saving clip…" came anyway once, and the
/// reason stood in a hover box only)
pub fn no_save(r: &Recorder, cfg: &Settings) -> Option<String> {
    if r.saves_after_game() {
        return None;
    }
    let w = now(r)?;
    let text = w.text(false);
    recorder::play_sound(Sound::Failed, cfg, false);
    crate::rec_core::toast("Not recording", &if let Why::Paused(p) = w { format!("Paused - {p}") } else { text.clone() }, false);
    Some(text)
}

/// The status card
#[derive(Debug, Default, PartialEq)]
pub struct Card {
    /// the pause it shows
    pub paused: String,
    /// what it says instead of "Starts by itself when a game opens"
    pub waits: Option<String>,
    /// Echo waits for a game with an error that still holds: the card shows the error and no pause. Nothing starts before a game opens, so
    /// it doesn't offer to try again either.
    pub error_only: bool,
}

pub fn card(paused: String) -> Card {
    if paused != "nogame" {
        return Card { paused, ..Default::default() };
    }
    let (err, program) = { let l = last(); (l.err.clone(), l.program) };
    let w = why(&Now { paused: &paused, err: &err, program, missing: program && program_missing(), recording: false, busy: false, started: true });
    card_for(paused, w)
}
fn card_for(paused: String, w: Option<Why>) -> Card {
    match w {
        Some(Why::Failed(_)) => Card { error_only: true, ..Default::default() },
        Some(w @ Why::Waits(_)) => Card { paused, waits: Some(w.text(true)), error_only: false },
        _ => Card { paused, ..Default::default() },
    }
}

/// The self-test's rows: one that stops at "Not recording" says why
pub fn explain(r: &Recorder, mut rows: Vec<(String, bool, String)>) -> Vec<(String, bool, String)> {
    if let [(_, false, text)] = rows.as_mut_slice() {
        if let Some(w) = now(r) {
            *text = w.text(true);
        }
    }
    rows
}

/// The FPS test compares the game without Echo and with it, and the second part begins 45 s in. It counts only when Echo recorded all of that:
/// `began` = how far the test was when the start was over, `on` = it recorded then, `still` = and at the end.
pub fn fps_counts(began: Duration, on: bool, still: bool) -> Result<(), String> {
    if on && still && began < Duration::from_secs(45) {
        Ok(())
    } else {
        Err("Echo wasn't recording during the test, so there is nothing to compare".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUNS: Now = Now { paused: "", err: "", program: false, missing: false, recording: true, busy: false, started: true };

    #[test]
    fn each_pause_says_its_reason() {
        for (p, says) in [("privacy", "privacy mode is on"), ("idle", "you were away"), ("game", "this game is set to not record"), ("window", "the game is minimised"), ("nogame", "no game is running")] {
            assert_eq!(why(&Now { paused: p, recording: false, ..RUNS }), Some(Why::Paused(says)));
        }
        // a pause somebody chose wins over an old error
        assert_eq!(why(&Now { paused: "privacy", err: "x", recording: false, ..RUNS }), Some(Why::Paused("privacy mode is on")));
        assert_eq!(Why::Paused("you were away").text(true), "Recording is paused (you were away)");
    }

    #[test]
    fn waiting_for_a_game_doesnt_hide_an_error() {
        let n = Now { paused: "nogame", err: "ffmpeg stopped", recording: false, ..RUNS };
        assert_eq!(why(&n), Some(Why::Waits("ffmpeg stopped".into())), "it may be gone by now: both");
        assert_eq!(why(&n).unwrap().text(true), "Waiting for a game. Last time: ffmpeg stopped");
        let gone = Now { err: "gpu-screen-recorder isn't installed", program: true, missing: true, ..n };
        assert_eq!(why(&gone), Some(Why::Failed("gpu-screen-recorder isn't installed".into())));
        assert_eq!(why(&Now { missing: false, ..gone }), Some(Why::Paused("no game is running")), "installed while Echo waits");
    }

    #[test]
    fn a_card_that_cant_start_anything_only_shows_the_error() {
        let card = |w| card_for("nogame".into(), Some(w));
        assert_eq!(card(Why::Failed("x".into())), Card { paused: String::new(), waits: None, error_only: true });
        assert_eq!(card(Why::Waits("x".into())), Card { paused: "nogame".into(), waits: Some("Waiting for a game. Last time: x".into()), error_only: false });
        assert_eq!(card(Why::Paused("no game is running")), Card { paused: "nogame".into(), waits: None, error_only: false });
    }

    #[test]
    fn without_a_pause_its_the_error_or_the_first_start() {
        assert_eq!(why(&RUNS), None);
        assert_eq!(why(&Now { err: "an old error", ..RUNS }), None);
        let off = Now { recording: false, ..RUNS };
        assert_eq!(why(&off), None, "it ended by itself: the buffer is still there");
        assert_eq!(why(&Now { err: "No monitor found", started: false, ..off }), Some(Why::Failed("No monitor found".into())));
        assert_eq!(why(&Now { err: "an old error", busy: true, ..off }), None, "it starts again right now");
        assert_eq!(why(&Now { started: false, busy: true, ..off }), Some(Why::Starting));
        assert_ne!(Why::Starting.text(true), Why::Starting.text(false));
    }

    #[test]
    fn the_fps_test_needs_echo_to_record() {
        let s = Duration::from_secs;
        assert!(fps_counts(s(41), true, true).is_ok());
        assert!(fps_counts(s(41), false, true).is_err(), "the start failed, or Echo waits for a game");
        assert!(fps_counts(s(41), true, false).is_err());
        assert!(fps_counts(s(51), true, true).is_err(), "a start that took until the measuring had begun");
    }
}
