//! The replay buffer over a restart of the recorder (26 Dec 2026). Every start began with an empty buffer, so a clip key pressed
//! shortly after a new microphone, another setting or a recorder that got stuck gave a short clip. The pieces from before stay now, and a
//! save takes from them what the new ones don't have yet. The seconds in which nothing recorded are missing: the clip jumps there.
//!
//! - Two runs are only joined when their pieces say that they match (`kind_of`): ffmpeg joins another size or codec without an error, and
//!   the clip doesn't play. No match = the clip has the new pieces only, as before.
//! - The last piece of a run is left out. The recorder is stopped in the middle of a picture, and AV1's last piece isn't whole either.
//! - Old and new pieces together never take more room than the buffer has: for each new one the oldest goes (`look_after`).
//! - Thrown away when somebody could have wanted it out of the clips (`Seen`, a pause, "Start fresh after each clip"), when the
//!   times in them are broken, when the recorder was away for two minutes, and when Echo itself starts.
//!
//! Server switch `off:keep_buffer`.

use super::{brokenpiece, log_line, membuf, SEG};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

pub static OFF: AtomicBool = AtomicBool::new(false);
static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

/// a recorder that was away longer than this starts with an empty buffer: the clip would jump to another moment of the evening
const AWAY: Duration = Duration::from_secs(120);
/// the old pieces go when less than this is free, on the drive or in memory
const ROOM: u64 = 2 * 1024 * 1024 * 1024;

/// What the pieces show and what is heard in them, and how many pictures a second: that isn't in every encoder's header
#[derive(Clone, Default, PartialEq, Debug)]
pub(super) struct Seen {
    pub monitor: String,
    pub capture: String,
    pub window: isize,
    pub desktop: bool,
    pub mic: bool,
    pub fps: u32,
}
impl Seen {
    /// something was taken out of the recording: then it mustn't come back in a clip. Or another frame rate, which can't be joined
    fn more_than(&self, now: &Seen) -> bool {
        (&self.monitor, &self.capture, self.window) != (&now.monitor, &now.capture, now.window) || (self.desktop && !now.desktop) || (self.mic && !now.mic) || self.fps != now.fps
    }
}

enum Place {
    File(PathBuf),
    Memory(membuf::Held),
}

/// One piece of an earlier run. Its file goes with the last one who holds it, also a save that still reads it
struct Old {
    wrote: SystemTime,
    /// not the name of any new piece
    name: String,
    /// from the list ffmpeg wrote (AV1)
    length: Option<f64>,
    at: Place,
}
impl Drop for Old {
    fn drop(&mut self) {
        if let Place::File(p) = &self.at {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[derive(Default)]
struct Kept {
    dir: PathBuf,
    /// oldest first
    runs: VecDeque<VecDeque<Arc<Old>>>,
    /// how many runs there were: the clock can jump, this can't
    n: u32,
    /// pieces the buffer has room for
    room: usize,
    /// None = Echo's recorder hasn't started yet
    seen: Option<Seen>,
    /// what is in the buffer now isn't for later
    broke: bool,
    watched: bool,
}
impl Kept {
    /// the oldest pieces over the room, with `new` ones beside them
    fn over(&mut self, new: usize) -> Vec<Arc<Old>> {
        let mut many = (self.runs.iter().map(VecDeque::len).sum::<usize>() + new).saturating_sub(self.room);
        let mut gone = Vec::new();
        while many > 0 {
            let Some(run) = self.runs.front_mut() else { break };
            match run.pop_front() {
                Some(p) => {
                    gone.push(p);
                    many -= 1;
                }
                None => {
                    self.runs.pop_front();
                }
            }
        }
        self.runs.retain(|r| !r.is_empty());
        gone
    }
}

fn kept() -> MutexGuard<'static, Option<Kept>> {
    KEPT.lock().unwrap_or_else(|e| e.into_inner())
}

/// ... and only the one for this folder
fn with<T>(dir: &Path, f: impl FnOnce(&mut Kept) -> T) -> Option<T> {
    kept().as_mut().filter(|k| k.dir == dir).map(f)
}

/// The recorder has stopped and starts again: its pieces step aside. `secs` = what the new buffer holds
pub(super) fn restart(dir: &Path, now: Seen, secs: u32) {
    let keep = {
        let mut all = kept();
        let k = all.get_or_insert_with(Kept::default);
        if k.dir != dir {
            *k = Kept { dir: dir.to_path_buf(), ..Default::default() };
        }
        k.room = membuf::wrap_for(secs);
        k.n += 1;
        let more = k.seen.replace(now.clone()).is_none_or(|before| before.more_than(&now));
        let broke = std::mem::take(&mut k.broke);
        (!more && !broke && !OFF.load(Ordering::Relaxed)).then_some(k.n)
    };
    let Some(n) = keep else { return clear(dir) };
    let run = step_aside(dir, n);
    let secs: f64 = run.iter().zip(run.iter().skip(1)).filter_map(|(a, b)| b.wrote.duration_since(a.wrote).ok()).map(|d| d.as_secs_f64().min(4.0 * SEG as f64)).sum();
    let count = run.len();
    let gone = with(dir, |k| {
        if !run.is_empty() {
            k.runs.push_back(run);
        }
        // paused in this very moment, or the newest one is too old by now (a clock that jumped back isn't asked)
        let late = k.runs.back().and_then(|r| r.back()).is_none_or(|p| SystemTime::now().duration_since(p.wrote).map_or(true, |t| t > AWAY));
        if k.broke || late {
            return k.runs.drain(..).flatten().collect();
        }
        k.over(0)
    });
    drop(gone);
    let watch = with(dir, |k| !k.runs.is_empty() && !std::mem::replace(&mut k.watched, true)).unwrap_or(false);
    if watch {
        let d = dir.to_path_buf();
        if std::thread::Builder::new().name("old pieces".into()).stack_size(256 * 1024).spawn(move || look_after(&d)).is_err() {
            with(dir, |k| k.watched = false);
            clear(dir); // nobody would make room
        }
    }
    if count > 0 && with(dir, |k| !k.runs.is_empty()).unwrap_or(false) {
        log_line(&format!("buffer: about {secs:.0} s from before the restart stay for the next clips"));
    }
}

/// Windows refuses to move or delete a file that somebody reads: ffmpeg takes a piece for a Record in 0.2 s, a virus scanner looks at a new one.
/// Tried again until `end`, which all pieces share, so a drive that refuses everything costs one wait and not one per piece
pub(super) fn patient(end: Instant, mut f: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    loop {
        match f() {
            // access denied, a sharing violation, a locked part
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33)) && Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            r => return r,
        }
    }
}
/// how long the pieces of one go may take together
pub(super) fn patience() -> Instant {
    Instant::now() + Duration::from_millis(1500)
}

