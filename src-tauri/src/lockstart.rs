//! Windows: the recorder was started behind the lock screen, the sign-in screen or an administrator question. Windows doesn't let a
//! program see those, so no way of recording got a picture, and Echo advised new graphics drivers (an RTX 4060 on Windows 11, error
//! report of 23 Dec 2026).
//!
//! The proof is two things at one moment of this start: Windows refused the screen with "access denied" (Desktop Duplication), and the
//! desktop in front wasn't the normal one. Who else gets that refusal: a laptop with two graphics chips (another error number), too many
//! recorders at once (another one too), a screen that is only just coming back (the normal desktop is in front). None of them counts,
//! and it only matters when no way recorded in the end: a start that worked never asks.
//!
//! noscreen.rs waits with the next try until `gpucap::input_desktop_normal()` is true again. Tests run everywhere.

use std::sync::atomic::{AtomicBool, Ordering};

/// The start's error behind the lock screen
pub const TEXT: &str = "Recorder failed to start: the screen is locked - Echo starts recording by itself once it's unlocked";

static SEEN: AtomicBool = AtomicBool::new(false);

/// a start begins: what the one before saw doesn't count
pub fn begin() {
    SEEN.store(false, Ordering::Relaxed);
}

/// Desktop Duplication was refused: `denied` = with "access denied", `normal` = the normal desktop is in front
pub fn refused(denied: bool, normal: bool) {
    if locked(denied, normal) {
        SEEN.store(true, Ordering::Relaxed);
    }
}

fn locked(denied: bool, normal: bool) -> bool {
    denied && !normal
}

/// Server switch `off:lock_wait`
pub static OFF: AtomicBool = AtomicBool::new(false);

/// The recording starts without a picture and the capture is made at the unlock, the same as when the screen is locked while it records.
/// Until 24 Dec 2026 Windows' other capture (Windows.Graphics.Capture) was started behind the lock screen and stayed for the whole session:
/// with a yellow border on Windows 10, and other programs saw it stand still after an unlock. Any other refusal goes there as before.
pub fn waits(denied: bool, normal: bool) -> bool {
    locked(denied, normal) && !OFF.load(Ordering::Relaxed)
}

/// this start met the lock screen
pub fn seen() -> bool {
    SEEN.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_refusal_behind_the_lock_screen_counts() {
        assert!(locked(true, false));
        assert!(!locked(true, true), "access denied on the normal desktop: another reason");
        assert!(!locked(false, false), "two graphics chips, and a question happens to be open");
        assert!(!locked(false, true));
        assert!(waits(true, false) && !waits(true, true) && !waits(false, false) && !waits(false, true));
        begin();
        refused(false, false);
        assert!(!seen());
        refused(true, false);
        refused(false, true); // the question was answered while the other ways were tried
        assert!(seen());
        begin();
        assert!(!seen(), "the next start looks for itself");
    }
}
