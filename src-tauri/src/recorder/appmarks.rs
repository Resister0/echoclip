//! Where each app track (Game / Voice chat / Browser / Music) plays: on the recorded default output device, or on
//! another one - then the mix doesn't have it and a saved clip mixes its own track in (18 Nov 2026). Moved out of
//! audio.rs on 16 Dec 2026.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

/// 18 Nov 2026: when each app (Game/Discord/Browser/Music) was last heard on ANOTHER output device than the
/// recorded default one / on the recorded one (now_ms, 0 = never; app_supervisor, Windows). Latest says "another"
/// = the "everything" mix doesn't have it, so saving a clip mixes its own track into the mix (join) - for the
/// WHOLE clip, and the recording itself does no extra work.
static OFF_AT: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

static ON_AT: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// The changes: (track, since when, off). A changed default device no longer empties the buffer (reopen.rs), so one clip can have minutes
/// from before and after it, and only one of the two needs the app mixed in.
static CHANGES: Mutex<Vec<(usize, u64, bool)>> = Mutex::new(Vec::new());
/// the desktop sound was opened again
static MOVED: AtomicU64 = AtomicU64::new(0);

/// When it changed: noticed at `now`, up to 6 s late, and last seen the old way at `seen` (only an app that plays is seen, so in between it
/// was mostly quiet). A new desktop device in between is the reason.
fn since(seen: u64, moved: u64, now: u64) -> u64 {
    if (seen..=now).contains(&moved) { moved } else { seen }
}

pub(super) fn moved(now: u64) {
    MOVED.store(now, Ordering::Relaxed);
}

/// Where a track has to be mixed in between two moments (ms): the parts in seconds from `from`. None = the whole time
type Parts = Option<Vec<(f64, f64)>>;

fn parts(changes: &[(usize, u64, bool)], k: usize, off_now: bool, from: u64, to: u64) -> Option<Parts> {
    // what it was before the first change inside is the other one of that change
    let inside: Vec<(u64, bool)> = changes.iter().filter(|c| c.0 == k && c.1 > from && c.1 < to).map(|c| (c.1, c.2)).collect();
    let later = changes.iter().find(|c| c.0 == k && c.1 >= to).map(|c| !c.2);
    let Some(first) = inside.first() else { return later.unwrap_or(off_now).then_some(None) };
    let sec = |t: u64| (t - from) as f64 / 1000.0;
    let (mut v, mut since) = (Vec::new(), (!first.1).then_some(0.0));
    for (t, off) in inside {
        match (since, off) {
            (None, true) => since = Some(sec(t)),
            (Some(a), false) => { v.push((a, sec(t))); since = None; }
            _ => {}
        }
    }
    if let Some(a) = since { v.push((a, sec(to) + 60.0)); }
    (!v.is_empty()).then_some(Some(v))
}

/// The app tracks (a:3 game .. a:6 music) to mix into a clip from `from` to `to`, and when. `apps` = "Only the apps below": that main
/// track is made of the app tracks already
pub(super) fn off_between(apps: bool, from: u64, to: u64) -> Vec<(u32, Parts)> {
    if apps { return vec![]; }
    let (c, now) = (CHANGES.lock().unwrap_or_else(|e| e.into_inner()), off_tracks());
    (0..4).filter_map(|k| parts(&c, k, now.contains(&(3 + k as u32)), from, to).map(|p| (3 + k as u32, p))).collect()
}

/// ffmpeg's filter that mixes them into the main track
pub(super) fn mix_filter(off: &[(u32, Parts)]) -> String {
    let (mut before, mut ins) = (String::new(), String::new());
    for (t, p) in off {
        match p {
            None => ins += &format!("[0:a:{t}]"),
            Some(p) => {
                let on: Vec<String> = p.iter().map(|(a, b)| format!("between(t,{a:.3},{b:.3})")).collect();
                before += &format!("[0:a:{t}]volume=0:enable='not({})'[p{t}];", on.join("+"));
                ins += &format!("[p{t}]");
            }
        }
    }
    format!("{before}[0:a:0]{ins}amix=inputs={}:normalize=0:duration=first[mix]", off.len() + 1)
}

