//! What people can say for a clip (Settings > Hotkeys > Voice, 30 Dec 2026): their own phrases, each with its length and a switch.
//! Untouched it's the phrase of Echo's language, "Echo clip it" and "Echo clip that", with the length of the first clip key.
//! `said` finds the phrase in what whisper heard. Phrases are somebody's own words: they never go into the log.

use super::matcher::{edit_close, plain_word, tokens};
use super::{clip_command, is_clip_command};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoicePhrase {
    pub say: String,
    /// how much it saves; 0 = as much as the first clip key
    pub seconds: u32,
    pub on: bool,
}

impl Default for VoicePhrase {
    fn default() -> Self {
        VoicePhrase { say: String::new(), seconds: 0, on: true }
    }
}

pub const MOST: usize = 10;
pub const LONGEST: usize = 40;

/// The phrase each language had before phrases could be changed; the packs show the same words
pub fn own_phrase(lang: &str) -> Option<&'static str> {
    Some(match lang {
        "ar" => "إيكو، احفظ المقطع",
        "cs" => "Echo, ulož klip",
        "da" => "Echo, klip det her",
        "de" => "Echo, clipp das",
        "es" => "Echo, clipea eso",
        "fo" => "Echo, goym klippið",
        "fr" => "Echo, enregistre le clip",
        "hu" => "Echo, vágd ki ezt",
        "it" => "Echo, salva il clip",
        "ja" => "エコー、クリップして",
        "lt" => "Echo, išsaugok klipą",
        "lv" => "Echo, uzņem klipu",
        "nl" => "Echo, sla de clip op",
        "no" => "Echo, lagre klippet",
        "pl" => "Echo, zapisz klip",
        "pt" => "Echo, salva o clipe",
        "ro" => "Echo, salvează clipul",
        "ru" => "Эхо, сохрани клип",
        "sv" => "Echo, spara klippet",
        "tr" => "Echo, klip kaydet",
        "uk" => "Ехо, запиши це",
        "vi" => "Echo, lưu clip này",
        _ => return None,
    })
}

/// The list as it comes. The English ones work in every language.
pub fn defaults(lang: &str) -> Vec<VoicePhrase> {
    own_phrase(lang).into_iter().chain(["Echo clip it", "Echo clip that"]).map(|s| VoicePhrase { say: s.into(), ..Default::default() }).collect()
}

/// a list nobody changed is stored empty, so it follows Echo's language
pub fn list(stored: &[VoicePhrase], lang: &str) -> Vec<VoicePhrase> {
    if stored.is_empty() { defaults(lang) } else { stored.to_vec() }
}

fn words(text: &str) -> Vec<String> {
    tokens(text).iter().map(|w| plain_word(w)).filter(|w| !w.is_empty()).collect()
}

/// all letters in a row: whisper glues words together ("echoclipit") or cuts them apart
fn letters(text: &str) -> String {
    words(text).concat()
}

/// how many letters may be heard wrong
fn slack(n: usize) -> usize {
    match n {
        0..=7 => 0,
        8..=11 => 1,
        _ => 2,
    }
}

fn distance(a: &str, b: &str, most: usize) -> Option<usize> {
    (0..=most).find(|d| edit_close(a, b, *d))
}

/// how far off `phrase` is in what was said, at the place where it fits best. Only whole words that stand next to each other.
fn nearest(heard: &[String], phrase: &str, most: usize) -> Option<usize> {
    let n = phrase.chars().count();
    let mut best = None;
    for i in 0..heard.len() {
        let mut run = String::new();
        for w in &heard[i..] {
            run.push_str(w);
            if run.chars().count() > n + most {
                break;
            }
            if let Some(d) = distance(&run, phrase, most) {
                best = Some(best.map_or(d, |b: usize| b.min(d)));
            }
        }
    }
    best
}

/// one of Echo's own phrases: those are found by the matcher that knows how whisper misspells them in each language
fn echos_own(say: &str, lang: &str) -> bool {
    let me = letters(say);
    own_phrase(lang).is_some_and(|p| letters(p) == me) || clip_command(say, lang).is_some_and(|c| letters(&c) == me)
}

/// "klip dat" is "clip that" the way whisper writes it in other languages. Compared letter by letter it was as close to "clip it",
/// and the first of the two was taken, with its length.
fn as_said(what: String) -> String {
    for (heard, meant) in [("dat", "that"), ("tat", "that"), ("tad", "that"), ("det", "that"), ("to", "that"), ("tis", "this"), ("id", "it")] {
        if let Some(r) = what.strip_suffix(heard).filter(|r| r.ends_with("clip")) {
            return format!("{r}{meant}");
        }
    }
    what
}

/// The phrase that was said, None = none of them. A switched-off phrase counts too while looking: when it's the nearest one, nothing
/// is saved, also if another one sounds a little like it.
pub fn said<'a>(text: &str, lang: &str, list: &'a [VoicePhrase]) -> Option<&'a VoicePhrase> {
    let heard = words(text);
    let hit = list
        .iter()
        .filter_map(|p| {
            let me = letters(&p.say);
            let n = me.chars().count();
            let most = if echos_own(&p.say, lang) { 0 } else { slack(n) };
            if n == 0 { None } else { nearest(&heard, &me, most).map(|d| (d, usize::MAX - n, p)) }
        })
        .min_by_key(|(d, n, _)| (*d, *n));
    if let Some((_, _, p)) = hit {
        return Some(p).filter(|p| p.on);
    }
    if !is_clip_command(text, lang) {
        return None;
    }
    let what = as_said(letters(&clip_command(text, lang)?));
    let far = |p: &&VoicePhrase| distance(&what, &letters(&p.say), 40).unwrap_or(usize::MAX);
    list.iter().filter(|p| echos_own(&p.say, lang)).min_by_key(far).filter(|p| p.on)
}

