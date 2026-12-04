//! The cap on the encoder's maximum QP in dark scenes (12 Nov 2026; moved out of gpucap.rs 3 Dec 2026).
//! gpucap.rs measures how dark the picture is and how much the encoder spends; this decides the cap from that, so it
//! has no Windows code and its tests run everywhere. Why it exists: see "Dark scenes" in gpucap.rs.

/// The encoder's maximum QP for dark scenes; 51 = no cap.
pub struct DarkCap {
    cap: u32,
    floor: u32,
    /// lowest cap allowed in this dark stretch: raised above a cap that pushed the output to the ceiling, so a busy
    /// night scene doesn't pump (cap on -> over the ceiling -> off -> starved -> on ...; seen at a 6 Mbps max)
    low: u32,
    /// the average bitrate the encoder aims for and its ceiling (bits/s)
    mean: u64,
    peak: u64,
    /// samples in a row that weren't dark. A scene near 60 % dark crosses the line every second or so, and treating
    /// each crossing as a new scene undid `low` and brought the pumping back (a FiveM log, 1 Dec 2026: 24 <-> 51
    /// every 1-2 s at CBR 12 Mbps). Only ~2 s of not-dark picture counts as a scene change now.
    bright: u32,
}

/// not-dark samples in a row before the cap and `low` start over: ~2 s at 4 samples a second
const BRIGHT_RESET: u32 = 8;

impl DarkCap {
    pub fn new(mean: u32, peak: u32, quality: u32) -> Self {
        let floor = if quality <= 72 { 16 } else if quality <= 82 { 15 } else { 14 };
        DarkCap { cap: 51, floor, low: floor, mean: mean as u64, peak: peak as u64, bright: 0 }
    }

    /// Revise the cap from the dark share and the encoder's output over the last second; Some(new cap) on a change.
    pub fn step(&mut self, dark_pct: Option<u32>, rate_bps: u64) -> Option<u32> {
        let old = self.cap;
        let dark = dark_pct.is_some_and(|p| p >= 60);
        self.bright = if dark { 0 } else { self.bright + 1 };
        self.cap = if self.bright >= BRIGHT_RESET {
            self.low = self.floor;
            51
        } else if !dark {
            // a short dip below the line: keep what this dark stretch learned, only get out of the way of the ceiling
            if rate_bps * 5 > self.peak * 4 && self.cap < 51 {
                self.low = self.low.max(self.cap + 2);
                51
            } else {
                self.cap
            }
        } else if rate_bps * 5 > self.peak * 4 {
            // close to the ceiling: busy enough without help - and never this low again in this dark stretch
            if self.cap < 51 { self.low = self.low.max(self.cap + 2); }
            51
        } else if rate_bps * 2 < self.mean {
            if self.low >= 28 { 51 } else if self.cap > 24 { 24.max(self.low) } else { (self.cap - 1).max(self.low) }
        } else if rate_bps > self.mean {
            if self.cap >= 28 { 51 } else { self.cap + 2 }
        } else {
            self.cap
        };
        (self.cap != old).then_some(self.cap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A busy night scene whose output grows as the cap goes down: the cap must settle, not pump on and off.
    #[test]
    fn busy_dark_scene_settles() {
        let (mean, peak) = (3_600_000u32, 6_000_000u32);
        let mut d = DarkCap::new(mean, peak, 72);
        // output of this scene at a cap: 1 Mbps uncapped, +0.6 Mbps per step below 24
        let rate = |cap: u32| if cap >= 24 { 1_000_000u64 } else { 1_000_000 + (24 - cap as u64) * 600_000 };
        let mut offs = 0;
        for _ in 0..200 {
            let r = rate(d.cap);
            if let Some(51) = d.step(Some(95), r) { offs += 1; }
        }
        assert!(offs <= 2, "cap switched off {offs} times");
        assert!(d.cap < 24 && rate(d.cap) * 5 <= peak as u64 * 4, "settled at {} ({} bps)", d.cap, rate(d.cap));
        // the scene turns bright: after ~2 s no cap, and the next dark stretch starts from the normal floor again
        for _ in 1..BRIGHT_RESET { d.step(Some(10), 1_000_000); }
        assert!(d.cap < 51, "one short bright moment must not drop the cap");
        assert_eq!(d.step(Some(10), 1_000_000), Some(51));
        assert_eq!(d.low, d.floor);
    }

    /// A starved dark scene that stays cheap goes down to the floor and stays there.
    #[test]
    fn starved_dark_scene_reaches_floor() {
        let mut d = DarkCap::new(12_000_000, 20_000_000, 72);
        for _ in 0..40 { d.step(Some(95), 2_000_000); }
        assert_eq!(d.cap, 16);
    }

    /// A night scene sitting right at the dark line (57-76 %) at CBR 12 Mbps, as in a FiveM log: uncapped it spends
    /// ~4 Mbps, at max QP 24 ~11 Mbps (over 80 % of the ceiling). It used to switch 24 <-> 51 every second or two.
    #[test]
    fn scene_at_the_dark_line_does_not_pump() {
        let mut d = DarkCap::new(12_000_000, 12_000_000, 72);
        let rate = |cap: u32| match cap { 51 => 4_000_000u64, c if c >= 28 => 6_000_000, 26 | 27 => 9_000_000, _ => 11_000_000 };
        let shares = [74, 71, 57, 93, 89, 59, 76, 75, 43, 73, 60, 62];
        let mut changes = 0;
        for i in 0..400 {
            if d.step(Some(shares[i % shares.len()]), rate(d.cap)).is_some() { changes += 1; }
        }
        assert!(changes <= 4, "cap changed {changes} times");
        assert!(d.cap == 26 || d.cap == 27, "settled at {}", d.cap);
    }
}
