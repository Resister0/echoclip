//! A trim that starts between two keyframes, quick and with nothing left over in the file: only the pictures from the chosen start up to
//! the next keyframe are made again, everything after them is copied, and the two are joined (24 Dec 2026).
//!
//! Before it, the whole clip was re-encoded (19 to 24 Dec, minutes on a slow PC), or everything was copied and up to two seconds of what
//! somebody had cut off stayed in the file, only skipped by players.
//!
//! The hard part is the header. Each part is drawn with settings of its own (H.264: SPS and PPS, HEVC: also VPS), and players take them from
//! the file's header by number. ffmpeg writes only the first part's there. So the new part gets numbers the old one doesn't use, and the
//! header gets both. x264 can be told a number; x265 can't, there I write it into its pictures (`renumber`). AV1 has its settings in every keyframe.
//!
//! What can't be joined (a keyframe that later pictures reach over, a turned phone video, no encoder for the format) is an Err, and
//! `encode_trim` makes the whole trim again as it did before. The result is looked at before it counts (`same_after`).

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// where the trim's pictures are in the clip, in seconds as the file counts them
#[derive(Debug, PartialEq, Clone)]
pub struct Plan {
    /// what the file starts with: ffmpeg's -ss counts from there
    pub zero: f64,
    /// the first picture that stays
    pub first: f64,
    /// the first keyframe that stays; the same as `first` = nothing to make again
    pub key: f64,
}

/// `packets` = the pictures round the start as ffprobe lists them, in the file's order: (time, keyframe).
pub fn plan(packets: &[(f64, bool)], zero: f64, s0: f64, s1: f64) -> Result<Plan, &'static str> {
    let (from, to) = (s0 + zero - 0.001, s1 + zero);
    let first = packets.iter().map(|p| p.0).filter(|&t| t >= from).reduce(f64::min).ok_or("no picture after the start")?;
    let at = packets.iter().position(|p| p.1 && p.0 >= first - 0.0005).ok_or("no keyframe after the start")?;
    let key = packets[at].0;
    if key >= to {
        return Err("no keyframe in the selection");
    }
    // pictures stored after the keyframe but shown before it are drawn from the ones before it too (an open group)
    if packets[at + 1..].iter().take_while(|p| !p.1).any(|p| p.0 < key) {
        return Err("the pictures reach over the keyframe");
    }
    Ok(Plan { zero, first, key })
}

