//! Linux, the Flatpak on X11 (ffmpeg's X11 grab): some Intel chips (built-in graphics of small laptops, e.g. UHD 600 /
//! 605) can only encode in their low-power mode. Without `-low_power 1` ffmpeg answers "No usable encoding entrypoint
//! found" and Echo went straight to the processor (libx264), which takes the few slow cores the game needs.
//!
//! Before that, the same start is tried once more with the low-power encoder. Only that exact answer starts it: a chip
//! with the normal encoder never prints it, so nothing changes there. On a chip without either (or AMD's, which has no
//! low-power mode) the second try fails the same way and the processor takes over as before - one start later, about a
//! second. Once the low-power encoder worked it's kept until Echo restarts. The server switch `off:grab_lp` turns it off.

use std::sync::atomic::{AtomicBool, Ordering};

/// set by the app from the server's switches
pub static OFF: AtomicBool = AtomicBool::new(false);
/// the X11 grab uses the low-power encoder (after it was needed once)
static ON: AtomicBool = AtomicBool::new(false);
/// a start without it just failed for want of the encoder: try the same start again with it
static AGAIN: AtomicBool = AtomicBool::new(false);
/// the newest grab printed ffmpeg's "No usable encoding entrypoint"
static SEEN: AtomicBool = AtomicBool::new(false);

/// a new grab starts: what the last one printed doesn't count any more
pub fn start() {
    SEEN.store(false, Ordering::Relaxed);
}

/// one line of the grab's ffmpeg
pub fn line(l: &str) {
    if l.contains("No usable encoding entrypoint") {
        SEEN.store(true, Ordering::Relaxed);
    }
}

/// does this grab use the low-power encoder?
pub fn on() -> bool {
    ON.load(Ordering::Relaxed) && !OFF.load(Ordering::Relaxed)
}

/// should the start that just ended be tried again with the low-power encoder? Only a grab on the graphics chip
/// (not the processor's), without it yet, that ended before its first picture with exactly that answer.
pub fn blame(grab: bool, soft: bool, low_power: bool, pictures: bool, seen: bool, off: bool) -> bool {
    grab && !soft && !low_power && !pictures && seen && !off
}

/// the grab ended: judge it, and if it's to blame turn the low-power encoder on for the next try (true = it was)
pub fn ended(grab: bool, soft: bool, pictures: bool) -> bool {
    let b = blame(grab, soft, on(), pictures, SEEN.load(Ordering::Relaxed), OFF.load(Ordering::Relaxed));
    if b {
        ON.store(true, Ordering::Relaxed);
        AGAIN.store(true, Ordering::Relaxed);
    }
    b
}

/// try this start again with the low-power encoder? (true once after `ended` blamed it)
pub fn again() -> bool {
    AGAIN.swap(false, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_missing_normal_encoder_brings_the_low_power_one() {
        // the chip that only has the low-power encoder: the graphics chip's try, no picture, ffmpeg's exact answer
        assert!(blame(true, false, false, false, true, false));
        // everyone else stays as before
        assert!(!blame(true, false, false, true, true, false), "it recorded: nothing to fix");
        assert!(!blame(true, false, false, false, false, false), "another failure (no VA-API at all, a crash)");
        assert!(!blame(true, false, true, false, true, false), "low power failed too: the processor, as before");
        assert!(!blame(true, true, false, false, true, false), "the processor's try");
        assert!(!blame(false, false, false, false, true, false), "gpu-screen-recorder, not the grab");
        assert!(!blame(true, false, false, false, true, true), "switched off from the server");
    }

    #[test]
    fn a_line_from_an_earlier_grab_doesnt_count() {
        start();
        line("[h264_vaapi @ 0x5] No usable encoding entrypoint found for profile VAProfileH264High (7).");
        assert!(SEEN.load(Ordering::Relaxed));
        start();
        line("Error while opening encoder - maybe incorrect parameters such as bit_rate");
        assert!(!SEEN.load(Ordering::Relaxed));
    }
}
