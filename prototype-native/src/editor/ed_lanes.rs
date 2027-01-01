//! The editor timeline's rows. Video lanes (layers) sit above the main track: a piece dragged up lands in the lane it is
//! dropped on (above the top one = a new lane), and the right-click menu makes an empty lane or removes one. Texts,
//! captions and boxes (blur, zoom, pictures) share one stack of lanes under the sound: things that show at the same time
//! get their own lane, a new one when every lane is taken - no separate Effects row. Also: which block is under the
//! mouse, and every block's rectangle (box select).

use crate::editor::{BoxFx, Drag, Editor, Sel, TlLayout, AUD_H, AUD_Y, LANE_H, LP, OV_H, ROW_VIDEO};

/// lanes for blocks (start, end, the lane it was dragged to): overlapping ones stack. A block dragged to a lane keeps
/// it while that lane is free at its time; the rest take the first free lane (by start). Each block's lane + how many.
pub fn stack_rows(items: &[(f64, f64, Option<u32>)]) -> (Vec<usize>, usize) {
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|&a, &b| items[a].0.total_cmp(&items[b].0));
    let mut rows: Vec<Vec<(f64, f64)>> = vec![];
    let free = |rows: &Vec<Vec<(f64, f64)>>, l: usize, s: f64, e: f64| rows.get(l).is_none_or(|r| r.iter().all(|&(a, b)| b <= s + 0.001 || a >= e - 0.001));
    let mut lane = vec![usize::MAX; items.len()];
    for pass in 0..2 {
        for &i in &order {
            let (s, e, want) = items[i];
            if lane[i] != usize::MAX {
                continue;
            }
            let l = match (pass, want) {
                (0, Some(w)) if free(&rows, w as usize, s, e) => w as usize,
                (0, _) => continue,
                _ => (0..).find(|&l| free(&rows, l, s, e)).unwrap_or(0),
            };
            while rows.len() <= l {
                rows.push(vec![]);
            }
            rows[l].push((s, e));
            lane[i] = l;
        }
    }
    (lane, rows.len().max(1))
}

/// the lane a box was dragged to (saved with it as "lane"; boxes from before have none and take the first free one)
pub fn box_lane(b: &BoxFx) -> Option<u32> {
    b.extra.get("lane").and_then(|v| v.as_u64()).map(|v| v as u32)
}

/// the right-click menu's lane actions
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LaneAct {
    /// one more empty video lane on top
    New,
    /// an empty video lane goes away (the lanes above it move down)
    Remove(u32),
}

impl LaneAct {
    pub fn parse(s: &str) -> Option<LaneAct> {
        match s {
            "lane-new" => Some(LaneAct::New),
            _ => s.strip_prefix("lane-remove:").and_then(|r| r.parse().ok()).map(LaneAct::Remove),
        }
    }
    pub fn key(self) -> String {
        match self {
            LaneAct::New => "lane-new".into(),
            LaneAct::Remove(r) => format!("lane-remove:{r}"),
        }
    }
}

/// the drawing in front of a line of the timeline's right-click menu, by what the line does (ctxmenu.slint EdIc)
pub fn menu_icon(act: &str) -> &'static str {
    let last = act.rsplit(':').next().unwrap_or("");
    const SAME: [(&str, &str); 14] = [
        ("split", "split"), ("del", "del"), ("ripple", "ripple"), ("audio-sep", "audio"), ("rev", "turn"), ("audmute", "mute"), ("dup", "copy"),
        ("gaps", "gaps"), ("freeze", "freeze"), ("text", "text"), ("box", "box"), ("zoomfx", "zoom"), ("lane-new", "lanes"), ("lane-remove", "del"),
    ];
    const FRONT: [(&str, &str); 4] = [("speed:", "speed"), ("closegap:", "gaps"), ("seek:", "head"), ("lane-remove:", "del")];
    let hit = SAME.iter().find(|(k, _)| *k == last).or_else(|| FRONT.iter().find(|(k, _)| act.starts_with(k)));
    hit.map_or("", |(_, i)| *i)
}