fn probe(ff: &Path, src: &Path, args: &[&str]) -> Option<String> {
    let o = crate::edrender::hidden_cmd(&crate::edrender::ffprobe(ff)).args(["-v", "error"]).args(args).arg(src).stdin(Stdio::null()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// [s0, s1] of `src` into `out`, every sound track copied. `run` starts ffmpeg (what comes before -i, the input, the rest).
pub fn join(ff: &Path, src: &Path, s0: f64, s1: f64, out: &Path, run: &dyn Fn(&[&str], &Path, &[&str], &Path) -> Result<(), String>) -> Result<(), String> {
    let facts = probe(ff, src, &["-select_streams", "v:0", "-show_entries", "stream=index,codec_name,time_base:stream_side_data=rotation:format=start_time", "-of", "default=nw=1"]).ok_or("ffprobe failed")?;
    let fact = |k: &str| facts.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).unwrap_or("").trim().to_string();
    let codec = fact("codec_name");
    if fact("rotation").parse::<f64>().is_ok_and(|r| r != 0.0) {
        return Err("a turned video".into());
    }
    if fact("index") != "0" {
        return Err("the picture isn't the first track".into());
    }
    // both parts have to count time in the same steps, or the copied one runs at the wrong speed
    let base = fact("time_base");
    let steps = base.strip_prefix("1/").and_then(|x| x.parse::<u32>().ok()).filter(|&x| x >= 1000).ok_or("unusual time steps")?.to_string();
    let zero: f64 = fact("start_time").parse().unwrap_or(0.0);
    let near = format!("{:.3}%{:.3}", (s0 + zero - 1.0).max(0.0), s0 + zero + 30.0);
    let list = probe(ff, src, &["-select_streams", "v:0", "-show_entries", "packet=pts_time,flags", "-of", "csv=p=0", "-read_intervals", &near]).ok_or("ffprobe failed")?;
    let packets: Vec<(f64, bool)> = list.lines().filter_map(|l| {
        let (t, flags) = l.split_once(',')?;
        Some((t.trim().parse().ok()?, flags.contains('K')))
    }).collect();
    let p = plan(&packets, zero, s0, s1)?;
    let part = out.with_extension("start.tmp");
    let text = out.with_extension("list.tmp");
    let _gone = Gone([part.clone(), text.clone()]);
    let end = format!("{:.6}", s1 + zero - p.first);
    let start = format!("{:.6}", p.first - zero);
    let sound = ["-map", "0:v:0", "-map", "1:a?", "-map_metadata", "1", "-map_chapters", "1", "-c", "copy", "-copypriorss:a", "0"];
    let mut list = String::from("ffconcat version 1.0\n");
    // a hair after the keyframe, so rounding never lands on the one before it
    const HAIR: f64 = 0.0005;
    if p.key - p.first > HAIR {
        let mut taken = Taken::default();
        let src_sets = if matches!(codec.as_str(), "h264" | "hevc") { sets_of(src, &codec).ok_or("no settings in the header")? } else { vec![] };
        for s in &src_sets {
            taken.note(&codec, s);
        }
        let id = taken.free(&codec).ok_or("no number left")?;
        let from = format!("{:.6}", (p.first - zero - 0.002).max(0.0));
        let len = format!("{:.6}", p.key - p.first);
        let mut why = String::from("no encoder for this format");
        // twice what the clip itself has: it is a second or two, and it stands right next to the original
        let rate = probe(ff, src, &["-show_entries", "format=bit_rate", "-of", "csv=p=0"]).and_then(|b| b.trim().parse::<u64>().ok()).unwrap_or(0).saturating_mul(2).clamp(20_000_000, 200_000_000);
        let made = encoders(&codec, id, rate).into_iter().any(|enc| {
            let mut tail = vec!["-t", len.as_str(), "-map", "0:v:0", "-an", "-sn", "-dn"];
            tail.extend(enc.iter().map(String::as_str));
            // no pictures drawn from later ones: the last one has to end where the copy begins
            tail.extend(if codec == "av1" { [].as_slice() } else { &["-bf", "0"] });
            tail.extend(["-fps_mode", "passthrough", "-enc_time_base", base.as_str(), "-video_track_timescale", steps.as_str(), "-f", "mp4"]);
            run(&["-ss", &from], src, &tail, &part).map_err(|e| why = e).is_ok()
        });
        if !made {
            return Err(why);
        }
        if codec != "av1" {
            let b = std::fs::read(&part).map_err(|e| e.to_string())?;
            let b = both_settings(b, &codec, &src_sets, id).ok_or("the two parts' settings don't fit in one header")?;
            std::fs::write(&part, b).map_err(|e| e.to_string())?;
        }
        list += &format!("file '{}'\nduration {:.6}\n", quoted(&part), p.key - p.first + HAIR);
    }
    list += &format!("file '{}'\ninpoint {:.6}\n", quoted(src), p.key + HAIR);
    std::fs::write(&text, list).map_err(|e| e.to_string())?;
    let mut tail = vec!["-ss", start.as_str(), "-i"];
    let src_text = src.to_string_lossy().into_owned();
    tail.extend([src_text.as_str(), "-t", end.as_str()]);
    tail.extend(sound);
    if codec == "hevc" {
        tail.extend(["-tag:v", "hvc1"]);
    }
    tail.extend(["-movflags", "+faststart"]);
    let names = crate::ed_tracks::titles(ff, src);
    tail.extend(names.iter().map(String::as_str));
    run(&["-f", "concat", "-safe", "0"], &text, &tail, out)?;
    same_after(ff, src, p.key - zero, out, p.key - p.first)
}

/// The first copied pictures, from the clip and from the trim: the same to the bit, or the join isn't good.
fn same_after(ff: &Path, src: &Path, at: f64, out: &Path, there: f64) -> Result<(), String> {
    let three = |f: &Path, at: f64| -> Option<Vec<String>> {
        let o = crate::edrender::hidden_cmd(ff)
            .args(["-hide_banner", "-loglevel", "error", "-ss", &format!("{:.6}", (at - 0.002).max(0.0)), "-i"]).arg(f)
            .args(["-map", "0:v:0", "-frames:v", "3", "-fps_mode", "passthrough", "-f", "framemd5", "-"]).stdin(Stdio::null()).output().ok()?;
        let v: Vec<String> = String::from_utf8_lossy(&o.stdout).lines().filter(|l| !l.starts_with('#')).filter_map(|l| Some(l.rsplit(',').next()?.trim().to_string())).collect();
        (o.status.success() && !v.is_empty()).then_some(v)
    };
    let (a, b) = (three(src, at).ok_or("the clip can't be read")?, three(out, there).ok_or("the trim can't be read")?);
    // the end of a short selection may have fewer
    if a.iter().zip(&b).all(|(x, y)| x == y) { Ok(()) } else { Err("the copied pictures came out different".into()) }
}

struct Gone([PathBuf; 2]);
impl Drop for Gone {
    fn drop(&mut self) {
        for f in &self.0 {
            let _ = std::fs::remove_file(f);
        }
    }
}

/// a path inside '...' of ffmpeg's list
fn quoted(p: &Path) -> String {
    let p = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    p.to_string_lossy().replace('\'', "'\\''")
}

/// Who makes the new pictures: the processor first (two seconds at most), then the card.
/// A card's encoder always gets its bitrate (`rate`) or "no limit": with a quality alone ffmpeg holds it to 2 Mbps. Echo's ffmpeg on
/// Windows has no SVT-AV1, so every trim of an AV1 clip there began with a second of blocks (a clip at 75 Mbps, NVIDIA, 31 Dec 2026).
fn encoders(codec: &str, id: u32, rate: u64) -> Vec<Vec<String>> {
    let (rate, peak) = (rate.to_string(), (rate * 2).to_string());
    match codec {
        "h264" => vec![vec!["-c:v".into(), "libx264".into(), "-preset".into(), "veryfast".into(), "-crf".into(), "16".into(), "-x264-params".into(), format!("sps-id={id}")]],
        "hevc" => vec![vec!["-c:v", "libx265", "-preset", "superfast", "-crf", "18", "-x265-params", "log-level=error:repeat-headers=0", "-tag:v", "hvc1"].into_iter().map(String::from).collect()],
        "av1" => [
            // two threads: with all of a 16-thread processor it stood still for good in 1 of 80 runs (SVT-AV1 in ffmpeg 8.1), with
            // two in none of 500. An ffmpeg older than 5.1 doesn't know the setting and takes the line below
            &["-c:v", "libsvtav1", "-preset", "10", "-crf", "22", "-svtav1-params", "lp=2"][..],
            &["-c:v", "libsvtav1", "-preset", "10", "-crf", "22"],
            &["-c:v", "av1_nvenc", "-preset", "p5", "-rc", "vbr", "-cq", "20", "-b:v", "0"],
            &["-c:v", "av1_amf", "-quality", "quality", "-rc", "vbr_peak", "-b:v", &rate, "-maxrate", &peak],
            &["-c:v", "av1_qsv", "-global_quality", "24"],
            &["-c:v", "libaom-av1", "-cpu-used", "8", "-usage", "realtime", "-row-mt", "1", "-crf", "22", "-b:v", "0"],
        ].iter().map(|e| e.iter().map(|x| x.to_string()).collect()).collect(),
        _ => vec![],
    }
}

// ---- the header ----

fn u32_at(b: &[u8], i: usize) -> Option<usize> {
    Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize)
}

