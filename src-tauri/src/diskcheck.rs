//! Is there room for the replay buffer and the next clip? The buffer lives in the temp folder on Windows (always on
//! C:, wherever the clips go) and in Echo's cache folder on Linux (buffer_dir). When that drive runs full the
//! recorder stops with "No space left on device" and, until now, Echo said nothing - clips just stopped saving (a
//! tester's PC, 1 GB free, 4 Dec 2026).

/// The replay buffer's folder. Windows: the temp folder, on the disk. Linux: Echo's cache folder
/// (`$XDG_CACHE_HOME/EchoClip/buffer`, else `~/.cache/...`; the Flatpak's own cache) - it was /tmp, which is RAM (tmpfs)
/// on Fedora / Nobara / Arch, so the buffer took GBs of the game's memory and never showed in Echo's numbers
/// (2.7 GB on a Nobara PC, 7 Dec 2026).
pub fn buffer_dir() -> std::path::PathBuf {
    let old = std::env::temp_dir().join("clipper_buffer");
    if cfg!(windows) {
        return old;
    }
    linux_buffer_dir(std::env::var_os("XDG_CACHE_HOME"), std::env::var_os("HOME")).unwrap_or(old)
}

/// the recorder starting with `buf` (where it empties its own folder): the old /tmp buffer of Echo before 7 Dec 2026
/// goes too, so its RAM comes back. Only there - tests make Recorders as well, and must not empty a running Echo's.
pub fn drop_old_buffer(buf: &std::path::Path) {
    let old = std::env::temp_dir().join("clipper_buffer");
    if buf != old {
        let _ = std::fs::remove_dir_all(old);
    }
}

/// where the Linux buffer goes, from $XDG_CACHE_HOME / $HOME (None = neither set: the temp folder after all)
fn linux_buffer_dir(cache: Option<std::ffi::OsString>, home: Option<std::ffi::OsString>) -> Option<std::path::PathBuf> {
    let cache = cache.filter(|c| !c.is_empty()).map(std::path::PathBuf::from)
        .or_else(|| home.filter(|h| !h.is_empty()).map(|h| std::path::PathBuf::from(h).join(".cache")))?;
    Some(cache.join("EchoClip").join("buffer"))
}

/// Bytes the replay buffer comes to at this video rate: every piece it keeps, the spare ones for a long save too
/// (membuf::wrap_for), with the raw sound of every track, silent or not. Until 23 Dec 2026 it was the length + 25 %: too
/// much for a long key, too little for a short one (30 s keeps 70 s). Measured on Linux, H.264, 30 Mbps, 7 tracks, a 10 min key:
/// 3.71 GB, this says 3.71.
pub fn buffer_size(secs: u32, video_mbps: f64, tracks: u32, codec: &str) -> u64 {
    let kept = crate::recorder::membuf::wrap_for(secs) as f64 * crate::recorder::SEG as f64;
    // AV1 has plain sound in Matroska, the others s302m in MPEG-TS packets (capture.rs buffer_format)
    let track = if codec == "av1" { 1.56 } else { 2.34 };
    (kept * (video_mbps + tracks as f64 * track) * 1e6 / 8.0) as u64
}

/// What has to be free for it: at the highest bitrate, with room to spare
pub fn buffer_need(secs: u32, video_mbps: u32, tracks: u32, codec: &str) -> u64 {
    let bytes = buffer_size(secs, video_mbps as f64, tracks, codec);
    bytes + bytes / 20 + 64 * 1024 * 1024
}

/// What saving the longest clip takes: its length, without the pieces the buffer keeps besides
pub fn save_need(secs: u32, video_mbps: u32, tracks: u32) -> u64 {
    (secs as f64 * (video_mbps as f64 + tracks as f64 * 2.34) * 1e6 / 8.0) as u64 + 64 * 1024 * 1024
}

/// Bytes the buffer's pieces take on the drive now
pub fn on_drive(buf: &std::path::Path) -> u64 {
    let Ok(files) = std::fs::read_dir(buf) else { return 0 };
    files.flatten().filter(|f| f.file_name().to_string_lossy().starts_with("seg_")).filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum()
}

