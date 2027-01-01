//! Settings > Quality > Second monitor: a clip and a Record get a second file with what was on another monitor, at the same moments and with
//! the same sound. The picture comes from a program of its own (secondcap.rs), the file is made by secondfile.rs, and here is who says when.
//!
//! - The recorder never waits for any of this and knows nothing about it. `tick` (the watch loop) starts one thread that looks twice a second
//!   whether the recorder records, and runs the other one along with it. With the setting off there is no thread, no program and no folder.
//! - A saved clip or Record puts a job in a line. Its thread makes the second file, one after the other. An error there is a line in the log.
//! - What a file still needs lies in its folder in `.records`, so one that was cut off is finished at the next start (`left_over`).
//! - The second file is never uploaded by itself (`is_second`): whoever shares the game may not think of what stood on the other monitor.
//!
//! Server switch `off:second_monitor`.

use super::secondcap::{self, Shot};
use super::secondfile::{self, Clock, First, Second};
use super::*;
use std::sync::mpsc;

/// server switch off:second_monitor
pub static OFF: AtomicBool = AtomicBool::new(false);
/// the thread of `manage` is there
static RUNS: AtomicBool = AtomicBool::new(false);
/// a second monitor is being recorded, or its pieces are still there
static HAS: AtomicBool = AtomicBool::new(false);
/// a start with an empty buffer, and throwing one away: never at once
static BUFFER: Mutex<()> = Mutex::new(());
/// Echo quits or updates: nothing is started until then (ms)
static QUITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// ... and its program runs: the newest piece is still being written
static WRITES: AtomicBool = AtomicBool::new(false);
/// when the recorder's first picture came (unix seconds)
static ZERO: Mutex<Option<f64>> = Mutex::new(None);
/// how much later than the recorder's its pieces are finished (secondcap.rs `late`), in microseconds. Less than nothing = sooner
static LATE: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
/// it doesn't work here: what the person is told, once
static GAVE_UP: Mutex<Option<String>> = Mutex::new(None);
static REC: std::sync::OnceLock<&'static Recorder> = std::sync::OnceLock::new();
/// folders in `.records` that are being worked on right now
static BUSY: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
/// the Records that run
static RECORDS: Mutex<Vec<Side>> = Mutex::new(Vec::new());
static JOBS: Mutex<Option<mpsc::Sender<Job>>> = Mutex::new(None);

