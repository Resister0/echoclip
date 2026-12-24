//! Where each app track (Game / Voice chat / Browser / Music) plays: on the recorded default output device, or on
//! another one - then the mix doesn't have it and a saved clip mixes its own track in (18 Nov 2026). Moved out of
//! audio.rs on 16 Dec 2026.

use std::sync::atomic::{AtomicU64, Ordering};

/// 18 Nov 2026: when each app (Game/Discord/Browser/Music) was last heard on ANOTHER output device than the
/// recorded default one / on the recorded one (now_ms, 0 = never; app_supervisor, Windows). Latest says "another"
/// = the "everything" mix doesn't have it, so saving a clip mixes its own track into the mix (join) - for the
/// WHOLE clip, and the recording itself does no extra work.
static OFF_AT: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

static ON_AT: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// Notes where an app track plays, with a log line when that changes.
#[allow(dead_code)]
pub(super) fn set_app_device(k: usize, off: bool, now: u64) {
    let was = OFF_AT[k].load(Ordering::Relaxed) > ON_AT[k].load(Ordering::Relaxed);
    (if off { &OFF_AT[k] } else { &ON_AT[k] }).store(now, Ordering::Relaxed);
    if was != off {
        super::log_later(&format!("audio: {} plays to {} - {}", super::audio::APP_TRACKS[k],
            if off { "another output device than the recorded default" } else { "the recorded default device" },
            if off { "saved clips mix its track in" } else { "the mix has it already" }));
    }
}

/// never heard yet (look at the audio sessions right away)
#[allow(dead_code)]
pub(super) fn unknown(k: usize) -> bool {
    OFF_AT[k].load(Ordering::Relaxed) == 0 && ON_AT[k].load(Ordering::Relaxed) == 0
}

/// clip track numbers (a:3 game .. a:6 music) last heard on another device
pub(super) fn off_tracks() -> Vec<u32> {
    (0..4).filter(|&k| OFF_AT[k].load(Ordering::Relaxed) > ON_AT[k].load(Ordering::Relaxed)).map(|k| 3 + k as u32).collect()
}

/// Voice chat is "by app" again: forget where the voice device played. Linux never set ON_AT again, so every save went
/// on mixing the Voice chat track into the mix - Discord twice, louder, until Echo restarted (16 Dec 2026, bug hunt
/// R10). Windows' supervisor finds out again within ~2 s (an unknown place is looked at right away).
pub(super) fn forget_voice_device() {
    OFF_AT[1].store(0, Ordering::Relaxed);
    ON_AT[1].store(0, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_back_to_by_app_stops_the_extra_mix() {
        // the voice device played elsewhere (set directly: set_app_device writes the real recorder log)
        OFF_AT[1].store(5, Ordering::Relaxed);
        assert!(off_tracks().contains(&4));
        forget_voice_device();
        assert!(!off_tracks().contains(&4), "by app again: track 4 isn't mixed in twice");
        assert!(unknown(1));
    }
}
