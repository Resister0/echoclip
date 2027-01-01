//! The shape of the finished video (1 Jan 2027, a player crops for Twitter and wanted a square): 9:16, 1:1 or any width to
//! height. The edit keeps it in `keep["shape"]` as [width, height]; without it the shape is 9:16, the only one there was, so
//! older edits stay as they are. Whether anything is cut at all is `Proj::vertical`, the frame's place (ed_place.rs).
//! The frame is the biggest part of that shape in the clip's picture. One that is narrower than the clip moves left and
//! right, a wider one up and down. Preview (`frame`) and export (`cut_for`) ask here; nobody else works a shape out.
use crate::ed_cam::R;
use crate::ed_place::Way;
use crate::editor::Editor;
use serde_json::json;

/// the narrowest and the widest shape (width / height)
const LOW: f64 = 0.2;
const HIGH: f64 = 5.0;
/// this close to the clip's own shape there is nothing to cut
const SAME: f64 = 0.01;
const KEY: &str = "shape";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape { pub w: f64, pub h: f64 }

impl Shape {
    pub const TALL: Shape = Shape { w: 9.0, h: 16.0 };

    pub fn new(w: f64, h: f64) -> Option<Shape> {
        let ok = (1.0..=9999.0).contains(&w) && (1.0..=9999.0).contains(&h) && (LOW..=HIGH).contains(&(w / h));
        ok.then_some(Shape { w, h })
    }

    /// "4:5", also "2,39 : 1"
    pub fn parse(s: &str) -> Option<Shape> {
        let (w, h) = s.split_once(':')?;
        let n = |v: &str| v.trim().replace(',', ".").parse::<f64>().ok();
        Shape::new(n(w)?, n(h)?)
    }

    pub fn ratio(self) -> f64 { self.w / self.h }

    pub fn name(self) -> String { format!("{}:{}", self.w, self.h) }

    /// the biggest part of this shape in a picture `w` by `h`
    fn part(self, w: f64, h: f64) -> (f64, f64) {
        if self.ratio() < w / h { (h * self.ratio(), h) } else { (w, w / self.ratio()) }
    }

    /// that part in whole pixels; the side that is cut comes out even, as a video needs it
    fn pixels(self, w: u32, h: u32) -> (u32, u32) {
        let (pw, ph) = self.part(w as f64, h as f64);
        let even = |x: f64, all: u32| (x.round() as u32 / 2 * 2).clamp(2, all.max(2));
        if self.ratio() < w as f64 / h as f64 { (even(pw, w), h) } else if ph < h as f64 { (w, even(ph, h)) } else { (w, h) }
    }
}

/// what an export cuts out of the picture
#[derive(Clone, Debug, PartialEq)]
pub struct Cut { pub w: u32, pub h: u32, pub way: Way }

impl Cut {
    /// ffmpeg's filter for it, in a picture `w` by `h`
    pub fn filter(&self, w: u32, h: u32) -> String { self.way.crop((w, h), (self.w, self.h)) }

    /// a height that is meant for a whole picture `w` by `h` (1080 for YouTube), for this part of it: no wider than that picture
    /// would come out, or than 16:9 when it's upright. 21:9 out of 16:9 gives 1920x822, 16:9 out of 9:16 gives 1920x1080.
    pub fn height(&self, all: u32, w: u32, h: u32) -> u32 {
        let wide = all as f64 * (w as f64 / h.max(1) as f64).max(16.0 / 9.0);
        let tall = wide * self.h as f64 / self.w.max(1) as f64;
        // a hundredth is only the even pixels of the cut
        if tall * 1.01 >= all as f64 { all } else { (tall.round() as u32 / 2 * 2).max(2) }
    }

    /// the Echo logo at the picture's bottom right is still in it while the frame stands at `place`. Its middle is about a tenth
    /// of the height from the right edge and a sixteenth from the bottom (recorder.rs `watermark_graph`).
    pub fn keeps_corner(&self, place: f64, w: u32, h: u32) -> bool {
        let edge = |all: u32, part: u32| { let (all, part) = (all as f64, part as f64); all - (place * all - part / 2.0).clamp(0.0, all - part) - part };
        edge(w, self.w) < h as f64 * 0.1 && edge(h, self.h) < h as f64 * 0.05
    }
}

impl Editor {
    /// the picture's shape in this edit, stretched to 16:9 or not (ed_stretch.rs)
    pub fn own_ratio(&self) -> f64 { let (w, h) = self.size(); w.max(1) as f64 / h.max(1) as f64 }

