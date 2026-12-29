//! The second monitor's file, for a clip and for a Record alike: its pictures, shown at the same moments as in the game's file, and that
//! file's sound. second.rs records the monitor and says when.
//!
//! Both recorders write 2-second pieces, and all I know of a piece is when it was finished and how long it is. `Clock` makes of that where a
//! moment lies in a file. So a hole in either recording (a restart, a pause, a piece that is lost) moves nothing after it: what was on both
//! monitors at one moment is in both files at the same second.
//!
//! The pictures go into a file that grows (livemp4.rs). Only at the end is it known what the game's file left out, so the pictures get their
//! final times with the index: nothing is written twice, however long the recording is.

use super::livemp4::{self, Heard, Live, Packets, Pipe, Video};
use super::recfeed::ENDS;
use super::*;

type Res<T> = Result<T, String>;

/// what the second file's name ends in, before ".mp4"
pub(super) const TAIL: &str = " (second monitor)"; // English for everybody
/// in a Record's folder: where its pieces lie in the finished file ("finished at, from, to" in seconds)
const PLACES: &str = "places.txt";
const RATE: f64 = 48_000.0;
/// two pieces belong to one run of a recorder when their clocks are this close (seconds)
const SAME: f64 = 0.3;

/// A second monitor's file, also after a trim or an edit: it never goes into the cloud by itself
pub fn is_second(name: &str) -> bool {
    name.contains(TAIL)
}

const ECHO: &str = " (Echo)"; // English for everybody

/// The clip `old` gets the name `new`: a second monitor's file keeps saying so, or it would be uploaded by itself from then on
pub fn renamed(old: &str, new: String) -> String {
    if !is_second(old) || is_second(&new) {
        return new;
    }
    match new.strip_suffix(ECHO) {
        Some(s) => format!("{s}{TAIL}{ECHO}"),
        None => format!("{new}{TAIL}"),
    }
}

/// `<clip> (Echo).mp4` -> `<clip> (second monitor) (Echo).mp4`: the library hides " (Echo)" at the end
pub(super) fn beside(clip: &Path) -> PathBuf {
    let stem = clip.file_stem().unwrap_or_default().to_string_lossy();
    match stem.strip_suffix(ECHO) {
        Some(s) => clip.with_file_name(format!("{s}{TAIL}{ECHO}.mp4")),
        None => clip.with_file_name(format!("{stem}{TAIL}.mp4")),
    }
}

/// where the second monitor's part of the Record in `dir` grows. A folder of its own next to it: an Echo that knows nothing of it saves it as
/// a recording without sound
pub(super) fn home(dir: &Path) -> PathBuf {
    let mut p = dir.as_os_str().to_owned();
    p.push(".second");
    p.into()
}

/// the Record that a folder made by `home` belongs to
pub(super) fn first_of(dir: &Path) -> Option<PathBuf> {
    Some(PathBuf::from(dir.to_str()?.strip_suffix(".second")?))
}

// ---- which moment is where ----

#[derive(Debug, Clone, Copy, PartialEq)]
struct Row {
    /// where the piece lies in the file, in seconds
    from: f64,
    to: f64,
    /// what the time of day is ahead of the file here
    ahead: f64,
}

/// Turns the time of day into a place in a file, and back
#[derive(Debug, Clone, Default)]
pub(super) struct Clock(Vec<Row>);

impl Clock {
    /// for each piece: when it was finished (unix seconds), from, to (seconds in the file). A piece is finished a few ms sooner or later than it
    /// should be, so each one goes by the middle of its neighbours. Much later is a drive that stood still, or ffmpeg that still looked at the
    /// stream when it began (both first pieces at once then): too late can be, too soon can't, so the piece after it knows better
    pub fn new(pieces: &[(f64, f64, f64)]) -> Clock {
        let mut raw: Vec<f64> = pieces.iter().map(|p| p.0 - p.2).collect();
        for i in (1..raw.len()).rev() {
            if raw[i - 1] - raw[i] > SAME {
                raw[i - 1] = raw[i];
            }
        }
        Clock(pieces.iter().enumerate().map(|(i, p)| {
            let mut near: Vec<f64> = raw[i.saturating_sub(8)..(i + 9).min(raw.len())].iter().copied().filter(|r| (r - raw[i]).abs() < SAME).collect();
            near.sort_by(f64::total_cmp);
            Row { from: p.1, to: p.2, ahead: near[near.len() / 2] }
        }).collect())
    }

    /// pieces one after the other: when each was finished, and how long it is
    pub fn row_of(pieces: &[(f64, f64)]) -> Clock {
        let mut at = 0.0;
        Self::new(&pieces.iter().map(|(end, long)| { let from = at; at += long; (*end, from, at) }).collect::<Vec<_>>())
    }

