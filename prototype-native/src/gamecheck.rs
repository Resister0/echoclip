//! Two small rules of the recorder loop (rec_core.rs), 16 Dec 2026 (bug hunt A5):
//! - Linux Flatpak: the game's process is the host's and never in the sandbox's /proc, so the game "closed" every pass
//!   and each pass asked for a cloud sync. There the game is there while its sound stream is (how it was found).
//! - a "sync soon" runs within 30 s, not every 10 s pass: a game check that lost the game each pass listed the whole
//!   cloud every 10 s while playing. The request waits; nothing is dropped.

/// the game Echo follows is gone. `flat` = the Flatpak's look at the sound streams this pass (None outside it)
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn gone(game: &(String, u32), flat: &Option<Option<(String, u32, String)>>, pid_alive: impl Fn(u32) -> bool) -> bool {
    match flat {
        Some(now) => now.as_ref().map(|n| &n.0) != Some(&game.0),
        None => !pid_alive(game.1),
    }
}

/// the cloud loop syncs now: asked to (at most every 30 s), else every 5 min
pub fn sync_due(soon: bool, since: u64) -> bool {
    since >= 300 || soon && since >= 30
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flatpak_game_check_does_not_use_proc() {
        let g = ("Cyberpunk 2077".to_string(), 4242);
        let playing = Some(Some(("Cyberpunk 2077".to_string(), 0, "Cyberpunk2077.exe".to_string())));
        assert!(!gone(&g, &playing, |_| false), "its sound is there: still playing, whatever /proc says");
        assert!(gone(&g, &Some(None), |_| true), "its sound went");
        assert!(gone(&g, &None, |_| false), "outside the Flatpak: the process");
        assert!(!gone(&g, &None, |_| true));
    }

    #[test]
    fn sync_soon_is_rate_limited() {
        assert!(!sync_due(true, 10), "asked 10 s after the last one: waits");
        assert!(sync_due(true, 30));
        assert!(!sync_due(false, 299));
        assert!(sync_due(false, 300));
    }
}
