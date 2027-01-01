//! Listening: 20 ms source frames -> 16 kHz mono -> loudness VAD -> utterances queued for whisper.

use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::time::Duration;

use super::test::{note_level, test_claim_gen, test_tick, SESSION, TESTING};
use super::*;

/// interleaved f32 at `rate`, `ch` channels -> mono samples for the listening worker
pub(super) fn push_mono(samples: &[f32], rate: u32, ch: usize) {
    let mono: Vec<f32> = samples.chunks_exact(ch).map(|c| c.iter().sum::<f32>() / ch as f32).collect();
    if mono.is_empty() {
        return;
    }
    RATE.store(rate, Ordering::Relaxed);
    let cap = rate as usize * 4; // never hold more than 4 s: the worker catches up every 20 ms
    let mut g = INPUT.lock().unwrap_or_else(|e| e.into_inner());
    if mono.len() >= cap {
        g.clear();
        g.extend_from_slice(&mono[mono.len() - cap..]);
    } else {
        let over = (g.len() + mono.len()).saturating_sub(cap);
        if over > 0 {
            let n = over.min(g.len());
            g.drain(..n);
        }
        g.extend_from_slice(&mono);
    }
}

// ---------- listening: 20 ms frames -> 16 kHz -> VAD ----------

/// 20 ms source frames to 16 kHz mono: `block` has `rate / 50` samples, box-averaged down to 320 samples (the
/// average also keeps higher frequencies from folding back into speech).
pub(super) fn frame16(block: &[f32], rate: u32) -> Vec<i16> {
    const OUT: u32 = 16000;
    if block.is_empty() || rate == 0 {
        return Vec::new();
    }
    let n_out = (((block.len() as u64 * OUT as u64 + rate as u64 / 2) / rate as u64) as usize).max(1);
    let step = block.len() as f64 / n_out as f64;
    let mut out = Vec::with_capacity(n_out);
    for k in 0..n_out {
        let a = ((k as f64 * step).floor() as usize).min(block.len() - 1);
        let b = (((k + 1) as f64 * step).ceil() as usize).clamp(a + 1, block.len());
        let v = block[a..b].iter().sum::<f32>() / (b - a) as f32;
        out.push((v.clamp(-1.0, 1.0) * 32767.0).round() as i16);
    }
    out
}

/// Level of one 20 ms frame in dB below full scale (silence = about -120).
pub(super) fn level_db(frame: &[i16]) -> f32 {
    if frame.is_empty() {
        return -120.0;
    }
    let e = frame.iter().map(|&s| (s as f64 / 32768.0).powi(2)).sum::<f64>() / frame.len() as f64;
    (10.0 * (e + 1e-12).log10()) as f32
}

const PREROLL: usize = 16; // 0.32 s kept before someone starts talking
const TRIGGER: u32 = 2; // this many loud frames in a row start an utterance
const HANGOVER: usize = 20; // 0.4 s of quiet ends it
/// speech frames (above the hang-up level) an utterance needs: a click or a tap (a frame or two) never reaches
/// whisper, which saves CPU while typing or moving the mouse
const MIN_VOICED: usize = 8; // 0.16 s
pub(super) const MAX_FRAMES: usize = 250; // 5 s at most per whisper run

/// Loudness VAD for 16 kHz frames: the noise floor is the quiet 15% of the last 3 s (so talking or a burst doesn't
/// move it, a fan barely does); speech is 8 dB above it (never below -50 dB) and hangs on 4 dB quieter until 0.4 s
/// of silence. The frames kept before the trigger (pre-roll) catch the first syllable.
pub(super) struct Vad {
    hist: VecDeque<f32>,
    preroll: VecDeque<Vec<i16>>,
    above: u32,
    active: Vec<Vec<i16>>,
    silent: usize,
    last_loud: usize,
    voiced: usize,
    /// the start / end thresholds while an utterance is running: frozen, so a long shout can't raise its own floor
    cuts: (f32, f32),
}