/// What to tell the user, or None when there's room. `buf_free` = bytes on the buffer's drive that are free or hold the
/// buffer already, `clips_free` on the clips folder's drive (None = same drive). On one drive the buffer (`need`) and a
/// save (`save`) must both fit.
pub fn warning(drive: &str, buf_free: u64, need: u64, save: u64, clips_free: Option<u64>, clips_drive: &str) -> Option<String> {
    let gb = |b: u64| format!("{:.1} GB", b as f64 / 1e9);
    let same = clips_free.is_none();
    let room = if same { need + save } else { need };
    if buf_free < room {
        return Some(if buf_free < need {
            format!("{drive} is full ({} free) - Echo needs about {} to keep your clip length. Free up space or pick a shorter save key", gb(buf_free), gb(need))
        } else {
            format!("{drive} is almost full ({} free) - saving a clip may fail. Free up space or move your clips to another drive", gb(buf_free))
        });
    }
    match clips_free {
        Some(f) if f < save => Some(format!("{clips_drive} is almost full ({} free) - clips can't be saved there. Free up space or pick another clips folder", gb(f))),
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
        let need = buffer_need(180, 67, 7, "h264");
        assert!(need > 2_300_000_000 && need < 2_700_000_000, "{need}");
        let w = warning("Drive C:", 1_000_000_000, need, save_need(180, 67, 7), None, "Drive C:").unwrap();
        assert!(w.starts_with("Drive C: is full (1.0 GB free)"), "{w}");
    }

    #[test]
    fn the_buffer_is_as_big_as_the_real_one() {
        // 320 pieces of a 10 min key on Linux (30 Mbps, 7 tracks) took 3,708,564,952 bytes
        let real = 3_708_564_952f64;
        assert!((buffer_size(600, 30.0, 7, "h264") as f64 / real - 1.0).abs() < 0.01);
        // a short key keeps 40 s more than its length
        assert!(buffer_size(30, 30.0, 7, "h264") > 2 * 30 * 46_000_000 / 8);
        // AV1's sound is smaller, and what must be free is never less than what it takes
        assert!(buffer_size(300, 20.0, 7, "av1") < buffer_size(300, 20.0, 7, "hevc"));
        assert!(buffer_need(300, 33, 7, "av1") > buffer_size(300, 33.0, 7, "av1"));
    }

    #[test]
    fn enough_room_says_nothing() {
        let need = buffer_need(60, 40, 3, "h264");
        assert_eq!(warning("Drive C:", 50_000_000_000, need, need, None, "Drive C:"), None);
        assert_eq!(warning("Drive C:", 50_000_000_000, need, need, Some(80_000_000_000), "Drive D:"), None);
    }

    #[test]
    fn one_drive_needs_room_for_the_save_too() {
        let need = buffer_need(60, 40, 3, "h264");
        let w = warning("Drive C:", need + need / 2, need, need, None, "Drive C:").unwrap();
        assert!(w.contains("almost full"), "{w}");
        // the buffer fits on C: and the clips go to D: - fine
        assert_eq!(warning("Drive C:", need + need / 2, need, need, Some(need * 10), "Drive D:"), None);
        // ... but a full D: is named
        let w = warning("Drive C:", need * 10, need, need, Some(need / 2), "Drive D:").unwrap();
        assert!(w.starts_with("Drive D: is almost full"), "{w}");
    }

    #[test]
    fn a_short_key_and_a_full_buffer_dont_warn_for_nothing() {
        // 30 s at 33 Mbps: the buffer keeps 70 s, a save takes 30 of them. 0.8 GB is enough
        let (need, save) = (buffer_need(30, 33, 7, "h264"), save_need(30, 33, 7));
        assert!(save < need * 2 / 3, "{save} of {need}");
        assert_eq!(warning("Drive C:", 800_000_000, need, save, None, "Drive C:"), None);
        // the buffer in memory: only the save has to fit
        assert_eq!(warning("Drive C:", save + 1, 0, save, None, "Drive C:"), None);
        assert!(warning("Drive C:", save - 1, 0, save, None, "Drive C:").is_some_and(|w| w.contains("almost full")));
        // the buffer's own pieces are counted, other files in the folder aren't
        let d = std::env::temp_dir().join(format!("echo-ondrive-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for (f, n) in [("seg_0001.ts", 700), ("seg_0002.ts", 300), ("list.csv", 50)] { std::fs::write(d.join(f), vec![0u8; n]).unwrap(); }
        let n = on_drive(&d);
        std::fs::remove_dir_all(&d).unwrap();
        assert_eq!((n, on_drive(&d)), (1000, 0));
    }

    #[test]
    fn the_linux_buffer_lives_in_the_cache_folder_not_in_tmp() {
        use std::path::PathBuf;
        assert_eq!(linux_buffer_dir(Some("/c".into()), Some("/h".into())), Some(PathBuf::from("/c/EchoClip/buffer")));
        assert_eq!(linux_buffer_dir(None, Some("/h".into())), Some(PathBuf::from("/h/.cache/EchoClip/buffer")));
        assert_eq!(linux_buffer_dir(Some("".into()), Some("/h".into())), Some(PathBuf::from("/h/.cache/EchoClip/buffer")));
        assert_eq!(linux_buffer_dir(None, None), None);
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
