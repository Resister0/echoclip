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
    let (buf, clips) = (r.buf_dir.clone(), r.clips_dir());
    let (Some(buf_free), Some(clips_free)) = (free_space(&existing(&buf)), free_space(&existing(&clips))) else { return };
    let (bs, cs) = (buf.to_string_lossy().into_owned(), clips.to_string_lossy().into_owned());
    let need = buffer_need(cfg.buffer_seconds(), cfg.bitrate_mbps, if cfg.app_tracks { 7 } else { 3 });
    let other = if same_drive(&bs, &cs, buf_free, clips_free) { None } else { Some(clips_free) };
    let w = warning(&drive_name(&bs, "The replay buffer's drive"), buf_free, need, other, &drive_name(&cs, "The drive with your clips"))
        .unwrap_or_default();
    let old = std::mem::replace(&mut *WARN.lock().unwrap_or_else(|e| e.into_inner()), w.clone());
    if old != w {
        echo_core::recorder::log_line(&format!("disk: {}", if w.is_empty() { "enough room again".to_string() } else { w.clone() }));
        if !w.is_empty() {
            // once when it starts - the status card keeps saying it (the popup stays away from exclusive fullscreen games)
            crate::popup::show("Running out of space", &headline(&w), false, "");
        }
    }
}

#[cfg(test)]
mod tests {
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
