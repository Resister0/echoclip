//! One MP4 that grows while a Record runs, so that Stop only has to add its index. Before, a Record was thousands of 2-second pieces, and
//! Stop copied all of them into one file: hours for a session of 7 to 12 hours on a slow drive (28 Dec 2026).
//!
//! While it grows the file is in fragments (moof + mdat, one pair per piece), which every ffmpeg reads up to the last whole one. `finish`
//! puts an ordinary index (moov) on the end and turns the 16 spare bytes at the front into the head of one big mdat around everything
//! in between: from then on it is an ordinary MP4. `unfinish` takes both back.
//!
//! The index of 12 hours is about 57 MB, so it isn't kept in memory: each track has a small file next to the big one (`v.idx`, `a0.siz`,
//! ...), and `pieces.txt` has a line per piece with a checksum of all that belongs to it. `reopen` goes by those after a crash.
//!
//! This file only knows MP4. Which pieces go in, and when, is liverec.rs.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// the picture's clock, the same as in the pieces
pub(super) const TICKS: u32 = 90_000;
const RATE: u32 = 48_000;
/// samples in one AAC packet, and the silent ones the encoder starts with (the index says to leave them out)
pub(super) const PACKET: u32 = 1024;
pub(super) const FILE: &str = "record.mp4";
pub(super) const PIECES: &str = "pieces.txt";
/// bytes one picture takes in v.idx: size (its top bit = keyframe), how long it is shown, how much later than decoded
const PICTURE: u64 = 12;
const KEY: u32 = 1 << 31;
/// where the 16 spare bytes are: right after the ftyp
const SPARE_AT: u64 = 32;

type Res<T> = Result<T, String>;

fn io_err(e: io::Error) -> String {
    e.to_string()
}

// ---- reading boxes that are in memory ----

/// (kind, what's in it) for the boxes in `d`; ends at one that isn't whole
fn boxes(d: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    let mut at = 0usize;
    std::iter::from_fn(move || {
        let h = d.get(at..at + 8)?;
        let kind = [h[4], h[5], h[6], h[7]];
        let (mut size, mut head) = (be32(h, 0)? as usize, 8);
        if size == 1 {
            size = usize::try_from(u64::from_be_bytes(d.get(at + 8..at + 16)?.try_into().ok()?)).ok()?;
            head = 16;
        } else if size == 0 {
            size = d.len() - at;
        }
        let body = d.get(at.checked_add(head)?..at.checked_add(size)?)?;
        at += size;
        Some((kind, body))
    })
}

fn inside<'a>(d: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(d, |d, want| boxes(d).find(|b| b.0 == **want).map(|b| b.1))
}

