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

/// one encoder answer with data in it
pub fn encoded(out: &[u8]) {
    if !out.is_empty() {
        ENCODED.fetch_add(1, Ordering::Relaxed);
    }
}

/// Counts since the last report, read by the encoder loop once a minute.
#[derive(Default)]
pub struct Report {
    fed: u64,
    pics: u64,
    enc: u64,
    at: Option<Instant>,
}

impl Report {
    pub fn new(start: Instant) -> Report {
        Report { at: Some(start), ..Default::default() }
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
        let r = text(fed - self.fed, pics - self.pics, enc - self.enc, secs);
        (self.fed, self.pics, self.enc) = (fed, pics, enc);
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

#[cfg(test)]
mod tests {
    use super::*;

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
    }
}
