//! Reads an MP4's video codec straight from its box headers (moov > trak > mdia > hdlr / minf > stbl > stsd), with
//! seeks only - well under a millisecond even for an hour-long file, so a menu can know it before it draws.
//! 7 Dec 2026: the clip menu asked ffprobe whether a clip was AV1 only once it opened, so it showed the "Convert to
//! AV1" rows for a moment and then swapped them for "Already AV1".

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// (box type, where its content starts, where it ends) for each box in [from, to)
fn boxes(f: &mut File, from: u64, to: u64) -> Vec<([u8; 4], u64, u64)> {
    let mut out = vec![];
    let mut at = from;
    while at + 8 <= to && out.len() < 512 {
        let mut h = [0u8; 8];
        if f.seek(SeekFrom::Start(at)).is_err() || f.read_exact(&mut h).is_err() {
            break;
        }
        let mut size = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
        let kind = [h[4], h[5], h[6], h[7]];
        let mut head = 8;
        if size == 1 {
            let mut l = [0u8; 8];
            if f.read_exact(&mut l).is_err() {
                break;
            }
            size = u64::from_be_bytes(l);
            head = 16;
        } else if size == 0 {
            size = to - at;
        }
        if size < head || at + size > to {
            break;
        }
        out.push((kind, at + head, at + size));
        at += size;
    }
    out
}

fn find(f: &mut File, from: u64, to: u64, kind: &[u8; 4]) -> Option<(u64, u64)> {
    boxes(f, from, to).into_iter().find(|b| &b.0 == kind).map(|b| (b.1, b.2))
}

/// The first video track's codec as its 4-letter MP4 name ("avc1", "hvc1", "hev1", "av01"); None = not an MP4 this
/// reader understands (the caller asks ffprobe then).
pub fn video_fourcc(path: &Path) -> Option<[u8; 4]> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let (ms, me) = find(&mut f, 0, len, b"moov")?;
    for (kind, ts, te) in boxes(&mut f, ms, me) {
        if &kind != b"trak" {
            continue;
        }
        let Some((ds, de)) = find(&mut f, ts, te, b"mdia") else { continue };
        // hdlr: version/flags (4), pre_defined (4), handler_type (4)
        let Some((hs, _)) = find(&mut f, ds, de, b"hdlr") else { continue };
        let mut h = [0u8; 12];
        f.seek(SeekFrom::Start(hs)).ok()?;
        f.read_exact(&mut h).ok()?;
        if &h[8..12] != b"vide" {
            continue;
        }
        let (ns, ne) = find(&mut f, ds, de, b"minf")?;
        let (ss, se) = find(&mut f, ns, ne, b"stbl")?;
        let (ds2, _) = find(&mut f, ss, se, b"stsd")?;
        // stsd: version/flags (4), entry count (4), then the first entry: size (4) + codec (4)
        let mut e = [0u8; 16];
        f.seek(SeekFrom::Start(ds2)).ok()?;
        f.read_exact(&mut e).ok()?;
        return Some([e[12], e[13], e[14], e[15]]);
    }
    None
}

/// Some(true / false) when the header says; None = only ffprobe can tell
pub fn av1_from_header(path: &Path) -> Option<bool> {
    video_fourcc(path).map(|c| &c == b"av01")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    /// Real ffmpeg (skipped without one): H.264, HEVC and AV1 clips (faststart and not) read the same as ffprobe says.
    #[test]
    fn reads_the_codec_like_ffprobe() {
        let ff = std::env::var("ECHO_TEST_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
        let dir = std::env::temp_dir().join(format!("echo-mp4box-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let mut tried = 0;
        for (enc, want, fast) in [("libx264", *b"avc1", false), ("libx264", *b"avc1", true), ("libx265", *b"hev1", false), ("libsvtav1", *b"av01", true)] {
            let out = dir.join(format!("{enc}-{fast}.mp4"));
            let mut c = Command::new(&ff);
            c.args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=s=160x120:r=30:d=1", "-f", "lavfi", "-i", "sine=d=1",
                "-c:v", enc, "-c:a", "aac"]);
            if fast {
                c.args(["-movflags", "+faststart"]);
            }
            if !c.arg(&out).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()) {
                continue;
            }
            tried += 1;
            assert_eq!(video_fourcc(&out), Some(want), "{enc}");
        }
        let not = dir.join("not.mp4");
        std::fs::write(&not, b"not an mp4 at all").unwrap();
        assert_eq!(video_fourcc(&not), None);
        let _ = std::fs::remove_dir_all(&dir);
        if tried == 0 {
            eprintln!("no ffmpeg here - skipped");
        }
    }
}
