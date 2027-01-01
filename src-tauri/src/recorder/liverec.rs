//! A Record's file is written while it runs (livemp4.rs), so that Stop only adds the index. Before, Stop copied hours of 2-second pieces
//! into one file: about 3 hours for a session of 7 to 12 hours on a slow drive (28 Dec 2026).
//!
//! `Rec` is one Record's folder, `<clips>/.records/<start>/`. Every buffer piece is copied into `raw/` at once and waits there in a line. It is
//! taken four pieces late: only then is it known where an app played (appmarks.rs) and where Echo's own sound is. ffmpeg takes the piece
//! apart, its pictures go into the file, its sound into one AAC encoder for the whole Record. A piece is deleted when its pictures and all
//! its sound are in the file, so an encoder that stops, or a crash, costs nothing: the pieces that are still there are heard again.
//!
//! The first six pieces are a trial: they stay until a file made of them was read back by ffmpeg. If that isn't right, this Record goes the
//! way Records went before (recfeed.rs), from its first piece. The server's switch off:record_live does the same for every new Record.

use super::livemp4::{Heard, Kind, Live, Packets, Pipe, Video};
use super::recfeed::{self, place, widen, Encoder, Feed, EARLY, ENDS, RATE};
use super::*;
use std::collections::VecDeque;
use std::sync::atomic::AtomicU8;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TryRecvError, TrySendError};

/// Server switch `off:record_live`: Records are joined after Stop, as before. Read when a Record starts
pub static OFF: AtomicBool = AtomicBool::new(false);

/// the folder in the clips folder for Records of this kind
pub(super) const HOME: &str = ".records";
/// how many newer pieces have to be there before one is taken
const BEHIND: usize = 4;
/// how many pieces the trial has
const TRIAL: usize = 6;
/// in the folder: the trial went well, and pieces are deleted from here on
const TRIED: &str = "tried";
/// what that file says when this ffmpeg can play such pieces without a word, so its errors at the end mean something
const LOOK: &str = "look";
/// the numbers of the pieces that aren't in the file
const LEFT: &str = "left.txt";
/// the number of this folder's first piece, when the ones before it became a Record of their own (`split`)
const FIRST: &str = "first.txt";
/// the pieces of a trial that failed, while they are taken the old way
const AGAIN: &str = "again";
/// all of those are taken: what is left of them can go
const TAKEN: &str = "taken";
/// This Record has its clip, and something held the big file when the folder should go
const SAVED: &str = "saved";
/// Sound this close to where it belongs just goes on (samples, 1.5 ms). AV1's pieces count in whole milliseconds, and putting that right at
/// every piece would be a click every 2 seconds
const NEAR: i64 = 72;
/// pieces in memory that wait for the drive, or for the encoder's first word
const MOST_WAITING: usize = 5;
/// an encoder that writes another header all the time doesn't get a recording for each of them
const MOST_PARTS: &str = "4";
/// a FAT32 drive ends a file here
const FAT32: u64 = 0xFFFF_FFFF;

/// the drive is at it, is done, said no (`refused`), or wasn't told yet
const WRITES: u8 = 0;
const WRITTEN: u8 = 1;
const FAILED: u8 = 2;
const IDLE: u8 = 3;
/// a drive that says no this often is only written to, and every piece stays until Stop
const REFUSALS: u32 = 3;
/// the sound encoder stands still when it takes nothing for this long
const STUCK: Duration = Duration::from_secs(if cfg!(test) { 4 } else { 20 });

type Res<T> = Result<T, String>;

/// where a Record that starts now keeps its pieces. An older Echo deletes a folder in .session that has no pieces it knows
pub(super) fn root(clips: &Path) -> PathBuf {
    clips.join(if OFF.load(Ordering::Relaxed) { ".session" } else { HOME })
}

/// Is this a folder with a file that grew, and that can be trusted?
pub(super) fn is_live(dir: &Path) -> bool {
    // without its mark only when nothing else of the Record is there
    dir.join(livemp4::FILE).is_file() && (dir.join(TRIED).is_file() || (raw_pieces(dir).is_empty() && !dir.join("v").is_dir()))
}

// ---- one piece taken apart ----

struct Parts {
    video: Video,
    /// the sound of all tracks, interleaved
    pcm: Vec<u8>,
    tracks: usize,
    /// how much later than the picture the sound starts, in seconds
    lead: f64,
    secs: f64,
}

/// (sound tracks, sound start - picture start in seconds, picture length if the headers say it)
fn starts(d: &[u8]) -> Option<(usize, f64, Option<f64>)> {
    if d.first() == Some(&0x47) {
        let t = recfeed::piece_timing(d)?;
        return Some((t.tracks, t.a0.map_or(0.0, |a| (a as f64 - t.vmin as f64) / 90000.0), Some(t.vlen)));
    }
    mkv_starts(d).map(|(n, lead)| (n, lead, None))
}

/// Matroska (AV1): how many sound tracks, and how much later than the picture the first of them starts
fn mkv_starts(d: &[u8]) -> Option<(usize, f64)> {
    // a number of 1 to 8 bytes; without its length mark for a size
    fn num(d: &[u8], at: usize, mark: bool) -> Option<(u64, usize)> {
        let first = *d.get(at)?;
        let n = first.leading_zeros() as usize + 1;
        if n > 8 {
            return None;
        }
        let start = if mark { first as u64 } else { first as u64 & (0xFF >> n) };
        Some((d.get(at + 1..at + n)?.iter().fold(start, |v, b| v << 8 | *b as u64), at + n))
    }
    let (mut at, mut tracks) = (0, Vec::<(u64, u64)>::new()); // each track: number, kind (1 picture, 2 sound)
    let (mut unit, mut cluster) = (1_000_000u64, 0i64);
    let (mut picture, mut sound) = (None::<i64>, None::<i64>);
    while let Some((id, a)) = num(d, at, true) {
        let Some((size, body)) = num(d, a, false) else { break };
        let end = body.saturating_add(size as usize).min(d.len());
        let value = || d[body..end].iter().take(8).fold(0u64, |v, b| v << 8 | *b as u64);
        // inside of these; everything else is one step
        if matches!(id, 0x18538067 | 0x1549A966 | 0x1F43B675 | 0x1654AE6B | 0xAE | 0xA0) {
            if id == 0xAE {
                tracks.push((0, 0));
            }
            at = body;
            continue;
        }
        match id {
            0x2AD7B1 => unit = value(),
            0xE7 => cluster = value() as i64,
            0xD7 => if let Some(t) = tracks.last_mut() { t.0 = value() },
            0x83 => if let Some(t) = tracks.last_mut() { t.1 = value() },
            0xA3 | 0xA1 => {
                let (n, b) = num(d, body, false)?;
                let t = cluster + i16::from_be_bytes([*d.get(b)?, *d.get(b + 1)?]) as i64;
                let first = |kind| tracks.iter().find(|t| t.1 == kind).is_some_and(|t| t.0 == n);
                if picture.is_none() && first(1) { picture = Some(t); }
                if sound.is_none() && first(2) { sound = Some(t); }
            }
            _ => {}
        }
        if picture.is_some() && sound.is_some() {
            break;
        }
        at = end;
    }
    let n = tracks.iter().filter(|t| t.1 == 2).count();
    let lead = (sound.unwrap_or(picture?) - picture?) as f64 * unit as f64 / 1e9;
    Some((if sound.is_some() { n } else { 0 }, lead))
}

