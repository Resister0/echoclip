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
use std::time::Instant;

/// why the running gpu-screen-recorder ended by itself
#[derive(Debug, Clone, PartialEq)]
pub enum End {
    /// the graphics driver has no encoder for this codec
    NoEncoder,
    /// the desktop's "share your screen" question was closed (Flatpak)
    Cancelled,
    /// its helper may not read the screen, and the question for the password was closed or never came; the helper's path
    NoRights(String),
    /// anything else: a crash, a monitor that went away ("signal: 6 (SIGABRT)")
    Stopped(String),
}

/// what is known about one start
#[derive(Debug, Default)]
struct Run {
    id: u32,
    pictures: bool,
    no_encoder: bool,
    /// gpu-screen-recorder found the encoder and couldn't open it. Apart from `no_encoder`, because on AMD the quality limit may be what
    /// the encoder refused: `would_end` leaves this out, so the same start is tried without the limit first (gsrqp.rs)
    unopened: bool,
    /// the NVIDIA driver is older than the system's ffmpeg wants (it says so in a warning before the error)
    old_nvidia: bool,
    cancelled: bool,
    /// its last error line: "exit status: 51" alone says nothing, and noscreen.rs looks for the words (23 Dec 2026: they never
    /// got into the error, so a PC without a screen at login wasn't tried again). Where `gpu-screen-recorder` is a script that runs the
    /// Flatpak, flatpak's own "error:" line stands here until the recorder itself says something
    said: String,
    /// the desktop asks something first: which screen (Flatpak), or a password for its helper
    asks: bool,
    /// when that question was answered
    answered: Option<Instant>,
    /// the helper without its root right, and whether it never came up after that
    helper: Option<String>,
    helper_died: bool,
    /// ffmpeg's X11 grab couldn't read the screen, or had nowhere to write: not the graphics chip's fault
    elsewhere: bool,
    end: Option<String>,
}

/// gpu-screen-recorder's last words when the graphics driver can't be used
pub const NO_GL: &str = "failed to load opengl"; // English for everybody

