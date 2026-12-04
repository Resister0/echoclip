//! Captions list: drag a caption to another place in the order. The times stay where they are (each place keeps its
//! start and end); the captions move through them, and their spoken words are stretched into the new place.

use crate::editor::Editor;

impl Editor {
    /// move the caption `i` (index into texts) `steps` places in the time order (negative = earlier).
    /// Returns its new index into texts, or None when nothing moved.
    pub fn move_caption(&mut self, i: usize, steps: i64) -> Option<usize> {
        let order = self.cap_idx();
        let from = order.iter().position(|&k| k == i)?;
        let to = (from as i64 + steps).clamp(0, order.len() as i64 - 1) as usize;
        if to == from {
            return None;
        }
        let slots: Vec<(f64, f64)> = order.iter().map(|&k| (self.p.texts[k].start, self.p.texts[k].end)).collect();
        let mut moved = order.clone();
        let k = moved.remove(from);
        moved.insert(to, k);
        self.push_hist();
        for (pos, &k) in moved.iter().enumerate() {
            let (s, e) = slots[pos];
            let t = &mut self.p.texts[k];
            let (os, ol) = (t.start, (t.end - t.start).max(0.001));
            let f = (e - s) / ol;
            for w in t.words.iter_mut() {
                w.start = s + (w.start - os) * f;
                w.end = s + (w.end - os) * f;
            }
            t.start = s;
            t.end = e;
            // it no longer sits where its words were said: the caption box doesn't re-split it
            t.own = true;
        }
        self.sort_texts();
        // the same caption by its place in the new order
        self.cap_idx().get(to).copied()
    }
}

#[cfg(test)]
mod tests {
    use crate::editor::{Editor, Txt};
    use std::path::PathBuf;
    fn cap(text: &str, a: f64, b: f64) -> Txt {
        Txt { text: text.into(), raw: text.into(), start: a, end: b, x: 0.5, y: 0.83, size: 0.065, color: "ffffff".into(), cap: true, own: false, words: vec![], hl: String::new(), anim: String::new(), lane: None }
    }
    #[test]
    fn a_caption_moves_through_the_places() {
        let mut e = Editor::new(PathBuf::from("clip.mp4"), "clip".into(), 10.0, 1920, 1080);
        e.p.texts = vec![cap("one", 0.0, 1.0), cap("two", 2.0, 4.0), cap("three", 5.0, 6.0)];
        // "three" two places up: it gets the first place, the others move down one place each
        let n = e.move_caption(2, -2).unwrap();
        let shown: Vec<(&str, f64, f64)> = e.cap_idx().iter().map(|&k| (e.p.texts[k].text.as_str(), e.p.texts[k].start, e.p.texts[k].end)).collect();
        assert_eq!(shown, vec![("three", 0.0, 1.0), ("one", 2.0, 4.0), ("two", 5.0, 6.0)]);
        assert_eq!(e.p.texts[n].text, "three");
        // past the end = the last place; no place to go = nothing happens
        assert!(e.move_caption(n, -5).is_none());
    }
}