/// ffmpeg writes the piece's pictures into `small`, and its sound comes back. `len` = the listed length of an AV1 piece
fn take_apart(piece: &Path, small: &Path, hevc: bool, len: Option<f64>) -> Res<Parts> {
    let (tracks, lead, long) = starts(&brokenpiece::read(piece).map_err(err)?).ok_or("its headers can't be read")?; // English for everybody
    let mut c = save::ffmpeg_save();
    // The first picture of a piece can be bigger than any fixed look, and an MP4 can't start without its size. ffmpeg stops looking when it knows
    // all tracks, so the whole piece as a limit costs nothing
    c.args(["-hide_banner", "-loglevel", "error", "-y", "-analyzeduration", "0", "-probesize", "512M", "-i"]).arg(piece)
        .args(["-map", "0:v", "-c:v", "copy", "-video_track_timescale", &livemp4::TICKS.to_string()])
        .args(if hevc { &["-tag:v", "hvc1"][..] } else { &[][..] })
        .args(["-f", "mp4"]).arg(small);
    if tracks > 0 {
        c.args(["-filter_complex", &recfeed::all_in_one(tracks), "-map", "[m]", "-f", "s16le", "pipe:1"]);
    }
    let o = c.stdout(Stdio::piped()).stderr(Stdio::piped()).output().map_err(err)?;
    let video = if o.status.success() { Video::read(small) } else {
        Err(String::from_utf8_lossy(&o.stderr).trim().lines().next().unwrap_or("ffmpeg failed").to_string())
    };
    let _ = fs::remove_file(small);
    let video = video?;
    let secs = len.or(long).unwrap_or_else(|| video.secs());
    Ok(Parts { video, pcm: o.stdout, tracks, lead, secs })
}

/// from, to, in seconds of a piece
type Spans = Vec<(f64, f64)>;

/// Apps that played to another output device than the recorded one: into the first track, for the time they did. `off` as `off_between` gives it,
/// in seconds from the start of `pcm`
fn mix_in(pcm: &mut [u8], tracks: usize, off: &[(u32, Option<Spans>)]) {
    for (i, f) in pcm.chunks_exact_mut(tracks * 4).enumerate() {
        let t = i as f64 / RATE as f64;
        for (k, when) in off {
            if when.as_ref().is_some_and(|w| !w.iter().any(|(a, b)| (*a..*b).contains(&t))) {
                continue;
            }
            for side in [0, 2] {
                let at = *k as usize * 4 + side;
                let sum = i16::from_le_bytes([f[side], f[side + 1]]).saturating_add(i16::from_le_bytes([f[at], f[at + 1]]));
                f[side..side + 2].copy_from_slice(&sum.to_le_bytes());
            }
        }
    }
}

// ---- the sound encoder ----

/// the encoder of recfeed.rs, writing to a pipe
struct Voice {
    enc: Encoder,
    /// what it hears, through a thread: writing to an encoder that stands still never ends
    to: Option<SyncSender<Vec<u8>>>,
    from: Receiver<Heard>,
    /// how many packets of each track to leave out: an encoder starts with a silent one, and only the first may be in the file
    skip: Vec<u32>,
}

impl Voice {
    fn start(tracks: usize, skip: Vec<u32>) -> Res<Voice> {
        let mut enc = Encoder::start(None, tracks)?;
        let (mut pipe, mut input) = (Pipe::new(enc.output().ok_or("no pipe")?), enc.input().ok_or("no pipe")?); // English for everybody
        let (out, from) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(Some(h)) = pipe.next() {
                if out.send(h).is_err() {
                    break;
                }
            }
        });
        let (to, sound) = std::sync::mpsc::sync_channel::<Vec<u8>>(4);
        std::thread::spawn(move || while sound.recv().is_ok_and(|b| input.write_all(&b).is_ok()) {});
        Ok(Voice { enc, to: Some(to), from, skip })
    }

    /// `silent` bytes of silence, then `pcm`. False = it stopped, or stands still
    fn hears(&self, silent: usize, pcm: &[u8]) -> bool {
        const PART: usize = 1 << 18;
        let quiet = (0..silent.div_ceil(PART)).map(|i| vec![0u8; PART.min(silent - i * PART)]);
        let Some(to) = &self.to else { return false };
        quiet.chain(pcm.chunks(PART).map(<[u8]>::to_vec)).all(|mut part| {
            let t0 = Instant::now();
            loop {
                part = match to.try_send(part) {
                    Ok(()) => return true,
                    Err(TrySendError::Full(p)) if t0.elapsed() < STUCK => p,
                    Err(_) => return false,
                };
                std::thread::sleep(Duration::from_millis(3));
            }
        })
    }

    /// It has to end now. What it said last
    fn over(mut self) -> String {
        self.to = None;
        self.enc.kill();
        self.enc.finish().err().unwrap_or_else(|| "it ended".into()) // English for everybody
    }
}

// ---- the Record ----

#[derive(Debug, Clone)]
struct Piece {
    n: u32,
    path: PathBuf,
    /// when it was finished (unix seconds)
    end: f64,
    /// listed length (AV1)
    len: Option<f64>,
}

pub(super) struct Rec {
    dir: PathBuf,
    live: Option<Live>,
    voice: Option<Voice>,
    /// the encoder stopped, or there wasn't one yet
    dead: bool,
    heads: Vec<Vec<u8>>,
    tracks: usize,
    kind: Option<Kind>,
    hevc: Option<bool>,
    /// samples sent to the encoder, counted from the Record's first picture
    written: i64,
    /// seconds of picture taken
    vpos: f64,
    /// the next piece's number: its line in ENDS
    n: u32,
    /// pieces to take, oldest first
    line: VecDeque<Piece>,
    /// taken, and not all of their sound is in the file: (piece, where it starts, the sample its sound ends at)
    fed: VecDeque<(Piece, f64, i64)>,
    /// pictures that aren't in the file yet: (number, video, until)
    waiting: VecDeque<(u32, Video, f64)>,
    /// sound out of the encoder that isn't in the file yet
    sound: Vec<Packets>,
    tried: bool,
    failed: bool,
    /// the first piece in the line couldn't be taken this often, and when it's tried again
    tries: u32,
    next_try: Instant,
    /// a test has no sound encoder
    #[cfg(test)]
    mute: bool,
    /// ffmpeg couldn't take that piece apart, so it may be the piece
    suspect: bool,
    /// ffmpeg's small file goes into the Record's folder: the temp folder didn't work
    near: bool,
    /// the encoder has said all it was sent
    ended: bool,
    /// The drive refused the file this often, and when it's tried again. `lost` = what is on the drive isn't what was written any more, so
    /// it has to be read again
    stuck: u32,
    next_write: Instant,
    lost: bool,
    /// how long a file can be here (FAT32 ends it at 4 GB), whether this drive takes longer ones, and whether that end is reached
    most: u64,
    big: bool,
    limit: bool,
    splitting: bool,
    full: bool,
    /// the lines of ENDS: when the pieces were finished
    ends: String,
    /// how the drive does with what it was last told to write (`WRITES`...), and what that was: so many pieces, the sound up to this sample,
    /// so much of pieces.txt
    synced: (Arc<AtomicU8>, usize, i64, u64),
    /// how much of pieces.txt it had when it last said yes (None = nobody knows, Echo was started again)
    kept: Option<u64>,
    /// how often it said no
    refusals: u32,
    /// the file was just read from the drive again (`read_again`)
    came_back: bool,
    /// how long Stop has waited for pieces that couldn't be copied
    late: Duration,
    /// the sound up to this sample is safely on the drive
    safe: i64,
}

impl Rec {
    pub fn new(dir: PathBuf) -> Rec {
        Rec { dir, live: None, voice: None, dead: true, heads: vec![], tracks: 0, kind: None, hevc: None, written: 0, vpos: 0.0, n: 0, line: VecDeque::new(), fed: VecDeque::new(),
            waiting: VecDeque::new(), sound: vec![], tried: false, failed: false, tries: 0, next_try: Instant::now(), #[cfg(test)] mute: false, suspect: false, near: false, ended: false, stuck: 0, next_write: Instant::now(), lost: false,
            most: FAT32, big: false, limit: false, splitting: false, full: false,
            ends: String::new(), synced: (Arc::new(AtomicU8::new(IDLE)), 0, 0, 0), kept: Some(0), refusals: 0, came_back: false, late: Duration::ZERO, safe: 0 }
    }

