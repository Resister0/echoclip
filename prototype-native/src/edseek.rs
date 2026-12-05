//! Where an export starts reading the clip. ffmpeg jumps there (-ss before the clip) instead of decoding everything
//! from the start: a cut 7 min into a 10 min 1440p 120 fps Record sat at 0 % for half a minute while ffmpeg threw
//! away the first 53,000 frames (5 Dec 2026). The export graph then counts the clip's times from this point.

use crate::editor::Editor;

/// a little before the earliest bit used, so the first frame is always there
const MARGIN: f64 = 2.0;
/// near the start the jump saves nothing worth having: those exports stay exactly as they were
const MIN_JUMP: f64 = 10.0;

/// whole seconds (so the times in the graph stay exact), 0 = read from the start
pub fn seek_for(starts: impl Iterator<Item = f64>) -> f64 {
    let first = starts.filter(|t| t.is_finite()).fold(f64::INFINITY, f64::min);
    if !first.is_finite() {
        return 0.0;
    }
    let s = (first - MARGIN).floor();
    if s < MIN_JUMP { 0.0 } else { s }
}

impl Editor {
    /// the jump for the export's first input (the clip itself): every piece, layer and sound that reads from it counts.
    /// Pieces from other files read their own input and don't count.
    pub fn export_seek(&self) -> f64 {
        let segs = self.p.segs.iter().filter(|s| s.src().is_none() && s.end - s.start >= 0.05).map(|s| s.start);
        let ovs = self.p.over.iter().filter(|o| o.src().is_none() && o.end - o.start >= 0.05).map(|o| o.start);
        let auds = self.p.audio.iter().filter(|a| !a.other_file() && a.end - a.start >= 0.05).map(|a| a.start);
        seek_for(segs.chain(ovs).chain(auds))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_late_in_a_long_clip_jumps() {
        assert_eq!(seek_for([446.89].into_iter()), 444.0);
        // the earliest piece decides
        assert_eq!(seek_for([300.0, 120.5, 446.0].into_iter()), 118.0);
    }

    #[test]
    fn near_the_start_nothing_changes() {
        assert_eq!(seek_for([0.0].into_iter()), 0.0);
        assert_eq!(seek_for([11.9].into_iter()), 0.0);
        assert_eq!(seek_for([12.0].into_iter()), 10.0);
        assert_eq!(seek_for(std::iter::empty()), 0.0);
        assert_eq!(seek_for([f64::NAN].into_iter()), 0.0);
    }

    /// a real export of two pieces late in a 60 s clip: the right pictures and the right length come out
    #[test]
    fn export_after_the_jump_shows_the_right_moment() {
        use std::path::{Path, PathBuf};
        let ff = PathBuf::from(if Path::new("/usr/local/bin/ffmpeg").exists() { "/usr/local/bin/ffmpeg" } else { "ffmpeg" });
        let dir = std::env::temp_dir().join(format!("echo-seek-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let clip = dir.join("clip.mp4");
        // the picture gets brighter by 4 every second (Y = 4 t), so a frame's brightness says when it's from
        let ok = std::process::Command::new(&ff)
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "nullsrc=s=64x64:r=30:d=60,geq=lum='4*T':cb=128:cr=128",
                "-f", "lavfi", "-i", "sine=f=440:d=60:r=48000", "-c:v", "libx264", "-g", "300", "-c:a", "aac", "-ac", "2"])
            .arg(&clip).status().map(|s| s.success()).unwrap_or(false);
        if !ok {
            eprintln!("no ffmpeg here - skipped");
            return;
        }
        let mut e = Editor::new(clip.clone(), "clip".into(), 60.0, 64, 64);
        let mut second = e.p.segs[0].clone();
        (e.p.segs[0].start, e.p.segs[0].end, e.p.segs[0].at) = (40.0, 42.0, 0.0);
        (second.start, second.end, second.at) = (30.0, 31.0, 2.0);
        e.p.segs.push(second);
        assert_eq!(e.export_seek(), 28.0);
        let mut plan = e.export_plan(&ff, "").unwrap();
        plan.out = dir.join("out.mp4");
        let out = crate::edrender::run_export(&plan, &|_| {}, &|l| eprintln!("{l}")).expect("export");
        // brightness at 0.5 s (from 40.5 s: ~162) and at 2.5 s (from 30.5 s: ~122); limited range moves it a little
        let y = |t: &str| -> f64 {
            let o = std::process::Command::new(&ff).args(["-hide_banner", "-ss", t, "-i"]).arg(&out)
                .args(["-frames:v", "1", "-vf", "signalstats,metadata=print:key=lavfi.signalstats.YAVG", "-f", "null", "-"]).output().unwrap();
            let s = String::from_utf8_lossy(&o.stderr).to_string();
            s.lines().find_map(|l| l.split("YAVG=").nth(1)).and_then(|v| v.trim().parse().ok()).unwrap_or_else(|| panic!("{s}"))
        };
        let (a, b) = (y("0.5"), y("2.5"));
        assert!((a - 162.0).abs() < 12.0, "first piece Y {a}");
        assert!((b - 122.0).abs() < 12.0, "second piece Y {b}");
        let d = std::process::Command::new("ffprobe").args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"]).arg(&out).output().unwrap();
        let d: f64 = String::from_utf8_lossy(&d.stdout).trim().parse().unwrap();
        assert!((d - 3.0).abs() < 0.15, "length {d}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
