//! Watches the Windows graphics encoder's first seconds: if no picture came out 5 s after ffmpeg connected, the log
//! gets what the encoder did until then (events by kind, failure codes, frames fed). An RX 9060 XT (Dec 2026) set the
//! encoder up without an error and then gave nothing back, and the log couldn't say why. Tests run everywhere.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

static RUN: AtomicU64 = AtomicU64::new(0);
static FED: AtomicU64 = AtomicU64::new(0);
/// (event kind, failure code, how many) for this run
static EVENTS: Mutex<Vec<(u32, i32, u32)>> = Mutex::new(Vec::new());
static OUT: AtomicU32 = AtomicU32::new(0);
/// when the first frame went in (`now`)
static FIRST_FED: AtomicU64 = AtomicU64::new(0);

fn now() -> u64 {
    static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    T0.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// ffmpeg is connected and encoding starts: watch this run
pub fn start(log: fn(&str)) {
    let run = RUN.fetch_add(1, Ordering::Relaxed) + 1;
    FED.store(0, Ordering::Relaxed);
    OUT.store(0, Ordering::Relaxed);
    if let Ok(mut e) = EVENTS.lock() {
        e.clear();
    }
    // no thread to spare: recording goes on without the line
    let _ = std::thread::Builder::new().spawn(move || {
        std::thread::sleep(Duration::from_secs(5));
        if RUN.load(Ordering::Relaxed) == run && OUT.load(Ordering::Relaxed) == 0 {
            let ev = EVENTS.lock().map(|e| e.clone()).unwrap_or_default();
            log(&format!("gpu: no picture 5 s after start - {}", text(&ev, FED.load(Ordering::Relaxed))));
        }
    });
}

/// every event the encoder sends, with its status (0 = fine)
pub fn event(kind: u32, status: i32) {
    if let Ok(mut e) = EVENTS.lock() {
        if let Some(x) = e.iter_mut().find(|x| x.0 == kind && x.1 == status) {
            x.2 += 1;
        } else if e.len() < 12 {
            e.push((kind, status, 1));
        }
    }
}

/// a frame handed to the encoder / encoded bytes that came back
pub fn fed() {
    if FED.fetch_add(1, Ordering::Relaxed) == 0 {
        FIRST_FED.store(now(), Ordering::Relaxed);
    }
}
/// Longer than any pause of a card that works: an RX 9060 XT stood still for 5 s when a full-screen game came or went (22 and 23 Dec 2026)
const PROOF_MS: u64 = 8000;
/// The encoder took frames and nothing came back for `PROOF_MS`: it's the encoder, not a PC that got to it late
pub fn silent() -> bool {
    gave_nothing(FED.load(Ordering::Relaxed), OUT.load(Ordering::Relaxed), now().saturating_sub(FIRST_FED.load(Ordering::Relaxed)))
}
fn gave_nothing(fed: u64, out: u32, ms: u64) -> bool {
    fed > 0 && out == 0 && ms >= PROOF_MS
}
pub fn output(bytes: usize) {
    if bytes > 0 {
        OUT.fetch_add(1, Ordering::Relaxed);
    }
}

fn name(kind: u32) -> String {
    match kind {
        601 => "asks for a frame".into(),
        602 => "has output".into(),
        603 => "drain complete".into(),
        604 => "marker".into(),
        1 => "error".into(),
        k => format!("event {k}"),
    }
}

fn text(ev: &[(u32, i32, u32)], fed: u64) -> String {
    if ev.is_empty() {
        return format!("the encoder sent no event at all (never asked for a frame), {fed} frames fed");
    }
    let list: Vec<String> = ev.iter().map(|&(k, s, n)| {
        if s == 0 { format!("{} x{n}", name(k)) } else { format!("{} x{n} (failed {:#010x})", name(k), s as u32) }
    }).collect();
    format!("encoder events: {}; {fed} frames fed, nothing came back", list.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_the_encoder_did() {
        assert_eq!(text(&[], 0), "the encoder sent no event at all (never asked for a frame), 0 frames fed");
        let t = text(&[(601, 0, 3), (1, -2147467259, 1)], 3);
        assert_eq!(t, "encoder events: asks for a frame x3, error x1 (failed 0x80004005); 3 frames fed, nothing came back");
    }

    #[test]
    fn an_encoder_is_silent_only_after_it_had_frames_for_a_while() {
        assert!(gave_nothing(3, 0, 9_000));
        assert!(!gave_nothing(0, 0, 13_000), "it never got one");
        assert!(!gave_nothing(3, 0, 200), "its first frame came late, on a full PC");
        assert!(!gave_nothing(3, 0, 5_100), "the longest pause of a card that records fine");
        assert!(!gave_nothing(3, 1, 9_000));
    }

    #[test]
    fn counts_the_same_event_once() {
        event(601, 0);
        event(601, 0);
        let e = EVENTS.lock().unwrap().clone();
        assert!(e.iter().any(|x| x.0 == 601 && x.2 >= 2));
    }
}
