//! Where the frame stands that the video is cut to (its shape: ed_shape.rs). The edit has one place (`Proj::vertical`, the
//! middle of the frame as a share of the picture's width, or of its height for a frame that moves up and down); a piece can have its own (`Seg.extra["vx"]`, "vy" for up and down, 22 Dec 2026), so a cut to something at the side doesn't
//! need the whole video moved there. A piece without one follows the edit's, so older edits come out as before. Across a
//! transition the frame glides from one place to the next, in the preview and in the export by the same steps.
//! 22 Dec 2026: finding the action from the movement in small pictures of the clip was tried and left out. In Minecraft,
//! FiveM and CS2 clips the camera moves everything, and what is left over is spread over most of the picture: its middle
//! wandered up to a sixth of the width while the player stayed in the centre.
use crate::editor::{Editor, Seg};
use serde_json::json;

/// the frame goes to another place: from `t0` to `t1` (the same moment = at once), by `by` of the width
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step { pub t0: f64, pub t1: f64, pub by: f64 }

/// the frame's way through the video: where it starts, and its steps (output time)
#[derive(Clone, Debug, PartialEq)]
pub struct Way { pub start: f64, pub steps: Vec<Step> }

impl Way {
    pub fn still(place: f64) -> Way { Way { start: place, steps: vec![] } }

    /// the place at `t` seconds
    pub fn at(&self, t: f64) -> f64 {
        self.start + self.steps.iter().map(|s| s.by * if s.t1 - s.t0 < 0.001 { f64::from(t >= s.t0) } else { ((t - s.t0) / (s.t1 - s.t0)).clamp(0.0, 1.0) }).sum::<f64>()
    }

    /// ffmpeg's crop filter: a part `cw` by `ch` of a picture `w` by `h`. The way goes across, or down when the part is as
    /// wide as the picture.
    pub fn crop(&self, (w, h): (u32, u32), (cw, ch): (u32, u32)) -> String {
        let down = cw == w && ch < h;
        let (all, part) = if down { (h as f64, ch as f64) } else { (w as f64, cw as f64) };
        let room = (all - part).max(0.0);
        if self.steps.is_empty() {
            let x = (self.start.clamp(0.0, 1.0) * all - part / 2.0).clamp(0.0, room).round() as u32 / 2 * 2;
            return if down { format!("crop={cw}:{ch}:0:{x}") } else { format!("crop={cw}:{ch}:{x}:0") };
        }
        let mut x = format!("{:.2}", self.start * all - part / 2.0);
        for s in &self.steps {
            let by = s.by * all;
            // half a frame early for a cut, so the frame it falls on has the new place whatever the rounding
            x += &if s.t1 - s.t0 < 0.001 { format!("+({by:.2})*gte(t\\,{:.4})", s.t0 - 0.004) } else { format!("+({by:.2})*clip((t-{:.4})/{:.4}\\,0\\,1)", s.t0, s.t1 - s.t0) };
        }
        // exact: to the pixel, else a slow glide goes in steps of two
        let x = format!("'clip({x}\\,0\\,{room})'");
        let (x, y) = if down { ("0", x.as_str()) } else { (x.as_str(), "0") };
        format!("crop=w={cw}:h={ch}:x={x}:y={y}:exact=1")
    }
}

/// where a piece keeps its own place. Across and down apart: a place at the right isn't one at the bottom, also in a piece that
/// was copied or laid aside before the shape changed.
fn key(down: bool) -> &'static str { if down { "vy" } else { "vx" } }

/// a piece's own place, for a frame that goes across or `down`
pub fn own(s: &Seg, down: bool) -> Option<f64> { s.extra.get(key(down)).and_then(|v| v.as_f64()).filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0)) }

impl Editor {
    /// the frame's way through the whole edit when the edit's place is `all`
    pub fn way(&self, all: f64) -> Way {
        let (segs, down) = (&self.p.segs, self.down());
        if self.p.vertical.is_none() || segs.iter().all(|s| own(s, down).is_none()) { return Way::still(all); }
        let place = |s: &Seg| own(s, down).unwrap_or(all);
        let mut w = Way::still(segs.first().map_or(all, place));
        for (a, b) in segs.iter().zip(segs.iter().skip(1)) {
            let by = place(b) - place(a);
            if by.abs() < 1e-4 { continue; }
            // as long as the export's transition (none = a cut, also where there's a gap between the two)
            let td = if b.tr().is_empty() || b.at - a.at - a.len() > 0.02 { 0.0 } else { b.td().max(0.1).min(a.len() / 2.0).min(b.len() / 2.0).min(3.0) };
            w.steps.push(Step { t0: b.at, t1: b.at + td, by });
        }
        w
    }

    /// the frame's place at the play head; None = nothing is cut
    pub fn place(&self) -> Option<f64> { self.p.vertical.map(|v| self.way(v).at(self.t)) }

    /// the piece at the play head has its own place
    fn own_here(&self) -> bool { !self.gap && self.p.segs.get(self.cur).is_some_and(|s| own(s, self.down()).is_some()) }

    /// a place the frame can really stand at. Dragged on past the edge it kept the way it went too far, and the next drag back did
    /// nothing until that was used up.
    pub fn within(&self, v: f64) -> f64 {
        let half = self.cut_shape().map_or(0.0, |s| { let r = s.ratio() / self.own_ratio(); r.min(1.0 / r) / 2.0 });
        v.clamp(half, 1.0 - half)
    }

