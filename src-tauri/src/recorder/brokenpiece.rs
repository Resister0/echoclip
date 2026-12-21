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
}
