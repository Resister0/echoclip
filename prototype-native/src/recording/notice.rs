//! What the "Clip saved" popup says when things come close together. One card, its text changes: three quick clips were six cards
//! that each dipped and jumped. While the card is up, clips are counted ("3 clips saved"). A clip's card comes with the key and
//! looks finished at once, however long the save takes; only what went wrong comes later (24 Dec 2026: the card of a slow save
//! went and came back).

use std::time::{Duration, Instant};

/// how long a message stays, from its last change on
const STAYS: Duration = Duration::from_millis(2300);
/// one that says what went wrong has to be read
const STAYS_BAD: Duration = Duration::from_millis(5000);

#[derive(Default)]
pub struct Card {
    /// up until then
    until: Option<Instant>,
    /// clips saved while it was up
    clips: u32,
    head: String,
}

/// the line under "Clip saved"
pub fn clip_line(game: Option<&str>, secs: f64) -> String {
    let len = if secs >= 60.0 { format!("{}:{:02}", secs as u64 / 60, secs as u64 % 60) } else { format!("{} s", secs.round() as u64) };
    match game {
        Some(g) => format!("{g} · {len}"),
        None => format!("{len} · in your library"),
    }
}

impl Card {
    /// A message comes: the headline to show and how long it stays.
    pub fn next(&mut self, head: &str, ok: bool, now: Instant) -> (String, Duration) {
        if !self.until.is_some_and(|t| now < t) || !ok {
            self.clips = 0;
        }
        let stays = if ok { STAYS } else { STAYS_BAD };
        self.until = Some(now + stays);
        self.head = head.into();
        if matches!(head, "Clip saved" | "Auto-clip saved") {
            self.clips += 1;
            if self.clips > 1 {
                self.head = format!("{} clips saved", self.clips);
            }
        }
        (self.head.clone(), stays)
    }

    /// Another line under a clip's card that is still up: its headline and the time it has left. None = it's gone or says something else
    pub fn again(&self, now: Instant) -> Option<(String, Duration)> {
        let left = self.until?.checked_duration_since(now).filter(|d| *d > Duration::from_millis(300))?;
        (self.clips > 0 && self.head.contains("saved")).then(|| (self.head.clone(), left))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_clips_are_counted_on_one_card() {
        let (mut c, t) = (Card::default(), Instant::now());
        let mut say = |ms: u64, head: &str| c.next(head, true, t + Duration::from_millis(ms)).0;
        assert_eq!(say(300, "Clip saved"), "Clip saved");
        assert_eq!(say(1200, "Clip saved"), "2 clips saved");
        assert_eq!(say(3000, "Auto-clip saved"), "3 clips saved");
        assert_eq!(say(6000, "Clip saved"), "Clip saved", "the card was gone");
    }

    #[test]
    fn a_clip_that_came_out_shorter_changes_only_a_card_that_is_up() {
        let (mut c, t) = (Card::default(), Instant::now());
        let at = |ms: u64| t + Duration::from_millis(ms);
        assert_eq!(c.again(t), None);
        c.next("Clip saved", true, t);
        assert_eq!(c.again(at(500)), Some(("Clip saved".into(), Duration::from_millis(1800))));
        assert_eq!(c.next("Clip saved", true, at(900)).0, "2 clips saved", "a correction isn't another clip");
        assert_eq!(c.again(at(20_000)), None, "a slow save never brings the card back");
        c.next("Bookmarked", true, at(21_000));
        assert_eq!(c.again(at(21_100)), None);
        assert_eq!((clip_line(Some("Minecraft"), 1200.0), clip_line(None, 29.6)), ("Minecraft · 20:00".into(), "30 s · in your library".into()));
    }

    #[test]
    fn a_failure_stays_longer_and_starts_over() {
        let (mut c, t) = (Card::default(), Instant::now());
        assert_eq!(c.next("Clip saved", true, t).1, STAYS);
        let (h, d) = c.next("Couldn't save clip", false, t + Duration::from_millis(500));
        assert_eq!((h.as_str(), d), ("Couldn't save clip", STAYS_BAD));
        assert_eq!(c.next("Clip saved", true, t + Duration::from_secs(2)).0, "Clip saved");
    }
}