/// the pieces of the run that ended, oldest first, without its last one
fn step_aside(dir: &Path, n: u32) -> VecDeque<Arc<Old>> {
    let lengths = super::save::listed_lengths(dir);
    let to = dir.join("old");
    let mut pieces = membuf::take(dir);
    pieces.pop();
    let _ = std::fs::create_dir_all(&to);
    let (mut run, end) = (VecDeque::new(), patience());
    for (wrote, path, held) in pieces.into_iter().rev() {
        let own = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let name = format!("run{n}_{own}");
        let at = match held {
            Some(h) => Place::Memory(h),
            None => {
                let to = to.join(&name);
                // one that can't be moved: what is older than it would come after a hole
                if patient(end, || std::fs::rename(&path, &to)).is_err() {
                    break;
                }
                Place::File(to)
            }
        };
        run.push_front(Arc::new(Old { wrote, name, length: lengths.get(&own).copied(), at }));
    }
    run
}

/// in place of deleting the buffer folder: everything but the old pieces
pub(super) fn empty(dir: &Path) {
    let (all, end) = (with(dir, |k| k.runs.is_empty()).unwrap_or(true), patience());
    // somebody made it a link to another drive: only the link goes, what lies there may be theirs
    if all && std::fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_symlink()) {
        let _ = std::fs::remove_dir_all(dir);
        return;
    }
    // each on its own: deleting the folder in one go ends at the first file somebody reads, and what comes after it would stay
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| all || e.file_name() != "old") {
        let p = e.path();
        let _ = patient(end, || if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) });
    }
    if all {
        let _ = std::fs::remove_dir(dir);
    }
}

/// The buffer goes to another folder: nothing of it stays in this one (bufplace.rs)
pub(crate) fn leave(dir: &Path) {
    membuf::close(dir);
    clear(dir);
    empty(dir);
}

/// The old pieces go now ("Start fresh after each clip", the privacy key)
pub(super) fn clear(dir: &Path) {
    let gone = with(dir, |k| k.runs.drain(..).collect::<Vec<_>>());
    drop(gone); // the files go here, not while others wait for the lock
}

/// ... and what is in the buffer now doesn't step aside at the next start (a pause, broken times)
pub(super) fn broke(dir: &Path) {
    with(dir, |k| k.broke = true);
    clear(dir);
}

/// while there are old pieces: room for the new ones
fn look_after(dir: &Path) {
    loop {
        std::thread::sleep(Duration::from_secs(2 * SEG as u64));
        // the drive is asked before the lock: one that stands still must not hold up a pause
        let new = membuf::list(dir).map_or(0, |v| v.len());
        let (drive, memory) = (super::free_space(dir), membuf::ram().map(|r| r.1));
        let r = with(dir, |k| {
            let in_memory = k.runs.iter().flatten().any(|p| matches!(p.at, Place::Memory(_)));
            let short = if in_memory { memory } else { drive }.is_some_and(|free| free < ROOM);
            let gone = if short { k.runs.drain(..).flatten().collect() } else { k.over(new) };
            k.watched = !k.runs.is_empty();
            (gone, k.watched)
        });
        match r {
            Some((_, true)) => {}
            _ => return,
        }
    }
}