    /// the frame was dragged or centred: that piece's own place, else the whole edit's
    pub fn set_place(&mut self, v: f64) {
        let v = self.within(v);
        let k = key(self.down());
        if self.own_here() { self.p.segs[self.cur].extra.insert(k.into(), json!(v)); } else { self.p.vertical = Some(v); }
    }

    /// the selected piece: Some(it has its own place) when that can be chosen (a frame, more than one piece)
    pub fn own_choice(&self) -> Option<bool> {
        self.sel_seg().filter(|_| self.p.vertical.is_some() && self.p.segs.len() > 1).map(|i| own(&self.p.segs[i], self.down()).is_some())
    }

    /// the switch in the piece's panel: its own place, starting where the frame is, or the edit's again. The play head goes
    /// into the piece when it's somewhere else: the frame on the video is always the one at the play head.
    pub fn choose_own(&mut self, on: bool) {
        let (Some(i), Some(v)) = (self.sel_seg(), self.p.vertical) else { return };
        let k = key(self.down());
        let s = &mut self.p.segs[i];
        if !on { s.extra.remove(k); return; }
        s.extra.insert(k.into(), json!(v));
        let (at, end) = (s.at, s.at + s.len());
        if self.t < at || self.t >= end { self.t = at + 0.05f64.min((end - at) / 2.0); }
        self.cur = i;
        self.gap = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// three pieces of 4 s: the edit's place 0.5, the second its own at 0.2 with a 1 s fade into it, a cut to the third
    fn ed() -> Editor {
        let mut e = Editor::new("/c/a.mp4".into(), "a".into(), 60.0, 1920, 1080);
        e.p.vertical = Some(0.5);
        e.p.segs = vec![Seg::new(0.0, 4.0, 0.0), Seg::new(10.0, 14.0, 4.0), Seg::new(20.0, 24.0, 8.0)];
        e.p.segs[1].extra = json!({"vx": 0.2, "tr": "fade", "td": 1.0}).as_object().cloned().unwrap();
        e
    }

    #[test]
    fn without_own_places_nothing_changes() {
        let mut e = ed();
        e.p.segs[1].extra.remove("vx");
        assert_eq!(e.way(0.5), Way::still(0.5));
        assert_eq!(e.way(0.5).crop((1920, 1080), (606, 1080)), "crop=606:1080:656:0", "the filter it always was");
        assert_eq!(Way::still(0.0).crop((1920, 1080), (606, 1080)), "crop=606:1080:0:0");
        assert_eq!(Way::still(1.0).crop((1920, 1080), (606, 1080)), "crop=606:1080:1314:0");
        // 9:16 off (the TikTok preset then takes the middle): own places from before don't count
        let mut e = ed();
        e.p.vertical = None;
        assert_eq!(e.way(0.5), Way::still(0.5));
        assert_eq!(e.place(), None);
    }

    #[test]
    fn it_glides_over_a_fade_and_jumps_at_a_cut() {
        let e = ed();
        let w = e.way(0.5);
        for (t, x) in [(0.0, 0.5), (3.99, 0.5), (4.5, 0.35), (5.0, 0.2), (7.99, 0.2), (8.0, 0.5), (11.0, 0.5)] {
            assert!((w.at(t) - x).abs() < 1e-6, "{t}: {}", w.at(t));
        }
        let c = w.crop((1920, 1080), (606, 1080));
        assert!(c.contains("clip((t-4.0000)/1.0000\\,0\\,1)") && c.contains("gte(t\\,7.9960)") && c.contains("exact=1"), "{c}");
        // a gap before the piece: no transition there in the export either
        let mut e = ed();
        e.p.segs[1].at = 4.5;
        assert_eq!(e.way(0.5).steps[0].t1, 4.5);
    }

    #[test]
    fn dragging_moves_the_piece_that_has_its_own() {
        let mut e = ed();
        (e.t, e.cur) = (1.0, 0);
        e.set_place(0.7);
        assert_eq!((e.p.vertical, own(&e.p.segs[1], false)), (Some(0.7), Some(0.2)));
        (e.t, e.cur) = (6.0, 1);
        assert_eq!(e.place(), Some(0.2));
        e.set_place(1.4);
        // as far right as the frame goes: half of it is left and right of its middle
        assert_eq!((e.p.vertical, own(&e.p.segs[1], false)), (Some(0.7), Some(1.0 - 81.0 / 512.0)));
    }

    #[test]
    fn the_switch_gives_a_piece_its_own_and_takes_it_back() {
        let mut e = ed();
        assert_eq!(e.own_choice(), None, "nothing selected");
        e.sel = Some(crate::editor::Sel::Seg(2));
        assert_eq!(e.own_choice(), Some(false));
        e.t = 1.0;
        e.choose_own(true);
        assert_eq!(e.own_choice(), Some(true));
        assert!(e.cur == 2 && e.t > 8.0 && e.t < 8.1, "the play head is in it, so its frame shows");
        assert_eq!(e.way(0.5).steps.len(), 2, "the same place as before: no step into it");
        let back = crate::editor::Proj::from_state(&e.p.state_json(), 60.0);
        assert_eq!(own(&back.segs[2], false), Some(0.5));
        e.choose_own(false);
        assert_eq!(e.own_choice(), Some(false));
        e.p.segs.truncate(1);
        e.sel = Some(crate::editor::Sel::Seg(0));
        assert_eq!(e.own_choice(), None, "one piece: the edit's place is its place");
    }
}
