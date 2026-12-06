//! Editor playback: when mpv's position can be trusted again after a jump, and where a play head drag seeks to.
//!
//! 6 Dec 2026, two editor bugs from a tester:
//! - Space sometimes jumped to the end. play() sends an exact seek, and 160 ms later tick() read mpv's position. On a
//!   long clip (1440p, keyframes far apart) the exact seek takes longer than that, so tick() still saw the old
//!   position, or "eof-reached" from when the clip last played to its end, and went to the next piece / the end.
//!   Now a reading counts only once mpv has stopped seeking and the position is near where the play head is.
//! - Dragging the red play head lagged: every mouse move sent a blocking seek plus speed / pause sets on the UI
//!   thread. The drag now seeks like the player's seek strip (pl_seek.rs): paced, without waiting for mpv, and only
//!   when the piece under the play head is in the file mpv has open. Letting go still sends one exact seek.
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use crate::pl_seek::DragSeek;

/// a jump always gets this long before mpv's position is read (the old fixed wait)
pub const MIN_SETTLE: Duration = Duration::from_millis(160);
/// after this, mpv's position counts whatever it says (a seek that never finishes mustn't stop the clock for good)
pub const MAX_SETTLE: Duration = Duration::from_millis(2000);
/// further from the play head than this (source seconds) = still the position from before the jump
const FAR: f64 = 1.5;

/// What tick() reads from mpv right after a jump.
pub struct Reading {
    /// time since the jump was sent
    pub since: Duration,
    /// mpv's "seeking" says yes
    pub seeking: bool,
    /// mpv's time-pos
    pub pos: f64,
    /// where the play head says the source should be
    pub want: f64,
    /// mpv's "eof-reached" says yes
    pub eof: bool,
    /// the source end of the piece that plays
    pub end: f64,
}

/// true = mpv's position and end-of-file can be used; false = keep the play head's own clock running a bit longer
pub fn settled(r: &Reading) -> bool {
    if r.since < MIN_SETTLE {
        return false;
    }
    if r.since >= MAX_SETTLE {
        return true;
    }
    if r.seeking {
        return false;
    }
    if !r.pos.is_finite() || (r.pos - r.want).abs() > FAR {
        return false;
    }
    // end of file left over from the last time the clip played to its end, while the play head is far from it
    !(r.eof && r.pos < r.end - FAR)
}

/// Where a play head drag seeks: Some(source seconds) = a quick seek in the file mpv has open; None = the piece is a
/// gap or from another file, so the normal seek (which may load that file) has to run.
pub fn drag_target(gap: bool, same_file: bool, src: f64) -> Option<f64> {
    (!gap && same_file && src.is_finite()).then_some(src.max(0.0))
}

impl crate::editor::Editor {
    /// tick() right after a jump: true = mpv isn't there yet, so the play head moved on its own clock this frame
    pub fn settling(&mut self, m: &crate::mpv::Mpv, s: &crate::editor::Seg, dt: f64) -> bool {
        let Some(since) = self.seek_at.map(|t| t.elapsed()) else { return false };
        let wait = since < MIN_SETTLE || {
            let r = Reading {
                since,
                seeking: m.get("seeking").as_deref() == Some("yes"),
                pos: m.get_f64("time-pos").unwrap_or(f64::NAN),
                want: s.start + (self.t - s.at).max(0.0) * s.speed,
                eof: m.get("eof-reached").as_deref() == Some("yes"),
                end: s.end,
            };
            !settled(&r)
        };
        if wait {
            self.t = (self.t + dt).min(s.at + s.len());
        } else {
            self.seek_at = None;
        }
        wait
    }

    /// The play head is being dragged to self.t: Some(source seconds) = seek there quickly (the piece's file is open),
    /// None = run seek_out() instead.
    pub fn head_drag_src(&mut self) -> Option<f64> {
        if self.p.segs.is_empty() {
            return None;
        }
        self.t = self.t.clamp(0.0, self.total());
        let (i, src, gap) = self.locate(self.t);
        let s = &self.p.segs[i];
        let same = s.src().map(std::path::PathBuf::from) == self.loaded;
        let r = drag_target(gap, same, src.min(s.end - 0.01));
        if r.is_some() {
            self.cur = i;
            self.gap = gap;
        }
        r
    }
}

