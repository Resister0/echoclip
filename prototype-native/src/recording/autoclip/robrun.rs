//! Rob Run: the game's Unity log says when the local player is knocked out, dies or is arrested.
//! The log has no kill feed, so this source only marks those own-player moments.
use super::{now_secs, Event, Hit, Src, Stop};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

pub const EVENTS: &[Event] = &[
    ("auto_robrun_death", "You died", true),
    ("auto_robrun_knockout", "You were knocked out", true),
    ("auto_robrun_arrest", "You were arrested", true),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State { Idle, Dead, InVehicle, ArrestFinished, KnockedOut }

fn state(s: &str) -> Option<State> {
    match s.trim() {
        // current build: numeric BattleCharacterState values; older build: names
        "0" | "Idle" => Some(State::Idle),
        "1" | "Dead" => Some(State::Dead),
        "2" | "InVehicle" => Some(State::InVehicle),
        "4" | "ArrestFinished" => Some(State::ArrestFinished),
        "5" | "KnockedOut" => Some(State::KnockedOut),
        _ => None,
    }
}

fn log_file() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join("AppData").join("LocalLow").join("Kefir").join("ROB RUN").join("Player.log"))
}

fn hit(key: &'static str, label: &str, rank: u32, now: f64) -> Hit {
    Hit { key, label: label.into(), rank, from: now, at: now, wait: 8.0 }
}

fn feed(line: &str, now: f64) -> Option<Hit> {
    let (from, to) = line.split_once("Change state:")?.1.split_once("->")?;
    let to = state(to)?;
    if state(from) == Some(to) { return None; }
    match to {
        State::Dead => Some(hit("auto_robrun_death", "Death", 2, now)),
        State::KnockedOut => Some(hit("auto_robrun_knockout", "Knocked out", 1, now)),
        State::ArrestFinished => Some(hit("auto_robrun_arrest", "Arrested", 2, now)),
        State::Idle | State::InVehicle => None,
    }
}

pub fn run(stop: Stop) {
    super::set_status(Src::RobRun, "Waiting for the game");
    let path = log_file();
    // the file and the offset already read; the first look starts at its end
    let mut open: Option<(PathBuf, u64)> = None;
    let mut rest: Vec<u8> = vec![];
    while !stop.nap(500) {
        let Some(path) = &path else { continue };
        let Some(meta) = std::fs::metadata(path).ok() else {
            if open.take().is_some() {
                rest.clear();
                super::set_status(Src::RobRun, "Waiting for the game");
            }
            continue;
        };
        let len = meta.len();
        let Some((_, pos)) = open.as_mut() else {
            // what happened before now is old
            open = Some((path.clone(), len));
            super::set_status(Src::RobRun, "Reading the game's log");
            continue;
        };
        if len < *pos {
            // the game started the log over
            *pos = 0;
            rest.clear();
        }
        if len == *pos {
            continue;
        }
        let Ok(mut f) = std::fs::File::open(path) else { continue };
        let mut t = vec![];
        if f.seek(SeekFrom::Start(*pos)).is_err() || f.take(1 << 20).read_to_end(&mut t).is_err() {
            continue;
        }
        *pos += t.len() as u64;
        rest.extend_from_slice(&t);
        // whole lines only
        let Some(end) = rest.iter().rposition(|c| *c == b'\n') else { continue };
        let tail = rest.split_off(end + 1);
        let chunk = std::mem::replace(&mut rest, tail);
        let now = now_secs();
        for line in String::from_utf8_lossy(&chunk).lines() {
            if let Some(h) = feed(line, now) {
                super::hit(Src::RobRun, h);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(line: &str) -> Option<(&'static str, String, u32)> {
        feed(line, 5.0).map(|h| (h.key, h.label, h.rank))
    }

    #[test]
    fn numeric_states() {
        assert_eq!(f("[Info] Change state: 0 -> 5"), Some(("auto_robrun_knockout", "Knocked out".into(), 1)));
        assert_eq!(f("[Info] Change state: 5 -> 1"), Some(("auto_robrun_death", "Death".into(), 2)));
        assert_eq!(f("[Info] Change state: 0 -> 4"), Some(("auto_robrun_arrest", "Arrested".into(), 2)));
        assert_eq!(f("[Info] Change state: 2 -> 5"), Some(("auto_robrun_knockout", "Knocked out".into(), 1)));
        assert_eq!(f("[Info] Change state: 5 -> 0"), None);
        assert_eq!(f("[Info] Change state: 0 -> 2"), None);
        assert_eq!(f("[Info] Change state: 2 -> 0"), None);
    }

    #[test]
    fn named_states() {
        assert_eq!(f("[Info] Change state: InVehicle -> KnockedOut"), Some(("auto_robrun_knockout", "Knocked out".into(), 1)));
        assert_eq!(f("[Info] Change state: KnockedOut -> Dead"), Some(("auto_robrun_death", "Death".into(), 2)));
        assert_eq!(f("[Info] Change state: Idle -> ArrestFinished"), Some(("auto_robrun_arrest", "Arrested".into(), 2)));
        assert_eq!(f("[Info] Change state: KnockedOut -> Idle"), None);
        assert_eq!(f("[Info] Change state: Idle -> InVehicle"), None);
    }

    #[test]
    fn other_lines_ignored() {
        assert_eq!(f("[Info] Init state: 0"), None);
        assert_eq!(f("[Info] Use target: character 10277025"), None);
        assert_eq!(f("Game.Battle.Logs.PlayerLogsUpdater:UpdateState(BattleCharacterState)"), None);
        assert_eq!(f(""), None);
    }
}
