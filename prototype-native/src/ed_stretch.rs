//! "Stretch to 16:9" in the editor's Clip panel: a clip of a game at a stretched resolution (1440x1080) that was recorded in
//! the game's own shape fills a 16:9 picture, like it did on the screen. Only the clip itself gets wider. Everything that is
//! placed on it (texts, boxes, layers, the 9:16 frame) goes by `Editor::size`, so it keeps its own shape.
use crate::editor::Editor;

const WIDE: f64 = 16.0 / 9.0;

/// the size of a clip stretched to 16:9: its own height, only wider. None = it is that wide already, or it stands upright
pub fn wide((w, h): (u32, u32)) -> Option<(u32, u32)> {
    let to = h as f64 * WIDE;
    (w > h && (w as f64) < to * 0.99).then(|| ((to / 2.0).round() as u32 * 2, h))
}

impl Editor {
    /// the switch does something for this clip
    pub fn can_stretch(&self) -> bool { wide((self.w, self.h)).is_some() }

    pub fn stretched(&self) -> bool { self.p.stretch && self.can_stretch() }

    /// the picture's size in this edit (`w` and `h` are the file's own)
    pub fn size(&self) -> (u32, u32) {
        wide((self.w, self.h)).filter(|_| self.p.stretch).unwrap_or((self.w, self.h))
    }

    /// width / height of the picture in this edit
    pub fn ratio(&self) -> f64 {
        let (w, h) = self.size();
        if h > 0 { w as f64 / h as f64 } else { WIDE }
    }

    /// the switch: one undo step, and the captions' lines are made again for the new width
    pub fn set_stretch(&mut self, on: bool) {
        self.push_hist();
        let down = self.down();
        self.p.stretch = on;
        if self.down() != down { self.p.vertical = Some(0.5); } // the frame moves the other way now (ed_shape.rs)
        self.rechunk_caps();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Proj;

    #[test]
    fn only_a_clip_narrower_than_16_by_9_gets_wider() {
        assert_eq!(wide((1440, 1080)), Some((1920, 1080)));
        assert_eq!(wide((1566, 1080)), Some((1920, 1080)));
        assert_eq!(wide((1280, 1024)), Some((1820, 1024)));
        assert_eq!(wide((1920, 1080)), None);
        assert_eq!(wide((1366, 768)), None, "16:9 but for a pixel");
        assert_eq!(wide((2560, 1080)), None, "wider already");
        assert_eq!(wide((1080, 1920)), None, "upright");
        assert_eq!(wide((0, 0)), None);
    }

    #[test]
    fn the_switch_is_one_undo_step_and_is_saved_with_the_edit() {
        let mut e = Editor::new("/c/a.mp4".into(), "a".into(), 20.0, 1440, 1080);
        assert_eq!((e.size(), e.stretched()), ((1440, 1080), false));
        let n = e.hist.len();
        e.set_stretch(true);
        assert_eq!((e.hist.len(), e.size(), e.stretched()), (n + 1, (1920, 1080), true));
        assert_eq!((e.w, e.h), (1440, 1080), "the file's own size stays");
        let back = Proj::from_state(&e.p.state_json(), 20.0);
        assert!(back.stretch && !back.keep.contains_key("stretch"));
        assert!(!Proj::from_state(&serde_json::json!({}), 20.0).stretch, "an edit from before");
        // the same edit on a clip that is 16:9 changes nothing
        let mut w = Editor::new("/c/b.mp4".into(), "b".into(), 20.0, 1920, 1080);
        w.p.stretch = true;
        assert_eq!((w.size(), w.stretched()), ((1920, 1080), false));
    }

    #[test]
    fn a_shape_is_cut_out_of_the_stretched_picture() {
        let mut e = Editor::new("/c/a.mp4".into(), "a".into(), 20.0, 1440, 1080);
        e.geo = crate::editor::Geo { ow: 1600.0, oh: 900.0, cx: 0.0, cy: 0.0, cw: 1600.0, ch: 900.0, sf: 1.0, out: None };
        // 3:2 is wider than 4:3 and narrower than 16:9: the frame moves up and down, then across
        e.choose_shape("3:2");
        e.set_place(0.0);
        assert!(e.down());
        e.set_stretch(true);
        assert!(!e.down() && e.p.vertical == Some(0.5), "the top isn't the left");
        assert_eq!(e.frame(), (125.0, 0.0, 1350.0, 900.0));
        let (w, h) = e.size();
        assert_eq!(e.cut_for("", w, h).unwrap().filter(w, h), "crop=1620:1080:150:0");
        // a square moves across either way: it stays where it is
        e.choose_shape("1:1");
        e.set_place(1.0);
        let at = e.p.vertical;
        e.set_stretch(false);
        assert_eq!(e.p.vertical, at);
        // 16:9 is the whole picture of a stretched clip, and a part of one that isn't
        e.choose_shape("");
        e.choose_shape("16:9");
        assert!(e.cut_shape().is_some());
        e.choose_shape("");
        e.set_stretch(true);
        assert_eq!(e.choose_shape("16:9"), Some("The clip has this shape already"));
        assert_eq!(e.cut_shape(), None);
    }
}