fn be32(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

/// a table's rows: version / flags (4), how many (4), then `per` numbers each
fn rows(d: &[u8], per: usize) -> Option<impl Iterator<Item = &[u8]>> {
    let n = be32(d, 4)? as usize;
    Some(d.get(8..8 + n.checked_mul(per * 4)?)?.chunks_exact(per * 4))
}

// ---- writing boxes ----

fn boxed(kind: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    let len = 8 + parts.iter().map(|p| p.len()).sum::<usize>();
    let mut v = Vec::with_capacity(len);
    v.extend((len as u32).to_be_bytes());
    v.extend(kind);
    parts.iter().for_each(|p| v.extend(*p));
    v
}

fn full(kind: &[u8; 4], version: u8, flags: u32, parts: &[&[u8]]) -> Vec<u8> {
    let head = ((version as u32) << 24 | flags).to_be_bytes();
    let mut all: Vec<&[u8]> = vec![&head];
    all.extend(parts);
    boxed(kind, &all)
}

fn be(v: &[u32]) -> Vec<u8> {
    v.iter().flat_map(|n| n.to_be_bytes()).collect()
}

/// A piece of the final index: bytes, or a table that is copied from its file so that it never has to fit in memory
enum Part {
    Bytes(Vec<u8>),
    Table(PathBuf, u64),
}

fn long(parts: &[Part]) -> u64 {
    parts.iter().map(|p| match p { Part::Bytes(b) => b.len() as u64, Part::Table(_, n) => *n }).sum()
}

fn wrap(kind: &[u8; 4], mut parts: Vec<Part>) -> Vec<Part> {
    let mut head = ((long(&parts) + 8) as u32).to_be_bytes().to_vec();
    head.extend(kind);
    parts.insert(0, Part::Bytes(head));
    parts
}

// ---- what goes in ----

/// One piece's video, read from the small MP4 ffmpeg made of it
#[derive(Debug)]
pub(super) struct Video {
    /// the whole stsd box: codec, size and the codec's own header
    head: Vec<u8>,
    pub w: u32,
    pub h: u32,
    /// (size, shown for, shown later than decoded by, keyframe), in the order they are decoded
    pictures: Vec<(u32, u32, i32, bool)>,
    data: Vec<u8>,
}

impl Video {
    pub fn read(small: &Path) -> Res<Video> {
        Self::parse(fs::read(small).map_err(io_err)?).ok_or_else(|| "the piece's video can't be read".into()) // English for everybody
    }

    /// The file has one track, so its pictures lie one after the other in its mdat; anything else isn't what I asked ffmpeg for
    fn parse(d: Vec<u8>) -> Option<Video> {
        let trak = inside(&d, &[b"moov", b"trak"])?;
        let mdia = inside(trak, &[b"mdia"])?;
        // mdhd: how many units make a second, behind the two dates
        let hd = inside(mdia, &[b"mdhd"])?;
        if be32(hd, if hd.first()? == &1 { 20 } else { 12 })? != TICKS {
            return None;
        }
        let stbl = inside(mdia, &[b"minf", b"stbl"])?;
        let t = |k: &[u8; 4]| inside(stbl, &[k]);
        let stsd = t(b"stsd")?;
        let entry = stsd.get(8..)?;
        let (w, h) = (be32(entry, 32)? >> 16, be32(entry, 32)? & 0xFFFF);
        let sizes = t(b"stsz")?;
        let n = be32(sizes, 8)? as usize;
        let one = be32(sizes, 4)?;
        let size = |i: usize| if one > 0 { Some(one) } else { be32(sizes, 12 + i * 4) };
        // stts / ctts: runs of (how many, value)
        let runs = |b: &[u8]| -> Option<Vec<u32>> {
            let mut v = Vec::with_capacity(n);
            for r in rows(b, 2)? {
                let count = (be32(r, 0)? as usize).min(n - v.len());
                v.extend(std::iter::repeat_n(be32(r, 4)?, count));
            }
            (v.len() == n).then_some(v)
        };
        let shown = runs(t(b"stts")?)?;
        let later = match t(b"ctts") { Some(b) => runs(b)?, None => vec![0; n] };
        // no stss = every picture is a keyframe
        let mut key = vec![t(b"stss").is_none(); n];
        if let Some(b) = t(b"stss") {
            for r in rows(b, 1)? {
                *key.get_mut((be32(r, 0)? as usize).checked_sub(1)?)? = true;
            }
        }
        let pictures: Vec<_> = (0..n).map(|i| Some((size(i).filter(|s| *s < KEY)?, shown[i], later[i] as i32, key[i]))).collect::<Option<_>>()?;
        let total: usize = pictures.iter().map(|p| p.0 as usize).sum();
        // the first chunk's place in the file has to be where the mdat's content begins
        let first = match (t(b"stco"), t(b"co64")) {
            (Some(b), _) => be32(b, 8)? as usize,
            (_, Some(b)) => u64::from_be_bytes(b.get(8..16)?.try_into().ok()?) as usize,
            _ => return None,
        };
        let mdat = inside(&d, &[b"mdat"])?;
        if n == 0 || total != mdat.len() || d.get(first..first + total)?.as_ptr() != mdat.as_ptr() || !pictures[0].3 {
            return None;
        }
        Some(Video { head: boxed(b"stsd", &[stsd]), w, h, data: mdat.to_vec(), pictures })
    }

    #[cfg(test)]
    pub fn pictures(&self) -> usize {
        self.pictures.len()
    }

    /// nothing to see: for the sound that comes out of the encoder after the last piece
    fn none() -> Video {
        Video { head: vec![], w: 0, h: 0, pictures: vec![], data: vec![] }
    }

    /// How long its pictures are shown, in seconds. What the file says about the last one is a guess, so it counts like the others
    pub fn secs(&self) -> f64 {
        let all: u64 = self.pictures.iter().rev().skip(1).map(|p| p.1 as u64).sum();
        let n = self.pictures.len().saturating_sub(1).max(1);
        all as f64 / TICKS as f64 * (n + 1) as f64 / n as f64
    }

    /// how much later than decoded its first picture is shown
    fn first_later(&self) -> i32 {
        self.pictures.iter().scan(0i64, |t, p| { let at = *t + p.2 as i64; *t += p.1 as i64; Some(at) }).min().unwrap_or(0).clamp(0, i32::MAX as i64) as i32
    }

    pub fn bytes(&self) -> u64 {
        self.data.len() as u64
    }

    pub fn kind(&self) -> Kind {
        Kind { head: self.head.clone(), w: self.w, h: self.h }
    }

    /// the codec's four letters
    fn codec(&self) -> &[u8] {
        self.head.get(20..24).unwrap_or(&[])
    }

    /// it can go on in the same track
    pub fn goes_with(&self, first: &Kind) -> bool {
        (self.w, self.h) == (first.w, first.h) && self.codec() == first.head.get(20..24).unwrap_or(&[])
    }

    /// its pictures can be read with the first piece's header. H.264's and AV1's carry their own, but ffmpeg takes HEVC's out ("hvc1"), and
    /// another encoder after a restart writes another one
    pub fn same_header(&self, first: &Kind) -> bool {
        hevc_sets(&self.head) == hevc_sets(&first.head)
    }
}

/// VPS, SPS and PPS out of an HEVC track's header (none for another codec). Without zeros at their end: a recorder's first piece can have one
/// more or fewer there than all others
fn hevc_sets(stsd: &[u8]) -> Vec<&[u8]> {
    let read = || {
        let mut d = stsd.get(stsd.windows(4).position(|w| w == b"hvcC")? + 4 + 22..)?;
        let mut take = |n: usize| -> Option<&[u8]> {
            let (a, b) = d.split_at_checked(n)?;
            d = b;
            Some(a)
        };
        let mut sets = vec![];
        for _ in 0..take(1)?[0] {
            let head = take(3)?;
            let (kind, n) = (head[0] & 63, u16::from_be_bytes([head[1], head[2]]));
            for _ in 0..n {
                let len = take(2)?;
                let set = take(u16::from_be_bytes([len[0], len[1]]) as usize)?;
                if (32..=34).contains(&kind) {
                    sets.push(&set[..set.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1)]);
                }
            }
        }
        Some(sets)
    };
    read().unwrap_or_default()
}

/// What the picture track is
#[derive(Debug, Clone)]
pub(super) struct Kind {
    head: Vec<u8>,
    w: u32,
    h: u32,
}

/// Packets of one sound track, as the encoder gave them
#[derive(Debug, Default, Clone)]
pub(super) struct Packets {
    pub sizes: Vec<u32>,
    pub data: Vec<u8>,
}

/// Reads what the sound encoder writes to its pipe (an MP4 in fragments): first each track's header, then packets
pub(super) struct Pipe<R> {
    from: R,
    moof: Vec<u8>,
}

/// one thing out of the pipe
#[derive(Debug)]
pub(super) enum Heard {
    /// every track's stsd box
    Heads(Vec<Vec<u8>>),
    /// for every track
    Packets(Vec<Packets>),
}

impl<R: Read> Pipe<R> {
    pub fn new(from: R) -> Self {
        Pipe { from, moof: vec![] }
    }

    /// None = the encoder closed it
    pub fn next(&mut self) -> Res<Option<Heard>> {
        loop {
            let mut h = [0u8; 8];
            match self.from.read_exact(&mut h) {
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
                r => r.map_err(io_err)?,
            }
            let size = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as usize;
            let bad = || "the sound encoder's output can't be read".to_string(); // English for everybody
            // two seconds of seven tracks are 300 KB
            let len = size.checked_sub(8).filter(|n| *n < 64 << 20).ok_or_else(bad)?;
            let mut body = vec![0u8; len];
            self.from.read_exact(&mut body).map_err(io_err)?;
            match &h[4..8] {
                b"moov" => {
                    let heads = boxes(&body).filter(|b| &b.0 == b"trak")
                        .map(|b| inside(b.1, &[b"mdia", b"minf", b"stbl", b"stsd"]).map(|s| boxed(b"stsd", &[s]))).collect::<Option<Vec<_>>>();
                    return Ok(Some(Heard::Heads(heads.ok_or_else(bad)?)));
                }
                b"moof" => self.moof = body,
                b"mdat" => return Ok(Some(Heard::Packets(Self::packets(&self.moof, &body).ok_or_else(bad)?))),
                _ => {}
            }
        }
    }

