//! Why did ffmpeg stop reading? On many Windows PCs it stands still for 1-20 s now and then while the capture goes on,
//! and the log only said that it did (22 Dec 2026: 31 kinds of PC in a day). ffmpeg does little besides writing the
//! buffer, so the drive is the first suspect: while ffmpeg stands still I write a small file to the same drive and time
//! it, and time next to it whether this PC still wakes a thread when it should. The log line says which one it was.
//! Three stops in an hour that were the drive's = Echo suggests the buffer in memory, once (diskwatch.rs).
//!
//! Who else meets it (STANDARDS K7): a PC that slept or has no processor time left wakes the timing thread late too, so
//! that isn't called the drive; a virus scan that only holds ffmpeg lets my file through; a slow hard disk needs 0.1-0.3 s
//! for the file, not 0.7. Nothing is switched by itself here; drivewait.rs lets the recorder wait for the drive on the same proof. Server
//! switch `off:drive_check`.

use super::{log_line, now_ms, AUDIO_WROTE_AT};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub static OFF: AtomicBool = AtomicBool::new(false);

/// ffmpeg hasn't taken sound for this long = it stands still (a piece of sound comes every 10-20 ms). Short on purpose:
/// Windows takes ffmpeg's writes into memory first, so while a game froze for 7.7 s ffmpeg waited only 1.1 s of it (23 Dec 2026)
const STILL_MS: u64 = 600;
const LOOK: Duration = Duration::from_millis(250);
/// ffmpeg stands on for this long after the file went through = it wasn't the drive
const ON_MS: u64 = 1000;
/// the test file took this long = the drive was busy or gone. A sound drive, also an old one, is done in 0.3 s
const DRIVE_MS: u64 = 700;
/// one test at most in this time: a drive in trouble gets no extra work from me
const REST: Duration = Duration::from_secs(30);
/// but a stop this long is looked at again: whether the recorder may wait for it hangs on it (drivewait.rs)
const LONG_MS: u64 = 5000;
const HOUR_MS: u64 = 3_600_000;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cause {
    /// the test file waited as well, the PC itself went on
    Drive,
    /// a thread that only sleeps came back late too: asleep, or no processor time left
    Pc,
    /// the drive took the test file at once and ffmpeg still stood
    Ffmpeg,
    /// it was over before the test could say anything
    Unclear,
}

/// the test file waits (or waited) `test` ms, and the PC itself went on
pub(super) fn drive_waits(test: u64, late: u64) -> bool {
    judge(test, late, 0) == Cause::Drive
}

/// `test` = the file's time, `late` = the worst wait of the sleeping thread meanwhile, `after` = how long ffmpeg stood on
/// once the file was through (all ms)
fn judge(test: u64, late: u64, after: u64) -> Cause {
    if late >= 500 && late * 2 >= test {
        Cause::Pc
    } else if test >= DRIVE_MS {
        Cause::Drive
    } else if test < 300 && after >= ON_MS {
        Cause::Ffmpeg
    } else {
        Cause::Unclear
    }
}

/// the stops that were the drive's
#[derive(Default)]
struct Stops {
    /// when (unix ms), the last hour's
    at: Vec<u64>,
    hinted: bool,
    /// since the last report: how many, and the longest (ms)
    count: u64,
    worst: u64,
}

static STOPS: Mutex<Stops> = Mutex::new(Stops { at: Vec::new(), hinted: false, count: 0, worst: 0 });

impl Stops {
    fn add(&mut self, now: u64, ms: u64) {
        self.at.retain(|t| now.saturating_sub(*t) < HOUR_MS);
        self.at.push(now);
        self.count += 1;
        self.worst = self.worst.max(ms);
    }

    fn hint(&mut self, now: u64) -> bool {
        let often = self.at.iter().filter(|t| now.saturating_sub(**t) < HOUR_MS).count() >= 3;
        often && !std::mem::replace(&mut self.hinted, true)
    }

    fn report(&mut self) -> String {
        let (n, worst) = (std::mem::take(&mut self.count), std::mem::take(&mut self.worst));
        if n == 0 { String::new() } else { format!("drive stood still {n}x, worst {worst} ms") } // English for everybody
    }
}

/// The drive stopped three times within the hour. True once until Echo restarts.
pub fn hint_due() -> bool {
    STOPS.lock().is_ok_and(|mut s| s.hint(now_ms()))
}

/// For the anonymous numbers, next to the worst stutter: "drive stood still 5x, worst 8400 ms" since the last call, or ""
pub fn take_report() -> String {
    STOPS.lock().map(|mut s| s.report()).unwrap_or_default()
}

/// how long `write` took, and how late a thread that only sleeps woke up at worst in that time (ms). That thread calls `look` with both
/// numbers so far each time it wakes up
fn timed(write: impl FnOnce() -> std::io::Result<()>, look: impl Fn(u64, u64) + Send + 'static) -> Option<(u64, u64)> {
    let done = Arc::new(AtomicBool::new(false));
    let d = done.clone();
    let sleeper = std::thread::spawn(move || {
        let (began, nap, mut late) = (Instant::now(), Duration::from_millis(50), Duration::ZERO);
        while !d.load(Ordering::Relaxed) {
            let t = Instant::now();
            std::thread::sleep(nap);
            late = late.max(t.elapsed().saturating_sub(nap));
            if !d.load(Ordering::Relaxed) {
                look(began.elapsed().as_millis() as u64, late.as_millis() as u64);
            }
        }
        late.as_millis() as u64
    });
    let t = Instant::now();
    let ok = write().is_ok();
    let ms = t.elapsed().as_millis() as u64;
    done.store(true, Ordering::Relaxed);
    let late = sleeper.join().ok()?;
    ok.then_some((ms, late))
}