    /// A Record that was cut off goes on where its file ends
    fn resume(dir: &Path) -> Res<Rec> {
        let live = reopen(dir, 30)?;
        let mut r = Rec::new(dir.to_path_buf());
        let text = fs::read_to_string(dir.join(ENDS)).unwrap_or_default();
        let ends: Vec<f64> = text.lines().filter_map(|l| l.trim().parse().ok()).collect();
        let first = first_of(dir).min(live.first().unwrap_or(u32::MAX));
        let lens = save::listed_lengths(&dir.join("raw"));
        for path in raw_pieces(dir) {
            let Some(n) = number(&path) else { continue };
            let len = path.file_name().and_then(|f| lens.get(f.to_str()?).copied());
            let p = Piece { n, end: ends.get(n.wrapping_sub(first) as usize).copied().unwrap_or(0.0), len, path };
            match live.place_of(n) {
                Some((from, to)) => r.fed.push_back((p, from, (to * RATE as f64) as i64)),
                None if live.last().is_none_or(|l| n > l) => r.line.push_back(p),
                None => {} // it was left out
            }
        }
        // one whose sound is all there is only kept for its neighbours
        let heard = heard_upto(&live);
        if r.line.is_empty() && r.fed.iter().all(|f| f.2 <= heard) {
            r.fed.clear();
        }
        let next = live.last().map_or(first, |n| n + 1);
        r.n = (first + ends.len() as u32).max(next);
        // pieces that were in the part that is gone, and are gone themselves
        let left = left_out(dir);
        for n in (next..r.n).filter(|n| !left.contains(n) && !r.line.iter().any(|p| p.n == *n)) {
            r.leave_out(n);
        }
        (r.heads, r.tracks, r.kind, r.vpos, r.tried) = (live.heads().to_vec(), live.heads().len(), Some(live.kind().clone()), live.secs(), true);
        (r.live, r.ends, r.kept) = (Some(live), text, None);
        Ok(r)
    }

