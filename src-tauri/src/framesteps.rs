//! How evenly a clip's frames come, for the log: frames a second, steps twice the normal length (a frame missing) and
//! steps under half of it (two frames at almost the same time). Written after each save, after each Discord copy and
//! for the newest clip in "Send log", so a clip that plays in jerks shows where frames went missing without anyone
//! sending the file (Dec 2026: an RX 580 and an RTX 4060 both had clips with about 50 of 60 frames a second).
//! Tests run everywhere.

use std::path::Path;
use std::process::{Command, Stdio};

/// Reads the first `secs` seconds of the clip's video packets (no decoding) with ffmpeg's framecrc output.
pub fn clip_timing(mut ff: Command, clip: &Path, secs: u32) -> Option<String> {
    let out = ff.args(["-hide_banner", "-loglevel", "error", "-t", &secs.to_string(), "-i"]).arg(clip)
        .args(["-map", "0:v:0", "-c", "copy", "-f", "framecrc", "-"])
        .stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    steps_text(&String::from_utf8_lossy(&out.stdout))
}

/// From framecrc lines ("#tb 0: 1/90000", then "0, dts, pts, duration, size, crc"). The normal step is the most common
/// one, so a 30, 60 or 144 fps clip all work without being told.
pub fn steps_text(crc: &str) -> Option<String> {
    let tb = crc.lines().find_map(|l| l.strip_prefix("#tb 0: ")).and_then(|t| {
        let (n, d) = t.trim().split_once('/')?;
        Some(n.parse::<f64>().ok()? / d.parse::<f64>().ok()?)
    })?;
    let mut pts: Vec<f64> = crc.lines().filter(|l| l.starts_with("0,"))
        .filter_map(|l| l.split(',').nth(2)?.trim().parse::<f64>().ok()).map(|p| p * tb).collect();
    pts.sort_by(|a, b| a.total_cmp(b));
    if pts.len() < 10 {
        return None;
    }
    let steps: Vec<f64> = pts.windows(2).map(|w| w[1] - w[0]).collect();
    // the most common step, in whole tenths of a millisecond
    let mut tenths: Vec<i64> = steps.iter().map(|s| (s * 10000.0).round() as i64).filter(|&t| t > 0).collect();
    tenths.sort();
    let (mut d, mut best, mut i) = (0i64, 0usize, 0usize);
    while i < tenths.len() {
        let j = tenths[i..].iter().take_while(|&&t| t == tenths[i]).count();
        if j > best {
            (d, best) = (tenths[i], j);
        }
        i += j;
    }
    let d = d as f64 / 10000.0;
    if d <= 0.0 {
        return None;
    }
    let span = pts[pts.len() - 1] - pts[0];
    let long = steps.iter().filter(|&&s| s > d * 1.5).count();
    let short = steps.iter().filter(|&&s| s < d * 0.5).count();
    let longest = steps.iter().cloned().fold(0.0, f64::max);
    Some(format!("first {:.0} s: {} frames ({:.1}/s, normal step {:.1} ms), {long} long steps, {short} short, longest {:.0} ms",
        span, pts.len(), (pts.len() - 1) as f64 / span.max(0.001), d * 1000.0, longest * 1000.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crc(steps: &[i64]) -> String {
        let mut s = String::from("#tb 0: 1/90000\n");
        let mut p = 0;
        s += "0, 0, 0, 1500, 100, 0x0\n";
        for st in steps {
            p += st;
            s += &format!("0, {p}, {p}, 1500, 100, 0x0\n");
        }
        s
    }

    #[test]
    fn counts_missing_and_doubled_frames() {
        // 60 fps at 1/90000 = 1500 ticks; one frame missing (3000), two at once (100 then 2900)
        let mut st = vec![1500; 20];
        st[5] = 3000;
        st[9] = 100;
        st[10] = 2900;
        let t = steps_text(&crc(&st)).unwrap();
        assert!(t.contains("21 frames") && t.contains("normal step 16.7 ms") && t.contains("2 long steps, 1 short"), "{t}");
        assert!(t.contains("longest 33 ms"), "{t}");
    }

    #[test]
    fn works_out_the_frame_rate_and_needs_frames() {
        assert!(steps_text(&crc(&[750; 30])).unwrap().contains("normal step 8.3 ms), 0 long steps, 0 short"));
        assert!(steps_text("#tb 0: 1/90000\n").is_none());
        assert!(steps_text("0, 0, 0, 1, 1, 0x0\n").is_none());
    }

    #[test]
    fn reads_a_real_file_when_ffmpeg_is_there() {
        let dir = std::env::temp_dir().join(format!("echo-steps-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join("c.mp4");
        let ok = Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=160x90:r=60:d=2", "-c:v", "libx264", "-preset", "ultrafast"])
            .arg(&f).status().is_ok_and(|s| s.success());
        if ok {
            let t = clip_timing(Command::new("ffmpeg"), &f, 20).unwrap();
            assert!(t.contains("120 frames") && t.contains("0 long steps, 0 short"), "{t}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
