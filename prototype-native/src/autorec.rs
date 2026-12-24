//! "Record whole games" (Settings > Quality > Recording): Record starts by itself when a game opens and saves when the
//! game closes, while the clip keys keep working. Only a Record it started itself is stopped - one started with the
//! key or button stays yours. It can wait a while first ("Wait before recording"), so a game that's only opened for a moment
//! isn't recorded. The watch loop asks `step` every 3 s; `act` does what it says.

use std::time::Instant;

#[derive(Debug, PartialEq)]
pub enum Act {
    Nothing,
    Start,
    Stop,
}

/// looks in a row without the game before its recording is saved: a game that restarts itself (launchers, an update)
/// keeps one recording
const GONE_LOOKS: u32 = 2;

/// a game's name and its process. The same process is the same game, whatever its window says: osu! has the song in its title,
/// and every new song ended the Record and began another one (23 Dec 2026). The same name in a new process is a game that
/// started itself again.
pub type Game<'a> = (&'a str, u32);

fn same(a: &(String, u32), b: Option<Game>) -> bool {
    b.is_some_and(|b| a.0 == b.0 || (a.1 != 0 && a.1 == b.1))
}

#[derive(Default)]
pub struct AutoRec {
    /// the game the running Record was started for
    mine: Option<(String, u32)>,
    /// the game whose Record was stopped by hand: not started again until that game closes
    skip: Option<(String, u32)>,
    gone: u32,
    /// the open game and when it was first seen
    since: Option<((String, u32), Instant)>,
}

impl AutoRec {
    /// the open game has been open for the time from the settings
    pub fn waited(&mut self, game: Option<Game>, now: Instant, wait_s: u32) -> bool {
        if !self.since.as_ref().is_some_and(|s| same(&s.0, game)) {
            self.since = game.map(|g| ((g.0.to_string(), g.1), now));
        }
        self.since.as_ref().is_some_and(|s| now.saturating_duration_since(s.1).as_secs() >= wait_s as u64)
    }

    /// `on` = the setting, `game` = the open game, `ready` = the recorder runs and isn't paused, `running` = a Record runs
    pub fn step(&mut self, on: bool, game: Option<Game>, ready: bool, running: bool) -> Act {
        if self.skip.as_ref().is_some_and(|s| !same(s, game)) {
            self.skip = None;
        }
        match (self.mine.clone(), running) {
            (Some(g), true) => {
                if same(&g, game) {
                    // its name and process now, for the next look
                    (self.mine, self.gone) = (game.map(|g| (g.0.to_string(), g.1)), 0);
                    return Act::Nothing;
                }
                self.gone += 1;
                if self.gone < GONE_LOOKS {
                    return Act::Nothing;
                }
                (self.mine, self.gone) = (None, 0);
                Act::Stop
            }
            // stopped by hand (or it couldn't start): leave this game alone until it closes
            (Some(g), false) => {
                (self.skip, self.mine, self.gone) = (Some(g), None, 0);
                Act::Nothing
            }
            (None, true) => Act::Nothing,
            (None, false) => match game {
                Some(g) if on && ready && self.skip.is_none() => {
                    self.mine = Some((g.0.to_string(), g.1));
                    Act::Start
                }
                _ => Act::Nothing,
            },
        }
    }
}

/// The popup says why: a Record nobody pressed anything for looked like a mistake, and ran for an hour (23 Dec 2026). The switch's name
/// comes first: on Windows a popup's second line is cut after about 40 letters
pub fn why(game: &str) -> String {
    format!("{} · {game}", crate::i18n::tr("Record whole games"))
}

/// Start right here (the next look must see it running); saving can take a while, so it runs on its own thread.
pub fn act(a: Act, game: &str) {
    use crate::rec_core::{do_session, rec_for_recording, session_for};
    let running = || rec_for_recording().is_some_and(|r| r.session_secs().is_some());
    match a {
        // (one started with the key or button may still be starting: a second press would call it off)
        Act::Start if !running() && !echo_core::recorder::recstart::starting() => {
            echo_core::recorder::log_line(&format!("session: Record whole games starts one ({game} opened)"));
            let _ = session_for(game);
        }
        Act::Stop => {
            std::thread::spawn(move || {
                if running() {
                    let _ = do_session();
                }
            });
        }
        _ => {}
    }
}

