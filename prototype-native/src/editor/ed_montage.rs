//! "Quick montage" in the library's selection menu (22 Dec 2026): the editor opens with the best few seconds of each picked
//! clip, oldest first, with a short fade between them. It's an ordinary edit after that (pieces from other files, as "Edit
//! together" makes them), so every piece can be moved, trimmed or thrown out.
//! This file picks the seconds and puts the pieces in; pl_actions.rs opens the editor with them.
use crate::editor::{Editor, Seg};
use serde_json::json;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// how much of each clip, and the fade between two
pub const TAKE: f64 = 6.0;
pub const FADE: f64 = 0.4;

/// a mark on a clip: when, and its kind ("" = the person's own bookmark)
pub type Mark = (f64, String);

/// how much a mark says "this is the moment". A death isn't one.
fn weight(kind: &str) -> f64 {
    match kind {
        "ace" | "hat" => 7.0,
        "multi" | "" => 5.0,
        "gem" | "epic" | "trophy" | "knife" | "zeus" => 4.0,
        "kill" | "headshot" | "ball" | "medal" | "flag" | "star" | "save" => 3.0,
        "assist" | "knock" | "demo" | "arrest" | "loud" => 1.5,
        "death" => 0.0,
        _ => 2.0,
    }
}

/// the seconds of a clip that go in: around its best mark (several close together count as one), else its end, which is
/// where the hotkey was pressed. A clip not much longer than that goes in whole.
pub fn window(marks: &[Mark], dur: f64) -> (f64, f64) {
    if dur <= TAKE + 0.5 {
        return (0.0, dur.max(0.1));
    }
    let mut m: Vec<(f64, f64)> = marks.iter().map(|(t, k)| (*t, weight(k))).filter(|(t, w)| *w > 0.0 && t.is_finite() && (0.0..=dur).contains(t)).collect();
    m.sort_by(|a, b| a.0.total_cmp(&b.0));
    // the marks that fit in one piece with a second and a half of room, starting from each; on a tie the later ones
    let best = (0..m.len()).map(|i| {
        let j = m.iter().rposition(|x| x.0 - m[i].0 <= TAKE - 1.5).unwrap_or(i);
        (i, j, m[i..=j].iter().map(|x| x.1).sum::<f64>())
    }).fold(None, |b: Option<(usize, usize, f64)>, x| if b.is_none_or(|b| x.2 >= b.2) { Some(x) } else { b });
    let start = match best {
        // most of the room before them: what led up to it
        Some((i, j, _)) => m[i].0 - (TAKE - (m[j].0 - m[i].0)) * 0.65,
        None => dur - TAKE,
    };
    let start = start.clamp(0.0, dur - TAKE);
    (start, start + TAKE)
}

/// one clip of the montage, read and ready to go in
#[derive(Clone, Debug, PartialEq)]
pub struct Piece { pub path: PathBuf, pub sound: bool, pub dur: f64, pub start: f64, pub end: f64 }

/// the pieces onto the timeline, one undo step. The open clip's own piece is cut down to its seconds; when the open edit
/// already has more in it, that stays as it is and the others go after it.
pub fn fill(e: &mut Editor, pieces: &[Piece]) -> usize {
    e.push_hist();
    e.msel.clear();
    e.sel = None;
    let mut n = 0;
    for p in pieces {
        if p.path == e.clip {
            let whole = e.p.segs.len() == 1 && e.p.segs[0].src().is_none() && e.p.segs[0].speed == 1.0;
            if let Some(s) = e.p.segs.first_mut().filter(|_| whole) {
                (s.start, s.end, s.at) = (p.start, p.end, 0.0);
                n += 1;
            }
            continue;
        }
        let ps = p.path.to_string_lossy().to_string();
        e.srcs.insert(ps.clone(), (p.sound, p.dur));
        let at = e.p.segs.iter().map(|s| s.at + s.len()).fold(0.0, f64::max);
        let mut s = Seg::new(p.start, p.end, at);
        s.extra.insert("src".into(), json!(ps));
        if at > 0.0 {
            s.extra.insert("tr".into(), json!("fade"));
            s.extra.insert("td".into(), json!(FADE));
        }
        e.p.segs.push(s);
        n += 1;
    }
    e.normalize_segs();
    e.t = 0.0;
    n
}

/// what the editor asks for once it's open: each file with its marks
pub type Wanted = Vec<(PathBuf, Vec<Mark>)>;

/// the file's length and sound, and which seconds of it (on a worker: ffmpeg is asked). Files without a picture or that
/// can't be read are left out.
pub fn read(ff: &Path, want: Wanted) -> Vec<Piece> {
    let files = want.iter().map(|w| w.0.clone()).collect();
    crate::ed_library::probe_all(ff, files).into_iter().zip(want).filter_map(|((path, vw, sound, dur), (_, marks))| {
        let dur = dur.filter(|d| vw > 0 && *d > 0.1)?;
        let (start, end) = window(&marks, dur);
        Some(Piece { path, sound, dur, start, end })
    }).collect()
}

