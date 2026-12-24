//! Where frames go missing on Windows: the capture counts the new pictures Windows hands over, the encoder loop the
//! frames it feeds and the frames that come out. Once a minute the log says all three, so a choppy clip shows whether
//! the screen gave too few pictures (the game or Windows) or the encoder left frames out (an RX 580 clip had only
//! 2 of every 5 frames in places, Dec 2026). Tests run everywhere.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// new pictures from the screen / window capture
pub static NEW_PICS: AtomicU64 = AtomicU64::new(0);
/// frames the encoder gave back
pub static ENCODED: AtomicU64 = AtomicU64::new(0);

/// frames that came out under 4 ms after the one before (the encoder handing them back together), the longest pause
/// between two, and when the last one came (microseconds since the first)
pub static BUNCHED: AtomicU64 = AtomicU64::new(0);
pub static LONGEST_US: AtomicU64 = AtomicU64::new(0);
static LAST_US: AtomicU64 = AtomicU64::new(0);
const BUNCH_US: u64 = 4000;

/// one encoder answer with data in it; how long after the one before it came (microseconds, None = no data, or the first)
pub fn encoded(out: &[u8]) -> Option<u64> {
    if !out.is_empty() {
        ENCODED.fetch_add(1, Ordering::Relaxed);
        static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        let now = T0.get_or_init(Instant::now).elapsed().as_micros() as u64 + 1;
        let prev = LAST_US.swap(now, Ordering::Relaxed);
        if prev > 0 {
            let gap = now.saturating_sub(prev);
            if gap < BUNCH_US {
                BUNCHED.fetch_add(1, Ordering::Relaxed);
            }
            LONGEST_US.fetch_max(gap, Ordering::Relaxed);
            return Some(gap);
        }
    }
    None
}

/// Counts since the last report, read by the encoder loop once a minute.
#[derive(Default)]
pub struct Report {
    fed: u64,
    pics: u64,
    enc: u64,
    bunched: u64,
    at: Option<Instant>,
}

impl Report {
    /// A new recorder start: counts from the totals as they are now, and the pause before it doesn't count (the first
    /// line after a restart said "1332 new screen pictures/s" and a pause of 3 hours, Dec 2026).
    pub fn new(start: Instant) -> Report {
        LAST_US.store(0, Ordering::Relaxed);
        LONGEST_US.store(0, Ordering::Relaxed);
        let (pics, enc, bunched) = (NEW_PICS.load(Ordering::Relaxed), ENCODED.load(Ordering::Relaxed), BUNCHED.load(Ordering::Relaxed));
        Report { at: Some(start), pics, enc, bunched, fed: 0 }
    }

    /// called for every frame fed: logs the line once a minute
    pub fn tick(&mut self, fed: u64, now: Instant, log: impl Fn(&str)) {
        let Some(at) = self.at else { return };
        if now.duration_since(at) >= Duration::from_secs(60) {
            if let Some(l) = self.line(fed, now.duration_since(at).as_secs_f64()) {
                log(&l);
            }
            self.at = Some(now);
        }
    }

    /// `fed` = frames the loop has fed so far. The line to log, or None when nothing was fed.
    pub fn line(&mut self, fed: u64, secs: f64) -> Option<String> {
        let (pics, enc) = (NEW_PICS.load(Ordering::Relaxed), ENCODED.load(Ordering::Relaxed));
        let bunched = BUNCHED.load(Ordering::Relaxed);
        let longest = LONGEST_US.swap(0, Ordering::Relaxed);
        // + which step of the loop took longest (encsteps.rs): the pauses alone don't say what held the loop
        let r = text(fed - self.fed, pics - self.pics, enc - self.enc, secs).map(|t| t + &bunch_text(bunched - self.bunched, enc - self.enc, longest) + &crate::encsteps::minute());
        (self.fed, self.pics, self.enc, self.bunched) = (fed, pics, enc, bunched);
        if let Some(l) = &r { crate::encsteps::keep_worst(longest, l); }
        r
    }
}

pub fn text(fed: u64, pics: u64, enc: u64, secs: f64) -> Option<String> {
    if fed == 0 || secs <= 0.0 {
        return None;
    }
    let per = |n: u64| n as f64 / secs;
    let mut s = format!("gpu: last {secs:.0} s - {:.0} frames/s fed, {:.0} new screen pictures/s, {:.0} encoded/s", per(fed), per(pics), per(enc));
    // a frame in that the encoder never gave back = it left frames out
    if enc * 100 < fed * 95 {
        s += &format!(" - the encoder left out {:.0} %", 100.0 - enc as f64 * 100.0 / fed as f64);
    }
    Some(s)
}

/// how the frames came out of the encoder: evenly, or handed back together with pauses between
pub fn bunch_text(bunched: u64, enc: u64, longest_us: u64) -> String {
    if enc == 0 {
        return String::new();
    }
    format!("; {:.0} % came out together with the one before, longest pause {:.0} ms", bunched as f64 * 100.0 / enc as f64, longest_us as f64 / 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_how_bunched_the_encoder_was() {
        assert_eq!(bunch_text(1800, 3600, 70_000), "; 50 % came out together with the one before, longest pause 70 ms");
        assert_eq!(bunch_text(0, 0, 0), "");
    }

    #[test]
    fn says_who_lost_frames() {
        assert_eq!(text(3600, 3500, 3600, 60.0).unwrap(), "gpu: last 60 s - 60 frames/s fed, 58 new screen pictures/s, 60 encoded/s");
        assert!(text(3600, 3600, 1440, 60.0).unwrap().ends_with("the encoder left out 60 %"));
        assert!(text(0, 0, 0, 60.0).is_none());
    }

    #[test]
    fn counts_since_the_last_report() {
        let mut r = Report::default();
        NEW_PICS.fetch_add(100, Ordering::Relaxed);
        ENCODED.fetch_add(120, Ordering::Relaxed);
        assert!(r.line(120, 2.0).unwrap().contains("60 frames/s fed, 50 new screen pictures/s, 60 encoded/s"));
        ENCODED.fetch_add(30, Ordering::Relaxed);
        assert!(r.line(240, 2.0).unwrap().contains("60 frames/s fed, 0 new screen pictures/s, 15 encoded/s - the encoder left out 75 %"));
        // a restart counts from the totals it finds, not from zero
        let mut r = Report::new(Instant::now());
        NEW_PICS.fetch_add(60, Ordering::Relaxed);
        ENCODED.fetch_add(60, Ordering::Relaxed);
        assert!(r.line(60, 1.0).unwrap().contains("60 frames/s fed, 60 new screen pictures/s, 60 encoded/s"));
    }
}
