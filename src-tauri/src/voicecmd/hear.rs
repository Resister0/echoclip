//! Hearing: whisper's text -> the clip command (or the answer of a running test).

use super::matcher::clip_command;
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
        match crate::recorder::voice_hear(&p.pcm, &lang) {
            Ok(text) => {
                if let Some(gen) = p.test {
                    test_report_from(gen, Ok(&text));
                    continue; // a test's words never save a clip, even if its result is stale
                }
                if let Some(phrase) = clip_command(&text, &lang) {
                    fire(&phrase);
                }
            }
            Err(e) => {
                if let Some(gen) = p.test {
                    if !test_report_from(gen, Err(&e)) {
                        crate::recorder::log_line(&format!("voice: {e}"));
                    }
                    continue;
                }
                crate::recorder::log_line(&format!("voice: {e}"));
            }
        }
    }
}
