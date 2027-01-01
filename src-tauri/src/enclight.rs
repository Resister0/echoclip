//! NVIDIA's encoder at a lighter setting. Echo never told it how much work to put into a picture, and an RTX 3070 was about 60 % busy with
//! 1440p at 60 FPS on a calm desktop (Task Manager, 28 Dec 2026). NVIDIA's own speeds for that size: 12 to 17 % at its fast settings, 39 to
//! 46 % at the slow ones. Windows has one number for it, 0 (fastest) to 100 (best): up to 33 is "low", 34 to 66 "medium", more is "high".
//!
//! A lighter setting gives a bit less picture for the same bitrate, and nobody writes down what NVIDIA makes of the number. Tried in the betas
//! of 2.0.70 first: that RTX 3070 went from 59 to about 40 %, and clips from an RTX 5060 looked as good as before. Older cards were not looked
//! at. H.264 only: that is what was measured. Switch `off:encoder_light`.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub static OFF: AtomicBool = AtomicBool::new(false);
/// it didn't record with the lighter setting: not again in this run (the switch above is set anew with every update check)
static REFUSED: AtomicBool = AtomicBool::new(false);
/// the newest encoder of this start got the lighter setting
static ASKED: AtomicBool = AtomicBool::new(false);

/// the top of "low"
const LIGHT: u32 = 33;
/// the middle, for going back when the encoder didn't say what it had
#[cfg_attr(not(windows), allow(dead_code))]
const MIDDLE: u32 = 50;

/// a start of the recorder begins: what an encoder before it got doesn't count
pub fn begin() {
    ASKED.store(false, Relaxed);
}

/// Did the encoder that gives no picture get the lighter setting? Then it says nothing about the graphics card yet.
pub fn asked() -> bool {
    ASKED.load(Relaxed)
}

/// The zero-copy way ended without a picture. true = it had the lighter setting: the same way once more without it, before a slower one.
pub fn again() -> bool {
    let was = ASKED.swap(false, Relaxed);
    if was {
        REFUSED.store(true, Relaxed);
    }
    was
}

#[cfg_attr(not(windows), allow(dead_code))]
fn meant(nvidia: bool, codec: &str) -> bool {
    nvidia && !matches!(codec, "hevc" | "av1")
}

/// why it isn't asked although it's `meant`
#[cfg_attr(not(windows), allow(dead_code))]
fn not_now() -> Option<&'static str> {
    match () {
        _ if OFF.load(Relaxed) => Some("switched off"), // English for everybody
        _ if REFUSED.load(Relaxed) => Some("it didn't record with less"), // English for everybody
        _ => None,
    }
}

/// what to ask for when it has `now`: one that is on "low" already gets the fastest, one that is there stays
fn pick(now: Option<u32>) -> Option<u32> {
    match now {
        Some(0) => None,
        Some(v) if v <= LIGHT => Some(0),
        _ => Some(LIGHT),
    }
}

fn num(v: Option<u32>) -> String {
    v.map_or("unknown".to_string(), |v| v.to_string()) // English for everybody
}

/// Asks for the lighter setting. Returns the line for the log and what was asked for, None = nothing changed.
#[cfg_attr(not(windows), allow(dead_code))]
fn ask(now: Option<u32>, put: impl Fn(u32) -> bool) -> (String, Option<u32>) {
    match pick(now) {
        None => ("gpu: encoder effort is 0 of 100 already".into(), None), // English for everybody
        Some(to) if put(to) => (format!("gpu: encoder effort {} -> {to} of 100", num(now)), Some(to)), // English for everybody
        Some(to) => (format!("gpu: encoder effort stays {}, it doesn't take {to}", num(now)), None), // English for everybody
    }
}

/// Its formats are set: does it still have what was asked for? Setting the format takes the bitrate away on some drivers, so this may go too.
/// Asked once more then. The line says what it really starts with.
#[cfg_attr(not(windows), allow(dead_code))]
fn keep(to: u32, get: impl Fn() -> Option<u32>, put: impl Fn(u32) -> bool) -> String {
    let had = get();
    if had == Some(to) {
        return format!("gpu: encoder effort is {to} of 100 at the start"); // English for everybody
    }
    let took = put(to);
    format!("gpu: encoder effort was {} after its format, asked for {to} again ({}): {} at the start", num(had), if took { "taken" } else { "refused" }, num(get())) // English for everybody
}

#[cfg(windows)]
pub use win::*;

#[cfg(windows)]
mod win {
    use super::*;
    use windows::core::VARIANT;
    use windows::Win32::Media::MediaFoundation::{ICodecAPI, CODECAPI_AVEncCommonQualityVsSpeed};

