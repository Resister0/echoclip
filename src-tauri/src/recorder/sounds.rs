//! Echo's own sounds (clip saved, bookmark, screenshot ...): made from a few notes, so there are no sound files to ship, and played beside
//! everything else. A sound picked as a file plays instead.

use super::*;

/// Feedback sounds, synthesised as a small WAV (no asset files needed).
#[derive(Clone, Copy)]
pub enum Sound {
    Saved,
    Failed,
    Mark,
    Shot,
    Stopped,
    /// a clip Echo saved by itself
    Auto,
}

/// one note: frequency (Hz), seconds, square-ish?
pub(super) type Note = (f32, f32, bool);

/// What each sound is made of. `ownsound.rs` finds the sounds in a clip by the same notes.
pub(super) fn notes(kind: Sound) -> &'static [Note] {
    match kind {
        // these three are two half tones lower since 23 Dec 2026: the old pitch was tiring to hear all evening
        Sound::Saved => &[(784.0, 0.07, false), (1174.7, 0.13, false)],
        Sound::Failed => &[(311.0, 0.12, true), (220.0, 0.22, true)],
        Sound::Mark => &[(1174.7, 0.11, false)],
        Sound::Shot => &[(932.3, 0.05, false), (1396.9, 0.09, false)],
        // low and short: heard many times in a game, and not the sound of your own key
        Sound::Auto => &[(523.3, 0.05, false), (392.0, 0.05, false), (784.0, 0.14, false)],
        Sound::Stopped => &[(659.3, 0.12, false), (523.3, 0.12, false), (392.0, 0.28, false)],
    }
}

pub fn sound_wav(kind: Sound, volume: f32) -> Vec<u8> {
    const RATE: u32 = 44100;
    let notes = notes(kind);
    // quiet before and after: a sound device that was asleep swallows the first moment, and closing it the last
    let gap = |secs: f32| vec![0i16; (secs * RATE as f32) as usize];
    let mut pcm: Vec<i16> = gap(0.12);
    for &(f, secs, buzzy) in notes {
        let n = (secs * RATE as f32) as usize;
        for i in 0..n {
            let t = i as f32 / RATE as f32;
            let env = (t / 0.005).min(1.0) * (1.0 - i as f32 / n as f32).powf(1.6);
            let w = (t * f * std::f32::consts::TAU).sin();
            let w = if buzzy { (w * 3.0).tanh() * 0.6 } else { w };
            pcm.push((w * env * volume.clamp(0.0, 1.0) * 0.5 * i16::MAX as f32) as i16);
        }
    }
    pcm.extend(gap(0.2));
    let data_len = (pcm.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&1u16.to_le_bytes()); // mono
    v.extend_from_slice(&RATE.to_le_bytes());
    v.extend_from_slice(&(RATE * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for s in pcm {
        v.extend_from_slice(&s.to_le_bytes());
    }
    v
}

/// Play a feedback sound on a background thread (if enabled in settings).
pub fn play_sound(kind: Sound, cfg: &Settings, force: bool) {
    let volume = if matches!(kind, Sound::Auto) { cfg.auto_volume } else { cfg.sound_volume };
    let (on, key) = match kind {
        Sound::Saved => (cfg.sound_on_save, "saved"),
        Sound::Failed => (cfg.sound_on_fail, "failed"),
        Sound::Mark => (cfg.sound_on_mark, "mark"),
        Sound::Shot => (cfg.sound_on_shot, "shot"),
        Sound::Stopped => (cfg.sound_on_stop, "stopped"),
        Sound::Auto => (cfg.auto_sound != "off", "auto"),
    };
    if !(force || on) || volume <= 0.0 {
        return;
    }
    // auto-clips can sound like a clip of your own
    let (kind, key) = if key == "auto" && cfg.auto_sound == "saved" { (Sound::Saved, "saved") } else { (kind, key) };
    let custom = cfg.sound_files.get(key).filter(|f| !f.is_empty() && Path::new(f).is_file()).cloned();
    let wav = sound_wav(kind, volume);
    std::thread::spawn(move || {
        #[cfg(windows)]
        match custom {
            Some(f) => crate::winutil::play_file(&f),
            None => {
                super::ownsound::played(kind);
                crate::winutil::play_wav(&wav)
            }
        }
        #[cfg(not(windows))]
        {
            let f = match custom {
                Some(f) => PathBuf::from(f),
                None => {
                    let f = std::env::temp_dir().join(format!("echo_sound_{}_{}.wav", std::process::id(), wav.len()));
                    if fs::write(&f, &wav).is_err() { return; }
                    super::ownsound::played(kind);
                    f
                }
            };
            let ok = sys_cmd("pw-play").arg(&f).stderr(Stdio::null()).status().map_or(false, |s| s.success());
            if !ok { let _ = sys_cmd("paplay").arg(&f).stderr(Stdio::null()).status(); }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_a_short_whole_wav_and_as_long_as_its_notes() {
        for kind in [Sound::Saved, Sound::Failed, Sound::Mark, Sound::Shot, Sound::Stopped, Sound::Auto] {
            let wav = sound_wav(kind, 1.0);
            let four = |at: usize| u32::from_le_bytes(wav[at..at + 4].try_into().unwrap()) as usize;
            assert_eq!((&wav[..4], &wav[8..12], &wav[36..40]), (&b"RIFF"[..], &b"WAVE"[..], &b"data"[..]));
            assert_eq!((four(4) + 8, four(40) + 44), (wav.len(), wav.len()), "the lengths in its head");
            let (rate, notes) = (four(24), notes(kind).iter().map(|n| n.1).sum::<f32>());
            let long = four(40) as f32 / four(28) as f32;
            assert!(rate >= 22050 && notes > 0.0 && long + 0.01 >= notes && long < 1.5, "{long} s, notes {notes} s");
            let top = |w: &[u8]| w[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs()).max().unwrap();
            assert!(top(&wav) > 1000 && top(&wav) < 32767, "heard, and not clipped");
            assert!(top(&sound_wav(kind, 0.0)) == 0, "silent at volume 0");
        }
    }
}
