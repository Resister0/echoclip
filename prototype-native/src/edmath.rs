//! Small maths for the editor that must never panic. 17 Dec 2026 (bug hunt 2, E1 / E3): `f64::clamp` panics when its
//! lower bound is above the upper one - a sticker made taller than the picture (a box's half-size > 0.5) or a block
//! trimmed shorter than the minimum length closed Echo on the next drag, with the unsaved edits.

/// clamp that never panics: when the bounds cross (lo > hi) the value goes to the middle of the two
pub fn safe_clamp<T>(v: T, lo: T, hi: T) -> T
where
    T: PartialOrd + Copy + std::ops::Add<Output = T> + std::ops::Div<Output = T> + From<u8>,
{
    if lo <= hi {
        if v < lo { lo } else if v > hi { hi } else { v }
    } else {
        (lo + hi) / T::from(2u8)
    }
}

#[cfg(test)]
mod tests {
    use super::safe_clamp;

    #[test]
    fn crossed_bounds_never_panic() {
        assert_eq!(safe_clamp(0.7_f64, 0.2, 0.8), 0.7);
        assert_eq!(safe_clamp(1.5_f64, 0.2, 0.8), 0.8);
        // a box 1.2 wide: its centre may be anywhere from 0.6 to 0.4 - it goes to the middle
        assert_eq!(safe_clamp(0.9_f64, 0.6, 0.4), 0.5);
        assert_eq!(safe_clamp(3.0_f32, 2.0, 1.0), 1.5);
    }

    #[test]
    fn a_big_portrait_sticker_can_still_be_moved() {
        // what BoxMove does with a sticker 1.4 tall: no panic, centred
        let h = 1.4_f64;
        assert_eq!(safe_clamp(0.3, h / 2.0, 1.0 - h / 2.0), 0.5);
    }
}