    /// Takes a finished buffer piece into the line. False = it couldn't be copied now, it has to come again
    pub fn queue(&mut self, piece: &Path, end: f64, len: Option<f64>) -> bool {
        if !brokenpiece::usable(piece, &mut { brokenpiece::PATIENCE }) {
            if brokenpiece::is_held(piece) {
                return false; // a virus scanner has it, that says nothing about what's in it
            }
            log_line(&format!("session: a piece after piece {} has nothing in it - left out", self.n));
            let line = format!("{}{end:.3}\n", recjoin::LEFT);
            recfeed::append(&self.dir, ENDS, &line);
            self.ends += &line;
            return true;
        }
        let raw = self.dir.join("raw");
        let _ = fs::create_dir_all(&raw);
        let name = format!("{:06}.ts", self.n);
        let path = raw.join(&name);
        // a piece out of the memory buffer was written into this folder just now: that file is mine already
        let ok = (piece.starts_with(&self.dir) && fs::rename(piece, &path).is_ok()) || fs::copy(piece, &path).is_ok();
        if !ok {
            let _ = fs::remove_file(&path); // half a copy
            return false;
        }
        // Echo's own sounds are found by when a piece was recorded
        if let (Ok(f), true) = (fs::File::options().write(true).open(&path), end > 0.0) {
            let _ = f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs_f64(end));
        }
        if let Some(l) = len {
            recfeed::append(&raw, save::PIECE_LIST, &format!("{name},0,{l:.6}\n"));
        }
        // the pieces are counted by these lines, so without it this one comes again
        if fs::File::options().create(true).append(true).open(self.dir.join(ENDS)).and_then(|mut f| f.write_all(format!("{end:.3}\n").as_bytes())).is_err() {
            let _ = fs::remove_file(&path);
            return false;
        }
        self.ends += &format!("{end:.3}\n");
        self.line.push_back(Piece { n: self.n, path, end, len });
        self.n += 1;
        true
    }

    /// the encoder's words so far
    fn hear(&mut self) {
        let Some(v) = &mut self.voice else { return };
        loop {
            match v.from.try_recv() {
                Ok(h) => take_in(h, &mut v.skip, &mut self.heads, &mut self.sound),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.dead = true;
                    return;
                }
            }
        }
    }

    /// packets of each sound track that are in the file or wait for it
    fn out(&self) -> Vec<u64> {
        (0..self.tracks).map(|t| self.live.as_ref().map_or(0, |l| l.count()[t + 1]) + self.sound.get(t).map_or(0, |s| s.sizes.len() as u64)).collect()
    }

    /// Starts the sound encoder, for the first time or again after it stopped. What it had and didn't give back is sent once more: those
    /// pieces are still here
    fn speak(&mut self) -> Res<()> {
        self.hear();
        if let Some(v) = self.voice.take() {
            log_line(&format!("session: the sound encoder stopped ({}) - started again", v.over()));
        }
        let out = self.out();
        let least = out.iter().copied().min().unwrap_or(0);
        // packet k holds the samples up to k * 1024, the first one none
        let skip = out.iter().map(|n| if least == 0 { *n as u32 } else { (1 + n - least) as u32 }).collect();
        self.written = least.saturating_sub(1) as i64 * livemp4::PACKET as i64;
        #[cfg(test)]
        if self.mute || self.dir.join("mute").exists() {
            return Err("no encoder in this test".into());
        }
        self.voice = Some(Voice::start(self.tracks, skip)?);
        (self.dead, self.ended) = (false, false);
        for (p, at, end) in self.fed.clone() {
            if end > self.written {
                let r = self.apart(&p).and_then(|mut parts| self.say(&mut parts, &p, at));
                // half of it is said: from the start the next time
                self.dead = r.is_err();
                r?;
            }
        }
        Ok(())
    }

    fn apart(&mut self, p: &Piece) -> Res<Parts> {
        let known = self.hevc.is_some();
        self.apart_once(p).or_else(|e| {
            // the recorder can go on in H.264 by itself when HEVC fails, and ffmpeg refuses the other one's name
            self.hevc = None;
            if known { self.apart_once(p) } else { Err(e) }
        })
    }

    fn apart_once(&mut self, p: &Piece) -> Res<Parts> {
        let hevc = match self.hevc.or_else(|| recfeed::piece_is_hevc(&p.path)) {
            Some(h) => *self.hevc.insert(h),
            None => return Err("ffprobe can't say what is in it".into()), // English for everybody
        };
        // Echo's own sound can lie across pieces, so its neighbours are looked at with it
        let i = self.line.iter().position(|l| l.n == p.n);
        let before = self.fed.iter().map(|f| &f.0).filter(|f| f.n < p.n && f.path.is_file()).map(|f| f.path.clone()).collect::<Vec<_>>();
        let after = self.line.iter().skip(i.map_or(0, |i| i + 1)).take(2).map(|l| l.path.clone());
        let mut near: Vec<PathBuf> = before[before.len().saturating_sub(2)..].to_vec();
        let here = near.len();
        near.push(p.path.clone());
        near.extend(after);
        let (clean, _copies) = ownsound::without(&near, &self.dir);
        // Not into the clips folder: Windows can keep ffmpeg out of it and let Echo in (sidewrite.rs). Did that fail, then there, and it stays
        // with the one that works
        let place = if self.near { self.dir.clone() } else { std::env::temp_dir() };
        let small = place.join(format!("echo-piece-{}-{}.mp4", std::process::id(), self.dir.file_name().unwrap_or_default().to_string_lossy()));
        let r = take_apart(clean.get(here).unwrap_or(&p.path), &small, hevc, p.len);
        self.near ^= r.is_err();
        r
    }

    /// The piece's sound into the encoder, `at` = where its first picture is
    fn say(&mut self, x: &mut Parts, p: &Piece, at: f64) -> Res<()> {
        let frame = self.tracks * 4;
        let end = ((at + x.secs) * RATE as f64).round() as i64;
        let mut pcm = if x.tracks == 0 { vec![] } else { widen(&x.pcm, x.tracks, self.tracks) };
        if self.tracks == 7 && p.end > 0.0 {
            let ms = |s: f64| (s * 1000.0) as u64;
            mix_in(&mut pcm, 7, &appmarks::off_between(audio::mix_apps(), ms(p.end - x.secs), ms(p.end)));
        }
        let target = if pcm.is_empty() { end } else { ((at + x.lead) * RATE as f64).round() as i64 };
        let (pad, cut) = if (target - self.written).abs() <= NEAR { (0, 0) } else { place(target, self.written) };
        let from = if pcm.is_empty() { 0 } else { (cut as usize * frame).min(pcm.len()) };
        let Some(voice) = &mut self.voice else {
            self.dead = true;
            return Err("no sound encoder".into()); // English for everybody
        };
        if !voice.hears(pad as usize * frame, &pcm[from..]) {
            self.dead = true;
            return Err("the sound encoder stopped".into()); // English for everybody
        }
        self.written += pad as i64 + ((pcm.len() - from) / frame) as i64;
        Ok(())
    }

    /// Does one thing that is due. False = nothing can be done now. `all` = Stop was pressed, nothing newer will come
    pub fn step(&mut self, all: bool) -> bool {
        if self.failed {
            return false;
        }
        self.hear();
        self.write();
        if !self.tried && self.taken() >= TRIAL && self.live.as_ref().is_some_and(|l| l.count().iter().all(|n| *n > 0)) {
            self.trial();
            return true;
        }
        if self.waiting.len() > MOST_WAITING || self.line.len() <= if all { 0 } else { BEHIND } || Instant::now() < self.next_try {
            return false;
        }
        let p = self.line[0].clone();
        let r = self.take();
        match r {
            Ok(()) => (self.tries, self.next_try) = (0, Instant::now()),
            Err(why) => self.trouble(&p, &why, all),
        }
        true
    }

    /// pieces that are in the file
    fn taken(&self) -> usize {
        self.live.as_ref().map_or(0, |l| l.pieces())
    }

    /// the first piece in the line
    fn take(&mut self) -> Res<()> {
        let p = self.line[0].clone();
        self.suspect = true;
        let mut x = self.apart(&p)?;
        self.suspect = false;
        if self.tracks > 0 && x.tracks > self.tracks && self.fed.len() <= EARLY as usize && !self.tried {
            // the first pieces after a start of the recorder can have fewer sound tracks: those seconds are left out, not the tracks
            log_line(&format!("session: the first piece(s) had {} sound track(s), now {} - started again without them", self.tracks, x.tracks));
            self.again_from_here();
        }
        if self.kind.as_ref().is_some_and(|k| !x.video.goes_with(k)) {
            // H.264 that became HEVC was taken apart under the other name
            self.hevc = None;
            x = self.apart(&p)?;
        }
        if self.kind.as_ref().is_some_and(|k| !x.video.goes_with(k) || (!x.video.same_header(k) && !self.dir.with_extension(MOST_PARTS).exists())) {
            log_line("session: the picture has another size, format or encoder from here on - a second recording");
            self.split()?;
            if self.line.front().is_none_or(|l| l.n != p.n) {
                return Ok(()); // the drive was away meanwhile, and older ones come first again
            }
        }
        if self.tracks == 0 {
            self.tracks = x.tracks.max(1);
        }
        if self.dead {
            self.speak()?;
        }
        let at = self.vpos;
        // when the encoder stops in the middle of this, the next step sends it again from `fed`
        let said = self.say(&mut x, &p, at);
        self.vpos += x.secs;
        self.kind.get_or_insert_with(|| x.video.kind());
        self.waiting.push_back((p.n, x.video, self.vpos));
        self.fed.push_back((p, at, (self.vpos * RATE as f64) as i64));
        self.line.pop_front();
        if let Err(why) = said {
            log_line(&format!("session: {why}"));
        }
        self.write();
        Ok(())
    }

    /// The pictures that wait go into the file, with the sound that has come out of the encoder
    fn write(&mut self) {
        let now = Instant::now();
        if self.lost && (now < self.next_write || self.read_again().is_err()) {
            return;
        }
        if self.dead && !self.ended && !self.fed.is_empty() && now >= self.next_try {
            if let Err(e) = self.speak() {
                log_line(&format!("session: the sound encoder didn't start: {e}"));
                self.next_try = Instant::now() + Duration::from_secs(2);
            }
        }
        if self.heads.len() < self.tracks || self.heads.is_empty() || now < self.next_write {
            return;
        }
        while let Some((n, bytes)) = self.waiting.front().map(|w| (w.0, w.1.bytes())) {
            if !self.fits(bytes) {
                if !self.splitting {
                    log_line("session: this drive ends a file at 4 GB - a second recording from here");
                    self.limit = true;
                    if let Err(e) = self.split() {
                        log_line(&format!("session: {e}"));
                        self.next_write = Instant::now() + Duration::from_secs(1);
                    }
                }
                return;
            }
            let Some((_, v, until)) = self.waiting.front() else { return };
            let r = match &mut self.live {
                Some(l) => l.add(n, v, *until, &self.sound),
                None => Live::new(&self.dir, v, self.heads.clone()).and_then(|l| self.live.insert(l).add(n, v, *until, &self.sound)),
            };
            if let Err(e) = r {
                self.cant_write(&e);
                return;
            }
            self.stuck = 0;
            self.sound.clear();
            self.waiting.pop_front();
        }
        self.let_go();
    }

    /// Room for these pictures below the longest file this drive takes, with the index that comes after them?
    fn fits(&mut self, pictures: u64) -> bool {
        let sound: usize = self.sound.iter().map(|s| s.data.len()).sum();
        let Some(live) = &mut self.live else { return true };
        // what the encoder still has comes too
        if self.big || live.len() + live.index_len() + pictures + sound as u64 + 4_000_000 <= self.most {
            return true;
        }
        self.big = self.most == FAT32 && live.goes_past(FAT32);
        self.big
    }

    /// The drive didn't take it: it dropped out for a moment, or is full. The file is opened again, and all of it waits
    fn cant_write(&mut self, why: &str) {
        self.stuck += 1;
        if self.stuck % 20 == 1 {
            log_line(&format!("session: the drive didn't take a piece ({why}) - tried again"));
        }
        self.next_write = Instant::now() + Duration::from_secs(1);
        let gone = match &mut self.live {
            Some(l) => l.open_again().is_err(),
            None if self.tried => true,
            None => {
                // an earlier start that couldn't be deleted is in the way
                livemp4::remove(&self.dir);
                true
            }
        };
        if gone && self.tried {
            self.lost = true;
        } else if gone && self.stuck > 20 {
            self.failed = true; // every piece is still here
        }
    }

    /// The Record as the drive has it. What it lost is taken again from its pieces: they go only after the drive said it has written them
    fn read_again(&mut self) -> Res<()> {
        self.next_write = Instant::now() + Duration::from_secs(1);
        self.live = None;
        if let Some(v) = self.voice.take() {
            v.over();
        }
        // the times are counted by their lines
        let ends = self.dir.join(ENDS);
        if fs::read_to_string(&ends).map_err(err)? != self.ends {
            fs::write(&ends, &self.ends).map_err(err)?;
        }
        if let (Some(kept), true) = (self.kept, self.synced.0.load(Ordering::Relaxed) == FAILED) {
            let list = fs::File::options().write(true).open(self.dir.join(livemp4::PIECES)).map_err(err)?;
            if list.metadata().map_err(err)?.len() > kept {
                list.set_len(kept).map_err(err)?;
            }
        }
        let r = Rec::resume(&self.dir)?;
        log_line(&format!("session: the drive is back, the recording goes on after {:.0} s", r.vpos));
        *self = Rec { kept: self.kept, refusals: self.refusals, came_back: true, late: self.late, ..r }.like(self);
        Ok(())
    }

    /// The drive said it couldn't write what it had taken. It says that only once, and what was in the file since its last yes can be anything:
    /// all of that is taken again from the pieces. False = it isn't worth another try
    fn refused(&mut self) -> bool {
        self.refusals += 1;
        let again = self.refusals < REFUSALS && self.kept.is_some();
        log_line(&format!("session: the drive couldn't write a part of the recording - {}", if again { "it is written once more" } else { "all pieces stay until Stop" }));
        if again {
            (self.lost, self.next_write) = (true, Instant::now() + Duration::from_secs(1));
        } else {
            self.refusals = REFUSALS;
        }
        again
    }

    /// all it holds is on the drive, or this is a drive that doesn't say
    fn on_drive(&self) -> bool {
        let mut files = self.live.as_ref().map(|l| l.files()).unwrap_or_default();
        files.push(self.dir.join(ENDS));
        self.refusals >= REFUSALS || livemp4::on_drive(&files)
    }

    /// what is known about this PC and its drive stays
    fn like(self, was: &Rec) -> Rec {
        #[cfg(test)]
        return Rec { near: was.near, full: was.full, most: was.most, big: was.big, n: self.n.max(was.n), mute: was.mute, ..self };
        #[cfg(not(test))]
        Rec { near: was.near, full: was.full, most: was.most, big: was.big, n: self.n.max(was.n), ..self }
    }

    /// Now and then the drive is told to write what it still holds. Pieces whose pictures and sound it had by then go: what is written after
    /// that can be lost when the power goes
    fn let_go(&mut self) {
        if !self.tried || self.live.is_none() {
            return;
        }
        let drive = self.synced.0.load(Ordering::Relaxed);
        if drive == WRITTEN {
            (self.safe, self.kept) = (self.synced.2, Some(self.synced.3));
        } else if drive == FAILED && self.refusals < REFUSALS && self.refused() {
            return;
        }
        let Some(live) = &self.live else { return };
        // two stay in any case, see `apart`
        while self.fed.len() > 2 && self.fed[0].2 <= self.safe && live.place_of(self.fed[0].0.n).is_some() {
            if let Some((p, ..)) = self.fed.pop_front() {
                let _ = fs::remove_file(&p.path);
            }
        }
        // in a thread of its own: a slow drive takes its time for it
        if drive != WRITES && self.refusals < REFUSALS && live.pieces() >= self.synced.1 + 5 {
            self.synced = (Arc::new(AtomicU8::new(WRITES)), live.pieces(), heard_upto(live), live.listed());
            let (mut files, done) = (live.files(), self.synced.0.clone());
            files.push(self.dir.join(ENDS));
            std::thread::spawn(move || {
                done.store(if livemp4::on_drive(&files) { WRITTEN } else { FAILED }, Ordering::Relaxed);
            });
        }
    }

    /// The first piece in the line couldn't be taken. Only one that fails while another one works is broken itself; else it's ffmpeg or the
    /// drive, and all of them wait
    fn trouble(&mut self, p: &Piece, why: &str, all: bool) {
        self.tries += 1;
        self.next_try = Instant::now() + Duration::from_millis(if all { 300 } else { 2000 });
        if self.tries % 20 == 1 {
            log_line(&format!("session: piece {} can't be taken now: {why}", p.n));
        }
        // one that somebody else holds open isn't broken either
        if self.tries < 2 || !self.suspect || brokenpiece::is_held(&p.path) {
            return;
        }
        let other = self.line.get(1).cloned().or_else(|| self.fed.back().map(|f| f.0.clone()));
        // the very last one with nothing to compare it to: a few tries, then its 2 seconds are given up
        let works = other.map_or(all && self.tries > 10, |o| self.apart(&o).is_ok() || self.apart(&o).is_ok());
        let near = self.near;
        // once more the way that worked for the other one
        let broken = works && self.apart(p).is_err();
        self.near = near;
        if broken {
            log_line(&format!("session: piece {} is broken - left out", p.n));
            self.leave_out(p.n);
            let _ = fs::create_dir_all(self.dir.join("aside")).and_then(|_| fs::rename(&p.path, self.dir.join("aside").join(p.path.file_name().unwrap_or_default())));
            self.line.pop_front();
            (self.tries, self.next_try) = (0, Instant::now());
        }
    }

    fn leave_out(&self, n: u32) {
        recfeed::append(&self.dir, LEFT, &format!("{n}\n"));
    }

    /// everything so far is dropped, the first piece in the line is the Record's first
    fn again_from_here(&mut self) {
        if let Some(v) = self.voice.take() {
            v.over();
        }
        self.live = None;
        livemp4::remove(&self.dir);
        for (p, ..) in std::mem::take(&mut self.fed) {
            self.leave_out(p.n);
            let _ = fs::remove_file(p.path);
        }
        self.waiting.clear();
        self.sound.clear();
        self.heads.clear();
        (self.dead, self.tracks, self.kind, self.written, self.vpos) = (true, 0, None, 0, 0.0);
    }

    /// The first pieces as a finished file, read back by ffmpeg. Then it goes on growing
    fn trial(&mut self) {
        let Some(live) = &mut self.live else { return };
        let t0 = Instant::now();
        let clean = self.fed.front().is_none_or(|f| decodes(&f.0.path, 0.0).is_ok());
        let r = live.finish(&[]).and_then(|_| right(&self.dir.join(livemp4::FILE), live, clean));
        let r = live.unfinish().and(r).and_then(|_| fs::write(self.dir.join(TRIED), if clean { LOOK } else { "" }).map_err(err));
        match r {
            Ok(()) => {
                self.tried = true;
                log_line(&format!("session: the file is written while it records (tried with {} pieces in {} ms)", live.pieces(), t0.elapsed().as_millis()));
            }
            Err(e) => {
                log_line(&format!("session: the file that grows isn't right ({e}) - this recording is joined after Stop, as before"));
                self.failed = true;
            }
        }
    }

    /// What is taken so far becomes a Record of its own in a folder next to this one, saved after Stop. This one goes on with the pieces
    /// that are left
    fn split(&mut self) -> Res<()> {
        self.splitting = true;
        let r = self.split_here();
        self.splitting = false;
        r
    }

    fn split_here(&mut self) -> Res<()> {
        self.came_back = false;
        self.end_sound()?;
        if self.lost || self.came_back {
            return Err("the drive was away".into()); // the next piece comes to the same end // English for everybody
        }
        if self.live.is_none() || !(self.waiting.is_empty() || self.limit) {
            return Err("the first part isn't written yet".into()); // English for everybody
        }
        if !self.tried {
            self.trial();
        }
        let Some(files) = self.live.as_ref().filter(|_| !self.failed).map(|l| l.files()) else { return Err("the first part isn't right".into()) }; // English for everybody
        if !self.on_drive() {
            self.synced.0 = Arc::new(AtomicU8::new(FAILED));
            self.refused();
            return Err("the drive didn't write the first part".into()); // English for everybody
        }
        // the first piece that isn't in it
        let from = self.waiting.front().map(|w| w.0).or(self.line.front().map(|p| p.n)).unwrap_or(self.n);
        let (part, rest, start) = self.part_folder(from)?;
        // Before the file moves: without this number the first part's last pieces would be joined with these, in another size or format
        let was = fs::read(self.dir.join(FIRST)).unwrap_or_else(|_| b"0".to_vec());
        fs::write(self.dir.join(FIRST), from.to_string()).map_err(err)?;
        // The folder has all it needs by now, and the big file comes last: from then on it's a Record like any other
        (self.live, self.lost) = (None, true);
        let to = |f: &PathBuf| part.join(f.file_name().unwrap_or_default());
        for (i, f) in files.iter().enumerate().rev() {
            if let Err(e) = rename_patient(f, &to(f)) {
                let _ = fs::write(self.dir.join(FIRST), &was);
                if files[i + 1..].iter().all(|f| rename_patient(&to(f), f).is_ok()) {
                    let _ = fs::remove_dir_all(&part);
                }
                return Err(e);
            }
        }
        // the times of its pieces went with it. Without the right ones the bookmarks of this part are off, nothing else
        let _ = fs::write(self.dir.join(ENDS), &rest);
        [LEFT, TRIED].iter().for_each(|f| { let _ = fs::remove_file(self.dir.join(f)); });
        recfeed::write_info(&self.dir, start);
        for (p, ..) in std::mem::take(&mut self.fed).into_iter().rev() {
            if p.n < from { let _ = fs::remove_file(&p.path); } else { self.line.push_front(p); }
        }
        *self = Rec { ends: rest, line: std::mem::take(&mut self.line), refusals: self.refusals, late: self.late, ..Rec::new(self.dir.clone()) }.like(self);
        Ok(())
    }

    /// The folder for the part before piece `from`, with everything but the recording itself. Also the times of the pieces that stay, and
    /// when the first of them was recorded
    fn part_folder(&self, from: u32) -> Res<(PathBuf, String, u64)> {
        let mut i = 1;
        while self.dir.with_extension(i.to_string()).exists() {
            i += 1;
        }
        let part = self.dir.with_extension(i.to_string());
        let text = fs::read_to_string(self.dir.join(ENDS)).map_err(err)?;
        let mut seen = first_of(&self.dir);
        let (a, b): (Vec<&str>, Vec<&str>) = text.lines().partition(|l| { let here = seen < from; seen += !l.starts_with(recjoin::LEFT) as u32; here });
        let lines = |v: &[&str]| v.iter().map(|l| format!("{l}\n")).collect::<String>();
        let start = b.iter().find_map(|l| l.parse::<f64>().ok()).unwrap_or(0.0) as u64;
        if let Err(e) = fs::create_dir_all(&part).and_then(|_| fs::write(part.join(ENDS), lines(&a))).and_then(|_| fs::copy(self.dir.join(TRIED), part.join(TRIED))) {
            let _ = fs::remove_dir_all(&part); // nothing of the recording is in it yet
            return Err(err(e));
        }
        for f in [LEFT, FIRST, recfeed::INFO, recfeed::MARKS] {
            let _ = fs::copy(self.dir.join(f), part.join(f));
        }
        Ok((part, lines(&b), start))
    }

    /// The encoder is told that this was all, and the rest of its sound goes into the file. An error = not all of it did, and the pieces with
    /// that sound have to stay
    fn end_sound(&mut self) -> Res<()> {
        let mut why = String::from("it didn't start"); // English for everybody
        for _ in 0..3 {
            if self.ended || (self.voice.is_none() && self.fed.is_empty()) {
                break;
            }
            self.next_try = Instant::now();
            self.write(); // one that stopped is started again there
            let Some(mut v) = self.voice.take() else { continue };
            v.to = None;
            let whole = loop {
                match v.from.recv_timeout(STUCK) {
                    Ok(h) => take_in(h, &mut v.skip, &mut self.heads, &mut self.sound),
                    Err(e) => break e == RecvTimeoutError::Disconnected,
                }
            };
            if !whole {
                v.enc.kill();
            }
            match v.enc.finish() {
                Ok(()) if whole => self.ended = !self.dead,
                r => why = r.err().unwrap_or(why),
            }
            self.dead = true;
        }
        self.write();
        if !self.waiting.is_empty() {
            if !self.limit {
                return Err("the drive doesn't take the last pieces".into()); // English for everybody
            }
            self.only_with_pictures();
        }
        if let Some(l) = &mut self.live {
            l.add_sound(&self.sound)?;
            self.sound.clear();
        }
        if self.ended || self.fed.is_empty() { Ok(()) } else { Err(format!("the last sound is missing: {why}")) } // English for everybody
    }

    /// sound of pictures that go into the next file goes there with them
    fn only_with_pictures(&mut self) {
        let Some(l) = &self.live else { return };
        let most = (l.secs() * RATE as f64 / livemp4::PACKET as f64).ceil() as u64 + 1;
        for (s, have) in self.sound.iter_mut().zip(&l.count()[1..]) {
            s.sizes.truncate(most.saturating_sub(*have) as usize);
            s.data.truncate(s.sizes.iter().map(|b| *b as usize).sum());
        }
    }

    /// Stop: the pieces that are left, then the encoder's last sound. `progress` = how much of the line is done. Ok(false) = the last sound
    /// isn't in the file, its pieces are still there. Err = it wasn't tried or the trial went wrong, then all pieces are
    fn close(&mut self, progress: &dyn Fn(f64)) -> Res<bool> {
        let mut tries = 0;
        loop {
            let all_in = self.close_once(progress)?;
            // what it was told to write while it recorded
            let t0 = Instant::now();
            while self.synced.0.load(Ordering::Relaxed) == WRITES && t0.elapsed() < Duration::from_secs(60) {
                std::thread::sleep(Duration::from_millis(20));
            }
            if self.lost || self.came_back {
                // read from the drive again in the middle of the last steps: there are pieces to take once more
                tries += 1;
                if tries < 5 {
                    continue;
                }
                return Ok(false); // the drive is away
            }
            let refused = self.refusals < REFUSALS && self.synced.0.load(Ordering::Relaxed) == FAILED;
            if !refused && self.on_drive() {
                if let Some(l) = &self.live {
                    let heard = if all_in { i64::MAX } else { heard_upto(l) };
                    for (p, ..) in self.fed.drain(..).filter(|f| f.2 <= heard && l.place_of(f.0.n).is_some()) {
                        let _ = fs::remove_file(p.path);
                    }
                }
                return Ok(all_in);
            }
            self.synced.0 = Arc::new(AtomicU8::new(FAILED));
            if !self.refused() {
                return Ok(all_in);
            }
        }
    }

    fn close_once(&mut self, progress: &dyn Fn(f64)) -> Res<bool> {
        let t0 = Instant::now();
        while self.lost && t0.elapsed() < Duration::from_secs(20) {
            self.write();
            std::thread::sleep(Duration::from_millis(50));
        }
        self.came_back = false;
        let all = self.line.len().max(1) as f64;
        let mut moved = Instant::now();
        while !self.line.is_empty() && !self.failed && moved.elapsed() < Duration::from_secs(20) {
            let had = (self.line.len(), self.tried);
            if !self.step(true) {
                std::thread::sleep(Duration::from_millis(50));
            }
            if had != (self.line.len(), self.tried) {
                moved = Instant::now();
                progress(1.0 - self.line.len() as f64 / all);
            }
        }
        let mut all_in = Ok(());
        if !self.failed {
            all_in = self.end_sound();
            if !self.tried && all_in.is_ok() && self.live.is_some() && self.line.is_empty() {
                self.trial();
            }
        }
        if !self.tried || self.failed {
            return Err("it wasn't tried".into()); // English for everybody
        }
        if let Err(e) = &all_in {
            log_line(&format!("session: {e}"));
        }
        Ok(all_in.is_ok())
    }

    /// The old way for this Record, from its first piece: none of them was deleted yet
    fn old_way(mut self) -> Feed {
        self.live = None;
        if let Some(v) = self.voice.take() {
            v.over();
        }
        let (raw, again) = (self.dir.join("raw"), self.dir.join(AGAIN));
        // a few pieces take a moment; hours of them (nothing could be taken before Stop) stay as they are
        let few = self.fed.len() + self.line.len() < 40;
        let text = fs::read_to_string(self.dir.join(ENDS)).ok().filter(|t| few && fs::write(raw.join(ENDS), t).is_ok() && rename_patient(&raw, &again).is_ok());
        clear_growing(&self.dir);
        let whole = |n| { let mut f = Feed::new(self.dir.clone()); f.whole_from(n); f };
        let Some(text) = text else { return whole(self.n) };
        let _ = fs::remove_file(self.dir.join(ENDS));
        let mut feed = Feed::new(self.dir.clone());
        let lens = save::listed_lengths(&again);
        let (mut n, mut taken) = (first_of(&self.dir), 0);
        for l in text.lines() {
            let Ok(end) = l.trim().parse::<f64>() else { recfeed::append(&self.dir, ENDS, &format!("{l}\n")); continue };
            let name = format!("{n:06}.ts");
            n += 1;
            taken += (again.join(&name).is_file() && feed.take(&again.join(&name), end, lens.get(&name).copied())) as usize;
        }
        if taken < recfeed::own_pieces(&self.dir, &again).len() || fs::write(self.dir.join(TAKEN), b"").is_err() {
            // the drive is full, or was away for a moment: they are put back and stay whole
            feed.close();
            log_line("session: not all pieces could be taken the old way - they stay as they are");
            // one that is held right now gets its place at Stop, or at the next start
            put_back(&self.dir);
            return whole(self.n);
        }
        let _ = fs::remove_file(self.dir.join(FIRST));
        if fs::remove_dir_all(&again).is_ok() {
            let _ = fs::remove_file(self.dir.join(TAKEN));
        }
        feed
    }
}

