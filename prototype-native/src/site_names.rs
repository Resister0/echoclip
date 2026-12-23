//! A clip renamed on echoclip.link gets the same name on this PC. The answer with the views also has the titles typed on
//! the site; each is done once per typing, so a file renamed here afterwards keeps its name. This file decides; the rename
//! itself is Echo's own (library.rs), started from copy.rs.

use serde_json::Value;
use std::time::{Duration, Instant};

thread_local! {
    static ASKED: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

/// Echo's window is in front again: a link may have been ended, or a clip renamed, on the website meanwhile
pub fn focused() {
    if ASKED.with(|t| t.get()).is_none_or(|t| t.elapsed() > Duration::from_secs(30)) {
        ASKED.with(|t| t.set(Some(Instant::now())));
        crate::cloud::refresh_views();
    }
}

#[derive(Debug, PartialEq)]
pub enum Step {
    Rename(String),
    /// nothing to do for this title, now or later
    Done,
    /// not now: the clip is open, being sent, or not on this PC
    Later,
}

/// is this title new here? `done` = {link id: when the title that was done last was typed}
pub fn is_new(done: &Value, id: &str, at: u64) -> bool {
    at > done[id].as_u64().unwrap_or(0)
}

pub fn mark(mut done: Value, id: &str, at: u64) -> Value {
    if !done.is_object() {
        done = serde_json::json!({});
    }
    done[id] = at.into();
    done
}

/// file names end at 255 bytes on Linux: what's left has room for " (2)", " (Echo)" and the names of the pictures made from it
const LONGEST: usize = 180;

/// shown = the clip's name now; here = its file is on this PC; taken(name) = another clip has that name
pub fn step(title: &str, shown: &str, here: bool, in_use: bool, taken: impl Fn(&str) -> bool) -> Step {
    if !here || in_use {
        return Step::Later;
    }
    let mut want = crate::file_name::clip_name(title);
    while want.len() > LONGEST {
        want.pop();
    }
    let want = want.trim_end_matches(['.', ' ']);
    if want.is_empty() {
        return Step::Done;
    }
    for n in 1..=50 {
        let name = if n == 1 { want.to_string() } else { format!("{want} ({n})") };
        if name == shown {
            return Step::Done;
        }
        if !taken(&name) {
            return Step::Rename(name);
        }
    }
    Step::Done
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn each_title_is_done_once() {
        let done = mark(Value::Null, "ab12cd34", 100);
        assert!(!is_new(&done, "ab12cd34", 100));
        assert!(is_new(&done, "ab12cd34", 101), "typed again on the site");
        assert!(is_new(&done, "other123", 1));
        assert_eq!(mark(done, "other123", 5), json!({"ab12cd34": 100, "other123": 5}));
    }

    #[test]
    fn a_title_becomes_a_file_name() {
        let free = |_: &str| false;
        assert_eq!(step("The bridge", "Minecraft 2026-11-28", true, false, free), Step::Rename("The bridge".into()));
        // what a file name can't have goes; a path never gets through
        assert_eq!(step("1v4: clutch?", "x", true, false, free), Step::Rename("1v4\u{A789} clutch".into()));
        let Step::Rename(p) = step("../../.ssh/keys", "x", true, false, free) else { panic!() };
        assert!(!p.contains('/') && !p.contains('\\') && !p.starts_with('.'), "{p}");
        assert_eq!(step("???", "x", true, false, free), Step::Done);
        let Step::Rename(long) = step(&"å".repeat(120), "x", true, false, free) else { panic!() };
        assert!(long.len() <= LONGEST && long.chars().all(|c| c == 'å'));
    }

    #[test]
    fn a_clip_in_use_or_elsewhere_waits() {
        assert_eq!(step("New", "Old", true, true, |_| false), Step::Later);
        assert_eq!(step("New", "Old", false, false, |_| false), Step::Later);
    }

    #[test]
    fn another_clip_keeps_its_name() {
        assert_eq!(step("Ace", "Old", true, false, |n| n == "Ace"), Step::Rename("Ace (2)".into()));
        assert_eq!(step("Ace", "Ace (2)", true, false, |n| n == "Ace"), Step::Done);
        assert_eq!(step("Ace", "Ace", true, false, |_| true), Step::Done);
    }
}
