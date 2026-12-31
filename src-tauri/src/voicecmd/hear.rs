//! Hearing: whisper's text -> the clip command (or the answer of a running test).

use super::test::test_report_from;
use super::*;

pub(super) fn hear_loop() {
    loop {
        let p = {
            let mut g = PENDING.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(p) = g.take() {
                    break p;
                }
                g = PENDING_READY.wait(g).unwrap_or_else(|e| e.into_inner());
            }
        };
        let lang = lang_now();
        if !active() || !crate::recorder::voice_ready(&lang) {
            continue;
        }
        if let Some(seconds) = heard(p.test, crate::recorder::voice_hear(&p.pcm, &lang), &lang) {
            fire(seconds);
        }
    }
}

/// What to do with whisper's answer: the seconds of the phrase that was said (0 = the first clip key's). A test's words go to the test and never save a
/// clip, also when the test is over by now.
fn heard(test: Option<u32>, res: Result<String, String>, lang: &str) -> Option<u32> {
    if let Some(gen) = test {
        if !test_report_from(gen, res.as_deref().map_err(String::as_str)) {
            if let Err(e) = &res { crate::recorder::log_line(&format!("voice: {e}")); }
        }
        return None;
    }
    match res {
        Ok(text) => {
            let now = list(&PHRASES.lock().unwrap_or_else(|e| e.into_inner()), lang);
            said(&text, lang, &now).map(|p| p.seconds)
        }
        Err(e) => {
            crate::recorder::log_line(&format!("voice: {e}"));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_command_saves_and_never_during_a_test() {
        let _one = ONE_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let set = |l: Vec<VoicePhrase>| *PHRASES.lock().unwrap_or_else(|e| e.into_inner()) = l;
        set(vec![]);
        assert_eq!(heard(None, Ok("Echo, clip it!".into()), "en"), Some(0));
        assert_eq!(heard(None, Ok("nice one".into()), "en"), None);
        assert_eq!(heard(None, Err("speech recognition failed".into()), "en"), None);
        assert_eq!(heard(Some(u32::MAX), Ok("Echo, clip it!".into()), "en"), None, "a test's words");
        // a list of one's own takes the place of Echo's
        set(vec![VoicePhrase { say: "save that one".into(), seconds: 120, on: true }]);
        assert_eq!(heard(None, Ok("Save that one!".into()), "en"), Some(120));
        assert_eq!(heard(None, Ok("Echo, clip it!".into()), "en"), None);
        set(vec![]);
    }
}