fn take_in(h: Heard, skip: &mut [u32], heads: &mut Vec<Vec<u8>>, sound: &mut Vec<Packets>) {
    match h {
        Heard::Heads(h) => if heads.is_empty() { *heads = h },
        Heard::Packets(v) => {
            sound.resize(sound.len().max(v.len()), Packets::default());
            for (t, mut p) in v.into_iter().enumerate() {
                let k = skip.get(t).map_or(0, |s| (*s as usize).min(p.sizes.len()));
                if k > 0 {
                    skip[t] -= k as u32;
                    let bytes: usize = p.sizes.drain(..k).map(|s| s as usize).sum();
                    p.data.drain(..bytes);
                }
                sound[t].sizes.append(&mut p.sizes);
                sound[t].data.append(&mut p.data);
            }
        }
    }
}

/// up to which sample every track's sound is in the file
fn heard_upto(live: &Live) -> i64 {
    live.count().iter().skip(1).min().map_or(0, |n| n.saturating_sub(1)) as i64 * livemp4::PACKET as i64
}

fn number(p: &Path) -> Option<u32> {
    p.file_stem()?.to_str()?.parse().ok()
}

fn raw_pieces(dir: &Path) -> Vec<PathBuf> {
    let mut v = recfeed::own_pieces(dir, &dir.join("raw"));
    v.sort();
    v
}

