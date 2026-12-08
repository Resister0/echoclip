//! The Bitrate row's line on Settings > Quality: how many Mbps look clean for the size and frame rate you record at,
//! and - new 8 Dec 2026 - a warning when the bitrate is well below that. Dark, low-contrast scenes break into blocks
//! first (a Nobara PC recording 1440p at 120 fps on 20 Mbps). "Native" is the screen's real size now (Windows: the
//! monitor Echo records; Linux: the biggest connected screen in /sys/class/drm), not "1440p or 4K".

/// The bitrate the Quality page suggests: `at60` Mbps at 60 fps, more at higher fps but not in proportion (frames
/// that close together look alike). Even numbers, never above what the slider can reach.
pub fn rec_mbps(at60: f64, fps: f64, top: f64) -> u32 {
    ((at60 * (fps.max(15.0) + 30.0) / 180.0).round() * 2.0).min(top) as u32
}

/// Mbps at 60 fps that look clean for a picture this many lines high (the page's numbers since 29 Nov 2026)
fn at60(lines: u32) -> f64 {
    match lines {
        0..=720 => 8.0,
        721..=1080 => 12.0,
        1081..=1440 => 20.0,
        1441..=1800 => 28.0,
        _ => 40.0,
    }
}

/// The line under the slider. `res` = the Resolution setting ("native" / "1440" / ...), `native` = the screen's
/// height when known, `have` = the bitrate now (the average with Windows' smart bitrate), `smart` = it's an average.
pub fn line(res: &str, native: Option<u32>, fps: f64, top: f64, have: f64, smart: bool) -> String {
    let fps_txt = format!("{}", fps.round() as u32);
    let lines = match res.parse::<u32>() {
        Ok(h) => Some(native.map_or(h, |n| h.min(n))), // never upscaled
        Err(_) => native,
    };
    let Some(lines) = lines else {
        // "native" on a screen we can't read: both usual sizes, as before (same sentence, so its translations fit)
        let rec = format!("{} (1440p) or {} (4K)", rec_mbps(20.0, fps, top), rec_mbps(40.0, fps, top));
        return plenty(&rec, "native resolution", &fps_txt, smart);
    };
    let rec = rec_mbps(at60(lines), fps, top);
    let what = format!("{lines}p");
    // well below (under 80 %): say what it costs, in the same words for both modes
    if have < rec as f64 * 0.8 {
        return if smart {
            format!("Dark and busy scenes may look blocky: {what} at {fps_txt} fps looks clean from about {rec} Mbps average.")
        } else {
            format!("Dark and busy scenes may look blocky: {what} at {fps_txt} fps looks clean from about {rec} Mbps.")
        };
    }
    plenty(&rec.to_string(), &what, &fps_txt, smart)
}

/// the friendly line (two whole sentences: an empty "{}" can't be matched for a translation)
fn plenty(rec: &str, what: &str, fps: &str, smart: bool) -> String {
    if smart {
        format!("About {rec} Mbps average is plenty for {what} at {fps} fps.")
    } else {
        format!("About {rec} Mbps is plenty for {what} at {fps} fps.")
    }
}

/// The screen's height for "native": Windows the monitor Echo records (`monitor` = its id, "" = the main one), Linux
/// the biggest connected screen. None when it can't be read. Kept 30 s: the page is drawn again on every slider step.
pub fn native_height(monitor: &str) -> Option<u32> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static LAST: Mutex<Option<(String, Option<u32>, Instant)>> = Mutex::new(None);
    let mut last = LAST.lock().ok()?;
    if let Some((m, h, at)) = last.as_ref() {
        if m == monitor && at.elapsed() < Duration::from_secs(30) {
            return *h;
        }
    }
    let h = read_native_height(monitor);
    *last = Some((monitor.to_string(), h, Instant::now()));
    h
}

fn read_native_height(monitor: &str) -> Option<u32> {
    #[cfg(windows)]
    {
        let ms = echo_core::gpucap::list_monitors();
        ms.iter().find(|m| !monitor.is_empty() && m.name == monitor).or_else(|| ms.iter().find(|m| m.primary)).map(|m| m.height)
    }
    #[cfg(not(windows))]
    {
        let _ = monitor;
        let mut best = None;
        for e in std::fs::read_dir("/sys/class/drm").ok()?.flatten() {
            let p = e.path();
            if std::fs::read_to_string(p.join("status")).map_or(true, |s| s.trim() != "connected") {
                continue;
            }
            let h = std::fs::read_to_string(p.join("modes")).ok().and_then(|m| first_mode_height(&m));
            best = best.max(h);
        }
        best
    }
}

/// "2560x1440\n1920x1080\n..." (the screen's own modes, preferred first) -> 1440
#[cfg_attr(windows, allow(dead_code))]
fn first_mode_height(modes: &str) -> Option<u32> {
    modes.lines().next()?.trim().split('x').nth(1)?.trim_end_matches(|c: char| !c.is_ascii_digit()).parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggested_bitrate_follows_fps() {
        let at = |base| [30.0, 60.0, 120.0, 144.0].map(|f| rec_mbps(base, f, 80.0));
        assert_eq!(at(8.0), [6, 8, 14, 16]); // 720p
        assert_eq!(at(12.0), [8, 12, 20, 24]); // 1080p
        assert_eq!(at(20.0), [14, 20, 34, 38]); // 1440p
        assert_eq!(at(40.0), [26, 40, 66, 78]); // 4K
        assert_eq!(rec_mbps(40.0, 144.0, 48.0), 48); // never above the slider's end
    }

    #[test]
    fn a_thin_bitrate_gets_a_warning_with_the_number_that_looks_clean() {
        // the Nobara PC: native 1440p, 120 fps, 20 Mbps
        let l = line("native", Some(1440), 120.0, 80.0, 20.0, false);
        assert_eq!(l, "Dark and busy scenes may look blocky: 1440p at 120 fps looks clean from about 34 Mbps.");
        // 1080p 144 at 20: 24 suggested, 20 is above 80 % of it - no warning
        assert_eq!(line("1080", Some(1440), 144.0, 80.0, 20.0, false), "About 24 Mbps is plenty for 1080p at 144 fps.");
        // enough: the old friendly line
        assert_eq!(line("native", Some(1440), 60.0, 80.0, 33.0, false), "About 20 Mbps is plenty for 1440p at 60 fps.");
        // Windows' smart bitrate compares the average
        assert!(line("1080", None, 60.0, 57.0, 6.0, true).ends_with("from about 12 Mbps average."));
    }

    #[test]
    fn native_follows_the_screen_and_never_upscales() {
        assert!(line("native", Some(2160), 60.0, 80.0, 40.0, false).contains("2160p"));
        assert!(line("1440", Some(1080), 60.0, 80.0, 12.0, false).contains("1080p"), "a 1080p screen can't record 1440p");
        assert!(line("native", None, 60.0, 80.0, 40.0, false).contains("(1440p) or"), "unknown screen: both sizes");
    }

    #[test]
    fn the_screen_height_comes_from_its_preferred_mode() {
        assert_eq!(first_mode_height("2560x1440\n1920x1080\n"), Some(1440));
        assert_eq!(first_mode_height("1920x1080i\n"), Some(1080));
        assert_eq!(first_mode_height(""), None);
    }
}