/// What ffmpeg needs to be the same in all pieces of a clip: codec, size, picture format, the encoder's own header, and each sound track
fn kind_of(piece: &Path) -> Option<String> {
    let o = super::hidden("ffprobe")
        .args(["-v", "error", "-show_data", "-show_entries", "stream=codec_name,width,height,pix_fmt,sample_rate,channels,extradata", "-of", "default"])
        .arg(piece).output().ok()?;
    let t = String::from_utf8_lossy(&o.stdout);
    (o.status.success() && t.contains("extradata=")).then(|| same_words(&t))
}

/// ffprobe's answer with each header as one line, without the zeros at its end: a recorder's first piece has one fewer there than all
/// others, because the start of the next part of the stream is written with three or four bytes
fn same_words(said: &str) -> String {
    let (mut out, mut header) = (String::new(), String::new());
    let close = |header: &mut String, out: &mut String| {
        if !header.is_empty() {
            let mut h = std::mem::take(header);
            while h.len() >= 2 && h.ends_with("00") {
                h.truncate(h.len() - 2);
            }
            out.push_str(&h);
            out.push('\n');
        }
    };
    for l in said.lines().map(str::trim).filter(|l| !l.is_empty()) {
        // "00000010: 0004 0000 0301 e03c  .......<"
        match l.split_once(": ").filter(|(at, _)| at.len() == 8 && at.bytes().all(|b| b.is_ascii_hexdigit())) {
            Some((_, rest)) => header.extend(rest.split("  ").next().unwrap_or("").chars().filter(|c| !c.is_whitespace())),
            None => {
                close(&mut header, &mut out);
                out.push_str(l);
                out.push('\n');
            }
        }
    }
    close(&mut header, &mut out);
    out
}

/// The pieces of a save
pub(super) struct Filled {
    pub segs: Vec<(SystemTime, PathBuf)>,
    pub covered: f64,
    /// how many of them are from before a restart
    pub older: usize,
    _held: Vec<Arc<Old>>,
    _written: membuf::Written,
}

/// `new` pieces cover `covered` seconds. Fewer than the clip should have = the rest from the runs before, as far as they match
pub(super) fn fill(dir: &Path, new: Vec<(SystemTime, PathBuf)>, seconds: u32, covered: f64) -> Filled {
    let mut missing = (seconds + SEG) as f64 - covered;
    let runs: Vec<Vec<Arc<Old>>> = if missing > 0.0 && !OFF.load(Ordering::Relaxed) {
        with(dir, |k| k.runs.iter().map(|r| r.iter().cloned().collect()).collect()).unwrap_or_default()
    } else {
        vec![]
    };
    let mut out = Filled { segs: new, covered, older: 0, _held: vec![], _written: membuf::Written::default() };
    let Some(kind) = out.segs.first().filter(|_| !runs.is_empty()).and_then(|(_, p)| kind_of(p)) else { return out };
    let to = dir.join(format!("save_old_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&to);
    out._written = membuf::Written::at(to.clone());
    let mut left = brokenpiece::PATIENCE;
    let mut older: VecDeque<(SystemTime, PathBuf)> = VecDeque::new();
    let mut lengths = HashMap::new();
    'runs: for run in runs.iter().rev() {
        let ends: Vec<f64> = run.iter().map(|p| p.wrote.duration_since(SystemTime::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())).collect();
        let (n, has) = super::save::pieces_for(&ends, (missing - SEG as f64).max(0.0).ceil() as u32);
        for (i, p) in run.iter().rev().take(n).enumerate() {
            let at = match &p.at {
                Place::File(f) => f.clone(),
                Place::Memory(h) => {
                    let f = to.join(&p.name);
                    if h.write_to(&f, p.wrote).is_err() {
                        break 'runs;
                    }
                    f
                }
            };
            if !brokenpiece::usable(&at, &mut left) || brokenpiece::only_sound(&at) {
                break 'runs; // what is older would come after a hole
            }
            if i == 0 && kind_of(&at).as_ref() != Some(&kind) {
                log_line("save: what was recorded before the restart has another format - it stays out of the clip");
                break 'runs;
            }
            lengths.extend(p.length.map(|l| (p.name.clone(), l)));
            older.push_front((p.wrote, at));
            out._held.push(p.clone());
        }
        missing -= has;
        out.covered += has;
        if missing <= 0.0 {
            break;
        }
    }
    if older.is_empty() {
        return out;
    }
    log_line(&format!("save: {} piece(s) from before the recorder's restart", older.len()));
    out.older = older.len();
    // the join looks for AV1's lengths next to the first piece
    if let (false, Some(first), Some(new)) = (lengths.is_empty(), older[0].1.parent(), out.segs[0].1.parent()) {
        lengths.extend(super::save::listed_lengths(new));
        let list: String = lengths.iter().map(|(n, l)| format!("{n},0,{l:.6}\n")).collect();
        let _ = std::fs::write(first.join(super::save::PIECE_LIST), list);
    }
    out.segs = older.into_iter().chain(std::mem::take(&mut out.segs)).collect();
    out
}

#[cfg(test)]
#[path = "oldruns_tests.rs"]
mod tests;
