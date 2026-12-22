//! What a size-fitted copy (Discord sizes, your own size) gave up to fit: a lower resolution or frame rate is said in
//! the "Copied" message, so nobody wonders why the copy looks softer than the clip. Logic only, no Slint.

/// The "Copied" message for a copy of `size` text. `src` / `out` = (height, fps) of the clip and the copy (0 = unknown).
pub fn copied_text(size: &str, mb: f64, src: (u32, u32), out: (u32, u32)) -> String {
    let (sh, sf) = src;
    let (oh, of) = out;
    // a few frames or pixels of rounding (59.94 vs 60, 1080 vs 1076) isn't "lower"
    let lower_h = sh > 0 && oh > 0 && (oh as f64) < sh as f64 * 0.9;
    let lower_f = sf > 0 && of > 0 && (of as f64) < sf as f64 * 0.9;
    let fit = fmt_mb(mb);
    match (lower_h, lower_f) {
        (false, false) => format!("Copied ({size}) - paste it into Discord or anywhere"),
        (true, true) => format!("Copied ({size}) at {oh}p and {of} fps to fit {fit} - trim the clip or pick a bigger size for full quality"),
        (true, false) => format!("Copied ({size}) at {oh}p to fit {fit} - trim the clip or pick a bigger size for full quality"),
        (false, true) => format!("Copied ({size}) at {of} fps to fit {fit} - trim the clip or pick a bigger size for full quality"),
    }
}

fn fmt_mb(mb: f64) -> String {
    if mb >= 1000.0 { format!("{:.0} GB", mb / 1000.0) } else { format!("{:.0} MB", mb) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_quality_says_nothing_extra() {
        assert_eq!(copied_text("9.8 MB", 10.0, (1080, 60), (1080, 60)), "Copied (9.8 MB) - paste it into Discord or anywhere");
        // rounding isn't lower
        assert!(!copied_text("9 MB", 10.0, (1080, 60), (1076, 59)).contains(" at "));
        // can't tell: say nothing extra
        assert!(!copied_text("9 MB", 10.0, (0, 0), (720, 30)).contains(" at "));
    }

    #[test]
    fn lower_resolution_and_frame_rate_are_said() {
        assert_eq!(copied_text("9.6 MB", 10.0, (1440, 120), (720, 30)),
            "Copied (9.6 MB) at 720p and 30 fps to fit 10 MB - trim the clip or pick a bigger size for full quality");
        assert!(copied_text("48 MB", 50.0, (1440, 60), (1080, 60)).starts_with("Copied (48 MB) at 1080p to fit 50 MB"));
        assert!(copied_text("9 MB", 10.0, (1080, 60), (1080, 30)).starts_with("Copied (9 MB) at 30 fps to fit"));
    }
}