/// Notes where an app track plays, with a log line when that changes.
#[allow(dead_code)]
pub(super) fn set_app_device(k: usize, off: bool, now: u64) {
    let (o, i) = (OFF_AT[k].load(Ordering::Relaxed), ON_AT[k].load(Ordering::Relaxed));
    let (was, seen) = (o > i, o.max(i));
    (if off { &OFF_AT[k] } else { &ON_AT[k] }).store(now, Ordering::Relaxed);
    if was != off {
        if seen > 0 { // else heard for the first time: it was never the other way
            let mut c = CHANGES.lock().unwrap_or_else(|e| e.into_inner());
            c.retain(|x| x.1 + 2 * 3600 * 1000 > now); // longer than any buffer
            c.push((k, since(seen, MOVED.load(Ordering::Relaxed), now), off));
        }
        super::log_later(&format!("audio: {} plays to {} - {}", super::audio::APP_TRACKS[k],
            if off { "another output device than the recorded default" } else { "the recorded default device" },
            if off { "saved clips mix its track in" } else { "the mix has it already" }));
    }
}

/// never heard yet (look at the audio sessions right away)
#[allow(dead_code)]
pub(super) fn unknown(k: usize) -> bool {
    OFF_AT[k].load(Ordering::Relaxed) == 0 && ON_AT[k].load(Ordering::Relaxed) == 0
}

/// clip track numbers (a:3 game .. a:6 music) last heard on another device
pub(super) fn off_tracks() -> Vec<u32> {
    (0..4).filter(|&k| OFF_AT[k].load(Ordering::Relaxed) > ON_AT[k].load(Ordering::Relaxed)).map(|k| 3 + k as u32).collect()
}

/// Voice chat is "by app" again: forget where the voice device played. Linux never set ON_AT again, so every save went
/// on mixing the Voice chat track into the mix - Discord twice, louder, until Echo restarted (16 Dec 2026, bug hunt
/// R10). Windows' supervisor finds out again within ~2 s (an unknown place is looked at right away).
pub(super) fn forget_voice_device() {
    OFF_AT[1].store(0, Ordering::Relaxed);
    ON_AT[1].store(0, Ordering::Relaxed);
    CHANGES.lock().unwrap_or_else(|e| e.into_inner()).retain(|c| c.0 != 1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_over_a_new_default_device_mixes_only_the_part_that_needs_it() {
        // the speakers are the default and Discord plays on the headset; at 100 s the headset becomes the default
        let c = [(1, 100_000, false)];
        let at = |from, to| parts(&c, 1, false, from, to);
        assert_eq!(at(40_000, 160_000), Some(Some(vec![(0.0, 60.0)])), "a minute with it, a minute without");
        assert_eq!(at(110_000, 160_000), None, "all of it after the change");
        assert_eq!(at(10_000, 90_000), Some(None), "all of it before");
        assert_eq!(parts(&c, 2, true, 40_000, 160_000), Some(None), "another track that never changed");
        assert_eq!((since(96_000, 99_000, 102_000), since(96_000, 5_000, 102_000)), (99_000, 96_000), "noticed at 102 s");
        // and back again
        let c = [(1, 100_000, false), (1, 130_000, true)];
        assert_eq!(parts(&c, 1, true, 40_000, 160_000), Some(Some(vec![(0.0, 60.0), (90.0, 180.0)])));
        assert_eq!(parts(&[(1, 100_000, true)], 1, true, 40_000, 160_000), Some(Some(vec![(60.0, 180.0)])));
    }

    #[test]
    fn a_clip_without_a_change_gets_the_same_filter_as_always() {
        assert_eq!(mix_filter(&[(4, None), (6, None)]), "[0:a:0][0:a:4][0:a:6]amix=inputs=3:normalize=0:duration=first[mix]");
        assert_eq!(mix_filter(&[(4, Some(vec![(0.0, 60.0)])), (5, None)]),
            "[0:a:4]volume=0:enable='not(between(t,0.000,60.000))'[p4];[0:a:0][p4][0:a:5]amix=inputs=3:normalize=0:duration=first[mix]");
    }

    #[test]
    fn voice_back_to_by_app_stops_the_extra_mix() {
        // the voice device played elsewhere (set directly: set_app_device writes the real recorder log)
        OFF_AT[1].store(5, Ordering::Relaxed);
        assert!(off_tracks().contains(&4));
        assert!(off_between(false, 1000, 9000).contains(&(4, None)));
        assert!(off_between(true, 1000, 9000).is_empty(), "\"Only the apps below\" has them already: never twice");
        forget_voice_device();
        assert!(!off_tracks().contains(&4), "by app again: track 4 isn't mixed in twice");
        assert!(unknown(1));
    }
}
