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
