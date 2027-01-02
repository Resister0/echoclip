//! Editor Ctrl+C / Ctrl+V: the selected pieces of the video, texts, captions, boxes and picture / video layers are
//! copied and pasted at the playhead, keeping their places and the time between them. Pasted pieces of the video go
//! into the main track right after the piece under the playhead (never cutting it); everything after moves on.
//! A pasted caption keeps its words as they are (it isn't split again with the others).

use crate::editor::{BoxFx, Editor, Ovl, Seg, Sel, Txt};

#[derive(Clone, Default)]
pub struct Copied {
    pub segs: Vec<Seg>,
    pub texts: Vec<Txt>,
    pub boxes: Vec<BoxFx>,
    pub over: Vec<Ovl>,
    /// the clip they were copied in (path, has sound, length) and the other files they use: pasted into another clip,
    /// pieces keep pointing at their own video (16 Dec 2026, bug hunt E5: they read the new clip at the old times)
    pub from: Option<(String, bool, f64)>,
    pub srcs: Vec<(String, (bool, f64))>,
}

impl Copied {
    pub fn is_empty(&self) -> bool {
        self.segs.is_empty() && self.texts.is_empty() && self.boxes.is_empty() && self.over.is_empty()
    }
    /// the earliest start on the timeline (the part that lands on the playhead)
    fn first(&self) -> f64 {
        self.segs.iter().map(|g| g.at).chain(self.texts.iter().map(|t| t.start)).chain(self.boxes.iter().map(|b| b.start)).chain(self.over.iter().map(|o| o.at)).fold(f64::MAX, f64::min)
    }
    /// what goes on the system clipboard too: the texts' words, one per line
    pub fn words(&self) -> String {
        self.texts.iter().map(|t| t.raw.trim().to_string()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n")
    }
}

impl Editor {
    /// the selection (several when Ctrl/Shift-clicked), only the kinds that can be copied
    pub fn copy_sel(&self) -> Copied {
        let mut c = Copied { from: Some((self.clip.to_string_lossy().into_owned(), self.tracks > 0, self.dur)), srcs: self.srcs.iter().map(|(k, v)| (k.clone(), *v)).collect(), ..Default::default() };
        let all: Vec<Sel> = if self.msel.is_empty() { self.sel.iter().cloned().collect() } else { self.msel.clone() };
        for s in all {
            match s {
                Sel::Seg(i) => c.segs.extend(self.p.segs.get(i).cloned()),
                Sel::Txt(i) => c.texts.extend(self.p.texts.get(i).cloned()),
                Sel::Box(i) => c.boxes.extend(self.p.boxes.get(i).cloned()),
                Sel::Ov(i) => c.over.extend(self.p.over.get(i).cloned()),
                _ => {}
            }
        }
        // a piece's sound that went to rows of its own (U) isn't copied with it: the copy has the clip's sound again.
        // Rows deleted = it was meant to be silent (a song under it is no row of its own)
        for g in c.segs.iter_mut().filter(|g| self.p.audio.iter().any(|a| {
            !a.mute && a.extra.get("src").and_then(|f| f.as_str()).unwrap_or("") == g.src().unwrap_or("") && a.start < g.end && a.end > g.start
        })) {
            g.extra.remove("amute");
        }
        c
    }

