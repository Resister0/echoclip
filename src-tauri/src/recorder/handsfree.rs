//! A Bluetooth headset plays in call quality (mono, dull) as long as any program has its microphone open, and Echo has it open all the
//! time, also while it's muted. Nothing in Echo said where the bad game sound came from. The microphone stays the one that was picked:
//! for some it is the only one, and closing it while muted would make the headset switch back and forth at each push-to-talk.
//! It's recognised, logged once and told once per headset (headset.rs in the app). 24 Dec 2026, STANDARDS K7. Only when it's sure:
//! - Windows: the microphone sits on the bus of the hands-free profile, gives 16 kHz mono at most, and the sound plays on the same
//!   headset. USB headsets and 2.4 GHz dongles are on another bus, LE Audio gives more than 16 kHz.
//! - Linux: while the microphone is open the headset's own profile is the one for calls, and it is the output.
//!   A sound server that doesn't switch for Echo stays in the other profile.
//!
//! Server switch `off:handsfree_note` (the log line stays).

use super::*;

pub static OFF: AtomicBool = AtomicBool::new(false);
/// a headset nobody was told about in this run
static FOUND: Mutex<Option<String>> = Mutex::new(None);

/// what Windows says about the microphone and the speakers
#[derive(Debug, Default, Clone)]
pub struct Mic {
    pub bus: String,
    /// the physical devices they belong to
    pub mic_in: String,
    pub sound_in: String,
}

#[cfg_attr(not(windows), allow(dead_code))]
fn windows_says(m: &Mic, rate: u32, ch: usize) -> bool {
    m.bus.eq_ignore_ascii_case("BTHHFENUM") && rate <= 16_000 && ch == 1 && !m.mic_in.is_empty() && m.mic_in == m.sound_in
}

/// Windows: the microphone was opened
#[cfg(windows)]
pub(super) fn opened(name: &str, rate: u32, ch: usize) {
    *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some((name.to_string(), rate, ch));
    let Some(m) = crate::winutil::mic_bus(name) else { return };
    if m.bus.to_ascii_uppercase().starts_with("BTH") {
        found(name, windows_says(&m, rate, ch), &format!("{}, {rate} Hz, {ch} ch, {}", m.bus, if m.mic_in == m.sound_in { "the sound plays on it too" } else { "the sound plays on another device" }));
    }
}
#[cfg(not(windows))]
pub(super) fn opened(_: &str, _: u32, _: usize) {}

/// the microphone that is open: name, rate, channels
#[cfg(windows)]
static OPEN: Mutex<Option<(String, u32, usize)>> = Mutex::new(None);

/// the microphone was closed: a later change of the speakers says nothing about it
pub(super) fn closed() {
    #[cfg(windows)]
    { *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = None; }
}

/// The sound plays on another device now, maybe on the headset whose microphone is open
pub(super) fn again() {
    #[cfg(windows)]
    {
        let mic = OPEN.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some((name, rate, ch)) = mic { opened(&name, rate, ch); }
    }
}

/// which headsets are in the log, each once as sure and once as not
static LOGGED: Mutex<Vec<(String, bool)>> = Mutex::new(Vec::new());

fn new_one(l: &mut Vec<(String, bool)>, name: &str, sure: bool) -> bool {
    let new = !l.iter().any(|(n, s)| n == name && (*s || !sure));
    if new { l.push((name.to_string(), sure)); }
    new
}

fn found(name: &str, sure: bool, how: &str) {
    if !new_one(&mut LOGGED.lock().unwrap_or_else(|e| e.into_inner()), name, sure) { return; }
    log_later(&format!("audio: the mic is a Bluetooth headset's ({how}){}", if sure { " - the headset plays in call quality while it's open" } else { "" }));
    if sure {
        *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = Some(name.to_string());
    }
}

/// The headset to tell about, once
pub fn take() -> Option<String> {
    FOUND.lock().unwrap_or_else(|e| e.into_inner()).take().filter(|_| !OFF.load(Ordering::Relaxed))
}

/// "bluez_input.AA:BB:CC:DD:EE:FF" and "bluez_output.AA_BB_CC_DD_EE_FF.1" -> the address
#[allow(dead_code)]
fn address(node: &str) -> Option<String> {
    let rest = ["bluez_input.", "bluez_source.", "bluez_output.", "bluez_sink.", "bluez_card."].iter().find_map(|p| node.strip_prefix(p))?;
    let a: String = rest.chars().take(17).map(|c| if c == ':' { '_' } else { c }).collect();
    (a.len() == 17).then_some(a)
}

/// `pactl info` and `pactl list cards`, with the source that is recorded: the headset's name when it's in call quality and the sound plays on it
#[allow(dead_code)]
fn linux_says(source: &str, info: &str, cards: &str) -> Option<String> {
    let of = |k: &str| info.lines().find_map(|l| l.trim().strip_prefix(k)).map_or("", str::trim);
    let mic = address(if source.starts_with('@') { of("Default Source:") } else { source })?;
    if address(of("Default Sink:")).as_ref() != Some(&mic) { return None; }
    let (mut here, mut name) = (false, String::new());
    for l in cards.lines().map(str::trim) {
        if let Some(n) = l.strip_prefix("Name:") {
            (here, name) = (address(n.trim()).as_ref() == Some(&mic), String::new());
        } else if let (true, Some(d)) = (here, l.strip_prefix("device.description =")) {
            name = d.trim().trim_matches('"').to_string();
        } else if let (true, Some(p)) = (here, l.strip_prefix("Active Profile:")) {
            let call = p.trim().replace('_', "-").starts_with("headset-head-unit");
            return call.then(|| if name.is_empty() { mic.clone() } else { name });
        }
    }
    None
}

