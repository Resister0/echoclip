//! "Echo Clip It" (GitHub #9, 18 Dec 2026): saying "Echo clip it" / "Echo clip that" while Echo runs in the
//! background saves a clip, like pressing the first clip key. Useful for VR players and when every key is taken.
//!
//! The recorder's audio thread hands over each piece of mic sound (after mute and push-to-talk, like loudness.rs).
//! A worker cuts it into 20 ms frames, resamples them to 16 kHz (the speech model's rate), and a small loudness VAD
//! (noise floor from the last 3 s, 0.32 s pre-roll, 0.4 s hang-up, 0.24-5 s utterances) sends what sounds like
//! someone talking to whisper.cpp with the model for Echo's UI language (recorder/captions.rs): tiny.en-q8_0 for
//! English (~45 MB), multilingual base-q8_0 for the other 20 languages (~82 MB), each with `-l <language>`. The
//! text never gets logged: only a short command (English "echo clip it" / "echo clip that" in every language, or
//! the language's localized phrase) fires the callback. Everything stays on this PC.
//!
//! Split across child modules: `listen` (20 ms frames, 16 kHz resample, VAD), `hear` (whisper -> command),
//! `test` (Settings > Test Echo Clip It), `mic` (own mic capture), `phrases` (the list in Settings and which one was
//! said), `matcher` and `fold` (Echo's own phrases in the 21 languages).

mod fold;
mod hear;
mod listen;
mod matcher;
mod mic;
mod phrases;
mod test;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use hear::hear_loop;
use listen::{listen_loop, push_mono, Listen};
use mic::mic_loop;

pub use matcher::{clip_command, is_clip_command};
pub use phrases::{check, list, said, No, VoicePhrase, MOST};
pub use test::{level, test_cancel, test_session, test_start, test_take};

/// on / off (Settings > Hotkeys > Echo Clip It)
static ON: AtomicBool = AtomicBool::new(false);
/// Echo's UI language for the speech model and command phrase ("" = English): one of the 20 non-English codes
static LANG: Mutex<String> = Mutex::new(String::new());
/// sample rate of the mic audio coming in (set by `feed`)
static RATE: AtomicU32 = AtomicU32::new(0);
/// listen worker state: input rate, leftover f32 samples and VAD
static LISTEN: Mutex<Option<Listen>> = Mutex::new(None);
/// mono 32-bit mic samples not looked at yet (capped at 4 s)
static INPUT: Mutex<Vec<f32>> = Mutex::new(Vec::new());
/// the phrases that save a clip (Settings > Hotkeys > Voice; empty = the ones Echo comes with)
static PHRASES: Mutex<Vec<VoicePhrase>> = Mutex::new(Vec::new());
/// the action for a matched command (saving a clip, set by rec_core::start_hotkeys); gets the phrase's seconds, 0 = the first clip key's
static CALLBACK: OnceLock<Box<dyn Fn(u32) + Send + Sync>> = OnceLock::new();
/// the newest finished utterance waiting for whisper: an older one whisper hasn't started yet is replaced, so
/// talking never piles up work
struct Pending {
    pcm: Vec<i16>,
    test: Option<u32>,
}
static PENDING: Mutex<Option<Pending>> = Mutex::new(None);
static PENDING_READY: Condvar = Condvar::new();
/// off threads sleep on this until the switch or a test turns on
static WAKE_LOCK: Mutex<()> = Mutex::new(());
static WAKE: Condvar = Condvar::new();
/// threads started once
static STARTED: AtomicBool = AtomicBool::new(false);
static PREPARING: AtomicBool = AtomicBool::new(false);
/// when a command last fired (don't save two clips from one phrase)
static LAST_FIRE: Mutex<Option<Instant>> = Mutex::new(None);

/// the clip-saving action, registered once at start
pub fn on_command(cb: Box<dyn Fn(u32) + Send + Sync>) {
    let _ = CALLBACK.set(cb);
}

