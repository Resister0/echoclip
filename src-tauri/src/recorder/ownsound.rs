//! Echo's own sounds (clip saved, bookmark, screenshot ...) out of clips. The save sound plays at the key, and a clip runs up to 2 s past it,
//! so it was at the end of nearly every clip, and a save shortly before put it in the middle of the next one. I know exactly what was played
//! (`sounds.rs` `notes`) and about when, so a save looks for it in the "desktop" track and in the mix, and mixes the same sound in upside
//! down. That happens in copies of the one to three 2 s pieces it is in, sample by sample: the buffer, the picture and the other five tracks
//! stay as they are, and nothing is encoded a second time.
//!
//! Only on proof (STANDARDS K7): every part of the sound has to be there, equally loud, and far above everything else around it
//! (`find`). Who else meets that: nobody without the sound in the recording, since a held note, a melody or a game's own ping fails at one of
//! the parts. If it did happen, the place would get quieter, never louder (least squares). A sound under a loud game may stay: you hardly
//! hear it there. Equalisers and surround for headphones bend the sound: then less of it goes, or nothing.
//! Not taken out: sounds picked as a file, and the sound of a Record that is encoded while it runs (recfeed.rs).

use super::sounds::{notes, Note, Sound};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// the server's switch (off:own_sound_out)
pub static OFF: AtomicBool = AtomicBool::new(false);
/// what was really played, oldest first: when (ms), which
static PLAYED: Mutex<Vec<(u64, Sound)>> = Mutex::new(Vec::new());
/// more than anybody saves while the longest buffer lasts
const KEPT: usize = 400;
/// a save doesn't wait longer than this for it
const PATIENCE: Duration = Duration::from_secs(3);

/// `kind` starts to play now
pub fn played(kind: Sound) {
    let mut p = PLAYED.lock().unwrap_or_else(|e| e.into_inner());
    p.push((super::now_ms(), kind));
    let more = p.len().saturating_sub(KEPT);
    p.drain(..more);
}

/// The sound as it is `t` seconds after its first note began, at full volume (1.0 = the loudest a sample can be)
fn wave(notes: &[Note], mut t: f64) -> f64 {
    for &(f, secs, buzzy) in notes {
        let secs = secs as f64;
        if t < secs {
            if t <= 0.0 { return 0.0; }
            let env = (t / 0.005).min(1.0) * (1.0 - t / secs).powf(1.6);
            let w = (t * f as f64 * std::f64::consts::TAU).sin();
            return env * 0.5 * if buzzy { (w * 3.0).tanh() * 0.6 } else { w };
        }
        t -= secs;
    }
    0.0
}

/// ... as samples, the first one `late` samples after it began
fn wave_at(notes: &[Note], rate: f64, late: f64) -> Vec<f32> {
    let n = (notes.iter().map(|n| n.1 as f64).sum::<f64>() * rate) as usize;
    (0..n).map(|i| wave(notes, (i as f64 + late) / rate) as f32).collect()
}

/// every 8th sample, smoothed before: enough for these notes, and 64 times less to look through
const THIN: usize = 8;
fn thinned(s: &[f32]) -> Vec<f32> {
    let at = |i: isize| if i < 0 { 0.0 } else { s.get(i as usize).copied().unwrap_or(0.0) };
    let w = THIN as isize;
    (0..s.len() / THIN).map(|k| (1 - w..w).map(|j| at((k * THIN) as isize + j) * (w - j.abs()) as f32).sum::<f32>() / (w * w) as f32).collect()
}

/// `q` laid over `s` from `at` on (the parts outside `s` left out): how much they have in common, and q's own energy there
fn over(s: &[f32], q: &[f32], at: isize) -> (f64, f64) {
    let from = (-at).clamp(0, q.len() as isize) as usize;
    let to = (s.len() as isize - at).clamp(from as isize, q.len() as isize) as usize;
    let (mut c, mut e) = (0.0f64, 0.0f64);
    if from < to {
        let s = &s[(at + from as isize) as usize..(at + to as isize) as usize];
        // short sums in f32: the compiler does eight at a time
        for (a, b) in s.chunks(64).zip(q[from..to].chunks(64)) {
            c += a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>() as f64;
            e += b.iter().map(|y| y * y).sum::<f32>() as f64;
        }
    }
    (c, e)
}

/// Is every part of the sound there, about equally loud? The parts have the same energy; one that lies outside doesn't count, but half of
/// the sound has to be inside.
fn whole(s: &[f32], q: &[f32], at: isize) -> bool {
    const PARTS: usize = 4;
    let all: f64 = q.iter().map(|x| (x * x) as f64).sum();
    let gain = { let (c, e) = over(s, q, at); c / e.max(1e-9) };
    let (mut from, mut sum, mut seen) = (0, 0.0, 0);
    for (i, x) in q.iter().enumerate() {
        sum += (x * x) as f64;
        if sum >= all / PARTS as f64 || i + 1 == q.len() {
            let (c, e) = over(s, &q[from..=i], at + from as isize);
            if e > 0.9 * sum && sum > 0.5 * all / PARTS as f64 {
                seen += 1;
                if !(0.45..2.0).contains(&(c / e / gain)) { return false; }
            }
            (from, sum) = (i + 1, 0.0);
        }
    }
    gain > 0.0 && seen * 2 >= PARTS
}