impl Default for Vad {
    fn default() -> Self {
        Vad {
            hist: VecDeque::with_capacity(150),
            preroll: VecDeque::with_capacity(PREROLL),
            above: 0,
            active: Vec::new(),
            silent: 0,
            last_loud: 0,
            voiced: 0,
            cuts: (-50.0, -54.0),
        }
    }
}

impl Vad {
    fn thresholds(&mut self, db: f32) -> (f32, f32) {
        self.hist.push_back(db);
        while self.hist.len() > 150 {
            self.hist.pop_front(); // 3 s
        }
        let mut sorted: Vec<f32> = self.hist.iter().copied().collect();
        sorted.sort_by(f32::total_cmp);
        let floor = sorted[(sorted.len() - 1) * 15 / 100];
        let start = (floor + 8.0).max(-50.0);
        (start, start - 4.0)
    }

    /// One 20 ms frame: its level in dB and the frame itself. Some(utterance) when speech just ended (or hit 5 s).
    pub(super) fn step(&mut self, db: f32, frame: &[i16]) -> Option<Vec<i16>> {
        let (start, end) = if self.active.is_empty() {
            // the noise floor only follows the room while nobody is talking
            self.cuts = self.thresholds(db);
            self.cuts
        } else {
            self.cuts
        };
        if self.active.is_empty() {
            self.preroll.push_back(frame.to_vec());
            while self.preroll.len() > PREROLL {
                self.preroll.pop_front();
            }
            if db >= start {
                self.above += 1;
                if self.above >= TRIGGER {
                    self.active = self.preroll.drain(..).collect();
                    self.silent = 0;
                    self.last_loud = self.active.len();
                    self.voiced = TRIGGER as usize; // the loud frames that started it
                    self.above = 0;
                }
            } else {
                self.above = 0;
            }
            return None;
        }
        self.active.push(frame.to_vec());
        if db >= end {
            self.silent = 0;
            self.last_loud = self.active.len();
            self.voiced += 1;
        } else {
            self.silent += 1;
        }
        if self.silent > HANGOVER {
            let keep = self.last_loud.min(self.active.len());
            let frames: Vec<Vec<i16>> = std::mem::take(&mut self.active);
            let voiced = self.voiced;
            self.silent = 0;
            self.last_loud = 0;
            self.voiced = 0;
            self.above = 0;
            if voiced >= MIN_VOICED {
                return Some(frames[..keep].concat());
            }
            None
        } else if self.active.len() >= MAX_FRAMES {
            let frames = std::mem::take(&mut self.active);
            self.silent = 0;
            self.last_loud = 0;
            self.voiced = 0;
            self.above = 0;
            self.preroll.clear();
            Some(frames.concat())
        } else {
            None
        }
    }
}

/// Listen worker locals, kept behind `LISTEN` so a test start, language change or switch-off resets them synchronously.
#[derive(Default)]
pub(super) struct Listen {
    pub(super) rate: u32,
    pub(super) pending: Vec<f32>,
    pub(super) vad: Vad,
}

