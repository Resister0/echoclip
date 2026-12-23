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
        if heard(p.test, crate::recorder::voice_hear(&p.pcm, &lang), &lang) {
            fire();
        }
    }
}

/// What to do with whisper's answer: true = it was the clip command. A test's words go to the test and never save a
/// clip, also when the test is over by now.
fn heard(test: Option<u32>, res: Result<String, String>, lang: &str) -> bool {
    if let Some(gen) = test {
        if !test_report_from(gen, res.as_deref().map_err(String::as_str)) {
            if let Err(e) = &res { crate::recorder::log_line(&format!("voice: {e}")); }
        }
        return false;
    }
    match res {
        Ok(text) => is_clip_command(&text, lang),
        Err(e) => {
            crate::recorder::log_line(&format!("voice: {e}"));
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_command_saves_and_never_during_a_test() {
        let _one = ONE_TEST.lock().unwrap_or_else(|e| e.into_inner());
        assert!(heard(None, Ok("Echo, clip it!".into()), "en"));
        assert!(!heard(None, Ok("nice one".into()), "en"));
        assert!(!heard(None, Err("speech recognition failed".into()), "en"));
        assert!(!heard(Some(u32::MAX), Ok("Echo, clip it!".into()), "en"), "a test's words");
    }
}
