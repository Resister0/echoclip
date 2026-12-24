//! "Send log": the lines that say how Echo and each recording started. A long run pushes them out of the log's last 400 lines, so they
//! go along in a part of their own (recorder.rs `support_file`).

/// Words in those lines. 3 Dec 2026: how each recording started (capture way, encoder, monitor) and sound that fell behind. Dec 2026: the
/// encoder's first seconds (which one, its first packet or why none came). 23 Dec 2026: which capture or graphics chip had to stand in.
/// Reword such a log line and its words here change along: the test reads the code that writes the capture's lines.
const KEYS: [&str; 22] = [r"flatpak:", r"hotkey:", r"update:", r"recording:", r"gpu: capturing", r"Desktop Duplication refused",
    r"Windows Graphics Capture refused", r"has no video part", r"gsr: gpu-screen-recorder", r"gsr info: the monitor", r"audio: ffmpeg",
    r"audio: writer fell behind", r"ffmpeg: this ffmpeg", r"encoder '", r"gpu: first packet", r"gpu: no picture", r"no picture after",
    r"gpu: failed", r"mode failed", r"gpu: skipped", r"start: ways left out", r"start: takes over"];

fn is_one(line: &str) -> bool {
    KEYS.iter().any(|k| line.contains(k))
}

/// The last 60 of them, since a long run repeats them at every game; "" = none
pub(super) fn of(log: &str) -> String {
    let all: Vec<&str> = log.lines().filter(|l| is_one(l)).collect();
    all[all.len().saturating_sub(60)..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_about_the_capture_way_is_kept() {
        let (mut seen, code) = (0, [include_str!("../gpucap.rs"), include_str!("../otherchip.rs")]);
        for l in code.iter().flat_map(|c| c.lines()).filter(|l| l.contains("log(&format!(")) {
            if ["Desktop Duplication", "Graphics Capture", "video part"].iter().any(|w| l.contains(w)) {
                assert!(is_one(l), "not in a sent log's start-up part: {}", l.trim());
                seen += 1;
            }
        }
        assert!(seen >= 4, "the lines moved, look where they are now: {seen}");
    }

    #[test]
    fn the_last_sixty_and_nothing_else() {
        assert_eq!(of("save: 30s\naudio: mic\n"), "");
        assert_eq!(of("gpu: capturing 1920x1080\nsave: 30s\ngpu: skipped, no picture earlier\n"), "gpu: capturing 1920x1080\ngpu: skipped, no picture earlier");
        let long: String = (0..100).map(|i| format!("recording: {i}\nother\n")).collect();
        let t = of(&long);
        assert!(t.starts_with("recording: 40\n") && t.ends_with("recording: 99") && t.lines().count() == 60, "{t}");
    }
}
