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
    assert_eq!(crate::trim_join::tests::shown_names(&out)[1..], ["Game", "Voice chat: Discord"], "what VLC shows");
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

/// the mean colour (Y, U, V) of a part of a file's picture at `t` seconds
fn colour(f: &Path, t: f64, (x, y, w, h): (u32, u32, u32, u32)) -> [f64; 3] {
    let o = Command::new(ff()).args(["-hide_banner", "-ss", &format!("{t:.2}"), "-i"]).arg(f)
        .args(["-frames:v", "1", "-vf", &format!("crop={w}:{h}:{x}:{y},signalstats,metadata=print"), "-f", "null", "-"]).output().unwrap();
    let s = String::from_utf8_lossy(&o.stderr).to_string();
    ["YAVG=", "UAVG=", "VAVG="].map(|k| s.lines().find_map(|l| l.split(k).nth(1)).and_then(|v| v.trim().parse().ok()).unwrap_or_else(|| panic!("{s}")))
}

/// 9:16 with the webcam on top: a red webcam at the bottom left of a grey clip comes out as the top part, edge to edge,
/// with only the game below; a zoom doesn't move it, and a colour box on it stays on it
#[test]
fn the_webcam_comes_out_on_top_of_the_game() {
    let dir = std::env::temp_dir().join(format!("echo-edcam-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let c = dir.join("clip.mp4");
    // the webcam: 160 x 90 at 0, 270 of 640 x 360; the right half of the game is a bit brighter
    let ok = Command::new(ff()).args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i",
        "color=c=0x606060:s=640x360:r=30:d=4,drawbox=x=320:y=0:w=320:h=360:color=0xA0A0A0:t=fill,drawbox=x=0:y=270:w=160:h=90:color=red:t=fill", "-c:v", "libx264"])
        .arg(&c).status().is_ok_and(|s| s.success());
    if !ok { return; } // no ffmpeg here
    let mut e = Editor::new(c, "clip".into(), 4.0, 640, 360);
    e.tracks = 0;
    e.p.vertical = Some(0.5);
    e.set_cam(crate::ed_cam::Cam { on: true, x: 0.0, y: 0.75, w: 0.25, h: 0.25 });
    let red = |v: [f64; 3]| v[2] > 200.0;
    let grey = |v: [f64; 3]| (v[1] - 128.0).abs() < 4.0 && (v[2] - 128.0).abs() < 4.0;
    for (preset, w, h) in [("", 202, 360), ("tt", 1080, 1920), ("yt", 608, 1080)] {
        let mut plan = e.export_plan(&ff(), preset).expect("plan");
        plan.out = dir.join("out.mp4");
        let out = crate::edrender::run_export(&plan, &|_| {}, &|l| eprintln!("{l}")).expect("export");
        assert_eq!(crate::edrender::probe(&ff(), &out).0, w, "{preset}");
        assert_eq!(crate::edrender::probe(&ff(), &out).1, h, "{preset}");
        let top = (h as f64 * 0.3164) as u32;
        assert!(red(colour(&out, 1.0, (0, 0, w, top / 2 * 2 - 4))), "{preset}: the webcam fills the top");
        let low = colour(&out, 1.0, (0, top + 6, w, h - top - 6));
        assert!(grey(low), "{preset}: only the game below, {low:?}");
        // the frame's middle is the clip's middle: darker left, brighter right
        assert!(colour(&out, 1.0, (w / 2 + 8, h / 2, w / 4, 40))[0] > colour(&out, 1.0, (w / 8, h / 2, w / 4, 40))[0] + 40.0);
    }
    // a zoom onto the bright right side, and a blue box over the webcam's left half
    let bx = |v: serde_json::Value| crate::editor::BoxFx::from_json(&v);
    e.p.boxes.push(bx(serde_json::json!({"kind": "zoom", "start": 0.0, "end": 4.0, "x": 0.8, "y": 0.5, "w": 0.4, "h": 0.4})));
    e.p.boxes.push(bx(serde_json::json!({"kind": "color", "color": "#0000FF", "opacity": 1.0, "start": 0.0, "end": 4.0, "x": 0.0625, "y": 0.875, "w": 0.125, "h": 0.25})));
    let out = export(&e, &dir);
    assert!(colour(&out, 2.0, (0, 0, 96, 100))[1] > 200.0, "the box is on the webcam");
    assert!(red(colour(&out, 2.0, (106, 0, 96, 100))), "the webcam isn't zoomed");
    assert!(colour(&out, 2.0, (4, 200, 60, 60))[0] > 140.0, "the game is: its bright side fills the frame");
    let _ = std::fs::remove_dir_all(&dir);
}

