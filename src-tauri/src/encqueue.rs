//! Lets the Windows graphics encoder work on several frames at once when it can't keep up one at a time. The encoder
//! starts in low-latency mode (one frame in, wait for it to come out, the next frame in): on most PCs a frame takes a
//! few ms and that is plenty. An RTX 5080 recording 4K at 60 fps (Dec 2026, GitHub #3) needed about 20 ms a frame that
//! way, so the loop fed only ~49 frames a second on an idle desktop and 38-40 in a game, and the clips came out at
//! 36 fps. When the loop falls behind for 10 s in a row, the encoder is made again without low latency, so frames
//! overlap inside it; the frame rate and quality stay what the player picked (Echo never lowers them by itself).
//! If that helped, it's remembered for this encoder, size and frame rate, and the next start begins that way.
//! There's no cap on the frames inside: an encoder that skips frames would never give back the ones counted, and a
//! loop waiting for them would hang. Paced to real time, a few frames are inside (the minute line says how many), far
//! below the 8 textures a frame could be overwritten in. Tests run everywhere.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// set while the encoder is made again after the loop fell behind
static FORCE: AtomicBool = AtomicBool::new(false);
/// the last encoder made works on several frames at once
static OVERLAP: AtomicBool = AtomicBool::new(false);
/// what it is remembered by: "<encoder> <w>x<h>@<fps>"
static KEY: Mutex<String> = Mutex::new(String::new());

const FILE: &str = "encoder-overlap.txt";
/// a window of the check, after the encoder's first seconds
const WIN: Duration = Duration::from_secs(5);
const WARMUP: Duration = Duration::from_secs(5);

/// For Encoder::new: should this encoder run in low-latency mode? No when the loop just fell behind with it, or when
/// overlapping frames helped this encoder at this size and frame rate before.
pub fn low_latency(encoder: &str, w: u32, h: u32, fps: u32) -> bool {
    let key = format!("{} {w}x{h}@{fps}", encoder.trim());
    let overlap = FORCE.load(Ordering::Relaxed) || has(&file(), &key);
    if let Ok(mut k) = KEY.lock() {
        *k = key;
    }
    OVERLAP.store(overlap, Ordering::Relaxed);
    !overlap
}

fn file() -> std::path::PathBuf {
    crate::settings::data_dir().join(FILE)
}

fn has(path: &Path, key: &str) -> bool {
    std::fs::read_to_string(path).map(|t| t.lines().any(|l| l == key)).unwrap_or(false)
}

/// adds (or takes out) one line; the file keeps at most 20 (one per encoder, size and frame rate tried)
fn put(path: &Path, key: &str, on: bool) {
    let old = std::fs::read_to_string(path).unwrap_or_default();
    let mut lines: Vec<&str> = old.lines().filter(|l| !l.is_empty() && *l != key).collect();
    if on {
        lines.push(key);
    }
    let keep = lines.len().saturating_sub(20);
    let _ = std::fs::write(path, lines[keep..].join("\n"));
}

#[derive(Debug, PartialEq)]
enum Phase {
    /// low latency, watching whether the loop keeps up
    Watch,
    /// made again with frames overlapping at this rate (frames/s): is it better?
    Trying(f64),
    /// nothing more to check
    Done,
}

pub struct Queue {
    fps: u32,
    phase: Phase,
    since: Option<Instant>,
    /// this window: when it began, frames fed, of them late
    win: Option<Instant>,
    fed: u64,
    late: u64,
    bad: u32,
    /// frames/s of the windows looked at in this phase
    rates: Vec<f64>,
    key: String,
}

impl Queue {
    /// for the encoder Encoder::new just made
    pub fn new(fps: u32, log: impl Fn(&str)) -> Self {
        let overlap = OVERLAP.load(Ordering::Relaxed);
        let key = KEY.lock().map(|k| k.clone()).unwrap_or_default();
        if overlap {
            log("gpu: the encoder works on several frames at once here (one at a time couldn't keep up before)");
        }
        Self::with(fps, overlap, key)
    }

    fn with(fps: u32, overlap: bool, key: String) -> Self {
        Queue {
            fps: fps.max(1),
            phase: if overlap { Phase::Done } else { Phase::Watch },
            since: None,
            win: None,
            fed: 0,
            late: 0,
            bad: 0,
            rates: vec![],
            key,
        }
    }