/// the first box of this kind in `at`: where the whole box is
fn find(b: &[u8], at: Range<usize>, kind: &[u8]) -> Option<Range<usize>> {
    let mut i = at.start;
    while i + 8 <= at.end {
        let mut n = u32_at(b, i)?;
        if n == 1 {
            n = u64::from_be_bytes(b.get(i + 8..i + 16)?.try_into().ok()?) as usize;
        } else if n == 0 {
            n = at.end - i;
        }
        if n < 8 || i + n > at.end {
            return None;
        }
        if &b[i + 4..i + 8] == kind {
            return Some(i..i + n);
        }
        i += n;
    }
    None
}

/// The way to a box inside `moov` (the picture is the first track): every box on it, the last one is the one asked for. After "stsd" come 8 bytes
/// and after the format's own box 78 before the next box starts.
fn way(b: &[u8], path: &[&[u8]]) -> Option<Vec<Range<usize>>> {
    let (mut inside, mut out) = (0..b.len(), vec![]);
    for k in path {
        let r = find(b, inside, k)?;
        let skip = match *k { b"stsd" => 16, b"avc1" | b"hvc1" | b"hev1" => 86, _ => 8 };
        inside = r.start + skip..r.end;
        out.push(r);
    }
    Some(out)
}

const TABLE: [&[u8]; 5] = [b"moov", b"trak", b"mdia", b"minf", b"stbl"];

