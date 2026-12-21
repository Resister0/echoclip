//! Buffer pieces a save can't use: a piece that doesn't start the way its format does (an empty file, or a stub a
//! restarted recorder left behind) makes ffmpeg stop the whole join ("Impossible to open ... Invalid data found when
//! processing input"), and every try of the save failed - the clip was lost. A save leaves such pieces out; the clip
//! then skips those 2 seconds, sound and picture together (a piece holds both). 21 Dec 2026, from an error report
//! (Windows 11, Radeon RX 580, 2.0.59-beta.6).
//!
//! Who else meets the check, and why each is safe (STANDARDS K7):
//! - every normal H.264 / HEVC piece is MPEG-TS: it starts with the sync byte 0x47, and so does the packet 188 bytes on
//! - AV1 pieces are Matroska under the same .ts name: they start with its header 1A 45 DF A3
//! - the newest piece still being written already has its first packets on disk (ffmpeg writes them first)
//! - a piece that starts right but breaks off later is kept: ffmpeg joins those up to where they end
//! Only what ffmpeg itself can't open is left out; nothing else about a save changes.
use std::io::Read;
use std::path::Path;

/// Whether a buffer piece starts like MPEG-TS or Matroska
pub(super) fn piece_opens(path: &Path) -> bool {
    let mut head = [0u8; 189];
    let n = std::fs::File::open(path).and_then(|mut f| {
        let mut got = 0;
        while got < head.len() {
            match f.read(&mut head[got..])? {
                0 => break,
                k => got += k,
            }
        }
        Ok(got)
    });
    let Ok(n) = n else { return false };
    let matroska = n >= 4 && head[..4] == [0x1A, 0x45, 0xDF, 0xA3];
    let ts = n >= 189 && head[0] == 0x47 && head[188] == 0x47;
    matroska || ts
}

#[cfg(test)]
mod tests {
    use super::piece_opens;

