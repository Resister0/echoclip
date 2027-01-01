//! How often an export opens the same file. ffmpeg reads a file once from front to back and hands every decoded picture to all pieces cut
//! from it. A piece that comes later in the edit but earlier in the clip gets its pictures too soon, and they wait in memory, not packed:
//! 1.5 bytes a pixel, 370 MB for each second at 1080p and 120 fps. Two halves of a 50 s clip (720p, 60 fps) swapped took 2.2 GB instead
//! of 130 MB, a minute at 1080p and 120 fps would take 22 GB (measured 26 Dec 2026, ffmpeg 8.1.3).
//! So a piece that goes back in its file reads it a second time, from its own start; pieces that follow each other share one reading.
//! An edit in the clip's own order keeps the one it always had. A layer runs next to the pieces, so it reads for itself.

use crate::editor::{Editor, Ovl, Seg};

/// a piece may start this much before the last one's end and still share: about a crossfade, the pictures that wait are few
const SLACK: f64 = 1.0;
/// Readings on top of the usual ones: each has a decoder of its own (50 to 100 MB), so an edit of many small shuffled pieces doesn't open
/// a hundred. Past this a piece joins the reading that is the least far on.
const MOST: usize = 12;
/// a crossfade can run this much past a piece's end (3 s at 4x speed), and a little more
const PAST: f64 = 14.0;

/// one more reading of a file; None = the clip itself
#[derive(Debug, PartialEq, Clone)]
pub struct Again {
    pub src: Option<String>,
    pub seek: f64,
    pub till: f64,
}

#[derive(Debug, Default, PartialEq)]
pub struct Reads {
    /// for each piece of `export_pieces`, and for each of the edit's layers: which of `again`, None = the file's usual input
    segs: Vec<Option<usize>>,
    overs: Vec<Option<usize>>,
    pub again: Vec<Again>,
    /// ffmpeg's number of the first one
    first: usize,
}

/// a reading while the edit is gone through: how far it is in its file
struct Head {
    src: Option<String>,
    at: f64,
    again: Option<usize>,
}

impl Reads {
    fn open(&mut self, src: Option<&str>, start: f64, end: f64) -> usize {
        self.again.push(Again { src: src.map(String::from), seek: crate::edseek::seek_for([start].into_iter()), till: end + PAST });
        self.again.len() - 1
    }
    fn piece(&mut self, heads: &mut Vec<Head>, src: Option<&str>, start: f64, end: f64) -> Option<usize> {
        let same = || heads.iter().enumerate().filter(|(_, h)| h.src.as_deref() == src);
        let near = same().filter(|(_, h)| h.at - SLACK <= start).max_by(|a, b| a.1.at.total_cmp(&b.1.at)).map(|x| x.0);
        let known = same().next().is_some();
        let least = same().min_by(|a, b| a.1.at.total_cmp(&b.1.at)).map(|x| x.0);
        let i = match near.or(if self.again.len() >= MOST { least } else { None }) {
            Some(i) => i,
            None => {
                let again = known.then(|| self.open(src, start, end));
                heads.push(Head { src: src.map(String::from), at: end, again });
                heads.len() - 1
            }
        };
        let h = &mut heads[i];
        h.at = h.at.max(end);
        if let Some(a) = h.again {
            self.again[a].till = self.again[a].till.max(end + PAST);
        }
        h.again
    }
    /// which input the piece reads, `usual` = its file's own
    pub fn seg(&self, i: usize, usual: usize) -> usize {
        self.segs.get(i).copied().flatten().map_or(usual, |a| self.first + a)
    }
    /// the same for the edit's layer number `i`
    pub fn over(&self, i: usize, usual: usize) -> usize {
        self.overs.get(i).copied().flatten().map_or(usual, |a| self.first + a)
    }
    /// a file's time as input `n` counts it; `seek` = where the clip's usual input starts
    pub fn at(&self, n: usize, t: f64, seek: f64) -> f64 {
        match n.checked_sub(self.first).and_then(|a| self.again.get(a)) {
            Some(a) if self.first > 0 => t - a.seek,
            _ if n == 0 => t - seek,
            _ => t,
        }
    }
    /// ffmpeg's arguments in front of each one's -i
    pub fn args(a: &Again) -> Vec<String> {
        // a few threads: every thread keeps pictures of its own
        let mut v = vec!["-threads".to_string(), "4".into()];
        if a.seek > 0.0 {
            v.extend(["-ss".into(), format!("{:.3}", a.seek)]);
        }
        v.extend(["-t".into(), format!("{:.3}", a.till - a.seek)]);
        v
    }
}