fn format_way(b: &[u8], codec: &str) -> Option<Vec<Range<usize>>> {
    let kinds: &[(&[u8], &[u8])] = if codec == "h264" { &[(b"avc1", b"avcC")] } else { &[(b"hvc1", b"hvcC"), (b"hev1", b"hvcC")] };
    kinds.iter().find_map(|(f, c)| way(b, &[&TABLE[..], &[b"stsd", f, c]].concat()))
}

/// put `new` in the place of the last box's content and make every box round it as much longer
fn put(b: &mut Vec<u8>, way: &[Range<usize>], new: &[u8]) {
    let Some(last) = way.last().cloned() else { return };
    let more = new.len() as i64 - (last.len() as i64 - 8);
    b.splice(last.start + 8..last.end, new.iter().copied());
    for r in way {
        let n = (r.len() as i64 + more) as u32;
        b[r.start..r.start + 4].copy_from_slice(&n.to_be_bytes());
    }
}

/// `moov` alone, without reading the pictures of a clip that may be gigabytes
fn moov_of(f: &Path) -> Option<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(f).ok()?;
    let len = f.metadata().ok()?.len();
    let mut at = 0u64;
    while at + 8 <= len {
        let mut h = [0u8; 16];
        f.seek(SeekFrom::Start(at)).ok()?;
        f.read_exact(&mut h[..8]).ok()?;
        let mut n = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
        if n == 1 {
            f.read_exact(&mut h[8..]).ok()?;
            n = u64::from_be_bytes(h[8..].try_into().ok()?);
        } else if n == 0 {
            n = len - at;
        }
        if n < 8 || at + n > len {
            return None;
        }
        if &h[4..8] == b"moov" {
            if n > 64 << 20 {
                return None;
            }
            let mut b = vec![0u8; n as usize];
            f.seek(SeekFrom::Start(at)).ok()?;
            f.read_exact(&mut b).ok()?;
            return Some(b);
        }
        at += n;
    }
    None
}

