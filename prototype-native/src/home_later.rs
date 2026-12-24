//! Home and a clip that comes while you're busy: the one in its picture plays, or you page through the list. It used to stay away for good
//! then; now it's shown a minute after that ended. Also fills Home again when something on it is known later.

use super::PAGING_QUIET;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

thread_local! {
    /// a new clip came while the one on show played or you paged
    static LATER: Cell<Option<Instant>> = const { Cell::new(None) };
    /// fills Home (set by every fill)
    static REFILL: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

pub fn fills(f: Rc<dyn Fn()>) {
    REFILL.with(|r| *r.borrow_mut() = Some(f));
}

/// fills Home again: a clip's details are known, or a new clip has waited long enough
pub fn fill() {
    if let Some(f) = REFILL.with(|r| r.borrow().clone()) {
        f();
    }
}

/// `came` = a new clip is on the list since the last fill, `busy` = something plays or you page
pub fn now(came: bool, busy: bool) -> bool {
    if came && busy {
        look_later();
    }
    LATER.with(|l| goes_now(l, came, busy, Instant::now()))
}

/// Home is only filled when something changes, so while a clip waits it looks by itself once a minute (one timer, never two)
fn look_later() {
    thread_local! { static LOOKING: Cell<bool> = const { Cell::new(false) }; }
    if LOOKING.with(|l| l.replace(true)) {
        return;
    }
    slint::Timer::single_shot(PAGING_QUIET + std::time::Duration::from_secs(1), || {
        LOOKING.with(|l| l.set(false));
        if LATER.with(|l| l.get().is_some()) {
            fill();
            if LATER.with(|l| l.get().is_some()) {
                look_later();
            }
        }
    });
}

/// Does Home go to the newest clip now? `busy` = the one on show plays, or you are paging: then it waits, a minute at least, so a
/// clip that just ended isn't taken away before its buttons were used.
fn goes_now(later: &Cell<Option<Instant>>, came: bool, busy: bool, now: Instant) -> bool {
    if busy {
        if came || later.get().is_some() {
            later.set(Some(now));
        }
        return false;
    }
    let waited = later.get().is_some_and(|t| now.saturating_duration_since(t) >= PAGING_QUIET);
    if came || waited {
        later.set(None);
    }
    came || waited
}

/// The clip in Home's picture was closed: a new one that waits is shown a minute from now. Home is only filled when something
/// changes, so it looks by itself then
pub fn stopped() {
    if LATER.with(|l| l.get().is_none()) {
        return;
    }
    LATER.with(|l| l.set(Some(Instant::now())));
    slint::Timer::single_shot(PAGING_QUIET + std::time::Duration::from_secs(1), fill);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_clip_that_came_while_one_played_is_shown_a_minute_later() {
        let (l, t) = (Cell::new(None), Instant::now());
        let at = |s: u64| t + Duration::from_secs(s);
        assert!(goes_now(&l, true, false, t), "nothing plays: at once, as before");
        assert!(!goes_now(&l, true, true, at(1)));
        assert!(!goes_now(&l, false, true, at(100)), "still playing");
        assert!(!goes_now(&l, false, false, at(120)), "it just ended: its buttons stay for a moment");
        assert!(goes_now(&l, false, false, at(161)));
        assert!(!goes_now(&l, false, false, at(400)), "once");
    }
}