    /// a fragment's packets by track. Places are counted from the start of its moof box (default-base-moof)
    fn packets(moof: &[u8], mdat: &[u8]) -> Option<Vec<Packets>> {
        let mut out: Vec<Packets> = vec![];
        for (_, traf) in boxes(moof).filter(|b| &b.0 == b"traf") {
            let tf = inside(traf, &[b"tfhd"])?;
            let flags = be32(tf, 0)? & 0xFF_FFFF;
            let track = (be32(tf, 4)? as usize).checked_sub(1).filter(|t| *t < 64)?;
            // what a trun leaves out: base (8), description (4), how long (4), size (4)
            let skip = [(0x1, 8), (0x2, 4), (0x8, 4)].iter().filter(|f| flags & f.0 != 0).map(|f| f.1).sum::<usize>();
            let usual = if flags & 0x10 != 0 { be32(tf, 8 + skip)? } else { 0 };
            if flags & 0x1 != 0 {
                return None; // places from the start of the file: not what I asked for
            }
            if out.len() <= track {
                out.resize(track + 1, Packets::default());
            }
            let mut at = 0usize;
            for (_, tr) in boxes(traf).filter(|b| &b.0 == b"trun") {
                let f = be32(tr, 0)? & 0xFF_FFFF;
                let n = be32(tr, 4)? as usize;
                let mut p = 8;
                if f & 0x1 != 0 {
                    // the moof's and the mdat's own heads lie in front
                    at = (be32(tr, p)? as usize).checked_sub(moof.len() + 16)?;
                    p += 4;
                }
                p += if f & 0x4 != 0 { 4 } else { 0 };
                for _ in 0..n {
                    p += if f & 0x100 != 0 { 4 } else { 0 };
                    let size = if f & 0x200 != 0 { p += 4; be32(tr, p - 4)? } else { usual };
                    p += if f & 0x400 != 0 { 4 } else { 0 } + if f & 0x800 != 0 { 4 } else { 0 };
                    out[track].data.extend(mdat.get(at..at + size as usize)?);
                    out[track].sizes.push(size);
                    at += size as usize;
                }
            }
        }
        Some(out)
    }
}

// ---- the file ----

/// where one piece's part of a track lies: (place in the file, how many pictures or packets)
type Chunk = (u64, u32);

/// what one piece added, as its line in pieces.txt says it
#[derive(Debug, Clone, PartialEq)]
struct Added {
    /// the file's length with it
    end: u64,
    /// of its data and of its rows in the side files
    sum: u32,
    /// where its data begins
    at: u64,
    /// for every track, the picture first: (how many, bytes)
    n: Vec<(u32, u32)>,
    /// how long its pictures are shown, in TICKS
    time: u64,
    /// the piece's number in the Record, SOUND_ONLY = just sound
    id: u32,
}
const SOUND_ONLY: u32 = u32::MAX;
/// `reopen`: the small files don't go with the big one
pub(super) const DAMAGED: &str = "the recording's index is damaged"; // English for everybody

impl Added {
    /// the last word is there only when the line is whole
    fn line(&self) -> String {
        let n: Vec<String> = self.n.iter().map(|(n, b)| format!("{n}:{b}")).collect();
        format!("{} {:08x} {} {} {} {} .\n", self.end, self.sum, self.at, self.time, self.id, n.join(" "))
    }
    fn read(l: &str) -> Option<Added> {
        let mut w = l.strip_suffix(" .")?.split(' ');
        let (end, sum, at) = (w.next()?.parse().ok()?, u32::from_str_radix(w.next()?, 16).ok()?, w.next()?.parse().ok()?);
        let (time, id) = (w.next()?.parse().ok()?, w.next()?.parse().ok()?);
        let n = w.map(|x| x.split_once(':').and_then(|(n, b)| Some((n.parse().ok()?, b.parse().ok()?)))).collect::<Option<Vec<_>>>()?;
        (!n.is_empty()).then_some(Added { end, sum, at, n, time, id })
    }
}

pub(super) struct Live {
    dir: PathBuf,
    f: File,
    /// how long the file is with its last whole piece
    len: u64,
    kind: Kind,
    /// every sound track's stsd box
    sound: Vec<Vec<u8>>,
    /// how much later than decoded the first picture is shown (0 without B-frames)
    first_later: i32,
    chunks: Vec<Vec<Chunk>>,
    /// how many pictures (first) and packets each track has
    count: Vec<u64>,
    /// how long the pictures are shown together, in TICKS
    time: u64,
    pieces: u32,
    /// how long pieces.txt is with the last whole piece's line
    listed: u64,
    /// every piece's number, and where its pictures begin (TICKS)
    begins: Vec<(u32, u64)>,
    /// how long each picture is shown in the finished file, when that isn't what v.idx says (`retime`)
    shown: Option<Vec<u32>>,
}

impl Live {
    fn side(&self, track: usize) -> PathBuf {
        side(&self.dir, track)
    }

    /// A new file in `dir` for pictures like `first` and these sound tracks
    pub fn new(dir: &Path, first: &Video, sound: Vec<Vec<u8>>) -> Res<Live> {
        let kind = first.kind();
        // never over a recording that is still there: `remove` first
        if fs::metadata(dir.join(FILE)).is_ok_and(|m| m.len() > 0) {
            return Err("there is a recording in this folder".into()); // English for everybody
        }
        let mut f = OpenOptions::new().read(true).write(true).create(true).truncate(true).open(dir.join(FILE)).map_err(io_err)?;
        let tracks = sound.len() + 1;
        for t in 0..tracks {
            File::create(side(dir, t)).map_err(io_err)?;
        }
        File::create(dir.join(PIECES)).map_err(io_err)?;
        let mut head = boxed(b"ftyp", &[b"isom", &512u32.to_be_bytes(), b"isomiso2iso5mp41"]);
        head.extend(spare(None));
        let first_later = first.first_later();
        let mut live = Live { dir: dir.into(), f: f.try_clone().map_err(io_err)?, len: 0, kind, sound, first_later, chunks: vec![vec![]; tracks], count: vec![0; tracks], time: 0, pieces: 0, listed: 0, begins: vec![], shown: None };
        for p in live.index(None)? {
            if let Part::Bytes(b) = p {
                head.extend(b);
            }
        }
        f.write_all(&head).map_err(io_err)?;
        live.len = head.len() as u64;
        Ok(live)
    }

