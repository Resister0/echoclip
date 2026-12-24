//! Is a game running right now? Whoever starts a long job (a copy for Discord, a trim, an export) asks here: next to a game it runs below normal
//! priority, so the game gets the processor first (24 Dec 2026). Without a game it's as fast as it can. The watch loop (rec_core.rs) says it
//! every 2 seconds, so asking costs nothing and looks at no program.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// the server's switch (off:game_first): long jobs run as before
pub static OFF: AtomicBool = AtomicBool::new(false);
static SEEN: AtomicU64 = AtomicU64::new(0);
const STILL: u64 = 15_000;

/// the watch loop: a game runs
pub fn seen() {
    SEEN.store(super::now_ms(), Ordering::Relaxed);
}
pub fn runs() -> bool {
    !OFF.load(Ordering::Relaxed) && lately(SEEN.load(Ordering::Relaxed), super::now_ms())
}
fn lately(seen: u64, now: u64) -> bool {
    seen > 0 && now.saturating_sub(seen) < STILL
}

/// this program goes behind the game that runs; without one nothing changes
pub fn behind(c: &mut std::process::Command) {
    if runs() {
        super::save::behind(c);
    }
}

/// The smaller copy for a link that works already: nobody waits for it, so while a game runs it's put off, 5 minutes at a time. Not for longer
/// than 4 hours: after a day the server keeps the big file.
pub(super) fn puts_off(created: u64, now: u64) -> bool {
    put_off(runs(), created, now)
}
fn put_off(game: bool, created: u64, now: u64) -> bool {
    game && created > 0 && now < created + 4 * 3600
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_counts_until_a_few_looks_missed_it() {
        assert!(!lately(0, 5_000), "none was ever seen");
        assert!(lately(100_000, 102_000) && lately(100_000, 114_000));
        assert!(!lately(100_000, 115_000), "closed");
        assert!(lately(100_000, 99_000), "the clock was set back");
    }

    #[test]
    fn a_smaller_copy_waits_for_the_game_but_not_for_ever() {
        assert!(put_off(true, 1000, 1000 + 3600) && !put_off(false, 1000, 1010), "only while a game runs");
        assert!(!put_off(true, 1000, 1000 + 4 * 3600), "the server gives up after a day");
        assert!(!put_off(true, 0, 5), "one from an older Echo doesn't say how old it is");
    }
}
