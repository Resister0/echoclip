//! The recorder's log (clipper_ffmpeg.log): where it lies, and the two ways into it. `log_line` writes at once. `log_later` is for the
//! threads that capture the picture and the sound while they run: the line waits in memory and a thread of its own writes it.
//!
//! Those threads wrote their lines straight to the file. When the drive stopped for a while they stood still with it, and the 5 to 15
//! seconds of picture and sound that would have waited in memory for ffmpeg were never captured (a PC with an RTX 5060, 23 Dec 2026: the
//! sound was 14.6 s behind right after one of its own log lines). Every PC gets the same lines as before, each with the time of day.
//!
//! Lines of a start, and what a failure says, stay with `log_line`: `enc_fail_reason` and `health` read the file right after them.

use super::*;
use std::sync::{Condvar, TryLockError};

/// ffmpeg error lines that health() treats as "the recorder's encoder stopped" - but written by Echo (an
/// export's / shrink's ffmpeg output), not by the recorder's own ffmpeg. health() subtracts these.
pub(super) const REC_FAIL_MARKS: [&str; 3] = ["Terminating thread with return code", "Error submitting audio frame", "Error submitting video frame"];
/// Counted when a line is written, not when it's queued: health() would subtract one that isn't in the file yet and miss it later
pub(super) static LOGGED_MARKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn log_path() -> PathBuf {
    log_dir().join("clipper_ffmpeg.log")
}

/// The folder of Echo's two logs, this one and the window's (echo-native.log): the temp folder, in the Flatpak Echo's own cache folder.
/// The sandbox starts with an empty /tmp every time, so the log of the run before, the one with the problem in it, was always gone.
pub fn log_dir() -> PathBuf {
    #[cfg(target_os = "linux")]
    if crate::linuxutil::in_flatpak() {
        static OWN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        return OWN.get_or_init(|| {
            let d = flatpak_dir(&crate::diskcheck::buffer_dir(), std::env::temp_dir());
            if fs::create_dir_all(&d).is_ok() { d } else { std::env::temp_dir() }
        }).clone();
    }
    std::env::temp_dir()
}

/// next to the buffer's own folder, which every start empties
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn flatpak_dir(buffer: &Path, temp: PathBuf) -> PathBuf {
    buffer.parent().map_or(temp, Path::to_path_buf)
}

/// "17:08:31"
pub fn clock() -> String {
    time_of(SystemTime::now())
}
fn time_of(t: SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(t).format("%H:%M:%S").to_string()
}

pub fn log_line(msg: &str) {
    count_marks(msg);
    append(&log_path(), &format!("{msg}\n"));
}

/// For the running capture and sound threads: never waits for the drive
pub fn log_later(msg: &str) {
    LATER.add(msg, write_waiting);
}

/// Waits until every line of `log_later` is in the file, a second at most: before the log is read, when recording stops, in a crash
pub fn log_flush() {
    LATER.written(Duration::from_secs(1));
}

fn count_marks(text: &str) {
    let marks: u64 = REC_FAIL_MARKS.iter().map(|m| text.matches(m).count() as u64).sum();
    if marks > 0 { LOGGED_MARKS.fetch_add(marks, Ordering::Relaxed); }
}

/// This is the Echo that records the second monitor (secondcap.rs): the log is the first one's, so the lines go there through its output
pub(super) static SAY: AtomicBool = AtomicBool::new(false);

/// Whole lines in one write: with the line's end in a second one, two threads' lines came out as one line and an empty one
fn append(path: &Path, text: &str) {
    if SAY.load(Ordering::Relaxed) {
        let mut o = std::io::stdout().lock();
        let _ = o.write_all(text.as_bytes()).and_then(|_| o.flush());
        return;
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(text.as_bytes());
    }
}

/// lines that may wait; more are left out and counted
const MOST: usize = 400;

struct Line {
    when: SystemTime,
    since: Instant,
    text: String,
}

struct Queue {
    lines: VecDeque<Line>,
    left_out: u32,
    writing: bool,
    /// its thread runs
    runs: bool,
}

/// gets what waits, oldest first, and how many lines had no room
type Out = fn(&[Line], u32);

struct Later {
    q: Mutex<Queue>,
    more: Condvar,
}

static LATER: Later = Later::new();

impl Later {
    const fn new() -> Later {
        Later { q: Mutex::new(Queue { lines: VecDeque::new(), left_out: 0, writing: false, runs: false }), more: Condvar::new() }
    }

    fn add(&'static self, text: &str, out: Out) {
        let mut q = self.q.lock().unwrap_or_else(|e| e.into_inner());
        if q.lines.len() >= MOST {
            q.left_out += 1;
            return;
        }
        q.lines.push_back(Line { when: SystemTime::now(), since: Instant::now(), text: text.into() });
        if !q.runs {
            // no thread to spare right now: the next line asks again
            q.runs = std::thread::Builder::new().name("echo-log".into()).spawn(move || self.work(out)).is_ok();
        }
        drop(q);
        self.more.notify_one();
    }