    pub fn kind(&self) -> &Kind {
        &self.kind
    }
    /// how long the pictures so far are shown, in seconds
    pub fn secs(&self) -> f64 {
        self.time as f64 / TICKS as f64
    }
    pub fn len(&self) -> u64 {
        self.len
    }
    /// pictures, then packets of each sound track
    pub fn count(&self) -> &[u64] {
        &self.count
    }
    pub fn pieces(&self) -> usize {
        self.begins.len()
    }
    /// how much its index will need at most, with something to spare
    pub fn index_len(&self) -> u64 {
        self.count[0] * 24 + self.count[1..].iter().sum::<u64>() * 4 + self.chunks.iter().map(|c| c.len() as u64 * 20).sum::<u64>() + 1_000_000
    }
    /// Can a file on this drive be longer than `most`? Tried on the file itself, which is nearly there by then
    pub fn goes_past(&mut self, most: u64) -> bool {
        let ok = self.f.set_len(most + 1).is_ok();
        self.f.set_len(self.len).is_ok() && ok
    }
    /// every sound track's header, as the encoder gave it
    pub fn heads(&self) -> &[Vec<u8>] {
        &self.sound
    }
    /// the number of the last piece in it
    pub fn last(&self) -> Option<u32> {
        self.begins.last().map(|b| b.0)
    }
    pub fn first(&self) -> Option<u32> {
        self.begins.first().map(|b| b.0)
    }
    /// how long pieces.txt is now: cut back to that, `reopen` brings the file as it is at this moment
    pub fn listed(&self) -> u64 {
        self.listed
    }
    /// where a piece is, in seconds: from, to
    pub fn place_of(&self, id: u32) -> Option<(f64, f64)> {
        let i = self.begins.iter().rposition(|b| b.0 == id)?;
        let end = self.begins.get(i + 1).map_or(self.time, |b| b.1);
        Some((self.begins[i].1 as f64 / TICKS as f64, end as f64 / TICKS as f64))
    }
    /// every piece: its number, and where its pictures begin and end, in seconds
    pub fn places(&self) -> Vec<(u32, f64, f64)> {
        let secs = |t: u64| t as f64 / TICKS as f64;
        let ends = self.begins.iter().skip(1).map(|b| b.1).chain([self.time]);
        self.begins.iter().zip(ends).map(|(b, end)| (b.0, secs(b.1), secs(end))).collect()
    }

    /// A file that has only pictures gets these sound tracks, empty at first
    pub fn with_sound(&mut self, heads: Vec<Vec<u8>>) -> Res<()> {
        if !self.sound.is_empty() {
            return Err("it has its sound already".into()); // English for everybody
        }
        for t in 1..=heads.len() {
            File::create(self.side(t)).map_err(io_err)?;
        }
        self.chunks.resize(heads.len() + 1, vec![]);
        self.count.resize(heads.len() + 1, 0);
        self.sound = heads;
        Ok(())
    }

    /// The finished file shows its pictures at other times than they were added with. `when` = (which piece, a time in the file so far) -> the new
    /// time, both in seconds, never going back. `end` = where the file ends: the pictures after it are left out. Nothing on the drive changes
    pub fn retime(&mut self, when: &dyn Fn(usize, f64) -> f64, end: f64) -> Res<()> {
        let ticks = |s: f64| (s.max(0.0) * TICKS as f64).round() as u64;
        let (n, end) = (self.count[0], ticks(end));
        let mut f = io::BufReader::with_capacity(1 << 20, File::open(self.side(0)).map_err(io_err)?);
        let (mut shown, mut old, mut new, mut piece) = (Vec::with_capacity(n as usize), 0u64, 0u64, 0usize);
        while (shown.len() as u64) < n && new < end {
            let mut r = [0u8; PICTURE as usize];
            f.read_exact(&mut r).map_err(io_err)?;
            old += u32::from_be_bytes([r[4], r[5], r[6], r[7]]) as u64;
            while self.begins.get(piece + 1).is_some_and(|b| b.1 <= old) {
                piece += 1;
            }
            let next = if shown.len() as u64 + 1 == n { end } else { ticks(when(piece, old as f64 / TICKS as f64)).min(end) };
            let long = next.saturating_sub(new).clamp(1, u32::MAX as u64);
            shown.push(long as u32);
            new += long;
        }
        let mut left = shown.len() as u64;
        self.count[0] = left;
        self.chunks[0].retain_mut(|c| {
            c.1 = (c.1 as u64).min(left) as u32;
            left -= c.1 as u64;
            c.1 > 0
        });
        (self.time, self.shown) = (new, Some(shown));
        Ok(())
    }

    /// all its files, for the thread that has the drive write what it still holds: the pictures first
    pub fn files(&self) -> Vec<PathBuf> {
        let mut v = vec![self.dir.join(FILE)];
        v.extend((0..self.chunks.len()).map(|t| self.side(t)));
        v.push(self.dir.join(PIECES));
        v
    }

    /// Adds one piece: its video, shown until `until` seconds from the start of the Record, and the sound that came out of the encoder
    /// meanwhile. After an error the file is as long as before, and the same piece can be tried again.
    pub fn add(&mut self, id: u32, v: &Video, until: f64, sound: &[Packets]) -> Res<()> {
        let r = self.add_once(id, v, until, sound);
        if r.is_err() {
            self.cut_back();
        }
        r
    }

    /// Only sound: what the encoder still had when the last piece was in
    pub fn add_sound(&mut self, sound: &[Packets]) -> Res<()> {
        if sound.iter().all(|s| s.sizes.is_empty()) {
            return Ok(());
        }
        self.add(SOUND_ONLY, &Video::none(), 0.0, sound)
    }