    /// paste at `at` (seconds on the timeline); the pasted parts become the selection. Returns how many.
    pub fn paste_copied(&mut self, c: &Copied, at: f64) -> usize {
        if c.is_empty() {
            return 0;
        }
        self.push_hist();
        // copied in another clip: its pieces and layers name their own video, and the files they use are known here
        let other = c.from.clone().filter(|f| f.0 != self.clip.to_string_lossy());
        let own = |extra: &mut serde_json::Map<String, serde_json::Value>| {
            if let Some((f, ..)) = &other {
                if extra.get("src").and_then(|x| x.as_str()).is_none_or(|x| x.is_empty()) {
                    extra.insert("src".into(), serde_json::json!(f));
                }
            }
        };
        if let Some((f, snd, dur)) = &other {
            self.srcs.entry(f.clone()).or_insert((*snd, *dur));
            for (k, v) in &c.srcs {
                self.srcs.entry(k.clone()).or_insert(*v);
            }
        }
        // pieces of the video need room on the main track; everything else lands where they land
        let mut segs: Vec<Seg> = c.segs.clone();
        segs.iter_mut().for_each(|g| own(&mut g.extra));
        segs.sort_by(|a, b| a.at.total_cmp(&b.at));
        let at = match (segs.first(), segs.iter().map(|g| g.at + g.len()).reduce(f64::max)) {
            // past the clip's end: right after it, not after a gap
            (Some(g0), Some(end)) => self.open_room(at.min(self.total()), end - g0.at),
            _ => at,
        };
        let d = at - c.first();
        let mut new: Vec<Sel> = vec![];
        let placed: Vec<f64> = segs.iter().map(|g| g.at + d).collect();
        for mut g in segs {
            g.at += d;
            // a crossfade into the piece before belongs to where it was copied from
            g.extra.remove("tr");
            self.p.segs.push(g);
        }
        if !placed.is_empty() {
            self.normalize_segs();
            new.extend(placed.iter().filter_map(|t| self.p.segs.iter().position(|g| (g.at - t).abs() < 1e-6).map(Sel::Seg)));
        }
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
            own(&mut o.extra);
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

    /// `d` seconds of room on the main track at `t`, never inside a piece: with the playhead on a piece the room
    /// comes right after that piece (right before it when the playhead is at its very start). Everything from there
    /// on (pieces, texts, boxes, sound, layers) moves `d` later. Returns where the room starts.
    pub(crate) fn open_room(&mut self, t: f64, d: f64) -> f64 {
        let (i, src, gap) = self.locate(t);
        let mut t = t;
        // 6 Dec 2026: it used to cut the piece at the playhead and paste into the hole - nobody expects that
        if let Some(s) = self.p.segs.get(i).filter(|_| !gap) {
            t = if !s.man() && src - s.start < 0.05 { s.at } else { s.at + s.len() };
        }
        let from = t - 0.01;
        for g in self.p.segs.iter_mut().filter(|g| g.at >= from) {
            g.at += d;
        }
        for tx in self.p.texts.iter_mut().filter(|tx| tx.start >= from) {
            tx.start += d;
            tx.end += d;
            for w in tx.words.iter_mut() {
                w.start += d;
                w.end += d;
            }
        }
        for bx in self.p.boxes.iter_mut().filter(|bx| bx.start >= from) {
            bx.start += d;
            bx.end += d;
        }
        for a in self.p.audio.iter_mut().filter(|a| a.at >= from) {
            a.at += d;
        }
        for o in self.p.over.iter_mut().filter(|o| o.at >= from) {
            o.at += d;
        }
        t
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

    /// 16 Dec 2026: pieces copied in one clip and pasted in another play their own clip, not the new one at the old times
    #[test]
    fn paste_in_another_clip_keeps_the_source() {
        let mut a = Editor::new(PathBuf::from("/c/a.mp4"), "a".into(), 30.0, 1920, 1080);
        a.tracks = 3;
        a.sel = Some(Sel::Seg(0));
        let c = a.copy_sel();
        let mut b = Editor::new(PathBuf::from("/c/b.mp4"), "b".into(), 20.0, 1920, 1080);
        assert_eq!(b.paste_copied(&c, 5.0), 1);
        assert_eq!(b.p.segs[1].src(), Some("/c/a.mp4"), "the pasted piece names its own clip");
        assert_eq!(b.p.segs[0].src(), None, "the clip's own piece stays its own");
        assert_eq!(b.srcs.get("/c/a.mp4"), Some(&(true, 30.0)), "its sound and length are known for the export");
        // pasted back in the clip it came from: nothing changes
        a.sel = None;
        a.paste_copied(&c, 5.0);
        assert!(a.p.segs.iter().all(|g| g.src().is_none()));
    }

    /// 6 Dec 2026: Ctrl+C on a piece of the video copied nothing, so Ctrl+V pasted whatever was copied before
    #[test]
    fn a_piece_of_the_video_is_copied_and_pasted_into_the_main_track_at_the_playhead() {
        let mut e = Editor::new(PathBuf::from("clip.mp4"), "clip".into(), 30.0, 1920, 1080);
        e.p.texts = vec![txt("later", 20.0, 22.0, false)];
        e.sel = Some(Sel::Seg(0));
        let c = e.copy_sel();
        assert_eq!(c.segs.len(), 1, "the piece is copied");
        e.sel = None;
        assert_eq!(e.paste_copied(&c, 10.0), 1);
        // the playhead is inside the piece: the copy goes right after it, the piece isn't cut
        let segs: Vec<(f64, f64, f64)> = e.p.segs.iter().map(|g| (g.start, g.end, g.at)).collect();
        assert_eq!(segs, vec![(0.0, 30.0, 0.0), (0.0, 30.0, 30.0)]);
        assert_eq!(e.total(), 60.0);
        assert_eq!(e.p.texts[0].start, 20.0, "the text over the first piece stays where it was");
        assert_eq!(e.sel, Some(Sel::Seg(1)), "the pasted piece is selected");
        // undo puts it back as it was
        e.undo();
        assert_eq!(e.p.segs.len(), 1);
        assert_eq!(e.total(), 30.0);
    }

    /// 23 Dec 2026: the copy of a piece whose sound was separated had no sound, and U said it was separate already
    #[test]
    fn a_copy_of_a_piece_with_separated_sound_has_sound() {
        let mut e = Editor::new(PathBuf::from("clip.mp4"), "clip".into(), 10.0, 1920, 1080);
        e.tracks = 7;
        e.sel = Some(Sel::Seg(0));
        e.detach_audio(7, &[-20.0; 7]).unwrap();
        e.sel = Some(Sel::Seg(0));
        let c = e.copy_sel();
        e.paste_copied(&c, 10.0);
        assert!(e.p.segs[0].extra.contains_key("amute") && !e.p.segs[1].extra.contains_key("amute"));
        e.sel = Some(Sel::Seg(1));
        e.detach_audio(7, &[-20.0; 7]).unwrap();
        // the rows deleted: silent on purpose, and so is the copy
        let mut song = e.p.audio[0].clone();
        song.extra.insert("src".into(), serde_json::json!("/m/song.mp3"));
        e.p.audio = vec![song];
        e.sel = Some(Sel::Seg(0));
        assert!(e.copy_sel().segs[0].extra.contains_key("amute"));
    }

    /// 23 Dec 2026: a copy looks the same as its piece; after dragging it the piece was selected, and Delete took that one
    #[test]
    fn a_dragged_copy_stays_selected() {
        let mut e = Editor::new(PathBuf::from("clip.mp4"), "clip".into(), 10.0, 1920, 1080);
        e.p.segs = [(0.0, 4.0, 0.0), (0.0, 4.0, 4.0), (6.0, 10.0, 8.0)].map(|(a, b, at)| crate::editor::Seg::new(a, b, at)).to_vec();
        e.sel = Some(Sel::Seg(1));
        e.p.segs[1].at = 13.0;
        e.normalize_segs();
        assert_eq!(e.sel, Some(Sel::Seg(2)));
        e.delete_sel(false).unwrap();
        assert_eq!(e.p.segs.iter().map(|g| g.at).collect::<Vec<_>>(), vec![0.0, 8.0]);
    }

    /// 23 Dec 2026: a piece made slower pushed the next pieces, but their captions and blurs stayed at the old time
    #[test]
    fn slower_takes_what_comes_after_along() {
        let two = |at: f64| {
            let mut e = Editor::new(PathBuf::from("clip.mp4"), "clip".into(), 10.0, 1920, 1080);
            e.p.segs = vec![crate::editor::Seg::new(0.0, 5.0, 0.0), crate::editor::Seg::new(5.0, 10.0, at)];
            e.p.texts = vec![txt("on the first", 1.0, 2.0, true), txt("on the second", at + 1.0, at + 2.0, true)];
            e
        };
        let mut e = two(5.0);
        e.set_speed(0, 0.5);
        assert_eq!((e.p.segs[1].at, e.p.texts[0].start, e.p.texts[1].start), (10.0, 1.0, 11.0));
        // back to normal: everything as it was
        e.set_speed(0, 1.0);
        assert_eq!((e.p.segs[1].at, e.p.texts[1].start), (5.0, 6.0));
        // a gap takes some of it, or all of it
        let mut e = two(8.0);
        e.set_speed(0, 0.5);
        assert_eq!((e.p.segs[1].at, e.p.texts[1].start), (10.0, 11.0));
        let mut e = two(12.0);
        e.set_speed(0, 0.5);
        assert_eq!((e.p.segs[1].at, e.p.texts[1].start), (12.0, 13.0));
    }

    /// 23 Dec 2026: a sound row at 0:00 pulled to the left got longer at its start and stayed at 0:00: its sound came late
    #[test]
    fn a_sound_row_at_the_start_cant_be_pulled_out_of_place() {
        let mut e = Editor::new(PathBuf::from("clip.mp4"), "clip".into(), 10.0, 1920, 1080);
        e.p.segs = vec![crate::editor::Seg::new(5.0, 10.0, 0.0)];
        e.tracks = 7;
        e.sel = Some(Sel::Seg(0));
        e.detach_audio(7, &[-20.0; 7]).unwrap();
        let before = e.p.audio[0].clone();
        e.drag = Some(crate::editor::Drag::AudDrag { i: 0, mode: 'l', orig: before.clone(), x0: 500.0, pushed: false });
        e.tl_mouse("move", 500.0 - 2.0 * e.pps, 0.0);
        assert_eq!((e.p.audio[0].start, e.p.audio[0].at), (before.start, before.at));
        // further along the timeline there's room for it
        e.p.audio[0].at = 1.0;
        let orig = e.p.audio[0].clone();
        e.drag = Some(crate::editor::Drag::AudDrag { i: 0, mode: 'l', orig, x0: 500.0, pushed: false });
        e.tl_mouse("move", 500.0 - 2.0 * e.pps, 0.0);
        assert_eq!((e.p.audio[0].start, e.p.audio[0].at), (4.0, 0.0));
    }

    #[test]
    fn pasting_at_the_start_or_after_the_end_doesnt_cut_anything() {
        let mut e = Editor::new(PathBuf::from("clip.mp4"), "clip".into(), 30.0, 1920, 1080);
        e.sel = Some(Sel::Seg(0));
        let c = e.copy_sel();
        e.paste_copied(&c, 0.0);
        let ats: Vec<f64> = e.p.segs.iter().map(|g| g.at).collect();
        assert_eq!(ats, vec![0.0, 30.0]);
        e.paste_copied(&c, 99.0);
        assert_eq!(e.p.segs.len(), 3);
        assert_eq!(e.total(), 90.0, "after the end: added at the end, no gap");
    }
}