/// At start: a Record that a crash or a power cut cut off is saved in the background (echo-core recfeed.rs), with a
/// popup when there was one. 7 Dec 2026: before this, the next Record deleted it.
pub fn recover_soon() {
    std::thread::spawn(|| {
        let Some(rec) = crate::rec_core::rec() else { return };
        if !rec.recover_records().is_empty() {
            crate::rec_core::toast("Recording saved", "Echo closed during a recording - it's in your library now", true);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_with_the_game_and_saves_when_it_closes() {
        let mut a = AutoRec::default();
        assert_eq!(a.step(true, None, true, false), Act::Nothing);
        // the recorder resumes on the look the game appears: start on the next one
        assert_eq!(a.step(true, Some(("Roblox", 5)), false, false), Act::Nothing);
        assert_eq!(a.step(true, Some(("Roblox", 5)), true, false), Act::Start);
        assert_eq!(a.step(true, Some(("Roblox", 5)), true, true), Act::Nothing);
        // one look without it (a restart) isn't the end
        assert_eq!(a.step(true, None, true, true), Act::Nothing);
        assert_eq!(a.step(true, Some(("Roblox", 5)), true, true), Act::Nothing);
        assert_eq!(a.step(true, None, true, true), Act::Nothing);
        assert_eq!(a.step(true, None, true, true), Act::Stop);
        assert_eq!(a.step(true, None, true, false), Act::Nothing);
    }

    #[test]
    fn waits_before_it_records() {
        let (mut a, t0) = (AutoRec::default(), Instant::now());
        // every 3 s like the watch loop; true = a Record started on that look
        let mut look = |s: u64, game: Option<Game>, wait: u32, running: bool| {
            let on = a.waited(game, t0 + std::time::Duration::from_secs(s), wait);
            a.step(on, game, true, running)
        };
        assert_eq!(look(0, Some(("CS2", 7)), 30, false), Act::Nothing);
        assert_eq!(look(27, Some(("CS2", 7)), 30, false), Act::Nothing);
        // closed before the time was up, another one opened: its time starts anew
        assert_eq!(look(30, None, 30, false), Act::Nothing);
        assert_eq!(look(33, Some(("Dota 2", 9)), 30, false), Act::Nothing);
        assert_eq!(look(60, Some(("Dota 2", 9)), 30, false), Act::Nothing);
        assert_eq!(look(63, Some(("Dota 2", 9)), 30, false), Act::Start);
        // a longer wait picked while it records doesn't end it; the game closing does
        assert_eq!(look(66, Some(("Dota 2", 9)), 300, true), Act::Nothing);
        assert_eq!(look(69, None, 300, true), Act::Nothing);
        assert_eq!(look(72, None, 300, true), Act::Stop);
        // no wait: on the first look, as before
        assert_eq!(look(75, Some(("CS2", 7)), 0, false), Act::Start);
    }

    #[test]
    fn off_or_paused_never_starts() {
        let mut a = AutoRec::default();
        assert_eq!(a.step(false, Some(("CS2", 7)), true, false), Act::Nothing);
        assert_eq!(a.step(true, Some(("CS2", 7)), false, false), Act::Nothing);
    }

    #[test]
    fn a_record_started_by_hand_is_left_alone() {
        let mut a = AutoRec::default();
        assert_eq!(a.step(true, Some(("CS2", 7)), true, true), Act::Nothing);
        assert_eq!(a.step(true, None, true, true), Act::Nothing);
        assert_eq!(a.step(true, None, true, true), Act::Nothing);
    }

    #[test]
    fn stopped_by_hand_waits_for_the_game_to_close() {
        let mut a = AutoRec::default();
        assert_eq!(a.step(true, Some(("CS2", 7)), true, false), Act::Start);
        assert_eq!(a.step(true, Some(("CS2", 7)), true, false), Act::Nothing, "stopped with the key");
        assert_eq!(a.step(true, Some(("CS2", 7)), true, false), Act::Nothing);
        assert_eq!(a.step(true, None, false, false), Act::Nothing);
        assert_eq!(a.step(true, Some(("CS2", 7)), true, false), Act::Start, "opened again");
    }

    #[test]
    fn another_game_gets_its_own_recording() {
        let mut a = AutoRec::default();
        assert_eq!(a.step(true, Some(("CS2", 7)), true, false), Act::Start);
        assert_eq!(a.step(true, Some(("Dota 2", 9)), true, true), Act::Nothing);
        assert_eq!(a.step(true, Some(("Dota 2", 9)), true, true), Act::Stop);
        assert_eq!(a.step(true, Some(("Dota 2", 9)), true, false), Act::Start);
    }

    #[test]
    fn a_new_window_title_is_the_same_game() {
        let mut a = AutoRec::default();
        assert_eq!(a.step(true, Some(("osu!", 7)), true, false), Act::Start);
        for title in ["osu! - song one", "osu! - song two", "osu! - song two", "osu!"] {
            assert_eq!(a.step(true, Some((title, 7)), true, true), Act::Nothing, "{title}");
        }
        // it started itself again: a new process, the same name
        assert_eq!(a.step(true, Some(("osu!", 8)), true, true), Act::Nothing);
        assert_eq!(a.step(true, Some(("osu! - song one", 8)), true, true), Act::Nothing);
        // stopped by hand during one song: the next one doesn't start it again
        assert_eq!(a.step(true, Some(("osu! - song one", 8)), true, false), Act::Nothing);
        assert_eq!(a.step(true, Some(("osu! - song two", 8)), true, false), Act::Nothing);
        // a process nobody could read (0) isn't a match for another one
        let mut b = AutoRec::default();
        assert_eq!(b.step(true, Some(("One", 0)), true, false), Act::Start);
        assert_eq!(b.step(true, Some(("Two", 0)), true, true), Act::Nothing);
        assert_eq!(b.step(true, Some(("Two", 0)), true, true), Act::Stop);
    }

    #[test]
    fn a_new_title_keeps_the_wait() {
        let (mut a, t0) = (AutoRec::default(), Instant::now());
        let at = |s: u64| t0 + std::time::Duration::from_secs(s);
        assert!(!a.waited(Some(("osu!", 7)), at(0), 30));
        assert!(!a.waited(Some(("osu! - song", 7)), at(20), 30));
        assert!(a.waited(Some(("osu! - song two", 7)), at(31), 30), "the time went on");
    }
}
