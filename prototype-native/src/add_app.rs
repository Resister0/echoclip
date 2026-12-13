//! Settings > Audio > Add an app, the logic: the texts, the rows for the apps you added, and which program and track an
//! answer means. For apps Echo doesn't know, or one you want on another track (echo-core recorder/myapps.rs sorts them).
//! The dialogs are lib_set.rs add_app_dialog. 13 Dec 2026.

use echo_core::recorder::Program;
use serde_json::{Map, Value};

/// An app playing sound and the track it's on now
pub type Playing = (Program, Option<&'static str>);

/// The tracks to choose from: (the button, the setting's word)
pub const TRACKS: [(&str, &str); 3] = [("Music", "music"), ("Voice chat", "voice"), ("Browsers", "browser")];

/// The first dialog's text: with or without apps to pick from
pub fn intro(empty: bool) -> &'static str {
    if empty {
        "Play something in the app, then come back here - or type its program name (e.g. myplayer or myplayer.exe)."
    } else {
        "Pick the app from those playing sound now, or type its program name (e.g. myplayer or myplayer.exe)."
    }
}

/// What a button on the Audio page asks for
#[derive(Debug, PartialEq)]
pub enum Act {
    Add,
    Remove(String),
}
impl Act {
    pub fn parse(act: &str) -> Option<Self> {
        if act == "appadd" {
            return Some(Self::Add);
        }
        act.strip_prefix("appremove:").map(|k| Self::Remove(k.to_string()))
    }
}

/// The line under an app you added
fn on_track(track: &str) -> Option<&'static str> {
    Some(match track {
        "music" => "Added by you, on the Music track",
        "voice" => "Added by you, on the Voice chat track",
        "browser" => "Added by you, on the Browsers track",
        _ => return None,
    })
}

/// The apps you added, from the settings: (name, the line under it, the button's act)
pub fn added(settings: &Map<String, Value>) -> Vec<(String, &'static str, String)> {
    let list = settings.get("my_apps").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    list.iter()
        .filter_map(|m| {
            let key = m["exe"].as_str().filter(|e| !e.is_empty())?;
            Some((m["name"].as_str()?.to_string(), on_track(m["track"].as_str()?)?, format!("appremove:{key}")))
        })
        .collect()
}

/// The pick list's rows: (name, where its sound is now, the answer it gives)
pub fn rows(apps: &[Playing]) -> Vec<(String, &'static str, String)> {
    let now = |t: &Option<&str>| match t {
        Some("Music") => "On the Music track now",
        Some("Voice chat") => "On the Voice chat track now",
        Some("Browser") => "On the Browsers track now",
        _ => "",
    };
    apps.iter().enumerate().map(|(i, (p, t))| (p.name.clone(), now(t), format!("p:{i}"))).collect()
}

/// The program and name for the dialog's answer: a row ("p:<n>") or the typed name ("typed"). None = closed or empty.
pub fn pick(answer: &str, typed: &str, apps: &[Playing]) -> Option<(String, String)> {
    if let Some(i) = answer.strip_prefix("p:").and_then(|i| i.parse::<usize>().ok()) {
        return apps.get(i).map(|(p, _)| (p.stem.clone(), p.name.clone()));
    }
    let typed = typed.trim().trim_matches('"');
    (answer == "typed" && !typed.is_empty()).then(|| (typed.to_string(), String::new()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, track: Option<&'static str>) -> Playing {
        (Program { name: name.into(), stem: name.to_lowercase(), exe: String::new() }, track)
    }

    #[test]
    fn answers() {
        let apps = [app("Harmony", None), app("Brave", Some("Browser"))];
        assert_eq!(pick("p:0", "", &apps), Some(("harmony".into(), "Harmony".into())));
        assert_eq!(pick("p:4", "", &apps), None);
        assert_eq!(pick("typed", " \"My Player.exe\" ", &apps), Some(("My Player.exe".into(), String::new())));
        assert_eq!(pick("typed", "  ", &apps), None);
        assert_eq!(pick("", "x", &apps), None);
        assert_eq!(rows(&apps)[0], ("Harmony".into(), "", "p:0".into()));
        assert_eq!(rows(&apps)[1].1, "On the Browsers track now");
    }

    #[test]
    fn every_track_has_its_line() {
        for t in echo_core::recorder::APP_TRACKS.iter().skip(1) {
            assert_ne!(rows(&[app("x", Some(t))])[0].1, "", "{t}");
        }
        assert!(TRACKS.iter().all(|(_, word)| on_track(word).is_some()));
    }

    #[test]
    fn buttons_and_rows() {
        assert_eq!(Act::parse("appadd"), Some(Act::Add));
        assert_eq!(Act::parse("appremove:my player"), Some(Act::Remove("my player".into())));
        assert_eq!(Act::parse("gameadd"), None);
        let v = serde_json::json!({ "my_apps": [{ "exe": "harmony", "name": "Harmony", "track": "music" }, { "exe": "", "name": "x", "track": "music" }, { "exe": "y", "name": "y", "track": "?" }] });
        assert_eq!(added(v.as_object().unwrap()), [("Harmony".to_string(), "Added by you, on the Music track", "appremove:harmony".to_string())]);
        assert!(added(&Map::new()).is_empty());
    }
}