impl Editor {
    /// the pieces of an export, in the order they play
    pub fn export_pieces(&self) -> Vec<&Seg> {
        let mut v: Vec<&Seg> = self.p.segs.iter().filter(|s| s.end - s.start >= 0.05).collect();
        v.sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));
        v
    }
    /// `first` = the number of inputs before these: the clip, other files, stickers, backwards pieces
    pub fn export_reads(&self, first: usize) -> Reads {
        let mut r = Reads { first, ..Default::default() };
        let mut heads: Vec<Head> = vec![];
        for s in self.export_pieces() {
            // a hidden picture is black, a backwards piece has a file of its own
            let own = if s.vhide() || (s.rev() && !s.freeze()) {
                None
            } else {
                let end = if s.freeze() { s.start + 0.25 } else { s.end };
                r.piece(&mut heads, s.src(), s.start, end)
            };
            r.segs.push(own);
        }
        let mut used: Vec<Option<String>> = heads.into_iter().map(|h| h.src).collect();
        for o in &self.p.over {
            let src = o.src().map(String::from);
            let drawn = drawn(o);
            let own = (drawn && used.contains(&src) && r.again.len() < MOST).then(|| r.open(o.src(), o.start, o.end));
            if drawn {
                used.push(src);
            }
            r.overs.push(own);
        }
        r
    }
}

/// layers shorter than this aren't in the export
pub fn drawn(o: &Ovl) -> bool {
    o.end - o.start >= 0.05
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (start, end) in the clip, one after the other in the edit
    fn edit(pieces: &[(f64, f64)]) -> Editor {
        let mut e = Editor::new("/c/a.mp4".into(), "a".into(), 600.0, 640, 360);
        let mut at = 0.0;
        e.p.segs = pieces.iter().map(|&(a, b)| { let s = Seg::new(a, b, at); at += b - a; s }).collect();
        e
    }
    fn who(e: &Editor) -> Vec<usize> {
        let r = e.export_reads(1);
        (0..e.p.segs.len()).map(|i| r.seg(i, 0)).collect()
    }

    #[test]
    fn an_edit_in_the_clips_order_opens_it_once() {
        let e = edit(&[(0.0, 5.0), (5.0, 9.0), (100.0, 110.0), (109.5, 120.0)]);
        assert_eq!(who(&e), [0, 0, 0, 0]);
        assert!(e.export_reads(1).again.is_empty());
        // a held picture in the middle of a piece stays with it
        let mut e = edit(&[(0.0, 5.0), (5.0, 7.0), (5.0, 9.0)]);
        e.p.segs[1].extra.insert("freeze".into(), serde_json::json!(true));
        assert!(e.p.segs[1].freeze());
        assert_eq!(who(&e), [0, 0, 0]);
    }

    #[test]
    fn a_piece_moved_back_reads_the_clip_again_and_the_next_ones_go_on_there() {
        let e = edit(&[(60.0, 120.0), (0.0, 20.0), (20.0, 60.0), (120.0, 130.0)]);
        assert_eq!(who(&e), [0, 1, 1, 0]);
        let r = e.export_reads(1);
        assert_eq!(r.again, [Again { src: None, seek: 0.0, till: 60.0 + PAST }]);
        // back to front: one more for each
        assert_eq!(who(&edit(&[(40.0, 60.0), (20.0, 40.0), (0.0, 20.0)])), [0, 1, 2]);
    }

    #[test]
    fn it_starts_at_the_piece_and_counts_from_there() {
        let e = edit(&[(300.0, 310.0), (100.0, 110.0)]);
        let r = e.export_reads(3);
        assert_eq!((r.seg(0, 0), r.seg(1, 0)), (0, 3));
        assert_eq!((r.at(0, 300.0, 98.0), r.at(3, 100.0, 98.0), r.at(2, 7.0, 98.0)), (202.0, 2.0, 7.0));
        assert_eq!(Reads::args(&r.again[0]).join(" "), "-threads 4 -ss 98.000 -t 26.000");
    }

    #[test]
    fn a_shuffled_edit_doesnt_open_a_hundred() {
        let back: Vec<(f64, f64)> = (0..100).rev().map(|i| (i as f64 * 5.0, i as f64 * 5.0 + 5.0)).collect();
        assert_eq!(edit(&back).export_reads(1).again.len(), MOST);
    }

    #[test]
    fn a_layer_reads_for_itself_unless_its_file_is_used_nowhere_else() {
        let mut e = edit(&[(0.0, 50.0)]);
        let layer = |src: &str, a: f64| crate::editor::Ovl::from_json(&serde_json::json!({ "start": a, "end": a + 5.0, "at": 1.0, "src": src }));
        e.p.over = vec![layer("", 30.0), layer("/c/b.mp4", 0.0), layer("/c/b.mp4", 9.0)];
        let r = e.export_reads(2);
        assert_eq!((r.over(0, 0), r.over(1, 1), r.over(2, 1)), (2, 1, 3));
        assert_eq!(r.again[1].src.as_deref(), Some("/c/b.mp4"));
    }
}