    fn add_once(&mut self, id: u32, v: &Video, until: f64, sound: &[Packets]) -> Res<()> {
        // the last picture stays until the next piece begins
        let target = (until * TICKS as f64).round() as u64;
        let mut pictures = v.pictures.clone();
        // The first piece says for the whole file how much later than decoded a picture is shown. A recorder that started again can do that
        // differently, and all after it would be that much apart from its sound
        let other = self.first_later - v.first_later();
        pictures.iter_mut().for_each(|p| p.2 += other);
        let before: u64 = pictures.iter().rev().skip(1).map(|p| p.1 as u64).sum();
        if let Some(last) = pictures.last_mut() {
            last.1 = target.saturating_sub(self.time + before).clamp(1, 60 * TICKS as u64) as u32;
        }
        let none = Packets::default();
        let sound: Vec<&Packets> = (0..self.sound.len()).map(|t| sound.get(t).unwrap_or(&none)).collect();
        let bytes = v.data.len() + sound.iter().map(|s| s.data.len()).sum::<usize>();
        let moof = self.moof(&pictures, v.data.len(), &sound);
        let head = [&moof[..], &((bytes + 8) as u32).to_be_bytes(), b"mdat"].concat();
        let at = self.len + head.len() as u64;
        self.f.seek(SeekFrom::Start(self.len)).map_err(io_err)?;
        self.f.write_all(&head).map_err(io_err)?;
        let mut sum = Sum::new();
        for d in std::iter::once(&v.data).chain(sound.iter().map(|s| &s.data)) {
            self.f.write_all(d).map_err(io_err)?;
            sum.add(d);
        }
        // the rows of the index, then the line that makes all of it count
        let mut n = vec![(pictures.len() as u32, v.data.len() as u32)];
        let mut table: Vec<u8> = pictures.iter().flat_map(|p| be(&[p.0 | if p.3 { KEY } else { 0 }, p.1, p.2 as u32])).collect();
        for t in 0..self.chunks.len() {
            if t > 0 {
                table = be(&sound[t - 1].sizes);
                n.push((sound[t - 1].sizes.len() as u32, sound[t - 1].data.len() as u32));
            }
            sum.add(&table);
            put(&self.side(t), self.count[t] * row(t), &table)?;
        }
        let added = Added { end: at + bytes as u64, sum: sum.0, at, n, time: pictures.iter().map(|p| p.1 as u64).sum(), id };
        let line = added.line();
        put(&self.dir.join(PIECES), self.listed, line.as_bytes())?;
        self.listed += line.len() as u64;
        self.note(&added);
        Ok(())
    }

    /// counts a piece that is in the file
    fn note(&mut self, a: &Added) {
        let mut at = a.at;
        for (t, (n, bytes)) in a.n.iter().enumerate() {
            if *n > 0 {
                self.chunks[t].push((at, *n));
            }
            self.count[t] += *n as u64;
            at += *bytes as u64;
        }
        if a.id != SOUND_ONLY {
            self.begins.push((a.id, self.time));
        }
        self.time += a.time;
        self.len = a.end;
        self.pieces += 1;
    }

    /// how long each of its small files is with the last whole piece
    fn small_ones(&self) -> Vec<(PathBuf, u64)> {
        let mut v: Vec<(PathBuf, u64)> = (0..self.chunks.len()).map(|t| (self.side(t), self.count[t] * row(t))).collect();
        v.push((self.dir.join(PIECES), self.listed));
        v
    }

    /// Back to the last whole piece: the big file, and the small ones. When one can't be cut now (a virus scanner has it), the next piece
    /// still goes to its right place, see `put`
    fn cut_back(&mut self) {
        let _ = self.f.set_len(self.len);
        for (p, len) in self.small_ones() {
            if let Ok(f) = OpenOptions::new().write(true).open(p) {
                if f.metadata().is_ok_and(|m| m.len() > len) {
                    let _ = f.set_len(len);
                }
            }
        }
    }

    /// The drive was away (USB, a PC that slept): the old handle is of no use then. The file is opened again and cut back. An error when one of
    /// its files isn't as long as it was: what the drive hadn't written yet is gone, and only `reopen` finds out from where on
    pub fn open_again(&mut self) -> Res<()> {
        let f = OpenOptions::new().read(true).write(true).open(self.dir.join(FILE)).map_err(io_err)?;
        let mut short = f.metadata().map_err(io_err)?.len() < self.len;
        for (p, len) in self.small_ones() {
            short |= fs::metadata(p).map_err(io_err)?.len() < len;
        }
        if short {
            return Err("the recording's file is shorter than it was".into()); // English for everybody
        }
        self.f = f;
        self.cut_back();
        Ok(())
    }

    fn moof(&self, pictures: &[(u32, u32, i32, bool)], video: usize, sound: &[&Packets]) -> Vec<u8> {
        let build = |head: u32| {
            let mut at = head;
            let mut trafs: Vec<Vec<u8>> = vec![];
            // where its data lies, how long, how big, keyframe or not, shown later by
            let mut run = be(&[pictures.len() as u32, at]);
            for p in pictures {
                run.extend(be(&[p.1, p.0, if p.3 { 0x0200_0000 } else { 0x0101_0000 }, p.2 as u32]));
            }
            if !pictures.is_empty() {
                trafs.push(boxed(b"traf", &[&full(b"tfhd", 0, 0x02_0000, &[&be(&[1])]), &full(b"tfdt", 1, 0, &[&self.time.to_be_bytes()]), &full(b"trun", 1, 0xF01, &[&run])]));
            }
            at += video as u32;
            for (t, s) in sound.iter().enumerate().filter(|(_, s)| !s.sizes.is_empty()) {
                let run = [be(&[s.sizes.len() as u32, at]), be(&s.sizes)].concat();
                let from = self.count[t + 1] * PACKET as u64;
                trafs.push(boxed(b"traf", &[&full(b"tfhd", 0, 0x02_0028, &[&be(&[t as u32 + 2, PACKET, 0x0200_0000])]), &full(b"tfdt", 1, 0, &[&from.to_be_bytes()]), &full(b"trun", 0, 0x201, &[&run])]));
                at += s.data.len() as u32;
            }
            let mut parts = vec![full(b"mfhd", 0, 0, &[&be(&[self.pieces + 1])])];
            parts.extend(trafs);
            boxed(b"moof", &parts.iter().map(|p| &p[..]).collect::<Vec<_>>())
        };
        // the places are counted from the start of the moof, so its own length has to be known first
        let len = build(0).len() as u32;
        build(len + 8)
    }

    /// The index: `names` = the finished one with the sound tracks' names, None = the empty one at the front of the growing file
    fn index(&self, names: Option<&[String]>) -> Res<Vec<Part>> {
        let end = names.is_some();
        let ms = if end { self.time * 1000 / TICKS as u64 } else { 0 };
        let mut parts = vec![Part::Bytes(dated(b"mvhd", 0, 1000, ms, &[
            &be(&[0x1_0000, 0x0100_0000, 0, 0]), &MATRIX.map(u32::to_be_bytes).concat(), &be(&[0; 6]), &be(&[self.chunks.len() as u32 + 1])]))];
        for t in 0..self.chunks.len() {
            parts.extend(self.track(t, ms, names)?);
        }
        if !end {
            let trex: Vec<u8> = (0..self.chunks.len()).flat_map(|t| full(b"trex", 0, 0, &[&be(&[t as u32 + 1, 1, 0, 0, 0])])).collect();
            parts.push(Part::Bytes(boxed(b"mvex", &[&trex])));
        }
        Ok(wrap(b"moov", parts))
    }

