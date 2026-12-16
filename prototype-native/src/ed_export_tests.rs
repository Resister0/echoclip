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

/// how loud track `a` of a file is from `t` for `d` seconds (max dB; -91 = silence)
fn loud(f: &Path, a: u32, t: f64, d: f64) -> f64 {
    let o = Command::new(ff()).args(["-hide_banner", "-ss", &format!("{t:.2}"), "-t", &format!("{d:.2}"), "-i"]).arg(f)
        .args(["-map", &format!("0:a:{a}"), "-af", "volumedetect", "-f", "null", "-"]).output().unwrap();
    let s = String::from_utf8_lossy(&o.stderr).to_string();
    s.lines().find_map(|l| l.split("max_volume:").nth(1)).and_then(|v| v.trim().trim_end_matches("dB").trim().parse().ok()).unwrap_or(-91.0)
}

/// 7 Dec 2026 (GitHub #5): the export kept only the mix. Now a clip's separate tracks stay, cut like the video, with
/// their names; a row split off with U goes into its own track, and a muted row stays silent there.
#[test]
fn the_separate_tracks_stay_in_the_export_and_a_muted_row_stays_silent() {
    let dir = std::env::temp_dir().join(format!("echo-edtracks-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let c = dir.join("clip.mp4");
    let ok = Command::new(ff())
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "nullsrc=s=64x64:r=30:d=12,geq=lum=60:cb=128:cr=128"])
        .args(["-f", "lavfi", "-i", "sine=f=440:d=12:r=48000", "-f", "lavfi", "-i", "sine=f=1000:d=12:r=48000", "-f", "lavfi", "-i", "sine=f=2000:d=12:r=48000"])
        .args(["-map", "0:v", "-map", "1:a", "-map", "2:a", "-map", "3:a", "-c:v", "libx264", "-c:a", "aac", "-ac", "2"])
        .args(["-metadata:s:a:1", "handler_name=Game", "-metadata:s:a:2", "handler_name=Voice chat: Discord"])
        .arg(&c).status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        eprintln!("no ffmpeg here - skipped");
        return;
    }
    let mut e = Editor::new(c, "clip".into(), 12.0, 64, 64);
    e.tracks = 3;
    // A: 0-3 s with its sound; B: 5-8 s with its sound split off (U): track 1 on, track 2 (the voice) muted
    let mut b = e.p.segs[0].clone();
    (e.p.segs[0].start, e.p.segs[0].end, e.p.segs[0].at) = (0.0, 3.0, 0.0);
    (b.start, b.end, b.at) = (5.0, 8.0, 3.0);
    b.extra.insert("amute".into(), serde_json::json!(true));
    e.p.segs.push(b);
    // C: 9-11 s crossfading in from B; D: 1-2 s played backwards (the backwards copy has only the mix)
    let mut cc = e.p.segs[0].clone();
    (cc.start, cc.end, cc.at) = (9.0, 11.0, 6.0);
    cc.extra.insert("tr".into(), serde_json::json!("fade"));
    cc.extra.insert("td".into(), serde_json::json!(0.5));
    let mut d = e.p.segs[0].clone();
    (d.start, d.end, d.at) = (1.0, 2.0, 8.0);
    d.extra.insert("rev".into(), serde_json::json!(true));
    e.p.segs.push(cc);
    e.p.segs.push(d);
    let row = |track: u32, mute: bool| crate::editor::Aud { start: 5.0, end: 8.0, speed: 1.0, at: 3.0, vol: 1.0, mute, track, label: String::new(), fi: 0.0, fo: 0.0, extra: Default::default() };
    e.p.audio.push(row(1, false));
    e.p.audio.push(row(2, true));
    let out = export(&e, &dir);
    let probe = Command::new("ffprobe").args(["-v", "error", "-select_streams", "a", "-show_entries", "stream=index:stream_tags=handler_name:stream_disposition=default", "-of", "csv=p=0"]).arg(&out).output().unwrap();
    let streams = String::from_utf8_lossy(&probe.stdout).to_string();
    assert_eq!(streams.lines().count(), 3, "the mix + 2 tracks: {streams}");
    assert!(streams.contains("Voice chat: Discord"), "the track names come along: {streams}");
    assert_eq!(crate::ed_tracks::sound_tracks(&out), Some(3));
    let len = length(&out);
    assert!(len > 8.2 && len < 9.3, "length {len}");
    // piece A: every track has its sound; piece B: track 1 from its row, the muted voice row silent
    assert!(loud(&out, 1, 0.5, 2.0) > -30.0 && loud(&out, 2, 0.5, 2.0) > -30.0);
    assert!(loud(&out, 1, 3.5, 2.0) > -30.0, "track 1's row in piece B");
    assert!(loud(&out, 2, 3.5, 2.0) < -60.0, "a muted row is silent in its track too: {}", loud(&out, 2, 3.5, 2.0));
    // piece C after the crossfade has the voice again; the backwards piece D only has sound in the mix
    assert!(loud(&out, 2, 6.2, 0.8) > -30.0, "piece C: {}", loud(&out, 2, 6.2, 0.8));
    assert!(loud(&out, 2, len - 0.6, 0.5) < -60.0 && loud(&out, 0, len - 0.6, 0.5) > -30.0, "piece D");
    // a Discord-sized export stays one track
    assert_eq!(e.export_plan(&ff(), "dc").expect("plan").tracks, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 16 Dec 2026: a phone video stored on its side with a turn is sized as shown (upright), not as stored
#[test]
fn probe_swaps_size_for_a_rotated_video() {
    let dir = std::env::temp_dir().join(format!("echo-rot-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let (plain, rot) = (dir.join("plain.mp4"), dir.join("rot.mp4"));
    let made = Command::new(ff()).args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=1", "-c:v", "libx264"]).arg(&plain).status().is_ok_and(|s| s.success())
        && Command::new(ff()).args(["-v", "error", "-y", "-display_rotation", "90", "-i"]).arg(&plain).args(["-c", "copy"]).arg(&rot).status().is_ok_and(|s| s.success());
    if !made {
        return; // no ffmpeg (or one too old for -display_rotation) here
    }
    assert_eq!(crate::edrender::probe(&ff(), &plain).0, 320);
    let (w, h, ..) = crate::edrender::probe(&ff(), &rot);
    assert_eq!((w, h), (180, 320), "shown upright");
    let _ = std::fs::remove_dir_all(&dir);
}
