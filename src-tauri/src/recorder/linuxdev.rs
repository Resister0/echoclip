//! Linux: which device the microphone, the desktop sound and a voice chat device are recorded from. It's worked out each time parec is
//! opened (parec.rs), and again when a device picked in Settings turns up later: Echo starts with the PC, and a Bluetooth headset or a
//! virtual mixer's devices (Easy Effects, a GoXLR tool) come after it. Until 24 Dec 2026 the webcam's microphone, or silence, was then in
//! every clip until something else started the recorder again. Only that one sound is opened anew, the replay buffer stays.
//!
//! Who else meets it (STANDARDS K7):
//! - nothing picked: no look at all, the sound server follows its default by itself;
//! - the picked device is there and in use: no look either;
//! - the picked one never comes back: one `pactl` every 20 s, and what stands in for it goes on.
//!
//! A PC without any microphone: PulseAudio then calls the speakers' own monitor the default input, so the microphone's track had the
//! desktop sound, and the main sound had everything twice. It stays silent there. Only that one monitor counts: another one somebody made
//! the default on purpose (a virtual microphone that a phone or a mixer plays into) is recorded as before, with or without a real
//! microphone, and so is everything when `pactl` gives no answer.

use std::time::Duration;

const LOOK: Duration = Duration::from_secs(20);

/// What parec is opened on
#[derive(Clone, Debug, PartialEq)]
struct Pick {
    /// None = nothing right now
    device: Option<String>,
    /// the picked device is missing: look for it
    waits: bool,
}

/// `found` = the picked microphone's source, when it's there; `speakers` = the default input is the default output's own monitor, `any` =
/// this PC has a microphone
fn pick_mic(chosen: &str, found: Option<String>, speakers: bool, any: bool) -> Pick {
    let waits = !chosen.is_empty() && found.is_none();
    let device = found.or_else(|| (any || !speakers).then(|| "@DEFAULT_SOURCE@".to_string()));
    Pick { device, waits }
}

/// `found` = the picked output's monitor (the default's when nothing is picked). A voice chat device never takes the default: that would
/// put the desktop sound on its track too
fn pick_output(voice: bool, found: Option<String>) -> Pick {
    let waits = found.is_none();
    Pick { device: found.or_else(|| (!voice).then(|| "@DEFAULT_MONITOR@".to_string())), waits }
}

/// Is the default input what the speakers play? From `pactl info` (older ones have no `get-default-source`)
fn hears_the_speakers(info: &str) -> bool {
    let of = |k: &str| info.lines().find_map(|l| l.trim().strip_prefix(k)).map_or("", str::trim);
    of("Default Source:").strip_suffix(".monitor").is_some_and(|sink| !sink.is_empty() && sink == of("Default Sink:"))
}

#[cfg(target_os = "linux")]
pub(super) use run::{mic, mic_now, output};

#[cfg(target_os = "linux")]
mod run {
    use super::super::audio::{linux_mic_source, linux_sources, Buf};
    use super::super::{log_line, mic_label, outdev, parec, sys_cmd};
    use super::*;
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    fn pick_mic_now(chosen: &str) -> Pick {
        let found = linux_mic_source(chosen);
        if found.is_some() {
            return pick_mic(chosen, found, false, true);
        }
        let info = sys_cmd("pactl").env("LC_ALL", "C").arg("info").stdin(Stdio::null()).stderr(Stdio::null()).output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        let speakers = hears_the_speakers(&info);
        // the list is only asked for when it matters
        let any = !speakers || !linux_sources().is_empty();
        pick_mic(chosen, None, speakers, any)
    }

    /// The source to listen to right now for a microphone picked in Settings ("" = the default). None = this PC has no microphone
    pub(crate) fn mic_now(chosen: &str) -> Option<String> {
        pick_mic_now(chosen).device
    }

    fn command(device: &str, rate: u32, ch: u16, mic: bool) -> Command {
        let mut c = sys_cmd("parec");
        c.args([&format!("--device={device}"), "--format=float32le", &format!("--rate={rate}"), &format!("--channels={ch}"), "--raw", "--latency-msec=20"]);
        if mic {
            c.args(["--client-name=Echo", "--stream-name=Echo microphone"]);
        }
        c
    }

