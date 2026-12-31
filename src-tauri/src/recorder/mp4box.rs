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

/// The file's comment (moov > udta > meta > ilst > ©cmt), as ffmpeg's `-metadata comment=` writes it
pub fn comment(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let (s, e) = find(&mut f, 0, len, b"moov")?;
    let (s, e) = find(&mut f, s, e, b"udta")?;
    let (s, e) = find(&mut f, s, e, b"meta")?;
    let (s, e) = find(&mut f, s + 4, e, b"ilst")?; // meta has 4 bytes of version before its boxes
    let (s, e) = find(&mut f, s, e, b"\xa9cmt")?;
    let (s, e) = find(&mut f, s, e, b"data")?;
    let text = part(&mut f, s + 8, e.checked_sub(s + 8).filter(|n| *n < 4096)?)?; // 8 bytes of kind and language first
    String::from_utf8(text).ok()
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

/// How many seconds of pictures lie before the one the clip starts with. A trimmed clip keeps the ones from the keyframe on and its edit
/// list says where to begin (pl_actions.rs, 24 Dec 2026). 0 = none, or not an MP4 this reader understands.
pub fn hidden_start(path: &Path) -> f64 {
    let read = || -> Option<f64> {
        let mut f = File::open(path).ok()?;
        let len = f.metadata().ok()?.len();
        let (ms, me) = find(&mut f, 0, len, b"moov")?;
        for (_, ts, te) in boxes(&mut f, ms, me).into_iter().filter(|b| &b.0 == b"trak") {
            let Some((ds, de)) = find(&mut f, ts, te, b"mdia") else { continue };
            let Some((hs, _)) = find(&mut f, ds, de, b"hdlr") else { continue };
            if bytes::<12>(&mut f, hs)?[8..12] != *b"vide" {
                continue;
            }
            // mdhd: version (1), flags (3), two dates (4 each, 8 in version 1), then how many units make a second
            let (hd, _) = find(&mut f, ds, de, b"mdhd")?;
            let at = if bytes::<1>(&mut f, hd)?[0] == 1 { 20 } else { 12 };
            let units = u32::from_be_bytes(bytes(&mut f, hd + at)?);
            // elst: version / flags (4), count (4), then per entry its length, where it starts (-1 = an empty wait) and its speed (4)
            let (es, ee) = find(&mut f, ts, te, b"edts")?;
            let (ls, _) = find(&mut f, es, ee, b"elst")?;
            let long = bytes::<1>(&mut f, ls)?[0] == 1;
            let count = u32::from_be_bytes(bytes(&mut f, ls + 4)?).min(16) as u64;
            for i in 0..count {
                let start = if long { i64::from_be_bytes(bytes(&mut f, ls + 8 + i * 20 + 8)?) } else { i32::from_be_bytes(bytes(&mut f, ls + 8 + i * 12 + 4)?) as i64 };
                if start >= 0 {
                    return (units > 0).then(|| start as f64 / units as f64);
                }
            }
            return None;
        }
        None
    };
    read().unwrap_or(0.0)
}
/// One sound track of a clip: its name, where its box says "trak", and whether anything can be heard on it (silence packs into a few bytes)
#[derive(Debug, PartialEq)]
pub struct SoundTrack {
    pub name: String,
    pub at: u64,
    pub heard: bool,
}
/// A clip's sound tracks in their order. Empty = none, or not an MP4 this reader understands
pub fn sound_tracks(path: &Path) -> Vec<SoundTrack> {
    let Ok(mut f) = File::open(path) else { return vec![] };
    let len = f.metadata().map_or(0, |m| m.len());
    let Some((ms, me)) = find(&mut f, 0, len, b"moov") else { return vec![] };
    let traks = boxes(&mut f, ms, me).into_iter().filter(|b| &b.0 == b"trak");
    traks.filter_map(|(_, ts, te)| sound_track(&mut f, ts, te)).collect()
}
fn sound_track(f: &mut File, ts: u64, te: u64) -> Option<SoundTrack> {
    let (ds, de) = find(f, ts, te, b"mdia")?;
    let (hs, he) = find(f, ds, de, b"hdlr")?;
    if bytes::<12>(f, hs)?[8..12] != *b"soun" {
        return None;
    }
    // hdlr: 24 bytes, then the name up to a zero
    let name = part(f, hs + 24, he.saturating_sub(hs + 24).min(200))?;
    let name = String::from_utf8_lossy(name.split(|b| *b == 0).next().unwrap_or(&[])).to_string();
    let (ns, ne) = find(f, ds, de, b"minf")?;
    let (ss, se) = find(f, ns, ne, b"stbl")?;
    // stsz: version / flags (4), one size for all (4), how many (4), then each packet's size
    let (zs, ze) = find(f, ss, se, b"stsz")?;
    let sizes = part(f, zs + 12, (ze - zs).saturating_sub(12).min(64 << 20))?;
    // the first packets are the encoder's own start
    let heard = u32::from_be_bytes(bytes(f, zs + 4)?) > 0 || sizes.as_chunks::<4>().0.iter().skip(4).filter(|b| u32::from_be_bytes(**b) > 24).nth(4).is_some();
    Some(SoundTrack { name, at: ts - 4, heard })
}
fn part(f: &mut File, at: u64, len: u64) -> Option<Vec<u8>> {
    let mut b = vec![0; len as usize];
    f.seek(SeekFrom::Start(at)).ok()?;
    f.read_exact(&mut b).ok()?;
    Some(b)
}
fn bytes<const N: usize>(f: &mut File, at: u64) -> Option<[u8; N]> {
    let mut b = [0u8; N];
    f.seek(SeekFrom::Start(at)).ok()?;
    f.read_exact(&mut b).ok()?;
    Some(b)
}

/// what an MP4's header says about its picture
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoInfo {
    pub w: u32,
    pub h: u32,
    /// on average over the whole clip
    pub fps: f64,
    /// of the picture alone: seven sound tracks would add about one more
    pub mbps: f64,
}

/// Size, frame rate and bitrate of the first video track, without starting ffprobe: the Editor page shows them on 60 clips.
/// None = not an MP4 this reader understands.
pub fn video_info(path: &Path) -> Option<VideoInfo> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let (ms, me) = find(&mut f, 0, len, b"moov")?;
    for (_, ts, te) in boxes(&mut f, ms, me).into_iter().filter(|b| &b.0 == b"trak") {
        let Some((ds, de)) = find(&mut f, ts, te, b"mdia") else { continue };
        let Some((hs, _)) = find(&mut f, ds, de, b"hdlr") else { continue };
        if bytes::<12>(&mut f, hs)?[8..12] != *b"vide" {
            continue;
        }
        let (hd, _) = find(&mut f, ds, de, b"mdhd")?;
        let at = if bytes::<1>(&mut f, hd)?[0] == 1 { 20 } else { 12 };
        let units = u32::from_be_bytes(bytes(&mut f, hd + at)?) as f64;
        let (ns, ne) = find(&mut f, ds, de, b"minf")?;
        let (ss, se) = find(&mut f, ns, ne, b"stbl")?;
        // stsd: 8 bytes, then the first entry with the width and height 32 bytes into it
        let (sd, _) = find(&mut f, ss, se, b"stsd")?;
        let wh = bytes::<4>(&mut f, sd + 40)?;
        // stts: runs of (how many pictures, how long each)
        let (tb, tn) = find(&mut f, ss, se, b"stts")?;
        let runs = numbers(&mut f, tb + 4, tn, 2)?;
        let pictures: f64 = runs.as_chunks::<2>().0.iter().map(|r| r[0] as f64).sum();
        let secs = runs.as_chunks::<2>().0.iter().map(|r| r[0] as f64 * r[1] as f64).sum::<f64>() / units.max(1.0);
        // stsz: one size for all pictures, or 0 and then the size of each
        let (zb, zn) = find(&mut f, ss, se, b"stsz")?;
        let one = u32::from_be_bytes(bytes(&mut f, zb + 4)?) as f64;
        let size = if one > 0.0 { one * pictures } else { numbers(&mut f, zb + 8, zn, 1)?.iter().map(|&n| n as f64).sum() };
        let per = |x: f64| if secs > 0.0 { x / secs } else { 0.0 };
        return Some(VideoInfo { w: u16::from_be_bytes([wh[0], wh[1]]) as u32, h: u16::from_be_bytes([wh[2], wh[3]]) as u32, fps: per(pictures), mbps: per(size * 8.0 / 1e6) });
    }
    None
}

