//! The mixed sound as ffmpeg gets it: 16 bit, all tracks side by side, frame by frame. It was written one sample at a time, 672,000 a second,
//! also for the app tracks nothing plays on, with a call into the C library for each rounding. Now track by track into a buffer that is
//! silent to begin with, so a track without sound costs nothing, and the compiler can take several samples at once (24 Dec 2026).

/// One turn's sound. `tracks` side by side, `ch` channels each.
pub(super) struct Pcm {
    pub out: Vec<u8>,
    step: usize,
    ch: usize,
}

impl Pcm {
    pub fn new(frames: usize, tracks: usize, ch: usize) -> Pcm {
        Pcm { out: vec![0; frames * tracks * ch * 2], step: tracks * ch * 2, ch }
    }

    /// `track`'s samples, its channels side by side
    pub fn track(&mut self, track: usize, from: impl Iterator<Item = f32>) {
        let (at, ch) = (track * self.ch * 2, self.ch);
        let mut from = from;
        for frame in self.out.chunks_exact_mut(self.step) {
            for two in frame[at..at + ch * 2].chunks_exact_mut(2) {
                let Some(x) = from.next() else { return };
                two.copy_from_slice(&sample(x).to_le_bytes());
            }
        }
    }
}

/// NaN / Inf from a capture source must never reach ffmpeg: its AAC encoder stops for good on them ("Input contains (near) NaN/+-Inf",
/// the whole recording dies), and clamp() lets NaN through. Rounded like f32::round, half away from zero, without the call.
fn sample(x: f32) -> i16 {
    let x = if x.is_finite() { x.clamp(-1.0, 1.0) } else { 0.0 };
    let y = f64::from(x * 32767.0);
    (y + 0.5f64.copysign(y)) as i32 as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn before(x: f32) -> i16 {
        let x = if x.is_finite() { x.clamp(-1.0, 1.0) } else { 0.0 };
        (x * 32767.0).round() as i16
    }

    #[test]
    fn every_sample_is_the_same_as_before() {
        for x in [0.0, -0.0, 1.0, -1.0, 1.5, -7.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MIN_POSITIVE, 0.49999997 / 32767.0, 0.5 / 32767.0, -0.5 / 32767.0] {
            assert_eq!(sample(x), before(x), "{x}");
        }
        // every step of 16 bits and what lies closely around the halves
        for n in -65_600i32..=65_600 {
            let x = n as f32 / 2.0 / 32767.0;
            for b in -2..=2 {
                let x = f32::from_bits((x.to_bits() as i64 + b).max(0) as u32);
                assert_eq!(sample(x), before(x), "{x}");
            }
        }
    }

    #[test]
    fn the_tracks_lie_side_by_side_and_a_silent_one_is_zeros() {
        let mut p = Pcm::new(2, 3, 2);
        p.track(0, [0.1, 0.2, 0.3, 0.4].into_iter());
        p.track(2, [-0.1, -0.2, -0.3, -0.4].into_iter());
        let got: Vec<i16> = p.out.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        let want: Vec<i16> = [0.1, 0.2, 0.0, 0.0, -0.1, -0.2, 0.3, 0.4, 0.0, 0.0, -0.3, -0.4].iter().map(|x| before(*x)).collect();
        assert_eq!(got, want);
    }

    /// by hand: cargo test --release -- --ignored a_turn_of_sound
    #[test]
    #[ignore = "measures time"]
    fn a_turn_of_sound_takes_less_time() {
        let (frames, d) = (480, (0..960).map(|i| ((i * 37 % 200) as f32 - 100.0) / 120.0).collect::<Vec<f32>>());
        let t = std::time::Instant::now();
        for _ in 0..20_000 {
            let mut c: Vec<u8> = Vec::with_capacity(frames * 28);
            for f in 0..frames { for _ in 0..7 { for i in f * 2..f * 2 + 2 { c.extend_from_slice(&before(std::hint::black_box(&d)[i]).to_le_bytes()); } } }
            std::hint::black_box(c);
        }
        let old = t.elapsed();
        let t = std::time::Instant::now();
        for _ in 0..20_000 {
            let mut p = Pcm::new(frames, 7, 2);
            for k in 0..4 { p.track(k, std::hint::black_box(&d).iter().copied()); }
            std::hint::black_box(p.out);
        }
        eprintln!("200 s of sound: {old:?} before, {:?} now (4 of 7 tracks with sound)", t.elapsed());
    }
}
