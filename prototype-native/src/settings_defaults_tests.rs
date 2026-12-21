//! The Settings page's defaults() against the recorder's own (echo-core Settings::default): a key both know starts
//! the same in both, so a fresh install shows what the recorder really uses (17 Dec 2026, bug hunt 2 F7).
use super::*;

#[test]
fn app_defaults_match_echo_core() {
    let Value::Object(app) = defaults() else { panic!() };
    let Value::Object(core) = serde_json::to_value(echo_core::settings::Settings::default()).unwrap() else { panic!() };
    // set by the machine or on purpose different in the window (with their reason in defaults())
    let skip = ["clips_dir", "screenshot_key", "theme", "hotkeys", "games", "language", "sound_files"];
    let mut differ = vec![];
    for (k, v) in &app {
        if skip.contains(&k.as_str()) {
            continue;
        }
        if let Some(c) = core.get(k) {
            let same = match (v.as_f64(), c.as_f64()) {
                (Some(a), Some(b)) => (a - b).abs() < 1e-6,
                _ => v == c,
            };
            if !same {
                differ.push(format!("{k}: window {v} / recorder {c}"));
            }
        }
    }
    for k in ["rec_qp", "rec_cq", "rec_fps", "rec_kbps", "rec_max_kbps"] {
        assert!(app.contains_key(k), "{k} missing from defaults()");
    }
    assert!(differ.is_empty(), "{differ:#?}");
}