    /// a frame went in; `late` = the loop was already behind its time. True = make the encoder again with frames
    /// overlapping (then call `remake`). Logs once whether that helped.
    pub fn fed(&mut self, late: bool, now: Instant, log: impl Fn(&str)) -> bool {
        let since = *self.since.get_or_insert(now);
        if self.phase == Phase::Done || now.duration_since(since) < WARMUP {
            return false;
        }
        let win = *self.win.get_or_insert(now);
        self.fed += 1;
        self.late += late as u64;
        let secs = now.duration_since(win).as_secs_f64();
        if secs < WIN.as_secs_f64() {
            return false;
        }
        let rate = self.fed as f64 / secs;
        // behind = clearly fewer frames than the frame rate, and nearly every one handed in after its time
        let behind = rate < self.fps as f64 * 0.92 && self.late * 10 >= self.fed * 8;
        (self.win, self.fed, self.late) = (Some(now), 0, 0);
        self.rates.push(rate);
        match self.phase {
            Phase::Watch => {
                // two windows in a row: one alone can be a pause (a UAC prompt held the screen for 2.8 s)
                self.bad = if behind { self.bad + 1 } else { 0 };
                if !behind {
                    self.rates.clear();
                }
                self.bad >= 2
            }
            _ => {
                if let Some(v) = self.verdict() {
                    log(&v);
                }
                false
            }
        }
    }

    /// makes the encoder again with frames overlapping; None = it failed, the old one goes on (logged either way)
    pub fn remake<T>(&mut self, log: impl Fn(&str), make: impl FnOnce() -> Result<T, String>) -> Option<T> {
        let before = self.rates.iter().sum::<f64>() / self.rates.len().max(1) as f64;
        FORCE.store(true, Ordering::Relaxed);
        let r = make();
        FORCE.store(false, Ordering::Relaxed);
        match r {
            Ok(enc) => {
                log(&format!("gpu: the encoder couldn't keep up one frame at a time ({before:.0} frames/s of {}) - \
                    it now works on several at once", self.fps));
                (self.since, self.win, self.fed, self.late, self.bad) = (None, None, 0, 0, 0);
                self.rates.clear();
                self.phase = Phase::Trying(before);
                Some(enc)
            }
            Err(x) => {
                log(&format!("gpu: the encoder couldn't keep up one frame at a time ({before:.0} frames/s of {}); \
                    making it again failed ({x}) - it goes on as it was", self.fps));
                self.phase = Phase::Done;
                None
            }
        }
    }

