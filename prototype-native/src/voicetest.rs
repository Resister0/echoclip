//! The "Test voice" button (Settings > Capture Hotkeys > Voice): gets the speech model if it isn't there, listens for
//! 5 seconds and says what Echo heard. It never saves a clip.
use crate::settings::Store;
use crate::setup::Refresh;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

const V_PREP: &str = "Preparing speech recognition (the first time it downloads ~45 MB)…";
const V_LISTEN: &str = "Listening… say \"Echo clip it\" or \"Echo clip that\"";

/// the "Test voice" button: prepares the model if needed, listens 5 s and shows what Echo heard - saves no clip.
/// Works with the mic muted or off in clips too: Echo Clip It listens to the raw mic with its own capture.
pub fn start(store: &Rc<RefCell<Store>>, r: &Refresh) {
    let cur = store.borrow().voice_test.clone();
    if cur == V_PREP || cur == V_LISTEN {
        return; // already running (a double click)
    }
    store.borrow_mut().voice_test = V_PREP.into();
    r();
    let mic = store.borrow().s("mic_device");
    std::thread::spawn(move || {
        let res = voice_test_run(&mic);
        let _ = slint::invoke_from_event_loop(move || voice_done(res));
    });
}

/// worker: whisper + the model for the UI language (tiny.en-q8_0 for English, base-q8_0 for the other 20:
/// downloaded the first time), then up to 5 s to hear one phrase. `mic` is the microphone picked in Settings
/// ("" = system default), the same one the recorder would use.
fn voice_test_run(mic: &str) -> Result<String, String> {
    let lang = crate::i18n::current();
    echo_core::voicecmd::set_lang(&lang);
    if !echo_core::recorder::voice_ready(&lang) {
        echo_core::recorder::voice_prepare(&lang)?;
    }
    if !echo_core::voicecmd::test_start(5, mic) {
        return Err("speech recognition isn't ready".into());
    }
    let _ = slint::invoke_from_event_loop(voice_listening);
    let t0 = std::time::Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(60));
        if let Some(res) = echo_core::voicecmd::test_take() {
            return res;
        }
        if t0.elapsed() > Duration::from_secs(15) {
            echo_core::voicecmd::test_cancel();
            return Err("speech recognition took too long".into());
        }
    }
}

/// on the UI thread: the model is here, now listening
fn voice_listening() {
    let Some(store) = crate::setup::store() else { return };
    store.borrow_mut().voice_test = V_LISTEN.into();
    crate::setup::redraw();
}

/// the test's answer on the UI thread
fn voice_done(res: Result<String, String>) {
    let Some(store) = crate::setup::store() else { return };
    let lang = crate::i18n::current();
    store.borrow_mut().voice_test = answer(res, &lang);
    crate::setup::redraw();
}

/// What the row says afterwards
fn answer(res: Result<String, String>, lang: &str) -> String {
    match res {
        Ok(text) if text.trim().is_empty() => "× Heard nothing. Check that the mic isn't muted or too quiet.".to_string(),
        Ok(text) if echo_core::voicecmd::is_clip_command(&text, lang) => format!("✓ Heard \"{}\". Echo Clip It works.", text.trim()),
        Ok(text) => format!("× Heard \"{}\", which isn't the command. Try \"Echo clip it\".", text.trim()),
        Err(e) => format!("× Couldn't test Echo Clip It: {}", e.chars().take(140).collect::<String>()),
    }
}

#[cfg(test)]
mod tests {
    use super::answer;

    #[test]
    fn the_answer_says_whether_it_was_the_command() {
        assert!(answer(Ok("Echo, clip it!".into()), "en").starts_with('✓'));
        assert!(answer(Ok("hello there".into()), "en").contains("isn't the command"));
        assert!(answer(Ok("  ".into()), "en").contains("Heard nothing"));
        assert!(answer(Err("no microphone found".into()), "en").ends_with("no microphone found"));
    }
}