    /// as lines for a file, and back
    pub fn text(&self) -> String {
        self.0.iter().map(|r| format!("{:.6} {:.6} {:.6}\n", r.from, r.to, r.ahead)).collect()
    }
    pub fn read(t: &str) -> Option<Clock> {
        let rows: Vec<Row> = t.lines().filter_map(three).map(|(from, to, ahead)| Row { from, to, ahead }).collect();
        (!rows.is_empty()).then_some(Clock(rows))
    }

    /// how long the file is
    pub fn long(&self) -> f64 {
        self.0.last().map_or(0.0, |r| r.to)
    }

    /// from, to (unix seconds)
    pub fn span(&self) -> Option<(f64, f64)> {
        let (a, b) = (self.0.first()?, self.0.last()?);
        Some((a.from + a.ahead, b.to + b.ahead))
    }

    /// when the moment `at` seconds into the file was; `piece` = the one it lies in
    fn when(&self, piece: usize, at: f64) -> f64 {
        at + self.0.get(piece).or(self.0.last()).map_or(0.0, |r| r.ahead)
    }

    /// Where that moment is in the file. One in a hole: where the file goes on. Before the first piece or after the last: outside by that much
    fn place(&self, when: f64) -> f64 {
        let i = self.0.partition_point(|r| r.to + r.ahead < when);
        match self.0.get(i) {
            Some(r) if i > 0 => (when - r.ahead).max(r.from),
            Some(r) => when - r.ahead,
            None => self.0.last().map_or(0.0, |r| when - r.ahead),
        }
    }
}

/// A Record's file is finished: where its pieces are goes into its folder, for the second monitor's file (only when there is one)
pub(super) fn note_places(dir: &Path, live: &Live, first: u32) {
    if !home(dir).is_dir() {
        return;
    }
    let ends = numbers(&dir.join(ENDS));
    let text: String = live.places().iter().filter_map(|(n, from, to)| Some(format!("{:.3} {from:.6} {to:.6}\n", ends.get(n.checked_sub(first)? as usize)?))).collect();
    if let Err(e) = fs::write(dir.join(PLACES), text) {
        log_line(&format!("second monitor: the first file's times can't be written ({e})"));
    }
}

/// The clock of the finished Record in `dir`. One that was put together after Stop left no places: then by when its pieces were finished
pub(super) fn clock_of(dir: &Path) -> Clock {
    let text = fs::read_to_string(dir.join(PLACES)).unwrap_or_default();
    let rows: Vec<(f64, f64, f64)> = text.lines().filter_map(three).collect();
    if !rows.is_empty() {
        return Clock::new(&rows);
    }
    let ends = numbers(&dir.join(ENDS));
    let seg = SEG as f64;
    Clock::row_of(&ends.iter().enumerate().map(|(i, e)| {
        let gap = if i == 0 { seg } else { e - ends[i - 1] };
        (*e, if (0.0..=seg * 2.0).contains(&gap) { gap } else { seg })
    }).collect::<Vec<_>>())
}

fn three(l: &str) -> Option<(f64, f64, f64)> {
    let mut w = l.split(' ').map(|x| x.parse::<f64>());
    Some((w.next()?.ok()?, w.next()?.ok()?, w.next()?.ok()?))
}

/// The first moment that is in the file of the Record in `dir` (unix seconds). None = it has nothing yet
pub(super) fn began(dir: &Path) -> Option<f64> {
    numbers(&dir.join(ENDS)).first().map(|e| e - SEG as f64)
}

/// the lines that are a number (the others are pieces that had nothing in them)
fn numbers(f: &Path) -> Vec<f64> {
    fs::read_to_string(f).unwrap_or_default().lines().filter_map(|l| l.trim().parse().ok()).collect()
}

// ---- the file ----

/// The second monitor's pictures on their way into a file
pub(super) struct Second {
    dir: PathBuf,
    live: Option<Live>,
    /// the next piece's number: its line in ENDS
    n: u32,
    /// said once that a piece doesn't go with the others
    said: bool,
}

impl Second {
    pub fn new(dir: &Path) -> Second {
        Second { dir: dir.into(), live: None, n: 0, said: false }
    }

