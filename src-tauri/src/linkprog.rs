//! A share link's copy (fetched, converted, sent) shows in the progress boxes like an upload, and its Cancel is for
//! that clip: it's cleared when the link starts and when it's done, not for other clips (16 Dec 2026, bug hunt C3).

use super::*;

/// a share link's copy shows in the progress boxes through UP_PROGRESS (rel + stage: "fetch" /
/// "h264" / "convert" / "send"). Cleared - and a Cancel reset - when it goes out of scope.
pub(crate) struct LinkProg { rel: String }

impl LinkProg {
    pub(crate) fn begin(rel: &str, dest: &str) -> LinkProg {
        crate::recorder::clear_cancel(rel);
        let mut p = UP_PROGRESS.lock().unwrap();
        if p.count == 0 { p.idx = 1; p.count = 1; }
        p.rel = rel.to_string(); p.got = 0; p.total = 0; p.dest = dest.to_string(); p.stage.clear(); p.stage_f = 0.0;
        LinkProg { rel: rel.to_string() }
    }
    pub(crate) fn stage(&self, s: &str, f: f64) {
        let mut p = UP_PROGRESS.lock().unwrap();
        if p.rel == self.rel { if p.stage != s { p.stage = s.to_string(); } p.stage_f = f as f32; }
    }
    pub(crate) fn bytes(&self, b: u64, t: u64) {
        let mut p = UP_PROGRESS.lock().unwrap();
        if p.rel == self.rel { p.got = b; if t > 0 { p.total = t; } }
    }
}

/// How far a clip is on its way up, as one line from 0 to 1: the copy made first is most of it, then what's sent. `from` = where the copy
/// left the line. A copy given up part way (it would have been bigger) leaves it where it stands. The link's box and the clip's card both ask
/// here: they each had their own sum, and one said 94 % where the other said 65 % (24 Dec 2026). None = nothing to go by yet
pub fn up_line(making: Option<f64>, sent: Option<f64>, from: &mut f64) -> Option<f64> {
    match (making, sent) {
        (Some(f), _) => {
            *from = f.clamp(0.0, 1.0) * 0.8;
            Some(*from)
        }
        (None, Some(f)) => Some(*from + f.clamp(0.0, 1.0) * (1.0 - *from)),
        _ => None,
    }
}
/// a share link's upload is this much of its bar: the link and its Discord copy come after it
pub const LINK_UP: f64 = 0.9;

impl Drop for LinkProg {
    fn drop(&mut self) {
        let mut p = UP_PROGRESS.lock().unwrap();
        if p.rel == self.rel { p.rel.clear(); p.stage.clear(); if p.idx >= p.count { p.idx = 0; p.count = 0; } }
        drop(p);
        crate::recorder::clear_cancel(&self.rel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_given_up_leaves_the_bar_where_it_stands() {
        let near = |got: Option<f64>, want: f64| assert!(got.is_some_and(|g| (g - want).abs() < 1e-9), "{got:?}, not {want}");
        let mut from = 0.0;
        near(up_line(Some(0.1), None, &mut from), 0.08); // 8 % of the way when the copy is given up
        near(up_line(None, Some(0.5), &mut from), 0.54); // not 0.9 as if the copy was done
        near(up_line(None, Some(1.0), &mut from), 1.0);
        // a whole copy, then sending; and no copy at all
        let mut from = 0.0;
        near(up_line(Some(1.0), None, &mut from), 0.8);
        near(up_line(None, Some(0.5), &mut from), 0.9);
        near(up_line(None, Some(0.25), &mut 0.0), 0.25);
        assert_eq!(up_line(None, None, &mut 0.0), None);
    }

    #[test]
    fn a_links_progress_and_cancel_are_its_own() {
        let _turn = crate::recorder::upcancel::TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let lp = LinkProg::begin("Game/link.mp4", "Echo Cloud");
        assert_eq!(UP_PROGRESS.lock().unwrap().rel, "Game/link.mp4");
        crate::recorder::cancel_upload();
        assert!(crate::recorder::up_cancelled("Game/link.mp4"));
        drop(lp);
        assert!(UP_PROGRESS.lock().unwrap().rel.is_empty(), "the box lets go");
        assert!(!crate::recorder::up_cancelled("Game/link.mp4"), "its Cancel is done with it");
    }
}