/// Now and then for this long, until it works or the file is damaged
pub(super) fn patiently<T>(secs: u64, mut f: impl FnMut() -> Res<T>) -> Res<T> {
    let t0 = Instant::now();
    loop {
        match f() {
            Err(e) if e != livemp4::DAMAGED && t0.elapsed() < Duration::from_secs(secs) => std::thread::sleep(Duration::from_millis(300)),
            r => return r,
        }
    }
}

/// The file that grows in this folder. It's cut back only when the pieces after that are still here
fn reopen(dir: &Path, look: usize) -> Res<Live> {
    let (here, left) = (raw_pieces(dir), left_out(dir));
    Live::reopen(dir, look, &|last| {
        let mut n = last.map_or(first_of(dir), |n| n + 1);
        while left.contains(&n) {
            n += 1;
        }
        here.iter().any(|p| number(p) == Some(n))
    })
}

/// the number of a folder's first piece
pub(super) fn first_of(dir: &Path) -> u32 {
    fs::read_to_string(dir.join(FIRST)).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0)
}

fn left_out(dir: &Path) -> Vec<u32> {
    fs::read_to_string(dir.join(LEFT)).unwrap_or_default().lines().filter_map(|l| l.trim().parse().ok()).collect()
}

/// the file that grew and all that belongs to it
pub(super) fn clear_growing(dir: &Path) {
    livemp4::remove(dir);
    for f in [LEFT, TRIED] {
        let _ = fs::remove_file(dir.join(f));
    }
}