impl Run {
    fn line(&mut self, l: &str) {
        self.no_encoder |= l.contains("is not supported by your hardware") || l.contains("gpu does not support");
        // ffmpeg's X11 grab (the Flatpak on X11): the graphics chip can't encode - the second try uses the processor
        self.no_encoder |= l.contains("Failed to initialise VAAPI") || l.contains("No usable encoding entrypoint")
            || l.contains("Device creation failed") || l.contains("Error while opening encoder")
            || l.contains("Unknown encoder"); // an ffmpeg built without it
        self.elsewhere |= ["x11grab @", "Error opening input", "Broken pipe", "No space left"].iter().any(|w| l.contains(w)); // English for everybody
        self.old_nvidia |= l.contains("nvidia driver only supports nvenc api version") || l.contains("Driver does not support the required nvenc API version");
        // 1 Jan 2027, an RTX 3080 ("Function not implemented") and an Intel chip ("Invalid argument"): counted as a crash, so neither H.264 nor
        // the processor was tried and nothing was recorded at all
        self.unopened |= l.contains("Could not open video codec");
        self.cancelled |= l.contains("canceled by the user");
        if l.contains("gsr_capture_portal_setup_dbus: Start") || l.contains("is missing sys_admin cap") {
            self.asks = !l.contains("failed");
        } else if ["OpenPipeWireRemote", "init: server connected", "init: kms server died", "init: accept failed"].iter().any(|w| l.contains(w)) {
            self.asks = false;
        }
        if l.contains("is missing sys_admin cap") {
            self.helper = Some(l.split(r"cap_sys_admin+ep '").nth(1).and_then(|p| p.split('\'').next()).unwrap_or("").into());
        }
        self.helper_died |= l.contains("kms server died or never started");
        if let Some(why) = l.trim().strip_prefix(r"gsr error:") {
            let why = why.trim();
            // inside a Flatpak it always says that a helper program isn't there, and goes on without it: never why it ended
            if !why.starts_with("WaylandHostBridge") {
                // the line before this one is the reason, this one only says what came of it (three NVIDIA PCs, 27-31 Dec 2026)
                let before = if why == NO_GL && !self.said.is_empty() { format!(" ({})", self.said) } else { String::new() };
                self.said = format!("{why}{before}").chars().take(160).collect();
            }
        } else if let Some(why) = l.trim().strip_prefix(r"error:").filter(|_| self.said.is_empty()) {
            self.said = why.trim().chars().take(160).collect();
        }
    }
    /// The X11 grab on the graphics chip ended with an error before its first picture. Whatever the chip or its driver couldn't do (open,
    /// convert the picture, encode), the processor can. Until 1 Jan 2027 only a few of ffmpeg's sentences counted, and a PC with another
    /// one (Mint 22.3, Iris 550: "Failed to configure output pad on Parsed_scale_vaapi_1") recorded nothing at all. Not the chip's fault: a
    /// screen that can't be read, a pipe or drive that takes nothing, a crash (no code), and an ffmpeg somebody ended (255).
    fn chip_refused(&self, code: Option<i32>) -> bool {
        !self.pictures && !self.elsewhere && !matches!(code, None | Some(0 | 255))
    }
    /// the desktop's question stands open
    fn open(&self) -> bool {
        self.asks && !self.pictures && self.end.is_none()
    }
    /// something new about this start; notes the moment its question closed
    fn change(&mut self, f: impl FnOnce(&mut Run)) {
        let open = self.open();
        f(self);
        if open && !self.open() {
            self.answered = Some(Instant::now());
        }
    }
    fn give_up(&mut self) -> bool {
        let hangs = !self.pictures && self.end.is_none() && !self.open();
        if hangs {
            self.no_encoder = true;
            self.end = Some("no picture from the graphics chip".into()); // English for everybody
        }
        hangs
    }
    fn end(&self) -> Option<End> {
        let text = self.end.as_ref()?;
        Some(if self.no_encoder || self.unopened {
            End::NoEncoder
        } else if self.cancelled {
            End::Cancelled
        } else if let Some(p) = self.helper.as_ref().filter(|_| self.helper_died) {
            End::NoRights(p.clone())
        } else {
            End::Stopped(if self.said.is_empty() { text.clone() } else { format!("{text}: {}", self.said) })
        })
    }
}

static IDS: AtomicU32 = AtomicU32::new(0);
static NOW: Mutex<Run> = Mutex::new(Run { id: 0, pictures: false, no_encoder: false, unopened: false, old_nvidia: false, cancelled: false, said: String::new(), asks: false, answered: None, helper: None, helper_died: false, elsewhere: false, end: None });

