//! The mic's noise filter gets slow in perfect silence. After you stop talking, what is left inside the filter shrinks
//! towards zero for minutes, and a processor handles numbers that tiny (denormals) far slower than normal ones: a third
//! more work on a Ryzen 9800X3D, and on some Intel PCs of 2.0.56-2.0.60 the filter used a whole core and more in the
//! background (12th to 14th gen, Core 5 / 7), while most PCs need 3 % of one. A mic is perfectly silent when it is muted,
//! has a noise gate, or while push-to-talk is up.
//!
//! So the silence that goes INTO the filter gets one sample of the smallest step a 16-bit sound has, 100 times a second:
//! -90 dB, nothing a person can hear, and as loud as the "no sound at all" the mic test looks for (-90 or less).
//! Without the filter the mic's sound isn't touched. ⚠ measured on an AMD PC; the Intel ones show in the admin numbers.

const EVERY: u64 = 480;

/// the sample as it goes to ffmpeg; `frame` = how many frames of sound went before it
pub(super) fn sample(x: f32, filtered: bool, frame: u64) -> f32 {
    if filtered && frame.is_multiple_of(EVERY) && x.abs() < 0.5 / 32767.0 { 1.0 / 32767.0 } else { x }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_filters_silence_gets_the_tick() {
        let ticks = |x: f32, on: bool| (0..48_000u64).filter(|f| sample(x, on, *f) != x).count();
        assert_eq!(ticks(0.0, true), 100, "100 a second");
        assert_eq!(ticks(0.0, false), 0, "no filter, nothing changes");
        assert_eq!(ticks(0.01, true), 0, "sound stays as it is");
        assert_eq!((sample(0.0, true, 0) * 32767.0).round() as i16, 1);
    }

    /// The filter's own answer: with the tick, 5 minutes of silence after sound cost no more than with tiny numbers off.
    /// By hand (cargo test -- --ignored noise_filter): times depend on the PC. AMD 9800X3D: 1.9 s without, 1.4 s with.
    #[test]
    #[ignore = "measures time"]
    fn noise_filter_in_silence() {
        let Some(m) = super::super::micmodel::denoise_model() else { return };
        let run = |tick: bool| {
            let mut pcm = vec![];
            for f in 0..48_000u64 * 300 {
                let x = if f < 96_000 { ((f * 7919 % 2000) as f32 / 1000.0 - 1.0) * 0.05 } else { sample(0.0, tick, f) };
                pcm.extend_from_slice(&((x * 32767.0).round() as i16).to_le_bytes());
            }
            let p = std::env::temp_dir().join(format!("echo-micfloor-{}", std::process::id()));
            std::fs::write(&p, pcm).unwrap();
            let t = std::time::Instant::now();
            let ok = std::process::Command::new("ffmpeg").args(["-v", "error", "-f", "s16le", "-ar", "48000", "-ac", "1", "-i"]).arg(&p)
                .args(["-af", &format!("arnndn=m='{}':mix=0.9", m.display()), "-f", "null", "-"]).status().unwrap().success();
            let _ = std::fs::remove_file(&p);
            assert!(ok);
            t.elapsed()
        };
        let (was, now) = (run(false), run(true));
        println!("silence after sound: {was:?} without the tick, {now:?} with it");
        assert!(now < was);
    }
}