    /// the edit's shape, also while nothing is cut
    fn shape_kept(&self) -> Shape {
        let n = |i: usize| self.p.keep.get(KEY).and_then(|v| v.get(i)).and_then(|v| v.as_f64());
        n(0).zip(n(1)).and_then(|(w, h)| Shape::new(w, h)).unwrap_or(Shape::TALL)
    }

    /// what the video is cut to, None = the whole picture
    pub fn cut_shape(&self) -> Option<Shape> { self.p.vertical.map(|_| self.shape_kept()) }

    /// it is cut to 9:16
    pub fn tall(&self) -> bool { self.cut_shape() == Some(Shape::TALL) }

    /// width / height of the finished video
    pub fn out_ratio(&self) -> f64 {
        self.cut_shape().map_or(if self.h > 0 { self.own_ratio() } else { 16.0 / 9.0 }, Shape::ratio)
    }

    /// the frame moves up and down: its shape is wider than the clip
    pub fn down(&self) -> bool { self.cut_shape().is_some_and(|s| s.ratio() > self.own_ratio()) }

    /// where the mouse is along the way the frame moves, and how long that way is
    pub fn along(&self, x: f64, y: f64) -> (f64, f64) {
        if self.down() { (y, self.geo.ch.max(1.0)) } else { (x, self.geo.cw.max(1.0)) }
    }

    /// where texts, captions and keys are placed in the preview: the picture, the frame in it, or with the webcam on top the
    /// finished picture beside the clip
    pub fn frame(&self) -> R {
        let g = self.geo;
        let whole = (g.cx, g.cy, g.cw, g.ch);
        let (Some(v), Some(s)) = (self.place(), self.cut_shape()) else { return whole };
        if let Some(o) = g.out { return o; }
        let (fw, fh) = s.part(g.cw, g.ch);
        let at = |all: f64, part: f64| (v * all - part / 2.0).clamp(0.0, (all - part).max(0.0));
        (g.cx + at(g.cw, fw), g.cy + at(g.ch, fh), fw, fh)
    }

