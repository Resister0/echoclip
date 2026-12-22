//! Picks why one encoder try failed out of the recorder log's new lines, for the failure list on the admin page
//! (recorder.rs ENC_FAILS). Lines that look like an error come first; lines that only say what was set up are left out.

/// Lines that only tell what was set up or what another thread did - never why a try failed. Up to 2.0.37 these filled
/// the three slots on NVIDIA PCs ("gpu: capturing ...", "gpu: H.264 encoder ...", sound lines) and the real error was lost.
const INFO: &[&str] = &[
    "---", "start:", "capture:", "audio:", "recording:", "backup:", "popup:", "window:", "idle:", "perf:",
    "gpu: capturing", "gpu: H.264 encoder", "gpu: HEVC encoder", "gpu: AV1 encoder", "gpu: HDR monitor",
    "gpu: rate control", "gpu: average bitrate", "gpu: ffmpeg connected", "gpu: dark", "gpu: recording the game window",
];

/// Words of a line that says something went wrong.
const BAD: &[&str] = &[
    "fail", "error", "refused", "unsupported", "not supported", "invalid", "denied", "cannot", "can't", "couldn't",
    "didn't", "unable", "lost", "quit", "stopped", "exit code", "0x8", "no such",
];

/// The new lines of one try boiled down to its 3 most telling distinct lines, joined by " / ". Paths (could hold the
/// Windows user name) become "<path>", memory addresses go, error codes ("0x80004005") stay.
pub fn boil(text: &str) -> String {
    let mut bad: Vec<String> = Vec::new();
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
        if clean.is_empty() || bad.contains(&clean) || other.contains(&clean) {
            continue;
        }
        let low = clean.to_lowercase();
        if BAD.iter().any(|w| low.contains(w)) { bad.push(clean) } else { other.push(clean) }
    }
    let keep: Vec<String> = bad.into_iter().chain(other).take(3).collect();
    if keep.is_empty() { "no error text".into() } else { keep.join(" / ") }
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

fn clean_line(l: &str) -> String {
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
    use super::boil;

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
