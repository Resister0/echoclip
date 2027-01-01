//! Where the Windows encoder loop spends its time. An RTX 5080 recording at 4K (Dec 2026, GitHub #3) had stretches of
//! 2-8 s with no frame out of the encoder and then a burst, and the log couldn't say which step held the loop: waiting
//! for the encoder to ask for a frame, the screen grab, the colour conversion, handing the frame in, taking one out, or
//! the write to ffmpeg. Each step is timed; once a minute the log line says the slowest single step (and the next
//! slowest), the average of each, and how many frames were inside the encoder at once. Tests run everywhere.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Wait,
    Grab,
    Convert,
    Feed,
    Drain,
    Write,
}

const NAMES: [&str; 6] = ["waiting for the encoder", "screen grab", "conversion", "frame in", "frame out", "write to ffmpeg"];
const N: usize = 6;

static MAX_US: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];
static SUM_US: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];
static COUNT: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];
/// the longest single step since the last call of `held` (microseconds), and which one it was
static HELD_US: AtomicU64 = AtomicU64::new(0);
static HELD_STEP: AtomicU64 = AtomicU64::new(0);
/// frames handed in / taken out, and the most that were inside the encoder at once this minute
static IN: AtomicU64 = AtomicU64::new(0);
static OUT: AtomicU64 = AtomicU64::new(0);
static MOST_INSIDE: AtomicU64 = AtomicU64::new(0);

/// the worst minute line since the last performance report (the longest encoder pause, half a second or more), sent
/// with the anonymous numbers (specs.rs "slow") so a stuttering PC shows which step held it without anyone sending a log
static WORST: std::sync::Mutex<(u64, String)> = std::sync::Mutex::new((0, String::new()));

/// a finished minute line and its longest pause between two encoder outputs (microseconds)
pub fn keep_worst(pause_us: u64, line: &str) {
    // a pause of a minute and more is a PC that slept: a recorder that hangs is started again after 15-30 s
    // (22 Dec 2026: pauses of half an hour and of 2.8 hours stood on top of the list)
    if !(500_000..60_000_000).contains(&pause_us) {
        return;
    }
    if let Ok(mut w) = WORST.lock() {
        if pause_us > w.0 {
            *w = (pause_us, line.trim_start_matches("gpu: ").to_string());
        }
    }
}

/// the worst minute line since the last call ("" = none was bad)
pub fn take_worst() -> String {
    WORST.lock().map(|mut w| std::mem::take(&mut *w).1).unwrap_or_default()
}

/// What the encoder is asked for right now, for a crash report: two PCs with Vega graphics broke at the same place in AMD's encoder (27 and
/// 31 Dec 2026), and "while an encoder ran" didn't say in which call. 0 = nothing, 1 to 6 = a step, then the two below.
static DOING: AtomicUsize = AtomicUsize::new(0);
const SETUP: usize = N + 1;
const CHANGE: usize = N + 2;
const RAN: [&str; N + 3] = ["while an encoder ran", "while an encoder ran (waiting for it)", "while an encoder ran (screen grab)", // English for everybody
    "while an encoder ran (conversion)", "while an encoder ran (frame in)", "while an encoder ran (frame out)", "while an encoder ran (write)", // English for everybody
    "while an encoder was set up", "while an encoder ran (new setting)"]; // English for everybody

/// only reads a number, so a program that is going down can ask too
pub fn doing() -> &'static str {
    RAN[DOING.load(Ordering::Relaxed).min(N + 2)]
}

/// an encoder exists and is being set up, until `ready`
pub fn setup() {
    DOING.store(SETUP, Ordering::Relaxed);
}

pub fn ready() {
    DOING.store(0, Ordering::Relaxed);
}

/// a setting is changed while it runs
pub fn change<T>(f: impl FnOnce() -> T) -> T {
    under(CHANGE, f)
}

fn under<T>(what: usize, f: impl FnOnce() -> T) -> T {
    DOING.store(what, Ordering::Relaxed);
    let r = f();
    ready();
    r
}

/// runs `f` and counts how long it took under `s`
pub fn time<T>(s: Step, f: impl FnOnce() -> T) -> T {
    let t0 = Instant::now();
    let r = under(s as usize + 1, f);
    took(s, t0.elapsed().as_micros() as u64);
    r
}

pub fn took(s: Step, us: u64) {
    let i = s as usize;
    MAX_US[i].fetch_max(us, Ordering::Relaxed);
    if us > HELD_US.load(Ordering::Relaxed) { // only the encoder loop writes here
        HELD_US.store(us, Ordering::Relaxed);
        HELD_STEP.store(i as u64, Ordering::Relaxed);
    }
    SUM_US[i].fetch_add(us, Ordering::Relaxed);
    COUNT[i].fetch_add(1, Ordering::Relaxed);
}

/// What held the loop longest since the last call: the step and its microseconds. The loop asks after every picture.
pub fn held() -> (&'static str, u64) {
    let us = HELD_US.swap(0, Ordering::Relaxed);
    (NAMES[HELD_STEP.load(Ordering::Relaxed) as usize % N], us)
}

/// a frame went into the encoder
pub fn fed() {
    let inside = (IN.fetch_add(1, Ordering::Relaxed) + 1).saturating_sub(OUT.load(Ordering::Relaxed));
    MOST_INSIDE.fetch_max(inside, Ordering::Relaxed);
}

/// a frame came out of the encoder
pub fn out() {
    OUT.fetch_add(1, Ordering::Relaxed);
}

