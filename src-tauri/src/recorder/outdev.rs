//! Sound devices to record from (10 Dec 2026, GitHub #6). Settings > Audio can take desktop sound ("Game and desktop
//! sound from") from another output device than the system default, and voice chat ("Voice chat from") from an output
//! device instead of picking the voice apps by name. Virtual mixers - Elgato Wave Link, SteelSeries Sonar, VoiceMeeter -
//! give game and chat a device each. The microphone has its own picker (mic_device). What a choice changes:
//! - desktop: Echo records that device (Windows loopback / Linux monitor), and "an app on another device" (its track is
//!   mixed in at save, OFF_AT in audio.rs) is measured against it instead of the default
//! - voice: one capture of that device is the whole Voice chat track; the voice apps aren't captured one by one. Saves
//!   mix it in when it isn't the desktop device (else the desktop track has it already)

use super::*;

/// this run's [desktop device, voice device] ("" = the default / voice apps by name), set before the sound starts
static DEVS: Mutex<[String; 2]> = Mutex::new([String::new(), String::new()]);

pub(super) fn set(desktop: &str, voice: &str) {
    *DEVS.lock().unwrap() = [desktop.to_string(), voice.to_string()];
}
pub(super) fn desktop() -> String {
    DEVS.lock().unwrap()[0].clone()
}
pub(super) fn voice() -> String {
    DEVS.lock().unwrap()[1].clone()
}

/// Output devices: (what the settings keep, name to show), and the default device's name
pub fn list_outputs() -> (Vec<(String, String)>, String) {
    #[cfg(target_os = "linux")]
    {
        let sinks = parse_sinks(&pactl(&["list", "sinks"]));
        let def = default_id();
        let shown = sinks.iter().find(|(n, _)| *n == def).map(|(_, d)| d.clone()).unwrap_or_default();
        return (sinks, shown);
    }
    #[allow(unreachable_code)]
    {
        let host = cpal::default_host();
        let names: Vec<String> = host.output_devices().map(|it| it.filter_map(|d| d.name().ok()).collect()).unwrap_or_default();
        (names.into_iter().map(|n| (n.clone(), n)).collect(), default_id())
    }
}

/// what the settings would keep for the default output device right now (Windows: its name, Linux: the sink's name)
fn default_id() -> String {
    #[cfg(target_os = "linux")]
    return pactl(&["get-default-sink"]).trim().to_string();
    #[allow(unreachable_code)]
    cpal::default_host().default_output_device().and_then(|d| d.name().ok()).unwrap_or_default()
}

/// The device desktop sound is recorded from at this moment, "" = the default one. A new default is taken over up to 13 s later
/// (capture.rs `device_changed`), and until then what plays on the old one is in the recording
#[cfg(windows)]
pub(super) fn recorded() -> String {
    let open = super::audio::CAP_DEV.lock().unwrap()[0].clone();
    still(desktop(), open, &default_id())
}
/// By name only when it has to be: two devices can have the same name, the default one is known by its id
#[cfg_attr(not(windows), allow(dead_code))]
fn still(picked: String, open: String, default: &str) -> String {
    if !picked.is_empty() || open.is_empty() || open == default { picked } else { open }
}

/// Is voice chat on another device than the one desktop sound is recorded from? None = voice chat goes by app.
pub(super) fn voice_off() -> Option<bool> {
    let v = voice();
    if v.is_empty() {
        return None;
    }
    Some(off_device(&desktop(), &v, &default_id()))
}

/// `voice` is another device than desktop sound's (`desktop` "" = the default, `default`)
fn off_device(desktop: &str, voice: &str, default: &str) -> bool {
    let d = if desktop.is_empty() { default } else { desktop };
    voice != d
}

/// what the Voice chat track is called in the editor ("Voice chat: <this>") when it comes from a device
pub(super) fn shown_name(dev: &str) -> String {
    #[cfg(target_os = "linux")]
    let dev = parse_sinks(&pactl(&["list", "sinks"])).into_iter().find(|(n, _)| n == dev).map_or(dev.to_string(), |(_, d)| d);
    short(&dev)
}

/// a device name short enough for a track label: "Voice chat (Elgato Virtual Audio)" stays, a long one is cut
fn short(name: &str) -> String {
    let n = name.trim();
    if n.chars().count() <= 40 {
        return n.to_string();
    }
    format!("{}…", n.chars().take(39).collect::<String>().trim_end())
}

