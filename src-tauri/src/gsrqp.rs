//! Linux, AMD: the full picture every 2 seconds came out as mush in the middle when the scene was dark (Dec 2026: an open
//! Minecraft menu, 1080p at 120 fps and 30 Mbps). At a fixed bitrate AMD's encoder gives that picture only a few times the
//! room of a normal one, runs out partway down and crushes the rest; the next picture repairs it, so it flashed. Here I set
//! how hard it may crush (the highest QP), by how many bits a pixel gets.
//!
//! Measured on an RX 9070 XT with ffmpeg's h264_vaapi / hevc_vaapi, 12 s of a dark and of a busy scene: without it 4-5 of 5
//! full pictures were broken at 8, 20 and 30 Mbps. With 32 none were at 20 and 30 Mbps, and a busy scene grew by 5 % at
//! most. At 8 Mbps 32 doubled a busy scene, so thin bitrates get a looser limit and very thin ones none.
//!
//! Only AMD's driver gets it: NVIDIA and Intel share their bits out in another way and weren't seen doing this. AV1 counts
//! its QP on another scale and keeps its own. A gpu-screen-recorder that doesn't know the option, or that ends before its
//! first picture with it, is started again without it. When that second try gives no picture either, the limit had nothing to do with it
//! (a desktop that isn't up yet at login, a driver that crashes once) and the next start has it again. The server switch `off:gsr_qp` turns it off. Tests run everywhere.

use crate::gsrwatch::End;
use std::sync::atomic::{AtomicBool, Ordering};

/// set by the app from the server's switches
pub static OFF: AtomicBool = AtomicBool::new(false);
/// a start with the limit ended before its first picture: not again until Echo restarts
static FAILED: AtomicBool = AtomicBool::new(false);
static AGAIN: AtomicBool = AtomicBool::new(false);
/// the try without the limit hasn't shown yet whether it helps
static OPEN: AtomicBool = AtomicBool::new(false);

/// the highest QP for this recording, None = the encoder decides as before
pub fn limit(codec: &str, kbps: u32, w: u32, h: u32, fps: u32) -> Option<u32> {
    if codec == "av1" || w == 0 || h == 0 || fps == 0 {
        return None;
    }
    // thousandths of a bit for each pixel: 30 Mbps at 1080p and 120 fps = 120
    let bits = u64::from(kbps) * 1_000_000 / (u64::from(w) * u64::from(h) * u64::from(fps));
    match bits {
        75.. => Some(32),
        50.. => Some(34),
        30.. => Some(36),
        _ => None,
    }
}

/// the recorded size: the monitor's, made smaller to the height picked in Settings (its shape stays)
pub fn size(mon: (u32, u32), height: Option<u32>) -> (u32, u32) {
    match height {
        Some(h) if h < mon.1 => ((u64::from(mon.0) * u64::from(h) / u64::from(mon.1.max(1))) as u32, h),
        _ => mon,
    }
}

/// is the card this monitor hangs on AMD's? `cards` = (name in /sys/class/drm, its vendor). Without a monitor's name (the
/// Flatpak) every card has to be.
pub fn amd(monitor: Option<&str>, cards: &[(String, String)]) -> bool {
    let mut on = cards
        .iter()
        .filter(|(n, _)| monitor.is_none_or(|m| n.split_once('-').is_some_and(|(_, c)| c == m)))
        .peekable();
    on.peek().is_some() && on.all(|(_, v)| v.trim() == "0x1002")
}

/// what gpu-screen-recorder gets on top: the limit, or nothing
#[cfg(target_os = "linux")]
pub fn args(codec: &str, kbps: u32, mon: Option<(&str, u32, u32)>, height: Option<u32>, fps: u32) -> Vec<String> {
    if OFF.load(Ordering::Relaxed) || FAILED.load(Ordering::Relaxed) {
        return vec![];
    }
    // the Flatpak doesn't know the monitor: I count with an ultrawide, so the limit comes out looser, not tighter.
    // 17 Dec 2026: at "native" there was no height either and the limit never applied there - the biggest connected
    // monitor from /sys/class/drm (readable in the Flatpak) stands in
    let Some(whole) = mon.map(|m| (m.1, m.2)).or(height.map(|h| (h * 43 / 18, h))).or_else(|| biggest_mode(&drm_modes())) else { return vec![] };
    let (w, h) = size(whole, height);
    match limit(codec, kbps, w, h, fps) {
        Some(qp) if amd(mon.map(|m| m.0), &cards()) && knows_it() => {
            crate::recorder::log_line(&format!("gsr: dark pictures keep their detail (QP {qp} at most)"));
            vec!["-ffmpeg-video-opts".into(), format!("qmax={qp}")]
        }
        _ => vec![],
    }
}