    /// the menu: a shape by its name, "" = the whole picture. Gives the line to show.
    pub fn choose_shape(&mut self, name: &str) -> Option<&'static str> {
        let want = Shape::parse(name);
        if want.is_none() && !name.is_empty() { return Some("A shape can be from 1:5 to 5:1"); }
        let same = want.is_some_and(|s| (s.ratio() / self.own_ratio() - 1.0).abs() < SAME);
        let want = want.filter(|_| !same);
        if want == self.cut_shape() { return same.then_some("The clip has this shape already"); }
        self.push_hist();
        let (was, down) = (self.p.vertical, self.down());
        self.p.keep.remove(KEY);
        if let Some(s) = want.filter(|s| *s != Shape::TALL) { self.p.keep.insert(KEY.into(), json!([s.w, s.h])); }
        self.p.vertical = want.map(|_| was.unwrap_or(0.5));
        if want.is_some() && was.is_some() && self.down() != down {
            self.p.vertical = Some(0.5); // the place was along the other way
        }
        self.rechunk_caps();
        match want { Some(_) => Some("Drag the frame to choose what stays in view"), None => same.then_some("The clip has this shape already") }
    }

    /// TikTok's 9:16 is cut along the same way as the edit's own shape, so the frame's place counts for it too
    pub fn tiktok_goes_along(&self) -> bool { self.p.vertical.is_some() && (Shape::TALL.ratio() > self.own_ratio()) == self.down() }

    /// what the export with that preset cuts out of a picture `w` by `h`. TikTok is 9:16 whatever the edit is.
    pub fn cut_for(&self, preset: &str, w: u32, h: u32) -> Option<Cut> {
        let s = if preset == "tt" { Shape::TALL } else { self.cut_shape()? };
        let (pw, ph) = s.pixels(w, h);
        let way = match self.p.vertical {
            Some(v) if preset != "tt" || self.tiktok_goes_along() => self.way(v),
            _ => Way::still(0.5),
        };
        Some(Cut { w: pw, h: ph, way })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{Geo, Proj, Seg};

    fn ed(w: u32, h: u32) -> Editor {
        let mut e = Editor::new("/c/a.mp4".into(), "a".into(), 20.0, w, h);
        e.geo = Geo { ow: 1600.0, oh: 900.0, cx: 0.0, cy: 0.0, cw: 1600.0, ch: 900.0, sf: 1.0, out: None };
        e
    }

    #[test]
    fn shapes_are_read_and_refused() {
        assert_eq!(Shape::parse("9:16"), Some(Shape::TALL));
        assert_eq!(Shape::parse(" 2,39 : 1").map(Shape::name), Some("2.39:1".into()));
        assert_eq!(Shape::parse("1080:1350").map(Shape::ratio), Some(0.8));
        for bad in ["", "1", "0:1", "1:0", "-4:5", "x:1", "1:6", "6:1", "nan:1", "inf:1", "1:2:3", "99999:99999"] { assert_eq!(Shape::parse(bad), None, "{bad}"); }
    }

    #[test]
    fn an_edit_from_before_is_nine_by_sixteen() {
        let mut e = ed(1920, 1080);
        assert_eq!((e.cut_shape(), e.frame()), (None, (0.0, 0.0, 1600.0, 900.0)));
        e.p.vertical = Some(0.5);
        assert!(e.tall() && !e.down());
        let c = e.cut_for("", 1920, 1080).unwrap();
        assert_eq!((c.w, c.h, c.filter(1920, 1080)), (608, 1080, "crop=608:1080:656:0".into()));
        assert_eq!(e.cut_for("tt", 1920, 1080), Some(c));
        // a broken shape in the file counts as none
        e.p.keep.insert(KEY.into(), json!([0, "x"]));
        assert!(e.tall());
    }

    #[test]
    fn a_square_moves_across_and_a_wide_one_up_and_down() {
        let mut e = ed(1920, 1080);
        assert!(e.choose_shape("1:1").is_some());
        assert_eq!(e.frame(), (350.0, 0.0, 900.0, 900.0));
        e.set_place(1.0);
        assert_eq!(e.cut_for("", 1920, 1080).unwrap().filter(1920, 1080), "crop=1080:1080:840:0");
        assert_eq!(e.along(3.0, 7.0), (3.0, 1600.0));
        // 4:5 goes the same way: it stays where the square was
        e.choose_shape("4:5");
        assert_eq!(e.p.vertical, Some(1.0 - 9.0 / 32.0));
        // 2:1 is wider than the clip: in the middle again, all of the width
        e.p.segs[0].extra.insert("vx".into(), json!(0.9));
        e.choose_shape("2:1");
        assert!(e.down() && e.way(0.5) == Way::still(0.5), "its own place at the right isn't one at the bottom");
        assert_eq!(e.frame(), (0.0, 50.0, 1600.0, 800.0));
        e.set_place(0.0);
        let c = e.cut_for("", 1920, 1080).unwrap();
        assert_eq!((c.filter(1920, 1080), c.height(1080, 1920, 1080), c.height(720, 1920, 1080)), ("crop=1920:960:0:0".into(), 960, 640));
        // TikTok stays upright, from the middle
        assert_eq!(e.cut_for("tt", 1920, 1080).unwrap().filter(1920, 1080), "crop=608:1080:656:0");
        assert_eq!(e.along(3.0, 7.0), (7.0, 900.0));
    }

    #[test]
    fn the_shape_is_kept_undone_and_taken_away() {
        let mut e = ed(1920, 1080);
        e.choose_shape("4:3");
        assert_eq!(Proj::from_state(&e.p.state_json(), 20.0), e.p);
        assert_eq!(e.cut_shape().map(Shape::name), Some("4:3".into()));
        e.choose_shape("9:16");
        assert!(e.tall() && !e.p.keep.contains_key(KEY), "9:16 is written as it always was");
        assert!(e.undo());
        assert_eq!(e.cut_shape().map(Shape::name), Some("4:3".into()));
        let n = e.hist.len();
        e.choose_shape("4:3");
        e.choose_shape("1:9");
        assert_eq!(e.hist.len(), n, "the same again, or one that can't be: no step");
        e.choose_shape("");
        assert_eq!((e.cut_shape(), e.p.keep.contains_key(KEY)), (None, false));
        // the shape the clip has is the whole picture
        assert_eq!(e.choose_shape("1920:1080"), Some("The clip has this shape already"));
        assert_eq!(e.cut_shape(), None);
    }

    #[test]
    fn every_part_fits_and_is_even() {
        for (w, h) in [(1920, 1080), (641, 361), (1080, 1920), (3440, 1440), (64, 64), (1080, 2400)] {
            let mut e = ed(w, h);
            e.p.segs.push(Seg::new(0.0, 1.0, 20.0));
            e.p.segs[1].extra = json!({"vx": 0.9, "vy": 0.9}).as_object().cloned().unwrap();
            for s in ["9:16", "4:5", "1:1", "4:3", "16:9", "21:9", "1:5", "5:1"] {
                e.choose_shape(s);
                let Some(c) = e.cut_for("", w, h) else { continue };
                assert!(c.w <= w && c.h <= h && (c.w == w || c.h == h), "{w}x{h} {s}: {c:?}");
                assert!((c.w == w || c.w % 2 == 0) && (c.h == h || c.h % 2 == 0), "{w}x{h} {s}: {c:?}");
                let r = Shape::parse(s).unwrap().ratio();
                assert!((c.w as f64 / c.h as f64 / r - 1.0).abs() < 0.2, "{w}x{h} {s}: {c:?}");
            }
        }
    }

    /// an upright clip cut to 16:9 came out 608 wide for YouTube, as if 1080 was meant for the upright picture
    #[test]
    fn a_height_is_meant_for_the_part() {
        let of = |s: &str, w, h, all| { let mut e = ed(w, h); e.choose_shape(s); e.cut_for("yt", w, h).unwrap().height(all, w, h) };
        assert_eq!((of("16:9", 1080, 1920, 1080), of("1:1", 1080, 1920, 1080), of("21:9", 1080, 1920, 1080)), (1080, 1080, 820));
        assert_eq!((of("21:9", 1920, 1080, 1080), of("9:16", 1920, 1080, 1080), of("1:1", 1920, 1080, 720)), (822, 1080, 720));
        assert_eq!((of("3:1", 3440, 1440, 1080), of("16:9", 3440, 1440, 1080)), (860, 1080));
    }

    #[test]
    fn tiktok_takes_the_place_when_it_goes_the_same_way() {
        // a phone's clip, taller than 9:16
        let mut e = ed(1080, 2400);
        e.choose_shape("9:16");
        e.set_place(0.0);
        assert_eq!(e.cut_for("tt", 1080, 2400), e.cut_for("", 1080, 2400));
        assert_eq!(e.cut_for("tt", 1080, 2400).unwrap().filter(1080, 2400), "crop=1080:1920:0:0");
        let mut e = ed(1920, 1080);
        assert!(!e.tiktok_goes_along());
        e.choose_shape("1:1");
        assert!(e.tiktok_goes_along());
        e.choose_shape("21:9");
        e.set_place(1.0);
        assert!(!e.tiktok_goes_along() && e.cut_for("tt", 1920, 1080).unwrap().way == Way::still(0.5));
    }

    #[test]
    fn the_frame_turns_back_at_once_at_the_edge() {
        for (w, h, s) in [(1920, 1080, "21:9"), (1920, 1080, "4:3"), (1080, 1920, "1:1")] {
            let mut e = ed(w, h);
            e.choose_shape(s);
            for far in [-3.0, 3.0] {
                e.set_place(far);
                let (a, v) = (e.frame(), e.place().unwrap());
                e.set_place(v - 0.01 * far.signum());
                let b = e.frame();
                assert!((a.0 - b.0).abs() + (a.1 - b.1).abs() > 5.0, "{s}: {a:?} {b:?}");
            }
        }
    }

    #[test]
    fn a_piece_keeps_its_place_for_each_way() {
        let mut e = ed(1920, 1080);
        e.p.segs.push(Seg::new(0.0, 1.0, 20.0));
        e.choose_shape("9:16");
        e.p.segs[1].extra.insert("vx".into(), json!(0.9));
        e.choose_shape("");
        e.choose_shape("21:9");
        assert_eq!(e.way(0.5), Way::still(0.5));
        e.choose_shape("1:1");
        assert_ne!(e.way(0.5), Way::still(0.5), "back across it counts again");
    }

    #[test]
    fn the_logos_corner_goes_with_the_bottom_too() {
        assert!(!Cut { w: 1920, h: 872, way: Way::still(0.5) }.keeps_corner(0.5, 1920, 1080), "most of the logo is cut off");
        let c = |w, h| Cut { w, h, way: Way::still(0.5) };
        assert!(!c(1080, 1080).keeps_corner(0.5, 1920, 1080) && c(1080, 1080).keeps_corner(1.0, 1920, 1080));
        assert!(!c(1920, 800).keeps_corner(0.5, 1920, 1080) && c(1920, 800).keeps_corner(1.0, 1920, 1080));
        assert!(c(1920, 1040).keeps_corner(0.5, 1920, 1080), "only a strip goes");
    }
}
