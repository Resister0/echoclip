//! The long recording's "Saving recording…" card: while the recording is joined, how far it is and about how long is
//! left, a few times a second at most. 7 Dec 2026: a player stopped an hour-long recording and saw nothing for 15
//! minutes - only a toast, then the clip - and thought it had failed.
use crate::library::SavingPh;
use std::time::Instant;

/// the card's line: "34 % · about 3 min left" once there's enough to judge by, else the plain "Saving the recording…"
pub fn line(done: f64, total: f64, elapsed: f64) -> String {
    let p = if total > 0.0 { (done / total).clamp(0.0, 1.0) } else { 0.0 };
    if p < 0.02 || elapsed < 3.0 {
        return "Saving the recording…".into();
    }
    let pct = (p * 100.0).floor() as u32;
    let left = elapsed * (1.0 - p) / p;
    if left < 60.0 {
        format!("{pct} % · less than a minute left")
    } else {
        format!("{pct} % · about {} min left", (left / 60.0).ceil() as u64)
    }
}

/// a new card for this save, or the new line on its card; each update keeps the card up (cards without news go after
/// 10 minutes, library.rs saving_expire)
pub fn apply(cards: &mut Vec<SavingPh>, id: u64, line: String, folder: &str, secs: u32) {
    match cards.iter_mut().find(|s| s.id == id) {
        Some(c) => {
            c.progress = line;
            c.at = Instant::now();
        }
        None => cards.push(SavingPh { id, secs, at: Instant::now(), folder: folder.into(), path: None, rec: true, progress: line }),
    }
}

/// the top bar's line about a save that goes on. While a Record runs it's about the one before (stopped and started again at once), and
/// "Saving the recording…" over a running recording looks as if that one was over; its card in the library still says how far it is
pub fn header(pending: Option<String>, recording: bool) -> String {
    pending.filter(|_| !recording).unwrap_or_default()
}

/// tells the window at most every `every` seconds (and never the same line twice)
pub struct Every {
    every: f64,
    last: Option<(Instant, String)>,
}

impl Every {
    pub fn new(every: f64) -> Self {
        Every { every, last: None }
    }
    pub fn due(&mut self, now: Instant, line: &str) -> bool {
        let go = match &self.last {
            None => true,
            Some((t, l)) => l != line && now.duration_since(*t).as_secs_f64() >= self.every,
        };
        if go {
            self.last = Some((now, line.to_string()));
        }
        go
    }
}

/// stops the long recording and joins it, with its card: a first line at once, then the progress
pub fn stop(rec: &echo_core::recorder::Recorder, id: u64) -> Result<String, String> {
    use crate::rec_core::{push, Ev};
    let secs = rec.session_secs().unwrap_or(0) as u32;
    let folder = rec.save_target(secs);
    let t0 = Instant::now();
    push(Ev::SaveProgress(id, line(0.0, 1.0, 0.0), folder.clone(), secs));
    let every = std::sync::Mutex::new(Every::new(1.0));
    rec.stop_session(&|done, all| {
        let l = line(done, all, t0.elapsed().as_secs_f64());
        if every.lock().is_ok_and(|mut e| e.due(Instant::now(), &l)) {
            push(Ev::SaveProgress(id, l, folder.clone(), secs));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_running_record_isnt_called_saved() {
        let l = || Some("34 % · about 3 min left".to_string());
        assert_eq!(header(l(), false), "34 % · about 3 min left");
        assert_eq!(header(l(), true), "", "that's the one before");
        assert_eq!(header(None, false), "");
    }

    #[test]
    fn the_line_waits_for_enough_then_says_percent_and_time_left() {
        assert_eq!(line(0.0, 3600.0, 10.0), "Saving the recording…");
        assert_eq!(line(600.0, 3600.0, 1.0), "Saving the recording…");
        // a sixth in 60 s: 300 s left = 5 min
        assert_eq!(line(600.0, 3600.0, 60.0), "16 % · about 5 min left");
        assert_eq!(line(3500.0, 3600.0, 120.0), "97 % · less than a minute left");
        assert_eq!(line(10.0, 0.0, 30.0), "Saving the recording…");
    }

    #[test]
    fn one_card_per_save_kept_up_by_each_update() {
        let mut v = vec![];
        apply(&mut v, 7, "Saving the recording…".into(), "Valorant", 3600);
        apply(&mut v, 7, "50 % · about 2 min left".into(), "Valorant", 3600);
        assert_eq!(v.len(), 1);
        assert!(v[0].rec);
        assert_eq!(v[0].progress, "50 % · about 2 min left");
        assert_eq!(v[0].folder, "Valorant");
    }

    #[test]
    fn updates_are_spaced_out() {
        let t0 = Instant::now();
        let mut e = Every::new(1.0);
        assert!(e.due(t0, "a"));
        assert!(!e.due(t0 + Duration::from_millis(500), "b"));
        assert!(!e.due(t0 + Duration::from_secs(2), "a"));
        assert!(e.due(t0 + Duration::from_secs(2), "b"));
    }
}
