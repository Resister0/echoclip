//! Rare things that go wrong while recording, each worth a line in the log without filling it. The first time a kind
//! happens it's logged at once, with its details. After that it's only counted: one line per 10 minutes says how many
//! there were and the worst one. All kinds together write at most 20 lines an hour; whatever doesn't fit is counted
//! and said in the next hour's first line. (ffmpeg's own warnings once filled the log with thousands of lines and
//! pushed out everything else; a sent log is the only way to see what happened on a player's PC.)
//! Tests run everywhere.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(600);
const HOUR: Duration = Duration::from_secs(3600);
const PER_HOUR: u32 = 20;

#[derive(Default)]
struct Kind {
    /// when its last line was written
    said: Option<Instant>,
    /// counted since then, and the worst of those (value, details)
    count: u64,
    worst: u64,
    worst_text: String,
}

#[derive(Default)]
struct State {
    kinds: HashMap<&'static str, Kind>,
    hour: Option<Instant>,
    lines: u32,
    dropped: u32,
    /// the last tick that looked (it's called every 10 ms from the audio loop)
    checked: Option<Instant>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// One hiccup of kind `key` (a short name: "audio-write"), `value` = how bad (ms, frames ...), `text` = the line to
/// log when this one is said (built only then). Below `min` it's nothing and costs a comparison.
pub fn note(key: &'static str, value: u64, min: u64, log: impl Fn(&str), text: impl FnOnce() -> String) {
    if value < min {
        return;
    }
    let mut out = vec![];
    if let Ok(mut s) = STATE.lock() {
        out = s.get_or_insert_with(State::default).note(key, value, text, Instant::now());
    }
    for l in out {
        log(&l);
    }
}

/// Writes the 10-minute summaries that are due. Cheap: call it from any loop that runs while recording.
pub fn tick(log: impl Fn(&str)) {
    let mut out = vec![];
    if let Ok(mut s) = STATE.try_lock() {
        out = s.get_or_insert_with(State::default).due(Instant::now());
    }
    for l in out {
        log(&l);
    }
}

/// what was counted and not said yet, for the end of a recording ("" = nothing)
pub fn flush(log: impl Fn(&str)) {
    let mut out = vec![];
    if let Ok(mut s) = STATE.lock() {
        out = s.get_or_insert_with(State::default).summaries(Instant::now(), true);
    }
    for l in out {
        log(&l);
    }
}

impl State {
    fn note(&mut self, key: &'static str, value: u64, text: impl FnOnce() -> String, now: Instant) -> Vec<String> {
        let mut out = self.summaries(now, false);
        let k = self.kinds.entry(key).or_default();
        let quiet = k.said.is_some_and(|t| now.duration_since(t) < EVERY);
        if quiet {
            k.count += 1;
            if value >= k.worst {
                k.worst = value;
                k.worst_text = text();
            }
        } else {
            k.said = Some(now);
            let l = format!("{} (more like this: one line per 10 min)", text());
            self.say(l, now, &mut out);
        }
        out
    }

    fn due(&mut self, now: Instant) -> Vec<String> {
        if self.checked.is_some_and(|c| now.duration_since(c) < Duration::from_secs(1)) {
            return vec![];
        }
        self.checked = Some(now);
        self.summaries(now, false)
    }

    /// the summary of every kind whose 10 minutes are over (or all, at the end)
    fn summaries(&mut self, now: Instant, all: bool) -> Vec<String> {
        let mut lines = vec![];
        let mut keys: Vec<&'static str> = self.kinds.keys().copied().collect();
        keys.sort();
        for key in keys {
            let Some(k) = self.kinds.get_mut(key) else { continue };
            let over = k.said.map_or(true, |t| now.duration_since(t) >= EVERY);
            if k.count > 0 && (over || all) {
                let mins = k.said.map_or(10, |t| (now.duration_since(t).as_secs() / 60).max(1));
                lines.push(format!("hiccups: {key} {} more in {mins} min, the worst: {}", k.count, k.worst_text));
                (k.said, k.count, k.worst) = (Some(now), 0, 0);
                k.worst_text.clear();
            }
        }
        let mut out = vec![];
        for l in lines {
            self.say(l, now, &mut out);
        }
        out
    }

