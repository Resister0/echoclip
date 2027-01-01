//! The monitor picked in Settings isn't there when the recorder starts: a DisplayPort monitor that needs a few seconds after the PC woke
//! up, a dock, a TV that's off at sign-in. The main monitor stands in for it, and until 24 Dec 2026 it did so for the rest of the
//! session, so every clip showed the wrong screen. Now I look for the picked one, every 15 s for five minutes and once a minute after
//! that, and the watch loop (rec_core.rs) starts the recorder again when it's there.
//!
//! That empties the replay buffer, so (STANDARDS K7):
//! - only while the stand-in is recorded: nobody without a picked monitor is ever looked at, nor anybody whose picked one was there;
//! - not while a game is open or a Record runs, and a clip that is being saved is waited for;
//! - once: when the picked one still isn't found after that start, I stop looking until a start finds it.
//!
//! A single game window, the Flatpak (the desktop's own dialog picks there) and a list of monitors that never came say nothing about it.

use super::log_line;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const SOON: Duration = Duration::from_secs(15);
const FOR: Duration = Duration::from_secs(5 * 60);
const LATER: Duration = Duration::from_secs(60);

struct Watch {
    /// the picked monitor another one stands in for
    missing: Option<String>,
    since: Option<Instant>,
    looked: Option<Instant>,
    /// the recorder was started again for this one
    tried: Option<String>,
}

static WATCH: Mutex<Watch> = Mutex::new(Watch { missing: None, since: None, looked: None, tried: None });

impl Watch {
    /// A start: `there` = the picked monitor is one of the list, None = can't tell. True = another one stands in from now on
    fn begin(&mut self, picked: &str, there: Option<bool>, now: Instant) -> bool {
        self.missing = None;
        if there == Some(true) {
            self.tried = None;
        }
        if picked.is_empty() || there != Some(false) || self.tried.as_deref() == Some(picked) {
            return false;
        }
        (self.missing, self.since, self.looked) = (Some(picked.into()), Some(now), Some(now));
        true
    }

    /// the monitor to look for now
    fn due(&mut self, now: Instant) -> Option<String> {
        let name = self.missing.clone()?;
        let over = |t: Option<Instant>| t.map_or(Duration::MAX, |t| now.saturating_duration_since(t));
        let pause = if over(self.since) < FOR { SOON } else { LATER };
        if over(self.looked) < pause {
            return None;
        }
        self.looked = Some(now);
        Some(name)
    }

    fn found(&mut self) {
        self.tried = self.missing.take();
    }
}

fn watch() -> std::sync::MutexGuard<'static, Watch> {
    WATCH.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn begin(picked: &str, there: Option<bool>) {
    if watch().begin(picked, there, Instant::now()) {
        log_line(&format!("monitor: the one picked in Settings ({picked}) isn't there, the main one is recorded until it is"));
    }
}

/// The watch loop asks every 3 s, when a new start would cost nobody anything. True = the picked monitor is back, once
pub fn back() -> bool {
    let Some(name) = watch().due(Instant::now()) else { return false };
    if !plugged(&name) {
        return false;
    }
    watch().found();
    true
}

/// Is this monitor on the desktop? Neither way wakes a graphics chip or starts a program
#[cfg(windows)]
pub(super) fn plugged(name: &str) -> bool {
    use windows::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};
    let mut dm = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
    // SAFETY: the name is NUL-terminated and lives through the call, dm is a whole struct with its size set.
    unsafe { EnumDisplaySettingsW(&windows::core::HSTRING::from(name), ENUM_CURRENT_SETTINGS, &mut dm) }.as_bool() && dm.dmPelsWidth > 0
}

#[cfg(target_os = "linux")]
fn plugged(name: &str) -> bool {
    let is = |p: std::path::PathBuf, want: &str| std::fs::read_to_string(p).is_ok_and(|s| s.trim() == want);
    std::fs::read_dir("/sys/class/drm").into_iter().flatten().flatten()
        .filter(|e| connector(&e.file_name().to_string_lossy()) == Some(name))
        .any(|e| is(e.path().join("status"), "connected") && is(e.path().join("enabled"), "enabled"))
}

#[cfg(not(any(windows, target_os = "linux")))]
fn plugged(_: &str) -> bool {
    false
}

/// "card1-DP-2" -> "DP-2", the name gpu-screen-recorder uses
#[cfg(any(target_os = "linux", test))]
fn connector(entry: &str) -> Option<&str> {
    entry.strip_prefix("card")?.split_once('-').map(|(_, c)| c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new() -> Watch {
        Watch { missing: None, since: None, looked: None, tried: None }
    }

    #[test]
    fn only_a_picked_monitor_that_is_missing_is_looked_for() {
        let t = Instant::now();
        let later = t + Duration::from_secs(3600);
        for (picked, there) in [("", Some(false)), ("DP-3", Some(true)), ("DP-3", None)] {
            let mut w = new();
            assert!(!w.begin(picked, there, t) && w.due(later).is_none(), "{picked} {there:?}");
        }
        let mut w = new();
        assert!(w.begin("DP-3", Some(false), t));
        assert_eq!(w.due(t + Duration::from_secs(14)), None);
        // an hour: every 15 s for five minutes (3 s steps of the watch loop), then once a minute
        let looks = (0..3600).step_by(3).filter(|s| w.due(t + Duration::from_secs(*s)).is_some()).count();
        assert_eq!(looks, 19 + 55);
    }

    #[test]
    fn it_starts_the_recorder_again_once() {
        let t = Instant::now();
        let at = |s: u64| t + Duration::from_secs(s);
        let mut w = new();
        w.begin("DP-3", Some(false), t);
        assert_eq!(w.due(at(15)).as_deref(), Some("DP-3"));
        w.found();
        assert_eq!(w.due(at(3000)), None);
        // the kernel has it, the recorder's own list still doesn't: no second start, and no buffer lost every minute
        assert!(!w.begin("DP-3", Some(false), at(16)));
        assert_eq!(w.due(at(3000)), None);
        // it was recorded in between and is gone again: looked for as at first. Another one picked: the same
        assert!(!w.begin("DP-3", Some(true), at(20)));
        assert!(w.begin("DP-3", Some(false), at(30)));
        w.found();
        assert!(w.begin("HDMI-A-1", Some(false), at(40)));
    }

    #[test]
    fn the_kernels_names_are_the_recorders() {
        assert_eq!(connector("card1-DP-2"), Some("DP-2"));
        assert_eq!(connector("card0-HDMI-A-1"), Some("HDMI-A-1"));
        assert_eq!((connector("card1"), connector("renderD128")), (None, None));
    }
}
