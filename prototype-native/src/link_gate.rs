//! Share links without Echo Cloud (4 Dec 2026): what to do before a link is made. With only a cloud of your own
//! (Google Drive, ...) the first link says once what kind of link it is (that cloud's own share link, no video in
//! Discord, no view count); with no cloud at all there is no link, only a box that says why. The boxes are in copy.rs.

#[derive(Debug, PartialEq)]
pub enum Gate {
    /// make the link
    Go,
    /// not signed in to anything
    NoCloud,
    /// only your own cloud, and this is the first link: say which cloud makes it
    OwnFirst(String),
}

/// providers = the clouds signed in to ("echocloud", "gdrive", ...); warned = that box was answered before
pub fn decide(providers: &[String], warned: bool) -> Gate {
    if providers.is_empty() {
        return Gate::NoCloud;
    }
    if providers.iter().any(|p| p == "echocloud") || warned {
        return Gate::Go;
    }
    // Filen makes no links at all: copy_link says so itself
    match providers.iter().find(|p| *p != "filen") {
        Some(p) => Gate::OwnFirst(p.clone()),
        None => Gate::Go,
    }
}

// ---------- the clip somebody wanted to share before signing in ----------
use std::path::PathBuf;
use std::time::{Duration, Instant};

thread_local! {
    static WAITS: std::cell::Cell<Option<(PathBuf, Instant)>> = const { std::cell::Cell::new(None) };
}

/// "Sign in" was pressed on the way to a link: the click on the clip was forgotten, and the clip had to be found again
pub fn remember(clip: PathBuf) {
    WAITS.set(Some((clip, Instant::now())));
}
/// Signed in: the clip to open the link menu for. By its file, never by its place in the list, or another clip could be shared.
/// A click from more than a quarter of an hour ago is forgotten, as with a plan (cloud_live.rs)
pub fn waiting() -> Option<PathBuf> {
    fresh(WAITS.take(), Instant::now())
}
fn fresh(w: Option<(PathBuf, Instant)>, now: Instant) -> Option<PathBuf> {
    w.filter(|(_, at)| now.saturating_duration_since(*at) < Duration::from_secs(900)).map(|(p, _)| p)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_clip_waits_for_the_sign_in() {
        remember("a.mp4".into());
        assert_eq!(waiting(), Some("a.mp4".into()));
        assert_eq!(waiting(), None, "once");
        let at = Instant::now();
        assert_eq!(fresh(Some(("a.mp4".into(), at)), at + Duration::from_secs(899)), Some("a.mp4".into()));
        assert_eq!(fresh(Some(("a.mp4".into(), at)), at + Duration::from_secs(901)), None);
    }
    fn v(x: &[&str]) -> Vec<String> {
        x.iter().map(|s| s.to_string()).collect()
    }
    #[test]
    fn what_comes_before_a_link() {
        assert_eq!(decide(&[], false), Gate::NoCloud);
        assert_eq!(decide(&v(&["echocloud", "gdrive"]), false), Gate::Go);
        assert_eq!(decide(&v(&["gdrive"]), false), Gate::OwnFirst("gdrive".into()));
        assert_eq!(decide(&v(&["gdrive"]), true), Gate::Go);
        assert_eq!(decide(&v(&["filen"]), false), Gate::Go);
    }
}
