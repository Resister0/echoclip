//! A page of Community that isn't here yet: the one before it stays until its clips came, so nobody sees a half-empty stand-in
//! for a fifth of a second (23 Dec 2026). When the server is slow the new page opens after `AT_MOST` and says it's loading.
use std::cell::Cell;
use std::time::Duration;

pub const AT_MOST: Duration = Duration::from_millis(600);

/// what opens when the wait is over
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Next {
    /// another page, this far down
    Page(f32),
    /// another tab of the page that is open
    Tab,
}

thread_local! {
    static NOW: Cell<Option<Next>> = const { Cell::new(None) };
    /// one more with every wait, so the clock of the one before does nothing
    static NTH: Cell<u32> = const { Cell::new(0) };
}

pub fn begin(next: Next) -> u32 {
    // a page that is on its way stays one when a tab of it is pressed
    let next = match (next, NOW.get()) {
        (Next::Tab, Some(p)) => p,
        _ => next,
    };
    NOW.set(Some(next));
    NTH.set(NTH.get().wrapping_add(1));
    NTH.get()
}
pub fn on() -> bool {
    NOW.get().is_some()
}
/// is this wait still the one that counts?
pub fn is(nth: u32) -> bool {
    on() && NTH.get() == nth
}
pub fn end() -> Option<Next> {
    NOW.take()
}
/// how far down the page on top is: one that didn't open yet can't have been scrolled
pub fn depth(shown: f32) -> f32 {
    match NOW.get() {
        Some(Next::Page(y)) => y,
        _ => shown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_wait_counts() {
        let a = begin(Next::Page(0.0));
        let b = begin(Next::Page(40.0));
        assert!(!is(a) && is(b));
        assert_eq!(depth(900.0), 40.0, "the page still in sight isn't the one on top");
        let c = begin(Next::Tab);
        assert!(is(c));
        assert_eq!((end(), end()), (Some(Next::Page(40.0)), None), "a tab pressed meanwhile still opens the page");
        assert!(!is(c) && !on());
        assert_eq!(depth(900.0), 900.0);
        begin(Next::Tab);
        assert_eq!((depth(900.0), end()), (900.0, Some(Next::Tab)));
    }
}
