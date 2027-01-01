//! The part of the editor's side panel that belongs to the vertical 9:16 video: the webcam on top (ed_cam.rs), and
//! a piece's own place for the frame (ed_place.rs). ui/ed_vertical.slint draws it and sends its changes through Ed.set,
//! pl_actions.rs fills in the values.
use crate::editor::Editor;

/// what the panel changes
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part { Cam, Own }

impl Part {
    pub fn parse(s: &str) -> Option<Part> {
        Some(match s { "vert-cam" => Part::Cam, "vert-own" => Part::Own, _ => return None })
    }
}

/// a change in the panel; false = not one of its values
pub fn set(e: &mut Editor, key: &str, val: &str) -> bool {
    let Some(p) = Part::parse(key) else { return false };
    e.push_hist();
    match p {
        Part::Cam => e.cam_switch(val == "1"),
        Part::Own => {
            let t = e.t;
            e.choose_own(val == "1");
            if e.t != t { crate::pl_actions::with_mpv(|m| e.seek_out(m, true)); }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panels_words() {
        assert_eq!(Part::parse("vert-cam"), Some(Part::Cam));
        assert_eq!(Part::parse("vert-own"), Some(Part::Own));
        assert_eq!(Part::parse("mute"), None);
    }

    #[test]
    fn the_switch_is_one_undo_step_and_keeps_the_box() {
        let mut e = Editor::new("/c/a.mp4".into(), "a".into(), 20.0, 1920, 1080);
        e.p.vertical = Some(0.5);
        let n = e.hist.len();
        assert!(set(&mut e, "vert-cam", "1"));
        assert_eq!(e.hist.len(), n + 1);
        let mut c = e.cam().expect("on");
        c.x = 0.5;
        e.set_cam(c.clone());
        set(&mut e, "vert-cam", "0");
        assert_eq!(e.cam(), None);
        set(&mut e, "vert-cam", "1");
        assert_eq!(e.cam(), Some(c), "the same box again");
        assert!(!set(&mut e, "mute", "1"));
    }
}
