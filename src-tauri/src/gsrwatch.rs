//! Linux: is gpu-screen-recorder still recording, and if not, why? ffmpeg can't tell: it keeps running on the sound
//! alone, or waits for ever on a pipe nobody writes. 13 Dec 2026, two cases of it:
//! - a Fedora 45 player (RX 560): Fedora's graphics driver comes without H.264, gpu-screen-recorder quit at once, Echo
//!   said "recording", restarted every minute, and no clip could be saved;
//! - here: the graphics driver crashed gpu-screen-recorder while it recorded. Echo wrote sound for an hour and a half,
//!   into one 10 GB file (no picture = nothing to cut the pieces at).
//!
//! capture.rs reports every start, line and end here; `start()` and the watch loop (rec_core.rs) ask. Tests run everywhere.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

/// why the running gpu-screen-recorder ended by itself
#[derive(Debug, Clone, PartialEq)]
pub enum End {
    /// the graphics driver has no encoder for this codec
    NoEncoder,
    /// the desktop's "share your screen" question was closed (Flatpak)
    Cancelled,
    /// anything else: a crash, a monitor that went away ("signal: 6 (SIGABRT)")
    Stopped(String),
}

/// what is known about one start
#[derive(Debug, Default)]
struct Run {
    id: u32,
    pictures: bool,
    no_encoder: bool,
    /// the NVIDIA driver is older than the system's ffmpeg wants (it says so in a warning before the error)
    old_nvidia: bool,
    cancelled: bool,
    /// its last error line: "exit status: 51" alone says nothing, and noscreen.rs looks for the words (23 Dec 2026: they never
    /// got into the error, so a PC without a screen at login wasn't tried again)
    said: String,
    /// the desktop asks something first: which screen (Flatpak), or a password for its helper
    asks: bool,
    end: Option<String>,
}

impl Run {
    fn line(&mut self, l: &str) {
        self.no_encoder |= l.contains("is not supported by your hardware") || l.contains("gpu does not support");
        // ffmpeg's X11 grab (the Flatpak on X11): the graphics chip can't encode - the second try uses the processor
        self.no_encoder |= l.contains("Failed to initialise VAAPI") || l.contains("No usable encoding entrypoint")
            || l.contains("Device creation failed") || l.contains("Error while opening encoder");
        self.old_nvidia |= l.contains("nvidia driver only supports nvenc api version");
        self.cancelled |= l.contains("canceled by the user");
        if l.contains("gsr_capture_portal_setup_dbus: Start") || l.contains("is missing sys_admin cap") {
            self.asks = !l.contains("failed");
        } else if ["OpenPipeWireRemote", "init: server connected", "init: kms server died", "init: accept failed"].iter().any(|w| l.contains(w)) {
            self.asks = false;
        }
        if let Some(why) = l.trim().strip_prefix("gsr error:") {
            self.said = why.trim().chars().take(160).collect();
        }
    }
    fn end(&self) -> Option<End> {
        let text = self.end.as_ref()?;
        Some(if self.no_encoder {
            End::NoEncoder
        } else if self.cancelled {
            End::Cancelled
        } else {
            End::Stopped(if self.said.is_empty() { text.clone() } else { format!("{text}: {}", self.said) })
        })
    }
}

static IDS: AtomicU32 = AtomicU32::new(0);
static NOW: Mutex<Run> = Mutex::new(Run { id: 0, pictures: false, no_encoder: false, old_nvidia: false, cancelled: false, said: String::new(), asks: false, end: None });

/// the newest start, when `id` is it (an older one that ends late says nothing about the one running now)
fn with(id: u32, f: impl FnOnce(&mut Run)) {
    let mut r = NOW.lock().unwrap_or_else(|x| x.into_inner());
    if r.id == id {
        f(&mut r);
    }
}

/// a new gpu-screen-recorder is about to start
pub fn begin() -> u32 {
    let id = IDS.fetch_add(1, Ordering::Relaxed) + 1;
    *NOW.lock().unwrap_or_else(|x| x.into_inner()) = Run { id, ..Default::default() };
    id
}

/// a line it wrote
pub fn line(id: u32, l: &str) {
    with(id, |r| r.line(l));
}

/// its once-a-second frame count: pictures are coming
pub fn pictures(id: u32) {
    with(id, |r| r.pictures = true);
}