/// starts that broke off within a minute, before it's left alone
const TRIES: usize = 4;
/// how long it's left alone after each of them
const WAITS: [u64; TRIES] = [5, 15, 40, 40];
/// no new piece for this long = it hangs
const SILENT: Duration = Duration::from_secs(20);
/// a drive with less room is left to the game's recording
const ROOM: u64 = 2_000_000_000;
const CLIP: &str = "clip-";
/// how long after its moment the recorder finishes a piece, until it's measured (`wait_of`): 0.16 on a PC with ffmpeg 8.1, for hours
const WAIT: f64 = 0.16;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn secs(t: SystemTime) -> f64 {
    t.duration_since(SystemTime::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// its buffer, next to the recorder's
fn pieces_dir(buf: &Path) -> PathBuf {
    let mut p = buf.as_os_str().to_owned();
    p.push("_second");
    p.into()
}

/// The pieces in it, each with the time the recorder would have finished it at
fn listed(dir: &Path) -> Vec<(SystemTime, PathBuf)> {
    let late = LATE.load(Ordering::Relaxed);
    membuf::list(dir).unwrap_or_default().into_iter().map(|(t, p)| (earlier(t, late), p)).collect()
}

/// `late` microseconds earlier, or later when that is less than nothing
fn earlier(t: SystemTime, late: i64) -> SystemTime {
    let by = Duration::from_micros(late.unsigned_abs());
    if late < 0 { t + by } else { t - by }
}

fn off(cfg: &Settings) -> bool {
    cfg.second_monitor.is_empty() || OFF.load(Ordering::Relaxed) || now_ms() < QUITS.load(Ordering::Relaxed)
}

/// The watch loop, every 3 seconds
pub fn tick(rec: &'static Recorder) {
    if RUNS.load(Ordering::Relaxed) {
        return;
    }
    if off(&rec.settings()) {
        // up to 2 GB that an Echo which crashed left there
        static ONCE: std::sync::Once = std::sync::Once::new();
        // one that ran in this Echo cleans up by itself, after the clips that still read from there
        if REC.get().is_none() {
            ONCE.call_once(|| { let _ = fs::remove_dir_all(pieces_dir(&rec.buf_dir())); });
        }
        return;
    }
    if !secondcap::possible() {
        return;
    }
    let _ = REC.set(rec);
    RUNS.store(true, Ordering::Relaxed);
    if std::thread::Builder::new().name("second-monitor".into()).spawn(move || { manage(rec); RUNS.store(false, Ordering::Relaxed); }).is_err() {
        RUNS.store(false, Ordering::Relaxed);
    }
}

/// The recorder's sound begins, with the first picture (audio.rs). None = without knowing when that was
pub(super) fn first_picture(at: Option<Instant>) {
    *lock(&ZERO) = at.map(|t| secs(SystemTime::now()) - t.elapsed().as_secs_f64());
}

/// How long after its moment the recorder finishes a piece: its pictures wait in ffmpeg until their sound is there. That's up to the PC and its
/// ffmpeg, and the second monitor's picture was 0.1 s ahead of the sound without it. `pieces` = (finished, length) from the first one on.
/// The middle one counts: some come late while everything starts. None = these can't be the first ones
fn wait_of(zero: f64, pieces: &[(f64, f64)]) -> Option<f64> {
    let mut at = zero;
    let mut waits: Vec<f64> = pieces.iter().map(|(end, long)| { at += long; end - at }).collect();
    waits.sort_by(f64::total_cmp);
    waits.get(waits.len() / 2).copied().filter(|w| waits.len() >= 5 && (0.0..1.0).contains(w))
}

/// ... of the recorder that runs since `zero`. Its first eight pieces are there for 40 s at least
fn measured(buf: &Path, zero: f64) -> Option<f64> {
    let mut segs = membuf::list(buf).ok()?;
    segs.retain(|s| secs(s.0) > zero);
    segs.truncate(8);
    // gpu-screen-recorder's are all exactly that long
    if cfg!(target_os = "linux") {
        return wait_of(zero, &segs.iter().map(|s| (secs(s.0), SEG as f64)).collect::<Vec<_>>());
    }
    let listed = save::listed_lengths(buf);
    let (segs, _files) = membuf::files(buf, segs).ok()?;
    wait_of(zero, &segs.iter().map(|(t, p)| Some((secs(*t), secondfile::long(p, &listed)?))).collect::<Option<Vec<_>>>()?)
}

/// what to tell the person, once
pub fn gave_up() -> Option<String> {
    lock(&GAVE_UP).take()
}

/// Echo quits or updates: the program goes (on Windows it holds Echo's own exe). An update that fails goes on recording, so not for good
pub(super) fn quit() {
    if !RUNS.load(Ordering::Relaxed) {
        return;
    }
    QUITS.store(now_ms() + 30_000, Ordering::Relaxed);
    let began = Instant::now();
    while RUNS.load(Ordering::Relaxed) && began.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// what is recorded and how: something else here is a new start
fn picked(c: &Settings) -> (String, String, u32, bool, u32, String) {
    (c.second_monitor.clone(), c.monitor.clone(), secondcap::mbps(c), c.capture_cursor, c.buffer_seconds(), c.buffer_in.clone())
}

/// can the setting be there at all on this PC?
pub fn possible() -> bool {
    secondcap::possible()
}

/// Is there room on the drive `dir` is on? Asked every 30 s: on Linux that starts a program each time
struct Room(Option<(Instant, bool)>);
impl Room {
    fn is_there(&mut self, dir: &Path) -> bool {
        match self.0 {
            Some((at, r)) if at.elapsed() < Duration::from_secs(30) => r,
            _ => self.0.insert((Instant::now(), free_space(dir).is_none_or(|f| f > ROOM))).1,
        }
    }
}

/// its program ends, and closes its last piece
fn end(shot: &mut Option<Shot>) {
    drop(shot.take());
    WRITES.store(false, Ordering::Relaxed);
}

/// Runs until the setting is off
fn manage(rec: &'static Recorder) {
    let mut dir = pieces_dir(&rec.buf_dir());
    let mut shot: Option<Shot> = None;
    let mut now = picked(&rec.settings());
    // how often it broke off, and when the next try is due (None = never)
    let (mut fails, mut due) = (0usize, Some(Instant::now()));
    let mut seen = Instant::now(); // the recorder recorded
    let mut lines: Vec<String> = vec![];
    let mut why = String::new();
    let (mut room, mut looked) = (Room(None), Instant::now());
    let (mut wait, mut zero) = (WAIT, None);
    loop {
        let cfg = rec.settings();
        if off(&cfg) {
            break;
        }
        let z = *lock(&ZERO);
        if z != zero && z.is_none_or(|z| secs(SystemTime::now()) - z > 20.0) {
            zero = z;
            if let Some(w) = z.and_then(|z| measured(&rec.buf_dir(), z)) {
                wait = w;
                lines.push(format!("the recorder's pieces come {:.0} ms after their moment", w * 1000.0)); // English for everybody
            }
        }
        // a Record can have a frame rate of its own
        let fps = if REC_MODE.load(Ordering::Relaxed) { cfg.for_recording().fps } else { cfg.fps };
        LATE.store((secondcap::late(fps, wait) * 1e6) as i64, Ordering::Relaxed);
        // the recorder's buffer went to another drive
        let at = pieces_dir(&rec.buf_dir());
        if at != dir {
            end(&mut shot);
            HAS.store(false, Ordering::Relaxed);
            send(Job::Wipe(std::mem::replace(&mut dir, at)));
            (fails, due) = (0, Some(Instant::now()));
        }
        if picked(&cfg) != now {
            (now, fails, due) = (picked(&cfg), 0, Some(Instant::now()));
            end(&mut shot);
        }
        let pause = rec.pause_reason();
        if pause.is_empty() && rec.is_recording() {
            seen = Instant::now();
        }
        // the recorder is away for a moment at every restart
        let wanted = pause.is_empty() && seen.elapsed() < Duration::from_secs(6);
        if let Some(s) = &mut shot {
            lines.extend(s.said());
            let hangs = s.began.elapsed() > SILENT && membuf::newest(&dir).is_none_or(|t| t.elapsed().is_ok_and(|e| e > SILENT));
            let full = !membuf::in_memory(&dir) && !room.is_there(&dir);
            // on Windows its program goes on with the last picture when the monitor is unplugged
            let gone = looked.elapsed() > Duration::from_secs(10) && {
                looked = Instant::now();
                secondcap::gone(&cfg.second_monitor, &cfg.monitor)
            };
            if !wanted {
                end(&mut shot);
                membuf::stopped(&dir);
                lines.push("stopped with the recorder".into()); // English for everybody
            } else if gone {
                end(&mut shot);
                membuf::stopped(&dir);
                lines.push("that monitor is gone, or is the recorded one now".into()); // English for everybody
                due = Some(Instant::now() + Duration::from_secs(60));
            } else if full {
                end(&mut shot);
                lines.push("the drive is nearly full - off until there is room".into()); // English for everybody
                due = Some(Instant::now() + Duration::from_secs(60));
            } else if hangs || !s.runs() {
                let long = s.began.elapsed();
                s.end();
                lines.extend(s.said());
                end(&mut shot);
                membuf::stopped(&dir);
                fails = if long > Duration::from_secs(60) { 1 } else { fails + 1 };
                lines.push(format!("{} after {} s", if hangs { "no picture any more" } else { "ended" }, long.as_secs())); // English for everybody
                due = WAITS.get(fails - 1).filter(|_| fails < TRIES).map(|w| Instant::now() + Duration::from_secs(*w));
                if due.is_none() {
                    lines.push("left alone until Echo starts again".into()); // English for everybody
                    tell();
                }
            }
        }
        // somebody wanted nothing of it kept
        if pause == "privacy" && HAS.swap(false, Ordering::Relaxed) {
            send(Job::Wipe(dir.clone()));
        }
        // the recorder reads its own ffmpeg's errors out of the log while it starts: nothing of mine in between
        if !rec.busy() {
            for l in lines.drain(..) {
                log_line(&format!("second monitor: {l}"));
            }
            if wanted && shot.is_none() && rec.is_recording() && due.is_some_and(|d| Instant::now() >= d) {
                match begin(&cfg, &dir) {
                    Ok(s) => shot = s,
                    // looked at again every minute: a drive can get room again. Said once
                    Err(e) if e != why => {
                        lines.push(format!("can't start: {e}")); // English for everybody
                        why = e;
                        tell();
                    }
                    Err(_) => {}
                }
                due = Some(Instant::now() + Duration::from_secs(if shot.is_some() { 0 } else { 60 }));
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    end(&mut shot);
    HAS.store(false, Ordering::Relaxed);
    // after the clips that still read from it
    if !send(Job::Wipe(dir.clone())) {
        membuf::close(&dir);
        let _ = fs::remove_dir_all(&dir);
    }
    log_line("second monitor: off");
}

fn tell() {
    *lock(&GAVE_UP) = Some("The second monitor can't be recorded right now. Your clips are saved without it.".into());
}

/// Starts it with an empty buffer. None = that monitor isn't there, or is the one Echo records already
fn begin(cfg: &Settings, dir: &Path) -> Result<Option<Shot>, String> {
    let all = secondcap::screens();
    let Some(s) = secondcap::pick(&cfg.second_monitor, &cfg.monitor, &all) else { return Ok(None) };
    let _one = lock(&BUFFER);
    HAS.store(false, Ordering::Relaxed);
    membuf::close(dir);
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).map_err(err)?;
    let need = crate::diskcheck::buffer_need(cfg.buffer_seconds(), secondcap::mbps(cfg), 0, "h264");
    // (`open` counts the pieces of the buffer it takes over, and this one takes over none)
    if cfg.buffer_in == "memory" && membuf::room_for(need) {
        membuf::open(dir, cfg.buffer_seconds(), need);
    }
    if !membuf::in_memory(dir) && free_space(dir).is_some_and(|f| f < need + ROOM) {
        return Err("not enough room on the drive".into()); // English for everybody
    }
    log_line(&format!("second monitor: {} ({}x{}), 30 fps, {} Mbps", s.name, s.w, s.h, secondcap::mbps(cfg)));
    let shot = secondcap::start(s, cfg, dir)?;
    HAS.store(true, Ordering::Relaxed);
    WRITES.store(true, Ordering::Relaxed);
    Ok(Some(shot))
}

// ---- the line of jobs ----

enum Job {
    /// (the clip, when its pieces were recorded)
    Clip(PathBuf, Clock, save::Saving),
    /// (the folder, its thread, the first file and its times)
    Record(PathBuf, Side, Option<(PathBuf, Clock)>, save::Saving),
    Wipe(PathBuf),
}

/// false = there is nobody to do it
fn send(j: Job) -> bool {
    let Some(rec) = REC.get().copied() else { return false };
    let mut jobs = lock(&JOBS);
    if jobs.is_none() {
        let (tx, rx) = mpsc::channel::<Job>();
        if std::thread::Builder::new().name("second-file".into()).spawn(move || rx.iter().for_each(|j| work(rec, j))).is_err() {
            return false;
        }
        *jobs = Some(tx);
    }
    jobs.as_ref().is_some_and(|t| t.send(j).is_ok())
}

fn work(rec: &'static Recorder, j: Job) {
    match j {
        Job::Clip(clip, clock, _quit_waits) => {
            let home = rec.clips_dir().join(liverec::HOME).join(format!("{CLIP}{}.second", now_ms()));
            let _mine = Mine::new(&home);
            let r = clip_pieces(&pieces_dir(&rec.buf_dir()), &clock, &home, &clip);
            match r {
                Ok(true) => finish_home(rec, &home),
                Ok(false) => {}
                Err(e) => {
                    log_line(&format!("second monitor: no second file for {}: {e}", clip.display()));
                    let _ = fs::remove_dir_all(&home);
                }
            }
        }
        Job::Record(home, mut side, first, _quit_waits) => {
            side.end();
            if let Some((file, clock)) = &first {
                if home.is_dir() {
                    note_first(&home, file, clock);
                }
            }
            if home.is_dir() {
                finish_home(rec, &home);
            }
            lock(&BUSY).retain(|b| *b != home);
        }
        Job::Wipe(dir) => {
            let _one = lock(&BUFFER);
            if !HAS.load(Ordering::Relaxed) {
                membuf::close(&dir);
                let _ = fs::remove_dir_all(&dir);
            }
        }
    }
}

/// a folder that nobody else may take as long as this is there
struct Mine(PathBuf);
impl Mine {
    fn new(p: &Path) -> Mine {
        lock(&BUSY).push(p.into());
        Mine(p.into())
    }
}
impl Drop for Mine {
    fn drop(&mut self) {
        lock(&BUSY).retain(|b| *b != self.0);
    }
}

// ---- a clip ----

/// A clip was saved from these pieces (when each was finished, and where it is). Called while they are still there
pub(super) fn clip_saved(clip: &str, pieces: &[(SystemTime, PathBuf)]) {
    if !HAS.load(Ordering::Relaxed) || pieces.is_empty() {
        return;
    }
    let listed = pieces[0].1.parent().map(save::listed_lengths).unwrap_or_default();
    let clock = Clock::row_of(&pieces.iter().map(|(t, p)| (secs(*t), secondfile::long(p, &listed).unwrap_or(SEG as f64))).collect::<Vec<_>>());
    send(Job::Clip(clip.into(), clock, save::Saving::new()));
}

/// Collects the second monitor's pieces of that time in `home`. False = there are none
fn clip_pieces(dir: &Path, clock: &Clock, home: &Path, clip: &Path) -> Result<bool, String> {
    let Some((from, to)) = clock.span() else { return Ok(false) };
    let began = Instant::now();
    // the piece that covers the clip's end is finished within its two seconds
    let mut segs = loop {
        let mut s = listed(dir);
        if WRITES.load(Ordering::Relaxed) {
            s.pop(); // being written
        }
        if s.last().is_some_and(|l| secs(l.0) >= to - 0.05) || began.elapsed() > Duration::from_millis(SEG as u64 * 1000 + 1500) {
            break s;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    segs.retain(|(t, _)| (from..to + 2.0 * SEG as f64).contains(&secs(*t)));
    let (segs, _files) = membuf::files(dir, segs)?;
    let none = Default::default();
    let mut side = Second::new(home);
    for (t, p) in &segs {
        let end = secs(*t);
        let Some(long) = secondfile::long(p, &none) else { continue };
        if end - long < from - 0.05 || end - long > to {
            continue;
        }
        if side.pieces() == 0 {
            fs::create_dir_all(home).map_err(err)?;
            note_first(home, clip, clock);
        }
        side.add(p, end)?;
    }
    Ok(side.pieces() > 0)
}

// ---- a Record ----

/// The second monitor's part of a Record while it runs
struct Side {
    /// the Record's folder
    dir: PathBuf,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Side {
    fn end(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

/// a Record in `dir` began (`on`), or is over
pub(super) fn record(dir: &Path, on: bool) {
    if !on {
        // one that was saved is out of the list already; this one's saving failed and waits for the next start, and so does its second part
        for s in lock(&RECORDS).iter().filter(|s| s.dir == dir) {
            s.stop.store(true, Ordering::Relaxed);
        }
        lock(&RECORDS).retain(|s| s.dir != dir);
        return;
    }
    let Some(rec) = REC.get().copied() else { return };
    // the old way leaves no times of its file behind
    if !RUNS.load(Ordering::Relaxed) || !dir.parent().is_some_and(|p| p.ends_with(liverec::HOME)) {
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    let (d, s, buf) = (dir.to_path_buf(), stop.clone(), rec.buf.clone());
    if let Ok(w) = std::thread::Builder::new().name("second-record".into()).spawn(move || follow(&d, &|| pieces_dir(&buf.dir()), &s, &LATE)) {
        lock(&RECORDS).push(Side { dir: dir.into(), stop, worker: Some(w) });
    }
}

/// Takes the second monitor's pieces out of its buffer while the Record in `dir` runs. Which ones it has goes by their own times: `late` is
/// measured anew in between, and a piece whose moved time went up a little was taken twice
fn follow(dir: &Path, buf: &dyn Fn() -> PathBuf, stop: &AtomicBool, late: &std::sync::atomic::AtomicI64) {
    let mut side = Second::new(&secondfile::home(dir));
    let none = Default::default();
    let (mut from, mut has) = (None, None);
    let (mut said, mut last_look, mut tries, mut room) = (false, false, 0, Room(None));
    while !last_look {
        if stop.load(Ordering::Relaxed) {
            // the piece that is being written belongs to it
            std::thread::sleep(Duration::from_millis(SEG as u64 * 1000 + 500));
            last_look = true;
        }
        // the first moment that is in the game's file
        from = from.or_else(|| secondfile::began(dir));
        let Some(from) = from else {
            std::thread::sleep(Duration::from_millis(700));
            continue;
        };
        // the Record's own list: it goes on when the PC's clock is set back
        let has = has.get_or_insert_with(|| recswitch::Taken::since(SystemTime::UNIX_EPOCH + Duration::from_secs_f64(from)));
        let buf = &buf();
        let mut segs = membuf::list(buf).unwrap_or_default();
        has.newer(&mut segs);
        if WRITES.load(Ordering::Relaxed) {
            segs.pop();
        }
        let room = room.is_there(dir);
        if !room && !std::mem::replace(&mut said, true) {
            log_line("second monitor: the drive is nearly full - left out of this recording from here on");
        }
        let got = if room && !segs.is_empty() { membuf::files(buf, segs).ok() } else { None };
        if let Some((segs, _files)) = &got {
            for (t, p) in segs {
                let end = secs(earlier(*t, late.load(Ordering::Relaxed)));
                // one without a length has nothing in it, and only the first ones can be from before the Record
                if secondfile::long(p, &none).is_some_and(|l| side.pieces() > 0 || end - l >= from - 0.05) {
                    if let Err(e) = side.add(p, end) {
                        if !std::mem::replace(&mut said, true) {
                            log_line(&format!("second monitor: a piece of the recording can't be taken: {e}"));
                        }
                        // a drive or a virus scanner that needs a moment: twice more, then it goes on without this piece
                        tries += 1;
                        if tries < 3 && !last_look {
                            break;
                        }
                    }
                }
                has.add(*t);
                tries = 0;
            }
        }
        drop(got);
        if !last_look {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
}

/// The Record in `dir` is in its file now (`file`): the second one is next. Called while the folder is still there
pub(super) fn record_ready(dir: &Path, file: &Path) {
    let home = secondfile::home(dir);
    let side = {
        let mut all = lock(&RECORDS);
        all.iter().position(|s| s.dir == dir).map(|i| all.remove(i))
    };
    if side.is_none() && !home.is_dir() {
        return;
    }
    // a Record in several files (its picture changed its size): this is only the last one, so the second one stays whole, without sound
    let first = (!dir.with_extension("1").is_dir()).then(|| (file.to_path_buf(), secondfile::clock_of(dir)));
    if let (Some((f, c)), true) = (&first, home.is_dir()) {
        note_first(&home, f, c);
    }
    // None = after a crash: `recover_records` comes to it next (`left_over`), when the first one has its bookmarks and its folder is gone
    if let Some(mut side) = side {
        lock(&BUSY).push(home.clone());
        // ends it now, the job waits for it
        side.stop.store(true, Ordering::Relaxed);
        if REC.get().is_some() {
            send(Job::Record(home, side, first, save::Saving::new()));
        } else {
            side.end();
        }
    }
}

/// `recover_records` found this folder. True = it's one of mine, and done with
pub(super) fn left_over(rec: &Recorder, dir: &Path) -> bool {
    let Some(first) = secondfile::first_of(dir) else { return false };
    // somebody works on it, or its Record comes before it
    if !dir.is_dir() || first.is_dir() || lock(&BUSY).iter().any(|b| b == dir) {
        return true;
    }
    if liverec::ready(dir) {
        ensure_ffmpeg();
        finish_home(rec, dir);
    }
    true
}

// ---- the end ----

/// the first file and its times, for the file made from this folder
const GAME: &str = "game.txt";

fn note_first(home: &Path, file: &Path, clock: &Clock) {
    if let Err(e) = fs::write(home.join(GAME), format!("{}\n{}", file.display(), clock.text())) {
        log_line(&format!("second monitor: {e}"));
    }
}

fn read_first(home: &Path) -> Option<(PathBuf, Clock)> {
    let t = fs::read_to_string(home.join(GAME)).ok()?;
    let (file, rows) = t.split_once('\n')?;
    Some((file.into(), Clock::read(rows)?))
}

/// Makes the second file out of its folder, next to the first one. What can't be done now stays for the next start, only a clip's folder goes:
/// it was a copy, and the first clip is there
fn finish_home(rec: &Recorder, home: &Path) {
    let clip = home.file_name().is_some_and(|n| n.to_string_lossy().starts_with(CLIP));
    let first = read_first(home).filter(|f| f.0.is_file());
    if clip && first.is_none() {
        let _ = fs::remove_dir_all(home);
        return;
    }
    let make = || -> Result<PathBuf, String> {
        let r = secondfile::finish(home, first.as_ref().map(|(file, clock)| First { file, clock, all: clip }).as_ref());
        match r {
            // rather without sound than not at all
            Err(e) if !clip && first.is_some() => {
                log_line(&format!("second monitor: no sound for it: {e}"));
                secondfile::finish(home, None)?;
            }
            r => r?,
        }
        let near = match &first {
            Some(f) => f.0.clone(),
            None => {
                let at = fs::read_to_string(home.join(recfeed::INFO)).ok().and_then(|t| t.trim().parse().ok()).and_then(|t| chrono::DateTime::from_timestamp(t, 0));
                rec.record_path(None, at.map_or_else(chrono::Local::now, |t| t.with_timezone(&chrono::Local)))?
            }
        };
        let out = save::free_name(secondfile::beside(&near));
        let tmp = out.with_extension("saving.tmp");
        liverec::away(&tmp)?;
        liverec::bring(home, &tmp, &out).inspect_err(|_| { let _ = fs::remove_file(&tmp); })?;
        Ok(out)
    };
    let began = Instant::now();
    match make() {
        Ok(out) => {
            liverec::gone(home);
            // Older than the game's file: the storage limit never takes the newest clip, and Home shows that one
            if let Some(t) = first.as_ref().and_then(|f| modified(&f.0)) {
                let _ = fs::File::options().write(true).open(&out).and_then(|f| f.set_modified(t - Duration::from_secs(1)));
            }
            let out = out.to_string_lossy().to_string();
            log_line(&format!("second monitor: -> {out} in {:.1}s{}", began.elapsed().as_secs_f32(), if first.is_none() { ", without sound" } else { "" }));
            let _ = rec.thumb(&out);
            rec.enforce_storage(&rec.settings());
        }
        Err(e) => {
            log_line(&format!("second monitor: the second file couldn't be made: {e}"));
            if clip || e == "nothing was recorded" {
                let _ = fs::remove_dir_all(home);
            }
        }
    }
}

#[cfg(test)]
#[path = "second_tests.rs"]
mod tests;
