//! Picks why one encoder try failed out of the recorder log's new lines, for the failure list on the admin page
//! (recorder.rs ENC_FAILS). Lines that look like an error come first; lines that only say what was set up are left out.

/// Lines that only tell what was set up or what another thread did - never why a try failed. Up to 2.0.37 these filled
/// the three slots on NVIDIA PCs ("gpu: capturing ...", "gpu: H.264 encoder ...", sound lines) and the real error was lost.
const INFO: &[&str] = &[
    "---", "start:", "capture:", "audio:", "recording:", "backup:", "popup:", "window:", "idle:", "perf:",
    "gpu: capturing", "gpu: H.264 encoder", "gpu: HEVC encoder", "gpu: AV1 encoder", "gpu: HDR monitor",
    "gpu: rate control", "gpu: average bitrate", "gpu: ffmpeg connected", "gpu: dark", "gpu: recording the game window",
    // this capture works; why the other one didn't took the place of the real error (an RTX 4060, 23 Dec 2026)
    "gpu: recording the monitor with",
    // written once in each run of Echo, so they stood in the first failed try only (an RX 470, 22 Dec 2026)
    // gpu-screen-recorder in a Flatpak looks for a helper that isn't there and goes on without it, and Wayland alone is no fault: both
    // stood in the reports where the reason belongs (five PCs, 25-31 Dec 2026)
    "gsr error: WaylandHostBridge", "gsr warning: WaylandHostBridge", // English for everybody
    "gsr warning: failed to connect to the X server", // English for everybody
    "gpu: priority", "ffmpeg: '", "ffmpeg: Echo's own copy",
];

/// Words of a line that says something went wrong.
const BAD: &[&str] = &[
    "fail", "error", "refused", "unsupported", "not supported", "invalid", "denied", "cannot", "can't", "couldn't",
    "didn't", "unable", "lost", "quit", "stopped", "exit code", "0x8", "no such",
    r"no picture",
];

/// Lines that only follow from the one that says why, or say no more than that it's over.
const AFTER: &[&str] = &[
    r"ffmpeg quit with exit code", r"ffmpeg stopped reading", r"Error opening output", r"Error while opening encoder",
    r"Could not open encoder", r"Conversion failed", r"Task finished with error", r"Terminating thread", r"Nothing was written",
    // Echo's own capture ended, so the pipe ffmpeg reads was gone (an RX 7900 XT, 30 Dec 2026)
    r"Error opening input",
    // gpu-screen-recorder: the line before it says why
    crate::gsrwatch::NO_GL,
];

fn bad(line: &str) -> bool {
    let low = line.to_lowercase();
    BAD.iter().any(|w| low.contains(w))
}

/// The new lines of one try boiled down to its 3 most telling distinct lines, joined by " / ". Paths (could hold the
/// Windows user name) become "<path>", memory addresses go, error codes ("0x80004005") stay.
pub fn boil(text: &str) -> String {
    let mut telling: Vec<String> = Vec::new();
    let mut other: Vec<String> = Vec::new();
    for line in text.lines() {
        let mut l = line.trim();
        // the sound thread writes into the same log at the same moment, so its text can end up glued onto a line
        if let Some(i) = l.find("audio:") {
            l = l[..i].trim();
        }
        if l.is_empty() || INFO.iter().any(|p| l.starts_with(p)) {
            continue;
        }
        let clean = clean_line(l);
        if clean.is_empty() || telling.contains(&clean) || other.contains(&clean) {
            continue;
        }
        if bad(&clean) { telling.push(clean) } else { other.push(clean) }
    }
    let keep: Vec<String> = telling.into_iter().chain(other).take(3).collect();
    if keep.is_empty() { "no error text".into() } else { keep.join(" / ") }
}

/// A failed try with its reasons ("cpu-nvenc: a / b / c") cut down to the one that says most: the last, since whatever failed before it
/// was got over. For the error report, where every way has to fit into one short text.
pub fn one_reason(tried: &str) -> String {
    let (mode, rest) = tried.split_once(": ").unwrap_or(("", tried));
    let parts: Vec<&str> = rest.split(" / ").collect();
    let best = parts.iter().rev().find(|p| bad(p) && !AFTER.iter().any(|a| p.contains(a)))
        .or_else(|| parts.iter().find(|p| bad(p)))
        .or(parts.first()).copied().unwrap_or_default();
    if mode.is_empty() {
        return best.into();
    }
    // the line in the log often names the mode itself
    let best = best.strip_prefix(mode).and_then(|b| b.strip_prefix(": ")).unwrap_or(best);
    format!("{mode}: {best}")
}

/// The parts in their order, joined by " / ", `most` characters in all. When they don't fit, the long ones are cut to one length: cut
/// at the end, the last ways would be the ones nobody hears about.
pub fn fit(parts: &[String], most: usize) -> String {
    let lens: Vec<usize> = parts.iter().map(|p| p.chars().count()).collect();
    let all = |cap: usize| lens.iter().map(|l| (*l).min(cap)).sum::<usize>() + 3 * lens.len().saturating_sub(1);
    let mut cap = lens.iter().copied().max().unwrap_or(0);
    while cap > 1 && all(cap) > most {
        cap -= 1;
    }
    parts.iter().map(|p| p.chars().take(cap).collect::<String>()).collect::<Vec<_>>().join(" / ")
}

