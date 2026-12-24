//! Is a voice app still in a call? One place for "Games + voice calls" (rec_core.rs `in_call`), for the apps that are on the Voice chat
//! track only during a call (audio.rs), and for the update that waits for its end (autoupd.rs).
//!
//! A call begins with a microphone in use, never with sound. Some apps give the microphone back while you are muted (Telegram does), so
//! a minute after that Echo took the call for over: the recorder paused and emptied its buffer, or the voices were missing in the clip,
//! while the friends went on talking. Now such a call goes on, but only while all of this holds (24 Dec 2026, STANDARDS K7):
//! - one of the app's playbacks ran next to the microphone for a minute, and still runs. Voice apps close it when you leave, so a
//!   message's ping or a video afterwards (another playback) keeps nothing going, nor does a voice message somebody records
//! - it was heard in at least `TALK` different seconds of the last minute: not a playback that is open and silent, not a ping
//! - the microphone was in use within the last hour
//!
//! Windows only tells which app plays, not which playback: there a video in the same app within some 10 s of leaving can't be told apart.
//! In doubt the call is over, because in that mode nobody expects the desktop to be recorded. Nothing is known while per-app tracks are
//! off or a device is chosen for voice chat: then it's the minute, as before. Server switch `off:call_keep` = always the minute.

use super::*;
use std::collections::BTreeMap;

pub static OFF: AtomicBool = AtomicBool::new(false);

const HOUR: u64 = 3600;
/// seconds of sound in a minute that are somebody talking
const TALK: usize = 4;
/// microphone and playback together for this long are a call, less is a voice message
const PROOF: u64 = 60;
/// the microphones are looked at every 30 s at least; after a longer break it's a new use
const BREAK: u64 = 35;
/// nobody looked at what plays for this long (they come every 2 to 6 s): it isn't known any more
const GONE: u64 = 15;

/// one playback of the app (Linux: the sound stream's number, Windows: the app's process)
struct Play {
    id: u32,
    first: u64,
    last: u64,
    /// looks in a row without it; the second one ends it
    missed: u32,
    /// it ran next to the microphone for a minute
    call: bool,
}

#[derive(Default)]
struct Call {
    /// the microphone: this use began, and was last seen
    since: u64,
    mic: u64,
    plays: Vec<Play>,
    /// the seconds it was heard in, a minute back
    heard: Vec<u64>,
    said: bool,
}

impl Call {
    /// a minute after the microphone, however it sounds
    fn fresh(&self, now: u64) -> bool {
        now.saturating_sub(self.mic) < super::audio::CALL_TAIL.as_secs()
    }
    fn goes_on(&self, now: u64) -> bool {
        self.fresh(now) || (!OFF.load(Ordering::Relaxed) && now < self.mic + HOUR && self.plays.iter().any(|p| p.call && now <= p.last + GONE)
            && self.heard.iter().filter(|h| **h + 60 > now).count() >= TALK)
    }
    /// it was a call, and its microphone isn't in use any more (looked at every 4 s)
    fn quiet(&self, now: u64) -> bool {
        now > self.mic + 8 && self.plays.iter().any(|p| p.call)
    }
    fn look(&mut self, now: u64, ids: &[u32]) {
        for p in &mut self.plays {
            if ids.contains(&p.id) { (p.last, p.missed) = (now, 0) } else { p.missed += 1 }
            p.call |= p.missed == 0 && self.mic >= p.first.max(self.since) + PROOF;
        }
        self.plays.retain(|p| p.missed < 2);
        for &id in ids {
            if !self.plays.iter().any(|p| p.id == id) { self.plays.push(Play { id, first: now, last: now, missed: 0, call: false }); }
        }
    }
}

/// by the app's shown name ("Discord"). It outlives a restart of the recorder.
static CALLS: Mutex<Calls> = Mutex::new(Calls(BTreeMap::new()));

struct Calls(BTreeMap<String, Call>);