/// the microphone chosen in Settings ("" = system default) that our own capture listens to
static MIC_NAME: Mutex<String> = Mutex::new(String::new());
/// Echo Clip It's own mic capture is open and feeding the VAD. It takes the raw mic, so it hears the command even
/// while the recorder's mic track is muted, on push-to-talk, at 0 volume, off in Settings, or paused (no game open).
static OWN_MIC_ON: AtomicBool = AtomicBool::new(false);

/// listening for the switch, or for a test while the switch is off
fn active() -> bool {
    ON.load(Ordering::Relaxed) || test::TESTING.load(Ordering::Relaxed) || test::SESSION.load(Ordering::Relaxed)
}

/// blocks an off worker without polling until the switch or a test turns on
fn wait_active() {
    let mut g = WAKE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    while !active() {
        g = WAKE.wait(g).unwrap_or_else(|e| e.into_inner());
    }
}

fn wake_loops() {
    let _g = WAKE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    WAKE.notify_all();
}

/// clears the listen worker, input samples and queued utterance together (call with `LISTEN` held)
fn clear_listen_state(listen: &mut Option<Listen>) {
    *listen = Some(Listen::default());
    INPUT.lock().unwrap_or_else(|e| e.into_inner()).clear();
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn reset_listen() {
    let mut listen = LISTEN.lock().unwrap_or_else(|e| e.into_inner());
    clear_listen_state(&mut listen);
}

/// the current speech/command language ("en" until set; unknown codes fall back to English)
fn lang_now() -> String {
    let g = LANG.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_empty() { "en".to_string() } else { g.clone() }
}

/// Echo's UI language changed: whisper listens in that language (English keeps tiny.en-q8_0) and the matcher takes
/// its localized phrase. Clears sound heard in the old language and fetches the new model while the switch is on.
pub fn set_lang(lang: &str) {
    let used = crate::recorder::voice_lang(lang).to_string();
    let changed = {
        let mut g = LANG.lock().unwrap_or_else(|e| e.into_inner());
        if *g == used {
            false
        } else {
            *g = used;
            true
        }
    };
    if changed {
        reset_listen();
        let cur = lang_now();
        if ON.load(Ordering::Relaxed) && !crate::recorder::voice_ready(&cur) {
            ensure_prepare();
        }
    }
}

/// Settings > Hotkeys > "Echo Clip It": start listening (and fetching the speech model the first time),
/// or go quiet. Called whenever the settings change (rec_core::register_hotkeys). `mic_name` is the microphone chosen
/// in Settings ("" = system default); the switch no longer depends on the mic being recorded in clips. `lang` is
/// Echo's UI language ("" / unknown = English): it picks the speech model and the localized command phrase.
pub fn configure(on: bool, mic_name: &str, lang: &str, phrases: &[VoicePhrase]) {
    *PHRASES.lock().unwrap_or_else(|e| e.into_inner()) = phrases.to_vec();
    *MIC_NAME.lock().unwrap_or_else(|e| e.into_inner()) = mic_name.to_string();
    ON.store(on, Ordering::Relaxed);
    if on {
        ensure_started();
    }
    set_lang(lang);
    if !on {
        reset_listen();
        return;
    }
    wake_loops();
    if !crate::recorder::voice_ready(&lang_now()) {
        ensure_prepare();
    }
}

/// The mic when our own capture can't open it: the recorder's audio thread hands over each piece of mic sound, interleaved f32 at `rate`, `ch` channels
/// (after mute / push-to-talk, so there a muted mic is silence). Ignored while Echo Clip It's own capture is live, so
/// the two streams never mix.
pub fn feed(samples: &[f32], rate: u32, ch: usize) {
    if samples.is_empty() || rate == 0 || ch == 0 || !active() || OWN_MIC_ON.load(Ordering::Relaxed) {
        return;
    }
    push_mono(samples, rate, ch);
}

fn ensure_started() {
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let listen = std::thread::Builder::new().name("echo-voice-listen".into()).spawn(listen_loop);
    let hear = std::thread::Builder::new().name("echo-voice-hear".into()).spawn(hear_loop);
    let mic = std::thread::Builder::new().name("echo-voice-mic".into()).spawn(mic_loop);
    if listen.is_err() || hear.is_err() || mic.is_err() {
        if listen.is_err() && hear.is_err() && mic.is_err() {
            STARTED.store(false, Ordering::SeqCst);
        }
        crate::recorder::log_line("voice: couldn't start the listening threads");
    }
}

fn fire(seconds: u32) {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    let mut last = LAST_FIRE.lock().unwrap_or_else(|e| e.into_inner());
    if last.is_some_and(|t| t.elapsed() < Duration::from_millis(1500)) {
        return; // one phrase, one clip
    }
    *last = Some(Instant::now());
    drop(last);
    crate::recorder::log_line("voice: heard the clip command - saving a clip");
    if let Some(cb) = CALLBACK.get() {
        cb(seconds);
    }
}

// ---------- getting the speech model the first time ----------

fn ensure_prepare() {
    if PREPARING.swap(true, Ordering::SeqCst) {
        return;
    }
    let ok = std::thread::Builder::new().name("echo-voice-prepare".into()).spawn(|| {
        prepare_loop();
        PREPARING.store(false, Ordering::SeqCst);
        // switched on again while the last attempt was ending, or another language picked meanwhile: keep trying
        if ON.load(Ordering::Relaxed) && !crate::recorder::voice_ready(&lang_now()) {
            ensure_prepare();
        }
    });
    if ok.is_err() {
        PREPARING.store(false, Ordering::SeqCst);
        crate::recorder::log_line("voice: couldn't start the model download thread");
    }
}

/// fetches the model for the current UI language (tiny.en-q8_0 for English, base-q8_0 for the other 20: ~45 or
/// ~82 MB); when the language changes while one downloads, goes on to the new one's model before logging it ready
fn prepare_loop() {
    while ON.load(Ordering::Relaxed) {
        let lang = lang_now();
        if crate::recorder::voice_ready(&lang) {
            crate::recorder::log_line(&format!("voice: speech model ready ({lang}) - Echo Clip It listens"));
            return;
        }
        match crate::recorder::voice_prepare(&lang) {
            Ok(()) => {
                let now = lang_now();
                if now == lang && crate::recorder::voice_ready(&now) {
                    crate::recorder::log_line(&format!("voice: speech model ready ({now}) - Echo Clip It listens"));
                    return;
                }
                if now == lang {
                    crate::recorder::log_line("voice: speech model download ended but the model isn't here");
                }
                // now != lang: another language was picked while it downloaded; the wait below breaks at once
            }
            Err(e) => {
                if lang_now() == lang {
                    crate::recorder::log_line(&format!("voice: speech model not here yet - {e}"));
                }
            }
        }
        for _ in 0..600 {
            if !ON.load(Ordering::Relaxed) {
                return;
            }
            if lang_now() != lang {
                break; // another language picked meanwhile: try its model right away
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

/// The switch, the test and the sound waiting are one set for the whole program: tests that change it take turns.
#[cfg(test)]
static ONE_TEST: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod state_tests {
    use super::*;

    #[test]
    fn buffers_reset_and_feed_is_gated_and_capped() {
        let _one = super::ONE_TEST.lock().unwrap_or_else(|e| e.into_inner());
        // this test owns the global voice buffers; no listener threads are started
        ON.store(false, Ordering::Relaxed);
        *LANG.lock().unwrap_or_else(|e| e.into_inner()) = String::new();
        *MIC_NAME.lock().unwrap_or_else(|e| e.into_inner()) = String::new();
        *LISTEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
        INPUT.lock().unwrap_or_else(|e| e.into_inner()).clear();
        *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = None;
        RATE.store(0, Ordering::Relaxed);
        OWN_MIC_ON.store(false, Ordering::Relaxed);

        // feed is ignored while off or while the dedicated mic stream is live
        feed(&[0.5, 0.5], 16000, 2);
        assert!(INPUT.lock().unwrap_or_else(|e| e.into_inner()).is_empty());
        ON.store(true, Ordering::Relaxed);
        OWN_MIC_ON.store(true, Ordering::Relaxed);
        feed(&[0.5, 0.5], 16000, 2);
        assert!(INPUT.lock().unwrap_or_else(|e| e.into_inner()).is_empty());
        OWN_MIC_ON.store(false, Ordering::Relaxed);
        // stereo is mixed down to mono and trimmed to the last 4 s
        feed(&[0.25, 0.75, -0.5, -0.25], 16000, 2);
        assert_eq!(RATE.load(Ordering::Relaxed), 16000);
        assert_eq!(*INPUT.lock().unwrap_or_else(|e| e.into_inner()), vec![0.5, -0.375]);
        let long: Vec<f32> = (0..5000).map(|i| i as f32).collect();
        feed(&long, 1000, 1);
        let g = INPUT.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(g.len(), 4000);
        assert_eq!((g[0], g[g.len() - 1]), (1000.0, 4999.0));
        drop(g);

        // a changed language clears the worker, input samples and queued utterance
        ON.store(false, Ordering::Relaxed);
        *LISTEN.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Listen { rate: 48000, pending: vec![0.1; 480], ..Default::default() });
        *INPUT.lock().unwrap_or_else(|e| e.into_inner()) = vec![0.2; 8];
        *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Pending { pcm: vec![1, 2], test: Some(3) });
        set_lang("es");
        assert_eq!(lang_now(), "es");
        assert!(INPUT.lock().unwrap_or_else(|e| e.into_inner()).is_empty());
        assert!(PENDING.lock().unwrap_or_else(|e| e.into_inner()).is_none());
        {
            let l = LISTEN.lock().unwrap_or_else(|e| e.into_inner());
            let s = l.as_ref().expect("fresh listen state");
            assert_eq!(s.rate, 0);
            assert!(s.pending.is_empty());
        }
        // turning the switch off clears them even when the language stays the same
        *LISTEN.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Listen { rate: 48000, pending: vec![0.1; 480], ..Default::default() });
        *INPUT.lock().unwrap_or_else(|e| e.into_inner()) = vec![0.2; 8];
        *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Pending { pcm: vec![3], test: None });
        configure(false, "USB Mic", "es", &[]);
        assert_eq!(*MIC_NAME.lock().unwrap_or_else(|e| e.into_inner()), "USB Mic");
        assert!(INPUT.lock().unwrap_or_else(|e| e.into_inner()).is_empty());
        assert!(PENDING.lock().unwrap_or_else(|e| e.into_inner()).is_none());
        {
            let l = LISTEN.lock().unwrap_or_else(|e| e.into_inner());
            let s = l.as_ref().expect("fresh listen state");
            assert_eq!(s.rate, 0);
            assert!(s.pending.is_empty());
        }
        // another language changed through configure(false) also clears
        *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Pending { pcm: vec![4], test: None });
        configure(false, "USB Mic", "fr", &[]);
        assert_eq!(lang_now(), "fr");
        assert!(PENDING.lock().unwrap_or_else(|e| e.into_inner()).is_none());

        // leave globals as they started
        ON.store(false, Ordering::Relaxed);
        *LANG.lock().unwrap_or_else(|e| e.into_inner()) = String::new();
        *MIC_NAME.lock().unwrap_or_else(|e| e.into_inner()) = String::new();
        *LISTEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
        INPUT.lock().unwrap_or_else(|e| e.into_inner()).clear();
        *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = None;
        RATE.store(0, Ordering::Relaxed);
    }
}
