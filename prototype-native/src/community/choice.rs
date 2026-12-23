//! The one question for people who had Echo before Community: do you want it? The same choice stands in the setup for new
//! people. It must never come twice and never in the way, so everything that decides it is here, with no window; the window
//! side is home_inbox.rs (mod choice).

/// what's going on right now
#[derive(Clone, Debug, Default)]
pub struct Look {
    /// yes or no was said already: in the setup, in Settings or to this question
    pub chosen: bool,
    /// the server says there's enough to see, and Community isn't switched off for everybody
    pub offered: bool,
    pub home: bool,
    /// the window is there and in front
    pub front: bool,
    pub game: bool,
    pub playing: bool,
    /// the setup, the tour, What's new (or it's still to come), a dialog, a menu, the editor or another window is open
    pub other: bool,
}

/// how many quiet seconds on Home come before it, so it doesn't jump out at a click
pub const CALM: u32 = 4;

/// the moment is right; nothing is written down yet
pub fn quiet(l: &Look) -> bool {
    !l.chosen && l.offered && l.home && l.front && !l.game && !l.playing && !l.other
}

/// called once a second. calm = quiet seconds in a row; once = writes down that it was asked and says no when it was before, or when
/// it can't be written. That happens before anything shows, so a crash can't bring the question back.
pub fn ask(calm: &mut u32, l: &Look, once: impl FnOnce() -> bool) -> bool {
    if !quiet(l) {
        *calm = 0;
        return false;
    }
    *calm += 1;
    if *calm < CALM {
        return false;
    }
    *calm = 0;
    once()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn good() -> Look {
        Look { offered: true, home: true, front: true, ..Default::default() }
    }
    /// a minute with these; asked = what native_ui.json remembers, writes = the file can be written
    fn minute(l: &Look, asked: &Cell<bool>, writes: bool) -> usize {
        let mut calm = 0;
        (0..60).filter(|_| ask(&mut calm, l, || !asked.get() && writes && !asked.replace(true))).count()
    }

    #[test]
    fn never_chosen_is_asked_once() {
        let asked = Cell::new(false);
        assert_eq!(minute(&good(), &asked, true), 1);
        // closed, a crash right after, an update, a beta and back: what's written down stays
        for _ in 0..3 {
            assert_eq!(minute(&good(), &asked, true), 0);
        }
    }

    #[test]
    fn an_answer_anywhere_means_never() {
        // chosen in the setup or in Settings; also when native_ui.json is gone and only the setting is left
        let asked = Cell::new(false);
        assert_eq!(minute(&Look { chosen: true, ..good() }, &asked, true), 0);
        assert!(!asked.get());
    }

    #[test]
    fn a_full_disk_means_never() {
        assert_eq!(minute(&good(), &Cell::new(false), false), 0);
    }

    #[test]
    fn it_waits_without_using_up_its_one_time() {
        let asked = Cell::new(false);
        for l in [
            Look { offered: false, ..good() },
            Look { home: false, ..good() },
            Look { front: false, ..good() },
            Look { game: true, ..good() },
            Look { playing: true, ..good() },
            Look { other: true, ..good() },
        ] {
            assert_eq!(minute(&l, &asked, true), 0, "{l:?}");
            assert!(!asked.get(), "{l:?}");
        }
        assert_eq!(minute(&good(), &asked, true), 1, "it comes later, once");
    }

    #[test]
    fn a_click_somewhere_starts_the_seconds_again() {
        let (mut calm, asked) = (0, Cell::new(0));
        let once = || { asked.set(asked.get() + 1); true };
        for i in 0..CALM * 10 {
            ask(&mut calm, &Look { other: i % CALM == 0, ..good() }, once);
        }
        assert_eq!(asked.get(), 0);
    }
}