    fn file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("echo-brokenpiece-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let p = d.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn broken_pieces_are_seen() {
        let mut ts = vec![0u8; 376];
        ts[0] = 0x47;
        ts[188] = 0x47;
        assert!(piece_opens(&file("ts.ts", &ts)), "MPEG-TS");
        assert!(piece_opens(&file("mkv.ts", &[0x1A, 0x45, 0xDF, 0xA3, 0x9F, 0x42, 0x86])), "Matroska (AV1)");
        assert!(!piece_opens(&file("empty.ts", &[])), "an empty piece");
        assert!(!piece_opens(&file("stub.ts", &[0x47, 0, 0, 0])), "a few bytes");
        assert!(!piece_opens(&file("junk.ts", &[0u8; 376])), "zeros");
        let mut off = ts.clone();
        off[188] = 0;
        assert!(!piece_opens(&file("off.ts", &off)), "no second sync byte");
        assert!(!piece_opens(std::path::Path::new("/no/such/piece.ts")), "a piece that's gone");
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("echo-brokenpiece-{}", std::process::id())));
    }

    /// Real ffmpeg (skipped without one): its own MPEG-TS and Matroska pieces pass
    #[test]
    fn ffmpegs_own_pieces_pass() {
        let d = std::env::temp_dir().join(format!("echo-brokenpiece-ff-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        for (name, fmt) in [("a.ts", "mpegts"), ("b.ts", "matroska")] {
            let out = d.join(name);
            let made = std::process::Command::new("ffmpeg")
                .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=64x64:r=30:d=1", "-c:v", "libx264", "-f", fmt])
                .arg(&out)
                .output()
                .is_ok_and(|o| o.status.success());
            if !made {
                eprintln!("no ffmpeg with libx264 here - skipped");
                continue;
            }
            assert!(piece_opens(&out), "{fmt}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A whole save from a real buffer with a broken piece in the middle. The save runs in a second copy of this test
    /// program whose HOME, APPDATA, TMPDIR and XDG folders all lie in a scratch folder: a Recorder reads and writes
    /// Echo's data folder and the log in the temp folder, and those must never be the real Echo's. Skipped without an
    /// ffmpeg that has libx264.
    #[test]
    fn a_save_skips_a_broken_middle_piece() {
        let root = std::env::temp_dir().join(format!("echo-brokensave-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in ["home", "data", "tmp", "cfg", "cache"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        let exe = std::env::current_exe().unwrap();
        let out = std::process::Command::new(exe)
            .args(["--exact", "recorder::brokenpiece::tests::save_inside_scratch", "--ignored", "--nocapture", "--test-threads=1"])
            .env("ECHO_BROKENSAVE_ROOT", &root)
            .env("HOME", root.join("home"))
            .env("APPDATA", root.join("data"))
            .env("TMPDIR", root.join("tmp"))
            .env("XDG_CONFIG_HOME", root.join("cfg"))
            .env("XDG_CACHE_HOME", root.join("cache"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .output()
            .unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        let _ = std::fs::remove_dir_all(&root);
        assert!(out.status.success() && text.contains("1 passed"), "the save inside the scratch folder failed:\n{text}");
    }

    /// The part a_save_skips_a_broken_middle_piece runs in its scratch copy; does nothing anywhere else.
    #[test]
    #[ignore]
    fn save_inside_scratch() {
        use std::time::{Duration, SystemTime};
        let Ok(root) = std::env::var("ECHO_BROKENSAVE_ROOT").map(std::path::PathBuf::from) else { return };
        // every folder a Recorder can write lies in the scratch folder, or nothing runs
        for k in ["HOME", "APPDATA", "TMPDIR", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME"] {
            let v = std::env::var(k).unwrap_or_default();
            assert!(!root.as_os_str().is_empty() && std::path::Path::new(&v).starts_with(&root), "{k} is outside the scratch folder");
        }
        assert!(std::env::temp_dir().starts_with(&root));
        let buf = root.join("buf");
        std::fs::create_dir_all(&buf).unwrap();
        // 14 s of video + three s302m tracks (mix, desktop, mic), cut into 2 s pieces like the buffer
        let made = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=160x90:r=30:d=14", "-f", "lavfi", "-i", "sine=f=440:r=48000:d=14",
                "-map", "0:v", "-map", "1:a", "-map", "1:a", "-map", "1:a",
                "-c:v", "libx264", "-g", "60", "-keyint_min", "60", "-sc_threshold", "0", "-pix_fmt", "yuv420p",
                "-c:a", "s302m", "-strict", "-2", "-ac", "2",
                "-f", "segment", "-segment_time", "2", "-segment_format", "mpegts", "-reset_timestamps", "0"])
            .arg(buf.join("seg_%04d.ts"))
            .output()
            .is_ok_and(|o| o.status.success());
        if !made {
            eprintln!("no ffmpeg with libx264 here - skipped");
            println!("1 passed");
            return;
        }
        let mut pieces: Vec<_> = std::fs::read_dir(&buf).unwrap().flatten().map(|e| e.path()).collect();
        pieces.sort();
        assert!(pieces.len() >= 6, "{} pieces", pieces.len());
        // the buffer's own times: one piece ends every 2 s
        let t0 = SystemTime::now() - Duration::from_secs(60);
        for (i, p) in pieces.iter().enumerate() {
            std::fs::File::options().write(true).open(p).unwrap().set_modified(t0 + Duration::from_secs(2 * i as u64)).unwrap();
        }
        // the third piece of six: a stub after a recorder restart
        let mid = &pieces[2];
        let t = std::fs::metadata(mid).unwrap().modified().unwrap();
        std::fs::write(mid, [0u8; 64]).unwrap();
        std::fs::File::options().write(true).open(mid).unwrap().set_modified(t).unwrap();

        let mut cfg = crate::settings::Settings::default();
        cfg.clips_dir = root.join("clips").to_string_lossy().into();
        cfg.app_tracks = false;
        let mut rec = super::super::Recorder::new(cfg);
        rec.buf_dir = buf.clone();
        let clip = root.join("clip.mp4");
        let r = rec.save_to(Some(8), Some(clip.clone()));
        assert!(r.is_ok(), "save failed: {r:?}");
        let probe = std::process::Command::new("ffprobe")
            .args(["-v", "error", "-show_entries", "format=duration", "-of", "default=nw=1:nk=1"])
            .arg(&clip)
            .output()
            .unwrap();
        let secs: f64 = String::from_utf8_lossy(&probe.stdout).trim().parse().unwrap_or(0.0);
        // the pieces around the broken one are in it: more than the newest two
        assert!(secs > 5.0, "clip is {secs} s");
        let log = std::fs::read_to_string(super::super::log_path()).unwrap_or_default();
        assert!(log.contains("left out 1 broken buffer piece"), "{log}");
    }
}