/// The settings in a format box (avcC / hvcC): its first bytes, and each setting as it stands there.
fn read_sets(c: &[u8], codec: &str) -> Option<(Vec<u8>, Vec<Vec<u8>>)> {
    let mut out = vec![];
    let head = if codec == "h264" { 5 } else { 22 };
    let mut i = head;
    let mut take = |i: &mut usize, n: usize| -> Option<()> {
        for _ in 0..n {
            let l = u16::from_be_bytes(c.get(*i..*i + 2)?.try_into().ok()?) as usize;
            out.push(c.get(*i + 2..*i + 2 + l)?.to_vec());
            *i += 2 + l;
        }
        Some(())
    };
    if codec == "h264" {
        let n = *c.get(i)? & 31;
        i += 1;
        take(&mut i, n as usize)?;
        let n = *c.get(i)?;
        i += 1;
        take(&mut i, n as usize)?;
    } else {
        let arrays = *c.get(i)?;
        i += 1;
        for _ in 0..arrays {
            let n = u16::from_be_bytes(c.get(i + 1..i + 3)?.try_into().ok()?);
            i += 3;
            take(&mut i, n as usize)?;
        }
    }
    Some((c[..head].to_vec(), out))
}

fn write_sets(head: &[u8], sets: &[Vec<u8>], codec: &str) -> Option<Vec<u8>> {
    let mut b = head.to_vec();
    let of = |k: u8| sets.iter().filter(|s| kind(codec, s) == Some(k)).collect::<Vec<_>>();
    let put = |b: &mut Vec<u8>, v: &[&Vec<u8>]| for s in v {
        b.extend((s.len() as u16).to_be_bytes());
        b.extend(*s);
    };
    if codec == "h264" {
        let (sps, pps) = (of(7), of(8));
        if sps.is_empty() || sps.len() > 31 || pps.is_empty() || pps.len() > 255 {
            return None;
        }
        b.push(0xe0 | sps.len() as u8);
        put(&mut b, &sps);
        b.push(pps.len() as u8);
        put(&mut b, &pps);
    } else {
        let v = [32u8, 33, 34].map(|k| (k, of(k)));
        if v.iter().any(|(_, s)| s.is_empty()) {
            return None;
        }
        b.push(3);
        for (k, s) in v {
            b.push(0x80 | k);
            b.extend((s.len() as u16).to_be_bytes());
            put(&mut b, &s);
        }
    }
    Some(b)
}

fn sets_of(f: &Path, codec: &str) -> Option<Vec<Vec<u8>>> {
    let m = moov_of(f)?;
    let w = format_way(&m, codec)?.pop()?;
    Some(read_sets(&m[w.start + 8..w.end], codec)?.1)
}

/// which sort of piece this is, by the format's own number (H.264: 7 SPS, 8 PPS; HEVC: 32 VPS, 33 SPS, 34 PPS)
fn kind(codec: &str, nal: &[u8]) -> Option<u8> {
    let b = *nal.first()?;
    Some(if codec == "h264" { b & 31 } else { (b >> 1) & 63 })
}

// ---- numbers inside the pictures ----

