//! Linux: what the app does when gpu-screen-recorder ends by itself (echo-core's gsrwatch.rs knows when and why), and
//! what it says while the processor records. rec_core.rs calls both.

use echo_core::gsrwatch::{self, End};
use echo_core::recorder::{self, Recorder, Sound};
use echo_core::settings::Settings;

/// everything but a closed question is a fault that a new start can fix
fn starts_again(end: &End) -> bool {
    *end != End::Cancelled
}

/// The watch loop asks every 3 s. After a crash (the graphics driver, a monitor that went away) ffmpeg is ended too, so
/// the watchdog starts the recorder again. A closed "share your screen" question is an answer: no restart, that would
/// only ask again. Some(text) = the status card says why nothing records.
pub fn check(rec: &Recorder) -> Option<String> {
    let end = rec.picture_ended()?;
    recorder::log_line(&format!("recorder: no picture any more ({end:?})"));
    if starts_again(&end) {
        return None;
    }
    rec.mode.lock().unwrap().clear();
    crate::rec_core::toast("Not recording", "The question which screen to share was closed", false);
    Some("Echo can't record: the question which screen to share was closed".into())
}

/// The save key while the recorder couldn't start: the failed sound and the reason. The chime and "Saving clip…" came anyway,
/// and the reason stood in a hover box only
pub fn never_started(r: &Recorder, cfg: &Settings, err: &str) -> Option<String> {
    if !nothing_to_save(r.is_recording(), r.busy(), err) {
        return None;
    }
    recorder::play_sound(Sound::Failed, cfg, false);
    crate::rec_core::toast("Not recording", err, false);
    Some(err.to_string())
}
/// Not while it starts again, and a recorder that ran and quit still has its buffer (no start error then)
fn nothing_to_save(recording: bool, busy: bool, start_error: &str) -> bool {
    !recording && !busy && !start_error.is_empty()
}

/// why the processor records, and what helps: on Linux it's always a graphics driver without the encoder
pub fn soft_why(r: &Recorder) -> String {
    if cfg!(target_os = "linux") {
        gsrwatch::fix_here(&r.settings().codec)
    } else {
        "Your graphics card's video encoder didn't start - update your graphics drivers, or games may lag".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crash_starts_again_and_a_closed_question_does_not() {
        assert!(starts_again(&End::Stopped("signal: 6 (SIGABRT)".into())));
        assert!(starts_again(&End::NoEncoder)); // the start then finds the way over the processor
        assert!(!starts_again(&End::Cancelled));
    }

    #[test]
    fn the_save_key_only_says_no_when_nothing_ever_ran() {
        assert!(nothing_to_save(false, false, "No monitor found"));
        assert!(!nothing_to_save(true, false, "an old error"));
        assert!(!nothing_to_save(false, true, "an old error"), "it starts again right now");
        assert!(!nothing_to_save(false, false, ""), "it ended by itself: the buffer is still there");
    }
}