/// Is it quiet at the sound's first pitch right before it and at its last one right after it? A note in music with the same pitch goes on
/// or was there already.
fn alone(s: &[f32], notes: &[Note], rate: f64, at: isize, q: &[f32]) -> bool {
    let (c, e) = over(s, q, at);
    let gain = c / e.max(1e-9);
    let n = (rate * 0.04) as isize;
    let loud = |f: f32, from: isize| {
        let (mut a, mut b, mut seen) = (0.0, 0.0, 0);
        for i in from.max(0)..(from + n).min(s.len() as isize) {
            let w = (i as f64 / rate * f as f64 * std::f64::consts::TAU).sin_cos();
            a += s[i as usize] as f64 * w.0;
            b += s[i as usize] as f64 * w.1;
            seen += 1;
        }
        // cut off there: nothing to hear
        if seen * 2 < n { 0.0 } else { 2.0 * a.hypot(b) / seen as f64 }
    };
    // a note is 0.5 loud at full volume. The bookmark is one note only, so it has to be on its own more clearly
    let little = 0.5 * gain * if notes.len() > 1 { 0.4 } else { 0.15 };
    let Some((first, last)) = notes.first().zip(notes.last()) else { return false };
    loud(first.0, at - n - 2) < little && loud(last.0, at + q.len() as isize + 2) < little
}

/// How far the best place has to stand out from the rest of the seconds around it
const CLEAR: f64 = 9.0;
/// fewer places than this say nothing about what is usual (0.2 s of the thinned samples)
const FEW: usize = 48_000 / THIN / 5;
/// ... and once the place is known from the other track
const KNOWN: f64 = 5.0;

/// how much the sound and `s` have in common at every place from `lo` to `hi`, and what is usual there. Places past an end of `s` count for
/// nothing: taken as "nothing in common" they made any game sound stand out, since a key save ends soon after the press
fn look(s: &[f32], q: &[f32], lo: isize, hi: isize) -> (Vec<f64>, f64) {
    let all: f64 = q.iter().map(|x| (x * x) as f64).sum();
    let mut a: Vec<f64> = vec![];
    let c: Vec<f64> = (lo..hi).map(|k| {
        let (c, e) = over(s, q, k);
        if e < 0.4 * all { return 0.0; }
        a.push((c / e.sqrt()).abs());
        c / e.sqrt()
    }).collect();
    a.sort_unstable_by(f64::total_cmp);
    let usual = a.get(a.len() / 2).copied().unwrap_or(0.0) / 0.6745;
    if a.len() < FEW && c.len() > a.len() { return (c, f64::INFINITY); }
    // never less than the rounding to 16 bit does: silence around it isn't a reason to believe anything
    (c, usual.max(0.3 / 32768.0))
}

/// Where the sound begins in `s` (in samples, with a fraction), looked for between `lo` and `hi`. None = it isn't there, or not clearly.
fn find(s: &[f32], notes: &[Note], rate: f64, lo: isize, hi: isize) -> Option<f64> {
    let q = wave_at(notes, rate, 0.0);
    let (st, qt) = (thinned(s), thinned(&q));
    let w = THIN as isize;
    let (c, usual) = look(&st, &qt, lo.div_euclid(w), hi.div_euclid(w));
    let (k, top) = c.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    let k = lo.div_euclid(w) + k as isize;
    if *top < CLEAR * usual || !whole(&st, &qt, k) || !alone(&st, notes, rate / THIN as f64, k, &qt) {
        return None;
    }
    // the right sample: a few waves to both sides, since places where the waves of two notes meet again fit nearly as well (784 and 1175 Hz: 2.6 ms)
    let far = (rate / 180.0) as isize;
    let fits = |q: &[f32], at: isize| { let (c, e) = over(s, q, at); if e > 0.0 { c / e.sqrt() } else { 0.0 } };
    let at = (k * w - far..k * w + far).max_by(|a, b| fits(&q, *a).total_cmp(&fits(&q, *b)))?;
    // and the part of a sample: the top of the curve through three places, twice
    let mut d = 0.0;
    for step in [0.5, 0.1] {
        // it begins `x` later than `at`: its first sample here is x before the start
        let f = |x: f64| fits(&wave_at(notes, rate, -x), at);
        let (a, b, c) = (f(d - step), f(d), f(d + step));
        let bend = a - 2.0 * b + c;
        if bend < 0.0 { d += (0.5 * (a - c) / bend).clamp(-1.0, 1.0) * step; }
    }
    Some(at as f64 + d)
}

/// One sound track of a few pieces
struct Track {
    sides: [Vec<f32>; 2],
}

impl Track {
    fn both(&self) -> Vec<f32> {
        self.sides[0].iter().zip(&self.sides[1]).map(|(a, b)| a + b).collect()
    }
    /// Takes the sound that begins at `at` out, on each side as loud as it is there
    fn take_out(&mut self, notes: &[Note], rate: f64, at: f64) {
        let whole = at.floor();
        let q = wave_at(notes, rate, whole - at);
        for s in &mut self.sides {
            let (c, e) = over(s, &q, whole as isize);
            let gain = (c / e.max(1e-9)).max(0.0) as f32;
            for (i, x) in q.iter().enumerate() {
                if let Some(y) = usize::try_from(whole as isize + i as isize).ok().and_then(|i| s.get_mut(i)) { *y -= gain * x; }
            }
        }
    }
}

