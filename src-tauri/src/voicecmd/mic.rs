//! Echo Clip It's own mic capture (18 Dec 2026): while the switch (or a test) is on, Echo Clip It opens the
//! microphone itself and listens to the raw sound. So the clip can have no voice at all - mic muted with its
//! hotkey, push-to-talk key not held, Microphone volume at 0, the Microphone switch off under Audio, or the
//! recorder paused (no game open) - and saying "Echo clip it" still saves it. One input stream exists only while
//! listening and the recorder's audio thread is ignored meanwhile (`feed`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::listen::push_mono;
use super::test::{test_report_from, GEN, TESTING};
use super::*;

/// the open stream reported an error (mic unplugged, device gone): reopen it
#[cfg(not(target_os = "linux"))]
static OWN_MIC_ERR: AtomicBool = AtomicBool::new(false);

fn mic_push(d: &[f32], rate: u32, ch: usize) {
    if OWN_MIC_ON.load(Ordering::Relaxed) && active() {
        push_mono(d, rate, ch);
    }
}

/// keeps our mic stream open exactly while ON or a test is listening (and reopens it when the chosen mic changes)
pub(super) fn mic_loop() {
    let mut last_err = String::new();
    loop {
        if !active() {
            wait_active();
            continue;
        }
        let name = MIC_NAME.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let gen = GEN.load(Ordering::SeqCst);
        match mic_run(name) {
            Ok(()) => last_err.clear(),
            Err(e) => {
                if last_err != e {
                    let tag = if ON.load(Ordering::Relaxed) { "voice" } else { "voice-test" };
                    crate::recorder::log_line(&format!("{tag}: couldn't open the mic: {e}"));
                    last_err = e.clone();
                }
                if TESTING.load(Ordering::Relaxed) {
                    test_report_from(gen, Err(e.as_str()));
                }
                // not plugged in yet, driver still starting...: try again in a moment
                std::thread::sleep(Duration::from_millis(1000));
            }
        }
    }
}

/// Another mic should be open: the chosen one is back, or the system default is another one now (a headset that was plugged
/// in later). The recorder changes over by itself, but "Echo clip it" went on listening to the old one until a restart
/// (23 Dec 2026). `there` = the chosen mic is plugged in, `default` = the system default's name, if it says one
#[cfg(any(not(target_os = "linux"), test))]
fn should_reopen(chosen: &str, open: &str, there: bool, default: Option<&str>) -> bool {
    if open.is_empty() || open == chosen {
        return false;
    }
    if there && !chosen.is_empty() {
        return true;
    }
    default.is_some_and(|d| !d.is_empty() && d != open)
}