    fn work(&self, out: Out) {
        let mut q = self.q.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            while q.lines.is_empty() {
                q = self.more.wait(q).unwrap_or_else(|e| e.into_inner());
            }
            let lines: Vec<Line> = q.lines.drain(..).collect();
            let left_out = std::mem::take(&mut q.left_out);
            q.writing = true;
            drop(q);
            out(&lines, left_out);
            q = self.q.lock().unwrap_or_else(|e| e.into_inner());
            q.writing = false;
        }
    }

    /// true = nothing waits any more. Only looks (a crash can come here while its own thread holds the queue)
    fn written(&self, limit: Duration) -> bool {
        let began = Instant::now();
        loop {
            let done = match self.q.try_lock() {
                Ok(q) => q.lines.is_empty() && !q.writing,
                Err(TryLockError::Poisoned(e)) => { let q = e.into_inner(); q.lines.is_empty() && !q.writing }
                Err(TryLockError::WouldBlock) => false,
            };
            if done || began.elapsed() >= limit {
                return done;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn write_waiting(lines: &[Line], left_out: u32) {
    if SAY.load(Ordering::Relaxed) {
        return lines.iter().for_each(|l| append(Path::new(""), &format!("{}\n", l.text)));
    }
    // opened first: a drive that stands still holds that up already, and only then is it known how late the lines are
    let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(log_path()) else { return };
    let mut text: String = lines.iter().map(|l| late(&l.text, &time_of(l.when), l.since.elapsed())).collect();
    if left_out > 0 {
        text += &format!("log: {left_out} lines left out, the log couldn't be written for a while\n"); // English for everybody
    }
    count_marks(&text);
    let _ = f.write_all(text.as_bytes());
}

/// The line with its time. One that waited says so: it stands after lines that were written later
fn late(text: &str, at: &str, waited: Duration) -> String {
    match waited.as_secs() {
        0 | 1 => format!("{text} [{at}]\n"),
        s => format!("{text} [{at}, written {s} s late]\n"), // English for everybody
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drive_that_stands_still_holds_nobody_up() {
        static GO: AtomicBool = AtomicBool::new(false);
        static GOT: Mutex<(Vec<String>, u32)> = Mutex::new((Vec::new(), 0));
        fn stalled(lines: &[Line], left_out: u32) {
            while !GO.load(Ordering::Relaxed) { std::thread::sleep(Duration::from_millis(1)); }
            let mut g = GOT.lock().unwrap();
            g.0.extend(lines.iter().map(|l| l.text.clone()));
            g.1 += left_out;
        }
        let log: &'static Later = Box::leak(Box::new(Later::new()));
        log.add("0", stalled);
        while !log.q.lock().unwrap().writing { std::thread::sleep(Duration::from_millis(1)); }
        let t = Instant::now();
        for i in 1..=MOST + 7 {
            log.add(&i.to_string(), stalled);
        }
        assert!(t.elapsed() < Duration::from_millis(500), "the caller waited {:?}", t.elapsed());
        let t = Instant::now();
        assert!(!log.written(Duration::from_millis(50)));
        assert!(t.elapsed() < Duration::from_millis(500), "a sent log waits a moment, not for the drive");
        GO.store(true, Ordering::Relaxed);
        assert!(log.written(Duration::from_secs(10)));
        let g = GOT.lock().unwrap();
        assert_eq!(g.0, (0..=MOST).map(|i| i.to_string()).collect::<Vec<_>>(), "in their order");
        assert_eq!(g.1, 7, "the ones without room are counted");
    }

    #[test]
    fn a_line_that_waited_says_so() {
        assert_eq!(late("gpu: x", "17:08:31", Duration::from_millis(1900)), "gpu: x [17:08:31]\n");
        assert_eq!(late("gpu: x", "17:08:31", Duration::from_millis(14_600)), "gpu: x [17:08:31, written 14 s late]\n");
        assert_eq!(clock().len(), 8);
    }

    #[test]
    fn two_threads_lines_stay_apart() {
        let f = std::env::temp_dir().join(format!("echo-logline-{}.log", std::process::id()));
        let _ = fs::remove_file(&f);
        std::thread::scope(|s| {
            for t in 0..4 {
                let f = &f;
                s.spawn(move || for i in 0..200 { append(f, &format!("line {t} {i} end\n")); });
            }
        });
        let text = fs::read_to_string(&f).unwrap();
        let _ = fs::remove_file(&f);
        assert_eq!(text.lines().count(), 800);
        assert!(text.lines().all(|l| l.starts_with("line ") && l.ends_with(" end") && l.matches("line").count() == 1));
    }

    #[test]
    fn the_flatpaks_log_outlives_the_sandbox() {
        let cache = Path::new("/home/someone/.var/app/link.echoclip.Echo/cache/EchoClip");
        assert_eq!(flatpak_dir(&cache.join("buffer"), "/tmp".into()), cache);
        assert_eq!(flatpak_dir(Path::new("/"), "/tmp".into()), Path::new("/tmp"));
    }
}
