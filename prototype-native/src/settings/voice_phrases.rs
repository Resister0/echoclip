//! Settings > Hotkeys > Voice: the switch, the phrases with their lengths, and the test's row (voicetest.rs). Which phrase was said is
//! decided in echo-core's voicecmd/phrases.rs; a list nobody changed isn't stored, so it follows Echo's language.
use super::*;
use echo_core::voicecmd::{check, list, No, VoicePhrase, MOST};

impl Store {
    pub fn phrases(&self) -> Vec<VoicePhrase> {
        let own: Vec<VoicePhrase> = self.v.get("voice_phrases").and_then(|x| serde_json::from_value(x.clone()).ok()).unwrap_or_default();
        list(&own, &crate::i18n::current())
    }

    fn save_phrases(&mut self, l: &[VoicePhrase]) -> Result<(), String> {
        self.write(&[("voice_phrases", json!(l))])
    }

    /// how many seconds a phrase saves
    pub fn phrase_secs(&self, p: &VoicePhrase) -> u64 {
        if p.seconds > 0 { p.seconds as u64 } else { self.hotkeys().first().and_then(|h| h["seconds"].as_u64()).unwrap_or(30) }
    }

    /// the longest a clip key or a phrase saves: that much stays in the replay buffer (echo-core Settings::buffer_seconds)
    pub(super) fn longest(&self) -> u64 {
        let keys = self.hotkeys().iter().filter_map(|h| h["seconds"].as_u64()).max().unwrap_or(30);
        let said = self.phrases().iter().filter(|p| self.b("voice_clip") && p.on).map(|p| p.seconds as u64).max().unwrap_or(0);
        keys.max(said).clamp(10, 1800)
    }

    pub(super) fn voice_rows(&self) -> Vec<R> {
        let keys = self.hotkeys().iter().filter_map(|h| h["seconds"].as_u64()).max().unwrap_or(30);
        let (longest, all) = (self.longest(), self.phrases());
        let mut rows = vec![
            self.sw("voice_clip", "Echo Clip It", "Say a phrase to save a clip, also in VR. Works even if your voice isn't in your clips. The first time, Echo downloads a small speech model (~45 MB)."),
            R { kind: "info", label: "Phrases".into(), sub: "Say one of these to save a clip. Start with \"Echo\", so it doesn't happen while you just talk.".into(), ..Default::default() },
        ];
        for (i, p) in all.iter().enumerate() {
            let secs = p.seconds as u64;
            let mut lens = LENGTHS.to_vec();
            if secs > 0 && !lens.contains(&secs) {
                lens.push(secs);
                lens.sort();
            }
            let opts: Vec<_> = [opt("0", "Same as the first key")].into_iter().chain(lens.iter().map(|s| opt(&s.to_string(), &crate::library::fmt_len(*s)))).chain([opt("custom", "Custom…")]).collect();
            rows.push(R {
                kind: "voice",
                key: format!("voice_on:{i}"),
                key2: format!("voice_secs:{i}"),
                label: p.say.clone(),
                sub: if self.b("voice_clip") && p.on && secs == longest && secs > keys { "That's also how much Echo keeps ready.".into() } else { String::new() },
                on: p.on,
                value: secs.to_string(),
                vtext: crate::library::fmt_len(self.phrase_secs(p)),
                opts,
                act: format!("voice_edit:{i}"),
                ..Default::default()
            });
        }
        if all.len() < MOST {
            rows.push(R { kind: "voice", act: "voice_add".into(), ..Default::default() });
        }
        let on = crate::voicetest::running();
        let mut test = self.button("Test", "Say a phrase to check that Echo hears you. No clip is saved.", if on { "Stop" } else { "Start test" }, "voicetest");
        (test.key, test.value) = ("voice_meter".into(), self.mic_name());
        if !self.voice_test.is_empty() {
            test.sub = self.voice_test.clone();
        }
        rows.push(test);
        rows
    }

    /// a phrase's switch ("voice_on:N") or its length ("voice_secs:N")
    pub(super) fn set_phrase(&mut self, key: &str, val: &str) -> Option<Result<(), String>> {
        let (what, i) = key.split_once(':')?;
        let mut l = self.phrases();
        let p = l.get_mut(i.parse::<usize>().ok()?)?;
        if what == "voice_on" { p.on = val == "true" } else { p.seconds = val.parse::<u32>().ok()?.min(1800) }
        Some(self.save_phrases(&l))
    }

    /// The pencil and "+ Add phrase". `i` past the end = a new one.
    pub fn name_phrase(&mut self, i: usize, typed: &str) -> Result<(), String> {
        let mut l = self.phrases();
        let others: Vec<VoicePhrase> = l.iter().enumerate().filter(|(n, _)| *n != i).map(|(_, p)| p.clone()).collect();
        let say = check(typed, &others).map_err(|no| match no {
            No::TooLong => "That phrase is too long. 40 letters at most.",
            No::TooShort => "Use at least two words, or Echo saves clips while you just talk.",
            No::ThereAlready => "You already have that phrase",
        })?;
        match l.get_mut(i) {
            Some(p) => p.say = say,
            None => l.push(VoicePhrase { say, ..Default::default() }),
        }
        self.save_phrases(&l)
    }

    pub fn drop_phrase(&mut self, i: usize) -> Result<(), String> {
        let mut l = self.phrases();
        if l.len() <= 1 {
            return Err("Keep at least one phrase, or turn Echo Clip It off".into());
        }
        if i < l.len() {
            l.remove(i);
        }
        self.save_phrases(&l)
    }

    /// The microphone's name, for the line under the test's bars
    fn mic_name(&self) -> String {
        let cur = self.s("mic_device");
        match self.mics.iter().find(|m| m.0 == cur) {
            Some(m) => m.1.clone(),
            None if cur.is_empty() => self.mic_default.clone(),
            None => echo_core::recorder::mic_label(&cur),
        }
    }
}

#[cfg(test)]
#[path = "voice_phrases_tests.rs"]
mod tests;