/// the first (= preferred) mode line of every connected monitor
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn drm_modes() -> Vec<String> {
    let Ok(rd) = std::fs::read_dir("/sys/class/drm") else { return Vec::new() };
    rd.flatten().filter(|e| std::fs::read_to_string(e.path().join("status")).is_ok_and(|s| s.trim() == "connected"))
        .filter_map(|e| std::fs::read_to_string(e.path().join("modes")).ok()?.lines().next().map(str::to_string)).collect()
}

/// the biggest "WxH" of those
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn biggest_mode(modes: &[String]) -> Option<(u32, u32)> {
    modes.iter().filter_map(|m| {
        let (w, h) = m.trim().split_once('x')?;
        Some((w.parse().ok()?, h.trim_end_matches(|c: char| !c.is_ascii_digit()).parse().ok()?))
    }).max_by_key(|(w, h): &(u32, u32)| w * h)
}

/// gpu-screen-recorder's words when it finds no screen, or not the one it was told
pub const NO_SCREEN: [&str; 2] = [r"no usable output found", r"not found, expected one of"];

/// A full drive ended it, in the system's words: also with the limit's option there it would have ended the same way
const NO_ROOM: &str = r"No space left on device";

/// is the limit to blame? Only when it was set, no picture came, and it stopped by itself: a driver without the encoder
/// or a closed "share your screen" question has nothing to do with it.
pub fn blame(limited: bool, pictures: bool, end: Option<&End>) -> bool {
    // a monitor that sleeps isn't its fault either: Echo tries again until it's on, and would record without the limit all evening
    limited && !pictures && matches!(end, Some(End::Stopped(t)) if !NO_SCREEN.iter().any(|m| t.contains(m)) && !t.contains(NO_ROOM))
}

/// the limit is to blame: from now on without it, and the same start is tried once more
pub fn failed() {
    FAILED.store(true, Ordering::Relaxed);
    AGAIN.store(true, Ordering::Relaxed);
    OPEN.store(true, Ordering::Relaxed);
}

/// A gpu-screen-recorder that ran without the limit ended by itself. The first one after `failed` decides: also without a picture = the
/// limit wasn't to blame.
pub fn ran_without(pictures: bool) {
    if OPEN.swap(false, Ordering::Relaxed) && !pictures {
        FAILED.store(false, Ordering::Relaxed);
    }
}

/// Pictures come from a start with or without the limit. Without it that decides at once: Echo mostly ends that recorder itself (a saved
/// setting, a pause), and then a later one that ends for another reason, a monitor that sleeps, put the limit back.
pub fn pictures(limited: bool) {
    if !limited {
        ran_without(true);
    }
}

/// try this start again without the limit? (true once after `failed`)
pub fn again() -> bool {
    AGAIN.swap(false, Ordering::Relaxed)
}

#[cfg(target_os = "linux")]
fn cards() -> Vec<(String, String)> {
    let Ok(dir) = std::fs::read_dir("/sys/class/drm") else { return vec![] };
    dir.flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let card = name.split('-').next().filter(|c| c.starts_with("card"))?.to_string();
            let vendor = std::fs::read_to_string(format!("/sys/class/drm/{card}/device/vendor")).ok()?;
            Some((name, vendor))
        })
        .collect()
}

