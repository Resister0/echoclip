//! "Cancel" in an upload box stops the upload of the clip that box shows; uploads of other clips go on.

use super::*;

/// the clip that Cancel was for (the one in the progress box, or the link in its Discord-copy stage): uploads of
/// other clips go on. 16 Dec 2026, bug hunt C3: one Cancel stopped every upload (a background backup then stayed
/// skipped until a restart), and the next upload's start cleared a Cancel just pressed. Empty = all (as before).
static CANCEL_FOR: Mutex<String> = Mutex::new(String::new());
/// the last Cancel an upload stopped for: another one that waits for the same clip stops too
static TAKEN: Mutex<Option<(String, Instant)>> = Mutex::new(None);
pub(super) fn cancelled_since(rel: &str, t: Instant) -> bool {
    TAKEN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|(r, at)| r == rel && *at >= t)
}
/// the clip whose link is in its Discord-copy stage (LINK_STAGE)
pub static LINK_REL: Mutex<String> = Mutex::new(String::new());
/// "Cancel" in an upload box: stops the upload (or link) the box shows
pub fn cancel_upload() {
    let shown = UP_PROGRESS.lock().map(|p| p.rel.clone()).unwrap_or_default();
    let rel = if shown.is_empty() && LINK_STAGE.load(Ordering::Relaxed) { LINK_REL.lock().map(|r| r.clone()).unwrap_or_default() } else { shown };
    if let Ok(mut f) = CANCEL_FOR.lock() { *f = rel; }
    UP_CANCEL.store(true, Ordering::SeqCst);
}
/// "Cancel" in a link's own box: that clip, also when the progress shows another one just then (a backup that started
/// meanwhile was stopped, and the link went on; 23 Dec 2026)
pub fn cancel_upload_of(rel: &str) {
    if let Ok(mut f) = CANCEL_FOR.lock() { *f = rel.into(); }
    UP_CANCEL.store(true, Ordering::SeqCst);
}
/// Cancel was pressed for `rel`'s upload (a link's box knows the clip in lower case)
pub fn up_cancelled(rel: &str) -> bool {
    UP_CANCEL.load(Ordering::SeqCst) && CANCEL_FOR.lock().map_or(true, |f| f.is_empty() || *f == rel || f.to_lowercase() == rel.to_lowercase())
}
/// `rel`'s Cancel, taken (true once); a Cancel for another clip stays
pub fn take_cancel(rel: &str) -> bool {
    if !up_cancelled(rel) { return false; }
    UP_CANCEL.store(false, Ordering::SeqCst);
    if let Ok(mut f) = CANCEL_FOR.lock() { f.clear(); }
    *TAKEN.lock().unwrap_or_else(|e| e.into_inner()) = Some((rel.to_string(), Instant::now()));
    true
}
/// a Cancel for `rel` goes (a new upload of it starts, or its link is done); one for another clip stays
pub fn clear_cancel(rel: &str) {
    let _ = take_cancel(rel);
}
/// `rel`'s Cancel, for the parts uploader's threads
pub(super) fn cancel_for(rel: &str) -> partup::Cancel {
    let rel = rel.to_string();
    std::sync::Arc::new(move || up_cancelled(&rel))
}

/// tests that change the shared progress / Cancel take turns
#[cfg(test)]
pub(crate) static TEST_TURN: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod cancel_tests {
    use super::*;

    /// 16 Dec 2026: Cancel in the box stops the upload it shows; another clip's upload goes on, and a new upload of
    /// another clip doesn't clear it
    #[test]
    fn cancel_stops_only_its_own_upload() {
        let _turn = TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        UP_PROGRESS.lock().unwrap().rel = "Game/a.mp4".into();
        cancel_upload();
        assert!(up_cancelled("Game/a.mp4"));
        assert!(!up_cancelled("Game/b.mp4"), "the backup of another clip goes on");
        clear_cancel("Game/b.mp4"); // another upload starts
        assert!(up_cancelled("Game/a.mp4"), "still cancelled");
        let c = cancel_for("Game/a.mp4");
        assert!(c());
        assert!(take_cancel("Game/a.mp4"));
        assert!(!up_cancelled("Game/a.mp4") && !c(), "taken once");
        let now = Instant::now();
        assert!(cancelled_since("Game/a.mp4", now - Duration::from_secs(5)) && !cancelled_since("Game/a.mp4", now) && !cancelled_since("Game/b.mp4", now - Duration::from_secs(5)));
        // a link's own box while the progress shows a backup of another clip
        cancel_upload_of("game/b.mp4");
        assert!(up_cancelled("Game/b.mp4") && !up_cancelled("Game/a.mp4"));
        assert!(take_cancel("Game/b.mp4"));
        UP_PROGRESS.lock().unwrap().rel.clear();
    }
}