/// A failed trial's pieces weren't all taken the old way (Echo ended, the drive was full): they are put back, and the Record is saved from
/// them. False = something holds one of them right now, and the folder has to stay as it is
pub(super) fn put_back(dir: &Path) -> bool {
    let again = dir.join(AGAIN);
    if dir.join(TAKEN).exists() {
        // they are all in v/ or raw/ again, only these copies were left
        let _ = fs::remove_dir_all(&again);
        return true;
    }
    if !again.is_dir() {
        return true;
    }
    // what was made of them
    let _ = fs::remove_dir_all(dir.join("v"));
    for f in [recfeed::SOUND, recfeed::LENS] {
        let _ = fs::remove_file(dir.join(f));
    }
    // One by one, since pieces that came later can be in raw/ already. Their numbers are higher
    let raw = dir.join("raw");
    let _ = fs::create_dir_all(&raw);
    if again.join(ENDS).exists() && rename_patient(&again.join(ENDS), &dir.join(ENDS)).is_err() {
        return false;
    }
    if let Ok(list) = fs::read_to_string(again.join(save::PIECE_LIST)) {
        recfeed::append(&raw, save::PIECE_LIST, &list);
        let _ = fs::remove_file(again.join(save::PIECE_LIST));
    }
    for p in recfeed::pieces_in(&again) {
        let _ = rename_patient(&p, &raw.join(p.file_name().unwrap_or_default()));
    }
    let all = recfeed::pieces_in(&again).is_empty();
    if all {
        let _ = fs::remove_dir_all(&again);
    }
    all
}

/// Can this folder be saved at a start of Echo? What a crash left half moved is put right first. False = it has to wait, nothing in it may be
/// deleted
pub(super) fn ready(dir: &Path) -> bool {
    if dir.join(SAVED).exists() {
        let _ = fs::remove_dir_all(dir);
        return false;
    }
    put_back(dir)
}

/// A saved Record's folder goes. A copied file that somebody holds right now would be saved again at the next start
pub(super) fn gone(dir: &Path) {
    if fs::remove_dir_all(dir).is_err() && dir.join(livemp4::FILE).exists() {
        let _ = fs::write(dir.join(SAVED), b"");
    }
}

/// The finished file gets its name `out`. One that grew was finished in its own folder: until this one move, a crash changes nothing. `tmp` =
/// where ffmpeg wrote it, or where it's copied when `out` is on another drive
pub(super) fn bring(dir: &Path, tmp: &Path, out: &Path) -> Res<()> {
    let grown = dir.join(livemp4::FILE);
    if tmp.exists() {
        let _ = livemp4::on_drive(&[tmp.to_path_buf()]);
        rename_patient(tmp, out)?;
    } else if rename_patient(&grown, out).is_err() {
        twice(tmp, &|| fs::copy(&grown, tmp).map(|_| ()).map_err(err))?;
        rename_patient(tmp, out)?;
    }
    // the folder goes next, and this can be another drive
    let _ = livemp4::on_drive(&[out.to_path_buf()]);
    #[cfg(unix)]
    let _ = out.parent().map(|d| fs::File::open(d).and_then(|d| d.sync_all()));
    Ok(())
}

/// Something half written goes. An error when it's still there: `bring` would take it for the finished file
pub(super) fn away(f: &Path) -> Res<()> {
    patiently(4, || match fs::remove_file(f) {
        Err(e) if f.exists() => Err(err(e)),
        _ => Ok(()),
    })
}

/// Makes a file, and once more when the drive says it couldn't write it. One that says so again doesn't know the question
fn twice(f: &Path, make: &dyn Fn() -> Res<()>) -> Res<()> {
    make()?;
    if livemp4::on_drive(&[f.to_path_buf()]) { Ok(()) } else { make() }
}

// ---- is it right? ----

/// One second from `at` on goes through ffmpeg's decoders without a word. On the pictures' own times: ffmpeg counts them in steps of 1/60 s
/// else, two of them fell on one step after a few lost frames, and a good recording was written once more (an RTX 3070, 29 Dec 2026).
/// A number and not -1 ("the file's own"): ffmpeg 9, which Echo brings along on Windows, refuses that.
fn decodes(f: &Path, at: f64) -> Res<()> {
    let o = save::ffmpeg_save().args(["-hide_banner", "-loglevel", "error", "-threads", "2", "-ss", &format!("{:.3}", at.max(0.0)), "-i"]).arg(f)
        .args(["-map", "0", "-t", "1", "-enc_time_base:v", "1:90000", "-f", "null", "-"]).stdout(Stdio::null()).stderr(Stdio::piped()).output().map_err(err)?;
    let said = String::from_utf8_lossy(&o.stderr).trim().lines().next().unwrap_or_default().to_string();
    if o.status.success() && said.is_empty() { Ok(()) } else { Err(format!("at {at:.0} s: {said}")) } // English for everybody
}

/// The finished file has every track, picture and packet, and can be played at its start, in the middle and at its end. `look` = false when
/// this ffmpeg can't play the pieces themselves without a word: then that says nothing about the file
fn right(f: &Path, live: &Live, look: bool) -> Res<()> {
    let o = hidden("ffprobe").args(["-v", "error", "-show_entries", "stream=nb_frames,duration", "-of", "csv=p=0"]).arg(f).output().map_err(err)?;
    let text = String::from_utf8_lossy(&o.stdout).to_string();
    let got: Vec<(f64, u64)> = text.lines().filter_map(|l| { let (d, n) = l.trim().split_once(',')?; Some((d.parse().ok()?, n.trim_matches(',').parse().ok()?)) }).collect();
    if got.iter().map(|g| g.1).ne(live.count().iter().copied()) {
        return Err(format!("{} tracks with {:?} pictures and packets, not {:?}", got.len(), got.iter().map(|g| g.1).collect::<Vec<_>>(), live.count())); // English for everybody
    }
    let secs = live.secs();
    if got.first().is_none_or(|g| (g.0 - secs).abs() > 1.0) {
        return Err(format!("{:?} s, not {secs:.1}", got.first().map(|g| g.0))); // English for everybody
    }
    if look {
        for at in [0.0, secs / 2.0, secs - 1.5] {
            decodes(f, at)?;
        }
    }
    Ok(())
}

// ---- what recorder.rs uses ----

/// A Record's pieces on their way: into the file that grows, or the way they went before
pub(super) enum Taker {
    Live(Box<Rec>),
    Old(Feed),
}