    fn get(api: &ICodecAPI) -> Option<u32> {
        // SAFETY: a read from the encoder's own ICodecAPI, which the caller holds.
        unsafe { api.GetValue(&CODECAPI_AVEncCommonQualityVsSpeed) }.ok().and_then(|v| u32::try_from(&v).ok())
    }

    fn put(api: &ICodecAPI, v: u32) -> bool {
        // SAFETY: SetValue on the encoder's own ICodecAPI, which the caller holds.
        unsafe { api.SetValue(&CODECAPI_AVEncCommonQualityVsSpeed, &VARIANT::from(v)) }.is_ok()
    }

    /// Before the encoder gets its formats. Some((what it had, what it was asked for)), None = nothing changed.
    pub fn set(api: Option<&ICodecAPI>, nvidia: bool, codec: &str, log: fn(&str)) -> Option<(u32, u32)> {
        begin();
        let api = api.filter(|_| meant(nvidia, codec))?;
        let now = get(api);
        if let Some(why) = not_now() {
            log(&format!("gpu: encoder effort left at {} ({why})", num(now))); // English for everybody
            return None;
        }
        let (line, to) = ask(now, |v| put(api, v));
        log(&line);
        ASKED.store(to.is_some(), Relaxed);
        Some((now.unwrap_or(MIDDLE), to?))
    }

    /// The encoder refused its format after `set`: back to what it had. true = worth another try, `it_was` says when that one went well.
    pub fn back(api: Option<&ICodecAPI>, had: Option<(u32, u32)>) -> bool {
        let (Some(api), Some((before, _))) = (api, had) else { return false };
        begin();
        put(api, before)
    }

    /// Without the lighter setting it took the format. (Before that nobody knows: it may have refused for another reason.)
    pub fn it_was(log: fn(&str)) {
        REFUSED.store(true, Relaxed);
        log("gpu: it refused its format with less encoder effort - it has its own again"); // English for everybody
    }

    /// Its formats are set and it's about to start
    pub fn ready(api: Option<&ICodecAPI>, had: Option<(u32, u32)>, log: fn(&str)) {
        if let (Some(api), Some((_, to)), true) = (api, had, asked()) {
            log(&keep(to, || get(api), |v| put(api, v)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn only_nvidias_h264() {
        assert!(meant(true, "h264"));
        assert!(!meant(false, "h264"), "AMD and Intel stay as they are");
        assert!(!meant(true, "hevc") && !meant(true, "av1"));
    }

    #[test]
    fn no_picture_with_it_means_once_more_without() {
        begin();
        assert!(!asked() && !again(), "an encoder with its own effort is judged as always");
        ASKED.store(true, Relaxed);
        assert!(asked() && again());
        assert!(!again(), "one more try, not two");
        assert!(REFUSED.swap(false, Relaxed), "and not again in this run");
        ASKED.store(true, Relaxed);
        begin();
        assert!(!again(), "the encoder of an earlier start doesn't count");
    }

    #[test]
    fn asks_for_less_and_says_what_came_of_it() {
        let has = Cell::new(50);
        assert_eq!(ask(Some(50), |v| { has.set(v); true }), ("gpu: encoder effort 50 -> 33 of 100".into(), Some(33)));
        assert_eq!(has.get(), 33);
        assert_eq!(ask(None, |_| false), ("gpu: encoder effort stays unknown, it doesn't take 33".into(), None));
        // on "low" already: the fastest is left to try
        assert_eq!((pick(Some(33)), pick(Some(20)), pick(Some(34)), pick(Some(0)), pick(None)), (Some(0), Some(0), Some(33), None, Some(33)));
    }

    #[test]
    fn a_setting_that_went_away_with_the_format_is_asked_for_again() {
        let (has, asked) = (Cell::new(33), Cell::new(0));
        let put = |v| { asked.set(asked.get() + 1); has.set(v); true };
        assert_eq!(keep(33, || Some(has.get()), put), "gpu: encoder effort is 33 of 100 at the start");
        assert_eq!(asked.get(), 0);
        has.set(50);
        assert_eq!(keep(33, || Some(has.get()), put), "gpu: encoder effort was 50 after its format, asked for 33 again (taken): 33 at the start");
        // it says yes and keeps its own: the log doesn't claim 33
        assert!(keep(33, || Some(50), |_| true).ends_with(": 50 at the start"));
    }

    /// startlines.rs keeps these lines in a sent log, however long Echo has been recording
    #[test]
    fn every_line_has_the_words_a_sent_log_is_searched_for() {
        let code = include_str!("enclight.rs");
        let lines: Vec<&str> = code[..code.find("mod tests {").unwrap()].lines().filter(|l| l.contains("\"gpu: ")).collect();
        assert!(lines.len() >= 7 && lines.iter().all(|l| l.contains("encoder effort")), "{lines:#?}");
        assert!(include_str!("recorder/startlines.rs").contains("r\"encoder effort\""));
    }
}
