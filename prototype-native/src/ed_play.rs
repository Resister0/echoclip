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

// 21 Dec 2026, a tester: playback stopped every time they moved the play head. A press on the timeline still pauses
// (pieces and handles are dragged on a still picture), but when the press only moved the play head - a click on the
// ruler or a drag of the line - playback goes on from there once the mouse lets go. A press on a piece stays paused.
thread_local! {
    /// was playing at the press, and the press has only moved the play head so far
    static SCRUB: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// the timeline was pressed; `playing` = it was playing just before
pub fn scrub_down(playing: bool) {
    SCRUB.with(|s| s.set(playing));
}

/// each timeline event after it was handled; true = start playing again now
pub fn scrub(kind: &str, on_head: bool) -> bool {
    SCRUB.with(|s| {
        let (keep, play) = scrub_step(s.get(), kind, on_head);
        s.set(keep);
        play
    })
}

fn scrub_step(resume: bool, kind: &str, on_head: bool) -> (bool, bool) {
    match kind {
        "down" | "cdown" | "sdown" | "move" => (resume && on_head, false),
        "up" => (false, resume),
        _ => (resume, false),
    }
}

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

/// Space can just un-pause mpv (no seek): it is paused, not seeking, not at the end, and on the frame the play head is
/// on (within FRAME source seconds). 21 Dec 2026: play always sent an exact seek, the play head ran on its own clock
/// while mpv started and jumped back a little when mpv's position took over.
pub fn resume_in_place(paused: bool, seeking: bool, eof: bool, pos: f64, at: f64) -> bool {
    const FRAME: f64 = 0.02;
    paused && !seeking && !eof && pos.is_finite() && (pos - at).abs() <= FRAME
}

impl crate::editor::Editor {
    /// play() where mpv already shows the play head's frame of the open file: un-pause only. false = seek_out() needed.
    pub fn try_resume(&mut self, m: &crate::mpv::Mpv) -> bool {
        if self.p.segs.is_empty() {
            return false;
        }
        let (i, src, gap) = self.locate(self.t);
        let s = &self.p.segs[i];
        let same = s.src().map(std::path::PathBuf::from) == self.loaded;
        if gap || s.man() || !same {
            return false;
        }
        let at = src.min(s.end - 0.01).max(0.0);
        let ok = resume_in_place(
            m.val("pause").as_deref() == Some("yes"),
            !m.seek_shown() || m.val("seeking").as_deref() == Some("yes"),
            m.val("eof-reached").as_deref() == Some("yes"),
            m.val_f64("time-pos").unwrap_or(f64::NAN),
            at,
        );
        if ok {
            self.cur = i;
            self.gap = false;
            self.seek_at = None;
            crate::ed_speed::to_mpv(m, s.speed, crate::ed_speed::follows(&s.extra));
            m.set("pause", "no");
        }
        ok
    }

    /// tick() right after a jump: true = mpv isn't there yet, so the play head moved on its own clock this frame
    pub fn settling(&mut self, m: &crate::mpv::Mpv, s: &crate::editor::Seg, dt: f64) -> bool {
        let Some(since) = self.seek_at.map(|t| t.elapsed()) else { return false };
        let wait = since < MIN_SETTLE || {
            let r = Reading {
                since,
                // the copy can be a moment old: a jump counts as seeking until mpv showed its picture
                seeking: !m.seek_shown() || m.val("seeking").as_deref() == Some("yes"),
                pos: m.val_f64("time-pos").unwrap_or(f64::NAN),
                want: s.start + (self.t - s.at).max(0.0) * s.speed,
                eof: m.val("eof-reached").as_deref() == Some("yes"),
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

/// an exact frame takes this PC longer than this: moves use keyframes, the exact frame comes when the mouse rests
const EXACT_SLOW_MS: u32 = 250;
/// slow exact seeks in a row before moves switch to keyframes (one cold read or long gap between keyframes isn't the PC)
const SLOW_IN_A_ROW: u8 = 2;
/// quick finished ones in a row before they switch back (a rest seek just after a keyframe is quick on any PC)
const QUICK_IN_A_ROW: u8 = 3;

/// Exact seeks while dragging, or keyframe ones, by how long this PC's exact seeks take. 21 Dec 2026: measured on a
/// 1080p 120 fps clip with keyframes 2 s apart, an exact frame took 85 ms (CPU) to 140 ms (GPU decoding) on a fast PC;
/// weak PCs (Pentium + built-in graphics) take far longer. Starts exact; decided again from each new time.
#[derive(Default)]
pub struct ExactPace {
    slow: bool,
    streak: u8,
    seen: u32,
}

impl ExactPace {
    /// `s` = Mpv::exact_ms(): (count, ms, finished). A cancelled seek only says "at least ms": it counts as slow when
    /// that is already over the limit, else says nothing.
    pub fn note(&mut self, s: (u32, u32, bool)) {
        let (n, ms, finished) = s;
        if n == self.seen {
            return;
        }
        self.seen = n;
        let slow = ms > EXACT_SLOW_MS;
        if !slow && !finished {
            return;
        }
        if slow == self.slow {
            self.streak = 0;
            return;
        }
        self.streak += 1;
        if self.streak >= if self.slow { QUICK_IN_A_ROW } else { SLOW_IN_A_ROW } {
            self.slow = slow;
            self.streak = 0;
            crate::lib_net::log_line(&format!(
                "player: exact frames took {ms} ms here - dragging shows {}",
                if slow { "keyframes while moving, the exact frame when the mouse rests" } else { "exact frames while moving again" }
            ));
        }
    }
    pub fn exact(&self) -> bool {
        !self.slow
    }
}

/// the paced seeker for play head drags (one per editor window, like the player's seek strip). One seek at a time:
/// the next waits for mpv's picture (21 Dec 2026: seeks every 25 ms cancelled each other, the video stood still).
/// Exact frames on every move where this PC decodes them quickly enough, else keyframes and the exact frame when the
/// mouse rests.
pub fn head_seeker(p: Rc<RefCell<crate::Player>>) -> DragSeek {
    let (q, r) = (p.clone(), p.clone());
    // the last position sent as an exact seek: resting there needs no second one
    let exact_at: Rc<std::cell::Cell<Option<f64>>> = Rc::default();
    let ea = exact_at.clone();
    let pace = std::cell::RefCell::new(ExactPace::default());
    DragSeek::with_ready(
        move |t| {
            if let Some(m) = p.borrow().mpv.as_ref() {
                m.drain_events();
                let exact = {
                    let mut pc = pace.borrow_mut();
                    pc.note(m.exact_ms());
                    pc.exact()
                };
                m.seek_sent(exact);
                m.command_async(&["seek", &format!("{t:.3}"), if exact { "absolute+exact" } else { "absolute+keyframes" }]);
                ea.set(exact.then_some(t));
            }
        },
        move || q.try_borrow().map(|pl| pl.mpv.as_ref().is_none_or(|m| m.seek_shown())).unwrap_or(false),
    )
    // holding still: the exact frame there (an exact seek decodes from the keyframe before it; sent without waiting)
    .on_rest(move |t| {
        if exact_at.get() == Some(t) {
            return;
        }
        if let Some(m) = r.borrow().mpv.as_ref() {
            m.seek_sent(true);
            m.command_async(&["seek", &format!("{t:.3}"), "absolute+exact"]);
            exact_at.set(Some(t));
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
                    m.seek_cancelled();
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
    fn letting_go_of_the_play_head_plays_on() {
        // a click on the ruler while playing, a drag of the line, then let go: plays on
        let (r, _) = scrub_step(true, "down", true);
        let (r, _) = scrub_step(r, "move", true);
        assert_eq!(scrub_step(r, "up", false), (false, true));
        // it was paused: stays paused
        let (r, _) = scrub_step(false, "down", true);
        assert_eq!(scrub_step(r, "up", false), (false, false));
        // a press on a piece, or a drag that went onto one: stays paused
        let (r, _) = scrub_step(true, "down", false);
        assert_eq!(scrub_step(r, "up", false), (false, false));
        let (r, _) = scrub_step(true, "down", true);
        let (r, _) = scrub_step(r, "move", false);
        assert_eq!(scrub_step(r, "up", false), (false, false));
        // other events (hover, wheel) change nothing
        assert_eq!(scrub_step(true, "hover", false), (true, false));
    }

    #[test]
    fn space_just_unpauses_when_mpv_shows_the_play_heads_frame() {
        assert!(resume_in_place(true, false, false, 4.210, 4.200), "paused on that frame: un-pause, no seek");
        assert!(!resume_in_place(true, false, false, 3.0, 4.2), "elsewhere: seek first");
        assert!(!resume_in_place(true, true, false, 4.2, 4.2), "still seeking: seek again");
        assert!(!resume_in_place(true, false, true, 4.2, 4.2), "at the end of the file: seek");
        assert!(!resume_in_place(false, false, false, 4.2, 4.2), "already playing (state unknown): seek");
        assert!(!resume_in_place(true, false, false, f64::NAN, 4.2));
    }

    #[test]
    fn exact_frames_while_dragging_only_where_they_are_quick() {
        let mut p = ExactPace::default();
        assert!(p.exact(), "nothing measured yet: try exact");
        p.note((1, 140, true));
        assert!(p.exact(), "a fast PC (85-140 ms measured): exact on every move");
        p.note((2, 600, true));
        assert!(p.exact(), "one slow seek (a cold read) isn't the PC");
        p.note((2, 600, true));
        assert!(p.exact(), "the same time read again counts once");
        p.note((3, 120, false));
        assert!(p.exact(), "a quick cancelled seek says nothing");
        p.note((4, 700, false));
        assert!(!p.exact(), "a cancelled one already over the limit is slow: two in a row = keyframes");
        p.note((5, 20, true));
        p.note((6, 30, true));
        assert!(!p.exact(), "a rest just after a keyframe is quick on any PC: not enough to switch back");
        p.note((7, 25, true));
        assert!(p.exact(), "three quick ones in a row: exact again");
    }

    #[test]
    fn a_stale_seeking_value_right_after_a_jump_is_not_trusted() {
        // the copy (mpv_watch) can still say "not seeking" and show the old spot just after the jump: the old spot is
        // far from the play head, so it doesn't count
        assert!(!settled(&r(200, false, 40.0, 5.2, false)));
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
