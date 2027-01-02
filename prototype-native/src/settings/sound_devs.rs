// The choices of Settings > Audio > Sound devices (10 Dec 2026, GitHub #6): which output device "Game and desktop
// sound" and "Voice chat" are recorded from - for Elgato Wave Link, SteelSeries Sonar, VoiceMeeter and other mixers
// that give game and chat a device each. The recorder side is echo-core's recorder/outdev.rs.

/// the list Echo found at start (setup.rs), as select options: the default (or "by app") first, then every output
/// device, and a saved device that is gone as "<name> (not connected)"
pub fn opts(found: &[(String, String)], default: &str, cur: &str, voice: bool) -> Vec<(String, String, String)> {
    let first = if voice {
        "By app (Discord, TeamSpeak…)".to_string()
    } else {
        let sys = if cfg!(windows) { "Windows default" } else { "System default" };
        if default.is_empty() { sys.to_string() } else { format!("{sys} ({default})") }
    };
    let mut v = vec![(String::new(), first, String::new())];
    v.extend(found.iter().map(|(id, l)| (id.clone(), l.clone(), String::new())));
    if !cur.is_empty() && !found.iter().any(|(id, _)| id == cur) {
        v.push((cur.to_string(), format!("{cur} (not connected)"), String::new()));
    }
    v
}

/// the Desktop audio row's line: the default, or the device picked under Sound devices
pub fn desktop_sub(found: &[(String, String)], cur: &str) -> String {
    if cur.is_empty() {
        return "Everything playing on your default output device.".into();
    }
    let name = found.iter().find(|(id, _)| id == cur).map_or(cur, |(_, l)| l.as_str());
    format!("Everything playing on {name}.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found() -> Vec<(String, String)> {
        vec![("Speakers".into(), "Speakers".into()), ("Voice chat (Elgato Virtual Audio)".into(), "Voice chat (Elgato Virtual Audio)".into())]
    }

    #[test]
    fn the_default_comes_first_then_every_device() {
        let o = opts(&found(), "Speakers", "", false);
        assert_eq!(o[0].0, "");
        assert!(o[0].1.ends_with("default (Speakers)"), "{}", o[0].1);
        assert_eq!(o.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["", "Speakers", "Voice chat (Elgato Virtual Audio)"]);
    }

    #[test]
    fn voice_chat_starts_with_by_app() {
        let o = opts(&found(), "Speakers", "", true);
        assert!(o[0].1.starts_with("By app"));
        assert_eq!(o.len(), 3);
    }

    #[test]
    fn the_desktop_line_names_the_picked_device() {
        assert!(desktop_sub(&found(), "").contains("default output device"));
        assert_eq!(desktop_sub(&[("wavelink_game".into(), "Game (Wave Link)".into())], "wavelink_game"), "Everything playing on Game (Wave Link).");
    }

    #[test]
    fn a_saved_device_that_is_gone_stays_in_the_list() {
        let o = opts(&found(), "Speakers", "Game (Elgato Virtual Audio)", false);
        assert_eq!(o.last().unwrap().1, "Game (Elgato Virtual Audio) (not connected)");
        assert_eq!(opts(&found(), "", "Speakers", false).len(), 3, "a connected one isn't added twice");
    }
}
