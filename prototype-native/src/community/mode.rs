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

fn is_on(settings: Option<&Value>, switched_off: bool) -> bool {
    !switched_off && settings.is_some_and(|v| v["community"] == true)
}

/// somebody said yes or no: in the setup, in the one question or in Settings
pub fn chosen(settings: Option<&Value>) -> bool {
    settings.is_some_and(|v| v["community"].is_boolean())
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
    fn the_servers_switch_wins_and_leaves_the_setting() {
        let v = json!({ "community": true });
        assert!(!is_on(Some(&v), true));
        assert!(is_on(Some(&v), false), "back by itself when the switch goes");
    }

    #[test]
    fn every_place_is_named_once() {
        let mut k = KEYS.to_vec();
        k.sort_unstable();
        k.dedup();
        assert_eq!(k.len(), KEYS.len());
    }
}