thread_local! {
    static QUEUE: RefCell<Option<(Wanted, Instant)>> = const { RefCell::new(None) };
}

/// these go in once the editor is open
pub fn queue(w: Wanted) { QUEUE.with(|q| *q.borrow_mut() = Some((w, Instant::now()))); }

/// the editor is open: the montage it was opened for, once, and only if that was asked a moment ago
pub fn take() -> Option<Wanted> {
    QUEUE.with(|q| q.borrow_mut().take()).filter(|(_, at)| at.elapsed() < Duration::from_secs(120)).map(|(w, _)| w)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(v: &[(f64, &str)]) -> Vec<Mark> { v.iter().map(|(t, k)| (*t, k.to_string())).collect() }

    #[test]
    fn without_a_mark_its_the_end() {
        assert_eq!(window(&[], 30.0), (24.0, 30.0));
        assert_eq!(window(&m(&[(10.0, "death")]), 30.0), (24.0, 30.0), "a death isn't the moment");
        assert_eq!(window(&m(&[(99.0, "ace"), (f64::NAN, "ace"), (-1.0, "")]), 30.0), (24.0, 30.0), "marks outside the clip don't count");
        assert_eq!(window(&m(&[(1.0, "ace")]), 5.0), (0.0, 5.0), "a short clip goes in whole");
        assert_eq!(window(&[], 6.4), (0.0, 6.4));
    }

    #[test]
    fn the_best_mark_is_in_it_with_more_room_before() {
        let (a, b) = window(&m(&[(12.0, "kill")]), 30.0);
        assert!((b - a - TAKE).abs() < 1e-9 && (a - 8.1).abs() < 1e-9, "{a}");
        // near an edge it stays inside the clip
        assert_eq!(window(&m(&[(1.0, "kill")]), 30.0), (0.0, 6.0));
        assert_eq!(window(&m(&[(29.8, "kill")]), 30.0), (24.0, 30.0));
        // an ace beats a kill, two kills close together beat one, the later of two equals
        let has = |marks: &[(f64, &str)], t: f64| { let (a, b) = window(&m(marks), 60.0); a <= t && t <= b };
        assert!(has(&[(10.0, "ace"), (40.0, "kill")], 10.0));
        assert!(has(&[(10.0, "kill"), (30.0, "kill"), (33.0, "kill")], 30.0) && has(&[(10.0, "kill"), (30.0, "kill"), (33.0, "kill")], 33.0));
        assert!(has(&[(10.0, "kill"), (40.0, "kill")], 40.0));
        assert!(has(&[(10.0, ""), (40.0, "kill")], 10.0), "the person's own bookmark");
    }

    fn piece(p: &str, start: f64, end: f64) -> Piece { Piece { path: p.into(), sound: true, dur: 30.0, start, end } }

    #[test]
    fn the_pieces_follow_each_other_with_a_fade() {
        let mut e = Editor::new("/c/a.mp4".into(), "a".into(), 30.0, 1920, 1080);
        let n = e.hist.len();
        assert_eq!(fill(&mut e, &[piece("/c/a.mp4", 10.0, 16.0), piece("/c/b.mp4", 24.0, 30.0), piece("/c/c.mp4", 0.0, 4.0)]), 3);
        let v: Vec<_> = e.p.segs.iter().map(|s| (s.start, s.end, s.at, s.tr().to_string())).collect();
        assert_eq!(v, vec![(10.0, 16.0, 0.0, String::new()), (24.0, 30.0, 6.0, "fade".into()), (0.0, 4.0, 12.0, "fade".into())]);
        assert_eq!(e.p.segs[1].td(), FADE);
        assert_eq!(e.other_files(), vec!["/c/b.mp4".to_string(), "/c/c.mp4".to_string()]);
        assert_eq!(e.total(), 16.0);
        assert_eq!(e.hist.len(), n + 1, "one Ctrl+Z takes it back");
        let back = crate::editor::Proj::from_state(&e.p.state_json(), 30.0);
        assert_eq!(back, e.p, "saved like any other edit");
    }

    #[test]
    fn an_edit_that_was_there_already_isnt_changed() {
        let mut e = Editor::new("/c/a.mp4".into(), "a".into(), 30.0, 1920, 1080);
        (e.p.segs[0].start, e.p.segs[0].end) = (0.0, 5.0);
        e.p.segs.push(Seg::new(20.0, 25.0, 5.0));
        let was = e.p.segs.clone();
        assert_eq!(fill(&mut e, &[piece("/c/a.mp4", 10.0, 16.0), piece("/c/b.mp4", 24.0, 30.0)]), 1);
        assert_eq!(e.p.segs[..2], was[..]);
        assert_eq!(e.p.segs[2].at, 10.0);
    }

    #[test]
    fn the_queue_is_taken_once() {
        queue(vec![("/c/a.mp4".into(), vec![])]);
        assert_eq!(take().map(|w| w.len()), Some(1));
        assert!(take().is_none());
    }
}
