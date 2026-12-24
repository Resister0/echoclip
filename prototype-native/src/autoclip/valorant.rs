//! Valorant: the game tells other programs nothing about kills, so Echo looks at the kill list in the picture it records
//! anyway (echo_core::killfeed), twice a second while the game is in front. Windows only, as the game is.
use super::{now_secs, Event, Hit, Src, Stop};
use echo_core::killfeed;

pub const EVENTS: &[Event] = &[
    ("auto_valorant_5", "5 kills in a row", true),
    ("auto_valorant_4", "4 kills in a row", true),
    ("auto_valorant_3", "3 kills in a row", true),
    ("auto_valorant_2", "2 kills in a row", false),
    ("auto_valorant_1", "Every kill", false),
];
/// this long after a kill the next one still belongs to it
const ROW: f64 = 15.0;
/// a kill is told on its second look: the last one of a row came just after the clip was closed, and got a clip of its own
const LATE: f64 = 2.0;

pub fn run(stop: Stop) {
    let (mut feed, mut row) = (killfeed::Feed::default(), Row::default());
    let (mut looked, mut open, mut seen) = (0.0, false, 0.0);
    loop {
        let now = now_secs();
        if now - looked > 2.0 {
            looked = now;
            open = echo_core::recorder::game_in_front().is_some_and(|(name, _, exe)| is_it(&name, &exe));
            killfeed::want(open);
            if !open {
                seen = now;
            }
            super::set_status(Src::Valorant, status(open, now - seen < 10.0));
        }
        if let Some((t, rows)) = killfeed::take() {
            seen = now;
            for at in feed.look(t, &rows) {
                super::hit(Src::Valorant, row.kill(at));
            }
        }
        if stop.nap(if open { 250 } else { 1000 }) {
            return killfeed::want(false);
        }
    }
}

fn is_it(name: &str, exe: &str) -> bool {
    let exe = exe.rsplit(['/', '\\']).next().unwrap_or("").to_ascii_lowercase();
    exe.starts_with("valorant") || name.eq_ignore_ascii_case("valorant")
}

/// `pictures` = the recorder hands over the corner
fn status(open: bool, pictures: bool) -> &'static str {
    match (open, pictures) {
        (false, _) => "Waiting for the game",
        (true, true) => "Watching the kill list",
        (true, false) => "Can't read the recording on this PC",
    }
}

/// Kills that follow each other
#[derive(Default)]
struct Row {
    n: u32,
    first: f64,
    last: f64,
}

impl Row {
    fn kill(&mut self, at: f64) -> Hit {
        if self.n == 0 || at - self.last > ROW {
            (self.n, self.first) = (0, at);
        }
        self.n += 1;
        self.last = at;
        let (key, label) = match self.n {
            1 => ("auto_valorant_1", "Kill"),
            2 => ("auto_valorant_2", "2 kills"),
            3 => ("auto_valorant_3", "3 kills"),
            4 => ("auto_valorant_4", "4 kills"),
            _ => ("auto_valorant_5", "5 kills"),
        };
        Hit { key, label: label.into(), rank: self.n.min(5), from: self.first, at, wait: ROW + LATE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kills_in_a_row_count_up() {
        let mut r = Row::default();
        let mut k = |t: f64| {
            let h = r.kill(t);
            (h.label, h.from, h.rank)
        };
        assert_eq!(k(100.0), ("Kill".into(), 100.0, 1));
        assert_eq!(k(112.0), ("2 kills".into(), 100.0, 2));
        // two in the same moment
        assert_eq!(k(112.0), ("3 kills".into(), 100.0, 3));
        // too late for this row
        assert_eq!(k(130.0), ("Kill".into(), 130.0, 1));
        for _ in 0..3 {
            k(131.0);
        }
        assert_eq!(k(140.0), ("5 kills".into(), 130.0, 5));
        assert_eq!(k(141.0), ("5 kills".into(), 130.0, 5));
    }

    #[test]
    fn only_valorant_is_looked_at() {
        assert!(is_it("VALORANT", "") && is_it("x", "C:\\Riot Games\\VALORANT\\live\\ShooterGame\\Binaries\\Win64\\VALORANT-Win64-Shipping.exe"));
        assert!(!is_it("Counter-Strike 2", "C:\\Steam\\cs2.exe") && !is_it("League of Legends", "C:\\Riot Games\\League of Legends\\League of Legends.exe"));
        assert_eq!(status(false, true), "Waiting for the game");
        assert_eq!(status(true, false), "Can't read the recording on this PC");
    }
}
