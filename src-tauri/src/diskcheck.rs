//! Is there room for the replay buffer and the next clip? The buffer lives in the temp folder (on Windows always on
//! C:, wherever the clips go). When that drive runs full the recorder stops with "No space left on device" and,
//! until now, Echo said nothing - clips just stopped saving (a tester's PC, 1 GB free, 4 Dec 2026).

/// Bytes the replay buffer takes: its length at the highest bitrate plus the sound tracks, with room to spare
/// (segments are cut on key frames, the oldest one goes only after the next is done).
pub fn buffer_need(secs: u32, video_mbps: u32, tracks: u32) -> u64 {
    // each sound track is AAC at about 192 kb/s
    let bits_per_s = video_mbps as u64 * 1_000_000 + tracks as u64 * 192_000;
    let bytes = secs as u64 * bits_per_s / 8;
    bytes + bytes / 4 + 64 * 1024 * 1024
}

/// What to tell the user, or None when there's room. `buf_free` = free bytes on the buffer's drive, `clips_free` on
/// the clips folder's drive (None = same drive). A save copies the buffer, so on one drive both must fit.
pub fn warning(drive: &str, buf_free: u64, need: u64, clips_free: Option<u64>, clips_drive: &str) -> Option<String> {
    let gb = |b: u64| format!("{:.1} GB", b as f64 / 1e9);
    let same = clips_free.is_none();
    let room = if same { need * 2 } else { need };
    if buf_free < room {
        return Some(if buf_free < need {
            format!("{drive} is full ({} free) - Echo needs about {} to keep your clip length. Free up space or pick a shorter save key", gb(buf_free), gb(need))
        } else {
            format!("{drive} is almost full ({} free) - saving a clip may fail. Free up space or move your clips to another drive", gb(buf_free))
        });
    }
    match clips_free {
        Some(f) if f < need => Some(format!("{clips_drive} is almost full ({} free) - clips can't be saved there. Free up space or pick another clips folder", gb(f))),
        _ => None,
    }
}

/// "Drive C:" for a Windows path, "/tmp" for the temp folder, else `other` ("The drive with your clips") - never a
/// path in the home folder (it would show the user's name)
pub fn drive_name(path: &str, other: &str) -> String {
    let b = path.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        format!("Drive {}:", (b[0] as char).to_ascii_uppercase())
    } else if path.starts_with("/tmp") {
        "/tmp".into()
    } else {
        other.to_string()
    }
}

/// One drive or two? Windows: the drive letter; elsewhere both are compared by their free space (the same number =
/// the same drive, close enough for a warning)
pub fn same_drive(a: &str, b: &str, a_free: u64, b_free: u64) -> bool {
    let (da, db) = (drive_name(a, "a"), drive_name(b, "b"));
    if da.starts_with("Drive ") || db.starts_with("Drive ") {
        da == db
    } else {
        a_free == b_free
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_testers_pc_gets_a_warning() {
        // 3 minutes at 67 Mbps, 7 tracks: about 1.5 GB of video + room
        let need = buffer_need(180, 67, 7);
        assert!(need > 1_500_000_000 && need < 2_100_000_000, "{need}");
        let w = warning("Drive C:", 1_000_000_000, need, None, "Drive C:").unwrap();
        assert!(w.starts_with("Drive C: is full (1.0 GB free)"), "{w}");
    }

    #[test]
    fn enough_room_says_nothing() {
        let need = buffer_need(60, 40, 3);
        assert_eq!(warning("Drive C:", 50_000_000_000, need, None, "Drive C:"), None);
        assert_eq!(warning("Drive C:", 50_000_000_000, need, Some(80_000_000_000), "Drive D:"), None);
    }

    #[test]
    fn one_drive_needs_room_for_the_save_too() {
        let need = buffer_need(60, 40, 3);
        let w = warning("Drive C:", need + need / 2, need, None, "Drive C:").unwrap();
        assert!(w.contains("almost full"), "{w}");
        // the buffer fits on C: and the clips go to D: - fine
        assert_eq!(warning("Drive C:", need + need / 2, need, Some(need * 10), "Drive D:"), None);
        // ... but a full D: is named
        let w = warning("Drive C:", need * 10, need, Some(need / 2), "Drive D:").unwrap();
        assert!(w.starts_with("Drive D: is almost full"), "{w}");
    }

    #[test]
    fn drive_names() {
        assert_eq!(drive_name(r"C:\Users\Someone\AppData\Local\Temp\clipper_buffer", "x"), "Drive C:");
        assert_eq!(drive_name("d:/Clips", "x"), "Drive D:");
        assert_eq!(drive_name("/tmp/clipper_buffer", "x"), "/tmp");
        assert_eq!(drive_name("/home/someone/Videos/Echo", "The drive with your clips"), "The drive with your clips");
        assert!(same_drive(r"C:\a", r"c:\b", 1, 2));
        assert!(!same_drive(r"C:\a", r"D:\b", 1, 1));
        assert!(same_drive("/tmp/x", "/home/x", 5, 5));
        assert!(!same_drive("/tmp/x", "/home/x", 5, 6));
    }
}
