//! Echo's feedback sounds (recorder.rs sound_wav / play_sound): synthesised WAVs, or your own .wav
//! from settings "sound_files". Windows: PlaySoundW; Linux: pw-play / paplay.
//! The recorder can call `play(kind, &settings_json, false)` for saved / failed / mark / shot / stopped / auto.
use serde_json::Value;

/// "saved" | "failed" | "mark" | "shot" | "stopped" | "auto"
pub const KINDS: [(&str, &str, &str); 6] = [
    ("saved", "sound_on_save", "Clip saved"),
    ("failed", "sound_on_fail", "Failed"),
    ("mark", "sound_on_mark", "Bookmark"),
    ("shot", "sound_on_shot", "Screenshot"),
    ("stopped", "sound_on_stop", "Recorder stopped"),
    ("auto", "auto_sound", "Auto-clip"),
];

fn sound_wav(kind: &str, volume: f32) -> Vec<u8> {
    use echo_core::recorder::Sound;
    let k = match kind {
        "saved" => Sound::Saved,
        "failed" => Sound::Failed,
        "mark" => Sound::Mark,
        "shot" => Sound::Shot,
        "auto" => Sound::Auto,
        _ => Sound::Stopped,
    };
    echo_core::recorder::sound_wav(k, volume)
}

/// Play `kind` if it's switched on in `cfg` (Echo's settings.json as JSON). force = Preview button.
pub fn play(kind: &str, cfg: &serde_json::Map<String, Value>, force: bool) {
    let Some((_, key, _)) = KINDS.iter().find(|k| k.0 == kind) else { return };
    let on = cfg.get(*key).and_then(|v| v.as_bool()).unwrap_or(true);
    let vol = cfg.get(if kind == "auto" { "auto_volume" } else { "sound_volume" }).and_then(|v| v.as_f64()).unwrap_or(0.6) as f32;
    if !(force || on) || vol <= 0.0 {
        return;
    }
    // auto-clips can sound like a clip of your own
    let kind = if kind == "auto" && cfg.get("auto_sound").and_then(|v| v.as_str()) == Some("saved") { "saved" } else { kind };
    let custom = cfg
        .get("sound_files")
        .and_then(|m| m.get(kind))
        .and_then(|f| f.as_str())
        .filter(|f| !f.is_empty() && std::path::Path::new(f).is_file())
        .map(|s| s.to_string());
    let wav = sound_wav(kind, vol);
    std::thread::spawn(move || play_now(custom, wav));
}

#[cfg(windows)]
fn play_now(custom: Option<String>, wav: Vec<u8>) {
    match custom {
        Some(f) => echo_core::winutil::play_file(&f),
        None => echo_core::winutil::play_wav(&wav),
    }
}

#[cfg(not(windows))]
fn play_now(custom: Option<String>, wav: Vec<u8>) {
    use std::process::{Command, Stdio};
    let f = match custom {
        Some(f) => std::path::PathBuf::from(f),
        None => {
            let f = std::env::temp_dir().join(format!("echo_sound_{}_{}.wav", std::process::id(), wav.len()));
            if std::fs::write(&f, &wav).is_err() {
                return;
            }
            f
        }
    };
    let ok = Command::new("pw-play").arg(&f).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    if !ok {
        let _ = Command::new("paplay").arg(&f).stderr(Stdio::null()).status();
    }
}
