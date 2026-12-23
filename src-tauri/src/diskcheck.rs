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

/// Bytes the replay buffer takes: its length at the highest bitrate plus the sound tracks, with room to spare
/// (segments are cut on key frames, the oldest one goes only after the next is done).
pub fn buffer_need(secs: u32, video_mbps: u32, tracks: u32) -> u64 {
    // the sound is raw in the buffer (since 9 Nov 2026): about 2.3 Mb/s a track with its packets, silent or not. Until
    // 22 Dec 2026 I counted it as AAC, 330 MB too little for 3 minutes with 7 tracks
    let bits_per_s = video_mbps as u64 * 1_000_000 + tracks as u64 * 2_300_000;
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
        assert!(need > 2_300_000_000 && need < 2_700_000_000, "{need}");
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