/// Takes one sound out of the desktop track and the mix. False = it isn't there, nothing was touched.
fn clean_one(desktop: &mut Track, mix: &mut Track, notes: &[Note], rate: f64, lo: isize, hi: isize) -> bool {
    let Some(at) = find(&desktop.both(), notes, rate, lo, hi) else { return false };
    desktop.take_out(notes, rate, at);
    // the mix is the same samples and the microphone; without the desktop in it ("Only the apps below") the sound isn't there
    let (s, q) = (thinned(&mix.both()), thinned(&wave_at(notes, rate, 0.0)));
    let k = (at / THIN as f64).round() as isize;
    let around = (rate / THIN as f64) as isize;
    let (c, usual) = look(&s, &q, k - around, k + around);
    // a wave more or less: the thinned samples don't lie exactly on it
    let best = (around - 3..=around + 3).filter_map(|i| Some((i, *c.get(i as usize)?))).max_by(|a, b| a.1.total_cmp(&b.1));
    if best.is_some_and(|(i, top)| top > KNOWN * usual && whole(&s, &q, k - around + i)) {
        mix.take_out(notes, rate, at);
    }
    true
}

/// Where the samples of one sound track are in a piece: `step` places per sample of both sides
struct Places {
    at: Vec<u32>,
    step: usize,
}

/// A buffer piece with the places of its mix and desktop track
struct Piece {
    bytes: Vec<u8>,
    rate: f64,
    mix: Places,
    desktop: Places,
    changed: bool,
}

impl Piece {
    fn new(bytes: Vec<u8>) -> Option<Piece> {
        let (rate, mix, desktop) = match bytes.first()? {
            0x47 => {
                let [mix, desktop] = ts_places(&bytes)?;
                (48_000.0, mix, desktop) // s302m knows no other
            }
            0x1A => mkv_places(&bytes)?,
            _ => return None,
        };
        (!desktop.at.is_empty() && mix.at.len() == desktop.at.len()).then_some(Piece { bytes, rate, mix, desktop, changed: false })
    }
    fn len(&self) -> usize { self.desktop.at.len() / self.desktop.step }
    fn read(&self, p: &Places, to: &mut Track) {
        for at in p.at.chunks_exact(p.step) {
            let b = |i: usize| self.bytes[at[i] as usize];
            let (l, r) = if p.step == 4 {
                (i16::from_le_bytes([b(0), b(1)]), i16::from_le_bytes([b(2), b(3)]))
            } else {
                let v = |i: usize| b(i).reverse_bits() as u16;
                ((v(0) | v(1) << 8) as i16, (v(2) >> 4 | v(3) << 4 | v(4) << 12) as i16)
            };
            to.sides[0].push(l as f32 / 32768.0);
            to.sides[1].push(r as f32 / 32768.0);
        }
    }
    /// the track's samples `from` on become these; one that stayed the same keeps its bytes
    fn write(&mut self, desktop: bool, t: &Track, from: usize) {
        let p = if desktop { &self.desktop } else { &self.mix };
        for (n, at) in p.at.chunks_exact(p.step).enumerate() {
            let v = [0, 1].map(|s: usize| (t.sides[s][from + n] * 32768.0).round().clamp(-32768.0, 32767.0) as i16 as u16);
            let mut put = |i: usize, x: u8, keep: u8| {
                let b = &mut self.bytes[at[i] as usize];
                let new = (*b & keep) | (x & !keep);
                if new != *b { *b = new; self.changed = true; }
            };
            if p.step == 4 {
                for (i, x) in [v[0] as u8, (v[0] >> 8) as u8, v[1] as u8, (v[1] >> 8) as u8].into_iter().enumerate() { put(i, x, 0); }
            } else {
                put(0, (v[0] as u8).reverse_bits(), 0);
                put(1, ((v[0] >> 8) as u8).reverse_bits(), 0);
                put(2, (((v[1] & 0xF) << 4) as u8).reverse_bits(), 0xF0); // four bits of its own beside the sample
                put(3, ((v[1] >> 4) as u8).reverse_bits(), 0);
                put(4, ((v[1] >> 12) as u8).reverse_bits(), 0x0F);
            }
        }
    }
}

/// MPEG-TS with s302m sound (capture.rs `buffer_format`). ffmpeg numbers the streams in order: the picture, the mix, the desktop, ...
fn ts_places(d: &[u8]) -> Option<[Places; 2]> {
    let picture = d.chunks_exact(188).find_map(|p| starts(p).filter(|(_, id, _)| (0xE0..=0xEF).contains(id)).map(|x| x.0))?;
    let mut out = [0, 1].map(|_| Places { at: vec![], step: 5 });
    let mut now: [Vec<u32>; 2] = Default::default();
    let mut close = |k: usize, now: &mut Vec<u32>| -> Option<()> {
        // one or more frames: size in bytes, channels and bits, then five bytes for each sample of both sides
        let mut rest = &now[..];
        while rest.len() > 4 {
            let h: Vec<u8> = rest[..4].iter().map(|&i| d[i as usize]).collect();
            let size = u16::from_be_bytes([h[0], h[1]]) as usize;
            if h[2] >> 6 != 0 || (h[3] >> 4) & 3 != 0 || size == 0 { return None; } // not two sides of 16 bit
            let end = (4 + size).min(rest.len());
            out[k].at.extend(&rest[4..4 + (end - 4) / 5 * 5]);
            rest = &rest[end..];
        }
        now.clear();
        Some(())
    };
    for (n, p) in d.chunks_exact(188).enumerate() {
        let pid = (p[1] as u16 & 0x1F) << 8 | p[2] as u16;
        let k = match pid.checked_sub(picture) { Some(1) => 0, Some(2) => 1, _ => continue };
        if p[0] != 0x47 || p[3] & 0x10 == 0 { continue; }
        let mut from = if p[3] & 0x20 != 0 { 5 + p[4] as usize } else { 4 };
        if let Some((_, _, o)) = starts(p) {
            close(k, &mut now[k])?;
            from = o + 9 + *p.get(o + 8)? as usize;
        }
        now[k].extend((from.min(188)..188).map(|i| (n * 188 + i) as u32));
    }
    let [a, b] = &mut now;
    close(0, a)?;
    close(1, b)?;
    Some(out)
}

