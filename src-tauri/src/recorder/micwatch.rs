//! The microphone watch (Windows): if Echo's own mic stream gives nothing but exact zeros for its first 10 s, the same
//! mic is opened a second time as a voice-call stream, the way Discord opens it (winutil::mic_voice), only to
//! compare. Echo switches to it only when it hears sound while Echo's own stream still has none 2 s later - a working
//! mic hears the same sound on both within milliseconds, a quiet one (a mic with a noise gate, someone not talking)
//! stays silent on both, and the moment Echo's own stream hears anything the comparison is closed. A child module of
//! recorder.rs, used by audio.rs spawn_capture. 8 Dec 2026: a player's mic on Windows' generic High Definition Audio
//! Device driver gave Echo exact digital silence while Discord heard it.

use super::*;
use super::audio::{cap_queue, Buf};

/// The server switch `off:mic_voice` (set by the app from its switches): the watch stays off, Echo's own stream is kept
pub static MIC_VOICE_OFF: AtomicBool = AtomicBool::new(false);

/// Counts what a capture delivered and whether any of it wasn't exactly 0 (a real mic always hisses a little).
pub(super) fn note_level(d: &[f32], got: &std::sync::atomic::AtomicU64, heard: &AtomicBool) {
    if !heard.load(Ordering::Relaxed) {
        got.fetch_add(d.len() as u64, Ordering::Relaxed);
        if d.iter().any(|x| *x != 0.0) {
            heard.store(true, Ordering::Relaxed);
        }
    }
}

/// 10 s of samples (`need`) and every one of them exactly 0
#[cfg_attr(not(windows), allow(dead_code))]
fn only_zeros(got: u64, heard: bool, need: u64) -> bool {
    !heard && got >= need
}

/// Switch to the voice-call stream: it heard sound at `probe_ms` (ms after it opened), it's `now_ms` now, and Echo's
/// own stream has still heard nothing - 2 s is far more than the few ms between two streams of a working mic
#[cfg_attr(not(windows), allow(dead_code))]
fn switch_now(own_heard: bool, probe_ms: Option<u64>, now_ms: u64) -> bool {
    !own_heard && probe_ms.is_some_and(|t| now_ms >= t + 2000)
}

/// The comparison stream while it runs
#[cfg(windows)]
struct Probe {
    stop: Arc<AtomicBool>,
    /// ms after `started` it first heard sound + 1 (0 = not yet)
    heard_at: Arc<std::sync::atomic::AtomicU64>,
    /// its sound goes into the mic queue
    used: Arc<AtomicBool>,
    started: Instant,
}

/// One per mic capture; `tick` every 200 ms while it runs, `end` when it stops.
pub(super) struct Watch {
    on: bool,
    #[cfg(windows)]
    probe: Option<Probe>,
}

impl Watch {
    pub(super) fn new(mic: bool) -> Self {
        Watch { on: mic && cfg!(windows) && !MIC_VOICE_OFF.load(Ordering::Relaxed), #[cfg(windows)] probe: None }
    }

    /// true = from now on the voice-call stream feeds `buf`: close Echo's own stream. `level` = (samples got, sound
    /// heard, samples in 10 s), read from the callbacks' counters
    #[cfg_attr(not(windows), allow(unused_variables))]
    pub(super) fn tick(&mut self, level: (u64, bool, u64), name: &str, buf: &Buf, rate: u32, ch: u16) -> bool {
        if !self.on {
            return false;
        }
        let (got, heard, need) = level;
        #[cfg(windows)]
        {
            if heard {
                if let Some(p) = self.probe.take() {
                    p.stop.store(true, Ordering::Relaxed);
                    log_line("audio: mic: sound arrived on Echo's own stream - the comparison stream is closed, nothing changed");
                }
                self.on = false;
                return false;
            }
            match &self.probe {
                None if only_zeros(got, heard, need) => self.probe = Some(start_probe(name, buf, rate, ch)),
                Some(p) => {
                    let at = p.heard_at.load(Ordering::Relaxed);
                    if switch_now(false, (at > 0).then(|| at - 1), p.started.elapsed().as_millis() as u64) {
                        p.used.store(true, Ordering::Relaxed);
                        log_line("audio: mic: the voice-call stream hears sound while Echo's own stream still gets only zeros - recording the voice-call stream from now on");
                        self.on = false;
                        return true;
                    }
                }
                None => {}
            }
        }
        false
    }

    pub(super) fn end(&mut self) {
        #[cfg(windows)]
        if let Some(p) = self.probe.take() {
            p.stop.store(true, Ordering::Relaxed);
        }
    }
}

#[cfg(windows)]
fn start_probe(name: &str, buf: &Buf, rate: u32, ch: u16) -> Probe {
    log_line("audio: mic gave only exact zeros for 10 s - opening it as a voice-call stream too, to compare (nothing changes unless that one hears sound and Echo's own doesn't)");
    let p = Probe { stop: Arc::new(AtomicBool::new(false)), heard_at: Default::default(), used: Arc::new(AtomicBool::new(false)), started: Instant::now() };
    let (stop, at, used, b, name, t0) = (p.stop.clone(), p.heard_at.clone(), p.used.clone(), buf.clone(), name.to_string(), p.started);
    std::thread::spawn(move || {
        let r = crate::winutil::mic_voice(&name, rate, ch, &stop, |x| {
            if at.load(Ordering::Relaxed) == 0 && x.iter().any(|v| *v != 0.0) {
                at.store(t0.elapsed().as_millis() as u64 + 1, Ordering::Relaxed);
            }
            if used.load(Ordering::Relaxed) {
                let mut q = b.lock().unwrap();
                q.extend(x.iter().copied());
                cap_queue(&mut q, rate, ch as usize);
            }
        });
        if let Err(e) = r {
            log_line(&format!("audio: mic: the voice-call stream couldn't open: {e}"));
        }
    });
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mic_of_pure_zeros_is_noticed() {
        let (got, heard) = (std::sync::atomic::AtomicU64::new(0), AtomicBool::new(false));
        note_level(&[0.0; 960], &got, &heard);
        assert!(!only_zeros(got.load(Ordering::Relaxed), false, 9600), "not 10 s yet");
        for _ in 0..9 {
            note_level(&[0.0; 960], &got, &heard);
        }
        assert!(only_zeros(got.load(Ordering::Relaxed), heard.load(Ordering::Relaxed), 9600));
        // the faintest hiss counts as sound, and from then on nothing is counted
        note_level(&[0.0, 1e-6], &got, &heard);
        assert!(heard.load(Ordering::Relaxed));
        assert!(!only_zeros(u64::MAX, true, 9600));
    }

    #[test]
    fn switches_only_on_proof() {
        assert!(!switch_now(false, None, 60_000), "both silent (noise gate, nobody talking): stay");
        assert!(!switch_now(false, Some(5_000), 6_999), "the voice-call stream just heard something: wait 2 s");
        assert!(switch_now(false, Some(5_000), 7_000), "2 s later Echo's own stream still has nothing: switch");
        assert!(!switch_now(true, Some(5_000), 60_000), "Echo's own stream heard it too: a working mic, stay");
    }
}
