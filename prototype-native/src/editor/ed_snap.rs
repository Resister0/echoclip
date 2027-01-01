//! Editor stage: smart guides, snapping and the Centre buttons (6 Dec 2026, asked for by a tester who makes 9:16
//! Shorts and had to eyeball everything).
//!
//! While a text, box, layer or the frame (ed_shape.rs) is dragged on the video, its left edge, middle or right edge (and top,
//! middle, bottom) sticks to the middle and edges of the frame / picture and of the other things on screen when it
//! comes within a few pixels; a thin magenta line shows what it stuck to. Alt held = placed freely, no snapping (texts
//! already worked that way). The Centre buttons put the selected thing, or the frame, in the middle at once.
use crate::editor::{Editor, Sel};

/// how close (in screen pixels, before the window's scale) a thing has to come to snap
pub const TOL_PX: f64 = 6.0;

/// One axis: the dragged thing spans lo..hi. The target nearest to its middle, start or end within `tol`:
/// Some((shift to add, where the guide line goes)). The middle wins a tie, so centring is the easiest to hit.
pub fn snap_axis(lo: f64, hi: f64, targets: &[f64], tol: f64) -> Option<(f64, f64)> {
    let mid = (lo + hi) / 2.0;
    let mut best: Option<(f64, f64)> = None;
    for e in [mid, lo, hi] {
        for &t in targets.iter().filter(|t| t.is_finite()) {
            let d = t - e;
            if d.abs() <= tol && best.is_none_or(|(b, _)| d.abs() < b.abs()) {
                best = Some((d, t));
            }
        }
    }
    best
}

/// Which way the Centre buttons centre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Both,
    Across,
    UpDown,
}

impl Align {
    pub fn parse(s: &str) -> Option<Align> {
        match s {
            "both" => Some(Align::Both),
            "across" => Some(Align::Across),
            "updown" => Some(Align::UpDown),
            _ => None,
        }
    }
    fn x(self) -> bool {
        self != Align::UpDown
    }
    fn y(self) -> bool {
        self != Align::Across
    }
}

impl Editor {
    /// a text's own box on the video, without the padding of its selection frame
    fn text_box(&self, i: usize) -> (f64, f64, f64, f64) {
        let (x, y, w, h) = self.text_rect(&self.p.texts[i]);
        let pad = 6.0 * self.geo.sf;
        (x + pad, y + pad, (w - 2.0 * pad).max(0.0), (h - 2.0 * pad).max(0.0))
    }

    /// Lines a dragged thing can stick to (OSD px): the frame's (or with `frame` false the picture's) edges and middle,
    /// and the edges and middles of everything else on screen now.
    pub fn snap_targets(&self, skip: Option<Sel>, frame: bool) -> (Vec<f64>, Vec<f64>) {
        let g = self.geo;
        let (fx, fy, fw, fh) = self.frame();
        let mut xs = vec![g.cx, g.cx + g.cw / 2.0, g.cx + g.cw];
        let mut ys = vec![g.cy, g.cy + g.ch / 2.0, g.cy + g.ch];
        if frame && self.p.vertical.is_some() {
            xs.extend([fx, fx + fw / 2.0, fx + fw]);
            ys.extend([fy, fy + fh / 2.0, fy + fh]);
        }
        let mut add = |(x, y, w, h): (f64, f64, f64, f64)| {
            xs.extend([x, x + w / 2.0, x + w]);
            ys.extend([y, y + h / 2.0, y + h]);
        };
        for (i, t) in self.p.texts.iter().enumerate() {
            let on = self.t >= t.start && self.t <= t.end && !t.cap && !(t.text.trim().is_empty() && t.words.is_empty());
            if on && skip != Some(Sel::Txt(i)) {
                add(self.text_box(i));
            }
        }
        for (i, b) in self.p.boxes.iter().enumerate() {
            if self.t >= b.start && self.t <= b.end && b.kind != "zoom" && skip != Some(Sel::Box(i)) {
                add(self.box_rect(b));
            }
        }
        for (i, o) in self.p.over.iter().enumerate() {
            if self.layer_on(o) && skip != Some(Sel::Ov(i)) {
                add(self.layer_rect(o));
            }
        }
        (xs, ys)
    }