/// Linux: what parec records for a device - the default's monitor for "", the chosen sink's, None when it's gone (linuxdev.rs decides
/// what then)
#[cfg(target_os = "linux")]
pub(super) fn linux_monitor(sink: &str) -> Option<String> {
    let sinks = if sink.is_empty() { vec![] } else { parse_sinks(&pactl(&["list", "sinks"])) };
    monitor_of(sink, &sinks)
}

#[allow(dead_code)] // Linux only (tests everywhere)
fn monitor_of(sink: &str, sinks: &[(String, String)]) -> Option<String> {
    if sink.is_empty() {
        Some("@DEFAULT_MONITOR@".to_string())
    } else {
        sinks.iter().any(|(n, _)| n == sink).then(|| format!("{sink}.monitor"))
    }
}

#[cfg(target_os = "linux")]
fn pactl(args: &[&str]) -> String {
    sys_cmd("pactl").env("LC_ALL", "C").args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

/// `pactl list sinks` -> (name, description) of each output device
#[allow(dead_code)]
fn parse_sinks(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for l in text.lines() {
        let l = l.trim();
        if l.starts_with("Sink #") {
            out.push((String::new(), String::new()));
        } else if let (Some(last), Some(v)) = (out.last_mut(), l.strip_prefix("Name: ")) {
            last.0 = v.trim().to_string();
        } else if let (Some(last), Some(v)) = (out.last_mut(), l.strip_prefix("Description: ")) {
            last.1 = v.trim().to_string();
        }
    }
    out.retain(|(n, _)| !n.is_empty());
    for s in &mut out {
        if s.1.is_empty() {
            s.1 = s.0.clone();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_are_compared_with_the_device_that_is_recorded() {
        let f = |picked: &str, open: &str, default| still(picked.into(), open.into(), default);
        assert_eq!(f("", "Speakers", "Speakers"), "", "the default, by its id");
        assert_eq!(f("", "Speakers", "Headset"), "Speakers", "the headset is the default since a moment, the speakers are still recorded");
        assert_eq!(f("", "", "Headset"), "", "nothing is open");
        assert_eq!(f("Monitor", "Speakers", "Headset"), "Monitor", "picked in Settings");
    }

    #[test]
    fn sinks_are_read_from_pactl() {
        let t = "Sink #47\n\tState: RUNNING\n\tName: alsa_output.usb-HyperX.analog-stereo\n\tDescription: HyperX Cloud Alpha\n\
                 \tDriver: PipeWire\n\tProperties:\n\t\tdevice.description = \"x\"\nSink #52\n\tName: wavelink_game\n\tDescription: Game (Wave Link)\n\
                 Sink #60\n\tName: bare_sink\n";
        assert_eq!(parse_sinks(t), vec![
            ("alsa_output.usb-HyperX.analog-stereo".to_string(), "HyperX Cloud Alpha".to_string()),
            ("wavelink_game".to_string(), "Game (Wave Link)".to_string()),
            ("bare_sink".to_string(), "bare_sink".to_string()),
        ]);
        assert!(parse_sinks("").is_empty());
    }

    #[test]
    fn a_missing_device_is_noticed() {
        let sinks = vec![("wavelink_game".to_string(), "Game".to_string())];
        assert_eq!(monitor_of("wavelink_game", &sinks).as_deref(), Some("wavelink_game.monitor"));
        assert_eq!(monitor_of("unplugged", &sinks), None, "the caller decides: desktop -> default, voice -> silent");
        assert_eq!(monitor_of("", &sinks).as_deref(), Some("@DEFAULT_MONITOR@"));
    }

    #[test]
    fn voice_on_its_own_device_is_mixed_in_only_when_desktop_lacks_it() {
        // Wave Link: desktop = Game, voice = Voice chat -> another device
        assert!(off_device("Game (Elgato Virtual Audio)", "Voice chat (Elgato Virtual Audio)", "Speakers"));
        // voice on the device desktop records -> the desktop track has it already
        assert!(!off_device("Speakers", "Speakers", "Headset"));
        assert!(!off_device("", "Speakers", "Speakers"), "desktop on the default, voice on the default too");
        assert!(off_device("", "Voice chat (Elgato Virtual Audio)", "Speakers"));
    }

    #[test]
    fn long_device_names_are_cut_for_the_track_label() {
        assert_eq!(short("Voice chat (Elgato Virtual Audio)"), "Voice chat (Elgato Virtual Audio)");
        let s = short("Lautsprecher (Realtek(R) High Definition Audio mit sehr langem Namen)");
        assert!(s.ends_with('…') && s.chars().count() <= 40, "{s}");
    }
}
