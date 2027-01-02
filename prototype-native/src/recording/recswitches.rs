//! The recorder's own copies of the server's switches (`off:<feature>`, crashmark.rs). echo-core can't ask the app's list, so each feature
//! there has a flag of its own, and this is the one place that sets them: at the start, when a setting changes, and when a new list comes
//! with the update check. The last one was missing until 24 Dec 2026: a feature switched off on the server went on in every Echo that sat
//! in the tray for days, also after the recorder had started again.
//!
//! Setting them while something records is safe: each is read when a recorder starts, or for one look at a time. `off:x11_keys` isn't
//! here, since the keys read it only once, when they start (rec_core.rs).

use std::sync::atomic::{AtomicBool, Ordering};

fn list() -> Vec<(&'static str, &'static AtomicBool)> {
    use echo_core::recorder as r;
    #[allow(unused_mut)]
    let mut l: Vec<(&'static str, &'static AtomicBool)> = vec![
        ("loose_keys", &echo_core::hotmatch::LOOSE_OFF), // a save key with Shift held for sprinting doesn't count (hotmatch.rs)
        ("key_backup", &echo_core::hotmatch::BACKUP_OFF), // presses Windows' keyboard hook never got are lost (hotkey.rs)
        ("mic_voice", &r::MIC_VOICE_OFF),               // the second mic stream when the first gives only zeros
        ("game_desktop", &r::GAME_DESKTOP_OFF),         // GitHub #7 (gamevoice.rs)
        ("exact_cfr", &r::EXACT_CFR_OFF),               // saves keep the captured picture times (save.rs)
        ("side_write", &r::sidewrite::OFF),             // a clip ffmpeg may not write isn't tried beside the buffer (sidewrite.rs)
        ("keep_refused", &r::keptclips::OFF),           // a clip for a folder Echo may not write into is lost (keptclips.rs)
        ("own_sound_out", &r::ownsound::OFF),           // Echo's own sounds stay in clips
        ("popup_mark", &echo_core::popupmark::OFF),     // the popup is marked once and not looked for in the picture
        ("after_game", &r::aftergame::OFF),             // no clip after the game closed
        ("keep_buffer", &r::oldruns::OFF),              // a restart of the recorder empties the buffer
        ("ram_buffer", &r::membuf::OFF),                // the buffer goes to the drive
        ("buffer_drive", &echo_core::bufplace::OFF),    // the buffer goes to the usual folder, whatever drive is picked
        ("drive_check", &r::drivestop::OFF),            // times the drive while ffmpeg stands still
        ("drive_wait", &r::drivewait::OFF),             // the recorder waits for a drive that stands still
        ("encoder_shutdown", &echo_core::encshut::OFF), // the graphics encoder is only let go of (encshut.rs)
        ("encoder_drain", &echo_core::encshut::DRAIN_OFF), // NVIDIA's ends like the others, its work isn't finished first (encshut.rs)
        ("encoder_light", &echo_core::enclight::OFF),   // NVIDIA's encoder keeps its own effort (enclight.rs)
        ("picture_queue", &echo_core::picqueue::OFF),   // pictures wait while ffmpeg stalls
        ("enc_skip", &r::ENC_SKIP_OFF),                 // a dead backup encoder is left out
        ("gpu_again", &r::gpuagain::OFF),               // back to the graphics card after a driver update
        ("sound_reopen", &r::reopen::OFF),              // a changed sound device restarts the recorder again
        ("call_keep", &r::callkeep::OFF),               // a muted call ends a minute after the microphone
        ("lock_wait", &echo_core::lockstart::OFF),      // a start behind the lock screen takes Windows' other capture
        ("fresh_output", &echo_core::capretry::OFF),    // a monitor that was away isn't looked for
        ("only_window", &r::wholewin::OFF),             // the desktop instead of a window that is gone, without a word
        ("handsfree_note", &r::handsfree::OFF),         // the notice about a Bluetooth headset in call quality
        ("enc_silent", &r::encsilent::OFF),             // a hanging graphics encoder restarts the recorder
        ("ts_learn", &r::TS_LEARN_OFF),                 // the learnt frame step (capture.rs)
        ("capture_times", &r::CAPTURE_TIMES_OFF),       // frames with their own time (framepipe.rs)
        ("gsr_qp", &echo_core::gsrqp::OFF),             // Linux, AMD: dark pictures keep their detail
        ("cloud_limit", &r::cloudlimit::OFF),           // no clip goes from the cloud by itself
        ("record_live", &r::liverec::OFF),              // a recording's file is put together after Stop, as before 2.0.70
        ("music_track", &r::nomusic::OFF),              // Echo Cloud copies have the mix alone
        ("mic_one", &r::micone::OFF),                   // a microphone with one channel goes through the noise filter once
        ("second_monitor", &r::second::OFF),            // no second file with another monitor
        ("game_first", &r::gamenow::OFF),               // copies, trims and exports run behind a game
        ("grab_lp", &echo_core::grablp::OFF),           // the X11 grab's low-power encoder
        ("own_colours", &echo_core::gpucolour::OFF),    // Windows: the driver's colours stay as they are (gpucolour.rs)
    ];
    #[cfg(target_os = "linux")]
    l.extend([
        ("gsr_times", &r::gsrtimes::OFF), // Linux: the pictures' own times, the sound starts with the first one
        ("x11_grab", &echo_core::linuxutil::X11GRAB_OFF), // the Flatpak's X11 grab
        ("x11_games", &r::X11_GAMES_OFF),                 // the Flatpak finds the game by the X11 window in front
    ]);
    l
}

pub fn set() {
    set_from(&crate::crashmark::off);
}

fn set_from(off: &dyn Fn(&str) -> bool) {
    for (name, copy) in list() {
        copy.store(off(name), Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_list_reaches_the_recorder_and_leaves_again() {
        let on = || list().iter().filter(|(_, c)| c.load(Ordering::Relaxed)).map(|(n, _)| *n).collect::<Vec<_>>();
        set_from(&|n| n == "enc_silent" || n == "capture_times");
        assert_eq!(on(), ["enc_silent", "capture_times"]);
        set_from(&|_| false);
        assert!(on().is_empty(), "taken off the list again: the feature is back");
    }

    /// without a setting saved and without a restart
    #[test]
    fn the_update_checks_list_is_taken_over_at_once() {
        let s = include_str!("autoclip/mod.rs");
        let f = &s[s.find("pub fn set_flags(").unwrap()..];
        assert!(f[..f.find("\n}").unwrap()].contains("crate::recswitches::set()"));
    }
}
