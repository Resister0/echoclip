//! player extras - mouse-wheel zoom toward the mouse up to 8x + drag to pan (mpv video-zoom /
//! video-pan-x/y, reset per clip), bookmarks from Echo's <thumbs>/<stem>.marks.json (yellow triangles on the seek bar).
use std::cell::Cell;

thread_local! {
    /// zoom factor (1..8) and pan (fractions of the zoomed video, mpv's unit)
    static Z: Cell<(f64, f64, f64)> = const { Cell::new((1.0, 0.0, 0.0)) };
}

fn apply(m: &crate::mpv::Mpv, z: f64, px: f64, py: f64) {
    Z.with(|c| c.set((z, px, py)));
    // without waiting for an answer: while a clip plays mpv gives it only after the current picture, up to 31 ms per step of the
    // wheel at 30 fps, and the zoom stuttered (22 Dec 2026)
    for (k, v) in [("video-zoom", z.log2()), ("video-pan-x", px), ("video-pan-y", py)] {
        m.command_async(&["set", k, &format!("{v:.4}")]);
    }
}
/// keeps the picture covering the view: pan at most (1 - 1/z) / 2 either way
fn clamp_pan(z: f64, p: f64) -> f64 {
    let lim = (1.0 - 1.0 / z) / 2.0;
    p.clamp(-lim, lim)
}

/// wheel at the mouse (fx, fy = 0..1 of the video area): `dir` = notches (+ in / - out, fractions from the glide
/// steps add up to whole notches: 1.25x per notch). Returns true when zoomed.
pub fn wheel(m: &crate::mpv::Mpv, dir: f32, fx: f32, fy: f32) -> bool {
    let (z0, px0, py0) = Z.with(|c| c.get());
    let z1 = (z0 * 1.25f64.powf(dir as f64)).clamp(1.0, 8.0);
    if (z1 - z0).abs() < 1e-6 {
        return z0 > 1.0;
    }
    // the video point under the mouse stays under the mouse
    let (fx, fy) = (fx as f64 - 0.5, fy as f64 - 0.5);
    let (ux, uy) = (fx / z0 - px0, fy / z0 - py0);
    let (px1, py1) = if z1 <= 1.0 { (0.0, 0.0) } else { (clamp_pan(z1, fx / z1 - ux), clamp_pan(z1, fy / z1 - uy)) };
    apply(m, z1, px1, py1);
    z1 > 1.0
}

/// drag while zoomed: (dx, dy) = mouse movement as fractions of the video area
pub fn pan(m: &crate::mpv::Mpv, dx: f32, dy: f32) {
    let (z, px, py) = Z.with(|c| c.get());
    if z <= 1.0 {
        return;
    }
    apply(m, z, clamp_pan(z, px + dx as f64 / z), clamp_pan(z, py + dy as f64 / z));
}

/// new clip / player closed: back to 1x
pub fn reset(m: Option<&crate::mpv::Mpv>) {
    let was = Z.with(|c| c.replace((1.0, 0.0, 0.0)));
    if let (Some(m), true) = (m, was.0 != 1.0 || was.1 != 0.0 || was.2 != 0.0) {
        apply(m, 1.0, 0.0, 0.0);
    }
}

/// Echo's marks for a clip: (seconds, kind, label), from the bookmark hotkey / auto-clips (rec_core writes them on save)
fn marks_raw(path: &std::path::Path, thumbs: &std::path::Path) -> Vec<(f64, String, String)> {
    let Some(stem) = path.file_stem() else { return vec![] };
    let text = std::fs::read_to_string(thumbs.join(format!("{}.marks.json", stem.to_string_lossy()))).unwrap_or_default();
    echo_core::recorder::Bookmark::parse_list(&text).into_iter().map(|b| (b.t, b.k, b.l)).collect()
}

/// Echo's bookmarks for the player (plain ones and auto-clip event marks with their icon kind and label)
pub fn marks(path: &std::path::Path, thumbs: &std::path::Path) -> Vec<crate::Mark> {
    marks_raw(path, thumbs).into_iter().map(|(t, k, l)| crate::Mark { t: t as f32, k: k.into(), l: l.into() }).collect()
}

