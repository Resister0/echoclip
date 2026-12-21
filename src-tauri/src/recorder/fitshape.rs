//! What a copy that has to fit a size (Copy for Discord, share links) gives up when its bitrate gets low: the picture's
//! height, the frame rate, or both. "auto" is the balance Echo always used; "smooth" keeps the clip's frame rate (up to
//! 60) and lowers the resolution sooner, "sharp" keeps the resolution and goes to 30 fps sooner. Setting
//! `fit_prefer` (21 Dec 2026, asked for by a player: a copy for Discord should be able to favour one or the other).

/// (height to scale to, frame rate to cap at - None keeps the clip's own) for a video bitrate in kbit/s.
/// `h` = the clip's own height (never scaled up); `fast` = the clip is over 65 fps (copies keep at most 60 of those).
pub fn fit_shape(v_kbps: f64, h: u32, fast: bool, prefer: &str) -> (u32, Option<u32>) {
    // the kbit/s each height needs, highest first
    let steps: [f64; 4] = match prefer {
        "smooth" => [12000.0, 6000.0, 2800.0, 1300.0],
        "sharp" => [4000.0, 2000.0, 900.0, 400.0],
        _ => [8000.0, 4000.0, 1800.0, 800.0],
    };
    let th = if v_kbps >= steps[0] { h } else if v_kbps >= steps[1] { 1080 } else if v_kbps >= steps[2] { 720 } else if v_kbps >= steps[3] { 540 } else { 360 };
    // under this the copy plays at 30 fps
    let slow = match prefer {
        "smooth" => 450.0,
        "sharp" => 4000.0,
        _ => 1800.0,
    };
    let fps = if v_kbps < slow { Some(30) } else if fast { Some(60) } else { None };
    (th.min(h), fps)
}

/// a cached copy's signature with the preference in it ("auto" = the signature as before, so old copies stay good)
pub fn sig_with(sig: String, prefer: &str) -> String {
    if prefer.is_empty() || prefer == "auto" { sig } else { format!("{sig} {prefer}") }
}

#[cfg(test)]
mod tests {
    use super::fit_shape;

    #[test]
    fn auto_is_the_balance_from_before() {
        // the old table in fit_to_size, unchanged
        assert_eq!(fit_shape(9000.0, 1440, false, "auto"), (1440, None));
        assert_eq!(fit_shape(5000.0, 1440, true, "auto"), (1080, Some(60)));
        assert_eq!(fit_shape(2000.0, 1440, false, "auto"), (720, None));
        assert_eq!(fit_shape(1000.0, 1440, false, "auto"), (540, Some(30)));
        assert_eq!(fit_shape(500.0, 1440, false, "auto"), (360, Some(30)));
        assert_eq!(fit_shape(2000.0, 1440, false, ""), fit_shape(2000.0, 1440, false, "auto"), "no setting = auto");
    }

    #[test]
    fn smooth_keeps_the_frame_rate_and_sharp_the_picture() {
        // a 60 fps 1080p clip squeezed to about 1,500 kbit/s
        let (h_auto, f_auto) = fit_shape(1500.0, 1080, false, "auto");
        let (h_smooth, f_smooth) = fit_shape(1500.0, 1080, false, "smooth");
        let (h_sharp, f_sharp) = fit_shape(1500.0, 1080, false, "sharp");
        assert_eq!((h_auto, f_auto), (540, Some(30)));
        assert_eq!(f_smooth, None, "smooth keeps the clip's own 60 fps");
        assert!(h_smooth <= h_auto);
        assert_eq!(f_sharp, Some(30));
        assert!(h_sharp > h_auto, "sharp keeps more of the picture");
        // over 65 fps still becomes 60 with smooth
        assert_eq!(fit_shape(3000.0, 1080, true, "smooth").1, Some(60));
        // never scaled up
        assert_eq!(fit_shape(50000.0, 720, false, "sharp").0, 720);
    }

    #[test]
    fn a_copy_made_for_another_choice_is_made_again() {
        assert_eq!(super::sig_with("a".into(), "auto"), "a", "copies made before stay good");
        assert_ne!(super::sig_with("a".into(), "smooth"), super::sig_with("a".into(), "sharp"));
    }

    /// the setting reaches the file: a 1080p60 clip squeezed to about 1,500 kbit/s comes out 540p at 60 fps with
    /// "smooth" and 720p at 30 fps with "sharp" (libx264, the encoder every PC has)
    #[test]
    fn the_choice_changes_the_copy() {
        use std::process::Command;
        let dir = std::env::temp_dir().join(format!("echo-fitshape-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let src = dir.join("src.mp4");
        let made = Command::new("ffmpeg").args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=1920x1080:rate=60:duration=4",
            "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p"]).arg(&src).status();
        if !made.is_ok_and(|s| s.success()) {
            eprintln!("no ffmpeg here - skipped");
            return;
        }
        let shape = |prefer: &str| -> (String, String) {
            let out = dir.join(format!("{prefer}.mp4"));
            let enc: [&[&str]; 1] = [&["-c:v", "libx264", "-preset", "veryfast"]];
            super::super::fit_to_size(&|| Command::new("ffmpeg"), &src, &dir.join(format!("{prefer}.tmp")), &out, 800_000, 4.0, 1080, false, &enc, &|_| None, prefer, &|_| {})
                .unwrap_or_else(|e| panic!("{prefer}: {e}"));
            let o = Command::new("ffprobe").args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=height,avg_frame_rate", "-of", "csv=p=0"])
                .arg(&out).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
            let mut it = o.split(',');
            (it.next().unwrap_or("").to_string(), it.next().unwrap_or("").to_string())
        };
        let smooth = shape("smooth");
        let sharp = shape("sharp");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(smooth, ("540".into(), "60/1".into()), "smooth keeps 60 fps");
        assert_eq!(sharp, ("720".into(), "30/1".into()), "sharp keeps more lines");
    }
}
