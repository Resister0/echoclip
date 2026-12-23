//! What a copy that has to fit a size (Copy for Discord, share links) gives up when its bitrate gets low: the picture's
//! height, the frame rate, or both. The Copy ▾ menu's two rows (21 Dec 2026, asked for by a player): Resolution
//! (Auto / 1080p / 720p / 480p = the most it may have) and Frame rate (Auto / 30 / 60). Auto / Auto is the balance
//! Echo always used. A frame rate picked by hand moves the resolution steps: 60 keeps the frame rate and lowers the
//! resolution sooner, 30 keeps more of the resolution. Settings `fit_res` / `fit_fps` (0 = Auto).

/// The two choices; 0 = Auto
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fit {
    pub res: u32,
    pub fps: u32,
}

impl Fit {
    /// from settings.json (`fit_res`, `fit_fps`); anything but the menu's values = Auto
    pub fn from_json(st: &serde_json::Value) -> Fit {
        let n = |k: &str| st.get(k).and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        Fit::new(n("fit_res"), n("fit_fps"))
    }

    pub fn new(res: u32, fps: u32) -> Fit {
        Fit { res: if [1080, 720, 480].contains(&res) { res } else { 0 }, fps: if [30, 60].contains(&fps) { fps } else { 0 } }
    }
}

/// (height to scale to, frame rate to cap at - None keeps the clip's own) for a video bitrate in kbit/s.
/// `h` = the clip's own height (never scaled up); `fast` = the clip is over 65 fps (copies keep at most 60 of those).
pub fn fit_shape(v_kbps: f64, h: u32, fast: bool, fit: Fit) -> (u32, Option<u32>) {
    let th = if fit.res > 0 {
        fit.res
    } else {
        // the kbit/s each height needs, highest first
        let steps: [f64; 4] = match fit.fps {
            60 => [12000.0, 6000.0, 2800.0, 1300.0],
            30 => [4000.0, 2000.0, 900.0, 400.0],
            _ => [8000.0, 4000.0, 1800.0, 800.0],
        };
        if v_kbps >= steps[0] { h } else if v_kbps >= steps[1] { 1080 } else if v_kbps >= steps[2] { 720 } else if v_kbps >= steps[3] { 540 } else { 360 }
    };
    let fps = match fit.fps {
        30 => Some(30),
        60 => fast.then_some(60),
        // under 1,800 kbit/s the copy plays at 30 fps
        _ => if v_kbps < 1800.0 { Some(30) } else if fast { Some(60) } else { None },
    };
    (th.min(h), fps)
}

/// a cached copy's signature with the choices in it (Auto / Auto = the signature as before, so old copies stay good)
pub fn sig_with(sig: String, fit: Fit) -> String {
    if fit == Fit::default() { sig } else { format!("{sig}|r{}f{}", fit.res, fit.fps) }
}

#[cfg(test)]
mod tests {
    use super::{fit_shape, Fit};

    const AUTO: Fit = Fit { res: 0, fps: 0 };

    #[test]
    fn auto_is_the_balance_from_before() {
        // the old table in fit_to_size, unchanged
        assert_eq!(fit_shape(9000.0, 1440, false, AUTO), (1440, None));
        assert_eq!(fit_shape(5000.0, 1440, true, AUTO), (1080, Some(60)));
        assert_eq!(fit_shape(2000.0, 1440, false, AUTO), (720, None));
        assert_eq!(fit_shape(1000.0, 1440, false, AUTO), (540, Some(30)));
        assert_eq!(fit_shape(500.0, 1440, false, AUTO), (360, Some(30)));
        assert_eq!(Fit::from_json(&serde_json::json!({})), AUTO, "no setting = Auto");
        assert_eq!(Fit::from_json(&serde_json::json!({"fit_res": 999, "fit_fps": 45})), AUTO, "only the menu's values");
    }

    #[test]
    fn the_chips_cap_resolution_and_frame_rate() {
        // a 60 fps 1080p clip squeezed to about 1,500 kbit/s
        assert_eq!(fit_shape(1500.0, 1080, false, AUTO), (540, Some(30)));
        assert_eq!(fit_shape(1500.0, 1080, false, Fit::new(0, 60)), (540, None), "60 fps keeps the clip's frame rate");
        assert_eq!(fit_shape(1500.0, 1080, false, Fit::new(0, 30)), (720, Some(30)), "30 fps keeps more of the picture");
        assert_eq!(fit_shape(1500.0, 1080, false, Fit::new(720, 60)), (720, None), "both picked: exactly that");
        assert_eq!(fit_shape(20000.0, 1080, false, Fit::new(480, 0)), (480, None), "Max 480p also when there's room");
        assert_eq!(fit_shape(20000.0, 1080, false, Fit::new(0, 30)), (1080, Some(30)), "30 fps also when there's room");
        // over 65 fps becomes 60; never scaled up
        assert_eq!(fit_shape(3000.0, 1080, true, Fit::new(0, 60)).1, Some(60));
        assert_eq!(fit_shape(50000.0, 720, false, Fit::new(1080, 0)).0, 720);
    }

    #[test]
    fn a_copy_made_for_other_choices_is_made_again() {
        assert_eq!(super::sig_with("a".into(), AUTO), "a", "copies made before stay good");
        assert_ne!(super::sig_with("a".into(), Fit::new(720, 0)), super::sig_with("a".into(), Fit::new(0, 60)));
    }

    /// the choices reach the file: a 1080p60 clip squeezed to about 1,500 kbit/s comes out 540p at 60 fps with
    /// 60 fps picked and 720p at 30 fps with 30 fps picked (libx264, the encoder every PC has)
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
        let shape = |name: &str, fit: Fit| -> (String, String) {
            let out = dir.join(format!("{name}.mp4"));
            let enc: [&[&str]; 1] = [&["-c:v", "libx264", "-preset", "veryfast"]];
            super::super::fit_to_size(&|| Command::new("ffmpeg"), &src, &dir.join(format!("{name}.tmp")), &out, 800_000, 4.0, 1080, false, &enc, &|_| None, fit, &|_| {})
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            let o = Command::new("ffprobe").args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=height,avg_frame_rate", "-of", "csv=p=0"])
                .arg(&out).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
            let mut it = o.split(',');
            (it.next().unwrap_or("").to_string(), it.next().unwrap_or("").to_string())
        };
        let smooth = shape("smooth", Fit::new(0, 60));
        let sharp = shape("sharp", Fit::new(0, 30));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(smooth, ("540".into(), "60/1".into()), "60 fps keeps the frame rate");
        assert_eq!(sharp, ("720".into(), "30/1".into()), "30 fps keeps more lines");
    }
}