/// Why something can't be a phrase
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum No {
    TooLong,
    /// one word, or next to nothing: Echo would save clips while people just talk
    TooShort,
    ThereAlready,
}

/// What was typed as a phrase, tidied up, or why it can't be one. `others` = the rest of the list.
pub fn check(typed: &str, others: &[VoicePhrase]) -> Result<String, No> {
    let say = typed.split_whitespace().collect::<Vec<_>>().join(" ");
    let (w, me) = (words(&say), letters(&say));
    let n = me.chars().count();
    // Japanese, Chinese, Korean and Thai write without spaces or with very short words
    let dense = me.chars().any(|c| matches!(c, '\u{0e00}'..='\u{0e7f}' | '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}'));
    if say.chars().count() > LONGEST {
        return Err(No::TooLong);
    }
    if if dense { n < 4 } else { w.len() < 2 || n < 6 } {
        return Err(No::TooShort);
    }
    if others.iter().any(|o| letters(&o.say) == me) {
        return Err(No::ThereAlready);
    }
    Ok(say)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(say: &str, seconds: u32, on: bool) -> VoicePhrase {
        VoicePhrase { say: say.into(), seconds, on }
    }

    #[test]
    fn the_list_as_it_comes_hears_what_it_always_heard() {
        for lang in ["en", "ar", "cs", "da", "de", "es", "fo", "fr", "hu", "it", "ja", "lt", "lv", "nl", "no", "pl", "pt", "ro", "ru", "sv", "tr", "uk", "vi"] {
            let l = defaults(lang);
            for d in &l {
                assert!(is_clip_command(&d.say, lang), "{lang}: {}", d.say);
                assert_eq!(said(&d.say, lang, &l), Some(d), "{lang}");
            }
            for s in ["Okay Echo, clip it.", "echo go clip that", "echoclipit", "Eko, klip dat."] {
                assert!(said(s, lang, &l).is_some_and(|p| p.seconds == 0), "{lang}: {s}");
            }
            for s in ["echo clip them", "clip it", "echo clipped it", "nice one", ""] {
                assert_eq!(said(s, lang, &l), None, "{lang}: {s}");
            }
        }
        // a language's own phrase as whisper spells it
        assert_eq!(said("Ego, optage i klipp.", "da", &defaults("da")).map(|p| p.on), Some(true));
        assert!(said("¡Eco! ¡Glepea eso!", "es", &defaults("es")).is_some());
    }

    #[test]
    fn each_phrase_has_its_own_length() {
        let l = [p("Echo clip it", 30, true), p("Echo clip that", 120, true), p("save the last round", 300, true)];
        assert_eq!(said("Echo, clip it!", "en", &l).unwrap().seconds, 30);
        for s in ["eko klip dat", "echo clip to", "Eko, klip det.", "echoclipdat"] {
            assert_eq!(said(s, "en", &l).unwrap().seconds, 120, "{s}");
        }
        assert_eq!(said("eko klip id", "en", &l).unwrap().seconds, 30);
        assert_eq!(said("oh wow, save the last round please", "en", &l).unwrap().seconds, 300);
        // two letters heard wrong
        assert_eq!(said("Safe the lost round.", "en", &l).unwrap().seconds, 300);
        // the longer one of two that fit
        let l = [p("Echo clip it", 30, true), p("Echo clip it now", 60, true)];
        assert_eq!(said("echo clip it now", "en", &l).unwrap().seconds, 60);
        assert_eq!(said("echo clip it", "en", &l).unwrap().seconds, 30);
    }

    #[test]
    fn a_phrase_that_is_off_saves_nothing_and_no_other_one_steps_in() {
        let l = [p("Echo clip it", 30, false), p("Echo clip that", 120, true)];
        assert_eq!(said("Echo, clip it!", "en", &l), None);
        assert_eq!(said("eko, klip it", "en", &l), None);
        assert!(said("Echo, clip that!", "en", &l).is_some());
    }

    #[test]
    fn talking_saves_nothing() {
        let l = [p("save that", 30, true), p("Echo clip it", 0, true), p("clip that now", 60, true)];
        for s in ["can you save the hostage", "that was a save", "I saw that", "what a clip that was", "now clip my wings", "save it for that round"] {
            assert_eq!(said(s, "en", &l), None, "{s}");
        }
        // without Echo's own phrases in the list they don't count
        assert_eq!(said("echo clip it", "en", &l[2..]), None);
    }

    #[test]
    fn what_can_be_a_phrase() {
        let l = [p("Echo clip it", 0, true)];
        assert_eq!(check("  save   that  ", &l).as_deref(), Ok("save that"));
        assert_eq!(check("エコー保存", &l).as_deref(), Ok("エコー保存"));
        for s in ["", "clip", "a b", "go it", "clipping"] {
            assert_eq!(check(s, &l), Err(No::TooShort), "{s}");
        }
        assert_eq!(check(&"word ".repeat(12), &l), Err(No::TooLong));
        assert_eq!(check("echo, CLIP it!", &l), Err(No::ThereAlready));
    }

    #[test]
    fn a_settings_file_without_all_fields_still_opens() {
        let v: Vec<VoicePhrase> = serde_json::from_str(r#"[{"say":"save that"}]"#).unwrap();
        assert_eq!(v, [p("save that", 0, true)]);
        assert_eq!(list(&[], "en").len(), 2);
        assert_eq!(list(&v, "en"), v);
    }
}