pub(super) fn listen_loop() {
    loop {
        if !active() {
            if let Some(s) = LISTEN.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                s.pending.clear();
            }
            wait_active();
            continue;
        }
        std::thread::sleep(Duration::from_millis(20));
        let mut listen = LISTEN.lock().unwrap_or_else(|e| e.into_inner());
        let state = listen.get_or_insert_with(Listen::default);
        test_tick();
        let r = RATE.load(Ordering::Relaxed);
        if r == 0 {
            continue;
        }
        if r != state.rate {
            state.rate = r;
            state.pending.clear();
            state.vad = Vad::default();
        }
        let samples = {
            let mut g = INPUT.lock().unwrap_or_else(|e| e.into_inner());
            if g.is_empty() {
                continue;
            }
            std::mem::take(&mut *g)
        };
        state.pending.extend(samples);
        let frame_len = ((state.rate as usize * 20) / 1000).max(1);
        let mut off = 0;
        while state.pending.len() - off >= frame_len {
            let block = &state.pending[off..off + frame_len];
            let f16 = frame16(block, state.rate);
            off += frame_len;
            let db = level_db(&f16);
            note_level(db);
            if let Some(utt) = state.vad.step(db, &f16) {
                // while a test runs, only its first utterance goes on, tagged with its generation (never saves a clip)
                let tag = if TESTING.load(Ordering::Relaxed) {
                    test_claim_gen().map(Some)
                } else if ON.load(Ordering::Relaxed) && !SESSION.load(Ordering::Relaxed) {
                    Some(None)
                } else {
                    None
                };
                if let Some(test) = tag {
                    // only the newest utterance waits for whisper (an older one it hasn't started is replaced)
                    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Pending { pcm: utt, test });
                    PENDING_READY.notify_one();
                }
            }
        }
        if off > 0 {
            state.pending.drain(..off);
        }
        if state.pending.len() > frame_len * 100 {
            let cut = state.pending.len() - frame_len; // a long stall: don't grow forever
            state.pending.drain(..cut);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, ms: usize, amp: f32) -> Vec<f32> {
        (0..(rate as usize * ms / 1000))
            .map(|i| (i as f32 * 2.0 * std::f32::consts::PI * 440.0 / rate as f32).sin() * amp)
            .collect()
    }

    #[test]
    fn resamples_a_20ms_block_to_320_samples() {
        for rate in [48000u32, 44100, 32000, 16000] {
            let block = sine(rate, 20, 0.5);
            let f = frame16(&block, rate);
            assert_eq!(f.len(), 320, "rate {rate}");
            assert!(f.iter().any(|&s| s > 5000), "rate {rate}: loud enough ({:?})", &f[..8]);
        }
    }

    fn run(vad: &mut Vad, out: &mut Vec<Vec<i16>>, frame: &[i16], n: usize) {
        let db = level_db(frame);
        for _ in 0..n {
            if let Some(u) = vad.step(db, frame) {
                out.push(u);
            }
        }
    }

    #[test]
    fn vad_finds_speech_between_silence_and_ignores_a_click() {
        let mut vad = Vad::default();
        let silence = vec![0i16; 320];
        let loud: Vec<i16> = (0..320)
            .map(|i| ((i as f32 * 2.0 * std::f32::consts::PI * 300.0 / 16000.0).sin() * 6000.0) as i16)
            .collect();
        let mut out = Vec::new();
        run(&mut vad, &mut out, &silence, 50); // 1 s room tone
        run(&mut vad, &mut out, &loud, 1); // a single click: not speech
        run(&mut vad, &mut out, &silence, 50);
        assert!(out.is_empty(), "a single loud frame is not speech");
        run(&mut vad, &mut out, &loud, 40); // 0.8 s "speech"
        run(&mut vad, &mut out, &silence, 40); // 0.8 s quiet
        assert_eq!(out.len(), 1, "one utterance");
        let frames = out[0].len() / 320;
        assert!((40..=60).contains(&frames), "the speech plus pre-roll, got {frames} frames");
    }

    #[test]
    fn a_short_tap_does_not_reach_whisper() {
        let mut vad = Vad::default();
        let silence = vec![0i16; 320];
        let loud = vec![9000i16; 320];
        let mut out = Vec::new();
        run(&mut vad, &mut out, &silence, 50);
        run(&mut vad, &mut out, &loud, 2); // 40 ms: a click, a keyboard tap or a mouse button
        run(&mut vad, &mut out, &silence, 40);
        assert!(out.is_empty(), "a 40 ms tap is not speech");
        // and the next real utterance still comes through
        run(&mut vad, &mut out, &loud, 40);
        run(&mut vad, &mut out, &silence, 40);
        assert_eq!(out.len(), 1, "speech after the tap");
    }

    #[test]
    fn vad_cuts_at_five_seconds() {
        let mut vad = Vad::default();
        let silence = vec![0i16; 320];
        let loud = vec![9000i16; 320];
        let mut out = Vec::new();
        run(&mut vad, &mut out, &silence, 30);
        run(&mut vad, &mut out, &loud, MAX_FRAMES + 10);
        assert_eq!(out.len(), 1, "a long loud stretch is sent at the 5 s cap");
        assert_eq!(out[0].len(), MAX_FRAMES * 320);
    }
}