    fn track(&self, t: usize, ms: u64, names: Option<&[String]>) -> Res<Vec<Part>> {
        let (picture, end) = (t == 0, names.is_some());
        let name = names.and_then(|n| n.get(t.wrapping_sub(1))).cloned().unwrap_or_default();
        // only the first sound track is switched on, as in every clip: a player that plays all that are on would play the voices twice
        let flags = if t <= 1 { 3 } else { 2 };
        let (w, h) = if picture { (self.kind.w << 16, self.kind.h << 16) } else { (0, 0) };
        let wide = ms > u32::MAX as u64;
        let when = if wide { [vec![0u8; 16], be(&[t as u32 + 1, 0]), ms.to_be_bytes().to_vec()].concat() } else { be(&[0, 0, t as u32 + 1, 0, ms as u32]) };
        let mut trak = vec![Part::Bytes(full(b"tkhd", wide as u8, flags, &[&when, &be(&[0, 0]), &be(&[if picture { 0 } else { 1 }, if picture { 0 } else { 0x0100_0000 }]),
            &MATRIX.map(u32::to_be_bytes).concat(), &be(&[w, h])]))];
        let from = if picture { self.first_later as u32 } else { PACKET };
        if from > 0 {
            // while it grows its length isn't known: 0 = to the end
            trak.push(Part::Bytes(boxed(b"edts", &[&if wide { full(b"elst", 1, 0, &[&be(&[1]), &ms.to_be_bytes(), &(from as u64).to_be_bytes(), &be(&[0x1_0000])]) }
                else { full(b"elst", 0, 0, &[&be(&[1, ms as u32, from, 0x1_0000])]) }])));
        }
        let units = if picture { TICKS } else { RATE };
        let long = if !end { 0 } else if picture { self.time } else { self.count[t] * PACKET as u64 };
        let handler = if name.is_empty() { if picture { "VideoHandler" } else { "SoundHandler" } } else { &name };
        let about = if picture { full(b"vmhd", 0, 1, &[&[0; 8]]) } else { full(b"smhd", 0, 0, &[&[0; 4]]) };
        let here = boxed(b"dinf", &[&full(b"dref", 0, 0, &[&be(&[1]), &full(b"url ", 0, 1, &[])])]);
        let minf = [vec![Part::Bytes(about), Part::Bytes(here)], wrap(b"stbl", self.tables(t, end)?)].into_iter().flatten().collect();
        let mdia = [vec![Part::Bytes(dated(b"mdhd", 0, units, long, &[&[0x55, 0xC4, 0, 0]])),
            Part::Bytes(full(b"hdlr", 0, 0, &[&[0; 4], if picture { b"vide" } else { b"soun" }, &[0; 12], handler.as_bytes(), &[0]]))], wrap(b"minf", minf)].into_iter().flatten().collect();
        trak.extend(wrap(b"mdia", mdia));
        if !name.is_empty() {
            trak.push(Part::Bytes(boxed(b"udta", &[&boxed(b"name", &[name.as_bytes()])]))); // what VLC and editors show
        }
        Ok(wrap(b"trak", trak))
    }

    fn tables(&self, t: usize, end: bool) -> Res<Vec<Part>> {
        let head = if t == 0 { self.kind.head.clone() } else { self.sound[t - 1].clone() };
        let table = |k: &[u8; 4], v: &[u32], per: usize| Part::Bytes(full(k, 0, 0, &[&be(&[(v.len() / per) as u32]), &be(v)]));
        if !end {
            return Ok(vec![Part::Bytes(head), table(b"stts", &[], 2), table(b"stsc", &[], 3), Part::Bytes(full(b"stsz", 0, 0, &[&be(&[0, 0])])), table(b"stco", &[], 1)]);
        }
        let n = self.count[t] as u32;
        let mut out = vec![Part::Bytes(head)];
        let sizes = if t == 0 {
            let (mut sizes, mut keys, mut shown, mut later) = (Vec::with_capacity(n as usize * 4), vec![], vec![], vec![]);
            let mut f = io::BufReader::with_capacity(1 << 20, File::open(self.side(0)).map_err(io_err)?);
            for i in 0..n {
                let mut r = [0u8; PICTURE as usize];
                f.read_exact(&mut r).map_err(io_err)?;
                let [size, dur, cts] = [0, 4, 8].map(|o| u32::from_be_bytes([r[o], r[o + 1], r[o + 2], r[o + 3]]));
                if size & KEY != 0 {
                    keys.push(i + 1);
                }
                sizes.extend((size & !KEY).to_be_bytes());
                more(&mut shown, self.shown.as_ref().map_or(dur, |s| s[i as usize]));
                more(&mut later, cts);
            }
            out.push(table(b"stts", &shown, 2));
            if later.iter().skip(1).step_by(2).any(|c| *c != 0) {
                // version 1 when a picture is shown before its time, see `add_once`
                let early = later.iter().skip(1).step_by(2).any(|c| (*c as i32) < 0);
                out.push(Part::Bytes(full(b"ctts", early as u8, 0, &[&be(&[later.len() as u32 / 2]), &be(&later)])));
            }
            if keys.len() < n as usize {
                out.push(table(b"stss", &keys, 1));
            }
            Part::Bytes(sizes)
        } else {
            out.push(table(b"stts", &if n > 0 { vec![n, PACKET] } else { vec![] }, 2));
            Part::Table(self.side(t), n as u64 * 4)
        };
        // how many each chunk has: a row only where it changes
        let mut per: Vec<u32> = vec![];
        for (i, c) in self.chunks[t].iter().enumerate() {
            if per.len() < 3 || per[per.len() - 2] != c.1 {
                per.extend([i as u32 + 1, c.1, 1]);
            }
        }
        out.push(table(b"stsc", &per, 3));
        out.extend(wrap(b"stsz", vec![Part::Bytes(be(&[0, 0, n])), sizes]));
        let places: Vec<u8> = self.chunks[t].iter().flat_map(|c| c.0.to_be_bytes()).collect();
        out.push(Part::Bytes(full(b"co64", 0, 0, &[&be(&[self.chunks[t].len() as u32]), &places])));
        Ok(out)
    }

