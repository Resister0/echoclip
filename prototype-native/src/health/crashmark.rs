//! After a crash, Echo's next update check says so once ("cr=1", no ID), so echoclip.link can count how many PCs each
//! version crashed on and warn when a new version is worse (the crash-free rate per version). The panic hook leaves
//! a small file; the update check takes it away. Nothing is sent when the anonymous numbers are off in Settings > App Settings.
//! Also here: `off()` - a feature the server switched off (its update answer's "flags" list, see autoclip::set_flags).
use std::path::{Path, PathBuf};

fn mark_file() -> PathBuf {
    echo_core::recorder::app_dir_pub().join("crashed")
}

/// the panic hook: leave the mark (quietly - Echo is already going down). `ver` = the version that crashed, None = not known
pub fn mark(ver: Option<&str>) {
    let _ = std::fs::write(mark_file(), ver.unwrap_or("1"));
}

/// for the update check: what goes along once after a crash ("" = nothing) when the numbers may be sent; the mark goes either way
pub fn take(numbers_on: bool) -> String {
    take_from(&mark_file(), numbers_on, &crate::lib_set::app_version())
}

/// the version goes along when another one crashed than the one that asks
fn take_from(f: &Path, numbers_on: bool, now: &str) -> String {
    let ver = std::fs::read_to_string(f).unwrap_or_default();
    if std::fs::remove_file(f).is_err() || !numbers_on {
        return String::new();
    }
    let ver = ver.trim();
    if ver != now && crate::errsend::is_version(ver) { format!("&cr=1&cv={ver}") } else { "&cr=1".into() }
}

// 16 Dec 2026: a version that dies in its first seconds (a panic before the 30 s update check, or a crash in a
// library the panic hook never sees) could never ask for the version that fixes it. Echo leaves a "starting" file when
// it takes the recorder lock and removes it after a minute (or at a clean quit): a file already there at the next start
// = that start never got that far. One such start makes the first update check come at once; two in a row (a crash
// loop) install a newer version without waiting for a click (setup.rs).
// 24 Dec 2026: a PC that is shut down within a minute of signing in, twice in a row, looked like that loop too, and Echo installed an
// update nobody had asked for. The file says now which sign-in it was: one from another sign-in only counts next to a crash's own mark.
fn start_file() -> PathBuf {
    echo_core::recorder::app_dir_pub().join("starting")
}
static UNFINISHED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// this copy wrote the file (it holds the recorder lock); a second window leaves the running Echo's file alone
static MINE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// the starts in a row that count as a crash loop, and whether Echo's own crash mark was there
static LOOP: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static CRASHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// so many are one
const LOOPS: u32 = 2;

struct Starts {
    /// starts in a row that never reached a minute
    unfinished: u32,
    /// how many of them Echo itself is to blame for
    looped: u32,
    /// the file's new text
    text: String,
}

/// From the file's old text (None = no file). `sign_in` = this sign-in's own name, "" = not known, `crashed` = the last run left the mark
/// of a crash. Older Echos wrote the number alone: it counts as before.
fn next_count(old: Option<&str>, sign_in: &str, crashed: bool) -> Starts {
    let mut parts = old.unwrap_or_default().split_whitespace();
    let n = old.map_or(0, |_| parts.next().and_then(|t| t.parse::<u32>().ok()).unwrap_or(1).max(1));
    let other = parts.next().is_some_and(|s| !sign_in.is_empty() && s != sign_in);
    let looped = if other && !crashed { 0 } else { n };
    Starts { unfinished: n, looped, text: format!("{} {sign_in}", looped.saturating_add(1).min(99)).trim_end().to_string() }
}

/// This sign-in's own name: signing out, a restart and Windows' fast startup all give a new one
fn sign_in() -> String {
    #[cfg(windows)]
    return echo_core::winutil::logon_id().map(|i| format!("{i:x}")).unwrap_or_default();
    #[cfg(not(windows))]
    {
        let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap_or_default();
        let boot = boot.trim();
        if boot.is_empty() { String::new() } else { format!("{boot}-{}", std::env::var("XDG_SESSION_ID").unwrap_or_default()) }
    }
}