impl Editor {
    /// where every row is. Texts and boxes are stacked together; video lanes = the highest layer row, or more when
    /// empty lanes were made (lanes_min)
    pub fn layout(&self) -> TlLayout {
        let items: Vec<(f64, f64, Option<u32>)> = self.p.texts.iter().map(|t| (t.start, t.end, t.lane))
            .chain(self.p.boxes.iter().map(|b| (b.start, b.end, box_lane(b)))).collect();
        let (mut lane, lanes) = stack_rows(&items);
        let box_lane = lane.split_off(self.p.texts.len());
        let mut aud_rows: Vec<u32> = self.p.audio.iter().map(|a| a.track).collect();
        aud_rows.sort();
        aud_rows.dedup();
        let ov_rows = self.p.over.iter().map(|o| o.row as usize).max().unwrap_or(0).max(self.lanes_min as usize);
        let video_y = ROW_VIDEO.0 + ov_rows as f64 * OV_H;
        let aud_y = AUD_Y + ov_rows as f64 * OV_H;
        let text_y = if aud_rows.is_empty() { aud_y } else { aud_y + aud_rows.len() as f64 * AUD_H - 4.0 + 12.0 };
        let h = text_y + lanes as f64 * LANE_H + 16.0;
        TlLayout { lane, box_lane, lanes, aud_rows, text_y, h, ov_rows, video_y, aud_y }
    }

