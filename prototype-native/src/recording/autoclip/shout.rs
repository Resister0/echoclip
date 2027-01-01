//! "When you shout": a sudden yell or burst of laughter into the mic while a game is open saves the moment. The
//! level comes from Echo's own mic recording (echo_core::loudness), so nothing extra listens and a muted mic or
//! push-to-talk that isn't held never counts.
use super::{now_secs, Event, Hit, Src, Stop};
use echo_core::loudness::{take_mic_db, Shout};

pub const EVENTS: &[Event] = &[("auto_shout_loud", "Loud moment", true)];

pub fn run(stop: Stop) {
    let mut shout = Shout::default();
    let mut game = false;
    let mut looked = 0.0;
    loop {
        let now = now_secs();
        if now - looked > 2.0 {
            looked = now;
            let mic = crate::rec_core::rec().is_some_and(|r| r.settings().mic);
            game = mic && echo_core::recorder::game_in_front().is_some();
            super::set_status(Src::Shout, status(mic, game));
        }
        // read it even when it doesn't count, so an old peak isn't taken later
        let level = take_mic_db();
        if game {
            if let Some(from) = shout.step(level, now) {
                // a second before it: what made you shout
                super::hit(Src::Shout, Hit { key: "auto_shout_loud", label: "Loud moment".into(), rank: 1, from: from - 1.0, at: now, wait: 3.0 });
            }
        }
        if stop.nap(50) {
            return;
        }
    }
}

fn status(mic: bool, game: bool) -> &'static str {
    match (mic, game) {
        (false, _) => "Needs your microphone recorded (Settings > Audio)",
        (true, false) => "Listens while a game is open",
        (true, true) => "Listening",
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn says_what_it_waits_for() {
        assert!(super::status(false, true).starts_with("Needs your microphone"));
        assert_eq!(super::status(true, false), "Listens while a game is open");
        assert_eq!(super::status(true, true), "Listening");
    }
}
