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

impl Editor {
    pub fn logo_inside(&self, preset: &str, w: u32, h: u32) -> Logo {
        // the same part as the export's: a piece's own place counts only while the edit itself is cut (ed_place.rs `way`)
        let cut = self.cut_for(preset, w, h);
        let own_places = self.p.vertical.is_some() && (preset != "tt" || self.tiktok_goes_along());
        let all = self.p.vertical.filter(|_| own_places).unwrap_or(0.5);
        let mut asked: Vec<(&Path, bool)> = vec![];
        let mut parts = vec![];
        for g in self.export_pieces() {
            let f = g.src().map_or(self.clip.as_path(), Path::new);
            let has = asked.iter().find(|a| a.0 == f).map(|a| a.1).unwrap_or_else(|| {
                asked.push((f, wmark::in_picture(f)));
                asked[asked.len() - 1].1
            });
            let place = crate::ed_place::own(g, self.down()).filter(|_| own_places).unwrap_or(all);
            parts.push((g.len(), has && !g.vhide() && cut.as_ref().is_none_or(|c| c.keeps_corner(place, w, h))));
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
        let mut e = Editor::new("/x/a.mp4".into(), "a".into(), 10.0, 1920, 1080);
        e.p.vertical = Some(0.5);
        let c = e.cut_for("", 1920, 1080).unwrap();
        let stays = |p: f64| c.keeps_corner(p, 1920, 1080);
        assert!(!stays(0.5) && !stays(0.0) && !stays(0.75));
        assert!(stays(1.0) && stays(0.85), "the frame at the right side");
        assert!(e.cut_for("", 1080, 1920).unwrap().keeps_corner(0.5, 1080, 1920), "9:16 already");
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