/// rec_core::wire, once this Echo holds the recorder lock
pub fn starting() {
    let f = start_file();
    let old = std::fs::read_to_string(&f).ok();
    let crashed = mark_file().exists();
    let s = next_count(old.as_deref(), &sign_in(), crashed);
    let n = s.unfinished;
    UNFINISHED.store(n, std::sync::atomic::Ordering::Relaxed);
    LOOP.store(s.looped, std::sync::atomic::Ordering::Relaxed);
    CRASHED.store(crashed, std::sync::atomic::Ordering::Relaxed);
    MINE.store(std::fs::write(&f, s.text).is_ok(), std::sync::atomic::Ordering::Relaxed);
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

/// Echo keeps ending in its first minute, by its own fault as far as I can tell
pub fn crash_loop() -> bool {
    LOOP.load(std::sync::atomic::Ordering::Relaxed) >= LOOPS
}

/// ... and this start is still in that minute
pub fn looping() -> bool {
    crash_loop() && MINE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Install a newer version without a click? Somebody who switched automatic updates off gets the card and the tray's offer like always,
/// unless Echo's own mark says that it crashed
pub fn needs_newer(automatic: bool) -> bool {
    by_itself(LOOP.load(std::sync::atomic::Ordering::Relaxed), automatic, CRASHED.load(std::sync::atomic::Ordering::Relaxed))
}

fn by_itself(looped: u32, automatic: bool, crashed: bool) -> bool {
    looped >= LOOPS && (automatic || crashed)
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
        let take = |on| take_from(&f, on, "2.0.70");
        assert_eq!(take(true), "");
        for (mark, sent) in [("1", "&cr=1"), ("2.0.70", "&cr=1"), ("2.0.69", "&cr=1&cv=2.0.69"), ("2.0.69-beta.1\n", "&cr=1&cv=2.0.69-beta.1"), ("x&y=1", "&cr=1")] {
            std::fs::write(&f, mark).unwrap();
            assert_eq!(take(true), sent, "{mark}");
            assert_eq!(take(true), "");
        }
        std::fs::write(&f, b"1").unwrap();
        assert_eq!(take(false), "");
        assert!(!f.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn starts_that_never_reached_a_minute_are_counted() {
        let next = |old: Option<&str>| {
            let s = next_count(old, "", false);
            assert_eq!(s.unfinished, s.looped);
            (s.unfinished, s.text)
        };
        assert_eq!(next(None), (0, "1".to_string()), "no file: the last start ended well");
        assert_eq!(next(Some("1")), (1, "2".to_string()));
        assert_eq!(next(Some("2\n")), (2, "3".to_string()));
        assert_eq!(next(Some("")), (1, "2".to_string()), "an empty or broken file still means one");
        assert_eq!(next(Some("x")), (1, "2".to_string()));
        assert_eq!(next(Some("99")), (99, "99".to_string()), "it stops counting");
    }

    #[test]
    fn a_pc_shut_down_right_after_signing_in_is_no_crash_loop() {
        let go = |old: &str, sign_in: &str, crashed: bool| {
            let s = next_count(Some(old), sign_in, crashed);
            (s.unfinished, s.looped, s.text)
        };
        assert_eq!(go("1 a", "b", false), (1, 0, "1 b".into()), "asks for updates early, but counts from the start");
        assert_eq!(go("1 b", "c", false), (1, 0, "1 c".into()), "however often");
        assert_eq!(go("2 a", "a", false), (2, 2, "3 a".into()), "three starts within one sign-in: Echo's fault");
        assert_eq!(go("2 a", "b", true), (2, 2, "3 b".into()), "another sign-in, and Echo's own crash mark");
        assert_eq!(go("2", "b", false), (2, 2, "3 b".into()), "written by an older Echo");
        assert_eq!(go("2 a", "", false), (2, 2, "3".into()), "the sign-in isn't known: as before");
        assert!(!sign_in().contains(char::is_whitespace));
    }

    #[test]
    fn with_updates_off_only_a_crash_installs_by_itself() {
        assert!(!by_itself(2, false, false), "updates are off, and nothing says that Echo crashed");
        assert!(by_itself(2, false, true), "Echo's own crash mark");
        assert!(by_itself(2, true, false));
        assert!(!by_itself(1, true, true) && !by_itself(0, true, true), "one start isn't a loop");
    }

    #[test]
    fn off_switch_names() {
        assert_eq!(off_name("smart_bitrate"), "off:smart_bitrate");
    }
}