    /// Records until `stop`: `pick` says which device each time parec is opened, `back` whether the missing one is there again
    fn record(what: &'static str, pick: impl Fn() -> Pick, back: impl Fn() -> bool + Send + 'static, watch: bool, tell: impl Fn(&Pick), (buf, stop): (Buf, Arc<AtomicBool>), (rate, ch): (u32, u16)) {
        let (waits, again) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        if watch {
            let (w, a, s) = (waits.clone(), again.clone(), stop.clone());
            let _ = std::thread::Builder::new().spawn(move || {
                let mut last = Instant::now();
                while !s.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_secs(1));
                    if last.elapsed() < LOOK || !w.load(Ordering::Relaxed) {
                        continue;
                    }
                    last = Instant::now();
                    if back() && !s.load(Ordering::Relaxed) {
                        w.store(false, Ordering::Relaxed);
                        a.store(true, Ordering::Relaxed);
                        log_line(&format!("audio: {what}: the device picked in Settings is there now"));
                    }
                }
            });
        }
        let said: Mutex<Option<Pick>> = Mutex::new(None);
        let open = || {
            let p = pick();
            waits.store(p.waits, Ordering::Relaxed);
            let mut last = said.lock().unwrap_or_else(|e| e.into_inner());
            if last.as_ref() != Some(&p) {
                tell(&p);
                *last = Some(p.clone());
            }
            p.device.map(|d| command(&d, rate, ch, what == "mic"))
        };
        parec::run(what, &open, &buf, &stop, &again, rate, ch);
    }

    /// The microphone, shared with Discord and everything else. `name` = a source from list_mics, "" = the default. Old settings
    /// ("sysdefault:CARD=...", raw ALSA) are matched to the source with the same card name.
    pub(crate) fn mic(name: String, buf: Buf, stop: Arc<AtomicBool>, rate: u32, ch: u16) {
        let (n, m, picked) = (name.clone(), name.clone(), !name.is_empty());
        let over = stop.clone();
        let tell = move |p: &Pick| { if let Some(d) = &p.device { super::super::handsfree::watch(d, &over); } match &p.device {
            None => log_line("audio: this PC has no microphone (the default input is the speakers' own sound) - its track stays silent"),
            Some(_) if p.waits => log_line(&format!("audio: mic '{name}' not found, using the system default until it's there")),
            Some(d) if d.starts_with('@') => log_line("audio: mic via parec system default (shared with other apps)"),
            Some(d) => log_line(&format!("audio: mic via parec '{}' (shared with other apps)", mic_label(d))),
        } };
        record("mic", move || pick_mic_now(&n), move || linux_mic_source(&m).is_some(), picked, tell, (buf, stop), (rate, ch));
    }

    /// The desktop sound, or a voice chat device (`voice`): what plays on `sink`, "" = the default output
    pub(crate) fn output(voice: bool, sink: String, buf: Buf, stop: Arc<AtomicBool>, rate: u32, ch: u16) {
        let (s, t, picked) = (sink.clone(), sink.clone(), !sink.is_empty());
        let tell = move |p: &Pick| match &p.device {
            None => log_line(&format!("audio: voice chat device '{sink}' isn't there now - its track stays silent until it is")),
            Some(d) if p.waits => log_line(&format!("audio: output device '{sink}' isn't there now - sound via parec {d} until it is")),
            Some(d) => log_line(&format!("audio: sound via parec {d}")),
        };
        let what = if voice { "voice chat device" } else { "desktop" };
        record(what, move || pick_output(voice, outdev::linux_monitor(&s)), move || outdev::linux_monitor(&t).is_some(), picked, tell, (buf, stop), (rate, ch));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(device: Option<&str>, waits: bool) -> Pick {
        Pick { device: device.map(String::from), waits }
    }

    #[test]
    fn a_picked_mic_that_is_missing_is_looked_for_and_nothing_else_is() {
        assert_eq!(pick_mic("usb.mic", Some("usb.mic".into()), false, true), p(Some("usb.mic"), false), "there: used, no more looks");
        assert_eq!(pick_mic("usb.mic", None, false, true), p(Some("@DEFAULT_SOURCE@"), true), "missing: the default until it's there");
        assert_eq!(pick_mic("", None, false, true), p(Some("@DEFAULT_SOURCE@"), false), "nothing picked: never a look");
    }

    #[test]
    fn a_pc_without_a_mic_doesnt_record_its_speakers_as_one() {
        assert_eq!(pick_mic("", None, true, false), p(None, false));
        assert_eq!(pick_mic("usb.mic", None, true, false), p(None, true));
        assert_eq!(pick_mic("", None, true, true), p(Some("@DEFAULT_SOURCE@"), false), "made the default on purpose, a real one is there too");
        assert_eq!(pick_mic("", None, false, false), p(Some("@DEFAULT_SOURCE@"), false), "a virtual microphone, or no answer: as before");
    }

    #[test]
    fn a_missing_voice_device_never_takes_the_default() {
        assert_eq!(pick_output(true, None), p(None, true));
        assert_eq!(pick_output(false, None), p(Some("@DEFAULT_MONITOR@"), true));
        assert_eq!(pick_output(true, Some("chat.monitor".into())), p(Some("chat.monitor"), false));
    }

    #[test]
    fn only_the_speakers_own_monitor_is_no_microphone() {
        let info = |sink: &str, source: &str| format!("Server Name: PulseAudio\nDefault Sink: {sink}\nDefault Source: {source}\nCookie: 1\n");
        assert!(hears_the_speakers(&info("a", "a.monitor")));
        assert!(!hears_the_speakers(&info("a", "virtmic.monitor")), "somebody's virtual microphone, on a PC without a real one");
        assert!(!hears_the_speakers(&info("a", "usb.mic")) && !hears_the_speakers(&info("", ".monitor")));
        assert!(!hears_the_speakers("Connection failure: Connection refused"));
    }
}