impl Calls {
    fn mic(&mut self, app: &str, now: u64) {
        let c = self.0.entry(app.to_string()).or_default();
        if !c.goes_on(now) { *c = Call::default(); } // the last call is over: this one has to show itself what it is
        if now > c.mic + BREAK { c.since = now; }
        c.mic = now;
    }

    /// one look at everything that plays right now. A call that is over goes away here, so only a microphone can begin it again.
    /// Gives back what is worth a log line
    fn playing(&mut self, now: u64, list: &[(String, u32)]) -> Vec<String> {
        let mut say = Vec::new();
        for (app, c) in self.0.iter_mut() {
            let ids: Vec<u32> = list.iter().filter(|(a, _)| a == app).map(|(_, id)| *id).collect();
            c.look(now, &ids);
            if c.fresh(now) { c.said = false; }
            else if c.goes_on(now) && !c.said {
                c.said = true;
                say.push(format!("voice call: {app} let go of the microphone, but its call is still heard - it goes on"));
            }
        }
        self.0.retain(|app, c| {
            let on = c.goes_on(now);
            if !on && c.said { say.push(format!("voice call: {app} isn't heard any more - the call is over")); }
            on
        });
        say
    }

    fn heard(&mut self, app: &str, now: u64) {
        if let Some(c) = self.0.get_mut(app) {
            c.heard.retain(|h| *h + 60 > now && *h != now);
            c.heard.push(now);
        }
    }
}

/// seconds that a changed clock doesn't move
fn secs() -> u64 {
    static T0: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);
    T0.elapsed().as_secs() + 1000
}

fn calls() -> std::sync::MutexGuard<'static, Calls> {
    CALLS.lock().unwrap_or_else(|e| e.into_inner())
}

/// the app uses a microphone right now
pub(super) fn mic(app: &str) {
    calls().mic(app, secs());
}

pub(super) fn playing(list: &[(String, u32)]) {
    let say = calls().playing(secs(), list);
    for s in say { log_later(&s); }
}

/// it was heard on the Voice chat track within this second
pub(super) fn heard(app: &str) {
    calls().heard(app, secs());
}

pub(super) fn goes_on(app: &str) -> bool {
    calls().0.get(app).is_some_and(|c| c.goes_on(secs()))
}

/// Any voice app in a call, as of the last look at the microphones
pub fn any() -> bool {
    let now = secs();
    calls().0.values().any(|c| c.goes_on(now))
}

/// The same after a look at them now
pub fn look() -> bool {
    super::audio::discord_call();
    any()
}

