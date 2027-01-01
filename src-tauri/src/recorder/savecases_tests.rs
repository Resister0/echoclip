//! Hard clips through Echo's own recorder command and its own save, with real ffmpeg: every video format, uneven times, a first
//! scene with huge pictures. Three bugs in December 2026 lost clips although every part had its test: each test had built its own
//! ffmpeg options, or used small, even pictures. So nothing here makes an option by hand: `framepipe::input_args`,
//! `Recorder::spawn` and `save_to` are the ones that run on a player's PC.
//! No ffmpeg or no such encoder: skipped, unless ECHO_TESTS_NEED_FFMPEG is set. ECHO_TEST_MAKER is another ffmpeg that makes the
//! pictures and looks at the clip: the one in the Windows installer can't make AV1, and it is the one that has to record and save.

use super::*;
use crate::framepipe::{frame_head, header, input_args};
use std::io::Write;

const SECS: usize = 16;

struct Case {
    name: &'static str,
    codec: &'static str,
    fps: usize,
    /// a 70 ms wait every 7th picture, and one of 1.5 s
    uneven: bool,
    /// the first eight pictures are as big as in a busy scene (465 KB and 270 KB)
    busy: bool,
}

const CASES: [Case; 5] = [
    Case { name: "h264", codec: "h264", fps: 60, uneven: false, busy: false },
    Case { name: "h264-busy", codec: "h264", fps: 60, uneven: true, busy: true },
    Case { name: "h264-144", codec: "h264", fps: 144, uneven: false, busy: false },
    Case { name: "hevc", codec: "hevc", fps: 60, uneven: true, busy: false },
    Case { name: "av1", codec: "av1", fps: 60, uneven: true, busy: false },
];

#[test]
fn hard_clips_come_out_whole() {
    brokenpiece::tests::in_scratch("savecases", "recorder::savecases_tests::cases_inside_scratch");
}

fn skipped(why: &str) {
    assert!(std::env::var_os("ECHO_TESTS_NEED_FFMPEG").is_none(), "{why}");
    eprintln!("{why} - skipped");
}

fn maker() -> Command {
    Command::new(std::env::var_os("ECHO_TEST_MAKER").unwrap_or_else(|| "ffmpeg".into()))
}

/// the encoded pictures, one by one
fn pictures(root: &Path, c: &Case) -> Option<Vec<Vec<u8>>> {
    let (enc, raw) = match c.codec { "hevc" => ("libx265", "hevc"), "av1" => ("libsvtav1", "obu"), _ => ("libx264", "h264") };
    let (es, g) = (root.join(format!("{}.{raw}", c.name)), (c.fps * SEG as usize).to_string());
    let src = format!("testsrc2=s=320x180:r={}:d={SECS}", c.fps);
    let mut cmd = maker();
    cmd.args(["-v", "error", "-y", "-f", "lavfi", "-i", &src, "-pix_fmt", "yuv420p", "-c:v", enc, "-bf", "0", "-g", &g, "-keyint_min", &g]);
    match c.codec {
        "hevc" => cmd.args(["-preset", "ultrafast", "-x265-params", "log-level=none:bframes=0:repeat-headers=1"]),
        "av1" => cmd.args(["-preset", "10", "-svtav1-params", "lp=2"]),
        _ => cmd.args(["-preset", "ultrafast", "-x264-params", "repeat-headers=1"]),
    };
    if !cmd.args(["-f", raw]).arg(&es).stderr(Stdio::null()).status().is_ok_and(|s| s.success()) {
        return None;
    }
    // Ubuntu 26.04's SVT-AV1 (2.3.0) makes a last picture no decoder takes, now and then: nothing a save could mend.
    // rawvideo: it has no times, and `null` complained about those of a good clip with 144 pictures a second
    if !maker().args(["-v", "error", "-f", raw, "-i"]).arg(&es).args(["-f", "rawvideo", "-"]).stdout(Stdio::null()).output().is_ok_and(|o| o.status.success() && o.stderr.is_empty()) {
        return None;
    }
    let sizes = Command::new("ffprobe").args(["-v", "error", "-f", raw, "-i"]).arg(&es).args(["-show_entries", "packet=size", "-of", "csv=p=0"]).output().ok()?;
    let data = fs::read(&es).ok()?;
    let mut at = 0;
    let mut all: Vec<Vec<u8>> = vec![];
    for n in String::from_utf8_lossy(&sizes.stdout).split_whitespace().filter_map(|x| x.trim_end_matches(',').parse::<usize>().ok()) {
        all.push(data.get(at..at + n)?.to_vec());
        at += n;
    }
    if c.busy {
        for (i, p) in all.iter_mut().take(8).enumerate() {
            // filler data (NAL type 12): the picture stays the same
            p.extend([0, 0, 0, 1, 12]);
            p.resize(if i == 0 { 465_021 } else { 270_000 }, 0xFF);
            p.push(0x80);
        }
    }
    Some(all)
}