/// Bits, without the extra 3s a file puts between zeros
struct Bits(Vec<u8>);
impl Bits {
    fn of(nal: &[u8]) -> Bits {
        let mut v = Vec::with_capacity(nal.len());
        let mut zeros = 0;
        for &x in nal {
            if zeros >= 2 && x == 3 {
                zeros = 0;
                continue;
            }
            zeros = if x == 0 { zeros + 1 } else { 0 };
            v.push(x);
        }
        Bits(v)
    }
    fn back(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(self.0.len() + 8);
        let mut zeros = 0;
        for &x in &self.0 {
            if zeros >= 2 && x <= 3 {
                v.push(3);
                zeros = 0;
            }
            zeros = if x == 0 { zeros + 1 } else { 0 };
            v.push(x);
        }
        v
    }
    fn bit(&self, i: usize) -> Option<bool> {
        Some(self.0.get(i / 8)? >> (7 - i % 8) & 1 == 1)
    }
    /// a number in the format's own way of writing them (n zeros, a one, n more bits): the number and how long it is
    fn number(&self, at: usize) -> Option<(u32, usize)> {
        let mut n = 0;
        while !self.bit(at + n)? {
            n += 1;
            if n > 16 {
                return None;
            }
        }
        let v = (0..=n).try_fold(0u32, |v, i| Some(v * 2 + self.bit(at + n + i)? as u32))?;
        Some((v - 1, 2 * n + 1))
    }
    /// The number at bit `at` becomes `to`. In a setting the end mark is set anew; in a picture the new number has to be exactly
    /// one byte longer, because what follows the picture's head lies on whole bytes.
    fn renumber(&mut self, at: usize, to: u32, picture: bool) -> Option<()> {
        let (_, old) = self.number(at)?;
        let n = (to + 1).ilog2() as usize;
        if picture && 2 * n + 1 != old + 8 {
            return None;
        }
        let end = if picture { self.0.len() * 8 } else { (0..self.0.len() * 8).rev().find(|&i| self.bit(i) == Some(true))? + 1 };
        let mut bits: Vec<bool> = (0..at).map(|i| self.bit(i).unwrap_or(false)).collect();
        if picture {
            // whole bytes after it stay as they are
            let stop = (at + old).div_ceil(8) * 8;
            bits.extend((0..2 * n + 1).map(|i| i >= n && (to + 1) >> (2 * n - i) & 1 == 1));
            bits.extend((at + old..stop).map(|i| self.bit(i).unwrap_or(false)));
            let rest = self.0.split_off(stop / 8);
            self.0 = pack(&bits);
            self.0.extend(rest);
        } else {
            bits.extend((0..2 * n + 1).map(|i| i >= n && (to + 1) >> (2 * n - i) & 1 == 1));
            bits.extend((at + old..end).map(|i| self.bit(i).unwrap_or(false)));
            self.0 = pack(&bits);
        }
        Some(())
    }
}
fn pack(bits: &[bool]) -> Vec<u8> {
    bits.chunks(8).map(|c| c.iter().enumerate().fold(0, |b, (i, &x)| b | (x as u8) << (7 - i))).collect()
}

/// where an SPS of HEVC has its number: after its head, the VPS' number, the layers (only one here) and the 12 bytes of profile and level
fn hevc_sps_at(b: &Bits) -> Option<usize> {
    (b.0.get(2)? >> 1 & 7 == 0).then_some(15 * 8)
}

/// the numbers the clip's own settings have
#[derive(Default)]
struct Taken {
    vps: Vec<u32>,
    sps: Vec<u32>,
    pps: Vec<u32>,
}
impl Taken {
    fn note(&mut self, codec: &str, nal: &[u8]) {
        let b = Bits::of(nal);
        let n = |at: usize| b.number(at).map(|x| x.0);
        match (codec, kind(codec, nal)) {
            ("h264", Some(7)) => self.sps.extend(n(32)),
            ("h264", Some(8)) => self.pps.extend(n(8)),
            ("hevc", Some(32)) => self.vps.extend(b.0.get(2).map(|x| (x >> 4) as u32)),
            ("hevc", Some(33)) => self.sps.extend(hevc_sps_at(&b).and_then(n)),
            ("hevc", Some(34)) => self.pps.extend(n(16)),
            _ => {}
        }
    }
    /// One nobody has. H.264: for both settings (x264 gives them the same one). HEVC: the PPS' number, 15 to 30, the ones that make a
    /// picture's head exactly a byte longer; the other two are 15 less one, see `both_settings`.
    fn free(&self, codec: &str) -> Option<u32> {
        match codec {
            "h264" => (1..=31).find(|i| !self.sps.contains(i) && !self.pps.contains(i)),
            "hevc" => (15..=29).find(|i| !self.pps.contains(i) && !self.sps.contains(&(i - 14)) && !self.vps.contains(&(i - 14))),
            _ => Some(0),
        }
    }
}

