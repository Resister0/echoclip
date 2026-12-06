//! Real exports of edits that were never exported in a test before (6 Dec 2026): a crossfade between two pieces and a
//! piece played backwards. Each makes a small test clip with ffmpeg, exports through the same code as the Export button
//! and checks what comes out. Skipped where there's no ffmpeg.
use crate::editor::Editor;
use std::path::{Path, PathBuf};
use std::process::Command;

fn ff() -> PathBuf {
    PathBuf::from(if Path::new("/usr/local/bin/ffmpeg").exists() { "/usr/local/bin/ffmpeg" } else { "ffmpeg" })
}

/// a 20 s test clip whose picture gets brighter by 4 every second (Y = 4 t), with sound; None = no ffmpeg here
fn clip(dir: &Path) -> Option<PathBuf> {
    let _ = std::fs::create_dir_all(dir);
    let c = dir.join("clip.mp4");
    let ok = Command::new(ff())
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "nullsrc=s=64x64:r=30:d=20,geq=lum='4*T':cb=128:cr=128",
            "-f", "lavfi", "-i", "sine=f=440:d=20:r=48000", "-c:v", "libx264", "-g", "60", "-c:a", "aac", "-ac", "2"])
        .arg(&c).status().map(|s| s.success()).unwrap_or(false);
    ok.then_some(c)
}

/// the picture's brightness at t seconds of a file
fn y_at(f: &Path, t: f64) -> f64 {
    let o = Command::new(ff()).args(["-hide_banner", "-ss", &format!("{t:.2}"), "-i"]).arg(f)
        .args(["-frames:v", "1", "-vf", "signalstats,metadata=print:key=lavfi.signalstats.YAVG", "-f", "null", "-"]).output().unwrap();
    let s = String::from_utf8_lossy(&o.stderr).to_string();
    s.lines().find_map(|l| l.split("YAVG=").nth(1)).and_then(|v| v.trim().parse().ok()).unwrap_or_else(|| panic!("{s}"))
}

fn length(f: &Path) -> f64 {
    let d = Command::new("ffprobe").args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"]).arg(f).output().unwrap();
    String::from_utf8_lossy(&d.stdout).trim().parse().unwrap_or(0.0)
}

fn export(e: &Editor, dir: &Path) -> PathBuf {
    let mut plan = e.export_plan(&ff(), "").expect("plan");
    plan.out = dir.join("out.mp4");
    crate::edrender::run_export(&plan, &|_| {}, &|l| eprintln!("{l}")).expect("export")
}

#[test]
fn a_crossfade_and_a_backwards_piece_export() {
    let dir = std::env::temp_dir().join(format!("echo-edexp-{}", std::process::id()));
    let Some(c) = clip(&dir) else {
        eprintln!("no ffmpeg here - skipped");
        return;
    };
    let mut e = Editor::new(c, "clip".into(), 20.0, 64, 64);
    // A: 0-3 s of the clip; B: 5-8 s with a 0.5 s crossfade from A; C: 12-15 s played backwards
    let mut b = e.p.segs[0].clone();
    let mut r = e.p.segs[0].clone();
    (e.p.segs[0].start, e.p.segs[0].end, e.p.segs[0].at) = (0.0, 3.0, 0.0);
    (b.start, b.end, b.at) = (5.0, 8.0, 3.0);
    b.extra.insert("tr".into(), serde_json::json!("fade"));
    b.extra.insert("td".into(), serde_json::json!(0.5));
    (r.start, r.end, r.at) = (12.0, 15.0, 6.0);
    r.extra.insert("rev".into(), serde_json::json!(true));
    e.p.segs.push(b);
    e.p.segs.push(r);
    let total = e.total();
    let out = export(&e, &dir);
    let len = length(&out);
    // a crossfade may overlap the two pieces by its length; anything else is a broken graph
    assert!(len > total - 0.75 && len < total + 0.25, "length {len}, timeline {total}");
    // the backwards piece: its picture gets darker as it plays (source 15 s -> 12 s, Y 60 -> 48)
    let (early, late) = (y_at(&out, len - 2.6), y_at(&out, len - 0.4));
    assert!(early > late + 4.0, "backwards piece should darken: {early} then {late}");
    // piece A at the start: dark (source ~0.5 s, Y ~2 plus limited range)
    assert!(y_at(&out, 0.5) < 30.0);
    let _ = std::fs::remove_dir_all(&dir);
}