    /// a line, unless this hour's 20 are used up
    fn say(&mut self, line: String, now: Instant, out: &mut Vec<String>) {
        if self.hour.map_or(true, |h| now.duration_since(h) >= HOUR) {
            if self.dropped > 0 {
                out.push(format!("hiccups: {} more lines last hour weren't written (20 an hour at most)", self.dropped));
            }
            (self.hour, self.lines, self.dropped) = (Some(now), 0, 0);
        }
        if self.lines < PER_HOUR {
            self.lines += 1;
            out.push(line);
        } else {
            self.dropped += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t0: Instant, secs: u64) -> Instant {
        t0 + Duration::from_secs(secs)
    }

    #[test]
    fn the_first_one_is_said_the_rest_counted_and_summed_up_after_10_min() {
        let (mut s, t0) = (State::default(), Instant::now());
        let l = s.note("audio-write", 300, || "audio: writing to ffmpeg took 300 ms".into(), t0);
        assert_eq!(l, ["audio: writing to ffmpeg took 300 ms (more like this: one line per 10 min)"]);
        for i in 1..50 {
            let v = 200 + i * 10;
            assert!(s.note("audio-write", v, || format!("audio: writing to ffmpeg took {v} ms"), at(t0, i)).is_empty());
        }
        assert!(s.due(at(t0, 599)).is_empty(), "not before 10 min");
        let l = s.due(at(t0, 600));
        assert_eq!(l, ["hiccups: audio-write 49 more in 10 min, the worst: audio: writing to ffmpeg took 690 ms"]);
        assert!(s.due(at(t0, 1300)).is_empty(), "nothing new, nothing said");
        // the next one after a quiet stretch is said in full again
        let l = s.note("audio-write", 250, || "again".into(), at(t0, 1300));
        assert_eq!(l.len(), 1);
    }

    #[test]
    fn kinds_are_apart_and_never_more_than_20_lines_an_hour() {
        let (mut s, t0) = (State::default(), Instant::now());
        let names: [&'static str; 25] = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s",
            "t", "u", "v", "w", "x", "y"];
        let mut said = 0;
        for n in names {
            said += s.note(n, 1, || format!("{n} happened"), at(t0, 1)).len();
        }
        assert_eq!(said, 20, "25 kinds, 20 lines");
        let l = s.note("z", 1, || "z happened".into(), at(t0, 3601));
        assert_eq!(l, ["hiccups: 5 more lines last hour weren't written (20 an hour at most)", "z happened (more like this: one line per 10 min)"]);
    }

    #[test]
    fn the_end_of_a_recording_says_what_was_counted() {
        let (mut s, t0) = (State::default(), Instant::now());
        s.note("pipe", 5, || "first".into(), t0);
        s.note("pipe", 9, || "worst".into(), at(t0, 60));
        s.note("pipe", 7, || "middle".into(), at(t0, 120));
        let l = s.summaries(at(t0, 180), true);
        assert_eq!(l, ["hiccups: pipe 2 more in 3 min, the worst: worst"]);
        assert!(s.summaries(at(t0, 200), true).is_empty());
    }

    #[test]
    fn the_tick_looks_once_a_second() {
        let (mut s, t0) = (State::default(), Instant::now());
        s.note("pipe", 5, || "first".into(), t0);
        s.note("pipe", 9, || "second".into(), at(t0, 1));
        let soon = at(t0, 600) - Duration::from_millis(500);
        assert!(s.due(soon).is_empty());
        assert!(s.due(at(t0, 600)).is_empty(), "looked half a second ago");
        assert_eq!(s.due(at(t0, 601)).len(), 1);
    }

    #[test]
    fn below_the_minimum_is_nothing() {
        let said = std::cell::RefCell::new(vec![]);
        note("test-min", 10, 50, |l| said.borrow_mut().push(l.to_string()), || panic!("not built"));
        assert!(said.borrow().is_empty());
    }
}