/// Runs the recorder's ffmpeg on the pictures and seven tones, on one clock like in the app. When each piece ends (seconds): it is
/// cut at every SEG seconds' worth of pictures, so waits make it longer
fn record(rec: &Recorder, root: &Path, c: &Case, pics: &[Vec<u8>]) -> Vec<f64> {
    let t0 = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_micros() as i64;
    let (mut ivf, step, mut at) = (header(c.codec, 320, 180).to_vec(), (1_000_000 / c.fps + 1) as i64, 0); // rounded up: a piece is cut at the first key picture after its 2 s
    let mut ends = vec![];
    for (i, p) in pics.iter().enumerate() {
        if i > 0 && i % (c.fps * SEG as usize) == 0 {
            ends.push(at as f64 / 1e6);
        }
        ivf.extend(frame_head(p.len(), t0 + at));
        ivf.extend(p);
        at += match i {
            400 if c.uneven => 1_500_000,
            _ if c.uneven && i % 7 == 6 => 70_000,
            _ => step,
        };
    }
    let file = root.join(format!("{}.ivf", c.name));
    fs::write(&file, ivf).unwrap();
    let secs = at as f64 / 1e6;
    let mut child = rec.spawn(input_args(c.codec, file.to_str().unwrap()), c.codec, Some(t0 as f64 / 1e6), 48000, 2, 60, 7, None).unwrap();
    let mut pipe = child.stdin.take().unwrap();
    let feed = std::thread::spawn(move || {
        // a tone of its own on every track
        for s in 0..(secs * 10.0).ceil() as usize {
            let mut b = Vec::with_capacity(4800 * 28);
            for n in 0..4800 {
                for t in 0..7 {
                    let x = (((s * 4800 + n) as f64 / 48000.0 * (300 + 100 * t) as f64 * std::f64::consts::TAU).sin() * 6000.0) as i16;
                    b.extend(x.to_le_bytes());
                    b.extend(x.to_le_bytes());
                }
            }
            if pipe.write_all(&b).is_err() {
                return;
            }
        }
    });
    let since = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if since.elapsed() > Duration::from_secs(60) {
            let _ = child.kill();
            panic!("{}: ffmpeg didn't finish\n{}", c.name, fs::read_to_string(log_path()).unwrap_or_default());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = feed.join();
    ends.push(secs);
    ends
}

/// (codec, start, seconds) of each stream
fn streams(f: &Path) -> Vec<(String, f64, f64)> {
    let o = Command::new("ffprobe").args(["-v", "error", "-show_entries", "stream=codec_name,start_time,duration", "-of", "csv=p=0"]).arg(f).output().unwrap();
    String::from_utf8_lossy(&o.stdout).lines().filter(|l| !l.trim().is_empty()).map(|l| {
        let mut w = l.trim().split(',');
        let mut n = || w.next().unwrap_or("").to_string();
        (n(), n().parse().unwrap_or(-1.0), n().parse().unwrap_or(-1.0))
    }).collect()
}

/// The part that runs in its scratch copy; does nothing anywhere else.
#[test]
#[ignore]
fn cases_inside_scratch() {
    let Some(root) = brokenpiece::tests::scratch() else { return };
    if save::ffmpeg_major() < 8 {
        return skipped(r"no ffmpeg 8 or newer here");
    }
    for c in &CASES {
        let Some(pics) = pictures(&root, c) else { skipped(&format!(r"{}: this ffmpeg has no encoder for it that works", c.name)); continue };
        assert!(pics.len() + 5 > SECS * c.fps, "{}: {} pictures", c.name, pics.len());
        let buf = root.join(format!("buf-{}", c.name));
        fs::create_dir_all(&buf).unwrap();
        let mut rec = Recorder::new(Settings { clips_dir: root.join("clips").to_string_lossy().into(), codec: c.codec.into(), fps: c.fps as u32, app_tracks: true, ..Default::default() });
        rec.buf = crate::bufplace::Place::new(buf.clone());
        let at = record(&rec, &root, c, &pics);
        let secs = at[at.len() - 1];
        let log = || fs::read_to_string(log_path()).unwrap_or_default();
        let mut pieces: Vec<PathBuf> = fs::read_dir(&buf).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "ts")).collect();
        pieces.sort();
        assert_eq!(pieces.len(), at.len(), "{}: pieces of {secs} s\n{}", c.name, log());
        // ffmpeg wrote them all at once; in the app each has the time it ended
        let start = SystemTime::now() - Duration::from_secs(90);
        for (i, p) in pieces.iter().enumerate() {
            fs::File::options().write(true).open(p).unwrap().set_modified(start + Duration::from_secs_f64(at[i])).unwrap();
        }
        for want in [6u32, 60] {
            let clip = root.join(format!("{}-{want}.mp4", c.name));
            let r = rec.save_to(Some(want), Some(clip.clone()));
            assert!(r.is_ok(), "{} {want} s: {r:?}\n{}", c.name, log());
            let s = streams(&clip);
            assert_eq!((s.len(), s[0].0.as_str()), (8, c.codec), "{} {want} s: {s:?}", c.name);
            let (start, long) = (s[0].1, s[0].2);
            let expect = (want as f64).min(secs);
            assert!(start.abs() < 0.1 && long > expect - 1.0 && long < expect + 4.5, "{} {want} s: {s:?}", c.name);
            assert!(s[1..].iter().all(|a| a.1.abs() < 0.1 && (a.2 - long).abs() < 0.35), "{} {want} s, sound and picture: {s:?}", c.name);
            // every picture can be decoded (with its own time: rounded to 1/60 s two of an uneven clip are the same)
            let o = maker().args(["-v", "error", "-i"]).arg(&clip).args(["-map", "0:v", "-fps_mode", "passthrough", "-enc_time_base", "1:90000", "-f", "null", "-"]).output().unwrap();
            let said = String::from_utf8_lossy(&o.stderr).into_owned();
            assert!(o.status.success() && said.trim().is_empty(), "{} {want} s: {said}", c.name);
        }
        let _ = fs::remove_dir_all(&buf);
    }
}
