//! Scroll timing for test copies (30 Nov 2026). With ECHO_SCROLL_BENCH set, every wheel glide writes one log line:
//! per frame, how long the scroll event took ("event") and how long the frame took to draw ("draw" - new rows and
//! cards are made while drawing), plus the px that frame moved. Fast scrolling that stutters shows up as slow draws.
use std::cell::RefCell;
use std::time::{Duration, Instant};

#[derive(Default)]
struct Bench {
    /// (px, event ms) of the step waiting for its frame
    step: Option<(f32, f32)>,
    draw_at: Option<Instant>,
    /// (px, event ms, draw ms), one per frame
    frames: Vec<(f32, f32, f32)>,
}

thread_local! {
    static ON: bool = std::env::var_os("ECHO_SCROLL_BENCH").is_some();
    static B: RefCell<Bench> = RefCell::new(Bench::default());
}

pub fn on() -> bool {
    ON.with(|o| *o)
}

/// a glide step's scroll event was handled: `dy` px, in `took`
pub fn moved(dy: f32, took: Duration) {
    B.with(|b| {
        let mut b = b.borrow_mut();
        b.step = Some((dy.abs(), took.as_secs_f32() * 1000.0));
        b.draw_at = None;
    });
}

/// the window starts drawing a frame
pub fn drawing() {
    B.with(|b| {
        let mut b = b.borrow_mut();
        if b.step.is_some() && b.draw_at.is_none() {
            b.draw_at = Some(Instant::now());
        }
    });
}

/// a frame is drawn; `idle` = the glide has nothing left, so the glide's line is written
pub fn drawn(idle: bool) {
    B.with(|b| {
        let mut b = b.borrow_mut();
        if let (Some((px, ev)), Some(d)) = (b.step, b.draw_at.take()) {
            b.step = None;
            b.frames.push((px, ev, d.elapsed().as_secs_f32() * 1000.0));
        }
        if !idle || b.frames.is_empty() {
            return;
        }
        let px: f32 = b.frames.iter().map(|f| f.0).sum();
        let mut draw: Vec<f32> = b.frames.iter().map(|f| f.2).collect();
        draw.sort_by(|x, y| x.total_cmp(y));
        let at = |q: f32| draw[((draw.len() - 1) as f32 * q).round() as usize];
        let ev = b.frames.iter().map(|f| f.1).fold(0.0, f32::max);
        // the slowest frames with how far each one moved
        let mut slow: Vec<&(f32, f32, f32)> = b.frames.iter().collect();
        slow.sort_by(|x, y| y.2.total_cmp(&x.2));
        let worst: Vec<String> = slow.iter().take(3).map(|f| format!("{:.1} ms/{:.0} px", f.2, f.0)).collect();
        crate::lib_net::log_line(&format!("scroll bench: {:.0} px in {} frames, draw median {:.1} ms, 90% {:.1}, max {:.1} (slowest {}), event max {:.2} ms",
            px,
            draw.len(),
            at(0.5),
            at(0.9),
            at(1.0),
            worst.join(", "),
            ev
        ));
        *b = Bench::default();
    });
}
