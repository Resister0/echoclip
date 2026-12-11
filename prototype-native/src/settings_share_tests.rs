//! Settings > Capture Hotkeys: keys shared between a clip key and Screenshot / Record (keyshare.rs), 11 Dec 2026.
use super::*;

fn store(name: &str) -> Store {
    let file = std::env::temp_dir().join(format!("echo-sharekey-test-{}-{name}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let Value::Object(v) = defaults() else { panic!() };
    Store { file, v, found: false, listening: String::new(), sec: "hotkeys".into(), query: String::new(), games: vec![], usage: vec![], total: 0, monitors: vec![], mics: vec![], mic_test: String::new(), mic_default: String::new(), outs: Default::default() }
}

/// 11 Dec 2026: a clip key and the Screenshot / Record key share a key (keyshare.rs); two clip keys still swap
#[test]
fn clip_and_screenshot_share_a_key() {
    let mut s = store("share");
    s.listening = "shot".into();
    let msg = s.key("Alt+F10").unwrap_or_default();
    assert_eq!(msg, "Alt + F10 now saves a clip and takes a screenshot");
    assert_eq!(s.s("screenshot_key"), "Alt+F10");
    assert_eq!(s.hotkeys()[0]["keys"], json!("Alt+F10"));
    s.listening = "long".into();
    assert!(s.key("Alt+F10").unwrap_or_default().contains("starts or stops recording"));
    assert_eq!(s.s("session_key"), "Alt+F10");
    if s.hotkeys().len() > 1 {
        s.listening = "hk:1".into();
        assert!(s.key("Alt+F10").unwrap_or_default().contains("swapped"));
    }
    let _ = std::fs::remove_file(&s.file);
}
