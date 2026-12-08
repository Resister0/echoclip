//! "Record whole games" (Settings > Quality > Recording): Record starts by itself when a game opens and saves when the
//! game closes, while the clip keys keep working. Only a Record it started itself is stopped - one started with the
//! key or button stays yours. The watch loop asks `step` every 3 s; `act` does what it says.

#[derive(Debug, PartialEq)]
pub enum Act {
    Nothing,
    Start,
    Stop,
}

/// looks in a row without the game before its recording is saved: a game that restarts itself (launchers, an update)
/// keeps one recording
const GONE_LOOKS: u32 = 2;

#[derive(Default)]
pub struct AutoRec {
    /// the game the running Record was started for
    mine: Option<String>,
    /// the game whose Record was stopped by hand: not started again until that game closes
    skip: Option<String>,
    gone: u32,
}

impl AutoRec {
    /// `on` = the setting, `game` = the open game, `ready` = the recorder runs and isn't paused, `running` = a Record runs
    pub fn step(&mut self, on: bool, game: Option<&str>, ready: bool, running: bool) -> Act {
        if self.skip.is_some() && self.skip.as_deref() != game {
            self.skip = None;
        }
        match (self.mine.clone(), running) {
            (Some(g), true) => {
                if game == Some(g.as_str()) {
                    self.gone = 0;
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
                Some(g) if on && ready && self.skip.as_deref() != Some(g) => {
                    self.mine = Some(g.to_string());
                    Act::Start
                }
                _ => Act::Nothing,
            },
        }
    }
}

/// Start right here (the next look must see it running); saving can take a while, so it runs on its own thread.
pub fn act(a: Act) {
    use crate::rec_core::{do_session, rec_for_recording};
    let running = || rec_for_recording().is_some_and(|r| r.session_secs().is_some());
    match a {
        Act::Start if !running() => {
            let _ = do_session();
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
        assert_eq!(a.step(true, Some("Roblox"), false, false), Act::Nothing);
        assert_eq!(a.step(true, Some("Roblox"), true, false), Act::Start);
        assert_eq!(a.step(true, Some("Roblox"), true, true), Act::Nothing);
        // one look without it (a restart) isn't the end
        assert_eq!(a.step(true, None, true, true), Act::Nothing);
        assert_eq!(a.step(true, Some("Roblox"), true, true), Act::Nothing);
        assert_eq!(a.step(true, None, true, true), Act::Nothing);
        assert_eq!(a.step(true, None, true, true), Act::Stop);
        assert_eq!(a.step(true, None, true, false), Act::Nothing);
    }

    #[test]
    fn off_or_paused_never_starts() {
        let mut a = AutoRec::default();
        assert_eq!(a.step(false, Some("CS2"), true, false), Act::Nothing);
        assert_eq!(a.step(true, Some("CS2"), false, false), Act::Nothing);
    }

    #[test]
    fn a_record_started_by_hand_is_left_alone() {
        let mut a = AutoRec::default();
        assert_eq!(a.step(true, Some("CS2"), true, true), Act::Nothing);
        assert_eq!(a.step(true, None, true, true), Act::Nothing);
        assert_eq!(a.step(true, None, true, true), Act::Nothing);
    }

    #[test]
    fn stopped_by_hand_waits_for_the_game_to_close() {
        let mut a = AutoRec::default();
        assert_eq!(a.step(true, Some("CS2"), true, false), Act::Start);
        assert_eq!(a.step(true, Some("CS2"), true, false), Act::Nothing, "stopped with the key");
        assert_eq!(a.step(true, Some("CS2"), true, false), Act::Nothing);
        assert_eq!(a.step(true, None, false, false), Act::Nothing);
        assert_eq!(a.step(true, Some("CS2"), true, false), Act::Start, "opened again");
    }

    #[test]
    fn another_game_gets_its_own_recording() {
        let mut a = AutoRec::default();
        assert_eq!(a.step(true, Some("CS2"), true, false), Act::Start);
        assert_eq!(a.step(true, Some("Dota 2"), true, true), Act::Nothing);
        assert_eq!(a.step(true, Some("Dota 2"), true, true), Act::Stop);
        assert_eq!(a.step(true, Some("Dota 2"), true, false), Act::Start);
    }
}
