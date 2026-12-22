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