/// the newest start, when `id` is it (an older one that ends late says nothing about the one running now)
fn with(id: u32, f: impl FnOnce(&mut Run)) {
    let mut r = NOW.lock().unwrap_or_else(|x| x.into_inner());
    if r.id == id {
        r.change(f);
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

/// A line of ffmpeg's -progress that counts pictures. It writes "frame=0" too, at the end of a grab that never had one: taken for a
/// picture, that hid every failure of the chip, and the low-power encoder (grablp.rs) was never tried (until 1 Jan 2027).
pub fn counted(line: &str) -> bool {
    line.strip_prefix("frame=").and_then(|n| n.trim().parse::<u64>().ok()).is_some_and(|n| n > 0)
}

/// The X11 grab on the graphics chip ended by itself with this exit code: does the processor get the next try?
pub fn chip_ended(id: u32, code: Option<i32>) {
    with(id, |r| r.no_encoder |= r.chip_refused(code));
}

/// The X11 grab on the graphics chip runs and has no picture. It takes one at a fixed pace, also of a screen that stands still, so after
/// `more` the chip hangs, and the processor gets the next try. True = that's how it is.
pub fn chip_hangs(more: std::time::Duration) -> bool {
    if settle(more) {
        return false;
    }
    let mut r = NOW.lock().unwrap_or_else(|x| x.into_inner());
    r.give_up()
}

/// the reason `ended` would give for this start (None = a newer one runs)
pub fn would_end(id: u32, text: &str) -> Option<End> {
    let r = NOW.lock().unwrap_or_else(|x| x.into_inner());
    if r.id != id {
        return None;
    }
    Run { end: Some(text.into()), no_encoder: r.no_encoder, cancelled: r.cancelled, said: r.said.clone(), helper: r.helper.clone(), helper_died: r.helper_died, ..Default::default() }.end()
}

/// The desktop's question stands open ("which screen", or a password) and nobody answered yet. ffmpeg takes no sound while it
/// waits for the picture, so the health check restarted the recorder after 15 s and the question went away under the mouse,
/// again and again (23 Dec 2026). A remembered answer passes in a moment; a recorder that hangs later is still found.
pub fn asking() -> bool {
    NOW.lock().unwrap_or_else(|x| x.into_inner()).open()
}

/// Seconds since that question was answered, None = this start asked nothing, or still does. Recording begins there and not at the
/// recorder's start: the question can stand open for minutes.
pub fn answered() -> Option<u64> {
    let r = NOW.lock().unwrap_or_else(|x| x.into_inner());
    r.answered.filter(|_| !r.open()).map(|t| t.elapsed().as_secs())
}

/// did this start bring any?
pub fn had_pictures(id: u32) -> bool {
    let r = NOW.lock().unwrap_or_else(|x| x.into_inner());
    r.id != id || r.pictures
}

/// The newest start runs, gave no picture, and doesn't wait for an answer on the desktop
pub fn silent() -> bool {
    let r = NOW.lock().unwrap_or_else(|x| x.into_inner());
    !r.pictures && r.end.is_none() && !r.open()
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
/// question can stand open for long: neither is an error). True = one of the two happened
pub fn settle(limit: std::time::Duration) -> bool {
    let t = std::time::Instant::now();
    while t.elapsed() < limit {
        {
            let r = NOW.lock().unwrap_or_else(|x| x.into_inner());
            if r.pictures || r.end.is_some() {
                return true;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

/// Some systems' packages (Void, Debian) install the helper without the right to read the screen: a password box at every start, and
/// closed it was only "exit status: 126". An update of gpu-screen-recorder can take the right away again.
pub fn no_rights(path: &str) -> String {
    let p = if path.is_empty() { "$(which gsr-kms-server)" } else { path }; // English for everybody
    format!("Recorder failed to start: gpu-screen-recorder may not record the screen yet - run this once in a terminal, then restart Echo: sudo setcap cap_sys_admin+ep {p}")
}

/// what to do about a driver without the encoder: one sentence for the toast, the status card and the self-test
/// `intel`: the graphics chip is Intel's
pub fn no_encoder_fix(os_release: &str, codec: &str, intel: bool) -> String {
    let name = match codec { "hevc" => "HEVC", "av1" => "AV1", _ => "H.264" };
    if codec == "hevc" || codec == "av1" {
        return format!("Your graphics card or its driver can't record {name} - pick H.264 in Settings > Quality");
    }
    let id = |names: &[&str]| os_release.lines().filter_map(|l| l.trim().strip_prefix("ID=").or(l.trim().strip_prefix("ID_LIKE="))).any(|v| v.trim_matches('"').split(' ').any(|w| names.contains(&w)));
    let pkg = match intel {
        true if id(&["debian", "ubuntu"]) => "intel-media-va-driver-non-free",
        true if id(&["arch"]) => "intel-media-driver",
        true if id(&["fedora"]) => "intel-media-driver from rpmfusion.org", // English for everybody
        false if id(&["suse", "opensuse", "opensuse-tumbleweed", "opensuse-leap"]) => "Mesa from the Packman repository", // English for everybody
        _ => "",
    };
    if !pkg.is_empty() {
        return format!("Your graphics driver can't record H.264 - install {pkg} and restart your PC, or use Echo's Flatpak from echoclip.link");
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
    no_encoder_fix(&std::fs::read_to_string("/etc/os-release").unwrap_or_default(), codec, only_intel())
}

/// every graphics chip here is Intel's
fn only_intel() -> bool {
    let v: Vec<String> = std::fs::read_dir("/sys/class/drm").into_iter().flatten().flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("renderD"))
        .filter_map(|e| std::fs::read_to_string(e.path().join("device/vendor")).ok()).collect();
    !v.is_empty() && v.iter().all(|x| x.trim() == "0x8086")
}

/// "gsr info: update fps: 61, damage fps: 61" -> 61
#[cfg(any(target_os = "linux", test))]
pub(crate) fn frames(line: &str) -> Option<u64> {
    line.split_once("update fps: ")?.1.split(',').next()?.trim().parse().ok()
}

/// Frames missing from a report that covers `secs`. One frame short is only timing.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn lost(frames: u64, secs: f64, fps: u64) -> u64 {
    let n = ((secs * fps as f64).round() as u64).saturating_sub(frames);
    // the report's second is measured here, when its line arrives: up to 2 frames off
    if n > 2 { n } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gsr_report_counts_lost_frames() {
        assert_eq!(frames("gsr info: update fps: 61, damage fps: 60"), Some(61));
        assert_eq!(frames("kms server info: connected"), None);
        assert_eq!(lost(61, 1.02, 60), 0);
        assert_eq!(lost(60, 1.02, 60), 0);
        assert_eq!(lost(59, 2.97, 60), 119);
    }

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

    /// a script that runs the recorder's Flatpak: flatpak couldn't write one of its own files (a Debian PC, 23 Dec 2026)
    #[test]
    fn flatpaks_own_error_is_kept_until_the_recorder_says_more() {
        let mut r = Run { end: Some("exit status: 1".into()), ..Default::default() };
        r.line("gsr info: using socketpair");
        assert!(r.said.is_empty(), "a normal start keeps nothing");
        r.line("error: Failed to write file “/run/user/1000/.flatpak/1/info”: write() failed: No space left on device");
        assert!(matches!(r.end(), Some(End::Stopped(t)) if t.starts_with("exit status: 1: Failed to write") && t.ends_with("No space left on device")));
        r.line("gsr error: no usable output found");
        r.line("error: something after it");
        assert_eq!(r.end(), Some(End::Stopped("exit status: 1: no usable output found".into())));
    }

    #[test]
    fn the_reason_before_the_last_words_is_kept() {
        let mut r = Run { end: Some("exit status: 1".into()), ..Default::default() };
        r.line("gsr error: WaylandHostBridge: gsr-wayland-bridge did not return a wayland fd");
        assert_eq!(r.end(), Some(End::Stopped("exit status: 1".into())), "every Flatpak says that");
        r.line("gsr error: failed to load opengl");
        assert_eq!(r.end(), Some(End::Stopped("exit status: 1: failed to load opengl".into())));
        let mut r = Run { end: Some("exit status: 1".into()), ..Default::default() };
        r.line("gsr error: gsr_egl_create_display_from_window failed: eglInitialize failed");
        r.line("gsr error: WaylandHostBridge: gsr-wayland-bridge did not return a wayland fd");
        r.line("gsr error: failed to load opengl");
        assert_eq!(r.end(), Some(End::Stopped("exit status: 1: failed to load opengl (gsr_egl_create_display_from_window failed: eglInitialize failed)".into())));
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

    /// what ffmpeg wrote on a Mint laptop with an Iris 550 (1 Jan 2027), and how it ended there and on a Debian PC with a Radeon HD 8570
    #[test]
    fn whatever_the_chip_refuses_the_processor_gets_the_next_try() {
        let after = |lines: &[&str], code: Option<i32>, pictures: bool| {
            let mut r = Run { end: Some("exit status: 251".into()), ..Default::default() };
            for l in lines { if counted(l) { r.pictures = true } else { r.line(l) } }
            r.pictures |= pictures;
            r.no_encoder |= r.chip_refused(code);
            r.end() == Some(End::NoEncoder)
        };
        let mint = ["[Parsed_scale_vaapi_1 @ 0x7fa0ec004fc0] Failed to configure output pad on Parsed_scale_vaapi_1", "frame=0", "fps=0.00", "progress=end"];
        assert!(after(&mint, Some(251), false));
        assert!(after(&["[vf#0:0 @ 0x5] Error sending frames to consumers: Function not implemented", "frame=0"], Some(218), false));
        assert!(after(&[], Some(1), false), "without a word");
        // who stays on the graphics chip
        assert!(!after(&mint, Some(251), true), "it recorded before");
        assert!(!after(&mint, None, false), "a crash");
        assert!(!after(&mint, Some(255), false), "somebody ended it");
        for l in ["[x11grab @ 0x5] Cannot open display :0, error 1.", "[out#0/mpegts @ 0x5] Error writing trailer: Broken pipe", "av_interleaved_write_frame(): No space left on device"] {
            assert!(!after(&[l], Some(1), false), "{l}");
        }
    }

    #[test]
    fn a_count_of_nothing_is_no_picture() {
        assert!(!counted("frame=0") && !counted("frame=    0") && !counted("fps=30.00") && !counted("frame=") && !counted("progress=end"));
        assert!(counted("frame=1") && counted("frame=   61"));
    }

    #[test]
    fn a_chip_that_gives_nothing_is_given_up_once() {
        let mut r = Run::default();
        assert!(r.give_up() && r.end() == Some(End::NoEncoder));
        assert!(!r.give_up(), "only once");
        assert!(!Run { pictures: true, ..Default::default() }.give_up());
        assert!(!Run { asks: true, ..Default::default() }.give_up(), "the desktop's question stands open");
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
            r.change(|r| r.line(asks));
            r.change(|r| r.line("gsr info: gsr_kms_client_init: waiting for server to connect"));
            assert!(r.asks && r.open() && r.answered.is_none(), "{asks}");
            r.change(|r| r.line(done));
            assert!(!r.asks && r.answered.is_some(), "{done}");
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
        let mut r = Run::default();
        r.line("[h264_nvenc @ 0x5] Driver does not support the required nvenc API version. Required: 13.1 Found: 13.0"); // ffmpeg's own words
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
        assert!(settle(std::time::Duration::from_secs(5))); // returns at once
        ended(b, "signal: 6".into());
        assert_eq!(end(), Some(End::Stopped("signal: 6".into())));
        // an encoder that can't be opened isn't a crash: H.264 and then the processor get their turn. On AMD the try without the limit comes first
        let c = begin();
        line(c, "gsr error: Could not open video codec: Function not implemented");
        assert!(crate::gsrqp::blame(true, false, would_end(c, "exit status: 1").as_ref()), "the limit can be what it refused");
        ended(c, "exit status: 1".into());
        assert_eq!(end(), Some(End::NoEncoder));
        begin();
        assert_eq!(end(), None);
    }

    #[test]
    fn the_fix_fits_the_system() {
        assert!(no_encoder_fix("NAME=Fedora\nID=fedora\n", "h264", false).contains("mesa-va-drivers-freeworld"));
        assert!(!no_encoder_fix("ID=nobara\nID_LIKE=\"rhel centos fedora\"\n", "h264", false).contains("freeworld"));
        assert!(no_encoder_fix("ID=fedora\n", "av1", false).contains("pick H.264"));
        let fix = |os: &str, intel| no_encoder_fix(os, "h264", intel);
        assert!(fix("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n", true).contains("intel-media-va-driver-non-free"));
        assert!(fix("ID=fedora\n", true).contains("rpmfusion") && !fix("ID=fedora\n", true).contains("mesa"));
        assert!(fix("ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n", false).contains("Packman"));
        assert!(fix("ID=void\n", true).contains("full video"));
    }

    /// Void's and Debian's packages: the helper has no root right, the password box was closed
    #[test]
    fn a_helper_without_its_right_says_which_command_helps() {
        let mut r = Run { end: Some("exit status: 126".into()), ..Default::default() };
        r.line("gsr info: gsr_kms_client_init: gsr-kms-server is missing sys_admin cap and will require root authentication. To bypass this automatically, run: sudo setcap cap_sys_admin+ep '/usr/bin/gsr-kms-server'");
        assert!(matches!(r.end(), Some(End::Stopped(_))), "with a password typed it runs: a later end is a crash");
        r.line("gsr error: gsr_kms_client_init: kms server died or never started, exit code: 126");
        assert_eq!(r.end(), Some(End::NoRights("/usr/bin/gsr-kms-server".into())));
        assert!(no_rights("/usr/bin/gsr-kms-server").ends_with("sudo setcap cap_sys_admin+ep /usr/bin/gsr-kms-server"));
    }
}