    /// One finished piece, `end` = when it was finished on the first recorder's clock
    pub fn add(&mut self, piece: &Path, end: f64) -> Res<()> {
        let v = pictures(piece)?;
        if self.live.is_none() {
            fs::create_dir_all(&self.dir).map_err(err)?;
            recfeed::write_info(&self.dir, end as u64);
            livemp4::remove(&self.dir);
            let _ = fs::remove_file(self.dir.join(ENDS));
            self.live = Some(Live::new(&self.dir, &v, vec![])?);
        }
        let Some(live) = &mut self.live else { return Ok(()) };
        if !v.goes_with(live.kind()) || !v.same_header(live.kind()) {
            if !std::mem::replace(&mut self.said, true) {
                log_line("second monitor: its picture has another size now - left out from here on");
            }
            return Ok(());
        }
        // room for its index and for the sound, on a drive that ends a file at 4 GB
        const FAT32: u64 = 0xFFFF_FFFF;
        if live.len() + v.bytes() + live.index_len() + live.secs() as u64 * 20_500 + 1_000_000 > FAT32 && !live.goes_past(FAT32) {
            if !std::mem::replace(&mut self.said, true) {
                log_line("second monitor: this drive ends a file at 4 GB - left out from here on");
            }
            return Ok(());
        }
        // the line first: a piece without one couldn't be placed
        let mut f = fs::OpenOptions::new().create(true).append(true).open(self.dir.join(ENDS)).map_err(err)?;
        f.write_all(format!("{end:.3}\n").as_bytes()).map_err(err)?;
        self.n += 1;
        live.add(self.n - 1, &v, live.secs() + v.secs(), &[])
    }

    /// when its pieces were finished
    #[cfg(test)]
    pub fn read_ends(dir: &Path) -> Vec<f64> {
        numbers(&dir.join(ENDS))
    }
    pub fn pieces(&self) -> usize {
        self.live.as_ref().map_or(0, |l| l.pieces())
    }
}