/// The NAL unit types at the start of an H.264 / HEVC stream ("9 7 8 5" = delimiter, SPS, PPS, key frame), for the log:
/// a stream that doesn't open with its SPS can make ffmpeg give up before the first segment.
pub fn nal_types(data: &[u8], hevc: bool, most: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 3 < data.len() && out.len() < most {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            let b = data[i + 3];
            out.push(if hevc { (b >> 1) & 0x3f } else { b & 0x1f });
            i += 3;
        }
        i += 1;
    }
    out
}

/// one line without paths and memory addresses, 140 characters at most
pub fn clean_line(l: &str) -> String {
    let clean = l.split_whitespace().filter_map(|w| {
        let bare = w.trim_matches(|c: char| matches!(c, '\'' | '"' | ',' | ']' | '[' | '(' | ')' | ':'));
        // memory addresses ("[h264_amf @ 000001d2c3e4f5a0]", "0x55d0c1a2b3c4") go; error codes ("0x80004005") stay
        let hex = bare.trim_start_matches("0x");
        if hex.len() >= 12 && hex.chars().all(|c| c.is_ascii_hexdigit()) { return if w.ends_with(']') { Some("]".into()) } else { None }; }
        if w.contains('\\') || bare.starts_with('/') || bare.starts_with("~/") || w.contains(":/") { return Some("<path>".to_string()); }
        Some(w.chars().map(|c| if c.is_ascii_graphic() { c } else { '?' }).collect())
    }).collect::<Vec<String>>().join(" ").replace(" @ ]", "]").replace(" @]", "]");
    clean.chars().take(140).collect()
}

#[cfg(test)]
mod tests {
    use super::{boil, fit, one_reason};

    #[test]
    fn what_was_set_up_is_no_reason() {
        // a Windows 10 PC with an RX 470 sent these three; the line that said why was the fourth, and only three go
        let log = "ffmpeg quit with exit code 1\n\
            gpu: priority - process high, device raised\n\
            ffmpeg: 'ffmpeg version N-120000-g1234567' -> version 99 (fast saves)\n\
            cpu-nvenc: no picture from the encoder after 13 s - this mode doesn't work here\n";
        let all = boil(log);
        assert_eq!(all, "ffmpeg quit with exit code 1 / cpu-nvenc: no picture from the encoder after 13 s - this mode doesn't work here");
        assert_eq!(one_reason(&format!("cpu-nvenc: {all}")), "cpu-nvenc: no picture from the encoder after 13 s - this mode doesn't work here");
        // Windows that won't start ffmpeg is one
        assert!(boil("ffmpeg: Echo's own copy\nffmpeg: Windows didn't start it (Access is denied. (os error 5))\n").starts_with("ffmpeg: Windows didn't"));
    }

    #[test]
    fn one_reason_for_each_way() {
        // four PCs, from a Vega 8 to an RTX 4060 Ti
        assert_eq!(one_reason("cpu-x264: ffmpeg quit with exit code 1 / cpu-x264: no picture from the encoder after 13 s - this mode doesn't work here"),
            "cpu-x264: no picture from the encoder after 13 s - this mode doesn't work here");
        // a laptop's Radeon R7 M440
        assert_eq!(one_reason("gpu: gpu: failed: ID3D11VideoDevice: No such interface supported (0x80004002)"), "gpu: failed: ID3D11VideoDevice: No such interface supported (0x80004002)");
        // ffmpeg says why first and then what follows from it
        assert_eq!(one_reason("cpu: [h264_amf] CreateComponent(AMFVideoEncoderVCE_AVC) failed with error 30 / [vost#0:0/h264_amf] Error while opening encoder - maybe incorrect parameters / Error opening output file <path>"),
            "cpu: [h264_amf] CreateComponent(AMFVideoEncoderVCE_AVC) failed with error 30");
        assert_eq!(one_reason("gpu: pipe:: Invalid data found when processing input / ffmpeg quit with exit code -1094995529 / gpu: ffmpeg stopped reading after 3 frames (41 KB sent)"),
            "gpu: pipe:: Invalid data found when processing input");
        // the capture found no monitor, and ffmpeg then misses its pipe
        assert_eq!(one_reason("gpu: gpu: failed: No monitor found / [in#1] Error opening input: No such file or directory / Error opening input file <path>"), "gpu: failed: No monitor found");
        assert_eq!(one_reason("gpu: Error opening input file <path>"), "gpu: Error opening input file <path>", "all there is");
        // an RTX 4060 Ti in Echo's Flatpak
        let gsr = "gsr error: gsr_egl_create_display_from_window failed: eglInitialize failed\ngsr error: WaylandHostBridge: gsr-wayland-bridge did not return a wayland fd\ngsr error: failed to load opengl\n";
        assert_eq!(one_reason(&format!("gpu: {}", boil(gsr))), "gpu: gsr error: gsr_egl_create_display_from_window failed: eglInitialize failed");
        assert_eq!(boil("gsr warning: failed to connect to the X server. Assuming wayland is running without Xwayland\ngsr error: failed to load opengl"), "gsr error: failed to load opengl");
        // nothing better
        assert_eq!(one_reason("cpu-qsv: ffmpeg quit with exit code -1073741819"), "cpu-qsv: ffmpeg quit with exit code -1073741819");
        assert_eq!(one_reason("cpu: no error text"), "cpu: no error text");
        assert_eq!(one_reason(""), "");
    }

