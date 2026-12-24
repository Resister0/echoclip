//! Community in Echo is a choice: one setting (`community` in settings.json), and this file is the only one that reads it. A
//! missing setting was never chosen and counts as off, so an update never switches it on by itself. The server's switch
//! off:community makes everything look and act as off while the setting stays as it is.
//! Every place in Echo that differs has a key here and a row in the table of on and off; check.sh compares the two.
use serde_json::Value;

/// the places that differ. `side` = the sidebar on Home, `button` = Post under Share link on Home, `face` = the picture in the top
/// bar, `row` = Echo Profile at the bottom left, `prof` = the page in Settings, `set` = Settings > Community, `post` = the
/// posting window, `hint` = the note after a share link, `done` = the note after posting, `link` = where a person's page
/// opens, `net` = what the server is asked, `mem` = what stays in memory
pub const KEYS: [&str; 12] = ["side", "button", "face", "row", "prof", "set", "post", "hint", "done", "link", "net", "mem"];

/// Small things of Community that somebody may not want, each with its switch in Settings > Community: key, name, what it does.
/// A missing one counts as on.
pub const WANTS: [(&str, &str, &str); 6] = [
    ("co_share", "Post to Community in the Library", "When off, the share menu in the Library only makes links. The Post button on Home stays."),
    ("co_stay", "Return to the page you left", "Home opens the Community page you were on before you went to the Library or Settings."),
    ("co_next", "Play the next clip by itself", "Starts 5 seconds after a clip ends."),
    ("co_games", "Games in the sidebar", "When off, you still find them on the Games page."),
    ("co_counts", "Show what's new", "The dot on your picture and the numbers next to New and Following."),
    ("co_move", "Moving profiles", "When off, backgrounds and effects on profiles stand still."),
];

fn wanted(settings: Option<&Value>, key: &str) -> bool {
    !settings.is_some_and(|v| v[key] == false)
}
pub fn wants(key: &str) -> bool {
    debug_assert!(is_want(key), "{key} has no switch");
    wanted(crate::library::echo_settings().as_ref(), key)
}
pub fn is_want(key: &str) -> bool {
    WANTS.iter().any(|w| w.0 == key)
}

fn is_on(settings: Option<&Value>, switched_off: bool) -> bool {
    !switched_off && settings.is_some_and(|v| v["community"] == true)
}

/// somebody said yes or no: in the setup, in the one question or in Settings
pub fn chosen(settings: Option<&Value>) -> bool {
    settings.is_some_and(|v| v["community"].is_boolean())
}

/// for the anonymous numbers (perf.rs): 1 on, 0 off, n never chosen (cloud/src/comuse.js counts them). Settings that can't
/// be read say nothing, or they would count as never chosen
fn word(settings: Option<&Value>) -> &'static str {
    match (settings.is_some(), chosen(settings), is_on(settings, false)) {
        (false, ..) => "",
        (_, false, _) => "&com=n",
        (_, _, on) => if on { "&com=1" } else { "&com=0" },
    }
}
pub fn choice() -> &'static str {
    word(crate::library::echo_settings().as_ref())
}

/// is there enough on the page to ask about it? The update check's answer says so (cloud/src/appcommunity.js READY), so
/// nothing is asked for while Community is off
pub fn offered() -> bool {
    crate::autoclip::allowed("community") && !stopped()
}

/// the server switched it off for everybody
pub fn stopped() -> bool {
    crate::crashmark::off("community")
}

pub fn on() -> bool {
    is_on(crate::library::echo_settings().as_ref(), stopped())
}

/// does this one place look the way it does with Community on?
pub fn shows(key: &str) -> bool {
    debug_assert!(KEYS.contains(&key), "{key} has no row in the table");
    KEYS.contains(&key) && on()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn never_chosen_is_off() {
        assert!(!is_on(None, false));
        for v in [json!({}), json!({ "community": null }), json!({ "community": "true" }), json!({ "community": 1 }), json!({ "community": false })] {
            assert!(!is_on(Some(&v), false), "{v}");
        }
        assert!(is_on(Some(&json!({ "community": true })), false));
        assert!(!chosen(None) && !chosen(Some(&json!({}))) && chosen(Some(&json!({ "community": false }))));
    }

    #[test]
    fn the_numbers_tell_off_from_never_asked() {
        for (v, w) in [(json!({ "community": true }), "&com=1"), (json!({ "community": false }), "&com=0"), (json!({}), "&com=n"), (json!({ "community": "true" }), "&com=n")] {
            assert_eq!(word(Some(&v)), w, "{v}");
        }
        assert_eq!(word(None), "");
    }

    #[test]
    fn the_servers_switch_wins_and_leaves_the_setting() {
        let v = json!({ "community": true });
        assert!(!is_on(Some(&v), true));
        assert!(is_on(Some(&v), false), "back by itself when the switch goes");
    }

    #[test]
    fn a_small_thing_is_there_until_it_is_switched_off() {
        assert!(wanted(None, "co_next") && wanted(Some(&json!({ "co_share": false })), "co_next"));
        assert!(!wanted(Some(&json!({ "co_next": false })), "co_next"));
        assert!(is_want("co_next") && !is_want("community") && !is_want("co_signin"));
    }

    #[test]
    fn every_place_is_named_once() {
        let mut k = KEYS.to_vec();
        k.sort_unstable();
        k.dedup();
        assert_eq!(k.len(), KEYS.len());
    }
}