thread_local! {
    /// editor: (clip, its marks in source seconds with kind/label, the last output marks sent)
    static ED_MARKS: std::cell::RefCell<(std::path::PathBuf, Vec<(f64, String, String)>, Vec<(f32, String, String)>)> = std::cell::RefCell::new(Default::default());
    /// the same for the clip's deaths (deaths.rs)
    static ED_DEATHS: std::cell::RefCell<(std::path::PathBuf, Vec<f32>, Vec<f32>)> = std::cell::RefCell::new(Default::default());
}

/// source seconds -> where they sit on the editor's timeline, through every piece that shows them
fn through_pieces(src: &[f32], e: &crate::editor::Editor) -> Vec<f32> {
    let mut out = vec![];
    for &m in src {
        let m = m as f64;
        for s in &e.p.segs {
            if s.src().is_none() && !s.freeze() && m >= s.start && m < s.end {
                out.push(mark_at(s.at, s.start, s.end, s.speed, s.rev(), m) as f32);
            }
        }
    }
    out
}

/// the same for typed marks (kind + label): source seconds -> where they sit on the editor's timeline
fn typed_through_pieces(src: &[(f64, String, String)], e: &crate::editor::Editor) -> Vec<(f32, String, String)> {
    let mut out = vec![];
    for (t, k, l) in src {
        let m = *t;
        for s in &e.p.segs {
            if s.src().is_none() && !s.freeze() && m >= s.start && m < s.end {
                out.push((mark_at(s.at, s.start, s.end, s.speed, s.rev(), m) as f32, k.clone(), l.clone()));
            }
        }
    }
    out
}
/// Editor ruler: the clip's marks mapped through the pieces (source time -> output time; other files / freeze skip).
pub fn ed_marks(g: &crate::Ed, e: &crate::editor::Editor) {
    ED_MARKS.with(|c| {
        let mut c = c.borrow_mut();
        if c.0 != e.clip {
            let thumbs = crate::library::find_clips_dir().join(".thumbs");
            *c = (e.clip.clone(), marks_raw(&e.clip, &thumbs), vec![]);
        }
        let out = typed_through_pieces(&c.1, e);
        if out != c.2 {
            let marks: Vec<crate::Mark> = out.iter().map(|(t, k, l)| crate::Mark { t: *t, k: k.clone().into(), l: l.clone().into() }).collect();
            g.set_marks(slint::ModelRc::new(slint::VecModel::from(marks)));
            c.2 = out;
        }
    });
    ED_DEATHS.with(|c| {
        let mut c = c.borrow_mut();
        if c.0 != e.clip {
            let thumbs = crate::library::find_clips_dir().join(".thumbs");
            *c = (e.clip.clone(), crate::deaths::read(&e.clip, &thumbs), vec![]);
        }
        let out = through_pieces(&c.1, e);
        if out != c.2 {
            g.set_deaths(slint::ModelRc::new(slint::VecModel::from(out.clone())));
            c.2 = out;
        }
    });
}

/// where a bookmark at `m` s of the clip sits on the editor's timeline in a piece [start, end) placed at `at`. A
/// reversed piece plays from its end (17 Dec 2026, bug hunt 2 E8: the mark sat at the mirrored spot).
fn mark_at(at: f64, start: f64, end: f64, speed: f64, rev: bool, m: f64) -> f64 {
    let off = if rev { end - m } else { m - start };
    at + off / speed.max(0.05)
}

#[cfg(test)]
mod mark_tests {
    #[test]
    fn bookmarks_follow_a_reversed_piece() {
        assert_eq!(super::mark_at(0.0, 10.0, 20.0, 1.0, false, 11.0), 1.0);
        assert_eq!(super::mark_at(0.0, 10.0, 20.0, 1.0, true, 11.0), 9.0);
        assert_eq!(super::mark_at(5.0, 10.0, 20.0, 2.0, true, 12.0), 9.0);
    }
}
