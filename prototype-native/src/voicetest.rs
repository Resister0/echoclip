//! The test under Settings > Hotkeys > Voice: gets the speech model if it isn't there, then listens for up to 20 seconds, says
//! what Echo heard and which phrase that is, and moves the bars with the mic. It never saves a clip.
use crate::settings::Store;
use crate::setup::Refresh;
use echo_core::voicecmd;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

const V_PREP: &str = "Preparing speech recognition (the first time it downloads ~45 MB)…";
const V_LISTEN: &str = "Listening… say one of your phrases.";
const LISTENS: Duration = Duration::from_secs(20);

/// which test runs, 0 = none. "Stop" sets it back to 0 and the worker sees that its number is gone.
static RUN: AtomicU32 = AtomicU32::new(0);
static NEXT: AtomicU32 = AtomicU32::new(1);

pub fn running() -> bool {
    RUN.load(Ordering::SeqCst) != 0
}

/// "Start test" / "Stop". Works with the mic muted or off in clips too: Echo Clip It listens to the raw mic with its own capture.
/// The bars are lib_set.rs `voice_bars`.
pub fn start(store: &Rc<RefCell<Store>>, r: &Refresh) {
    if running() {
        RUN.store(0, Ordering::SeqCst);
        voicecmd::test_session(false);
        store.borrow_mut().voice_test.clear();
        r();
        return;
    }
    let me = NEXT.fetch_add(1, Ordering::SeqCst).max(1);
    RUN.store(me, Ordering::SeqCst);
    store.borrow_mut().voice_test = V_PREP.into();
    r();
    let mic = store.borrow().s("mic_device");
    std::thread::spawn(move || {
        let res = listen(me, &mic);
        let _ = slint::invoke_from_event_loop(move || {
            if mine(me) {
                voicecmd::test_session(false);
                RUN.store(0, Ordering::SeqCst);
                say(res.unwrap_or_else(|e| format!("× Couldn't test Echo Clip It: {}", e.chars().take(140).collect::<String>())));
            }
        });
    });
}

fn mine(me: u32) -> bool {
    RUN.load(Ordering::SeqCst) == me
}

/// The worker: whisper + the model for Echo's language (downloaded the first time), then one try after the other until a phrase was
/// said or the time is up. Its answer is the last line the row shows. `mic` = the one picked in Settings ("" = system default).
fn listen(me: u32, mic: &str) -> Result<String, String> {
    let lang = crate::i18n::current();
    voicecmd::set_lang(&lang);
    if !echo_core::recorder::voice_ready(&lang) {
        echo_core::recorder::voice_prepare(&lang)?;
    }
    if !mine(me) {
        return Ok(String::new());
    }
    voicecmd::test_session(true);
    show(me, V_LISTEN.into());
    let t0 = Instant::now();
    let mut last = String::new();
    while mine(me) && t0.elapsed() < LISTENS {
        let left = (LISTENS - t0.elapsed()).as_secs().max(2) as u32;
        if !voicecmd::test_start(left, mic) {
            return Err("speech recognition isn't ready".into());
        }
        let text = one_try(me)?;
        if text.trim().is_empty() {
            continue;
        }
        let (ok, line) = ask_ui(me, text);
        if ok {
            return Ok(line);
        }
        show(me, line.clone());
        last = line;
    }
    Ok(if last.is_empty() { "× Heard nothing. Check that the mic isn't muted or too quiet.".into() } else { last })
}

/// waits for what one try heard; "" = nothing, or "Stop" was pressed
fn one_try(me: u32) -> Result<String, String> {
    let t0 = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(60));
        if !mine(me) {
            return Ok(String::new());
        }
        if let Some(res) = voicecmd::test_take() {
            return res;
        }
        if t0.elapsed() > LISTENS + Duration::from_secs(15) {
            voicecmd::test_cancel();
            return Err("speech recognition took too long".into());
        }
    }
}

/// the phrases live with the settings on the UI thread: was it one, and the line for the row
fn ask_ui(me: u32, text: String) -> (bool, String) {
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = slint::invoke_from_event_loop(move || {
        let Some(store) = crate::setup::store() else { return };
        if mine(me) {
            let _ = tx.send(answer(&text, &crate::i18n::current(), &store.borrow()));
        }
    });
    rx.recv_timeout(Duration::from_secs(5)).unwrap_or_default()
}

/// from the worker: a line in the row
fn show(me: u32, line: String) {
    let _ = slint::invoke_from_event_loop(move || {
        if mine(me) {
            say(line);
        }
    });
}

fn say(line: String) {
    let Some(store) = crate::setup::store() else { return };
    store.borrow_mut().voice_test = line;
    crate::setup::redraw();
}

/// (it was one of the phrases, what the row says)
pub(crate) fn answer(text: &str, lang: &str, s: &Store) -> (bool, String) {
    let heard = text.trim();
    match voicecmd::said(heard, lang, &s.phrases()) {
        Some(p) => (true, format!("✓ Heard \"{heard}\". Saves the last {}.", crate::library::fmt_len(s.phrase_secs(p)))),
        None => (false, format!("× Heard \"{heard}\", which isn't one of your phrases. Try again.")),
    }
}
