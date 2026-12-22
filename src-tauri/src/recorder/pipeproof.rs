//! Windows backups: when Echo's own capture never hands ffmpeg a single picture over the pipe, the same mode is tried once
//! more with ffmpeg grabbing the screen itself (ddagrab), and the pipe is left out for the rest of this run.
//! A PC on Windows 11 25H2 with an RTX 4060 Ti (21 Dec 2026) got no picture in any mode, the processor's too: every
//! backup takes its pictures from the same pipe, so one capture that stalls took all of them down, and the screen grab
//! that doesn't use the pipe was never tried. Which part stalled isn't known yet (no log).
//! Proof, not a guess: a backup that ran over the pipe and ended without its first picture. Echo marks that picture as
//! soon as ffmpeg takes a frame, whatever the screen shows, so a still desktop, a paused or minimised game, or a slow
//! encoder all still give one. Who else meets it: nobody whose pipe works; the zero-copy mode has its own check
//! (GPU_NO_PICTURE), and Linux never comes here. Logged once; the retry costs a few seconds on a PC that records nothing.
use std::sync::atomic::{AtomicBool, Ordering};

/// the pipe gave nothing in this run: the backups use ffmpeg's own screen grab until Echo starts again
static NO_PICTURE: AtomicBool = AtomicBool::new(false);

/// Leave the pipe out (ffmpeg grabs the screen itself)?
pub(super) fn skip() -> bool {
    NO_PICTURE.load(Ordering::Relaxed)
}

/// After a backup mode failed: true = try the same mode again with ffmpeg's screen grab (marked here, once a run).
pub(super) fn again(mode: &str, piped: bool, got_picture: bool) -> bool {
    if !gave_nothing(cfg!(windows), mode, piped, got_picture, NO_PICTURE.load(Ordering::Relaxed)) {
        return false;
    }
    NO_PICTURE.store(true, Ordering::Relaxed);
    true
}

fn gave_nothing(windows: bool, mode: &str, piped: bool, got_picture: bool, already: bool) -> bool {
    windows && mode != "gpu" && piped && !got_picture && !already
}

#[cfg(test)]
mod tests {
    use super::gave_nothing;

    #[test]
    fn a_pipe_without_a_picture_is_tried_once_more_with_the_screen_grab() {
        // the 25H2 + RTX 4060 Ti case: a backup over the pipe, no picture
        assert!(gave_nothing(true, "cpu-nvenc", true, false, false));
        assert!(gave_nothing(true, "cpu-x264", true, false, false));
        // once is enough: the next modes don't use the pipe anyway
        assert!(!gave_nothing(true, "cpu-nvenc", true, false, true));
        // a picture came: the encoder is what failed, the pipe works
        assert!(!gave_nothing(true, "cpu", true, true, false));
        // ffmpeg grabbed the screen already, or the zero-copy mode (its own check), or Linux
        assert!(!gave_nothing(true, "cpu", false, false, false));
        assert!(!gave_nothing(true, "gpu", true, false, false));
        assert!(!gave_nothing(false, "cpu-x264", true, false, false));
    }
}
