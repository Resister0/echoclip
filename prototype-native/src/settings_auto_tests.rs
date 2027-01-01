//! Every switch in Settings is saved, also the ones that aren't in defaults(): Auto-clips' games and events, Community.
use super::*;

fn store() -> Store {
    let file = std::env::temp_dir().join(format!("echo-auto-test-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let Value::Object(v) = defaults() else { panic!() };
    Store { file, v, found: false, listening: String::new(), sec: "hotkeys".into(), query: String::new(), games: vec![], usage: vec![], total: 0, monitors: vec![], mics: vec![], mic_test: String::new(), voice_test: String::new(), mic_default: String::new(), outs: Default::default() }
}

#[test]
fn auto_clip_switches_save() {
    // load() adds the games and their events; set() has to take them
    let mut s = store();
    for src in &crate::autoclip::SOURCES {
        s.v.insert(src.key.into(), json!(false));
        s.v.insert(format!("{}_do", src.key), json!(""));
        for e in src.events { s.v.insert(e.0.into(), json!(e.2)); }
    }
    for src in &crate::autoclip::SOURCES {
        assert_eq!(s.set(src.key, "true"), None, "{}", src.key);
        assert!(s.b(src.key));
        assert_eq!(s.set(&format!("{}_do", src.key), "mark"), None);
        for e in src.events { assert_eq!(s.set(e.0, "false"), None, "{}", e.0); }
    }
    assert!(s.set("no_such_key", "true").is_some());
    let _ = std::fs::remove_file(&s.file);
}


/// each switch the pages draw, clicked on and off again: set() used to say "unknown setting" to one without a default
#[test]
fn every_switch_saves() {
    let src = [include_str!("settings.rs"), include_str!("settings_rec.rs"), include_str!("settings_clips.rs"), include_str!("settings_echo.rs"), include_str!("settings_rows.rs")].concat();
    let keys: std::collections::BTreeSet<&str> = src.split("self.sw(\"").skip(1).filter_map(|x| x.split('"').next()).collect();
    assert!(keys.len() > 20 && keys.contains("community"), "{keys:?}");
    let mut s = store();
    s.file.set_extension("all.json");
    let failed: Vec<String> = keys.iter().flat_map(|k| ["true", "false"].map(|v| s.set(k, v))).flatten().collect();
    let _ = std::fs::remove_file(&s.file);
    assert!(failed.is_empty(), "{failed:#?}");
    assert_eq!(s.v["community"], json!(false));
}

#[test]
fn a_found_box_without_a_title_has_no_dot_after_its_page() {
    let mut s = store();
    s.query = "show community".into();
    let titles: Vec<String> = s.page().2.iter().map(|b| b.0.to_string()).collect();
    assert_eq!(titles, ["COMMUNITY"]);
}

/// Nine steps fit next to "Skip setup" in the smallest window (1060 x 600), ten only just. Another one takes the place of one.
#[test]
fn the_setup_has_nine_steps_at_most() {
    let mut s = store();
    s.file.set_extension("steps.json");
    let steps = s.titles_of("setup");
    // Community's step is there only when the server offers it: always counted
    let n = steps.len() + usize::from(!steps.iter().any(|t| t == "Community"));
    assert!(n <= 9 && steps.iter().any(|t| t == "Auto-clips"), "{steps:?}");
    let bare: Vec<_> = steps.iter().filter(|t| crate::setup::step_text(t).icon.is_empty()).collect();
    assert!(bare.is_empty(), "steps without an icon: {bare:?}");
    // the switches of the Auto-clips step save, and the page shows what was picked
    assert_eq!(s.set("autopick:auto_cs2", "true"), None);
    assert!(s.b("auto_cs2") && s.b("auto_clips"));
    assert_eq!(s.set("autopick:auto_cs2", "false"), None);
    assert!(!s.b("auto_cs2") && !s.b("auto_clips"));
    let _ = std::fs::remove_file(&s.file);
}

/// neither card is marked before somebody clicks one, and Next waits for it
#[test]
fn the_community_step_has_nothing_picked_beforehand() {
    let mut s = store();
    s.file.set_extension("pick.json");
    assert!(!s.community_pair().on2);
    assert_eq!(s.set("community", "false"), None);
    let no = s.community_pair();
    assert!(no.on2 && !no.on, "No is an answer too");
    assert_eq!(s.set("community", "true"), None);
    let yes = s.community_pair();
    assert!(yes.on2 && yes.on);
    let _ = std::fs::remove_file(&s.file);
}

/// New Year took Halloween's place: a new user doesn't see the old one, who has it keeps it
#[test]
fn halloween_shows_only_where_it_is_picked() {
    use slint::Model;
    let ids = |cur: &str| theme_cards(cur, "", "", "").iter().map(|c| (c.id.to_string(), c.on)).collect::<Vec<_>>();
    assert!(!ids("").iter().any(|c| c.0 == "halloween") && ids("").iter().any(|c| c.0 == "newyear"));
    assert!(ids("halloween").contains(&("halloween".into(), true)));
    assert_eq!(theme_vars("halloween", "", "", "").accent_hex, "#f08a1a");
}