    /// Makes an ordinary MP4 of it. `names` = the sound tracks' names. The front changes last: until then it is still the growing file
    pub fn finish(&mut self, names: &[String]) -> Res<()> {
        let r = self.finish_once(names);
        if r.is_err() {
            let _ = self.unfinish();
        }
        r
    }

    fn finish_once(&mut self, names: &[String]) -> Res<()> {
        if self.pieces == 0 {
            return Err("nothing was recorded".into());
        }
        let index = self.index(Some(names))?;
        self.f.set_len(self.len).map_err(io_err)?;
        self.f.seek(SeekFrom::Start(self.len)).map_err(io_err)?;
        let mut w = BufWriter::with_capacity(1 << 20, &self.f);
        for p in index {
            match p {
                Part::Bytes(b) => w.write_all(&b).map_err(io_err)?,
                Part::Table(p, n) => {
                    let got = io::copy(&mut File::open(p).map_err(io_err)?.take(n), &mut w).map_err(io_err)?;
                    if got != n {
                        return Err("the recording's index isn't whole".into()); // English for everybody
                    }
                }
            }
        }
        w.flush().map_err(io_err)?;
        drop(w);
        self.f.sync_data().map_err(io_err)?;
        self.front(Some(self.len - SPARE_AT))
    }

    /// back to the growing file, for ffmpeg to read its fragments or to go on
    pub fn unfinish(&mut self) -> Res<()> {
        self.front(None)?;
        self.f.set_len(self.len).map_err(io_err)
    }

    fn front(&mut self, mdat: Option<u64>) -> Res<()> {
        self.f.seek(SeekFrom::Start(SPARE_AT)).map_err(io_err)?;
        self.f.write_all(&spare(mdat)).map_err(io_err)?;
        self.f.sync_data().map_err(io_err)
    }

    /// A Record that was cut off: everything up to the last piece that is whole. `look` = how many of the last ones are read and compared
    /// with their checksums; what lies further back was on the drive long before. `again` = can what comes after this piece (None = after
    /// nothing) be taken once more? If not, nothing is cut: `DAMAGED`, the file stays as it is, and ffmpeg can read its fragments without the
    /// small files. Any other error = not now
    pub fn reopen(dir: &Path, look: usize, again: &dyn Fn(Option<u32>) -> bool) -> Res<Live> {
        let mut f = OpenOptions::new().read(true).write(true).open(dir.join(FILE)).map_err(io_err)?;
        let long = f.metadata().map_err(io_err)?.len();
        let bad = || DAMAGED.to_string();
        let cut = |e: io::Error| if e.kind() == io::ErrorKind::UnexpectedEof { DAMAGED.to_string() } else { io_err(e) };
        // the empty index at the front says what the tracks are
        let mut h = [0u8; 8];
        f.seek(SeekFrom::Start(SPARE_AT + 16)).map_err(io_err)?;
        f.read_exact(&mut h).map_err(cut)?;
        let size = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as usize;
        if &h[4..8] != b"moov" || !(16..1 << 20).contains(&size) {
            return Err(bad());
        }
        let mut moov = vec![0u8; size - 8];
        f.read_exact(&mut moov).map_err(cut)?;
        let traks: Vec<&[u8]> = boxes(&moov).filter(|b| &b.0 == b"trak").map(|b| b.1).collect();
        let heads: Vec<Vec<u8>> = traks.iter().map(|t| inside(t, &[b"mdia", b"minf", b"stbl", b"stsd"]).map(|s| boxed(b"stsd", &[s]))).collect::<Option<_>>().ok_or_else(bad)?;
        let first = traks.first().ok_or_else(bad)?;
        let tk = inside(first, &[b"tkhd"]).ok_or_else(bad)?;
        let (w, h) = (be32(tk, tk.len() - 8).ok_or_else(bad)? >> 16, be32(tk, tk.len() - 4).ok_or_else(bad)? >> 16);
        let first_later = inside(first, &[b"edts", b"elst"]).and_then(|e| be32(e, 12)).unwrap_or(0) as i32;
        let tracks = heads.len();
        let mut live = Live { dir: dir.into(), f, len: SPARE_AT + 16 + size as u64, kind: Kind { head: heads[0].clone(), w, h }, sound: heads[1..].to_vec(),
            first_later, chunks: vec![vec![]; tracks], count: vec![0; tracks], time: 0, pieces: 0, listed: 0, begins: vec![], shown: None };
        let mut rows = vec![];
        for t in 0..tracks {
            rows.push(match fs::metadata(live.side(t)) {
                Ok(m) => m.len() / row(t),
                Err(e) if e.kind() == io::ErrorKind::NotFound => 0,
                Err(e) => return Err(io_err(e)), // not now, which isn't the same as empty
            });
        }
        // a power cut can leave zeros at the end of a file, so it isn't always text to its end
        let list = match fs::read(dir.join(PIECES)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => vec![],
            r => r.map_err(io_err)?,
        };
        let text = String::from_utf8_lossy(&list).into_owned();
        let mut all: Vec<Added> = vec![];
        let (mut at, mut have) = (live.len, vec![0u64; tracks]);
        for a in text.lines().map_while(Added::read) {
            let sum: u64 = a.n.iter().map(|n| n.1 as u64).sum();
            have.iter_mut().zip(&a.n).for_each(|(h, n)| *h += n.0 as u64);
            if a.n.len() != tracks || a.at <= at || a.at + sum != a.end || a.end > long || have.iter().zip(&rows).any(|(h, r)| h > r) {
                break;
            }
            at = a.end;
            all.push(a);
        }
        // from the back: the first one that is right ends it
        let mut upto = all.len();
        let mut right = 0;
        let mut starts: Vec<Vec<u64>> = vec![vec![0; tracks]];
        for a in &all {
            let last = starts[starts.len() - 1].clone();
            starts.push(last.iter().zip(&a.n).map(|(s, n)| s + n.0 as u64).collect());
        }
        for i in (0..all.len()).rev() {
            if right == look {
                break;
            }
            if live.is_whole(&all[i], &starts[i])? {
                right += 1;
            } else {
                (upto, right) = (i, 0);
            }
        }
        // Behind that comes nothing, the index of a file that was nearly finished, or pictures. Pictures are only cut away when their pieces
        // are still there: a small file that is damaged or gone would cost the Record otherwise
        let end = all[..upto].last().map_or(live.len, |a| a.end);
        if long > end {
            let mut h = [0u8; 8];
            live.f.seek(SeekFrom::Start(end)).map_err(io_err)?;
            let index = match live.f.read_exact(&mut h) {
                Ok(()) => &h[4..8] == b"moov",
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => false,
                Err(e) => return Err(io_err(e)),
            };
            if !index && !again(all[..upto].iter().rev().map(|a| a.id).find(|id| *id != SOUND_ONLY)) {
                return Err(DAMAGED.into());
            }
        }
        all[..upto].iter().for_each(|a| live.note(a));
        live.listed = text.split_inclusive('\n').take(upto).map(|l| l.len() as u64).sum();
        live.unfinish()?;
        live.cut_back();
        Ok(live)
    }

