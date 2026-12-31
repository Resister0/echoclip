use super::*;

fn store() -> Store {
    let file = std::env::temp_dir().join(format!("echo-voice-test-{}-{:?}.json", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_file(&file);
    let Value::Object(v) = defaults() else { panic!() };
    Store { file, v, found: false, listening: String::new(), sec: "hotkeys".into(), query: String::new(), games: vec![], usage: vec![], total: 0, monitors: vec![], mics: vec![], mic_test: String::new(), voice_test: String::new(), mic_default: String::new(), outs: Default::default() }
}

fn rows(s: &Store) -> Vec<R> {
    s.voice_rows().into_iter().filter(|r| r.kind == "voice").collect()
}

#[test]
fn echo_clip_it_is_off_and_starts_with_two_phrases_and_the_first_keys_length() {
    let mut s = store();
    assert!(!s.voice_rows()[0].on);
    let r = rows(&s);
    assert_eq!(r.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), ["Echo clip it", "Echo clip that", ""]);
    let first = s.hotkeys()[0]["seconds"].as_u64().unwrap();
    assert_eq!((r[0].value.as_str(), r[0].vtext.clone()), ("0", crate::library::fmt_len(first)));
    s.voice_test = "× Heard nothing".into();
    assert_eq!(s.voice_rows().last().unwrap().sub, "× Heard nothing");
}

#[test]
fn a_length_and_a_switch_belong_to_one_phrase() {
    let mut s = store();
    s.set("voice_secs:1", "120");
    s.set("voice_on:0", "false");
    let p = s.phrases();
    assert_eq!((p[0].on, p[0].seconds, p[1].on, p[1].seconds), (false, 0, true, 120));
    assert_eq!(rows(&s)[1].value, "120");
    // a length of one's own stands in the list
    s.set("voice_secs:1", "95");
    assert!(rows(&s)[1].opts.iter().any(|o| o.0 == "95"));
}

#[test]
fn adding_changing_and_removing() {
    let mut s = store();
    assert!(s.name_phrase(usize::MAX, "clip").is_err(), "one word");
    assert!(s.name_phrase(usize::MAX, "echo CLIP it").is_err(), "it's there already");
    s.name_phrase(usize::MAX, "save the round").unwrap();
    s.name_phrase(0, "Echo take that").unwrap();
    s.name_phrase(0, "Echo take that").unwrap(); // saved without a change
    assert_eq!(s.phrases().iter().map(|p| p.say.as_str()).collect::<Vec<_>>(), ["Echo take that", "Echo clip that", "save the round"]);
    s.drop_phrase(0).unwrap();
    s.drop_phrase(0).unwrap();
    assert!(s.drop_phrase(0).is_err(), "one stays");
    for w in ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine"] {
        s.name_phrase(usize::MAX, &format!("save round {w}")).unwrap();
    }
    assert_eq!(rows(&s).len(), MOST, "full: no button for another one");
}

#[test]
fn a_phrase_longer_than_the_keys_says_that_echo_keeps_more() {
    let mut s = store();
    let keys = s.longest();
    s.set("voice_secs:0", "1200");
    assert_eq!(s.longest(), keys, "it doesn't listen yet");
    assert_eq!(rows(&s)[0].sub, "");
    s.set("voice_clip", "true");
    assert_eq!(s.longest(), 1200);
    assert!(rows(&s)[0].sub.contains("keeps ready"));
}

#[test]
fn the_test_says_which_length_it_would_save() {
    let mut s = store();
    s.set("voice_secs:1", "120");
    let (ok, line) = crate::voicetest::answer("Echo, clip that!", "en", &s);
    assert!(ok && line.starts_with('✓') && line.contains(&crate::library::fmt_len(120)), "{line}");
    let (ok, line) = crate::voicetest::answer("hello there", "en", &s);
    assert!(!ok && line.contains("isn't one of your phrases"));
}