/// 64 KB all the way onto the drive, and gone again
fn test_file(dir: &Path) -> std::io::Result<()> {
    let p = dir.join("drive-check.tmp");
    let r = std::fs::File::create(&p).and_then(|mut f| f.write_all(&[7u8; 65536]).and_then(|_| f.sync_all()));
    let _ = std::fs::remove_file(&p);
    r
}

/// Runs next to one recorder whose buffer is on the drive, until `stop`. On a PC with no thread to spare it's left out: a crash here would
/// end the watch loop, which starts the recorder.
pub(super) fn watch(stop: Arc<AtomicBool>, dir: PathBuf) {
    let _ = std::thread::Builder::new().spawn(move || {
        let mut last: Option<Instant> = None;
        let still = || {
            let wrote = AUDIO_WROTE_AT.load(Ordering::Relaxed);
            if wrote == 0 { 0 } else { now_ms().saturating_sub(wrote) }
        };
        while !stop.load(Ordering::Relaxed) {
            std::thread::sleep(LOOK);
            let before = still();
            if before < STILL_MS || OFF.load(Ordering::Relaxed) || last.is_some_and(|t| t.elapsed() < REST && before < LONG_MS) {
                continue;
            }
            last = Some(Instant::now());
            let Some((test, late)) = timed(|| test_file(&dir), super::drivewait::look) else { continue };
            let t = Instant::now();
            while !stop.load(Ordering::Relaxed) && still() >= STILL_MS && t.elapsed() < REST {
                std::thread::sleep(Duration::from_millis(100));
            }
            let after = t.elapsed().as_millis() as u64;
            said(judge(test, late, after), before + test + after, test, late);
        }
    });
}

fn said(why: Cause, ms: u64, test: u64, late: u64) {
    let (key, what) = match why {
        Cause::Drive => ("drive-stop", format!("the buffer's drive stood still, a 64 KB test file took {test} ms (the PC itself went on)")), // English for everybody
        Cause::Pc => ("pc-stop", format!("the whole PC stood still or slept, a thread woke up {late} ms late")), // English for everybody
        Cause::Ffmpeg => ("ffmpeg-stop", format!("not the drive, it took a test file in {test} ms")), // English for everybody
        Cause::Unclear => ("short-stop", format!("over before the test could say why (test file {test} ms, thread {late} ms late)")), // English for everybody
    };
    crate::hiccups::note(key, ms, 1, log_line, || format!("buffer: ffmpeg stood still for {ms} ms - {what}"));
    if why == Cause::Drive {
        if let Ok(mut s) = STOPS.lock() {
            s.add(now_ms(), ms);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_drive_that_waits_alone_is_called_the_drive() {
        assert_eq!(judge(7900, 12, 40), Cause::Drive);
        assert_eq!(judge(700, 0, 0), Cause::Drive);
        assert_eq!(judge(8000, 7900, 0), Cause::Pc, "asleep, or no processor time: everything waited");
        assert_eq!(judge(20, 3000, 0), Cause::Pc);
        assert_eq!(judge(15, 2, 6000), Cause::Ffmpeg, "a scan that holds only ffmpeg");
        assert_eq!(judge(280, 5, 100), Cause::Unclear, "a hard disk's normal time");
        assert_eq!(judge(500, 5, 3000), Cause::Unclear, "slow, but no proof");
        // a stop of 1.1 s is seen while it lasts, with time left for the test file
        assert!(STILL_MS + LOOK.as_millis() as u64 <= 850);
    }

    #[test]
    fn a_write_that_waits_is_timed_and_the_pc_is_not_blamed() {
        let seen = Arc::new(Mutex::new(vec![]));
        let s = seen.clone();
        let (ms, late) = timed(|| { std::thread::sleep(Duration::from_millis(900)); Ok(()) }, move |t, l| s.lock().unwrap().push((t, l))).unwrap();
        assert!(ms >= 900 && late < ms / 2, "{ms} ms, {late} ms late");
        let seen = seen.lock().unwrap();
        assert!(!drive_waits(seen[0].0, seen[0].1), "a moment is nothing");
        assert!(seen.iter().any(|(t, l)| drive_waits(*t, *l)), "it's known while the file still waits: {seen:?}");
        assert!(timed(|| Err(std::io::Error::other("no room")), |_, _| {}).is_none(), "a full drive isn't a slow one");
    }

    #[test]
    fn the_test_file_leaves_nothing_behind() {
        let d = std::env::temp_dir().join(format!("echo-drivestop-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        test_file(&d).unwrap();
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        std::fs::remove_dir(&d).unwrap();
        assert!(test_file(&d).is_err());
    }

    #[test]
    fn three_stops_within_an_hour_bring_one_hint() {
        let (mut s, t) = (Stops::default(), 1_766_000_000_000u64);
        s.add(t, 2000);
        s.add(t + 1000, 8400);
        assert!(!s.hint(t + 2000), "two aren't enough");
        s.add(t + HOUR_MS, 1500);
        assert!(!s.hint(t + HOUR_MS), "the first one is too long ago");
        s.add(t + HOUR_MS + 500, 1500);
        assert!(s.hint(t + HOUR_MS + 500));
        assert!(!s.hint(t + HOUR_MS + 600), "said once");
        assert_eq!(s.report(), "drive stood still 4x, worst 8400 ms");
        assert_eq!(s.report(), "", "sent once");
    }
}
