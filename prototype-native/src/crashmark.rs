//! After a crash, Echo's next update check says so once ("cr=1", no ID), so echoclip.link can count how many PCs each
//! version crashed on and warn when a new version is worse (the crash-free rate per version). The panic hook leaves
//! a small file; the update check takes it away. Nothing is sent when the anonymous numbers are off in Settings > About.
//! Also here: `off()` - a feature the server switched off (its update answer's "flags" list, see autoclip::set_flags).
use std::path::{Path, PathBuf};

fn mark_file() -> PathBuf {
    echo_core::recorder::app_dir_pub().join("crashed")
}

/// the panic hook: leave the mark (quietly - Echo is already going down)
pub fn mark() {
    let _ = std::fs::write(mark_file(), b"1");
}

/// for the update check: true once after a crash when the numbers may be sent; the mark goes either way
pub fn take(numbers_on: bool) -> bool {
    take_from(&mark_file(), numbers_on)
}

fn take_from(f: &Path, numbers_on: bool) -> bool {
    std::fs::remove_file(f).is_ok() && numbers_on
}

// 16 Dec 2026: a version that dies in its first seconds (a panic before the 30 s update check, or a crash in a
// library the panic hook never sees) could never ask for the version that fixes it. Echo leaves a "starting" file when
// it takes the recorder lock and removes it after a minute (or at a clean quit): a file already there at the next start
// = that start never got that far. One such start makes the first update check come at once; two in a row (a crash
// loop) install a newer version without waiting for a click (setup.rs).
fn start_file() -> PathBuf {
    echo_core::recorder::app_dir_pub().join("starting")
}
static UNFINISHED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// this copy wrote the file (it holds the recorder lock); a second window leaves the running Echo's file alone
static MINE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// how many starts in a row never reached a minute, from the file's old text (None = no file); and the file's new text
fn next_count(old: Option<&str>) -> (u32, String) {
    let n = old.map_or(0, |t| t.trim().parse::<u32>().unwrap_or(1).max(1));
    (n, (n.saturating_add(1)).min(99).to_string())
}

/// rec_core::wire, once this Echo holds the recorder lock
pub fn starting() {
    let f = start_file();
    let old = std::fs::read_to_string(&f).ok();
    let (n, new) = next_count(old.as_deref());
    UNFINISHED.store(n, std::sync::atomic::Ordering::Relaxed);
    MINE.store(std::fs::write(&f, new).is_ok(), std::sync::atomic::Ordering::Relaxed);
    if n > 0 {
        echo_core::recorder::log_line(&format!("start: the last {n} start(s) ended within a minute - asking for updates at once"));
    }
}

/// a minute passed, or Echo quits on purpose (a quit, an update restart)
pub fn start_done() {
    if MINE.swap(false, std::sync::atomic::Ordering::Relaxed) {
        let _ = std::fs::remove_file(start_file());
    }
}

/// starts in a row before this one that ended within their first minute
pub fn unfinished() -> u32 {
    UNFINISHED.load(std::sync::atomic::Ordering::Relaxed)
}

/// this start is one of a row that all ended within their first minute, and it's still in that minute
pub fn looping() -> bool {
    unfinished() >= 2 && MINE.load(std::sync::atomic::Ordering::Relaxed)
}

/// the flag name that switches a feature off on the server: "off:<feature>" (any version) - the server also knows
/// "off:<feature>@<version>" and sends it as the plain name to that version only
fn off_name(feature: &str) -> String {
    format!("off:{feature}")
}

/// has the server switched this feature off? A new risky feature checks this where it starts, so a bad one can be
/// stopped from the admin page within minutes, without a new version.
pub fn off(feature: &str) -> bool {
    crate::autoclip::allowed(&off_name(feature))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_is_told_once_and_only_with_numbers_on() {
        let d = std::env::temp_dir().join(format!("echo_crashmark_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("crashed");
        assert!(!take_from(&f, true));
        std::fs::write(&f, b"1").unwrap();
        assert!(take_from(&f, true));
        assert!(!take_from(&f, true));
        std::fs::write(&f, b"1").unwrap();
        assert!(!take_from(&f, false));
        assert!(!f.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn starts_that_never_reached_a_minute_are_counted() {
        assert_eq!(next_count(None), (0, "1".to_string()), "no file: the last start ended well");
        assert_eq!(next_count(Some("1")), (1, "2".to_string()));
        assert_eq!(next_count(Some("2\n")), (2, "3".to_string()));
        assert_eq!(next_count(Some("")), (1, "2".to_string()), "an empty or broken file still means one");
        assert_eq!(next_count(Some("x")), (1, "2".to_string()));
        assert_eq!(next_count(Some("99")), (99, "99".to_string()), "it stops counting");
    }

    #[test]
    fn off_switch_names() {
        assert_eq!(off_name("smart_bitrate"), "off:smart_bitrate");
    }
}