/// Linux: the microphone's parec was opened on `source`. The headset switches half a second later. The sound server also moves the
/// open recording to a headset that connects hours later, so with the default microphone it's looked at once a minute
#[cfg(target_os = "linux")]
pub(super) fn watch(source: &str, stop: &Arc<AtomicBool>) {
    static NOW: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let me = NOW.fetch_add(1, Ordering::Relaxed) + 1; // the look before this one ends
    if !source.starts_with('@') && address(source).is_none() { return; }
    let (source, stop) = (source.to_string(), stop.clone());
    let _ = std::thread::Builder::new().spawn(move || {
        let ask = |a: &[&str]| sys_cmd("pactl").env("LC_ALL", "C").args(a).stdin(Stdio::null()).stderr(Stdio::null()).output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        let mut wait = 3;
        loop {
            for _ in 0..wait {
                std::thread::sleep(Duration::from_secs(1));
                if stop.load(Ordering::Relaxed) || NOW.load(Ordering::Relaxed) != me { return; }
            }
            wait = 60;
            let info = ask(&["info"]);
            if !info.contains("bluez_") { continue; } // nearly everybody
            if let Some(name) = linux_says(&source, &info, &ask(&["list", "cards"])) {
                return found(&name, true, "its profile is the one for calls");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_only_the_hands_free_bus_on_the_same_headset_counts() {
        let m = |bus: &str, a: &str, b: &str| Mic { bus: bus.into(), mic_in: a.into(), sound_in: b.into() };
        assert!(windows_says(&m("BTHHFENUM", "{1}", "{1}"), 16_000, 1) && windows_says(&m("BTHHFENUM", "{1}", "{1}"), 8_000, 1));
        assert!(!windows_says(&m("USB", "{1}", "{1}"), 16_000, 1), "a USB headset or a dongle");
        assert!(!windows_says(&m("BTHLEENUM", "{1}", "{1}"), 32_000, 1) && !windows_says(&m("BTHHFENUM", "{1}", "{1}"), 32_000, 1), "LE Audio");
        assert!(!windows_says(&m("BTHHFENUM", "{1}", "{2}"), 16_000, 1), "the sound plays on the speakers");
        assert!(!windows_says(&m("BTHHFENUM", "", ""), 16_000, 1), "Windows doesn't say which device it is");
        assert!(!windows_says(&m("HDAUDIO", "{1}", "{1}"), 48_000, 2));
    }

    #[test]
    fn a_headset_that_becomes_the_output_later_is_still_told_about() {
        let mut l = Vec::new();
        assert!(new_one(&mut l, "WH", false) && !new_one(&mut l, "WH", false), "logged once");
        assert!(new_one(&mut l, "WH", true) && !new_one(&mut l, "WH", true) && !new_one(&mut l, "WH", false));
    }

    #[test]
    fn linux_goes_by_the_profile_the_headset_is_in() {
        let info = |sink: &str, src: &str| format!("Default Sink: {sink}\nDefault Source: {src}\n");
        let cards = |p: &str| format!("Card #65\n\tName: alsa_card.usb\n\tProperties:\n\t\tdevice.description = \"USB\"\n\tActive Profile: output:analog-stereo\n\
            Card #70\n\tName: bluez_card.AA_BB_CC_DD_EE_FF\n\tProperties:\n\t\tdevice.description = \"WH-1000XM4\"\n\tProfiles:\n\t\theadset-head-unit: Headset (sinks: 1)\n\tActive Profile: {p}\n");
        let (out, mic) = ("bluez_output.AA_BB_CC_DD_EE_FF.1", "bluez_input.AA:BB:CC:DD:EE:FF");
        for p in ["headset-head-unit", "headset-head-unit-msbc", "headset_head_unit"] {
            assert_eq!(linux_says("@DEFAULT_SOURCE@", &info(out, mic), &cards(p)), Some("WH-1000XM4".into()), "{p}");
        }
        assert_eq!(linux_says(mic, &info(out, "alsa_input.usb"), &cards("headset-head-unit")), Some("WH-1000XM4".into()), "picked in Settings");
        for p in ["a2dp-sink", "a2dp-sink-aptx_ll_duplex", "bap-duplex", "off"] {
            assert_eq!(linux_says("@DEFAULT_SOURCE@", &info(out, mic), &cards(p)), None, "{p}");
        }
        assert_eq!(linux_says("@DEFAULT_SOURCE@", &info("alsa_output.usb", mic), &cards("headset-head-unit")), None, "the sound plays on the speakers");
        assert_eq!(linux_says("@DEFAULT_SOURCE@", &info(out, "alsa_input.usb"), &cards("headset-head-unit")), None, "another microphone");
        assert_eq!(linux_says("@DEFAULT_SOURCE@", "", ""), None);
    }
}
