//! Editor Ctrl+C / Ctrl+V: the selected texts, captions, boxes and picture / video layers are copied and pasted at the
//! playhead, keeping their places and the time between them. A pasted caption keeps its words as they are (it isn't
//! split again with the others).

use crate::editor::{BoxFx, Editor, Ovl, Sel, Txt};

#[derive(Clone, Default)]
pub struct Copied {
    pub texts: Vec<Txt>,
    pub boxes: Vec<BoxFx>,
    pub over: Vec<Ovl>,
}

impl Copied {
    pub fn is_empty(&self) -> bool {
        self.texts.is_empty() && self.boxes.is_empty() && self.over.is_empty()
    }
    /// the earliest start on the timeline (the part that lands on the playhead)
    fn first(&self) -> f64 {
        self.texts.iter().map(|t| t.start).chain(self.boxes.iter().map(|b| b.start)).chain(self.over.iter().map(|o| o.at)).fold(f64::MAX, f64::min)
    }
    /// what goes on the system clipboard too: the texts' words, one per line
    pub fn words(&self) -> String {
        self.texts.iter().map(|t| t.raw.trim().to_string()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n")
    }
}

impl Editor {
    /// the selection (several when Ctrl/Shift-clicked), only the kinds that can be copied
    pub fn copy_sel(&self) -> Copied {
        let mut c = Copied::default();
        let all: Vec<Sel> = if self.msel.is_empty() { self.sel.iter().cloned().collect() } else { self.msel.clone() };
        for s in all {
            match s {
                Sel::Txt(i) => c.texts.extend(self.p.texts.get(i).cloned()),
                Sel::Box(i) => c.boxes.extend(self.p.boxes.get(i).cloned()),
                Sel::Ov(i) => c.over.extend(self.p.over.get(i).cloned()),
                _ => {}
            }
        }
        c
    }

    /// paste at `at` (seconds on the timeline); the pasted parts become the selection. Returns how many.
    pub fn paste_copied(&mut self, c: &Copied, at: f64) -> usize {
        if c.is_empty() {
            return 0;
        }
        self.push_hist();
        let d = at - c.first();
        let mut new: Vec<Sel> = vec![];
        for t in &c.texts {
            let mut t = t.clone();
            t.start += d;
            t.end += d;
            for w in t.words.iter_mut() {
                w.start += d;
                w.end += d;
            }
            t.own = true;
            t.lane = None;
            self.p.texts.push(t);
        }
        for b in &c.boxes {
            let mut b = b.clone();
            b.start += d;
            b.end += d;
            self.p.boxes.push(b);
            new.push(Sel::Box(self.p.boxes.len() - 1));
        }
        for o in &c.over {
            let mut o = o.clone();
            o.at += d;
            self.p.over.push(o);
            new.push(Sel::Ov(self.p.over.len() - 1));
        }
        // texts are kept in time order: find the pasted ones again after sorting
        let pasted: Vec<(f64, String)> = c.texts.iter().map(|t| (t.start + d, t.raw.clone())).collect();
        self.sort_texts();
        for (s, raw) in pasted {
            if let Some(i) = self.p.texts.iter().position(|t| (t.start - s).abs() < 1e-6 && t.raw == raw && t.own) {
                new.push(Sel::Txt(i));
            }
        }
        let n = new.len();
        self.sel = new.first().cloned();
        self.msel = if n > 1 { new } else { vec![] };
        n
    }
}

#[cfg(test)]
mod tests {
    use crate::editor::{Editor, Sel, Txt};
    use std::path::PathBuf;
    fn txt(text: &str, a: f64, b: f64, cap: bool) -> Txt {
        Txt { text: text.into(), raw: text.into(), start: a, end: b, x: 0.5, y: 0.5, size: 0.06, color: "ffffff".into(), cap, own: false, words: vec![], hl: String::new(), anim: String::new(), lane: None }
    }
    #[test]
    fn copies_and_pastes_at_the_playhead() {
        let mut e = Editor::new(PathBuf::from("clip.mp4"), "clip".into(), 30.0, 1920, 1080);
        e.p.texts = vec![txt("hello", 2.0, 4.0, false), txt("cap", 5.0, 6.0, true)];
        e.sel = Some(Sel::Txt(0));
        e.msel = vec![Sel::Txt(0), Sel::Txt(1)];
        let c = e.copy_sel();
        assert_eq!(c.words(), "hello\ncap");
        assert_eq!(e.paste_copied(&c, 10.0), 2);
        // the earliest lands on the playhead, the other keeps its distance; the caption is kept as it is
        let starts: Vec<f64> = e.p.texts.iter().map(|t| t.start).collect();
        assert_eq!(starts, vec![2.0, 5.0, 10.0, 13.0]);
        assert!(e.p.texts[3].cap && e.p.texts[3].own);
        assert_eq!(e.msel.len(), 2);
        // nothing selected: nothing to paste
        e.sel = None;
        e.msel.clear();
        assert!(e.copy_sel().is_empty());
    }
}