    /// The thing `skip` (its rectangle `r`, OSD px) is being dragged: how far to shift it (px) so it sticks, and the
    /// guide lines to draw. Nothing with Alt held or before the video has a size.
    pub fn snap_rect(&mut self, r: (f64, f64, f64, f64), skip: Option<Sel>, frame: bool, axes: (bool, bool)) -> (f64, f64) {
        self.guides.clear();
        if self.snap_free || self.geo.cw <= 0.0 || self.geo.ch <= 0.0 {
            return (0.0, 0.0);
        }
        let tol = TOL_PX * self.geo.sf.max(1.0);
        let (xs, ys) = self.snap_targets(skip, frame);
        let mut d = (0.0, 0.0);
        if axes.0 {
            if let Some((s, at)) = snap_axis(r.0, r.0 + r.2, &xs, tol) {
                d.0 = s;
                self.guides.push((true, at));
            }
        }
        if axes.1 {
            if let Some((s, at)) = snap_axis(r.1, r.1 + r.3, &ys, tol) {
                d.1 = s;
                self.guides.push((false, at));
            }
        }
        d
    }

    /// after a text moved by dragging: snap it (one text only; a group moves as it is)
    pub fn snap_text(&mut self, i: usize) {
        if i >= self.p.texts.len() {
            return;
        }
        let (_, _, fw, fh) = self.frame();
        let (dx, dy) = self.snap_rect(self.text_box(i), Some(Sel::Txt(i)), true, (true, true));
        let t = &mut self.p.texts[i];
        t.x = (t.x + dx / fw.max(1.0)).clamp(0.0, 1.0);
        t.y = (t.y + dy / fh.max(1.0)).clamp(0.0, 1.0);
    }

    /// after a box moved by dragging
    pub fn snap_box(&mut self, i: usize) {
        let Some(b) = self.p.boxes.get(i) else { return };
        let (dx, dy) = self.snap_rect(self.box_rect(b), Some(Sel::Box(i)), true, (true, true));
        let (cw, ch) = (self.geo.cw.max(1.0), self.geo.ch.max(1.0));
        let b = &mut self.p.boxes[i];
        b.x = crate::edmath::safe_clamp(b.x + dx / cw, b.w / 2.0, 1.0 - b.w / 2.0);
        b.y = crate::edmath::safe_clamp(b.y + dy / ch, b.h / 2.0, 1.0 - b.h / 2.0);
    }

    /// after a layer moved by dragging
    pub fn snap_layer(&mut self, i: usize) {
        let Some(o) = self.p.over.get(i) else { return };
        let (dx, dy) = self.snap_rect(self.layer_rect(o), Some(Sel::Ov(i)), true, (true, true));
        let (cw, ch) = (self.geo.cw.max(1.0), self.geo.ch.max(1.0));
        let o = &mut self.p.over[i];
        o.x = (o.x + dx / cw).clamp(0.0, 1.0);
        o.y = (o.y + dy / ch).clamp(0.0, 1.0);
    }

    /// after the frame moved: it sticks to the picture's middle and to the things on screen (a crosshair layer...)
    pub fn snap_frame(&mut self) {
        let Some(v) = self.place() else { return };
        let Some(r) = self.crop_px() else { return };
        let (dx, dy) = self.snap_rect(r, None, false, (!self.down(), self.down()));
        let (by, all) = self.along(dx, dy);
        self.set_place(v + by / all);
    }