/// A call without a microphone: what plays is looked at every 2 s then, so the end of its playback isn't missed
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn muted() -> bool {
    let now = secs();
    calls().0.values().any(|c| c.quiet(now))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// what one app does from second to second, looked at every 2 s
    struct Pc { calls: Calls, now: u64 }
    impl Pc {
        fn new() -> Pc { Pc { calls: Calls(BTreeMap::new()), now: 1000 } }
        /// `plays` = its playbacks, `talk` = heard every so many seconds (0 = never). Gives back for how many seconds it was a call
        fn run(&mut self, secs: u64, mic: bool, plays: &[u32], talk: u64) -> u64 {
            let mut on = 0;
            for _ in 0..secs {
                self.now += 1;
                if self.now.is_multiple_of(2) {
                    if mic { self.calls.mic("Discord", self.now); }
                    self.calls.playing(self.now, &plays.iter().map(|p| ("Discord".to_string(), *p)).collect::<Vec<_>>());
                }
                if talk > 0 && self.now.is_multiple_of(talk) { self.calls.heard("Discord", self.now); }
                on += self.calls.0.get("Discord").is_some_and(|c| c.goes_on(self.now)) as u64;
            }
            on
        }
    }

    #[test]
    fn a_muted_call_goes_on_while_the_friends_talk() {
        let mut p = Pc::new();
        p.run(100, true, &[7], 3);
        assert_eq!(p.run(1800, false, &[7], 3), 1800, "muted, and the app gave the microphone back");
        assert!(p.run(200, false, &[7], 0) < 65, "nobody says anything any more");
        assert_eq!(p.run(300, false, &[7], 3), 0, "over: sound alone never begins a call");
        assert!(p.run(100, true, &[7], 3) > 95, "the microphone does");
    }

    #[test]
    fn leaving_the_call_ends_it_whatever_is_heard_after() {
        for (after, what) in [(vec![], "nothing plays"), (vec![8], "a video or pings: another playback")] {
            let mut p = Pc::new();
            p.run(100, true, &[7], 3);
            p.run(10, false, &[], 0);
            assert!(p.run(600, false, &after, 2) <= 52, "{what}");
        }
    }

    #[test]
    fn pings_and_a_silent_playback_keep_nothing_going() {
        for talk in [0, 30, 20] {
            let mut p = Pc::new();
            p.run(100, true, &[7], 0);
            assert!(p.run(600, false, &[7], talk) <= 61, "heard every {talk} s");
        }
    }

    #[test]
    fn it_ends_an_hour_after_the_microphone() {
        let mut p = Pc::new();
        p.run(100, true, &[7], 2);
        let on = p.run(3 * HOUR, false, &[7], 2);
        assert!((HOUR - 2..=HOUR).contains(&on), "{on} s");
    }

    #[test]
    fn a_voice_message_is_no_call() {
        let mut p = Pc::new();
        p.run(300, false, &[7], 2); // a long video in the app
        p.run(12, true, &[7], 2);
        assert!(p.run(600, false, &[7], 2) <= 61, "over after the minute, though the video goes on");
        p.run(12, true, &[7], 2);
        p.run(120, false, &[7], 2);
        p.run(12, true, &[7], 2);
        assert!(p.run(600, false, &[7], 2) <= 61, "the next message doesn't add up with it");
    }

    #[test]
    fn a_video_right_after_leaving_is_no_call() {
        let mut p = Pc::new();
        p.run(100, true, &[7], 3);
        p.run(2, false, &[], 0);
        assert!(p.run(600, false, &[8], 2) <= 60, "Linux: another playback, 2 s later");
        let mut p = Pc::new();
        p.run(100, true, &[7], 3);
        p.run(4, false, &[], 0);
        assert!(p.run(600, false, &[7], 2) <= 60, "Windows: the same app plays again, 4 s later");
    }

    #[test]
    fn a_new_use_of_the_microphone_inherits_nothing_from_the_call_before() {
        let mut c = Calls(BTreeMap::new());
        let play = [("Discord".to_string(), 7)];
        for t in 1000..1100 { c.mic("Discord", t); c.playing(t, &play); }
        assert!(!c.0["Discord"].quiet(1105) && c.0["Discord"].quiet(1108), "looked at more often soon after it, not a minute later");
        // the call is over, and nobody looked at what plays since: a voice message while a video plays
        for t in 1200..1210 { c.mic("Discord", t); c.heard("Discord", t); c.playing(t, &play); }
        for t in 1210..1300 { c.heard("Discord", t); c.playing(t, &play); }
        assert!(!c.0.contains_key("Discord"));
    }

    #[test]
    fn a_call_that_isnt_measured_is_over_after_a_minute() {
        // no app tracks: nobody says what plays or what is heard
        let c = Call { mic: 1000, ..Default::default() };
        assert!(c.goes_on(1059) && !c.goes_on(1060));
    }

    #[test]
    fn a_look_that_comes_late_doesnt_end_it() {
        let mut c = Calls(BTreeMap::new());
        let (zoom, play) = ("Zoom", [("Zoom".to_string(), 7)]);
        for t in 1000..1300 {
            if t < 1070 && t % 4 == 0 { c.mic(zoom, t); }
            c.heard(zoom, t);
            if t % 6 == 0 && t <= 1194 { c.playing(t, &play); }
        }
        for t in 1180..1230 { c.heard(zoom, t); }
        assert!(c.0[zoom].goes_on(1194 + GONE), "Windows is asked every 6 s, one look may fail");
        assert!(!c.0[zoom].goes_on(1195 + GONE));
    }
}
