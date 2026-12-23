//! One undo step per slider drag or typing burst in the editor. The edit from before the burst waits here until the burst ends:
//! the slider is let go, the pointer goes down somewhere else, another control is used, Back or Undo.
//!
//! Before 23 Dec 2026 a burst of typing only ended with a slider's commit. Until then the text box kept the words of the last text
//! when another one was picked, Undo skipped what was typed, and Back didn't ask about it.
use crate::editor::{Editor, Proj};
use std::cell::RefCell;
use std::time::{Duration, Instant};

thread_local! {
    /// (what is changed, the edit before it, the last change)
    static LIVE: RefCell<Option<(String, Proj, Instant)>> = const { RefCell::new(None) };
}
/// the same slider goes on after this long: a new undo step
const PAUSE: Duration = Duration::from_millis(1200);

pub fn on() -> bool {
    LIVE.with(|l| l.borrow().is_some())
}

/// the editor closed
pub fn forget() {
    LIVE.with(|l| *l.borrow_mut() = None);
}

/// `key` changes (a slider's "size-live" and "size" are one thing)
pub fn live(e: &mut Editor, key: &str) {
    let key = key.trim_end_matches("-live");
    let goes_on = LIVE.with(|l| match l.borrow_mut().as_mut() {
        Some((k, _, t)) if k == key && t.elapsed() < PAUSE => {
            *t = Instant::now();
            true
        }
        _ => false,
    });
    if !goes_on {
        end(e);
        LIVE.with(|l| *l.borrow_mut() = Some((key.into(), e.p.clone(), Instant::now())));
    }
}

/// something else than `key` is used now
pub fn end_unless(e: &mut Editor, key: &str) {
    if LIVE.with(|l| l.borrow().as_ref().is_some_and(|(k, ..)| k != key.trim_end_matches("-live"))) {
        end(e);
    }
}

/// the burst is over: what it changed is one undo step
pub fn end(e: &mut Editor) {
    if let Some((_, before, _)) = LIVE.with(|l| l.borrow_mut().take()) {
        if before != e.p {
            e.hist.push(before);
            e.fut.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(e: &mut Editor, i: usize, s: &str) {
        live(e, "text");
        (e.p.texts[i].text, e.p.texts[i].raw) = (s.into(), s.into());
    }

    #[test]
    fn typed_words_are_an_undo_step_once_something_else_is_used() {
        let mut e = Editor::new("/nowhere/clip.mp4".into(), "clip".into(), 20.0, 64, 64);
        e.add_text();
        e.hist.clear(); // a project that was opened again
        typed(&mut e, 0, "a");
        typed(&mut e, 0, "ab");
        assert!(on() && e.hist.is_empty());
        end_unless(&mut e, "text");
        assert!(on(), "still typing");
        end(&mut e);
        assert!(!on() && e.hist.len() == 1, "Back asks, and Undo has it");
        e.undo();
        assert_eq!(e.p.texts[0].text, "Text");
        // another control in the middle of it: the typing is its own step, before the other one
        typed(&mut e, 0, "c");
        live(&mut e, "size-live");
        e.p.texts[0].size = 0.3;
        live(&mut e, "size");
        end(&mut e);
        assert_eq!(e.hist.len(), 2);
        e.undo();
        assert_eq!((e.p.texts[0].text.as_str(), e.p.texts[0].size != 0.3), ("c", true));
        // nothing changed: no step
        live(&mut e, "size-live");
        end(&mut e);
        assert_eq!(e.hist.len(), 1);
        forget();
    }
}
