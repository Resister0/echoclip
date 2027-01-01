//! The setup's Auto-clips step: one switch per game (24 Dec 2026: they were only in Settings, so a new player never heard of
//! them). A switch here stands for two settings, the game's own and "auto_clips" over all of them, so the first game picked
//! is enough. Everything starts off.
use crate::autoclip::{Source, SOURCES};
use serde_json::{json, Value};

/// a switch of the setup is this + the source's own key
pub const PRE: &str = "autopick:";

/// Rob Run only marks its moments (autoclip::first_do), so it doesn't fit "saved by itself".
pub fn offered() -> impl Iterator<Item = &'static Source> {
    SOURCES.iter().filter(|s| crate::autoclip::first_do(s.key).is_empty() && crate::autoclip::shown(s))
}

/// What a click writes. `is` = is this setting on now?
/// While auto-clips are off, every switch here shows off, also a game that is still on underneath: picking one game then
/// turns those off, or they would come back with it.
pub fn write(key: &str, on: bool, is: impl Fn(&str) -> bool) -> Option<Vec<(&'static str, Value)>> {
    let s = SOURCES.iter().find(|s| s.key == key)?;
    let all = is("auto_clips");
    let mut out = vec![(s.key, json!(on))];
    let rest = SOURCES.iter().filter(|o| o.key != key && is(o.key));
    if all {
        out.push(("auto_clips", json!(on || rest.count() > 0)));
    } else if on {
        out.extend(rest.map(|o| (o.key, json!(false))));
        out.push(("auto_clips", json!(true)));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(on: &[&str], key: &str, to: bool) -> Vec<&'static str> {
        let mut now: std::collections::BTreeMap<&str, bool> = SOURCES.iter().map(|s| s.key).chain(["auto_clips"]).map(|k| (k, on.contains(&k))).collect();
        for (k, v) in write(key, to, |k| on.contains(&k)).unwrap() {
            now.insert(k, v == json!(true));
        }
        SOURCES.iter().map(|s| s.key).chain(["auto_clips"]).filter(|k| now[k]).collect()
    }

    #[test]
    fn one_switch_is_enough() {
        assert_eq!(after(&[], "auto_cs2", true), ["auto_cs2", "auto_clips"]);
        assert_eq!(after(&["auto_cs2", "auto_clips"], "auto_rl", true), ["auto_cs2", "auto_rl", "auto_clips"]);
        assert_eq!(after(&["auto_cs2", "auto_rl", "auto_clips"], "auto_rl", false), ["auto_cs2", "auto_clips"]);
        assert_eq!(after(&["auto_cs2", "auto_clips"], "auto_cs2", false), [""; 0], "the last one turns it all off");
        assert!(write("auto_nothing", true, |_| false).is_none());
    }

    #[test]
    fn a_game_that_showed_off_stays_off() {
        assert_eq!(after(&["auto_mc", "auto_shout"], "auto_cs2", true), ["auto_cs2", "auto_clips"]);
        assert_eq!(after(&["auto_mc"], "auto_cs2", false), ["auto_mc"]);
    }

    #[test]
    fn only_games_that_save_a_clip() {
        assert!(offered().any(|s| s.key == "auto_cs2") && offered().all(|s| s.key != "auto_robrun"));
    }
}
