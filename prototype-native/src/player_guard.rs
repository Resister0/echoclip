//! Echo closed by itself while the player opened a clip (15 Dec 2026, Discord report: Fedora KDE laptop, Intel UHD with
//! no H.264 in its video driver + an RTX 3050 without a screen). Home's player opens the newest clip at start and after
//! every save, so with clips in the folder Echo went down each time, before a line could be logged - a crash inside the
//! video decoder or the graphics driver, not in Echo's code (a panic leaves crashmark's file). Here: a small file says
//! "a clip is opening" until its first picture is drawn. Found at the next start = Echo died during that, and from then
//! on clips play without hardware decoding (mpv `hwdec=no`, the processor decodes; a 1080p clip is light for any CPU).
//!
//! When it switches (STANDARDS K7):
//! - proof only: Echo's process ended between handing mpv a file and drawing its first picture. A normal close in that
//!   moment (well under a second) is the one other way to leave the file; that costs hardware decoding until the next
//!   version, never a clip
//! - nobody else: a PC whose clips open normally never keeps the file; ECHO_HWDEC set by hand wins
//! - no side effects: software decoding uses some more CPU while a clip plays, nothing while recording
//! - logged at the start it happens; lasts until Echo's version changes (a new version tries hardware again); server
//!   switch `off:player_guard`

use std::path::{Path, PathBuf};

fn dir() -> PathBuf {
    echo_core::recorder::app_dir_pub()
}

/// What hardware decoding this run's player starts with. `asked` = ECHO_HWDEC; `default` = Echo's usual choice.
/// Returns (hwdec, a log line to write once when it changed).
pub fn start_hwdec(asked: Option<String>, default: &str) -> (String, Option<String>) {
    if let Some(h) = asked {
        return (h, None);
    }
    let off = crate::crashmark::off("player_guard");
    decide(&dir(), &crate::lib_set::app_version(), off, default)
}

fn decide(dir: &Path, version: &str, off: bool, default: &str) -> (String, Option<String>) {
    let (mark, safe) = (dir.join("player-opening"), dir.join("player-software"));
    let crashed = std::fs::remove_file(&mark).is_ok();
    if off {
        let _ = std::fs::remove_file(&safe);
        return (default.into(), None);
    }
    if crashed {
        let _ = std::fs::write(&safe, version);
        return ("no".into(), Some("player: Echo closed while a clip was opening last time - clips play without hardware decoding now (until the next version)".into()));
    }
    match std::fs::read_to_string(&safe) {
        Ok(v) if v.trim() == version => ("no".into(), Some("player: clips play without hardware decoding (Echo closed while one opened before)".into())),
        Ok(_) => {
            let _ = std::fs::remove_file(&safe); // a new version tries hardware decoding again
            (default.into(), None)
        }
        Err(_) => (default.into(), None),
    }
}

/// right before mpv gets a file to decode with hardware (`hwdec` "no" = nothing to guard)
pub fn opening(hwdec: &str) {
    if hwdec != "no" {
        let _ = std::fs::write(dir().join("player-opening"), b"1");
    }
}

/// its first picture is drawn
pub fn shown() {
    let _ = std::fs::remove_file(dir().join("player-opening"));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("echo_player_guard_{n}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_normal_pc_keeps_hardware_decoding() {
        let d = tmp("normal");
        assert_eq!(decide(&d, "2.0.57", false, "auto-safe"), ("auto-safe".into(), None));
        // a clip opened and showed its picture: nothing left behind
        std::fs::write(d.join("player-opening"), b"1").unwrap();
        std::fs::remove_file(d.join("player-opening")).unwrap();
        assert_eq!(decide(&d, "2.0.57", false, "auto-safe").0, "auto-safe");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_crash_while_opening_switches_to_software_until_the_next_version() {
        let d = tmp("crash");
        std::fs::write(d.join("player-opening"), b"1").unwrap();
        let (h, line) = decide(&d, "2.0.57", false, "auto-safe");
        assert_eq!(h, "no");
        assert!(line.is_some());
        assert_eq!(decide(&d, "2.0.57", false, "auto-safe").0, "no", "the next starts too");
        assert_eq!(decide(&d, "2.0.58", false, "auto-safe").0, "auto-safe", "a new version tries hardware again");
        assert_eq!(decide(&d, "2.0.58", false, "auto-safe").0, "auto-safe");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_server_switch_undoes_it() {
        let d = tmp("off");
        std::fs::write(d.join("player-opening"), b"1").unwrap();
        assert_eq!(decide(&d, "2.0.57", true, "auto-safe").0, "auto-safe");
        std::fs::write(d.join("player-software"), "2.0.57").unwrap();
        assert_eq!(decide(&d, "2.0.57", true, "auto-safe").0, "auto-safe");
        assert!(!d.join("player-software").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