    /// "align:<both|across|updown>" from the Centre buttons: Some(message) when there's nothing to centre
    pub fn align_cmd(&mut self, cmd: &str) -> Option<&'static str> {
        let how = Align::parse(cmd.strip_prefix("align:")?)?;
        (!self.align(how)).then_some("Select a text, box or layer to centre it")
    }

    /// a press on the video: Alt held = no snapping for this drag
    pub fn snap_start(&mut self, free: bool) {
        self.snap_free = free;
        self.guides.clear();
    }

    /// the drag ended: true = guides were showing (the overlay has to be drawn again without them)
    pub fn snap_end(&mut self) -> bool {
        let had = !self.guides.is_empty();
        self.guides.clear();
        had
    }

    /// texts moved by dragging: one text snaps (Alt: placed freely), a group of them moves as it is. The old rule only
    /// snapped one text to the middle across.
    pub fn snap_texts(&mut self, starts: &[(usize, f64, f64)], free: bool) {
        match starts {
            [(i, ..)] if !free => self.snap_text(*i),
            _ => self.guides.clear(),
        }
    }

    /// the guide lines for the overlay: thin magenta lines across the picture
    pub fn guide_events(&self) -> Vec<String> {
        let g = self.geo;
        // across everything shown: the clip, and beside it the finished 9:16 picture with the webcam on top
        let (top, tall, wide) = g.out.map_or((g.cy, g.ch, g.cw), |o| (o.1, o.3, o.0 + o.2 - g.cx));
        let th = g.sf.max(1.0);
        let line = |x: f64, y: f64, w: f64, h: f64| format!("{{\\an7\\pos({x:.1},{y:.1})\\p1\\bord0\\shad0\\1c&HD63DFF&\\1a&H00&}}m 0 0 l {w:.1} 0 {w:.1} {h:.1} 0 {h:.1}{{\\p0}}");
        self.guides.iter().map(|&(vert, at)| if vert { line(at - th / 2.0, top, th, tall) } else { line(g.cx, at - th / 2.0, wide, th) }).collect()
    }

    /// The Centre buttons: the selected text / box / layer goes to the middle of the frame (the one the video
    /// is cut to, when there is one); nothing selected = that frame to the middle of the picture. false = nothing to centre.
    pub fn align(&mut self, how: Align) -> bool {
        let g = self.geo;
        let (fx, fy, fw, fh) = self.crop_px().unwrap_or((g.cx, g.cy, g.cw, g.ch));
        // the frame's middle as a share of the picture (boxes and layers are placed on the whole picture)
        let mid = |at: f64, all: f64| if all > 0.0 { (at / all).clamp(0.0, 1.0) } else { 0.5 };
        let (mid_x, mid_y) = (mid(fx + fw / 2.0 - g.cx, g.cw), mid(fy + fh / 2.0 - g.cy, g.ch));
        if let Some(i) = self.sel_txt().filter(|&i| !self.p.texts[i].cap) {
            self.push_hist();
            let t = &mut self.p.texts[i];
            if how.x() {
                t.x = 0.5;
            }
            if how.y() {
                t.y = 0.5;
            }
            return true;
        }
        if let Some(i) = self.sel_box() {
            self.push_hist();
            let b = &mut self.p.boxes[i];
            if how.x() {
                b.x = crate::edmath::safe_clamp(mid_x, b.w / 2.0, 1.0 - b.w / 2.0);
            }
            if how.y() {
                b.y = crate::edmath::safe_clamp(mid_y, b.h / 2.0, 1.0 - b.h / 2.0);
            }
            return true;
        }
        if let Some(i) = self.sel_ov() {
            self.push_hist();
            let o = &mut self.p.over[i];
            if how.x() {
                o.x = mid_x;
            }
            if how.y() {
                o.y = mid_y;
            }
            return true;
        }
        if self.p.vertical.is_some() && if self.down() { how.y() } else { how.x() } {
            self.push_hist();
            self.set_place(0.5);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Geo;

    #[test]
    fn snaps_to_the_nearest_line_middle_first() {
        // a 100 px wide thing at 395..495 (middle 445): the line at 448 is 3 px from its middle
        assert_eq!(snap_axis(395.0, 495.0, &[448.0, 900.0], 6.0), Some((3.0, 448.0)));
        // its left edge 2 px from a line beats its middle 5 px from another
        assert_eq!(snap_axis(398.0, 498.0, &[400.0, 453.0], 6.0), Some((2.0, 400.0)));
        // a tie: the middle wins
        assert_eq!(snap_axis(100.0, 200.0, &[103.0, 153.0], 6.0), Some((3.0, 153.0)));
        // too far: nothing
        assert_eq!(snap_axis(100.0, 200.0, &[160.0, 300.0], 6.0), None);
        assert_eq!(snap_axis(100.0, 200.0, &[f64::NAN], 6.0), None);
    }

    fn ed() -> Editor {
        let mut e = Editor::new("/x/clip.mp4".into(), "clip".into(), 60.0, 1920, 1080);
        e.geo = Geo { ow: 1000.0, oh: 600.0, cx: 20.0, cy: 18.75, cw: 960.0, ch: 540.0, sf: 1.0, out: None };
        e
    }

    fn layer(e: &mut Editor, x: f64, y: f64) -> usize {
        e.p.over.push(crate::editor::Ovl { start: 0.0, end: 10.0, speed: 1.0, at: 0.0, x, y, scale: 0.3, sound: true, row: 1, extra: Default::default() });
        e.p.over.len() - 1
    }

    #[test]
    fn a_layer_dragged_near_the_middle_sticks_there_and_shows_the_guides() {
        let mut e = ed();
        // 3 px right of the middle and 4 px above it
        let i = layer(&mut e, 0.5 + 3.0 / 960.0, 0.5 - 4.0 / 540.0);
        e.snap_layer(i);
        assert!((e.p.over[i].x - 0.5).abs() < 1e-9, "x {}", e.p.over[i].x);
        assert!((e.p.over[i].y - 0.5).abs() < 1e-9, "y {}", e.p.over[i].y);
        assert_eq!(e.guides, vec![(true, 20.0 + 480.0), (false, 18.75 + 270.0)]);
        // Alt held: stays where it was dropped
        e.snap_free = true;
        let j = layer(&mut e, 0.5 + 3.0 / 960.0, 0.3);
        e.snap_layer(j);
        assert!((e.p.over[j].x - (0.5 + 3.0 / 960.0)).abs() < 1e-9);
        assert!(e.guides.is_empty());
    }

    #[test]
    fn a_box_sticks_to_another_things_edge() {
        let mut e = ed();
        let k = layer(&mut e, 0.3, 0.3);
        let (lx, _, lw, _) = e.layer_rect(&e.p.over[k]);
        let mut b = crate::editor::BoxFx { start: 0.0, end: 10.0, x: 0.0, y: 0.0, w: 0.1, h: 0.1, kind: "blur".into(), color: "000000".into(), opacity: 1.0, blur: 20.0, extra: Default::default() };
        // its left edge 4 px right of the layer's right edge, well away from the picture's lines
        b.x = (lx + lw + 4.0 + 0.05 * 960.0 - 20.0) / 960.0;
        b.y = 0.8;
        e.p.boxes.push(b);
        e.snap_box(0);
        let (bx, ..) = e.box_rect(&e.p.boxes[0]);
        assert!((bx - (lx + lw)).abs() < 1e-6, "box left {bx}, layer right {}", lx + lw);
    }

    #[test]
    fn the_916_frame_centres_and_snaps() {
        let mut e = ed();
        e.p.vertical = Some(0.5 + 2.0 / 960.0);
        e.snap_frame();
        assert!((e.p.vertical.unwrap() - 0.5).abs() < 1e-9);
        e.p.vertical = Some(0.2);
        assert!(e.align(Align::Both));
        assert_eq!(e.p.vertical, Some(0.5));
        // nothing selected and no 9:16 frame: nothing to centre
        e.p.vertical = None;
        assert!(!e.align(Align::Both));
    }

    #[test]
    fn centre_buttons_move_the_selected_thing_into_the_916_frame() {
        let mut e = ed();
        let i = layer(&mut e, 0.1, 0.9);
        e.p.vertical = Some(0.25);
        e.sel = Some(Sel::Ov(i));
        assert!(e.align(Align::Across));
        let (fx, _, fw, _) = e.frame();
        let (lx, _, lw, _) = e.layer_rect(&e.p.over[i]);
        assert!((lx + lw / 2.0 - (fx + fw / 2.0)).abs() < 1e-6);
        assert_eq!(e.p.over[i].y, 0.9, "across only");
        assert!(e.align(Align::UpDown));
        assert_eq!(e.p.over[i].y, 0.5);
        // one undo step each
        assert!(e.undo());
        assert_eq!(e.p.over[i].y, 0.9);
        assert_eq!(Align::parse("both"), Some(Align::Both));
        assert_eq!(Align::parse("x"), None);
    }

    #[test]
    fn a_wide_frame_snaps_and_centres_up_and_down() {
        let mut e = ed();
        e.choose_shape("21:9");
        e.p.vertical = Some(0.5 + 3.0 / 540.0);
        e.snap_frame();
        assert!((e.p.vertical.unwrap() - 0.5).abs() < 1e-9 && e.guides == vec![(false, 18.75 + 270.0)]);
        e.p.vertical = Some(0.3);
        let i = layer(&mut e, 0.1, 0.9);
        e.sel = Some(Sel::Ov(i));
        assert!(e.align(Align::Both));
        let (r, (_, ly, _, lh)) = (e.frame(), e.layer_rect(&e.p.over[i]));
        assert!((ly + lh / 2.0 - r.1 - r.3 / 2.0).abs() < 1e-6 && e.p.over[i].x == 0.5);
        e.sel = None;
        assert!(!e.align(Align::Across), "it fills the width");
        assert!(e.align(Align::Both) && e.p.vertical == Some(0.5));
    }
}