    /// the name on the left of the text / box lanes
    pub fn lanes_label(&self) -> &'static str {
        match (self.p.texts.is_empty(), self.p.boxes.is_empty()) {
            (false, false) => "Overlays",
            (true, false) => "Effects",
            _ => "Text",
        }
    }

    /// the video lane at timeline y (1 = right above the main track), None outside the lanes
    pub fn lane_at(&self, y: f64) -> Option<u32> {
        let lay = self.layout();
        (y >= ROW_VIDEO.0 && y < lay.video_y).then(|| lay.ov_rows as u32 - ((y - ROW_VIDEO.0) / OV_H) as u32)
    }

    /// video lanes with nothing on them
    pub fn empty_lanes(&self) -> Vec<u32> {
        (1..=self.layout().ov_rows as u32).filter(|r| !self.p.over.iter().any(|o| o.row == *r)).collect()
    }

    /// what the right-click menu offers for lanes at timeline y: (label, action)
    pub fn lane_menu(&self, y: f64) -> Vec<(&'static str, String)> {
        let mut v = vec![("New layer lane", LaneAct::New.key())];
        if let Some(r) = self.lane_at(y).filter(|r| self.empty_lanes().contains(r)) {
            v.push(("Remove this lane", LaneAct::Remove(r).key()));
        }
        v
    }

    pub fn lane_act(&mut self, a: LaneAct) {
        match a {
            LaneAct::New => self.lanes_min = self.layout().ov_rows as u32 + 1,
            LaneAct::Remove(r) => {
                if !self.empty_lanes().contains(&r) {
                    return;
                }
                self.push_hist();
                for o in self.p.over.iter_mut().filter(|o| o.row > r) {
                    o.row -= 1;
                }
                self.lanes_min = self.lanes_min.saturating_sub(1);
            }
        }
    }

    /// a piece dragged `up` px above the main track lands in this lane: one lane per row height, above the top lane = a
    /// new one
    pub fn piece_lane(&self, up: f64) -> u32 {
        ((up / OV_H).round().max(1.0) as u32).min(self.layout().ov_rows as u32 + 1)
    }

    /// the lane a piece being dragged up would land in now (lit while dragging), if it's in one
    pub fn drop_lane(&self) -> Option<u32> {
        match &self.drag {
            Some(Drag::Piece { mode: 'm', pushed: true, y0, .. }) if y0 - self.mouse_y > 40.0 => {
                Some(self.piece_lane(y0 - self.mouse_y)).filter(|r| *r as usize <= self.layout().ov_rows)
            }
            _ => None,
        }
    }

    /// which piece / text block is at (x, y): (kind 's'/'t'/'b'/'a'/'o', index, part 'l'/'m'/'r')
    pub fn tl_hit(&self, x: f64, y: f64) -> Option<(char, usize, char)> {
        let t = (x - LP) / self.pps;
        let edge = 9.0 / self.pps;
        let lay = self.layout();
        let part = |a: f64, z: f64| if z - a > 3.0 * edge && t - a < edge { 'l' } else if z - a > 3.0 * edge && z - t < edge { 'r' } else { 'm' };
        // layers: row r sits (ov_rows - r) rows above the main track
        if let Some(r) = self.lane_at(y) {
            for (i, o) in self.p.over.iter().enumerate().rev() {
                if o.row == r && t >= o.at && t < o.at + o.len().max(8.0 / self.pps) {
                    return Some(('o', i, part(o.at, o.at + o.len())));
                }
            }
        }
        if y >= lay.video_y && y < lay.video_y + 64.0 {
            for (i, s) in self.p.segs.iter().enumerate() {
                // a deleted picture (the clip's last piece, kept only for its length) can't be clicked or dragged
                if t >= s.at && t < s.at + s.len() && !s.vhide() {
                    // a reversed piece has no trim handles (Echo: isMan)
                    return Some(('s', i, if s.rev() { 'm' } else { part(s.at, s.at + s.len()) }));
                }
            }
        }
        if !lay.aud_rows.is_empty() && y >= lay.aud_y && y < lay.aud_y + lay.aud_rows.len() as f64 * AUD_H {
            let r = ((y - lay.aud_y) / AUD_H) as usize;
            for (i, a) in self.p.audio.iter().enumerate().rev() {
                if lay.aud_rows.get(r) == Some(&a.track) && t >= a.at && t < a.at + a.len().max(8.0 / self.pps) {
                    return Some(('a', i, part(a.at, a.at + a.len())));
                }
            }
        }
        if y >= lay.text_y && y < lay.text_y + lay.lanes as f64 * LANE_H {
            let l = ((y - lay.text_y) / LANE_H) as usize;
            for (i, bx) in self.p.boxes.iter().enumerate().rev() {
                if lay.box_lane[i] == l && t >= bx.start && t < bx.end.max(bx.start + 6.0 / self.pps) {
                    return Some(('b', i, part(bx.start, bx.end)));
                }
            }
            for (i, tx) in self.p.texts.iter().enumerate().rev() {
                if lay.lane[i] == l && t >= tx.start && t < tx.end.max(tx.start + 8.0 / self.pps) {
                    return Some(('t', i, part(tx.start, tx.end)));
                }
            }
        }
        None
    }

    /// every block on the timeline with its rectangle (content x0, x1, y0, y1) - box-select hit test
    pub fn block_rects(&self) -> Vec<(Sel, f64, f64, f64, f64)> {
        let lay = self.layout();
        let px = |t: f64| LP + t * self.pps;
        let mut v = vec![];
        for (i, g) in self.p.segs.iter().enumerate() {
            v.push((Sel::Seg(i), px(g.at), px(g.at + g.len()), lay.video_y, lay.video_y + 64.0));
        }
        for (i, a) in self.p.audio.iter().enumerate() {
            let r = lay.aud_rows.iter().position(|t| *t == a.track).unwrap_or(0) as f64;
            v.push((Sel::Aud(i), px(a.at), px(a.at + a.len()).max(px(a.at) + 8.0), lay.aud_y + r * AUD_H, lay.aud_y + r * AUD_H + 40.0));
        }
        for (i, o) in self.p.over.iter().enumerate() {
            let y = ROW_VIDEO.0 + (lay.ov_rows as f64 - o.row as f64) * OV_H;
            v.push((Sel::Ov(i), px(o.at), px(o.at + o.len()).max(px(o.at) + 8.0), y, y + 64.0));
        }
        for (i, t) in self.p.texts.iter().enumerate() {
            let y = lay.text_y + lay.lane[i] as f64 * LANE_H;
            v.push((Sel::Txt(i), px(t.start), px(t.end).max(px(t.start) + 8.0), y, y + 32.0));
        }
        for (i, b) in self.p.boxes.iter().enumerate() {
            let y = lay.text_y + lay.box_lane[i] as f64 * LANE_H;
            v.push((Sel::Box(i), px(b.start), px(b.end).max(px(b.start) + 8.0), y, y + 32.0));
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{Ovl, Txt};
    use std::path::PathBuf;

    /// every line of the timeline's right-click menu has a drawing, and ctxmenu.slint knows it by that name
    #[test]
    fn every_line_of_the_right_click_menu_has_its_icon() {
        let drawings = include_str!("../../ui/ctxmenu.slint");
        let has = |act: &str| {
            let i = menu_icon(act);
            assert!(!i.is_empty() && drawings.contains(&format!("k == \"{i}\" ?")), "{act}: {i:?}");
        };
        for act in ["seekthen:1.250:freeze", "seekthen:1.250:text", "seekthen:1.250:box", "seekthen:1.250:zoomfx", "speed:0.5", "closegap:2.000", "seek:2.000"] {
            has(act);
        }
        // the plain ones, read from the menu itself: a new line there fails here until it has a drawing
        let menu = include_str!("edui.rs");
        let plain: Vec<&str> = menu.lines().filter(|l| l.contains("items.push(item(")).filter_map(|l| l.split("\".into(), ").next()?.rsplit('"').next()).filter(|a| !a.is_empty() && a.chars().all(|c| c.is_ascii_lowercase() || c == '-')).collect();
        assert!(plain.len() >= 7, "{plain:?}");
        plain.into_iter().for_each(has);
        let e = ed();
        for (_, act) in e.lane_menu(e.layout().video_y - 4.0) {
            has(&act);
        }
        assert_eq!(menu_icon("something-new"), "");
    }

    fn ed() -> Editor {
        Editor::new(PathBuf::from("clip.mp4"), "clip".into(), 30.0, 1920, 1080)
    }
    fn txt(a: f64, b: f64) -> Txt {
        Txt { text: "x".into(), raw: "x".into(), start: a, end: b, x: 0.5, y: 0.5, size: 0.08, color: "ffffff".into(), cap: false, own: false, words: vec![], hl: String::new(), anim: String::new(), lane: None }
    }
    fn bx(a: f64, b: f64) -> BoxFx {
        BoxFx { start: a, end: b, x: 0.5, y: 0.5, w: 0.2, h: 0.2, kind: "blur".into(), color: String::new(), opacity: 1.0, blur: 20.0, extra: Default::default() }
    }
    fn layer(row: u32, at: f64) -> Ovl {
        Ovl { start: 0.0, end: 5.0, speed: 1.0, at, x: 0.5, y: 0.5, scale: 1.0, sound: true, row, extra: Default::default() }
    }

    #[test]
    fn rows_keep_a_dragged_lane() {
        // two at the same time stack; one later goes back to the top row
        assert_eq!(stack_rows(&[(0.0, 2.0, None), (1.0, 3.0, None), (4.0, 5.0, None)]), (vec![0, 1, 0], 2));
        // dragged to row 1 on its own: it stays there
        assert_eq!(stack_rows(&[(0.0, 2.0, None), (4.0, 5.0, Some(1))]), (vec![0, 1], 2));
        // its row is taken at that time by another dragged one: it takes the first free row instead
        assert_eq!(stack_rows(&[(0.0, 2.0, Some(0)), (1.0, 3.0, Some(0))]), (vec![0, 1], 2));
    }

    #[test]
    fn boxes_share_the_text_lanes_and_get_a_new_lane_when_they_overlap() {
        let mut e = ed();
        e.p.texts = vec![txt(0.0, 4.0)];
        e.p.boxes = vec![bx(2.0, 6.0), bx(10.0, 12.0)];
        let lay = e.layout();
        assert_eq!(lay.lane, vec![0]);
        assert_eq!(lay.box_lane, vec![1, 0], "over the text = a lane of its own; later = the first lane");
        assert_eq!(lay.lanes, 2);
        assert_eq!(e.lanes_label(), "Overlays");
        // a click lands on the box in lane 1
        let y = lay.text_y + LANE_H * 1.5;
        assert_eq!(e.tl_hit(LP + 3.0 * e.pps, y).map(|h| (h.0, h.1)), Some(('b', 0)));
        // a box dragged to lane 2 stays there
        e.p.boxes[1].extra.insert("lane".into(), serde_json::json!(2));
        assert_eq!(e.layout().box_lane, vec![1, 2]);
    }

    #[test]
    fn empty_video_lanes_from_the_menu_and_removing_one() {
        let mut e = ed();
        assert_eq!(e.layout().ov_rows, 0);
        let y = e.layout().video_y + 10.0;
        assert_eq!(e.lane_menu(y).len(), 1, "only New video lane on the main track");
        e.lane_act(LaneAct::parse("lane-new").unwrap());
        e.lane_act(LaneAct::New);
        assert_eq!(e.layout().ov_rows, 2);
        assert_eq!(e.empty_lanes(), vec![1, 2]);
        // a layer in lane 2, then lane 1 (empty, under it) is removed: the layer moves down to lane 1
        e.p.over.push(layer(2, 0.0));
        let y1 = ROW_VIDEO.0 + OV_H * 1.5; // second row from the top = lane 1
        assert_eq!(e.lane_at(y1), Some(1));
        let menu = e.lane_menu(y1);
        assert_eq!(menu[1].1, "lane-remove:1");
        e.lane_act(LaneAct::parse(&menu[1].1).unwrap());
        assert_eq!(e.p.over[0].row, 1);
        assert_eq!(e.layout().ov_rows, 1);
        assert!(e.empty_lanes().is_empty());
        // a lane with something on it isn't removed
        e.lane_act(LaneAct::Remove(1));
        assert_eq!(e.p.over.len(), 1);
        assert_eq!(e.p.over[0].row, 1);
        assert_eq!(LaneAct::parse("lane-remove:x"), None);
    }

    #[test]
    fn a_piece_dragged_up_lands_in_the_lane_under_the_mouse() {
        let mut e = ed();
        assert_eq!(e.piece_lane(50.0), 1, "no lanes yet: the first one");
        assert_eq!(e.piece_lane(400.0), 1, "never more than one new lane at a time");
        e.lanes_min = 3;
        assert_eq!(e.piece_lane(50.0), 1);
        assert_eq!(e.piece_lane(OV_H * 2.0), 2);
        assert_eq!(e.piece_lane(OV_H * 3.2), 3);
        assert_eq!(e.piece_lane(OV_H * 9.0), 4, "above the top lane = a new one");
    }
}
