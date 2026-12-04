//! Whether Echo's "Clip saved" popup may show right now. Windows says what the user is doing
//! (SHQueryUserNotificationState); a game in exclusive fullscreen is thrown back to the desktop by ANY window shown
//! over it - even one that never takes focus. A tester's game (Wardogs) tabbed out on every clip until the popup
//! was switched off (4 Dec 2026). The save sound still tells you the clip is saved.

/// SHQueryUserNotificationState's answer as a number: 1 not present, 2 busy (a fullscreen app), 3 a Direct3D game
/// in exclusive fullscreen, 4 presentation mode, 5 accepts notifications, 6 quiet time, 7 an app from the Store.
pub fn popup_allowed(quns: i32) -> bool {
    quns != 3
}

/// For the log: the state in words
pub fn name(quns: i32) -> &'static str {
    match quns {
        1 => "not present",
        2 => "busy (fullscreen app)",
        3 => "Direct3D exclusive fullscreen",
        4 => "presentation mode",
        5 => "accepts notifications",
        6 => "quiet time",
        7 => "Store app",
        _ => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_exclusive_fullscreen_blocks_the_popup() {
        assert!(!popup_allowed(3));
        // borderless / windowed games (busy, accepts) and an unknown answer keep the popup
        for q in [0, 1, 2, 4, 5, 6, 7] {
            assert!(popup_allowed(q), "{q}");
        }
        assert_eq!(name(3), "Direct3D exclusive fullscreen");
        assert_eq!(name(42), "unknown");
    }
}
