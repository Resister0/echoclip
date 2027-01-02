//! Linux: what the app does when gpu-screen-recorder ends by itself (echo-core's gsrwatch.rs knows when and why), and
//! what it says while the processor records. rec_core.rs calls both.

use echo_core::gsrwatch::{self, End};
use echo_core::recorder::{self, Recorder};

/// everything but a closed question is a fault that a new start can fix
fn starts_again(end: &End) -> bool {
    !matches!(end, End::Cancelled | End::NoRights(_))
}

/// The watch loop asks every 3 s. After a crash (the graphics driver, a monitor that went away) ffmpeg is ended too, so
/// the watchdog starts the recorder again. A closed "share your screen" question is an answer: no restart, that would
/// only ask again. Some(text) = the status card says why nothing records.
pub fn check(rec: &Recorder) -> Option<String> {
    #[cfg(target_os = "linux")]
    if recorder::parec::take_missing() {
        crate::rec_core::toast("Your clips have no sound", &format!("Install pulseaudio-utils: {}", echo_core::linuxutil::install_cmd("pulseaudio-utils")), false);
    }
    let end = rec.picture_ended()?;
    recorder::log_line(&format!("recorder: no picture any more ({end:?})"));
    if starts_again(&end) {
        return None;
    }
    rec.mode.lock().unwrap_or_else(|e| e.into_inner()).clear();
    if let End::NoRights(path) = &end {
        crate::rec_core::toast("Not recording", "gpu-screen-recorder may not record the screen yet", false);
        return Some(gsrwatch::no_rights(path));
    }
    crate::rec_core::toast("Not recording", "The question which screen to share was closed", false);
    Some("Echo can't record: the question which screen to share was closed".into())
}

/// The question was closed while the recorder still started: the same answer. It had recorded before in this run, so the watchdog
/// asked again every minute
pub fn said_no(rec: &Recorder, err: &str) {
    if !err.is_empty() && gsrwatch::end().is_some_and(|e| !starts_again(&e)) {
        rec.mode.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

/// why the processor records, and what helps: on Linux it's always a graphics driver without the encoder
pub fn soft_why() -> String {
    if cfg!(target_os = "linux") {
        gsrwatch::fix_here("h264") // the picked format failed before it, and H.264 with the graphics card after that (plaincodec.rs)
    } else {
        "Your graphics card's video encoder didn't start - update your graphics drivers, or games may lag".into()
    }
}

/// H.264 is recorded although another format is picked, and it looks as if this graphics card can't do that one (not after a fault that
/// passes, see plaincodec.rs). Said once until Echo restarts
pub fn tell_h264() {
    static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let Some(picked) = recorder::plaincodec::cant() else { return };
    if !SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
        crate::rec_core::toast("Recording in H.264", &gsrwatch::no_encoder_fix("", &picked.to_lowercase(), false), false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crash_starts_again_and_a_closed_question_does_not() {
        assert!(starts_again(&End::Stopped("signal: 6 (SIGABRT)".into())));
        assert!(starts_again(&End::NoEncoder)); // the start then finds the way over the processor
        assert!(!starts_again(&End::Cancelled) && !starts_again(&End::NoRights(String::new())));
    }
}