/// opens the chosen mic (same pick as the recorder, audio.rs: the chosen device, else the system default) and feeds
/// the VAD until the switch and any test are off, the chosen mic changes, or the stream breaks
#[cfg(target_os = "linux")]
fn mic_run(mic_name: String) -> Result<(), String> {
    let mine = || active() && *MIC_NAME.lock().unwrap_or_else(|e| e.into_inner()) == mic_name;
    OWN_MIC_ON.store(true, Ordering::SeqCst);
    let r = crate::recorder::voicemic::listen(&mic_name, mine, |d| mic_push(d, 16_000, 1));
    OWN_MIC_ON.store(false, Ordering::SeqCst);
    r
}
#[cfg(not(target_os = "linux"))]
fn mic_run(mic_name: String) -> Result<(), String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let host = cpal::default_host();
    let chosen = if mic_name.is_empty() {
        None
    } else {
        let hit = |d: &cpal::Device| d.name().map_or(false, |n| n == mic_name);
        host.input_devices().ok().and_then(|mut it| it.find(hit))
    };
    if chosen.is_none() && !mic_name.is_empty() {
        // once per name: a mic that won't open is tried every second
        static SAID: Mutex<String> = Mutex::new(String::new());
        let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
        if *said != mic_name {
            crate::recorder::log_line(&format!("voice: mic '{mic_name}' not found - using the default"));
            *said = mic_name.clone();
        }
    }
    let dev = chosen.or_else(|| host.default_input_device()).ok_or("no microphone found")?;
    let cfg = dev.default_input_config().map_err(|e| e.to_string())?;
    let (rate, ch) = (cfg.sample_rate().0, cfg.channels() as usize);
    let errf = |e: cpal::StreamError| {
        crate::recorder::log_line(&format!("voice: mic stream error: {e}"));
        OWN_MIC_ERR.store(true, Ordering::Relaxed);
    };
    let s = match cfg.sample_format() {
        cpal::SampleFormat::F32 => dev.build_input_stream(
            &cfg.config(),
            move |d: &[f32], _: &cpal::InputCallbackInfo| mic_push(d, rate, ch),
            errf, None),
        cpal::SampleFormat::I16 => dev.build_input_stream(
            &cfg.config(),
            {
                let mut tmp: Vec<f32> = Vec::new();
                move |d: &[i16], _: &cpal::InputCallbackInfo| {
                    tmp.clear();
                    tmp.extend(d.iter().map(|s| *s as f32 / 32768.0));
                    mic_push(&tmp, rate, ch);
                }
            },
            errf, None),
        cpal::SampleFormat::I32 => dev.build_input_stream(
            &cfg.config(),
            {
                let mut tmp: Vec<f32> = Vec::new();
                move |d: &[i32], _: &cpal::InputCallbackInfo| {
                    tmp.clear();
                    tmp.extend(d.iter().map(|s| *s as f32 / 2147483648.0));
                    mic_push(&tmp, rate, ch);
                }
            },
            errf, None),
        f => return Err(format!("unsupported sample format {f:?}")),
    }
    .map_err(|e| e.to_string())?;
    s.play().map_err(|e| e.to_string())?;
    OWN_MIC_ERR.store(false, Ordering::Relaxed);
    OWN_MIC_ON.store(true, Ordering::SeqCst);
    let tag = if ON.load(Ordering::Relaxed) { "voice" } else { "voice-test" };
    let open = dev.name().unwrap_or_default();
    crate::recorder::log_line(&format!("{tag}: listening through '{open}' ({:?} {} Hz {} ch)", cfg.sample_format(), rate, ch));
    // all devices by name only: asking just for the inputs tries every format on each of them
    // 0 = not yet, else when it last changed over for the chosen mic. It's in the list and still can't be opened (in use, only an
    // output has that name): then not every 4 s, that would cut the listening each time
    static TRIED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let other = || {
        let there = !mic_name.is_empty() && open != mic_name && now().abs_diff(TRIED.load(Ordering::Relaxed)) > 120 && host.devices().is_ok_and(|mut it| it.any(|d| d.name().is_ok_and(|n| n == mic_name)));
        should_reopen(&mic_name, &open, there, host.default_input_device().and_then(|d| d.name().ok()).as_deref())
    };
    let mut looked = std::time::Instant::now();
    while active()
        && !OWN_MIC_ERR.load(Ordering::Relaxed)
        && *MIC_NAME.lock().unwrap_or_else(|e| e.into_inner()) == mic_name
    {
        std::thread::sleep(Duration::from_millis(20));
        if looked.elapsed() > Duration::from_secs(4) {
            if other() {
                TRIED.store(now(), Ordering::Relaxed);
                crate::recorder::log_line(&format!("{tag}: another microphone is there now"));
                break;
            }
            looked = std::time::Instant::now();
        }
    }
    OWN_MIC_ON.store(false, Ordering::SeqCst);
    drop(s);
    if OWN_MIC_ERR.swap(false, Ordering::Relaxed) {
        Err("the mic stopped (unplugged?)".into())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_changes_over_to_the_mic_that_should_be_open() {
        // the chosen one is open: nothing else matters
        assert!(!should_reopen("USB", "USB", true, Some("Webcam")));
        // it came back; while it's gone the default stays, or follows the system
        assert!(should_reopen("USB", "Webcam", true, Some("Webcam")));
        assert!(!should_reopen("USB", "Webcam", false, Some("Webcam")));
        assert!(should_reopen("USB", "Webcam", false, Some("Headset")));
        // system default
        assert!(should_reopen("", "Webcam", false, Some("Headset")));
        assert!(!should_reopen("", "Headset", false, Some("Headset")));
        // no answer is no reason
        assert!(!should_reopen("", "Webcam", false, None) && !should_reopen("", "", false, Some("Webcam")));
    }

    #[test]
    fn the_raw_mic_counts_only_while_it_is_open_and_wanted() {
        let _one = ONE_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let waiting = || std::mem::take(&mut *INPUT.lock().unwrap_or_else(|e| e.into_inner()));
        waiting();
        for (on, open, kept) in [(false, true, 0), (true, false, 0), (true, true, 2)] {
            ON.store(on, Ordering::SeqCst);
            OWN_MIC_ON.store(open, Ordering::SeqCst);
            mic_push(&[0.1, 0.2], 16_000, 1);
            assert_eq!(waiting().len(), kept, "on {on}, open {open}");
        }
        ON.store(false, Ordering::SeqCst);
        OWN_MIC_ON.store(false, Ordering::SeqCst);
        RATE.store(0, Ordering::Relaxed);
    }
}
