//! Two small rules of the recorder loop (rec_core.rs), 16 Dec 2026 (bug hunt A5):
//! - Linux Flatpak: the game's process is the host's and never in the sandbox's /proc, so the game "closed" every pass
//!   and each pass asked for a cloud sync. There the game is there while its sound stream is (how it was found).
//! - a "sync soon" runs within 30 s, not every 10 s pass: a game check that lost the game each pass listed the whole
//!   cloud every 10 s while playing. The request waits; nothing is dropped.

use std::sync::atomic::{AtomicU64, Ordering};

/// the game Echo follows is gone. `flat` = the Flatpak's look at the sound streams this pass (None outside it)
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn gone(game: &(String, u32), flat: &Option<Option<(String, u32, String)>>, pid_alive: impl Fn(u32) -> bool) -> bool {
    match flat {
        Some(now) => now.as_ref().map(|n| &n.0) != Some(&game.0),
        None => !pid_alive(game.1),
    }
}

/// the cloud loop syncs now: asked to (at most every 30 s), else every 5 min, or every half hour when nobody can see it and nothing waits
pub fn sync_due(soon: bool, since: u64, rests: bool) -> bool {
    since >= if rests { 1800 } else { 300 } || soon && since >= 30
}

/// When the clip saved last can go up (0 = none). The round takes no clip younger than 20 s: asked for right after the save, it left the clip
/// for the next round, up to 5 minutes later.
static CLIP_AT: AtomicU64 = AtomicU64::new(0);
fn secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
pub fn clip_saved(cloud_upload: &str) {
    if save_goes_up(cloud_upload, echo_core::recorder::gamenow::runs()) {
        CLIP_AT.store(secs() + 25, Ordering::Relaxed);
    }
}
/// "game": the clips saved while it ran can go up now. For 15 s the round still takes the game for running, and a clip has to be 20 s old: asked
/// for at once it sent nothing.
pub fn game_closed(cloud_upload: &str) {
    if cloud_upload == "game" {
        CLIP_AT.store(secs() + 45, Ordering::Relaxed);
    }
}
pub fn clip_waits() -> bool {
    let at = CLIP_AT.load(Ordering::Relaxed);
    at > 0 && secs() >= at
}
pub fn clip_taken() {
    CLIP_AT.store(0, Ordering::Relaxed);
}

/// A new clip goes up by itself: "all" does it at once, "game" once no game runs. Else a save doesn't have the whole cloud listed
fn save_goes_up(cloud_upload: &str, game: bool) -> bool {
    cloud_upload == "all" || cloud_upload == "game" && !game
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
        assert!(!sync_due(true, 10, false), "asked 10 s after the last one: waits");
        assert!(sync_due(true, 30, false) && sync_due(true, 30, true));
        assert!(!sync_due(false, 299, false));
        assert!(sync_due(false, 300, false));
        assert!(!sync_due(false, 300, true) && sync_due(false, 1800, true), "in the tray with nothing to do");
    }

    #[test]
    fn a_game_that_closes_sends_its_clips_a_little_later() {
        clip_taken();
        game_closed("favs");
        assert_eq!(CLIP_AT.load(Ordering::Relaxed), 0);
        game_closed("game");
        let wait = CLIP_AT.load(Ordering::Relaxed) - secs();
        assert!((36..=45).contains(&wait) && !clip_waits(), "past the 15 s the game still counts and the 20 s a clip waits");
        clip_taken();
    }

    #[test]
    fn a_save_asks_the_cloud_only_when_the_clip_goes_up() {
        assert!(save_goes_up("all", true) && save_goes_up("game", false));
        assert!(!save_goes_up("game", true) && !save_goes_up("favs", false) && !save_goes_up("off", false));
    }
}