    /// after the new encoder ran 10 s: whether it helped, to log once (and remembered for the next start if it did)
    fn verdict(&mut self) -> Option<String> {
        let Phase::Trying(before) = self.phase else { return None };
        if self.rates.len() < 2 {
            return None;
        }
        let after = self.rates.iter().sum::<f64>() / self.rates.len() as f64;
        self.phase = Phase::Done;
        let helped = after >= before * 1.05 || after >= self.fps as f64 * 0.97;
        if !self.key.is_empty() {
            put(&file(), &self.key, helped);
        }
        Some(if helped {
            format!("gpu: several frames at once helped: {before:.0} -> {after:.0} frames/s (kept for the next start)")
        } else {
            format!("gpu: several frames at once didn't help: {before:.0} -> {after:.0} frames/s")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// feeds `secs` seconds at `rate` frames/s; returns when it asked for a new encoder. What it logged goes into `said`.
    fn run(q: &mut Queue, t0: Instant, from: f64, secs: f64, rate: f64, late: bool, said: &RefCell<String>) -> Option<f64> {
        let n = (secs * rate) as u64;
        for i in 0..n {
            let t = from + i as f64 / rate;
            if q.fed(late, t0 + Duration::from_secs_f64(t), |l| said.borrow_mut().push_str(l)) {
                return Some(t);
            }
        }
        None
    }

    #[test]
    fn a_loop_that_stays_behind_for_10_s_asks_for_frames_to_overlap() {
        let (t0, said) = (Instant::now(), RefCell::new(String::new()));
        let mut q = Queue::with(60, false, String::new());
        // the 4K case: 49 frames a second, every one late
        let at = run(&mut q, t0, 0.0, 30.0, 49.0, true, &said).expect("asks");
        assert!((14.9..=15.2).contains(&at), "after the warm-up and two windows: {at}");
        let log = RefCell::new(String::new());
        assert_eq!(q.remake(|l| *log.borrow_mut() = l.to_string(), || Ok::<_, String>(1)), Some(1));
        let log = log.into_inner();
        assert!(log.contains("(49 frames/s of 60) - it now works on several at once"), "{log}");
        assert!(matches!(q.phase, Phase::Trying(r) if (48.5..49.5).contains(&r)));
    }

    #[test]
    fn a_pc_that_keeps_up_or_has_one_pause_is_left_alone() {
        let (t0, said) = (Instant::now(), RefCell::new(String::new()));
        let mut q = Queue::with(60, false, String::new());
        assert_eq!(run(&mut q, t0, 0.0, 60.0, 60.0, false, &said), None, "60 a second, on time");
        // a 2.8 s pause (UAC prompt), then catching up fast: one bad window only
        assert_eq!(run(&mut q, t0, 62.8, 5.0, 90.0, true, &said), None);
        assert_eq!(run(&mut q, t0, 67.8, 20.0, 60.0, false, &said), None);
        // fewer frames but not late (the loop sleeps between them): not the encoder's fault
        let mut q = Queue::with(60, false, String::new());
        assert_eq!(run(&mut q, t0, 0.0, 30.0, 50.0, false, &said), None);
        // already overlapping (remembered): nothing to check
        let mut q = Queue::with(60, true, String::new());
        assert_eq!(run(&mut q, t0, 0.0, 30.0, 40.0, true, &said), None);
        assert_eq!(*said.borrow(), "", "nothing logged");
    }

    #[test]
    fn the_new_encoder_is_judged_after_10_s_and_a_failure_keeps_the_old_one() {
        let (t0, said) = (Instant::now(), RefCell::new(String::new()));
        let mut q = Queue::with(60, false, String::new());
        run(&mut q, t0, 0.0, 30.0, 40.0, true, &said).unwrap();
        q.remake(|_| (), || Ok::<_, String>(())).unwrap();
        run(&mut q, t0, 20.0, 9.0, 60.0, false, &said);
        assert_eq!(*said.borrow(), "", "not judged before the warm-up and two windows");
        run(&mut q, t0, 29.0, 20.0, 60.0, false, &said);
        assert_eq!(*said.borrow(), "gpu: several frames at once helped: 40 -> 60 frames/s (kept for the next start)");
        // no better: said so, not kept
        said.borrow_mut().clear();
        let mut q = Queue::with(60, false, String::new());
        run(&mut q, t0, 0.0, 30.0, 40.0, true, &said).unwrap();
        q.remake(|_| (), || Ok::<_, String>(())).unwrap();
        run(&mut q, t0, 20.0, 30.0, 41.0, true, &said);
        assert_eq!(*said.borrow(), "gpu: several frames at once didn't help: 40 -> 41 frames/s");
        // making it again fails: no new encoder, no more checks
        let mut q = Queue::with(60, false, String::new());
        run(&mut q, t0, 0.0, 30.0, 40.0, true, &said).unwrap();
        let log = RefCell::new(String::new());
        assert!(q.remake(|l| *log.borrow_mut() = l.to_string(), || Err::<(), _>("no session".to_string())).is_none());
        let log = log.into_inner();
        assert!(log.contains("making it again failed (no session) - it goes on as it was"), "{log}");
        assert_eq!(run(&mut q, t0, 20.0, 30.0, 40.0, true, &said), None);
    }

    #[test]
    fn what_helped_is_remembered_by_encoder_size_and_frame_rate() {
        let f = std::env::temp_dir().join(format!("echo-encq-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&f);
        let k = "NVIDIA H.264 Encoder MFT 3840x2160@60";
        assert!(!has(&f, k));
        put(&f, k, true);
        put(&f, "AMD 1920x1080@144", true);
        put(&f, k, true);
        assert!(has(&f, k) && has(&f, "AMD 1920x1080@144"));
        assert_eq!(std::fs::read_to_string(&f).unwrap().lines().count(), 2, "no line twice");
        put(&f, k, false);
        assert!(!has(&f, k) && has(&f, "AMD 1920x1080@144"));
        for i in 0..30 {
            put(&f, &format!("enc {i}"), true);
        }
        let t = std::fs::read_to_string(&f).unwrap();
        assert_eq!(t.lines().count(), 20);
        assert!(t.ends_with("enc 29"));
        let _ = std::fs::remove_file(&f);
    }
}