/// a test video in one colour
fn plain(dir: &Path, name: &str, col: &str, size: &str, fps: u32, dur: u32, sound: bool) -> Option<PathBuf> {
    let c = dir.join(name);
    let mut cmd = Command::new(ff());
    cmd.args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", &format!("color=c={col}:s={size}:r={fps}:d={dur}")]);
    if sound { cmd.args(["-f", "lavfi", "-i", &format!("sine=f=500:d={dur}:r=44100"), "-c:a", "aac"]); }
    cmd.args(["-c:v", "libx264", "-pix_fmt", "yuv420p"]).arg(&c).status().is_ok_and(|s| s.success()).then_some(c)
}

/// Quick montage: clips of another size, shape, frame rate and without sound become one video in the first clip's size,
/// six seconds each with a fade between
#[test]
fn a_montage_of_different_clips_exports() {
    let dir = std::env::temp_dir().join(format!("echo-edmont-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let made = (plain(&dir, "a.mp4", "red", "640x360", 30, 12, true), plain(&dir, "b.mp4", "green", "360x640", 60, 9, false), plain(&dir, "c.mp4", "blue", "320x320", 24, 4, true));
    let (Some(a), Some(b), Some(c)) = made else { return }; // no ffmpeg here
    let want = vec![(a.clone(), vec![(3.0, "kill".to_string())]), (b, vec![]), (c, vec![]), (dir.join("gone.mp4"), vec![])];
    let pieces = crate::ed_montage::read(&ff(), want);
    assert_eq!(pieces.len(), 3, "a file that can't be read is left out");
    let mut e = Editor::new(a, "a".into(), 12.0, 640, 360);
    e.src_fps = 30;
    assert_eq!(crate::ed_montage::fill(&mut e, &pieces), 3);
    assert!((e.total() - 16.0).abs() < 0.2, "{}", e.total());
    let out = export(&e, &dir);
    assert!((length(&out) - 16.0).abs() < 0.3, "{}", length(&out));
    let p = crate::edrender::probe(&ff(), &out);
    assert_eq!((p.0, p.1, p.2), (640, 360, true));
    let mid = (300, 160, 40, 40);
    let is = |t: f64| { let v = colour(&out, t, mid); if v[2] > 220.0 { "red" } else if v[1] > 220.0 { "blue" } else if v[1] < 115.0 && v[2] < 100.0 { "green" } else { "mixed" } };
    for (t, want) in [(3.0, "red"), (5.9, "red"), (6.2, "mixed"), (6.6, "green"), (11.8, "green"), (12.6, "blue"), (15.6, "blue")] {
        assert_eq!(is(t), want, "{t} s: {:?}", colour(&out, t, mid));
    }
    // upright and square clips stand in the middle with black beside them
    assert!(colour(&out, 9.0, (10, 100, 60, 60))[0] < 20.0 && colour(&out, 14.0, (10, 100, 60, 60))[0] < 20.0);
    assert!(loud(&out, 0, 1.0, 3.0) > -30.0 && loud(&out, 0, 7.0, 4.0) < -60.0 && loud(&out, 0, 13.0, 2.0) > -30.0, "sound where the clip has some");
    let _ = std::fs::remove_dir_all(&dir);
}

/// a piece with its own place for the 9:16 frame: the export shows that part, and glides there over the fade
#[test]
fn a_piece_shows_its_own_part_of_the_picture() {
    let dir = std::env::temp_dir().join(format!("echo-edplace-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let c = dir.join("clip.mp4");
    // the picture gets brighter from left to right: how bright the export is says where the frame stood
    let ok = Command::new(ff()).args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "nullsrc=s=640x360:r=30:d=12,geq=lum='30+X*180/640':cb=128:cr=128", "-c:v", "libx264", "-qp", "8"])
        .arg(&c).status().is_ok_and(|s| s.success());
    if !ok { return; } // no ffmpeg here
    let mut e = Editor::new(c, "clip".into(), 12.0, 640, 360);
    e.tracks = 0;
    e.p.vertical = Some(0.5);
    let mut b = e.p.segs[0].clone();
    (e.p.segs[0].start, e.p.segs[0].end) = (0.0, 4.0);
    (b.start, b.end, b.at) = (4.0, 8.0, 4.0);
    b.extra = serde_json::json!({"vx": 0.7, "tr": "fade", "td": 1.0}).as_object().cloned().unwrap();
    let mut d = e.p.segs[0].clone();
    (d.start, d.end, d.at) = (8.0, 12.0, 8.0);
    e.p.segs.extend([b, d]);
    let bright = |x: f64| 30.0 + x * 180.0;
    for cam in [false, true] {
        if cam { e.set_cam(crate::ed_cam::Cam { on: true, x: 0.0, y: 0.0, w: 0.25, h: 0.25 }); }
        let out = export(&e, &dir);
        for (t, x) in [(2.0, 0.5), (4.5, 0.6), (6.0, 0.7), (7.9, 0.7), (8.1, 0.5), (11.0, 0.5)] {
            let got = colour(&out, t, (20, 140, 160, 200))[0];
            // the middle 160 of the 202 pixels, so the same middle as the frame
            assert!((got - bright(x)).abs() < 5.0, "webcam {cam}, {t} s: {got}, want {}", bright(x));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 23 Dec 2026: Windows starts no command longer than 32,767 characters, so an edit with many cuts never exported there
#[test]
fn an_edit_with_very_many_cuts_exports() {
    let dir = std::env::temp_dir().join(format!("echo-edmany-{}", std::process::id()));
    let Some(c) = clip(&dir) else { return };
    let mut e = Editor::new(c.clone(), "clip".into(), 20.0, 64, 64);
    let one = e.p.segs[0].clone();
    e.p.segs = (0..190).map(|i| {
        let mut s = one.clone();
        (s.start, s.end, s.at) = (i as f64 * 0.1, i as f64 * 0.1 + 0.1, i as f64 * 0.1);
        s
    }).collect();
    let mut plan = e.export_plan(&ff(), "").expect("plan");
    plan.out = dir.join("many.mp4");
    assert!(plan.graph_plain.0.len() > 16_000, "{}", plan.graph_plain.0.len());
    let out = crate::edrender::run_export(&plan, &|_| {}, &|l| eprintln!("{l}")).expect("export");
    assert!((length(&out) - 19.0).abs() < 0.3, "{}", length(&out));
    assert!(!plan.out.with_extension("graph.tmp").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// a video from another program can have an odd size; H.264 can't
#[test]
fn an_odd_size_exports() {
    let dir = std::env::temp_dir().join(format!("echo-edodd-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let c = dir.join("odd.mp4");
    let made = Command::new(ff()).args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=641x361:r=30:d=2,format=yuv444p", "-f", "lavfi", "-i", "sine=d=2:r=48000", "-c:v", "libx264", "-preset", "ultrafast"]).arg(&c).status().is_ok_and(|s| s.success());
    if !made {
        return;
    }
    let e = Editor::new(c, "odd".into(), 2.0, 641, 361);
    let out = export(&e, &dir);
    let o = Command::new("ffprobe").args(["-v", "error", "-select_streams", "v", "-show_entries", "stream=width,height", "-of", "csv=p=0"]).arg(&out).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "640,360");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cutting_a_freeze_frame_keeps_one_transition() {
    let mut e = Editor::new("/nowhere/clip.mp4".into(), "clip".into(), 20.0, 64, 64);
    e.t = 4.0;
    e.freeze_frame().unwrap();
    let i = e.p.segs.iter().position(|s| s.freeze()).unwrap();
    e.p.segs[i].extra.insert("tr".into(), serde_json::json!({ "type": "black" }));
    e.t = e.p.segs[i].at + 1.0;
    e.split().unwrap();
    let tr: Vec<bool> = e.p.segs.iter().filter(|s| s.freeze()).map(|s| s.extra.contains_key("tr")).collect();
    assert_eq!(tr, [true, false], "a second dip to black came in the middle of the picture");
}

#[test]
fn a_piece_moved_back_and_a_layer_show_their_own_moment() {
    let dir = std::env::temp_dir().join(format!("echo-edback-{}", std::process::id()));
    let Some(c) = clip(&dir) else {
        eprintln!("no ffmpeg here - skipped");
        return;
    };
    let mut e = Editor::new(c, "clip".into(), 20.0, 64, 64);
    // 14-17 s, then 2-5 s, then 17-19 s; over the first one from 1 to 2 s the clip's 8-9 s, as big as the picture
    let (mut b, mut d) = (e.p.segs[0].clone(), e.p.segs[0].clone());
    (e.p.segs[0].start, e.p.segs[0].end, e.p.segs[0].at) = (14.0, 17.0, 0.0);
    (b.start, b.end, b.at) = (2.0, 5.0, 3.0);
    (d.start, d.end, d.at) = (17.0, 19.0, 6.0);
    e.p.segs.extend([b, d]);
    e.p.over.push(crate::editor::Ovl::from_json(&serde_json::json!({ "start": 8.0, "end": 9.0, "at": 1.0, "x": 0.5, "y": 0.5, "scale": 1.0 })));
    let plan = e.export_plan(&ff(), "").expect("plan");
    assert_eq!(plan.inputs.len(), 2, "the piece that goes back and the layer read for themselves");
    let out = export(&e, &dir);
    // Y = 4 t of the clip
    for (at, t) in [(0.5, 14.5), (1.5, 8.5), (2.5, 16.5), (3.5, 2.5), (5.5, 4.5), (7.0, 18.0)] {
        let y = y_at(&out, at);
        assert!((y - 4.0 * t).abs() < 8.0, "at {at} s the clip's {t} s belongs: brightness {y}, not {}", 4.0 * t);
    }
    assert!((length(&out) - 8.0).abs() < 0.15, "{}", length(&out));
    assert!(loud(&out, 0, 3.2, 2.5) > -40.0, "the moved piece has its sound");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The two halves of a 50 s clip swapped, 720p at 60 fps: the graph alone took 2.2 GB, the whole export now 0.5. By hand and alone, it looks at the biggest ffmpeg so far:
/// cargo test swapped_halves -- --ignored
#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn swapped_halves_need_little_memory() {
    let dir = std::env::temp_dir().join(format!("echo-edswap-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let c = dir.join("clip.mp4");
    let ok = Command::new(ff()).args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=1280x720:r=60:d=50", "-f", "lavfi", "-i", "sine=d=50:r=48000",
        "-c:v", "libx264", "-preset", "ultrafast", "-threads", "2", "-g", "60", "-c:a", "aac"]).arg(&c).status().unwrap().success();
    assert!(ok);
    let mut e = Editor::new(c, "clip".into(), 50.0, 1280, 720);
    let mut b = e.p.segs[0].clone();
    (e.p.segs[0].start, e.p.segs[0].end, e.p.segs[0].at) = (25.0, 50.0, 0.0);
    (b.start, b.end, b.at) = (0.0, 25.0, 25.0);
    e.p.segs.push(b);
    let out = export(&e, &dir);
    assert!((length(&out) - 50.0).abs() < 0.2);
    // SAFETY: getrusage only fills the struct it's handed.
    let kb = unsafe { let mut r: libc::rusage = std::mem::zeroed(); libc::getrusage(libc::RUSAGE_CHILDREN, &mut r); r.ru_maxrss };
    eprintln!("ffmpeg's peak: {} MB", kb / 1024);
    assert!(kb < 900 * 1024, "{} MB", kb / 1024);
    let _ = std::fs::remove_dir_all(&dir);
}

/// "Stretch to 16:9": a 4:3 clip fills the wider picture (no black bars), a layer made of the same clip is stretched with it, a
/// piece from another file keeps its own shape, and 9:16 is cut out of the stretched picture
#[test]
fn a_stretched_clip_fills_16_by_9() {
    let dir = std::env::temp_dir().join(format!("echo-edstretch-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let c = dir.join("clip.mp4");
    // grey, its middle half (160 to 480 of 640) bright
    let ok = Command::new(ff()).args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i",
        "color=c=0x606060:s=640x480:r=30:d=4,drawbox=x=160:y=0:w=320:h=480:color=0xC0C0C0:t=fill", "-c:v", "libx264", "-pix_fmt", "yuv420p"])
        .arg(&c).status().is_ok_and(|s| s.success());
    if !ok { return; } // no ffmpeg here
    let mut e = Editor::new(c, "clip".into(), 4.0, 640, 480);
    e.tracks = 0;
    let size = |f: &Path| { let p = crate::edrender::probe(&ff(), f); (p.0, p.1) };
    let y = |f: &Path, t: f64, x: u32| colour(f, t, (x, 200, 16, 40))[0];
    assert_eq!(size(&export(&e, &dir)), (640, 480), "off: as it was");
    e.set_stretch(true);
    let out = export(&e, &dir);
    assert_eq!(size(&out), (854, 480));
    let (dark, bright) = (y(&out, 1.0, 4), y(&out, 1.0, 420));
    assert!(dark > 60.0 && bright > dark + 60.0, "no black bar at the edge: {dark}, middle {bright}");
    // the bright part still starts at a quarter of the width
    assert!((y(&out, 1.0, 190) - dark).abs() < 6.0 && (y(&out, 1.0, 220) - bright).abs() < 6.0);
    // the same clip as a small layer in the left top corner: 214 x 120, its bright part from 53 to 160
    e.p.over.push(crate::editor::Ovl::from_json(&serde_json::json!({"start": 0.0, "end": 4.0, "at": 0.0, "x": 0.125, "y": 0.125, "scale": 0.25, "speed": 1.0, "row": 1})));
    let out = export(&e, &dir);
    assert!(colour(&out, 1.0, (96, 40, 16, 40))[0] > dark + 60.0, "the layer's middle");
    assert!((colour(&out, 1.0, (180, 100, 16, 16))[0] - dark).abs() < 8.0 && colour(&out, 1.0, (96, 104, 16, 12))[0] > dark + 60.0, "it is as high as a 16:9 one");
    e.p.over.clear();
    // 9:16 of the stretched picture's middle: 270 wide, all of it bright
    e.p.vertical = Some(0.5);
    let out = export(&e, &dir);
    assert_eq!(size(&out), (270, 480));
    assert!(y(&out, 1.0, 2) > dark + 60.0 && y(&out, 1.0, 250) > dark + 60.0);
    // a square at its left side: 480 of 854 wide, dark up to 214
    e.choose_shape("1:1");
    e.set_place(0.0);
    let out = export(&e, &dir);
    assert_eq!(size(&out), (480, 480));
    assert!((y(&out, 1.0, 190) - dark).abs() < 6.0 && y(&out, 1.0, 220) > dark + 60.0);
    e.choose_shape("");
    // another file's piece (upright, white): black beside it, not stretched
    let Some(o) = plain(&dir, "tall.mp4", "white", "240x480", 30, 2, false) else { return };
    let mut g = e.p.segs[0].clone();
    (g.start, g.end, g.at) = (0.0, 2.0, 4.0);
    g.extra.insert("src".into(), serde_json::json!(o.to_string_lossy()));
    e.srcs.insert(o.to_string_lossy().to_string(), (false, 2.0));
    e.p.segs.push(g);
    let out = export(&e, &dir);
    assert_eq!(size(&out), (854, 480));
    assert!(y(&out, 5.0, 100) < 24.0 && y(&out, 5.0, 420) > 200.0 && y(&out, 5.0, 580) < 24.0, "its own shape");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 1 Jan 2027: a square, a shape taller and one wider than the clip: the right size, and the part where the frame stands
#[test]
fn every_shape_comes_out_with_the_right_part() {
    let dir = std::env::temp_dir().join(format!("echo-edshape-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let c = dir.join("clip.mp4");
    // brighter to the right and to the bottom: the middle of an export says where the frame stood
    let ok = Command::new(ff()).args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "nullsrc=s=640x360:r=30:d=2,geq=lum='30+X*100/640+Y*100/360':cb=128:cr=128", "-c:v", "libx264", "-qp", "8"])
        .arg(&c).status().is_ok_and(|s| s.success());
    if !ok { return; } // no ffmpeg here
    let mut e = Editor::new(c, "clip".into(), 2.0, 640, 360);
    e.tracks = 0;
    // the shape, the frame's place, the preset, the size, and the middle of the part (shares of the picture)
    for (shape, place, preset, size, (x, y)) in [
        ("1:1", 0.5, "", (360, 360), (0.5, 0.5)), ("1:1", 1.0, "", (360, 360), (0.71875, 0.5)), ("4:5", 0.0, "", (288, 360), (0.225, 0.5)),
        ("21:9", 0.0, "", (640, 274), (0.5, 0.3806)), ("21:9", 1.0, "", (640, 274), (0.5, 0.6194)), ("1:1", 0.5, "yt", (1080, 1080), (0.5, 0.5)),
        ("21:9", 0.5, "yt", (1920, 822), (0.5, 0.5)), ("21:9", 0.0, "tt", (1080, 1920), (0.5, 0.5)),
    ] {
        e.p.vertical = None;
        e.choose_shape(shape);
        e.set_place(place);
        let mut plan = e.export_plan(&ff(), preset).expect("plan");
        plan.out = dir.join("out.mp4");
        let out = crate::edrender::run_export(&plan, &|_| {}, &|l| eprintln!("{l}")).expect("export");
        let p = crate::edrender::probe(&ff(), &out);
        // an upscale keeps the shape to two pixels
        assert!((p.0 as i64 - size.0).abs() <= 4 && (p.1 as i64 - size.1).abs() <= 2, "{shape} {preset}: {}x{}", p.0, p.1);
        let got = colour(&out, 1.0, (p.0 / 2 - 10, p.1 / 2 - 10, 20, 20))[0];
        let want = 30.0 + x * 100.0 + y * 100.0;
        assert!((got - want).abs() < 3.0, "{shape} at {place} {preset}: {got}, want {want}");
    }
    // the same clip standing up: 16:9 out of it is as big for YouTube as any other 16:9
    let up = dir.join("up.mp4");
    assert!(Command::new(ff()).args(["-v", "error", "-y", "-i"]).arg(dir.join("clip.mp4")).args(["-vf", "transpose=1", "-c:v", "libx264", "-qp", "8"]).arg(&up).status().is_ok_and(|s| s.success()));
    let mut e = Editor::new(up, "up".into(), 2.0, 360, 640);
    e.tracks = 0;
    e.choose_shape("16:9");
    let mut plan = e.export_plan(&ff(), "yt").expect("plan");
    plan.out = dir.join("out.mp4");
    let p = crate::edrender::probe(&ff(), &crate::edrender::run_export(&plan, &|_| {}, &|l| eprintln!("{l}")).expect("export"));
    assert!((p.0 as i64 - 1920).abs() <= 8 && p.1 == 1080, "{}x{}", p.0, p.1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// how often the sound of a file swings in the second from `t` on
fn hertz(f: &Path, t: f64) -> usize {
    let o = Command::new(ff()).args(["-v", "error", "-ss", &format!("{t}"), "-t", "1", "-i"]).arg(f).args(["-map", "0:a:0", "-ac", "1", "-ar", "48000", "-f", "s16le", "-"]).output().unwrap();
    let v: Vec<i16> = o.stdout.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    v.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count()
}

/// 1 Jan 2027: "Pitch follows the speed" makes a fast piece high and a slow one deep; off it stays. As long either way.
#[test]
fn the_pitch_follows_the_speed_only_when_asked() {
    let dir = std::env::temp_dir().join(format!("echo-edpitch-{}", std::process::id()));
    let Some(c) = clip(&dir) else { return }; // 440 Hz
    for (speed, follow, want) in [(2.0, false, 440), (2.0, true, 880), (0.5, true, 220), (0.5, false, 440)] {
        let mut e = Editor::new(c.clone(), "clip".into(), 20.0, 64, 64);
        e.p.segs[0].end = 6.0;
        e.sel = Some(crate::editor::Sel::Seg(0));
        e.set_speed(0, speed);
        e.set_pitch(follow);
        let out = export(&e, &dir);
        let hz = hertz(&out, 1.0) as i64;
        assert!((hz - want).abs() <= 6, "{speed}x, {follow}: {hz} Hz, want {want}");
        assert!((length(&out) - 6.0 / speed).abs() < 0.15, "{}", length(&out));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