/// The new part's file with the clip's settings in its header next to its own. HEVC: its own get their numbers first, in the header and in
/// every picture. The file is one ffmpeg just made: pictures only, `moov` at the end.
fn both_settings(mut b: Vec<u8>, codec: &str, theirs: &[Vec<u8>], id: u32) -> Option<Vec<u8>> {
    let all = 0..b.len();
    let at = find(&b, all.clone(), b"moov")?;
    if at.start < find(&b, all, b"mdat")?.start {
        return None;
    }
    let mut moov = b.split_off(at.start);
    let w = format_way(&moov, codec)?;
    let last = w.last()?.clone();
    let (head, mut own) = read_sets(&moov[last.start + 8..last.end], codec)?;
    if codec == "hevc" {
        let other = id - 14; // 1 to 15, for the VPS and the SPS
        for s in &mut own {
            let mut x = Bits::of(s);
            match kind(codec, s) {
                Some(32) => x.0[2] = x.0[2] & 15 | (other as u8) << 4,
                Some(33) => {
                    x.0[2] = x.0[2] & 15 | (other as u8) << 4;
                    let at = hevc_sps_at(&x)?;
                    x.renumber(at, other, false)?;
                }
                Some(34) => {
                    let (_, n) = x.number(16)?;
                    x.renumber(16 + n, other, false)?;
                    x.renumber(16, id, false)?;
                }
                _ => {}
            }
            *s = x.back();
        }
        own.retain(|s| matches!(kind(codec, s), Some(32..=34)));
        b = renumbered(&b, &mut moov, id)?;
    }
    for s in theirs {
        if !own.contains(s) {
            own.push(s.clone());
        }
    }
    let w = format_way(&moov, codec)?;
    put(&mut moov, &w, &write_sets(&head, &own, codec)?);
    b.extend(moov);
    Some(b)
}

/// Every HEVC picture says which PPS draws it: write the new number there. The pictures get longer, so they are laid out anew, in one
/// piece, and the tables in `moov` say where.
fn renumbered(b: &[u8], moov: &mut Vec<u8>, id: u32) -> Option<Vec<u8>> {
    let table = |m: &[u8], k: &[u8]| way(m, &[&TABLE[..], &[k]].concat());
    let content = |m: &[u8], k: &[u8]| table(m, k).and_then(|w| Some(m[w.last()?.start + 8..w.last()?.end].to_vec()));
    let (sizes, runs) = (content(moov, b"stsz")?, content(moov, b"stsc")?);
    let chunks = content(moov, b"stco")?;
    let one = u32_at(&sizes, 4)?;
    let count = u32_at(&sizes, 8)?;
    let size = |i: usize| if one > 0 { Some(one) } else { u32_at(&sizes, 12 + i * 4) };
    let (mut pictures, mut new_sizes, mut i, mut run) = (vec![], vec![], 0, 0);
    for c in 0..u32_at(&chunks, 4)? {
        while run + 1 < u32_at(&runs, 4)? && u32_at(&runs, 8 + (run + 1) * 12)? <= c + 1 {
            run += 1;
        }
        let mut at = u32_at(&chunks, 8 + c * 4)?;
        for _ in 0..u32_at(&runs, 8 + run * 12 + 4)? {
            if i == count {
                break;
            }
            let was = pictures.len();
            let one = b.get(at..at + size(i)?)?;
            let mut p = 0;
            while p < one.len() {
                let n = u32_at(one, p)?;
                let nal = one.get(p + 4..p + 4 + n)?;
                p += 4 + n;
                let k = kind("hevc", nal)?;
                let nal = if k < 32 {
                    let mut x = Bits::of(nal);
                    // first piece of the picture (1 bit), at a keyframe one more, then the number
                    x.renumber(16 + if (16..=23).contains(&k) { 2 } else { 1 }, id, true)?;
                    x.back()
                } else {
                    nal.to_vec()
                };
                pictures.extend((nal.len() as u32).to_be_bytes());
                pictures.extend(nal);
            }
            new_sizes.push((pictures.len() - was) as u32);
            at += size(i)?;
            i += 1;
        }
    }
    if i != count {
        return None;
    }
    let mut head = b[find(b, 0..b.len(), b"ftyp")?].to_vec();
    let start = head.len() as u32 + 8;
    let be = |v: &[u32]| v.iter().flat_map(|x| x.to_be_bytes()).collect::<Vec<u8>>();
    for (k, v) in [(&b"stsz"[..], [&[0, 0, count as u32], &new_sizes[..]].concat()), (b"stsc", vec![0, 1, 1, count as u32, 1]), (b"stco", vec![0, 1, start])] {
        let w = table(moov, k)?;
        put(moov, &w, &be(&v));
    }
    head.extend((u32::try_from(pictures.len()).ok()?.checked_add(8)?).to_be_bytes());
    head.extend(b"mdat");
    head.extend(pictures);
    Some(head)
}