/// the reason `ended` would give for this start (None = a newer one runs)
pub fn would_end(id: u32, text: &str) -> Option<End> {
    let r = NOW.lock().unwrap_or_else(|x| x.into_inner());
    if r.id != id {
        return None;
    }
    Run { end: Some(text.into()), no_encoder: r.no_encoder, cancelled: r.cancelled, said: r.said.clone(), ..Default::default() }.end()
}

/// The desktop's question stands open ("which screen", or a password) and nobody answered yet. ffmpeg takes no sound while it
/// waits for the picture, so the health check restarted the recorder after 15 s and the question went away under the mouse,
/// again and again (23 Dec 2026). A remembered answer passes in a moment; a recorder that hangs later is still found.
pub fn asking() -> bool {
    let r = NOW.lock().unwrap_or_else(|x| x.into_inner());
    r.asks && !r.pictures && r.end.is_none()
}

/// did this start bring any?
pub fn had_pictures(id: u32) -> bool {
    let r = NOW.lock().unwrap_or_else(|x| x.into_inner());
    r.id != id || r.pictures
}

/// it ended without Echo asking (how, as text)
pub fn ended(id: u32, text: String) {
    with(id, |r| r.end = Some(text));
}

/// the newest gpu-screen-recorder ended by itself: why. None = it runs, or Echo stopped it (always None on Windows)
pub fn end() -> Option<End> {
    NOW.lock().unwrap_or_else(|x| x.into_inner()).end()
}