    /// a piece's data and its rows in the side files are what its checksum says
    fn is_whole(&mut self, a: &Added, rows: &[u64]) -> Res<bool> {
        let mut sum = Sum::new();
        let mut add = |f: &mut File, at: u64, len: usize| {
            let mut b = vec![0u8; len];
            let r = f.seek(SeekFrom::Start(at)).and_then(|_| f.read_exact(&mut b));
            sum.add(&b);
            match r {
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(false),
                r => r.map(|_| true).map_err(io_err),
            }
        };
        if !add(&mut self.f, a.at, (a.end - a.at) as usize)? {
            return Ok(false);
        }
        for (t, from) in rows.iter().enumerate() {
            let mut f = File::open(self.side(t)).map_err(io_err)?;
            if !add(&mut f, from * row(t), a.n[t].0 as usize * row(t) as usize)? {
                return Ok(false);
            }
        }
        Ok(sum.0 == a.sum)
    }
}

const MATRIX: [u32; 9] = [0x1_0000, 0, 0, 0, 0x1_0000, 0, 0, 0, 0x4000_0000];

/// a header with two dates, a clock and a length: the long form only when the length needs it (over 13 hours of picture)
fn dated(kind: &[u8; 4], flags: u32, units: u32, long: u64, rest: &[&[u8]]) -> Vec<u8> {
    let wide = long > u32::MAX as u64;
    let head = if wide { [vec![0u8; 16], units.to_be_bytes().to_vec(), long.to_be_bytes().to_vec()].concat() } else { be(&[0, 0, units, long as u32]) };
    let mut parts: Vec<&[u8]> = vec![&head];
    parts.extend(rest);
    full(kind, wide as u8, flags, &parts)
}

/// the 16 bytes after the ftyp: empty, or the head of an mdat of that length
fn spare(mdat: Option<u64>) -> Vec<u8> {
    match mdat {
        None => [&16u32.to_be_bytes()[..], b"free", &[0; 8]].concat(),
        Some(n) => [&1u32.to_be_bytes()[..], b"mdat", &n.to_be_bytes()].concat(),
    }
}

/// (how many, value): one more of `v`
fn more(runs: &mut Vec<u32>, v: u32) {
    match runs.len() {
        n if n > 0 && runs[n - 1] == v => runs[n - 2] += 1,
        _ => runs.extend([1, v]),
    }
}

fn side(dir: &Path, track: usize) -> PathBuf {
    dir.join(if track == 0 { "v.idx".into() } else { format!("a{}.siz", track - 1) })
}

/// bytes one row takes in a track's side file
fn row(track: usize) -> u64 {
    if track == 0 { PICTURE } else { 4 }
}

/// `d` into a small file at its place, whatever a try that failed left behind it. Just adding it at the end would put every later row in the
/// wrong place, and a Record would end there
fn put(p: &Path, at: u64, d: &[u8]) -> Res<()> {
    let mut f = OpenOptions::new().write(true).open(p).map_err(io_err)?;
    if f.metadata().map_err(io_err)?.len() < at {
        return Err("a part of the recording's index is gone".into()); // English for everybody
    }
    f.set_len(at).and_then(|_| f.seek(SeekFrom::Start(at))).and_then(|_| f.write_all(d)).map_err(io_err)
}

/// The growing file and its small ones go, the big one first
pub(super) fn remove(dir: &Path) {
    let _ = fs::remove_file(dir.join(FILE));
    let _ = fs::remove_file(dir.join(PIECES));
    for t in 0..64 {
        if fs::remove_file(side(dir, t)).is_err() && t > 1 {
            break;
        }
    }
}

/// The drive is told to write all it still holds of these files. False = it said no. A yes after that says nothing about what was written
/// before: the system names a write that failed once and forgets it
pub(super) fn on_drive(files: &[PathBuf]) -> bool {
    // a test's drive says no once
    #[cfg(test)]
    if files.first().and_then(|f| f.parent()).is_some_and(|d| fs::remove_file(d.join("says-no")).is_ok()) {
        return false;
    }
    files.iter().all(|p| {
        // a virus scanner can hold a file for a moment
        let open = (0..12).find_map(|i| {
            if i > 0 {
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            match OpenOptions::new().append(true).open(p) {
                Err(e) if matches!(e.raw_os_error(), Some(32 | 33 | 5)) => None,
                r => Some(r),
            }
        });
        match open.map(|f| f.and_then(|f| f.sync_data())) {
            Some(Ok(())) => true,
            // some network drives don't know this at all, then there is nothing to wait for
            Some(Err(e)) => matches!(e.kind(), io::ErrorKind::Unsupported | io::ErrorKind::InvalidInput) || (cfg!(windows) && matches!(e.raw_os_error(), Some(1 | 50))),
            None => false,
        }
    })
}

/// CRC-32, eight bytes at a time would be faster, but a piece takes 10 ms this way and comes every 2 s
struct Sum(u32);
impl Sum {
    fn new() -> Sum {
        Sum(0)
    }
    fn add(&mut self, d: &[u8]) {
        const TABLE: [u32; 256] = {
            let (mut t, mut i) = ([0u32; 256], 0);
            while i < 256 {
                let (mut c, mut k) = (i as u32, 0);
                while k < 8 {
                    c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                    k += 1;
                }
                t[i] = c;
                i += 1;
            }
            t
        };
        self.0 = !d.iter().fold(!self.0, |c, b| TABLE[((c ^ *b as u32) & 0xFF) as usize] ^ (c >> 8));
    }
}

#[cfg(test)]
#[path = "livemp4_tests.rs"]
mod tests;