/// the pictures of one piece, as ffmpeg hands them over
fn pictures(piece: &Path) -> Res<Video> {
    static N: AtomicU32 = AtomicU32::new(0);
    let small = std::env::temp_dir().join(format!("echo-second-{}-{}.mp4", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let o = save::ffmpeg_save().args(["-hide_banner", "-loglevel", "error", "-y", "-analyzeduration", "0", "-probesize", "512M", "-i"]).arg(piece)
        .args(["-map", "0:v", "-c:v", "copy", "-video_track_timescale", &livemp4::TICKS.to_string(), "-f", "mp4"]).arg(&small)
        .stdout(Stdio::null()).stderr(Stdio::piped()).output().map_err(err)?;
    let v = if o.status.success() { Video::read(&small) } else {
        Err(String::from_utf8_lossy(&o.stderr).trim().lines().next().unwrap_or("ffmpeg failed").to_string())
    };
    let _ = fs::remove_file(&small);
    v
}

/// the game's finished file
pub(super) struct First<'a> {
    pub file: &'a Path,
    pub clock: &'a Clock,
    /// all its sound tracks (a clip), or the mix alone (a Record: the others would be half a GB an hour more)
    pub all: bool,
}

/// Makes the file that grew in `dir` an ordinary MP4 (it stays there, `livemp4::FILE`). With `first` it has that file's sound and shows the same
/// moments, without it is silent
pub(super) fn finish(dir: &Path, first: Option<&First>) -> Res<()> {
    // whatever a try before this one left behind the pictures goes
    let mut live = Live::reopen(dir, 3, &|_| true)?;
    let Some(f) = first else { return live.finish(&[]) };
    let ends = numbers(&dir.join(ENDS));
    let mine = Clock::new(&live.places().iter().map(|(n, from, to)| (ends.get(*n as usize).copied().unwrap_or(0.0), *from, *to)).collect::<Vec<_>>());
    let packet = livemp4::PACKET as f64 / RATE;
    let tracks = tracks_of(f)?;
    // The file begins with the game's, or later when this monitor came later. At a whole sound packet, those are copied. A clip's sound can
    // begin some ms after its picture, on each track on its own
    let begins = f.clock.place(mine.when(0, 0.0)).max(tracks.iter().map(|t| t.1).fold(0.0, f64::max));
    let first = tracks.first().map_or(0.0, |t| t.1);
    let from = first + ((begins - first) / packet).round() * packet;
    let skip: Vec<u64> = tracks.iter().map(|t| ((from - t.1) / packet).round() as u64).collect();
    let last = f.clock.place(mine.when(usize::MAX, live.secs())).min(f.clock.long());
    if last - from < 0.5 {
        return Err("nothing of it lies in the first file".into()); // English for everybody
    }
    sound_into(&mut live, f, &skip, ((last - from) / packet).ceil() as u64 + 1)?;
    live.retime(&|piece, t| f.clock.place(mine.when(piece, t)) - from, last - from)?;
    live.finish(&tracks.into_iter().map(|t| t.0).collect::<Vec<_>>())
}

/// The sound tracks that are taken from the first file: name, and when the sound of its second packet begins (seconds after the first picture).
/// The first packet is silence of the encoder. Most files hide it, some play it, so its own time counts and not the track's start. The file that
/// is made hides it, and begins with the packet after the ones that are skipped
fn tracks_of(f: &First) -> Res<Vec<(String, f64)>> {
    let o = hidden("ffprobe").args(["-v", "error", "-select_streams", "a", "-show_entries", "stream=index:stream_tags=handler_name:packet=stream_index,pts_time", "-read_intervals", "%+1", "-of", "json"]).arg(f.file).output().map_err(err)?;
    let said: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap_or_default();
    let o = hidden("ffprobe").args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=start_time", "-of", "csv=p=0"]).arg(f.file).output().map_err(err)?;
    let picture = String::from_utf8_lossy(&o.stdout).trim().parse::<f64>().unwrap_or(0.0);
    let all = said["streams"].as_array().map(|v| v.as_slice()).unwrap_or_default();
    let packets = said["packets"].as_array().map(|v| v.as_slice()).unwrap_or_default();
    Ok(all.iter().take(if f.all { all.len() } else { 1 }).map(|s| {
        let first = packets.iter().find(|p| p["stream_index"] == s["index"]).and_then(|p| p["pts_time"].as_str()?.parse::<f64>().ok());
        (s["tags"]["handler_name"].as_str().unwrap_or_default().to_string(), first.map_or(0.0, |t| t + livemp4::PACKET as f64 / RATE - picture))
    }).collect())
}

/// Copies the first file's sound packets behind the pictures: `skip` = how many of each track are left out at the front, `most` = taken
fn sound_into(live: &mut Live, f: &First, skip: &[u64], most: u64) -> Res<()> {
    let which = if f.all { "0:a" } else { "0:a:0" };
    let mut c = save::ffmpeg_save();
    c.args(["-hide_banner", "-loglevel", "error", "-i"]).arg(f.file)
        .args(["-map", which, "-c", "copy", "-f", "mp4", "-movflags", "+frag_keyframe+empty_moov+default_base_moof", "-frag_duration", "10000000", "pipe:1"])
        .stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = c.spawn().map_err(err)?;
    let mut read = || -> Res<()> {
        let mut pipe = Pipe::new(std::io::BufReader::with_capacity(1 << 18, child.stdout.take().ok_or("no pipe")?)); // English for everybody
        let mut seen: Vec<u64> = vec![];
        while let Some(h) = pipe.next()? {
            match h {
                Heard::Heads(heads) => {
                    if heads.len() != skip.len() {
                        return Err("the first file's sound can't be read".into()); // English for everybody
                    }
                    seen = vec![0; heads.len()];
                    live.with_sound(heads)?;
                }
                Heard::Packets(got) => {
                    let part: Vec<Packets> = got.iter().zip(&mut seen).zip(skip).map(|((p, n), s)| cut(p, n, *s, s + most)).collect();
                    live.add_sound(&part)?;
                    if seen.iter().zip(skip).all(|(n, s)| *n >= s + most) {
                        break;
                    }
                }
            }
        }
        if live.count().iter().skip(1).all(|n| *n == 0) { Err("the first file's sound can't be read".into()) } else { Ok(()) } // English for everybody
    };
    let r = read();
    let _ = child.kill(); // it can still have more
    let _ = child.wait();
    r
}

/// the packets number `from` up to `to` out of these; `n` = how many of the track came before
fn cut(p: &Packets, n: &mut u64, from: u64, to: u64) -> Packets {
    let mut out = Packets::default();
    let mut at = 0;
    for s in &p.sizes {
        if (from..to).contains(n) {
            out.sizes.push(*s);
            out.data.extend(p.data.get(at..at + *s as usize).unwrap_or_default());
        }
        at += *s as usize;
        *n += 1;
    }
    out
}

/// How long a piece's video is. MPEG-TS: from its first and its last bytes, a clip of ten minutes would be 2 GB to read otherwise
pub(super) fn long(piece: &Path, listed: &std::collections::HashMap<String, f64>) -> Option<f64> {
    use std::io::{Read, Seek, SeekFrom};
    if let Some(l) = piece.file_name().and_then(|f| listed.get(f.to_str()?)) {
        return Some(*l);
    }
    const HEAD: u64 = 188 * 1500;
    const TAIL_END: u64 = 188 * 12_000;
    let mut f = fs::File::open(piece).ok()?;
    let all = f.metadata().ok()?.len();
    let mut d = vec![];
    if all <= HEAD + TAIL_END {
        f.read_to_end(&mut d).ok()?;
    } else {
        (&mut f).take(HEAD).read_to_end(&mut d).ok()?;
        f.seek(SeekFrom::Start((all - TAIL_END) / 188 * 188)).ok()?;
        f.read_to_end(&mut d).ok()?;
    }
    recfeed::piece_timing(&d).map(|t| t.vlen).filter(|l| (0.05..60.0).contains(l))
}

#[cfg(test)]
#[path = "secondfile_tests.rs"]
pub(super) mod tests;
