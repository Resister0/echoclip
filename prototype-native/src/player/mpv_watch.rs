//! mpv's values as mpv sends them (PROPERTY_CHANGE events), so Echo reads its own copy instead of asking mpv and
//! waiting. Asking waits for mpv's core; during a seek with the render API that core waits for Echo to draw - on the
//! same thread - and both waited until mpv gave up after ~200 ms (21 Dec 2026, every read during a play head drag).
//! mpv.rs registers WATCHED when mpv starts and fills this from drain_events; Mpv::val reads it.
use std::cell::RefCell;
use std::collections::HashMap;

/// the values mpv sends by itself. Only ones that are read while Echo runs (the player's tick, the frame hook, the
/// editor's clock); each change of one is one small event.
pub const WATCHED: &[&str] = &[
    "path",
    "time-pos",
    "duration",
    "pause",
    "eof-reached",
    "seeking",
    "speed",
    "paused-for-cache",
    "demuxer-cache-time",
    "osd-width",
    "osd-height",
    "hwdec-current",
    "video-format",
    "video-codec",
    "video-params/w",
    "video-params/h",
    "container-fps",
    "estimated-vf-fps",
    "frame-drop-count",
    "decoder-frame-drop-count",
    "vo-configured",
];

/// values that stand still until something changes them (not the position or counters, which move all the time):
/// these are compared with mpv's own answer now and then (Mpv::val) - a difference goes in the log once
pub const STEADY: &[&str] = &["osd-width", "osd-height", "pause", "duration", "speed", "hwdec-current", "video-format", "video-codec", "video-params/w", "video-params/h", "container-fps", "vo-configured"];

/// every this many reads of a steady value, one is compared with mpv's own answer
pub const CHECK_EVERY: u32 = 400;

/// the copy: name -> the last value mpv sent (None = mpv says it has none now, e.g. no file)
#[derive(Default)]
pub struct Watch {
    vals: RefCell<HashMap<String, Option<String>>>,
}

impl Watch {
    /// mpv sent a new value (None: the property is unavailable now)
    pub fn changed(&self, name: &str, v: Option<String>) {
        if WATCHED.contains(&name) {
            self.vals.borrow_mut().insert(name.to_string(), v);
        }
    }

    /// Some(value) once mpv has sent this one; None = not yet (or not watched): ask mpv instead
    pub fn get(&self, name: &str) -> Option<Option<String>> {
        self.vals.borrow().get(name).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_copy_holds_what_mpv_sent_last() {
        let w = Watch::default();
        assert_eq!(w.get("time-pos"), None, "nothing sent yet: ask mpv");
        w.changed("time-pos", Some("1.500000".into()));
        w.changed("time-pos", Some("2.250000".into()));
        assert_eq!(w.get("time-pos"), Some(Some("2.250000".into())));
        // no file: mpv says the value is gone - that is an answer too, not "ask again"
        w.changed("time-pos", None);
        assert_eq!(w.get("time-pos"), Some(None));
    }

    #[test]
    fn only_watched_values_are_kept() {
        let w = Watch::default();
        w.changed("media-title", Some("x".into()));
        assert_eq!(w.get("media-title"), None);
        assert!(WATCHED.contains(&"seeking") && WATCHED.contains(&"osd-width"));
        assert!(STEADY.iter().all(|k| WATCHED.contains(k)), "only watched values can be compared");
    }
}
