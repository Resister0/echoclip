//! Windows backups (ffmpeg's own encoders, fed over a pipe): a mode counts as started once Echo has handed over its first
//! picture, and that says nothing about the encoder. On a laptop's Radeon R9 M360 (19 Dec 2026) AMD's encoder took 10 s
//! to say it can't open, every restart picked it again, and nothing was ever recorded although Quick Sync and the
//! processor were still untried. So each run is judged when it ends, and a mode whose encoder never opened is left out
//! until Echo starts again.
//! Who else could meet this: nobody whose encoder works. A run that wrote a single piece clears its mode, short runs
//! (settings saved twice, a device plugged in) aren't judged, and the processor's mode is never left out.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

/// the server switch off:enc_skip
pub static ENC_SKIP_OFF: AtomicBool = AtomicBool::new(false);
/// where this run's part of the log begins
static LOG_FROM: AtomicU64 = AtomicU64::new(0);
pub(super) fn started(log_from: u64) {
    LOG_FROM.store(log_from, Ordering::Relaxed);
}

/// What a finished run showed.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) struct Run {
    pub mode: String,
    /// from "recording" to its end
    pub lived_ms: u64,
    /// at least one piece of the buffer has data in it
    pub wrote: bool,
    /// ffmpeg itself said that the encoder didn't open
    pub refused: bool,
}

/// (mode, runs without a single piece)
static STRIKES: Mutex<Vec<(String, u32)>> = Mutex::new(Vec::new());

/// One refusal is enough. Without one (Echo's health check can end ffmpeg before it gets to say it) it takes two runs of
/// 10 s without a piece; a piece is 2 s long.
#[cfg_attr(not(windows), allow(dead_code))]
fn judge(list: &mut Vec<(String, u32)>, run: &Run) {
    if run.wrote {
        list.retain(|(m, _)| *m != run.mode);
        return;
    }
    if run.mode.is_empty() || run.mode == "gpu" || run.mode == super::SOFTWARE_MODE || (!run.refused && run.lived_ms < 10_000) {
        return;
    }
    let add = if run.refused { 2 } else { 1 };
    match list.iter_mut().find(|(m, _)| *m == run.mode) {
        Some(x) => x.1 += add,
        None => list.push((run.mode.clone(), add)),
    }
}

fn dead(list: &[(String, u32)], mode: &str) -> bool {
    list.iter().any(|(m, n)| m == mode && *n >= 2)
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn ended(run: &Run) {
    let mut l = STRIKES.lock().unwrap_or_else(|e| e.into_inner());
    judge(&mut l, run);
}

pub(super) fn skip(mode: &str) -> bool {
    !ENC_SKIP_OFF.load(Ordering::Relaxed) && dead(&STRIKES.lock().unwrap_or_else(|e| e.into_inner()), mode)
}

/// Nothing worked at all: the next start tries everything again.
pub(super) fn forget() {
    STRIKES.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

#[cfg(windows)]
impl super::Recorder {
    /// Right after ffmpeg was ended, while its pieces and its words are still there.
    pub(super) fn judge_run(&self) {
        // (a piece in memory only exists once something came)
        let wrote = super::membuf::list(&self.buf_dir).is_ok_and(|v| v.iter().any(|(_, p)| std::fs::metadata(p).map_or(true, |m| m.len() > 0)));
        let log = std::fs::read(super::log_path()).unwrap_or_default();
        let from = log.len().min(LOG_FROM.load(Ordering::Relaxed) as usize);
        ended(&Run {
            mode: self.mode.lock().map(|m| m.clone()).unwrap_or_default(),
            lived_ms: super::now_ms().saturating_sub(super::REC_STARTED_MS.load(Ordering::Relaxed)),
            wrote,
            refused: refused(&String::from_utf8_lossy(&log[from..])),
        });
    }
}

/// ffmpeg's words for an encoder that didn't open
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn refused(log: &str) -> bool {
    log.contains("Error while opening encoder") || log.contains("Could not open encoder")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(mode: &str, lived_ms: u64, wrote: bool, refused: bool) -> Run {
        Run { mode: mode.into(), lived_ms, wrote, refused }
    }

    #[test]
    fn a_refused_encoder_is_left_out_at_once() {
        let mut l = vec![];
        judge(&mut l, &run("cpu", 9_000, false, true));
        assert!(dead(&l, "cpu") && !dead(&l, "cpu-qsv"));
    }

    #[test]
    fn two_long_runs_without_a_piece_are_enough_one_is_not() {
        let mut l = vec![];
        judge(&mut l, &run("cpu", 13_000, false, false));
        assert!(!dead(&l, "cpu"));
        judge(&mut l, &run("cpu", 13_000, false, false));
        assert!(dead(&l, "cpu"));
    }

    #[test]
    fn working_encoders_stay() {
        let mut l = vec![];
        // an export failed on the same encoder while the recorder wrote fine: its words are in the same log
        judge(&mut l, &run("cpu", 60_000, true, true));
        // two restarts right after each other: settings saved, a headset plugged in
        judge(&mut l, &run("cpu", 2_000, false, false));
        judge(&mut l, &run("cpu", 2_000, false, false));
        assert!(!dead(&l, "cpu"));
        // a bad run, then a good one
        judge(&mut l, &run("cpu", 13_000, false, false));
        judge(&mut l, &run("cpu", 60_000, true, false));
        judge(&mut l, &run("cpu", 13_000, false, false));
        assert!(!dead(&l, "cpu"));
    }

    #[test]
    fn the_first_way_and_the_processor_are_never_left_out_here() {
        let mut l = vec![];
        for m in ["gpu", crate::recorder::SOFTWARE_MODE, ""] {
            judge(&mut l, &run(m, 60_000, false, true));
            assert!(!dead(&l, m));
        }
    }

    #[test]
    fn ffmpegs_words() {
        assert!(refused("[vost#0:0/h264_amf @ 0] [enc:h264_amf @ 1] Error while opening encoder - maybe incorrect parameters"));
        assert!(refused("[enc:h264_amf @ 1] Could not open encoder before EOF"));
        assert!(!refused("recording: cpu copy fallback (48000 Hz, 2 ch)"));
    }
}
