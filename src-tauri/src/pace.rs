//! The Windows capture loop (gpucap.rs) works against a clock: frame n is due n / fps after the start. When a game keeps
//! the graphics card busy it falls behind, and it used to make up for every frame it missed as soon as the card was
//! free: up to 280 frames a second for minutes, nearly all the same picture again, on a PC that was already short of
//! time (a GTX 1660 Super in Rust, Dec 2026: 216 frames/s in one clip, saves took 25-41 s). Pictures that were never
//! taken can't be made up for. So the clock moves on instead. Tests run everywhere.

/// How many frames the clock skips when the loop is `lag` frames behind. Frames that carry their own time (framepipe.rs)
/// need no filling up at all; the bare stream's times are worked out from the arrival (steady_ts), which is used to a
/// short catch-up, so there only a second or more is left out.
pub fn skip(lag: u64, fps: u32, timed: bool) -> u64 {
    if lag > if timed { 2 } else { fps as u64 } { lag } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::skip;

    /// the loop of gpucap.rs on a made-up clock: `cost(t)` = ms one frame takes at that moment; the frames sent in
    /// each second
    fn run(secs: usize, timed: Option<bool>, cost: impl Fn(f64) -> f64) -> Vec<usize> {
        let (fps, frame) = (60u32, 1000.0 / 60.0);
        let (mut now, mut due, mut out) = (0.0f64, 0.0f64, vec![0; secs]);
        while now < secs as f64 * 1000.0 {
            now = now.max(due);
            let lag = ((now - due) / frame) as u64;
            due += frame * timed.map_or(0, |t| skip(lag, fps, t)) as f64;
            if let Some(s) = out.get_mut((now / 1000.0) as usize) { *s += 1; }
            now += cost(now);
            due += frame;
        }
        out
    }

    /// a game that fills the card for 60 s (43 ms a frame), then 3.5 ms a frame again
    #[test]
    fn no_burst_after_a_busy_stretch() {
        let busy = |t: f64| if t < 60_000.0 { 43.0 } else { 3.5 };
        let old = run(80, None, busy);
        assert!(old[65] > 250, "the old way: {} frames in one second", old[65]);
        for timed in [true, false] {
            let new = run(80, Some(timed), busy);
            assert!(new[10] >= 22, "as many as the card gives while it is busy: {}", new[10]);
            // the second it gets free may still make up for what is too little to skip
            assert!(new[60] <= if timed { 64 } else { 121 }, "{}", new[60]);
            assert!(new[62..].iter().all(|&n| (59..=61).contains(&n)), "{:?}", &new[60..]);
        }
    }

    #[test]
    fn a_card_that_keeps_up_loses_nothing() {
        assert!(run(30, Some(true), |_| 4.0)[1..].iter().all(|&n| (59..=61).contains(&n)));
        assert_eq!(skip(2, 60, true), 0); // a short hiccup is still made up for
        assert_eq!(skip(60, 60, false), 0);
        assert_eq!(skip(3, 60, true), 3);
    }
}