/// older versions stop at an option they don't know, so I ask once. No answer in time isn't kept: this start goes without the limit
#[cfg(target_os = "linux")]
fn knows_it() -> bool {
    use crate::gsrask::{ask, late, LIMIT};
    static KNOWS: std::sync::Mutex<Option<bool>> = std::sync::Mutex::new(None);
    let mut kept = KNOWS.lock().unwrap_or_else(|e| e.into_inner());
    if kept.is_none() && !late() {
        *kept = ask("gpu-screen-recorder", &["--help"], LIMIT).ok().map(|s| [s.out, s.err].iter().any(|t| t.contains("-ffmpeg-video-opts")));
    }
    kept.unwrap_or(false)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_monitor_size_from_the_kernel() {
        let m = |v: &[&str]| super::biggest_mode(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(m(&["1920x1080", "2560x1440"]), Some((2560, 1440)));
        assert_eq!(m(&["3840x2160i"]), Some((3840, 2160)), "an interlaced mark");
        assert_eq!(m(&[]), None);
    }

    use super::*;

    #[test]
    fn the_limit_follows_the_bits_a_pixel_gets() {
        // the measured ones, 1080p at 120 fps
        assert_eq!(limit("h264", 30_000, 1920, 1080, 120), Some(32));
        assert_eq!(limit("hevc", 20_000, 1920, 1080, 120), Some(32));
        assert_eq!(limit("h264", 8_000, 1920, 1080, 120), Some(36));
        // 1440p at 120 fps and 20 Mbps is thinner, 5 Mbps there is too thin for any limit
        assert_eq!(limit("h264", 20_000, 2560, 1440, 120), Some(36));
        assert_eq!(limit("h264", 30_000, 2560, 1440, 120), Some(34));
        assert_eq!(limit("h264", 5_000, 2560, 1440, 120), None);
        // AV1 has its own scale; a size that isn't known gets nothing
        assert_eq!(limit("av1", 30_000, 1920, 1080, 120), None);
        assert_eq!(limit("h264", 30_000, 0, 0, 120), None);
    }

    #[test]
    fn the_recorded_size_never_grows() {
        assert_eq!(size((2560, 1440), Some(1080)), (1920, 1080));
        assert_eq!(size((3440, 1440), Some(1080)), (2580, 1080));
        assert_eq!(size((1920, 1080), Some(1440)), (1920, 1080));
        assert_eq!(size((2560, 1440), None), (2560, 1440));
    }

    #[test]
    fn only_a_real_stop_before_the_first_picture_is_the_limits_fault() {
        let stopped = End::Stopped("exit status: 1".into());
        assert!(blame(true, false, Some(&stopped)));
        assert!(!blame(true, true, Some(&stopped)), "it recorded: a crash later has another reason");
        assert!(!blame(false, false, Some(&stopped)), "it ran without the limit");
        assert!(!blame(true, false, Some(&End::Cancelled)) && !blame(true, false, Some(&End::NoEncoder)) && !blame(true, false, None));
        for t in ["exit status: 51: no usable output found", "exit status: 51: display \"eDP-1\" not found, expected one of:",
            "exit status: 1: Failed to write file: write() failed: No space left on device"] {
            assert!(!blame(true, false, Some(&End::Stopped(t.into()))), "{t}");
        }
        failed();
        assert!(again() && !again(), "one more try, not a loop");
        // the try without it records: the limit stays off, whatever ends a later one
        ran_without(true);
        ran_without(false);
        assert!(FAILED.load(Ordering::Relaxed));
        // the same when Echo itself ends the good one: its pictures decided already
        failed();
        pictures(true);
        assert!(OPEN.load(Ordering::Relaxed), "an old one with the limit says nothing");
        pictures(false);
        ran_without(false);
        assert!(FAILED.load(Ordering::Relaxed));
        // the try without it fails the same way: the limit is back at the next start
        failed();
        ran_without(false);
        assert!(!FAILED.load(Ordering::Relaxed));
        let _ = again();
    }

    #[test]
    fn only_a_monitor_on_an_amd_card() {
        let c = |l: &[(&str, &str)]| l.iter().map(|(n, v)| (n.to_string(), format!("{v}\n"))).collect::<Vec<_>>();
        let amd_only = c(&[("card0", "0x1002"), ("card1", "0x1002"), ("card1-DP-2", "0x1002")]);
        let laptop = c(&[("card0", "0x10de"), ("card0-HDMI-A-1", "0x10de"), ("card1", "0x1002"), ("card1-eDP-1", "0x1002")]);
        assert!(amd(Some("DP-2"), &amd_only) && amd(None, &amd_only));
        assert!(amd(Some("eDP-1"), &laptop));
        assert!(!amd(Some("HDMI-A-1"), &laptop), "that monitor hangs on the NVIDIA card");
        assert!(!amd(None, &laptop), "the Flatpak can't tell which card: no limit");
        assert!(!amd(Some("DP-9"), &amd_only) && !amd(None, &[]));
        assert!(!amd(Some("DP-1"), &c(&[("card0-DP-1", "0x8086")])));
    }
}
