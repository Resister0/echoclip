//! Settings > Quality: the size per minute / clip / hour says "up to" where the size follows the picture (smart
//! bitrate, Record's VBR on Windows) and "≈" where it's a steady rate (21 Dec 2026).
use super::*;

fn store(pairs: &[(&str, Value)]) -> Store {
    let file = std::env::temp_dir().join(format!("echo-size-test-{}.json", std::process::id()));
    let Value::Object(mut v) = defaults() else { panic!() };
    for (k, x) in pairs {
        v.insert((*k).into(), x.clone());
    }
    Store { file, v, found: false, listening: String::new(), sec: "quality".into(), query: String::new(), games: vec![], usage: vec![], total: 0, monitors: vec![], mics: vec![], mic_test: String::new(), voice_test: String::new(), mic_default: String::new(), outs: Default::default() }
}

#[test]
fn a_steady_rate_says_about() {
    let s = store(&[("smart_bitrate", json!(false)), ("quality_tab", json!("clips"))]);
    let (_, _, min, clip, _) = s.hero();
    assert!(min.starts_with("≈ ") && clip.starts_with("≈ "), "{min} / {clip}");
    let s = store(&[("quality_tab", json!("rec")), ("rec_rc", json!("cbr")), ("rec_kbps", json!(12000))]);
    let (_, _, min, hour, _) = s.hero();
    assert!(min.starts_with("≈ ") && hour.starts_with("≈ "), "{min} / {hour}");
}

#[test]
fn smart_bitrate_says_up_to() {
    let s = store(&[("smart_bitrate", json!(true)), ("quality_tab", json!("clips"))]);
    let (_, _, min, clip, _) = s.hero();
    // Linux records at a steady rate whatever the switch says (smart_on)
    let want = if cfg!(target_os = "linux") { "≈ " } else { "up to ≈ {}".trim_end_matches("{}") };
    assert!(min.starts_with(want) && clip.starts_with(want), "{min} / {clip}");
}