/// waits until pictures come or it ended, `limit` at most (an old one may not count its frames, and the Flatpak's
/// question can stand open for long: neither is an error)
pub fn settle(limit: std::time::Duration) {
    let t = std::time::Instant::now();
    while t.elapsed() < limit {
        {
            let r = NOW.lock().unwrap_or_else(|x| x.into_inner());
            if r.pictures || r.end.is_some() {
                return;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// what to do about a driver without the encoder: one sentence for the toast, the status card and the self-test
pub fn no_encoder_fix(os_release: &str, codec: &str) -> String {
    let name = match codec { "hevc" => "HEVC", "av1" => "AV1", _ => "H.264" };
    if codec == "hevc" || codec == "av1" {
        return format!("Your graphics card or its driver can't record {name} - pick H.264 in Settings > Quality");
    }
    if os_release.lines().any(|l| matches!(l.trim(), "ID=fedora" | "ID=\"fedora\"")) {
        return "Fedora's graphics driver comes without H.264 - on AMD, install mesa-va-drivers-freeworld from rpmfusion.org and restart your PC".into();
    }
    "Your graphics driver can't record H.264 - install your system's full video (VAAPI) driver and restart your PC".into()
}

/// Dec 2026, a CachyOS laptop with a GTX 1060: ffmpeg there wanted NVENC 13.1 and the card's newest driver has 13.0, so
/// Echo recorded over the processor and advised a VAAPI driver, which an NVIDIA card doesn't use. Echo's Flatpak brings its
/// own ffmpeg and recorded with the graphics card on the same laptop.
fn old_nvidia_fix(flatpak: bool) -> &'static str {
    if flatpak {
        "Your NVIDIA driver is too old to record with - install a newer one and restart your PC"
    } else {
        "Your NVIDIA driver is older than your system's FFmpeg needs - use Echo's Flatpak from echoclip.link, or install a newer NVIDIA driver"
    }
}

/// the sentence for this PC
pub fn fix_here(codec: &str) -> String {
    if NOW.lock().unwrap_or_else(|x| x.into_inner()).old_nvidia {
        return old_nvidia_fix(std::path::Path::new("/.flatpak-info").exists()).into();
    }
    no_encoder_fix(&std::fs::read_to_string("/etc/os-release").unwrap_or_default(), codec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_driver_without_h264_is_told_from_a_crash() {
        let mut r = Run::default();
        r.line("gsr info: using socketpair");
        assert_eq!(r.end(), None);
        r.line("gsr error: selected video codec h264 is not supported by your hardware");
        assert_eq!(r.end(), None); // still running
        r.end = Some("exit status: 54".into());
        assert_eq!(r.end(), Some(End::NoEncoder));
        let crash = Run { end: Some("signal: 6 (SIGABRT)".into()), pictures: true, ..Default::default() };
        assert_eq!(crash.end(), Some(End::Stopped("signal: 6 (SIGABRT)".into())));
        // no screen: the retry in noscreen.rs finds these words in the error
        let mut dark = Run { end: Some("exit status: 51".into()), ..Default::default() };
        dark.line("gsr info: using socketpair");
        dark.line("gsr error: no usable output found");
        assert_eq!(dark.end(), Some(End::Stopped("exit status: 51: no usable output found".into())));
        let mut closed = Run { end: Some("exit status: 60".into()), ..Default::default() };
        closed.line("gsr error: gsr_capture_portal_setup: desktop portal capture failed. It seems like desktop portal capture was canceled by the user.");
        assert_eq!(closed.end(), Some(End::Cancelled));
    }

    /// ffmpeg's X11 grab (the Flatpak on X11) on a chip without the encoder: the processor gets the next try
    #[test]
    fn a_vaapi_failure_of_the_x11_grab_is_no_encoder() {
        for l in ["[AVHWDeviceContext @ 0x5] Failed to initialise VAAPI connection: -1 (unknown libva error).",
            "[h264_vaapi @ 0x5] No usable encoding entrypoint found for profile VAProfileH264High (7).",
            "Device creation failed: -5."] {
            let mut r = Run { end: Some("exit status: 1".into()), ..Default::default() };
            r.line(l);
            assert_eq!(r.end(), Some(End::NoEncoder), "{l}");
        }
    }

    #[test]
    fn a_question_on_the_desktop_is_open_until_it_is_answered() {
        for (asks, done) in [("gsr info: gsr_capture_portal_setup_dbus: Start", "gsr info: gsr_capture_portal_setup_dbus: OpenPipeWireRemote"),
            ("gsr info: gsr_kms_client_init: gsr-kms-server is missing sys_admin cap and will require root authentication.", "gsr info: gsr_kms_client_init: server connected"),
            ("gsr info: gsr_capture_portal_setup_dbus: Start", "gsr error: gsr_capture_portal_setup_dbus: Start failed"),
            ("gsr info: gsr_kms_client_init: gsr-kms-server is missing sys_admin cap", "gsr error: gsr_kms_client_init: kms server died or never started, exit code: 126")] {
            let mut r = Run::default();
            r.line("gsr info: gsr_capture_portal_setup_dbus: SelectSources");
            assert!(!r.asks);
            r.line(asks);
            r.line("gsr info: gsr_kms_client_init: waiting for server to connect");
            assert!(r.asks, "{asks}");
            r.line(done);
            assert!(!r.asks, "{done}");
        }
    }

    /// the warning a GTX 1060 laptop's recorder wrote, and the one an AMD card gets: only the first is about NVIDIA
    #[test]
    fn an_old_nvidia_driver_is_not_told_to_install_vaapi() {
        let mut r = Run::default();
        r.line("gsr error: selected video codec h264 is not supported by your hardware");
        assert!(!r.old_nvidia);
        r.line("gsr warning: gsr_get_supported_video_codecs_nvenc: your nvidia driver only supports nvenc api version 13.0 but the FFmpeg version on your system requires nvenc api version 13.1.");
        assert!(r.old_nvidia);
        assert!(old_nvidia_fix(false).contains("Flatpak") && !old_nvidia_fix(true).contains("Flatpak"));
    }

    /// one test for the shared state: an older start that ends late must not stop the new one
    #[test]
    fn only_the_newest_start_counts() {
        let a = begin();
        line(a, "your nvidia driver only supports nvenc api version 13.0");
        assert!(fix_here("h264").contains("NVIDIA"));
        let b = begin();
        assert!(!fix_here("h264").contains("NVIDIA")); // a new start forgets it
        line(a, "gpu does not support 'h264'");
        ended(a, "exit status: 54".into());
        assert_eq!(end(), None);
        pictures(b);
        settle(std::time::Duration::from_secs(5)); // returns at once
        ended(b, "signal: 6".into());
        assert_eq!(end(), Some(End::Stopped("signal: 6".into())));
        begin();
        assert_eq!(end(), None);
    }

    #[test]
    fn the_fix_fits_the_system() {
        assert!(no_encoder_fix("NAME=Fedora\nID=fedora\n", "h264").contains("mesa-va-drivers-freeworld"));
        assert!(!no_encoder_fix("ID=nobara\nID_LIKE=\"rhel centos fedora\"\n", "h264").contains("freeworld"));
        assert!(no_encoder_fix("ID=fedora\n", "av1").contains("pick H.264"));
    }
}
