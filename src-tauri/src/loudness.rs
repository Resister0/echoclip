//! How loud the microphone is, for the "When you shout" auto-clip. The audio thread hands over each piece of mic sound
//! (after mute and push-to-talk, so a muted mic never counts); the auto-clip reads the loudest bit since its last look.
//! Shout tells a sudden yell or burst of laughter from normal talking: loud on its own AND well above how loud this
//! player usually talks, for a moment and not just one click.

use std::sync::atomic::{AtomicU32, Ordering};

/// loudest root-mean-square level since the last take (an f32's bits: positive floats sort like their bits)
static MIC_PEAK: AtomicU32 = AtomicU32::new(0);

/// One piece of mic sound (interleaved channels are fine).
pub fn feed_mic(samples: &[f32]) {
    if samples.is_empty() {
        return;
    }
    let ms = samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32;
    let rms = ms.sqrt();
    if rms.is_finite() {
        MIC_PEAK.fetch_max(rms.to_bits(), Ordering::Relaxed);
    }
}

/// The loudest level since the last call, in dB below full scale (-100 = silence or no mic).
pub fn take_mic_db() -> f32 {
    db(f32::from_bits(MIC_PEAK.swap(0, Ordering::Relaxed)))
}

pub fn db(rms: f32) -> f32 {
    if rms <= 1e-5 { -100.0 } else { (20.0 * rms.log10()).max(-100.0) }
}

/// A shout: at least this loud on its own (normal talking sits around -35 to -22 dB on most headsets)
const LOUD: f32 = -16.0;
/// ... and this much above the player's usual talking
const ABOVE: f32 = 12.0;
/// ... for this long (a cough or a desk knock is shorter)
const HOLD: f64 = 0.35;
/// one shout per this many seconds
const COOLDOWN: f64 = 12.0;

/// Looks at the mic level every ~50 ms and says when a shout began.
pub struct Shout {
    /// how loud this player usually talks (dB), learnt slowly from the levels that are talking at all
    usual: f32,
    loud_since: Option<f64>,
    last_loud: f64,
    quiet_until: f64,
}

impl Default for Shout {
    fn default() -> Self {
        Shout { usual: -30.0, loud_since: None, last_loud: f64::MIN, quiet_until: f64::MIN }
    }
}

impl Shout {
    /// `level` = take_mic_db() at time `t` (seconds). Some(start) once per shout.
    pub fn step(&mut self, level: f32, t: f64) -> Option<f64> {
        let loud = level >= LOUD && level >= self.usual + ABOVE;
        // learn the usual level from talking only (not silence), slowly - and loud bits five times slower, so a shout
        // barely moves it but someone who always talks loudly is learnt within a minute or two
        if level > -55.0 {
            self.usual += (level.min(-10.0) - self.usual) * if loud { 0.002 } else { 0.01 };
        }
        if loud {
            self.last_loud = t;
            let since = *self.loud_since.get_or_insert(t);
            if t - since >= HOLD && t >= self.quiet_until {
                self.quiet_until = t + COOLDOWN;
                self.loud_since = None;
                return Some(since);
            }
        } else if t - self.last_loud > 0.15 {
            // a short dip between two words of the same yell doesn't end it
            self.loud_since = None;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// runs `levels` at 50 ms steps from `t0`, returns the starts found
    fn run(s: &mut Shout, t0: f64, levels: &[f32]) -> Vec<f64> {
        levels.iter().enumerate().filter_map(|(i, l)| s.step(*l, t0 + i as f64 * 0.05)).collect()
    }

    fn talk(n: usize) -> Vec<f32> {
        (0..n).map(|i| if i % 7 == 0 { -60.0 } else { -28.0 + (i % 5) as f32 }).collect()
    }

    #[test]
    fn normal_talking_never_counts() {
        let mut s = Shout::default();
        assert!(run(&mut s, 0.0, &talk(2000)).is_empty());
    }

    #[test]
    fn a_yell_counts_once() {
        let mut s = Shout::default();
        run(&mut s, 0.0, &talk(400));
        let mut yell = vec![-8.0; 30];
        yell[10] = -20.0; // a breath in the middle
        let hits = run(&mut s, 20.0, &yell);
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert!((hits[0] - 20.0).abs() < 0.01);
        // right after: no second clip for the same moment
        assert!(run(&mut s, 22.0, &[-8.0; 20]).is_empty());
        // later another one counts
        assert_eq!(run(&mut s, 40.0, &[-8.0; 20]).len(), 1);
    }

    #[test]
    fn a_knock_is_too_short() {
        let mut s = Shout::default();
        run(&mut s, 0.0, &talk(400));
        let mut v = talk(20);
        v[5] = -5.0;
        v[6] = -6.0;
        assert!(run(&mut s, 20.0, &v).is_empty());
    }

    #[test]
    fn a_loud_talker_needs_more() {
        let mut s = Shout::default();
        // someone who always talks loudly (or has the mic gain high)
        run(&mut s, 0.0, &vec![-15.0; 1500]);
        assert!(run(&mut s, 80.0, &[-10.0; 30]).is_empty());
        assert_eq!(run(&mut s, 90.0, &[-1.0; 30]).len(), 1);
    }

    #[test]
    fn levels() {
        assert_eq!(db(0.0), -100.0);
        assert!((db(1.0) - 0.0).abs() < 1e-4);
        assert!((db(0.1) + 20.0).abs() < 1e-3);
        feed_mic(&[0.1, -0.1, 0.1, -0.1]);
        feed_mic(&[0.01; 8]);
        assert!((take_mic_db() + 20.0).abs() < 0.01);
        assert_eq!(take_mic_db(), -100.0);
    }
}