/// A packet that starts a picture or a sound: (stream, its kind, where)
fn starts(p: &[u8]) -> Option<(u16, u8, usize)> {
    if p[0] != 0x47 || p[1] & 0x40 == 0 || p[3] & 0x10 == 0 { return None; }
    let o = if p[3] & 0x20 != 0 { 5 + p[4] as usize } else { 4 };
    let h = p.get(o..o + 4)?;
    (h[..3] == [0, 0, 1]).then_some(((p[1] as u16 & 0x1F) << 8 | p[2] as u16, h[3], o))
}

/// Matroska with plain 16-bit sound (AV1)
fn mkv_places(d: &[u8]) -> Option<(f64, Places, Places)> {
    // a number of 1 to 8 bytes; without its length mark for a size
    fn num(d: &[u8], at: usize, mark: bool) -> Option<(u64, usize)> {
        let first = *d.get(at)?;
        let n = first.leading_zeros() as usize + 1;
        if n > 8 { return None; }
        let start = if mark { first as u64 } else { first as u64 & (0xFF >> n) };
        Some((d.get(at + 1..at + n)?.iter().fold(start, |v, b| v << 8 | *b as u64), at + n))
    }
    let (mut at, mut tracks) = (0, vec![]); // each track: number, is it 16-bit sound of two sides, rate
    let mut out = [0, 1].map(|_| Places { at: vec![], step: 4 });
    let mut wanted: Option<[u64; 2]> = None;
    while let Some((id, a)) = num(d, at, true) {
        let Some((size, body)) = num(d, a, false) else { break };
        let end = body.saturating_add(size as usize).min(d.len());
        let value = || d[body..end].iter().fold(0u64, |v, b| v << 8 | *b as u64);
        // inside of these; everything else is one step. A piece that broke off, or a size that isn't known, ends with the file
        if matches!(id, 0x18538067 | 0x1F43B675 | 0x1654AE6B | 0xAE | 0xE1 | 0xA0) {
            if id == 0xAE { tracks.push((0u64, false, 0.0f64, 0u64, 0u64)); }
            at = body;
            continue;
        }
        if let Some(t) = tracks.last_mut() {
            match id {
                0xD7 => t.0 = value(),
                0x83 => t.1 = value() == 2,
                0xB5 => t.2 = if end - body == 4 { f32::from_bits(value() as u32) as f64 } else { f64::from_bits(value()) },
                0x9F => t.3 = value(),
                0x6264 => t.4 = value(),
                _ => {}
            }
        }
        if matches!(id, 0xA3 | 0xA1) {
            if wanted.is_none() {
                let s: Vec<_> = tracks.iter().filter(|t| t.1).collect();
                let two = s.get(..2)?;
                if two.iter().any(|t| t.3 != 2 || t.4 != 16) { return None; }
                wanted = Some([two[0].0, two[1].0]);
            }
            let (track, b) = num(d, body, false)?;
            if let Some(k) = wanted.and_then(|w| w.iter().position(|x| *x == track)) {
                if d.get(b + 2)? & 6 != 0 { return None; } // several frames in one block: ffmpeg doesn't do that with plain sound
                let from = b + 3;
                out[k].at.extend((from..from + end.saturating_sub(from) / 4 * 4).map(|i| i as u32));
            }
        }
        at = end;
    }
    let rate = tracks.iter().find(|t| t.1)?.2;
    let [mix, desktop] = out;
    (8000.0..=192_000.0).contains(&rate).then_some((rate, mix, desktop))
}

/// The copies, deleted with the save
pub(super) struct Copies(Option<PathBuf>);
impl Drop for Copies {
    fn drop(&mut self) {
        if let Some(d) = &self.0 { let _ = std::fs::remove_dir_all(d); }
    }
}

/// `paths` (a clip's pieces, oldest first) with Echo's own sounds taken out: the pieces that had one are copies in a folder inside `place`,
/// which goes with the second value. Anything unexpected = the pieces as they are.
pub(super) fn without(paths: &[PathBuf], place: &Path) -> (Vec<PathBuf>, Copies) {
    let mut copies = Copies(None);
    let sounds: Vec<(u64, Sound)> = PLAYED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if OFF.load(Ordering::Relaxed) || sounds.is_empty() { return (paths.to_vec(), copies); }
    let out = clean(paths, place, &sounds, &mut copies);
    (out, copies)
}

/// How long after the noted moment a piece with the sound can still end: it starts to play (1 s), the piece fills up (2 s), ffmpeg
/// closes it (1.5 s)
const LATE: f64 = 4.5;

