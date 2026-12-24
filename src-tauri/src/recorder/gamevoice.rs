//! A game that plays its own voice chat to the chosen Voice chat device (15 Dec 2026, GitHub #7: Fortnite's voice chat
//! set to Elgato Wave Link's "Voice chat" channel, game sound on its "Game" channel). Windows records the Game track
//! from the game's process, which is everything it plays on every device, its voice chat too; the Voice chat device has
//! that voice as well. "Mix contains: Only the apps below" added both = the voice twice. While that is seen, the mix
//! takes the game from the desktop device instead (here Wave Link's Game channel = the game alone). The Game track
//! itself stays as it is. Server switch `off:game_desktop`.
//!
//! When it switches (STANDARDS K7):
//! - proof only: the game has a sound session PLAYING on the voice device and one on the desktop device, both seen by
//!   Windows (audio_sessions); a quiet game keeps its last answer, a closed game ends it
//! - only with a Voice chat device AND a chosen desktop device that isn't the voice one. Who else could meet that:
//!   SteelSeries Sonar (Gaming + Chat channels) and VoiceMeeter set up the same way - the same fix holds; nobody on
//!   the system default (the default carries notifications and everything else, which "only the apps below" leaves
//!   out), nobody without a voice device, nobody on "Everything on the PC" (the mix is the desktop device there anyway)
//! - nothing else changes: no new capture, no extra CPU, no dialog; only which buffer the mix adds

use std::sync::atomic::{AtomicBool, Ordering};

/// set from the server switch `off:game_desktop` (rec_core.rs)
pub static GAME_DESKTOP_OFF: AtomicBool = AtomicBool::new(false);

/// the mix takes the game from the desktop device right now
static FROM_DESKTOP: AtomicBool = AtomicBool::new(false);

pub(super) fn from_desktop() -> bool {
    FROM_DESKTOP.load(Ordering::Relaxed) && !GAME_DESKTOP_OFF.load(Ordering::Relaxed)
}

/// What the game was seen doing this round: playing on the voice device, on the desktop device (None = not heard).
#[allow(dead_code)] // read on Windows only
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Seen {
    pub on_voice: bool,
    pub on_desktop: bool,
}

/// the Game part of the "only these apps" mix: from the desktop device it still takes the Game volume - the slider did
/// nothing there (16 Dec 2026, bug hunt R19). `desktop` already has the desktop volume, `game` the game's own.
#[inline]
pub(super) fn game_sample(desktop: f32, game: f32, from_desktop: bool, game_vol: f32) -> f32 {
    if from_desktop { desktop * game_vol } else { game }
}

/// The answer for this round. `desktop` / `voice` = the chosen devices ("" = default / by app), `game` = a game is open,
/// `seen` = its sessions now (None = it plays nothing right now), `last` = the answer so far.
#[allow(dead_code)]
pub(super) fn decide(desktop: &str, voice: &str, game: bool, seen: Option<Seen>, last: bool) -> bool {
    if desktop.is_empty() || voice.is_empty() || desktop == voice || !game {
        return false;
    }
    match seen {
        Some(s) => s.on_voice && s.on_desktop,
        None => last, // a quiet moment proves nothing either way
    }
}

/// One look (app_supervisor, every ~6 s): `tree` = the game's processes ([] = no game), `seen` = audio_sessions'
/// (process, on the desktop device). Logs each change once.
#[cfg(windows)]
pub(super) fn watch(tree: &[u32], seen: &[(u32, bool)]) {
    let (desktop, voice) = (super::outdev::desktop(), super::outdev::voice());
    let mut now = None;
    if !tree.is_empty() && !voice.is_empty() && !desktop.is_empty() {
        let on_voice = crate::winutil::sessions_on(&voice).unwrap_or_default().iter().any(|p| tree.contains(p));
        let on_desktop = seen.iter().any(|(p, d)| *d && tree.contains(p));
        if on_voice || on_desktop {
            now = Some(Seen { on_voice, on_desktop });
        }
    }
    let was = FROM_DESKTOP.load(Ordering::Relaxed);
    let is = decide(&desktop, &voice, !tree.is_empty(), now, was);
    if is != was {
        FROM_DESKTOP.store(is, Ordering::Relaxed);
        super::log_later(&if is {
            format!("audio: the game also plays on the voice chat device - the mix takes the game from {desktop} (its voice is on the Voice chat track)")
        } else {
            "audio: the mix takes the game from the Game track again".to_string()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_volume_applies_from_the_desktop_device() {
        assert_eq!(super::game_sample(0.5, 0.2, true, 0.5), 0.25, "the Game slider at 50 %");
        assert_eq!(super::game_sample(0.5, 0.2, false, 0.5), 0.2, "its own track has the volume already");
    }

    const GAME: &str = "Game (Elgato Virtual Audio)";
    const VOICE: &str = "Voice chat (Elgato Virtual Audio)";

    #[test]
    fn switches_when_the_game_plays_on_both_devices() {
        let both = Some(Seen { on_voice: true, on_desktop: true });
        assert!(decide(GAME, VOICE, true, both, false));
    }

    #[test]
    fn stays_put_for_every_other_setup() {
        let both = Some(Seen { on_voice: true, on_desktop: true });
        assert!(!decide("", VOICE, true, both, false), "desktop on the system default: it has everything else too");
        assert!(!decide(GAME, "", true, both, false), "voice chat by app");
        assert!(!decide(VOICE, VOICE, true, both, false), "voice on the desktop device");
        assert!(!decide(GAME, VOICE, false, both, true), "the game closed");
        assert!(!decide(GAME, VOICE, true, Some(Seen { on_voice: false, on_desktop: true }), true), "its voice went elsewhere");
        assert!(!decide(GAME, VOICE, true, Some(Seen { on_voice: true, on_desktop: false }), false), "the game plays only on the voice device");
    }

    #[test]
    fn a_quiet_game_keeps_its_last_answer() {
        assert!(decide(GAME, VOICE, true, None, true));
        assert!(!decide(GAME, VOICE, true, None, false));
    }

    #[test]
    fn the_server_switch_turns_it_off() {
        FROM_DESKTOP.store(true, Ordering::Relaxed);
        GAME_DESKTOP_OFF.store(true, Ordering::Relaxed);
        assert!(!from_desktop());
        GAME_DESKTOP_OFF.store(false, Ordering::Relaxed);
        assert!(from_desktop());
        FROM_DESKTOP.store(false, Ordering::Relaxed);
    }
}
