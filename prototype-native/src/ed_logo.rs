//! The Echo logo in an export when the videos in it have one already (an edit of an edit, a montage of edits).
//! It isn't drawn over itself, and the finished file says whether one can be seen (echo_core::recorder::wmark `note`).

use crate::editor::Editor;
use echo_core::recorder::wmark;
use std::path::Path;

/// What the main track's videos bring along into this export
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Logo {
    /// most of the video has it: another would stand on top of it. Else it's drawn, or most of the video would be without
    pub enough: bool,
    /// it can be seen somewhere
    pub some: bool,
}

/// `parts` = each piece's seconds, and whether the logo is to be seen in it
fn of(parts: &[(f64, bool)]) -> Logo {
    let (all, with) = parts.iter().fold((0.0, 0.0), |(a, w), (s, m)| (a + s, if *m { w + s } else { w }));
    Logo { enough: with > 0.0 && with * 2.0 >= all, some: with > 0.0 }
}

/// Is the right corner still in the 9:16 part of a picture `w` by `h`, when that stands at `place` (0 left, 1 right)? The logo's
/// middle is about a tenth of the height from the edge. A picture that is 9:16 already stays whole.
fn stays(place: f64, w: u32, h: u32) -> bool {
    let (w, h) = (w as f64, h as f64);
    let part = (h * 9.0 / 16.0).min(w);
    (place * w - part / 2.0).clamp(0.0, w - part) + part > w - h * 0.1
}

impl Editor {
    pub fn logo_inside(&self, preset: &str, w: u32, h: u32) -> Logo {
        // the same place as the export's crop: a piece's own counts only while the edit itself is 9:16 (ed_place.rs `way`)
        let all = self.p.vertical.or((preset == "tt").then_some(0.5));
        let mut asked: Vec<(&Path, bool)> = vec![];
        let mut parts = vec![];
        for g in self.export_pieces() {
            let f = g.src().map_or(self.clip.as_path(), Path::new);
            let has = asked.iter().find(|a| a.0 == f).map(|a| a.1).unwrap_or_else(|| {
                asked.push((f, wmark::in_picture(f)));
                asked[asked.len() - 1].1
            });
            let place = self.p.vertical.and_then(|_| crate::ed_place::own(g)).or(all);
            parts.push((g.len(), has && !g.vhide() && place.is_none_or(|p| stays(p, w, h))));
        }
        of(&parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Logo = Logo { enough: false, some: false };
    const ALL: Logo = Logo { enough: true, some: true };
    const FEW: Logo = Logo { enough: false, some: true };

    #[test]
    fn what_most_of_the_video_has_decides() {
        assert_eq!(of(&[]), NONE);
        assert_eq!(of(&[(5.0, false), (9.0, false)]), NONE, "plain clips");
        assert_eq!(of(&[(5.0, true)]), ALL, "an edit of an edit");
        assert_eq!(of(&[(60.0, true), (2.0, false)]), ALL, "a short plain clip behind it");
        assert_eq!(of(&[(6.0, true), (30.0, false)]), FEW, "one edit among plain clips");
    }

    #[test]
    fn nine_by_sixteen_takes_the_corner_away_or_not() {
        assert!(!stays(0.5, 1920, 1080) && !stays(0.0, 1920, 1080) && !stays(0.75, 1920, 1080));
        assert!(stays(1.0, 1920, 1080) && stays(0.85, 1920, 1080), "the frame at the right side");
        assert!(stays(0.5, 1080, 1920), "9:16 already");
    }

    #[test]
    fn every_piece_of_the_edit_is_asked() {
        let mut e = Editor::new("/x/a (edit).mp4".into(), "a (edit)".into(), 10.0, 1920, 1080);
        assert_eq!(e.logo_inside("", 1920, 1080), ALL);
        assert_eq!(e.logo_inside("tt", 1920, 1080), NONE);
        e.p.vertical = Some(1.0);
        assert_eq!(e.logo_inside("", 1920, 1080), ALL);
        e.p.vertical = None;
        let mut g = e.p.segs[0].clone();
        g.extra.insert("src".into(), "/x/b.mp4".into());
        for at in [10.0, 20.0] {
            g.at = at;
            e.p.segs.push(g.clone());
        }
        assert_eq!(e.logo_inside("", 1920, 1080), FEW);
    }
}
