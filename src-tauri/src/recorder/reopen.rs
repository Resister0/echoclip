//! Windows: one sound source is opened again on its own: a headset that runs empty or is switched on, a microphone that is plugged out,
//! new default speakers. Until 24 Dec 2026 each of these started the whole recorder again, and that empties the replay buffer: the save
//! key right after it gave a clip of a few seconds. The sound loop fills a source that sends nothing with silence and goes on
//! (soundqueue.rs), so the picture, the other tracks and a running Record don't notice.
//!
//! Two things ask for it, both proof that the open one is the wrong one: Windows ended the stream with an error, or the device to record
//! is another one now (capture.rs `device_changed`, compared by name). A stream that is only silent asks for nothing: speakers send
//! nothing while nothing plays. A device that breaks again and again is tried less and less often and never costs the buffer.
//! Server switch `off:sound_reopen` = the whole recorder starts again, as before.

use super::*;

pub static OFF: AtomicBool = AtomicBool::new(false);
/// slots as in audio.rs: desktop, microphone, voice chat device
static ASKED: [AtomicBool; 3] = [const { AtomicBool::new(false) }; 3];

/// The device of `slot` is another one now. Gives the reason back when the recorder has to start again for it (switched off)
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn ask(slot: usize, why: String) -> Option<String> {
    if OFF.load(Ordering::Relaxed) {
        return Some(why);
    }
    // still waiting for the same thing: said once
    if !ASKED[slot].swap(true, Ordering::Relaxed) {
        log_later(&format!("{why} - only this sound is opened again, the replay buffer stays"));
    }
    None
}

/// Somebody asked since the last look
pub(super) fn taken(slot: usize) -> bool {
    ASKED[slot].swap(false, Ordering::Relaxed)
}

/// A source is open (again). A voice chat device is mixed into clips only while it isn't the recorded desktop device, and that may have
/// just changed: with a recorder that starts again audio.rs works it out, here it's done for the one that goes on.
pub(super) fn opened(slot: usize) {
    if slot == 0 {
        super::appmarks::moved(now_ms());
        super::handsfree::again();
    }
    if slot == 0 && !super::appmarks::unknown(1) {
        if let Some(off) = super::outdev::voice_off() { super::appmarks::set_app_device(1, off, now_ms()); }
    }
}

/// How a source's opening went, for the wait until the next one
#[derive(Default)]
pub(super) struct Tries {
    /// in a row that couldn't be opened or didn't hold
    bad: u32,
    /// it ran at least once
    ran: bool,
}

/// a stream that ran this long was a good one: what broke it is something new
const HELD: Duration = Duration::from_secs(60);

impl Tries {
    /// It ran for `held` and is over: `asked` = for another device, else it broke
    pub(super) fn ended(&mut self, held: Duration, asked: bool) {
        self.ran = true;
        self.bad = if asked || held >= HELD { 0 } else { self.bad + 1 };
    }
    pub(super) fn refused(&mut self) {
        self.bad += 1;
    }
    /// another device came while it waited: what went wrong with the old one doesn't count for it
    pub(super) fn another(&mut self) {
        self.bad = 0;
    }
    /// Until the next opening. After one that ran Windows needs a moment to hand out the next device, then it's looked at quickly: each
    /// second is one without this sound. One that never opened (a program has the device to itself) as before: 10 s, after a minute 30.
    pub(super) fn wait(&self) -> Duration {
        Duration::from_millis(match (self.ran, self.bad) {
            (true, 0) => 300,
            (true, 1) => 1000,
            (true, 2) => 2000,
            (true, 3) => 5000,
            (_, 0..=5) => 10_000,
            _ => 30_000,
        })
    }
    /// What happens goes into the log for the first few in a row, then for every twentieth
    pub(super) fn say(&self) -> bool {
        self.bad < 4 || self.bad.is_multiple_of(20)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const S: fn(u64) -> Duration = Duration::from_secs;

    #[test]
    fn a_headset_that_goes_and_comes_costs_a_moment() {
        let mut t = Tries::default();
        t.ended(S(3600), false); // switched off after an hour
        assert_eq!(t.wait(), Duration::from_millis(300));
        t.ended(S(20), true); // on again: Windows made it the default
        assert_eq!(t.wait(), Duration::from_millis(300));
        t.refused(); // the new one isn't ready yet
        assert_eq!(t.wait(), S(1));
        t.ended(S(600), false);
        assert_eq!(t.wait(), Duration::from_millis(300), "it held: whatever broke it is new");
    }

    #[test]
    fn a_device_that_breaks_every_time_is_asked_less_and_less() {
        let mut t = Tries::default();
        let waits: Vec<u64> = (0..9).map(|_| { t.ended(S(1), false); t.wait().as_secs() }).collect();
        assert_eq!(waits, [1, 2, 5, 10, 10, 30, 30, 30, 30]);
        assert!(!t.say(), "and doesn't fill the log");
    }

    #[test]
    fn a_busy_device_at_the_start_is_tried_as_before() {
        let mut t = Tries::default();
        let waits: Vec<u64> = (0..7).map(|_| { t.refused(); t.wait().as_secs() }).collect();
        assert_eq!(waits, [10, 10, 10, 10, 10, 30, 30]);
        t.another(); // the headset is switched on
        assert!(t.say(), "that belongs in the log");
        t.ended(S(5), false);
        assert_eq!(t.wait(), S(1));
    }

    #[test]
    fn another_device_opens_one_source_and_starts_nothing_again() {
        assert_eq!(ask(1, "microphone is now 'b'".into()), None);
        assert_eq!(ask(1, "microphone is now 'b'".into()), None);
        assert!(!taken(0), "the desktop sound isn't touched");
        assert!(taken(1));
        assert!(!taken(1), "once");
        OFF.store(true, Ordering::Relaxed);
        assert_eq!(ask(1, "microphone is now 'b'".into()), Some("microphone is now 'b'".into()), "switched off: the recorder, as before");
        assert!(!taken(1));
        OFF.store(false, Ordering::Relaxed);
    }
}