impl Taker {
    pub fn new(dir: PathBuf) -> Taker {
        // by its folder, so that a switch that comes in between can't mix the two
        if dir.parent().is_some_and(|p| p.ends_with(HOME)) { Taker::Live(Box::new(Rec::new(dir))) } else { Taker::Old(Feed::new(dir)) }
    }
    pub fn room(&mut self, piece: &Path) -> bool {
        match self {
            Taker::Live(r) => recfeed::room(&r.dir, piece, &mut r.full),
            Taker::Old(f) => f.room(piece),
        }
    }
    /// False = this piece has to come again
    /// `last` = Stop was pressed and the buffer goes in a moment: then it's tried here, for 20 s in all
    pub fn take(&mut self, piece: &Path, end: f64, len: Option<f64>, last: bool) -> bool {
        match self {
            Taker::Live(r) => {
                let t0 = Instant::now();
                while !r.queue(piece, end, len) {
                    if !last || r.late + t0.elapsed() > Duration::from_secs(20) {
                        r.late += t0.elapsed();
                        if last {
                            log_line("session: a piece at the end couldn't be copied");
                        }
                        return false;
                    }
                    std::thread::sleep(Duration::from_millis(300));
                }
                r.late += t0.elapsed();
                true
            }
            Taker::Old(f) => {
                f.take(piece, end, len);
                true
            }
        }
    }
    /// what is due, for about a second: new pieces have to be fetched in between
    pub fn work(&mut self) {
        let t0 = Instant::now();
        if let Taker::Live(r) = self {
            while t0.elapsed() < Duration::from_secs(1) && r.step(false) {}
            if r.failed {
                let rec = std::mem::replace(&mut **r, Rec::new(PathBuf::new()));
                *self = Taker::Old(rec.old_way());
            }
        }
    }
    /// Stop. After it the folder has all of the Record
    pub fn close(self, progress: &dyn Fn(f64, f64)) {
        match self {
            Taker::Old(f) => f.close(),
            Taker::Live(mut r) => {
                let t0 = Instant::now();
                let n = r.line.len();
                if r.close(&|part| progress(part * 80.0, 100.0)).is_err() && r.n > 0 {
                    r.old_way().close();
                }
                log_line(&format!("session: the last {n} pieces took {:.1} s", t0.elapsed().as_secs_f64()));
            }
        }
    }
}

impl Recorder {
    /// `finish_record` for a file that grew: its index and a look at it. It stays in its folder (`bring`), only what ffmpeg has to write once
    /// more goes to `out`
    pub(super) fn finish_live(&self, dir: &Path, out: &Path, progress: &dyn Fn(f64, f64)) -> Res<recjoin::Times> {
        let (t0, file) = (Instant::now(), dir.join(livemp4::FILE));
        let mut all_in = true;
        if !raw_pieces(dir).is_empty() {
            // it was cut off, or Stop couldn't take all of them
            match patiently(5, || Rec::resume(dir)) {
                Ok(mut r) => match r.close(&|part| progress(part * 80.0, 100.0)) {
                    Ok(all) => all_in = all,
                    // the picture changed just before, and the few pieces after that didn't pass their trial
                    Err(_) => {
                        r.old_way().close();
                        return self.finish_record(dir, out, progress);
                    }
                },
                Err(e) if e != livemp4::DAMAGED => return Err(e),
                Err(_) => {}
            }
        }
        let mut live = patiently(5, || reopen(dir, 3));
        if let Some(e) = live.as_ref().err().filter(|e| *e != livemp4::DAMAGED) {
            return Err(e.clone());
        }
        let first = first_of(dir).min(live.as_ref().ok().and_then(|l| l.first()).unwrap_or(u32::MAX));
        // later than the file, or their sound isn't in it
        let rest: Vec<PathBuf> = raw_pieces(dir).into_iter().filter(|p| number(p).is_some_and(|n| live.as_ref().ok().is_none_or(|l| {
            l.last().is_none_or(|last| n > last) || (!all_in && l.place_of(n).is_some_and(|x| (x.1 * RATE as f64) as i64 > heard_upto(l)))
        }))).collect();
        let mut times = recjoin::Times::of(dir, Some(&PathBuf::from(format!("{first:06}.ts"))));
        left_out(dir).iter().for_each(|n| times.leave_out(Path::new(&format!("{n:06}.ts"))));
        let tags = self.track_names(&times.ends());
        let names: Vec<String> = tags.iter().filter_map(|n| n.strip_prefix("handler_name=").map(String::from)).collect();
        let look = fs::read_to_string(dir.join(TRIED)).is_ok_and(|t| t == LOOK);
        let r = live.as_mut().map_err(|e| e.clone()).and_then(|l| l.finish(&names).and_then(|_| right(&file, l, look)));
        match r {
            Ok(()) => log_line(&format!("session: {:.2} GB ready, index and a look at it {} ms", file.metadata().map_or(0, |m| m.len()) as f64 / 1e9, t0.elapsed().as_millis())),
            Err(e) if free_space(dir).is_some_and(|free| free < 100_000_000) => {
                log_line(&format!("session: {e}"));
                return Err(format!("The drive is too full to finish the recording: it needs {} GB free. Echo keeps it and saves it the next time it starts.", 0.1));
            }
            Err(e) if e == "nothing was recorded" => return Err(if rest.is_empty() { e } else { "its pieces can't be taken now".into() }), // English for everybody
            Err(e) => {
                log_line(&format!("session: the finished file isn't right ({e}) - ffmpeg writes it once more"));
                let secs = live.as_mut().ok().map(|l| l.unfinish().map(|_| l.secs())).transpose()?.unwrap_or(times.ends().len() as f64 * SEG as f64);
                // The growing file plays as it is, in most players: better than one that never comes
                if let Err(e) = twice(out, &|| self.copy_growing(&file, out, secs, &tags, progress)) {
                    log_line(&format!("session: ffmpeg can't do it either ({e}) - the recording is kept in fragments"));
                    away(out)?;
                }
            }
        }
        progress(90.0, 100.0);
        if let Ok(l) = &live { secondfile::note_places(dir, l, first); }
        drop(live);
        self.finish_rest(dir, rest, times)
    }

    /// pieces that couldn't be taken become a recording of their own
    fn finish_rest(&self, dir: &Path, rest: Vec<PathBuf>, mut times: recjoin::Times) -> Res<recjoin::Times> {
        if !rest.is_empty() {
            for p in raw_pieces(dir).iter().filter(|p| !rest.contains(p)) {
                let _ = fs::remove_file(p);
            }
            log_line(&format!("session: {} piece(s) at the end couldn't be taken - a recording of their own", rest.len()));
            recjoin::set_aside(dir, &rest, &mut times)?;
        }
        Ok(times)
    }

    /// The first part of a Record whose picture changed its size, or that filled a file on a FAT32 drive (`split`)
    pub(super) fn save_parts(&self, dir: &Path) {
        if dir.with_extension("1").is_dir() {
            self.recover_records();
        }
    }

    /// The index can't be made or isn't right, and the fragments are fine: ffmpeg makes the file of them, as long as that takes. `secs` = how long
    /// it should be
    fn copy_growing(&self, from: &Path, out: &Path, secs: f64, tags: &[String], progress: &dyn Fn(f64, f64)) -> Res<()> {
        let mut c = save::ffmpeg_save();
        c.args(["-hide_banner", "-loglevel", "error", "-y", "-i"]).arg(from).args(["-map", "0", "-c", "copy"]).args(tags).args(["-f", "mp4"]).arg(out);
        let o = save::run_reporting(c, Some(&|t| progress(t, secs))).map_err(ffstart::cant_start)?;
        let said = String::from_utf8_lossy(&o.stderr).trim().to_string();
        // ffmpeg ends well after it stopped in the middle, and this is the only copy
        if !o.status.success() || recjoin::stopped_early(&said) {
            return Err(said.lines().next().unwrap_or("ffmpeg failed").to_string());
        }
        let p = hidden("ffprobe").args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=duration", "-of", "csv=p=0"]).arg(out).output().map_err(err)?;
        let long: f64 = String::from_utf8_lossy(&p.stdout).trim().parse().unwrap_or(0.0);
        if long + 60.0 < secs { Err(format!("only {long:.0} of {secs:.0} s of it can be read")) } else { Ok(()) } // English for everybody
    }
}

#[cfg(test)]
#[path = "liverec_tests.rs"]
mod tests;