#[cfg(test)]
#[path = "trim_join_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
mod numbers {
    use super::Bits;

    /// with all the threads it wants it stands still for good now and then
    #[test]
    fn the_av1_encoder_gets_two_threads() {
        let first = super::encoders("av1", 0, 1).remove(0);
        assert!(first.windows(2).any(|w| w == ["-svtav1-params", "lp=2"]), "{first:?}");
    }

    /// ffmpeg's own limit for a card's encoder is 2 Mbps, and a quality alone doesn't lift it. Every place in Echo that asks one for a quality
    #[test]
    fn a_cards_encoder_is_never_held_to_two_megabits() {
        for e in super::encoders("av1", 0, 90_000_000).iter().filter(|e| e[1].ends_with("_nvenc") || e[1].ends_with("_amf")) {
            let b = e.windows(2).find(|w| w[0] == "-b:v").map(|w| w[1].clone());
            assert!(matches!(b.as_deref(), Some("0" | "90000000")), "{e:?}");
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut dirs = vec![root.join("src"), root.join("../src-tauri/src")];
        let mut seen = 0;
        while let Some(d) = dirs.pop() {
            for f in std::fs::read_dir(d).unwrap().flatten().map(|f| f.path()) {
                if f.is_dir() {
                    dirs.push(f);
                } else if f.extension().is_some_and(|x| x == "rs") {
                    for l in std::fs::read_to_string(&f).unwrap().lines().filter(|l| l.contains("_nvenc\"") && l.contains("\"-cq\"")) {
                        seen += 1;
                        assert!(l.contains("\"-b:v\""), "{}: {l}", f.display());
                    }
                }
            }
        }
        assert!(seen >= 5, "{seen}");
    }

    #[test]
    fn a_number_is_written_and_read_back() {
        let nal = [0x02, 0x01, 0b1100_0000, 0, 0, 3, 1, 0xaa, 0x80];
        let b = Bits::of(&nal);
        assert_eq!(b.0, [0x02, 0x01, 0b1100_0000, 0, 0, 1, 0xaa, 0x80]);
        assert_eq!(b.back(), nal);
        // in a picture: one byte longer, everything after it as it was
        let mut x = Bits::of(&nal);
        x.renumber(17, 15, true).unwrap();
        assert_eq!((x.number(17), x.0.len()), (Some((15, 9)), b.0.len() + 1));
        assert_eq!(x.0[4..], b.0[3..]);
        assert!(Bits::of(&nal).renumber(17, 3, true).is_none());
        // in a setting: any number, and the end mark is right after it
        for to in [0, 1, 2, 7, 15] {
            let mut x = Bits::of(&[0x44, 0x01, 0b1101_0110, 0b1000_0000]);
            x.renumber(16, to, false).unwrap();
            let (n, len) = x.number(16).unwrap();
            assert_eq!((n, x.number(16 + len).unwrap().0), (to, 0));
        }
    }
}
