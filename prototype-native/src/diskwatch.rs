//! Watches the room on the replay buffer's drive and the clips folder's drive (once a minute, its own thread) and
//! keeps the warning text for the status card (rec_core.rs draws it). The numbers: echo_core::diskcheck.

use crate::rec_core::rec;
use std::sync::Mutex;
use std::time::Duration;

static WARN: Mutex<String> = Mutex::new(String::new());

/// The warning to show ("" = enough room)
pub fn current() -> String {
    WARN.lock().map(|w| w.clone()).unwrap_or_default()
}

/// The first part, for the popup and the status card's small line: "Drive C: is full"
pub fn headline(w: &str) -> String {
    w.split(" (").next().unwrap_or(w).trim().to_string()
}

/// The folder itself, or the nearest one above it that exists (the buffer folder is only made when recording
/// starts, and df can't tell the room of a folder that isn't there)
fn existing(p: &std::path::Path) -> std::path::PathBuf {
    p.ancestors().find(|a| a.exists()).unwrap_or(p).to_path_buf()
}

/// Starts the watcher (once, from rec_core::wire)
pub fn start() {
    std::thread::spawn(|| {
        // the recorder settles first (its folders are made at start)
        std::thread::sleep(Duration::from_secs(20));
        loop {
            check();
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}

fn check() {
    use echo_core::diskcheck::*;
    use echo_core::recorder::free_space;
    let Some(r) = rec() else { return };
    let cfg = r.settings();
    let (buf, clips) = (r.buf_dir(), r.clips_dir());
    let (Some(buf_free), Some(clips_free)) = (free_space(&existing(&buf)), free_space(&existing(&clips))) else { return };
    let (bs, cs) = (buf.to_string_lossy().into_owned(), clips.to_string_lossy().into_owned());
    let (secs, tracks) = (cfg.buffer_seconds(), if cfg.app_tracks { 7 } else { 3 });
    let other = if same_drive(&bs, &cs, buf_free, clips_free) { None } else { Some(clips_free) };
    // what the buffer holds is its own room, or the warning came once it had filled up and went with every restart. A buffer
    // in memory needs none, unless memory ran low (its pieces go to the drive, or would if that had room) or was refused
    let there = on_drive(&buf);
    let memory = cfg.buffer_in == "memory" && !echo_core::recorder::membuf::wants_drive(&buf).unwrap_or(there > 0);
    let need = if memory { 0 } else { buffer_need(secs, cfg.bitrate_mbps, tracks, &cfg.codec) };
    let w = warning(&drive_name(&bs, "The replay buffer's drive"), buf_free + there, need, save_need(secs, cfg.bitrate_mbps, tracks), other, &drive_name(&cs, "The drive with your clips"))
        .unwrap_or_default();
    if recorder_drive_stops(&cfg, buffer_need(secs, cfg.bitrate_mbps, tracks, &cfg.codec)) {
        crate::popup::show("Your drive keeps stopping for seconds", "Settings › Quality: keep the replay buffer in memory", false, "");
    }
    if let Some(why) = echo_core::bufplace::news() {
        crate::popup::show("The replay buffer is in its usual folder", why.text(), false, "");
    }
    let old = std::mem::replace(&mut *WARN.lock().unwrap_or_else(|e| e.into_inner()), w.clone());
    if old != w {
        echo_core::recorder::log_line(&format!("disk: {}", if w.is_empty() { "enough room again".to_string() } else { w.clone() }));
        if !w.is_empty() {
            // once when it starts - the status card keeps saying it (the popup stays away from exclusive fullscreen games)
            crate::popup::show("Running out of space", &headline(&w), false, "");
        }
    }
}

/// The drive stood still three times in an hour while Echo wrote its buffer there (drivestop.rs), and this PC has the
/// memory to spare: worth a word, once. Echo doesn't switch by itself, it would take that memory without asking.
fn recorder_drive_stops(cfg: &echo_core::settings::Settings, need: u64) -> bool {
    use echo_core::recorder::membuf;
    let room = membuf::ram().is_some_and(|(total, free)| has_room(need, total, free));
    cfg.buffer_in != "memory" && room && echo_core::recorder::drivestop::hint_due()
}

/// memory for the buffer now, not only on paper: 3 GB stay free (below that the buffer goes back to the drive)
fn has_room(need: u64, total: u64, free: u64) -> bool {
    echo_core::recorder::membuf::fits(need, total) && free >= need + 3 * 1024 * 1024 * 1024
}

#[cfg(test)]
mod tests {
    #[test]
    fn memory_is_only_suggested_when_there_is_some() {
        let gb = 1024 * 1024 * 1024u64;
        assert!(super::has_room(gb, 16 * gb, 5 * gb));
        assert!(!super::has_room(gb, 16 * gb, 3 * gb), "a game fills it");
        assert!(!super::has_room(gb, 4 * gb, 4 * gb), "a small PC");
    }

    #[test]
    fn a_missing_folder_asks_the_one_above() {
        let tmp = std::env::temp_dir();
        assert_eq!(super::existing(&tmp.join("no-such-folder-here/deeper")), tmp);
    }

    #[test]
    fn the_headline() {
        assert_eq!(super::headline("Drive C: is full (1.0 GB free) - Echo needs about 2.0 GB"), "Drive C: is full");
        assert_eq!(super::headline(""), "");
    }
}