fn clean(paths: &[PathBuf], place: &Path, sounds: &[(u64, Sound)], copies: &mut Copies) -> Vec<PathBuf> {
    static N: AtomicU32 = AtomicU32::new(0);
    let t0 = Instant::now();
    let mut out = paths.to_vec();
    let times: Vec<SystemTime> = paths.iter().map(|p| super::modified(p).unwrap_or(UNIX_EPOCH)).collect();
    let ends: Vec<f64> = times.iter().map(|t| t.duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())).collect();
    let mut open: Vec<(usize, Piece)> = vec![];
    let (mut there, mut gone) = (0, 0);
    let mut keep = |i: usize, p: &Piece, copies: &mut Copies| {
        if !p.changed { return; }
        let dir = copies.0.get_or_insert_with(|| place.join(format!("save_own_{}_{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)))).clone();
        let to = dir.join(paths[i].file_name().unwrap_or_default());
        // the lengths of AV1 pieces are looked up next to them (save.rs `listed_lengths`)
        if !dir.exists() && std::fs::create_dir_all(&dir).is_ok() {
            if let Some(from) = paths[0].parent() { let _ = std::fs::copy(from.join(super::save::PIECE_LIST), dir.join(super::save::PIECE_LIST)); }
        }
        // the names on the tracks go by when a piece was recorded
        let done = std::fs::write(&to, &p.bytes).and_then(|_| std::fs::File::options().write(true).open(&to)?.set_modified(times[i]));
        if done.is_ok() { out[i] = to; }
    };
    for (ms, kind) in sounds {
        let at = *ms as f64 / 1000.0;
        let near: Vec<usize> = (0..paths.len()).filter(|&i| (at - 0.2..at + LATE).contains(&ends[i])).collect();
        let Some(&first) = near.first() else { continue };
        if t0.elapsed() > PATIENCE { break; }
        there += 1;
        // the ones before are done
        while open.first().is_some_and(|o| o.0 < first) { let (i, p) = open.remove(0); keep(i, &p, copies); }
        for &i in &near {
            if open.iter().any(|o| o.0 == i) { continue; }
            let Some(p) = std::fs::read(&paths[i]).ok().and_then(Piece::new) else { break };
            open.push((i, p));
        }
        let Some(rate) = open.first().map(|o| o.1.rate) else { continue };
        if open.iter().any(|o| o.1.rate != rate) { continue; }
        let (mut mix, mut desktop) = (Track { sides: Default::default() }, Track { sides: Default::default() });
        let mut from = vec![];
        for (_, p) in &open {
            from.push(desktop.sides[0].len());
            p.read(&p.mix, &mut mix);
            p.read(&p.desktop, &mut desktop);
        }
        // the first piece's sound ends where it was closed, or up to 1.5 s before
        let begin = open[0].1.len() as f64 / rate + at - ends[open[0].0];
        let (lo, hi) = (((begin - 0.5) * rate) as isize, ((begin + 3.0) * rate) as isize);
        if clean_one(&mut desktop, &mut mix, notes(*kind), rate, lo, hi) {
            gone += 1;
            for ((_, p), &from) in open.iter_mut().zip(&from) {
                p.write(true, &desktop, from);
                p.write(false, &mix, from);
            }
        }
    }
    for (i, p) in &open { keep(*i, p, copies); }
    if there > 0 {
        super::log_line(&format!("save: Echo's own sound taken out {gone} of {there} time(s) in {} ms", t0.elapsed().as_millis()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    struct Dice(u64);
    impl Dice {
        fn roll(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (self.0 >> 40) as f32 / (1u64 << 24) as f32
        }
        fn between(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.roll() }
    }

    /// `secs` of something like a game: a low rumble, hiss, shots, and pings of any pitch
    fn game(d: &mut Dice, secs: f64, loud: f32) -> Vec<f32> {
        let n = (secs * RATE) as usize;
        let mut v = vec![0.0f32; n];
        let mut low = 0.0;
        for x in &mut v {
            low = low * 0.995 + d.between(-0.02, 0.02);
            *x = low + d.between(-0.02, 0.02);
        }
        for _ in 0..(secs * 6.0) as usize {
            let (at, long, high) = ((d.roll() * n as f32) as usize, d.between(0.02, 0.4), d.between(150.0, 3000.0));
            let (amp, noisy) = (d.between(0.03, 0.4), d.roll() < 0.6);
            for i in 0..((long * RATE as f32) as usize).min(n - at) {
                let t = i as f32 / RATE as f32;
                let w = if noisy { d.between(-1.0, 1.0) } else { (t * high * std::f32::consts::TAU).sin() };
                v[at + i] += w * amp * (-t * 5.0 / long).exp();
            }
        }
        v.iter().map(|x| x * loud).collect()
    }

    fn track(l: &[f32], r: &[f32]) -> Track {
        let sixteen = |v: &[f32]| v.iter().map(|x| (x * 32768.0).round().clamp(-32768.0, 32767.0) / 32768.0).collect();
        Track { sides: [sixteen(l), sixteen(r)] }
    }
    fn put(v: &mut [f32], kind: Sound, at: f64, gain: f32) {
        let q = wave_at(notes(kind), RATE, at.ceil() - at);
        for (i, x) in q.iter().enumerate() { if let Some(y) = v.get_mut(at.ceil() as usize + i) { *y += gain * x; } }
    }
    fn db(v: &[f32]) -> f32 { 10.0 * (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32 + 1e-12).log10() }
    fn same(a: &Track, b: &Track) -> bool { a.sides == b.sides }
    fn clean(d: &mut Track, m: &mut Track, kind: Sound) -> bool {
        let hi = d.sides[0].len() as isize;
        clean_one(d, m, notes(kind), RATE, 0, hi)
    }

    /// every case with dice of its own, four at a time: one after the other they took three minutes
    fn cases<T: Send>(how_many: usize, seed: u64, one: impl Fn(usize, &mut Dice) -> T + Sync) -> Vec<T> {
        let one = &one;
        std::thread::scope(|s| {
            let l: Vec<_> = (0..4).map(|k| s.spawn(move || (k..how_many).step_by(4).map(|n| one(n, &mut Dice(seed + 7919 * n as u64))).collect::<Vec<T>>())).collect();
            l.into_iter().flat_map(|t| t.join().unwrap()).collect()
        })
    }

    #[test]
    fn sixty_sounds_under_all_kinds_of_games() {
        let all = cases(60, 7, |n, d| {
            let kind = [Sound::Saved, Sound::Saved, Sound::Mark, Sound::Shot, Sound::Auto, Sound::Stopped][n % 6];
            let g = game(d, 4.0, [0.1, 0.4, 1.0][n / 2 % 3]);
            let (gain, at) = ([0.1, 0.25, 0.5, 0.9][n % 4], d.between(0.3, 3.2) as f64 * RATE);
            let mut with = g.clone();
            put(&mut with, kind, at, gain);
            let (mut t, mut m) = (track(&with, &with), track(&with, &with));
            let hit = clean(&mut t, &mut m, kind);
            let long = wave_at(notes(kind), RATE, 0.0).len();
            let (a, b) = (at as usize, at as usize + long);
            let left: Vec<f32> = t.sides[0][a..b].iter().zip(&g[a..b]).map(|(x, y)| x - y).collect();
            let there: Vec<f32> = with[a..b].iter().zip(&g[a..b]).map(|(x, y)| x - y).collect();
            // what stays has to lie under the game
            let heard = db(&left) > db(&g[a..b]) - 3.0 && db(&left) > -50.0;
            assert!(db(&t.sides[0][a..b]) <= db(&with[a..b]) + 0.01, "{n}: louder than before");
            (hit, heard.then(|| (n, db(&there), db(&left), db(&g[a..b]))))
        });
        let (found, loud_left) = (all.iter().filter(|x| x.0).count(), all.iter().filter_map(|x| x.1).collect::<Vec<_>>());
        eprintln!("found {found} of 60, heard after it: {loud_left:?}");
        assert!(found >= 45 && loud_left.len() <= 2, "found {found} of 60, heard after it: {loud_left:?}");
    }

    /// A key save ends with the piece of the press: most of the places looked at lie past its end, and those say nothing about the game
    #[test]
    fn a_game_at_the_very_end_of_a_clip_stays_as_it_is() {
        let at = |s: f64| (s * RATE) as isize;
        let all = cases(60, 11, |n, d| {
            let kind = [Sound::Saved, Sound::Mark, Sound::Shot, Sound::Auto, Sound::Stopped][n % 5];
            let press = d.between(0.7, 1.4) as f64;
            let v = game(d, 2.0, 0.3);
            let (lo, hi) = (at(press - 0.5), at(press + 3.0));
            let mut t = Track { sides: [v.clone(), v.clone()] };
            let wrong = clean_one(&mut t, &mut Track { sides: [v.clone(), v.clone()] }, notes(kind), RATE, lo, hi);
            let mut w = v;
            put(&mut w, kind, press * RATE, 0.5);
            (wrong, clean_one(&mut Track { sides: [w.clone(), w.clone()] }, &mut Track { sides: [w.clone(), w] }, notes(kind), RATE, lo, hi))
        });
        let (wrong, found) = (all.iter().filter(|x| x.0).count(), all.iter().filter(|x| x.1).count());
        println!("taken for Echo's {wrong} of 60, found {found} of 60");
        assert_eq!(wrong, 0);
        assert!(found >= 48, "{found} of 60");
    }

    /// Nothing else to hear (a muted game, a menu): that silence is what is usual there, also at the end of a clip
    #[test]
    fn the_sound_alone_in_silence_is_taken_out() {
        for (kind, press) in [(Sound::Saved, 0.7), (Sound::Mark, 1.0), (Sound::Shot, 1.3), (Sound::Auto, 1.0), (Sound::Stopped, 1.2)] {
            let mut w = vec![0.0f32; 2 * RATE as usize];
            put(&mut w, kind, press * RATE, 0.5);
            let (mut a, mut b) = (Track { sides: [w.clone(), w.clone()] }, Track { sides: [w.clone(), w] });
            assert!(clean_one(&mut a, &mut b, notes(kind), RATE, ((press - 0.5) * RATE) as isize, ((press + 3.0) * RATE) as isize), "at {press}");
            for t in [&a, &b] { assert!(db(&t.sides[1]) < -60.0, "{}", db(&t.sides[1])); }
        }
    }

    #[test]
    fn what_isnt_echos_sound_stays_as_it_is() {
        let secs = |s: f64| (s * RATE) as usize;
        let pings: usize = cases(40, 3, |n, d| {
            let mut pings = 0;
            let mut v = game(d, 4.0, 0.3);
            match n % 4 {
                0 => {}
                // the first note held, as in music
                1 => for (i, x) in v.iter_mut().enumerate() { *x += 0.2 * (i as f32 / RATE as f32 * 784.0 * std::f32::consts::TAU).sin(); },
                // both notes at once
                2 => for (i, x) in v.iter_mut().enumerate() { let t = i as f32 / RATE as f32 * std::f32::consts::TAU; *x += 0.1 * ((t * 784.0).sin() + (t * 1174.7).sin()); },
                // a melody through the same notes, slower
                _ => for (i, x) in v.iter_mut().enumerate() {
                    let t = i as f32 / RATE as f32;
                    let f = [784.0, 1174.7, 987.8, 784.0][(t * 4.0) as usize % 4];
                    *x += 0.2 * (t * f * std::f32::consts::TAU).sin() * (-(t * 4.0).fract() * 3.0).exp();
                },
            }
            for kind in [Sound::Saved, Sound::Mark, Sound::Shot, Sound::Auto, Sound::Stopped, Sound::Failed] {
                let (mut t, mut m) = (track(&v, &v), track(&v, &v));
                let (t0, m0) = (track(&v, &v), track(&v, &v));
                let hit = clean(&mut t, &mut m, kind);
                // the bookmark is one short note: a ping of the game with that very pitch passes for it (14 of 400 clips without a bookmark in
                // them, with six pings a second; no limit tells the two apart). No more than its own tenth of a second may be gone then
                if hit && matches!(kind, Sound::Mark) {
                    let gone = t0.sides[0].iter().zip(&t.sides[0]).filter(|(a, b)| a != b).count();
                    assert!(gone <= wave_at(notes(kind), RATE, 0.0).len() + 2, "{n}: {gone}");
                    pings += 1;
                    continue;
                }
                assert!(!hit && same(&t, &t0) && same(&m, &m0), "{n}: {hit}, {:?}", notes(kind));
            }
            pings
        }).iter().sum();
        assert!(pings <= 4, "{pings} of 40");
        // silence, and a clip shorter than the sound
        for v in [vec![0.0; secs(3.0)], vec![0.0; 100]] {
            let (mut t, mut m) = (track(&v, &v), track(&v, &v));
            assert!(!clean(&mut t, &mut m, Sound::Saved));
        }
    }

    #[test]
    fn two_saves_in_a_row_and_one_side_louder() {
        let g = game(&mut Dice(5), 4.0, 0.2);
        let (mut l, mut r) = (g.clone(), g.clone());
        for at in [50_000.3, 71_234.8] { put(&mut l, Sound::Saved, at, 0.5); put(&mut r, Sound::Saved, at, 0.2); }
        let (mut t, mut m) = (track(&l, &r), track(&l, &r));
        assert!(clean(&mut t, &mut m, Sound::Saved) && clean(&mut t, &mut m, Sound::Saved));
        assert!(!clean(&mut t, &mut m, Sound::Saved), "there were two");
        for t in [&t, &m] {
            for side in &t.sides {
                let left: Vec<f32> = side.iter().zip(&g).map(|(a, b)| a - b).collect();
                assert!(db(&left[50_000..81_000]) < -55.0, "{}", db(&left[50_000..81_000]));
            }
        }
    }

    #[test]
    fn a_mix_with_a_voice_over_it_is_cleaned_too_and_one_without_the_desktop_isnt_touched() {
        let mut d = Dice(11);
        let (g, voice) = (game(&mut d, 4.0, 0.2), game(&mut d, 4.0, 0.4));
        let mut desk = g.clone();
        put(&mut desk, Sound::Saved, 90_000.6, 0.5);
        let mix: Vec<f32> = desk.iter().zip(&voice).map(|(a, b)| a * 0.7 + b).collect();
        let (mut t, mut m) = (track(&desk, &desk), track(&mix, &mix));
        assert!(clean(&mut t, &mut m, Sound::Saved));
        let left: Vec<f32> = (0..g.len()).map(|i| m.sides[1][i] - g[i] * 0.7 - voice[i]).collect();
        assert!(db(&left[90_000..99_600]) < -45.0, "{}", db(&left[90_000..99_600]));
        let (mut t, mut m, m0) = (track(&desk, &desk), track(&voice, &voice), track(&voice, &voice));
        assert!(clean(&mut t, &mut m, Sound::Saved) && same(&m, &m0));
    }

    #[test]
    fn a_sound_cut_off_by_the_end_of_the_clip() {
        let g = game(&mut Dice(9), 3.0, 0.1);
        let mut with = g.clone();
        put(&mut with, Sound::Saved, g.len() as f64 - 6_000.0, 0.5); // 125 of its 200 ms
        let (mut t, mut m) = (track(&with, &with), track(&with, &with));
        assert!(clean(&mut t, &mut m, Sound::Saved));
        let n = g.len();
        let left: Vec<f32> = t.sides[0].iter().zip(&g).map(|(a, b)| a - b).collect();
        assert!(db(&left[n - 6_000..]) < -50.0, "{}", db(&left[n - 6_000..]));
    }

    /// what is written into a piece is what comes out of it again, on both sides, and the bits that aren't sound stay
    #[test]
    fn every_sample_survives_the_way_through_a_piece() {
        let v: Vec<i16> = [0, 1, -1, 300, -200, 5000, 3000, -4096, 4095, i16::MAX, i16::MIN].into_iter().chain((-32_000..32_000).step_by(997)).collect();
        for step in [4, 5] {
            // a second track that isn't touched, and every bit set before
            let places = |k: usize| Places { at: (0..v.len() * step).map(|i| (k * v.len() * step + i) as u32).collect(), step };
            let mut p = Piece { bytes: vec![0xFF; 2 * v.len() * step], rate: RATE, mix: places(0), desktop: places(1), changed: false };
            let side = |r: bool| v.iter().enumerate().map(|(i, x)| if r { v[v.len() - 1 - i] } else { *x } as f32 / 32768.0).collect::<Vec<f32>>();
            let t = Track { sides: [side(false), side(true)] };
            p.write(true, &t, 0);
            let mut back = Track { sides: [vec![], vec![]] };
            p.read(&p.desktop, &mut back);
            assert!(back.sides == t.sides, "{step} bytes a sample");
            assert!(p.changed && p.bytes[..v.len() * step].iter().all(|b| *b == 0xFF));
            if step == 5 { assert!(p.bytes[v.len() * step..].chunks_exact(5).all(|c| c[2] & 0xF0 == 0xF0 && c[4] & 0x0F == 0x0F), "the four bits beside each sample"); }
        }
    }

    /// real pieces from ffmpeg, both kinds, the sound over the join of two: everything but the two tracks stays the same
    #[test]
    fn real_pieces_keep_everything_else() {
        let ff = |a: &[&str]| std::process::Command::new("ffmpeg").args(["-v", "error", "-nostdin", "-y"]).args(a).output();
        if ff(&["-version"]).is_err() {
            assert!(std::env::var_os("ECHO_TESTS_NEED_FFMPEG").is_none(), "no ffmpeg");
            return;
        }
        let root = std::env::temp_dir().join(format!("echo_ownsound_{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let s = |p: &Path| p.to_string_lossy().into_owned();
        // 6 s, seven tracks: the sound at 3.9 s in the first two
        let g = game(&mut Dice(21), 6.0, 0.2);
        let mut with = g.clone();
        put(&mut with, Sound::Saved, 3.9 * RATE + 0.4, 0.5);
        let mut raw = vec![];
        for i in 0..g.len() {
            for t in 0..7 {
                let v = if t < 2 { with[i] } else { g[(i * (t + 1)) % g.len()] };
                for x in [v, v * 0.5] { raw.extend(((x * 32768.0) as i16).to_le_bytes()); }
            }
        }
        let pcm = root.join("in.raw");
        std::fs::write(&pcm, raw).unwrap();
        let split: String = (0..7).map(|t| format!("[1:a]pan=stereo|c0=c{}|c1=c{}[a{t}];", t * 2, t * 2 + 1)).collect();
        for (name, codec, format) in [("ts", "s302m", "mpegts"), ("mkv", "pcm_s16le", "matroska")] {
            let dir = root.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let (pcm, to) = (s(&pcm), s(&dir.join("seg_%04d.ts")));
            let mut a = vec!["-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=6", "-f", "s16le", "-ar", "48000", "-ac", "14", "-i", &pcm,
                "-filter_complex", split.trim_end_matches(';')];
            let maps: Vec<String> = (0..7).map(|t| format!("[a{t}]")).collect();
            a.extend(["-map", "0:v"]);
            maps.iter().for_each(|m| a.extend(["-map", m.as_str()]));
            a.extend(["-c:v", "mpeg2video", "-g", "60", "-bf", "0", "-c:a", codec, "-strict", "-2", "-f", "segment", "-segment_time", "2",
                "-segment_format", format, "-reset_timestamps", "1", &to]);
            let o = ff(&a).unwrap();
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
            let pieces: Vec<PathBuf> = (0..3).map(|i| dir.join(format!("seg_{i:04}.ts"))).collect();
            let start = SystemTime::now() - Duration::from_secs(100);
            for (i, p) in pieces.iter().enumerate() {
                std::fs::File::options().write(true).open(p).unwrap().set_modified(start + Duration::from_secs(2 * i as u64 + 2)).unwrap();
            }
            let before: Vec<Vec<u8>> = pieces.iter().map(|p| std::fs::read(p).unwrap()).collect();
            let at = start.duration_since(UNIX_EPOCH).unwrap().as_millis() as u64 + 3_600;
            let mut copies = Copies(None);
            let out = super::clean(&pieces, &dir, &[(at, Sound::Saved)], &mut copies);
            assert_eq!((out[0] == pieces[0], out[1] == pieces[1], out[2] == pieces[2]), (true, false, false), "{name}: {out:?}");
            assert!(pieces.iter().zip(&before).all(|(p, b)| std::fs::read(p).unwrap() == *b), "{name}: the buffer was changed");
            for i in [1, 2] {
                assert_eq!(super::super::modified(&out[i]), super::super::modified(&pieces[i]));
                assert_eq!(std::fs::metadata(&out[i]).unwrap().len(), before[i].len() as u64);
                let sums = |p: &Path| {
                    let o = ff(&["-i", &s(p), "-map", "0", "-c", "copy", "-f", "streamhash", "-hash", "md5", "-"]).unwrap();
                    String::from_utf8_lossy(&o.stdout).lines().map(String::from).collect::<Vec<_>>()
                };
                let (a, b) = (sums(&pieces[i]), sums(&out[i]));
                assert_eq!((a.len(), &a[0], &a[3..]), (8, &b[0], &b[3..]), "{name}");
                assert!(a[1] != b[1] && a[2] != b[2], "{name}");
            }
            let mut left = vec![];
            for p in &out {
                for t in ["0:a:0", "0:a:1"] {
                    let o = ff(&["-i", &s(p), "-map", t, "-f", "s16le", "-"]).unwrap();
                    for side in [0, 2] { left.push(o.stdout.chunks_exact(4).map(|b| i16::from_le_bytes([b[side], b[side + 1]]) as f32 / 32768.0).collect::<Vec<_>>()); }
                }
            }
            // both tracks, both sides (the right one is half as loud)
            for t in 0..4 {
                let all: Vec<f32> = [&left[t][..], &left[4 + t], &left[8 + t]].concat();
                assert_eq!(all.len(), g.len());
                let (a, b) = ((3.9 * RATE) as usize, (4.1 * RATE) as usize);
                let half = if t % 2 == 1 { 0.5 } else { 1.0 };
                let d: Vec<f32> = all[a..b].iter().zip(&g[a..b]).map(|(x, y)| x - y * half).collect();
                assert!(db(&d) < -55.0, "{name}, track {}, side {}: {}", t / 2, t % 2, db(&d));
            }
            let dir = copies.0.clone().unwrap();
            drop(copies);
            assert!(!dir.exists());
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
