//! The player's play line while a clip plays: set from mpv's own copy of its position every frame (mpv_watch.rs), so
//! it starts moving when the clip really starts and never steps back. 21 Dec 2026: between the player's 250 ms updates
//! the line glided to where it guessed the clip would be next; right after Space mpv hadn't started yet, so the line
//! ran ahead and then stepped back. Reading mpv every frame was too slow before the copy (each read waited for mpv).
use std::time::Duration;

/// about once a frame
pub const EVERY: Duration = Duration::from_millis(16);

/// where the line goes (0..1); None = leave it
pub fn line(pos: Option<f64>, dur: Option<f64>) -> Option<f32> {
    let (p, d) = (pos?, dur?);
    (d > 0.0 && p.is_finite()).then(|| (p / d).clamp(0.0, 1.0) as f32)
}

/// mpv plays and nothing else moves the line now (paused, dragging, seeking or opening are the player tick's and the
/// drags' business): where the line goes
pub fn playing_line(m: &crate::mpv::Mpv) -> Option<f32> {
    if !m.seek_shown() || m.opening() || m.val("pause").as_deref() != Some("no") || m.val("eof-reached").as_deref() == Some("yes") {
        return None;
    }
    line(m.val_f64("time-pos"), m.val_f64("duration"))
}

/// Has the line moved a pixel? `wide` = real pixels from one end to the other. In a 5 minute clip that is 4 times a second, and the window
/// was drawn 60 times (24 Dec 2026). I / O take the exact place (`Play.progress`), only the drawing waits for the pixel.
pub fn seen(drawn: f32, now: f32, wide: f32) -> bool {
    ((now - drawn) * wide).abs() >= 1.0
}

/// the line goes there: the exact place and the one that is drawn
pub fn put(p: &crate::Play, f: f32) {
    p.set_progress(f);
    p.set_line(f);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_is_drawn_when_it_moves_a_pixel() {
        // 1200 pixels, a 300 s clip: a quarter of a second is one of them
        assert!(!seen(0.5, 0.5 + 0.2 / 300.0, 1200.0));
        assert!(seen(0.5, 0.5 + 0.26 / 300.0, 1200.0));
        assert!(seen(0.5, 0.1, 1200.0), "back as well");
        // a short clip goes on moving with nearly every picture
        assert!(seen(0.0, 0.016 / 10.0, 1200.0));
    }

    #[test]
    fn the_line_is_where_mpv_is_and_never_a_guess() {
        assert_eq!(line(Some(5.0), Some(10.0)), Some(0.5));
        assert_eq!(line(Some(12.0), Some(10.0)), Some(1.0));
        assert_eq!(line(None, Some(10.0)), None, "no position yet: leave the line");
        assert_eq!(line(Some(1.0), Some(0.0)), None);
        assert_eq!(line(Some(f64::NAN), Some(10.0)), None);
    }
}
