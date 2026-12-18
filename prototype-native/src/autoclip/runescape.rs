//! RuneScape: Dragonwilds: the game's own log says when the character died.
use super::{local_app_data, now_secs, Event, Hit, Src, Stop};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

pub const EVENTS: &[Event] = &[("auto_rsdw_death", "You died", false)];

const MARKER: &str = "Changing input mode from [DIM_Gameplay] to [DIM_Dead]";

fn log_file() -> Option<PathBuf> {
    local_app_data().map(|d| d.join("RSDragonwilds").join("Saved").join("Logs").join("RSDragonwilds.log"))
}

fn feed(line: &str, now: f64) -> Option<Hit> {
    line.contains(MARKER).then(|| Hit { key: "auto_rsdw_death", label: "Death".into(), rank: 1, from: now, at: now, wait: 8.0 })
}

pub fn run(stop: Stop) {
    super::set_status(Src::Rsdw, "Waiting for the game");
    let path = log_file();
    // the file and the offset already read; the first look starts at its end
    let mut open: Option<(PathBuf, u64)> = None;
    let mut rest: Vec<u8> = vec![];
    while !stop.nap(500) {
        let Some(path) = &path else { continue };
        let Some(meta) = std::fs::metadata(path).ok() else {
            if open.take().is_some() {
                rest.clear();
                super::set_status(Src::Rsdw, "Waiting for the game");
            }
            continue;
        };
        let len = meta.len();
        let Some((_, pos)) = open.as_mut() else {
            // what happened before now is old
            open = Some((path.clone(), len));
            super::set_status(Src::Rsdw, "Reading the game's log");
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
                super::hit(Src::Rsdw, h);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn death_line_only() {
        let h = feed("[12:00:00] LogGameMode: Changing input mode from [DIM_Gameplay] to [DIM_Dead]", 5.0).unwrap();
        assert_eq!((h.key, h.label.as_str(), h.rank, h.at), ("auto_rsdw_death", "Death", 1, 5.0));
        assert!(feed("[12:00:01] LogGameMode: Changing input mode from [DIM_Dead] to [DIM_Gameplay]", 5.0).is_none());
        assert!(feed("", 5.0).is_none());
    }
}