    #[test]
    fn every_part_is_heard_when_they_dont_fit() {
        let parts: Vec<String> = ["short".to_string()].into_iter().chain((0..5).map(|i| format!("{i}{}", "x".repeat(130)))).collect();
        let t = fit(&parts, 400);
        assert!(t.chars().count() <= 400 && t.chars().count() > 390, "{}", t.chars().count());
        assert!(t.starts_with("short / 0xx") && t.contains(" / 4xx"), "{t}");
        assert_eq!(fit(&parts[..2], 400), parts[..2].join(" / "), "nothing is cut when there's room");
        assert_eq!(fit(&[], 400), "");
    }

    #[test]
    fn keeps_reasons_drops_paths_and_addresses() {
        let log = "start: 2026-11-28 10:00:00\n\
            [h264_amf @ 000001d2c3e4f5a0] CreateComponent(AMFVideoEncoderVCE_AVC) failed with error 30\n\
            [vost#0:0/h264_amf @ 000001d2c3e4f5b0] Error while opening encoder - maybe incorrect parameters\n\
            [h264_amf @ 000001d2c3e4f5a0] CreateComponent(AMFVideoEncoderVCE_AVC) failed with error 30\n\
            Error opening output file C:\\Users\\Someone\\AppData\\Local\\Temp\\clipper_buffer\\seg_%04d.ts.\n\
            Conversion failed!\n";
        assert_eq!(boil(log), "[h264_amf] CreateComponent(AMFVideoEncoderVCE_AVC) failed with error 30 / \
            [vost#0:0/h264_amf] Error while opening encoder - maybe incorrect parameters / Error opening output file <path>");
        assert!(boil("gpu: MFT ActivateObject failed: 0x80004005 Unspecified error").contains("0x80004005"));
        assert!(boil("open /home/someone/x.ts failed").contains("<path>"));
        assert_eq!(boil("--- gpu mode failed, trying next ---\n"), "no error text");
        assert_eq!(boil("gpu: recording the monitor with Windows Graphics Capture (1920x1080) - Desktop Duplication refused (Access is denied. (0x80070005))\n\
            cpu-nvenc: no picture from the encoder after 13 s - this mode doesn't work here\n"), "cpu-nvenc: no picture from the encoder after 13 s - this mode doesn't work here");
    }

    #[test]
    fn the_error_wins_over_setup_and_sound_lines() {
        // what an RTX 4060 sent in: setup lines first, sound glued on, the real reason last
        let log = "gpu: capturing 2560x1440 -> 2560x1440 @60fps (zero-copy)\n\
            gpu: H.264 encoder 'NVIDIA H.264 Encoder MFT' (NVIDIA)\n\
            audio: desktop sound from Speakers (48000 Hz)audio: mic from Headset\n\
            gpu: ffmpeg connected, encoding\n\
            pipe:: Invalid data found when processing input\n\
            ffmpeg quit with exit code -1094995529 after 1.2 s\n\
            gpu: ffmpeg stopped reading after 3 frames (41 KB sent)audio: mic from Headset\n";
        assert_eq!(boil(log), "pipe:: Invalid data found when processing input / \
            ffmpeg quit with exit code -1094995529 after 1.2 s / gpu: ffmpeg stopped reading after 3 frames (41 KB sent)");
    }

    #[test]
    fn nal_types_at_the_start() {
        let h264 = [0, 0, 0, 1, 0x09, 0xf0, 0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3, 0, 0, 1, 0x65, 9, 9];
        assert_eq!(super::nal_types(&h264, false, 6), vec![9, 7, 8, 5]);
        assert_eq!(super::nal_types(&h264, false, 2), vec![9, 7]);
        let hevc = [0, 0, 0, 1, 0x40, 1, 0, 0, 1, 0x42, 1, 0, 0, 1, 0x26, 1];
        assert_eq!(super::nal_types(&hevc, true, 6), vec![32, 33, 19]);
        assert!(super::nal_types(&[1, 2, 3], false, 6).is_empty());
    }

    #[test]
    fn a_plain_line_still_counts_when_nothing_looks_like_an_error() {
        assert_eq!(boil("gpu: capturing 1920x1080\nsomething odd happened\n"), "something odd happened");
    }
}