/// a new recorder start: nothing from the last one counts
pub fn reset() {
    for i in 0..N {
        MAX_US[i].store(0, Ordering::Relaxed);
        SUM_US[i].store(0, Ordering::Relaxed);
        COUNT[i].store(0, Ordering::Relaxed);
    }
    IN.store(0, Ordering::Relaxed);
    OUT.store(0, Ordering::Relaxed);
    MOST_INSIDE.store(0, Ordering::Relaxed);
}

/// the minute's part of the log line, and the counts start again: "; slowest step: write to ffmpeg 2580 ms, then ..."
pub fn minute() -> String {
    let take = |a: &[AtomicU64; N]| -> [u64; N] { std::array::from_fn(|i| a[i].swap(0, Ordering::Relaxed)) };
    let (max, sum, count) = (take(&MAX_US), take(&SUM_US), take(&COUNT));
    let inside = MOST_INSIDE.swap(0, Ordering::Relaxed);
    // what's inside now is where the next minute starts from
    let now_inside = IN.load(Ordering::Relaxed).saturating_sub(OUT.load(Ordering::Relaxed));
    MOST_INSIDE.store(now_inside, Ordering::Relaxed);
    text(&max, &sum, &count, inside)
}

pub fn text(max: &[u64; N], sum: &[u64; N], count: &[u64; N], inside: u64) -> String {
    if count.iter().all(|&c| c == 0) {
        return String::new();
    }
    let mut order: Vec<usize> = (0..N).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(max[i]));
    let ms = |us: u64| if us >= 10_000 { format!("{} ms", us / 1000) } else { format!("{:.1} ms", us as f64 / 1000.0) };
    let avg: Vec<String> = (0..N).filter(|&i| count[i] > 0).map(|i| format!("{} {}", NAMES[i], ms(sum[i] / count[i]))).collect();
    format!("; slowest step: {} {}, then {} {} (average: {}); up to {inside} frames inside the encoder",
        NAMES[order[0]], ms(max[order[0]]), NAMES[order[1]], ms(max[order[1]]), avg.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_names_the_step_that_held_the_loop() {
        let mut max = [0u64; N];
        let mut sum = [0u64; N];
        let count = [60u64; N];
        max[Step::Write as usize] = 2_580_000;
        sum[Step::Write as usize] = 60 * 900;
        max[Step::Wait as usize] = 40_000;
        sum[Step::Wait as usize] = 60 * 14_000;
        max[Step::Convert as usize] = 1_200;
        let t = text(&max, &sum, &count, 3);
        assert!(t.starts_with("; slowest step: write to ffmpeg 2580 ms, then waiting for the encoder 40 ms"), "{t}");
        assert!(t.contains("waiting for the encoder 14 ms") && t.contains("write to ffmpeg 0.9 ms"), "{t}");
        assert!(t.ends_with("up to 3 frames inside the encoder"), "{t}");
        assert_eq!(text(&[0; N], &[0; N], &[0; N], 0), "", "nothing fed: nothing said");
    }

    #[test]
    fn a_crash_report_can_name_the_step() {
        assert_eq!(RAN[0], "while an encoder ran");
        assert_eq!(RAN[Step::Wait as usize + 1], "while an encoder ran (waiting for it)");
        assert_eq!(RAN[Step::Drain as usize + 1], "while an encoder ran (frame out)");
        assert_eq!(RAN[Step::Write as usize + 1], "while an encoder ran (write)");
        assert_eq!((RAN[SETUP], RAN[CHANGE]), ("while an encoder was set up", "while an encoder ran (new setting)"));
    }

    #[test]
    fn frames_inside_the_encoder_are_counted_and_the_minute_starts_again() {
        reset();
        // (here because the number is shared too)
        assert_eq!(time(Step::Feed, doing), "while an encoder ran (frame in)");
        assert_eq!(change(doing), "while an encoder ran (new setting)");
        assert_eq!(doing(), "while an encoder ran", "over when the call is back");
        setup();
        assert_eq!(doing(), "while an encoder was set up");
        ready();
        reset();
        time(Step::Feed, || ());
        fed();
        fed();
        fed();
        out();
        fed();
        let t = minute();
        assert!(t.contains("up to 3 frames inside the encoder"), "{t}");
        // the next minute starts with the 3 still inside, and the step times were cleared
        let t2 = minute();
        assert_eq!(t2, "", "no step ran this minute: {t2}");
        assert_eq!(MOST_INSIDE.load(Ordering::Relaxed), 3);
        // (here too: the numbers are shared)
        held();
        took(Step::Grab, 2_000);
        took(Step::Wait, 5_003_000);
        took(Step::Write, 1_000);
        assert_eq!(held(), ("waiting for the encoder", 5_003_000));
        assert_eq!(held().1, 0, "the next picture starts from nothing");
    }

    #[test]
    fn only_the_worst_bad_minute_is_kept_for_the_report() {
        keep_worst(120_000, "gpu: a normal minute");
        assert_eq!(take_worst(), "", "pauses under half a second aren't worth sending");
        keep_worst(1_798_192_000, "gpu: the PC slept for half an hour");
        assert_eq!(take_worst(), "", "sleep isn't a slow recorder");
        keep_worst(2_500_000, "gpu: last 60 s - pause 2500 ms");
        keep_worst(8_400_000, "gpu: last 60 s - pause 8400 ms");
        keep_worst(1_000_000, "gpu: last 60 s - pause 1000 ms");
        assert_eq!(take_worst(), "last 60 s - pause 8400 ms");
        assert_eq!(take_worst(), "", "sent once");
    }
}