/// a table: how many rows (4 bytes), then `per` numbers of 4 bytes each. Never more than the box holds, whatever the count says
fn numbers(f: &mut File, at: u64, end: u64, per: u64) -> Option<Vec<u32>> {
    let rows = u32::from_be_bytes(bytes(f, at)?) as u64;
    let long = rows * per * 4;
    if at + 4 + long > end || long > 64 << 20 {
        return None;
    }
    let mut b = vec![0u8; long as usize];
    f.seek(SeekFrom::Start(at + 4)).ok()?;
    f.read_exact(&mut b).ok()?;
    Some(b.chunks_exact(4).map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]])).collect())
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
            if enc == "libsvtav1" {
                c.args(["-svtav1-params", "lp=2"]);
            }
            if !c.arg(&out).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()) {
                continue;
            }
            tried += 1;
            assert_eq!(video_fourcc(&out), Some(want), "{enc}");
            let v = video_info(&out).expect("its size and frame rate");
            assert_eq!((v.w, v.h), (160, 120), "{enc}");
            assert!((v.fps - 30.0).abs() < 0.1, "{enc}: {} fps", v.fps);
            // the picture alone can't be more than the whole file
            assert!(v.mbps > 0.0 && v.mbps < std::fs::metadata(&out).unwrap().len() as f64 * 8.0 / 1e6 * 1.01, "{enc}: {} Mbps", v.mbps);
        }
        let not = dir.join("not.mp4");
        std::fs::write(&not, b"not an mp4 at all").unwrap();
        assert_eq!(video_fourcc(&not), None);
        assert_eq!(video_info(&not), None);
        assert_eq!(hidden_start(&not), 0.0);
        let _ = std::fs::remove_dir_all(&dir);
        if tried == 0 {
            eprintln!("no ffmpeg here - skipped");
        }
    }
}