/// the paced seeker for play head drags (one per editor window, like the player's seek strip)
pub fn head_seeker(p: Rc<RefCell<crate::Player>>) -> DragSeek {
    DragSeek::new(move |t| {
        if let Some(m) = p.borrow().mpv.as_ref() {
            m.command_async(&["seek", &format!("{t:.3}"), "absolute+keyframes"]);
        }
    })
}

/// After a timeline mouse event (`sk` = it wants a seek). true = the play head is being dragged: only the clock has to
/// be updated on screen. Otherwise the normal seek runs (exact, also on letting go of the play head).
pub fn head_moved(ds: &DragSeek, p: &Rc<RefCell<crate::Player>>, e: &mut crate::editor::Editor, kind: &str, sk: bool) -> bool {
    let head = matches!(e.drag, Some(crate::editor::Drag::Head)) && kind == "move";
    if sk {
        match if head { e.head_drag_src() } else { None } {
            Some(src) => ds.drag(src),
            None => {
                ds.end();
                if let Some(m) = p.borrow().mpv.as_ref() {
                    e.seek_out(m, !head);
                }
            }
        }
    }
    head
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(ms: u64, seeking: bool, pos: f64, want: f64, eof: bool) -> Reading {
        Reading { since: Duration::from_millis(ms), seeking, pos, want, eof, end: 60.0 }
    }

    #[test]
    fn space_after_the_clip_ended_does_not_jump_to_the_end() {
        // the clip played to its end (eof, pos 60), the play head was moved to 5 s and Space pressed:
        // mpv still seeks at 200 ms and reports the old end
        assert!(!settled(&r(200, true, 60.0, 5.2, true)));
        // seek done, but the old end-of-file is still set and the old position not yet replaced
        assert!(!settled(&r(300, false, 59.99, 5.3, true)));
        // eof still set although the position is right: not the real end
        assert!(!settled(&r(300, false, 5.3, 5.3, true)));
        // mpv is there: counts
        assert!(settled(&r(320, false, 5.31, 5.32, false)));
    }

    #[test]
    fn the_real_end_still_counts() {
        // played up to the end of the piece: eof near the end is real
        assert!(settled(&r(900, false, 59.98, 59.9, true)));
    }

    #[test]
    fn waits_at_least_the_old_time_and_gives_up_waiting_later() {
        assert!(!settled(&r(100, false, 5.0, 5.0, false)));
        assert!(settled(&r(160, false, 5.0, 5.0, false)));
        // a seek that hangs: after 2 s mpv counts again, so the clock can't stall forever
        assert!(settled(&r(2000, true, 60.0, 5.0, true)));
        assert!(!settled(&r(1999, true, 60.0, 5.0, true)));
        assert!(!settled(&r(500, false, f64::NAN, 5.0, false)));
    }

    #[test]
    fn a_drag_seeks_quickly_only_inside_the_open_file() {
        assert_eq!(drag_target(false, true, 12.5), Some(12.5));
        assert_eq!(drag_target(false, true, -0.2), Some(0.0));
        assert_eq!(drag_target(true, true, 12.5), None);
        assert_eq!(drag_target(false, false, 12.5), None);
        assert_eq!(drag_target(false, true, f64::NAN), None);
    }

    #[test]
    fn head_drag_uses_the_piece_under_the_play_head() {
        use crate::editor::Editor;
        let mut e = Editor::new("/x/clip.mp4".into(), "clip".into(), 60.0, 64, 64);
        let mut b = e.p.segs[0].clone();
        (e.p.segs[0].start, e.p.segs[0].end, e.p.segs[0].at) = (10.0, 20.0, 0.0);
        (b.start, b.end, b.at) = (40.0, 50.0, 12.0);
        e.p.segs.push(b);
        e.t = 3.0;
        assert_eq!(e.head_drag_src(), Some(13.0));
        // in the gap between the pieces: the normal seek
        e.t = 11.0;
        assert_eq!(e.head_drag_src(), None);
        e.t = 14.0;
        assert_eq!(e.head_drag_src(), Some(42.0));
        assert_eq!(e.cur, 1);
        // at / past the end: the normal seek (it shows the last frame)
        e.t = 99.0;
        assert_eq!(e.head_drag_src(), None);
        assert_eq!(e.t, 22.0);
    }
}
