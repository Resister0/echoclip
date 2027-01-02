//! The joined trim, with real ffmpeg: H.264, HEVC and AV1, pictures at uneven times as a recording has them.
use super::*;
use std::process::Command;

#[test]
fn the_keyframe_after_the_start_is_where_the_copy_begins() {
    let p = |v: &[(f64, bool)], s0, s1| plan(v, 0.0, s0, s1);
    let steady: Vec<(f64, bool)> = (0..300).map(|i| (i as f64 / 30.0, i % 60 == 0)).collect();
    assert_eq!(p(&steady, 5.3, 9.0).map(|x| (x.first, x.key)), Ok((5.3, 6.0)));
    // on a keyframe nothing has to be made
    assert_eq!(p(&steady, 4.0, 9.0).map(|x| (x.first, x.key)), Ok((4.0, 4.0)));
    // the selection ends before the next keyframe, or there is none
    assert!(p(&steady, 4.5, 5.5).is_err() && p(&steady, 8.5, 9.9).is_err());
    // an open group: stored after the keyframe, shown before it
    let open = [(0.0, true), (0.1, false), (0.4, true), (0.2, false), (0.3, false), (0.5, false)];
    assert_eq!(p(&open, 0.05, 0.6), Err("the pictures reach over the keyframe"));
    // a file that starts later than 0: the player's times count from there
    let late: Vec<(f64, bool)> = steady.iter().map(|x| (x.0 + 1.4, x.1)).collect();
    assert_eq!(plan(&late, 1.4, 5.3, 9.0).map(|x| ((x.first * 100.0).round(), (x.key * 100.0).round())), Ok((670.0, 740.0)));
}

fn ff(args: &[&str]) -> Result<(), String> {
    let o = Command::new("ffmpeg").args(["-hide_banner", "-loglevel", "error", "-y"]).args(args).env("SVT_LOG", "1").output().map_err(|e| e.to_string())?;
    if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).into_owned()) }
}
fn lines(f: &Path, args: &[&str]) -> Vec<String> {
    probe(Path::new("ffmpeg"), f, args).unwrap().lines().map(|l| l.trim().trim_end_matches(',').to_string()).collect()
}
fn times(f: &Path) -> Vec<f64> {
    let mut v: Vec<f64> = lines(f, &["-select_streams", "v:0", "-show_entries", "packet=pts_time", "-of", "csv=p=0"]).iter().filter_map(|l| l.parse().ok()).collect();
    v.sort_by(f64::total_cmp);
    v
}
/// the sound tracks' names as VLC and video editors read them: moov > trak > udta > name. Out of the file itself, ffprobe 8.0 (Ubuntu
/// 26.04) doesn't show them though ffmpeg 8.0 writes them.
pub(crate) fn shown_names(f: &Path) -> Vec<String> {
    fn kids<'a>(d: &'a [u8], kind: &[u8; 4]) -> Vec<&'a [u8]> {
        let (mut rest, mut out) = (d, vec![]);
        while rest.len() >= 8 {
            let (n, head) = match u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize {
                1 if rest.len() >= 16 => (u64::from_be_bytes(rest[8..16].try_into().unwrap()) as usize, 16),
                n => (n, 8),
            };
            if n < head || n > rest.len() { break; }
            if &rest[4..8] == kind { out.push(&rest[head..n]); }
            rest = &rest[n..];
        }
        out
    }
    let inside = |v: Vec<&[u8]>, kind: &[u8; 4]| v.into_iter().flat_map(|d| kids(d, kind)).map(<[u8]>::to_vec).collect::<Vec<_>>();
    let file = std::fs::read(f).unwrap();
    let sound = |t: &&[u8]| inside(kids(t, b"mdia"), b"hdlr").iter().any(|h| h.get(8..12) == Some(b"soun"));
    kids(&file, b"moov").into_iter().flat_map(|m| kids(m, b"trak")).filter(sound)
        .map(|t| inside(kids(t, b"udta"), b"name").first().map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_default()).collect()
}
/// every picture as a number, and what ffmpeg complained about
fn pictures(f: &Path) -> (Vec<String>, String) {
    let o = Command::new("ffmpeg").args(["-loglevel", "error", "-i"]).arg(f).args(["-map", "0:v:0", "-fps_mode", "passthrough", "-enc_time_base", "1/90000", "-f", "framemd5", "-"]).output().unwrap();
    (String::from_utf8_lossy(&o.stdout).lines().filter(|l| !l.starts_with('#')).filter_map(|l| Some(l.rsplit(',').next()?.trim().to_string())).collect(), String::from_utf8_lossy(&o.stderr).into_owned())
}

/// `make` = how the recording is encoded. Once with pictures at uneven times, once steady with the time steps ffmpeg picks for 60 FPS.
fn one_format(codec: &str, make: &[&str]) {
    with_times(codec, make, &["-vf", "select='mod(n,7)',setpts=PTS+0.003*sin(N)/TB", "-fps_mode", "passthrough", "-enc_time_base", "1/90000", "-video_track_timescale", "90000", "-pix_fmt", "yuv420p"]);
    with_times(codec, make, &["-pix_fmt", "yuv420p"]);
}
fn with_times(codec: &str, make: &[&str], times_of: &[&str]) {
    let dir = std::env::temp_dir().join(format!("echo-join-{codec}-{}-{}", times_of.len() + make.iter().map(|x| x.len()).sum::<usize>(), std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("it's a clip.mp4");
    let src_text = src.to_string_lossy().into_owned();
    let mut args = vec!["-f", "lavfi", "-i", "testsrc2=size=320x180:rate=60", "-f", "lavfi", "-i", "sine=1000:r=48000", "-t", "10", "-map", "0", "-map", "1", "-map", "1"];
    args.extend(times_of);
    args.extend(make);
    args.extend(["-metadata:s:a:0", "handler_name=Game", "-metadata:s:a:1", "handler_name=Voice chat: Discord", "-c:a", "aac", src_text.as_str()]);
    if ff(&args).is_err() {
        eprintln!("{codec}: no encoder here - skipped");
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let run = |pre: &[&str], input: &Path, tail: &[&str], out: &Path| {
        let (input, out) = (input.to_string_lossy().into_owned(), out.to_string_lossy().into_owned());
        ff(&[pre, &["-i", &input], tail, &[&out]].concat())
    };
    let trim = |src: &Path, name: &str, s0: f64, s1: f64| {
        let out = dir.join(name);
        join(Path::new("ffmpeg"), src, s0, s1, &out, &run).unwrap_or_else(|e| panic!("{codec} {name}: {e}"));
        out
    };
    let check = |src: &Path, out: &Path, s0: f64, s1: f64| {
        let (all, now) = (times(src), times(out));
        let from = all.iter().position(|&t| t >= s0 - 0.001).unwrap();
        let want: Vec<f64> = all[from..].iter().filter(|&&t| t < s1).map(|t| t - all[from]).collect();
        // nothing before the start, the same pictures at the same times (the copy may take one or two more at the end)
        assert!(now[0].abs() < 0.002 && now.len() >= want.len() && now.len() <= want.len() + 3, "{codec}: {} of {}, first {}", now.len(), want.len(), now[0]);
        let off = want.iter().zip(&now).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
        assert!(off < 0.003, "{codec}: a picture is {off} s off");
        assert!(echo_core::recorder::hidden_start(out) < 0.02, "{codec}: hidden start");
        // the copied ones are the same to the bit
        let ((a, _), (b, said)) = (pictures(src), pictures(out));
        assert_eq!(said, "", "{codec}");
        let same = b.iter().enumerate().filter(|(i, x)| a.get(from + i) == Some(x)).count();
        assert!(same >= want.len() - 122 && same > 20, "{codec}: {same} the same of {}", b.len());
        // the sound: whole, not a moment of what was cut off, and the tracks keep their names
        let sound = lines(out, &["-ignore_editlist", "1", "-select_streams", "a", "-show_entries", "stream=duration:stream_tags=handler_name", "-of", "csv=p=0"]);
        assert_eq!(sound.len(), 2, "{sound:?}");
        assert!(sound.iter().all(|l| (l.split(',').next().unwrap().parse::<f64>().unwrap() - (s1 - s0)).abs() < 0.06), "{codec}: {sound:?}");
        assert!(sound[0].ends_with("Game") && sound[1].ends_with("Discord"), "{sound:?}");
        assert_eq!(shown_names(out), ["Game", "Voice chat: Discord"], "{codec}: what VLC shows");
    };
    let out = trim(&src, "a.mp4", 3.3, 8.0);
    check(&src, &out, 3.3, 8.0);
    if codec != "av1" {
        // a player that takes the settings from the header alone
        let drop = if codec == "h264" { "filter_units=remove_types=7|8" } else { "filter_units=remove_types=32|33|34" };
        let bare = |f: &Path| {
            let to = dir.join("bare.mp4");
            run(&[], f, &["-map", "0:v", "-c", "copy", "-bsf:v", drop], &to).unwrap();
            pictures(&to)
        };
        // (AMD's HEVC through ffmpeg has settings in the header that its own pictures don't fit, before any trim)
        if bare(&src) == pictures(&src) {
            assert!(bare(&out) == pictures(&out), "{codec}: header only");
        } else {
            eprintln!("{codec}: the recording itself needs the settings in its pictures");
        }
    }
    // trimmed again, before and after the first join, and once more
    let again = trim(&out, "b.mp4", 0.2, 4.2);
    check(&out, &again, 0.2, 4.2);
    let more = trim(&again, "c.mp4", 0.15, 3.9);
    check(&again, &more, 0.15, 3.9);
    let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().filter(|f| f.file_name().to_string_lossy().ends_with(".tmp")).collect();
    assert!(left.is_empty(), "{left:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_h264_trim_is_joined() {
    one_format("h264", &["-c:v", "libx264", "-preset", "veryfast", "-profile:v", "main", "-bf", "0", "-g", "100", "-keyint_min", "100", "-sc_threshold", "0"]);
}
#[test]
fn an_h264_trim_with_pictures_drawn_from_later_ones_is_joined() {
    one_format("h264", &["-c:v", "libx264", "-preset", "veryfast", "-bf", "2", "-g", "100", "-keyint_min", "100", "-sc_threshold", "0"]);
}
#[test]
fn an_hevc_trim_is_joined() {
    one_format("hevc", &["-c:v", "libx265", "-preset", "ultrafast", "-x265-params", "log-level=error:bframes=0:keyint=100:min-keyint=100:scenecut=0:open-gop=0", "-tag:v", "hvc1"]);
}
#[test]
fn an_av1_trim_is_joined() {
    // preset 10 as in `encoders`: with 12 the SVT-AV1 2.3 of Ubuntu 26.04 writes a picture nobody can read into every second clip
    one_format("av1", &["-c:v", "libsvtav1", "-preset", "10", "-svtav1-params", "lp=2", "-g", "100", "-svtav1-params", "scd=0"]);
}

/// The same with the PC's own card (Linux, VAAPI): its settings look different from a program's. By hand: cargo test the_cards -- --ignored
#[test]
#[ignore]
fn the_cards_recordings_are_joined() {
    let card = std::env::var("ECHO_TEST_CARD").unwrap_or_else(|_| "/dev/dri/renderD128".into());
    for (codec, enc) in [("h264", "h264_vaapi"), ("hevc", "hevc_vaapi"), ("av1", "av1_vaapi")] {
        one_format(codec, &["-vaapi_device", &card, "-vf", "scale=640:360,format=nv12,hwupload", "-pix_fmt", "vaapi", "-c:v", enc, "-g", "100", "-bf", "0", "-b:v", "4M"]);
    }
}

/// Clips Echo really recorded (record.sh with KEEP=1). By hand: ECHO_TEST_CLIPS=<file>:<file> cargo test real_recordings -- --ignored
#[test]
#[ignore]
fn real_recordings_are_joined() {
    let dir = std::env::temp_dir().join(format!("echo-join-real-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let run = |pre: &[&str], input: &Path, tail: &[&str], out: &Path| {
        let (input, out) = (input.to_string_lossy().into_owned(), out.to_string_lossy().into_owned());
        ff(&[pre, &["-i", &input], tail, &[&out]].concat())
    };
    let clips = std::env::var("ECHO_TEST_CLIPS").expect("ECHO_TEST_CLIPS");
    for src in std::env::split_paths(&clips) {
        let codec = lines(&src, &["-select_streams", "v:0", "-show_entries", "stream=codec_name", "-of", "csv=p=0"]).concat();
        let (all, (was, _)) = (times(&src), pictures(&src));
        for (s0, s1) in [(3.31_f64, 9.0_f64), (0.5, 4.2), (6.99, 7.9), (2.0, 7.3), (4.77, 8.5), (1.234, 6.1)] {
            let s1 = all.last().map_or(s1, |&t| s1.min(t)); // a short clip ends before it
            let out = dir.join(format!("{codec}-{s0}.mp4"));
            if let Err(e) = join(Path::new("ffmpeg"), &src, s0, s1, &out, &run) {
                println!("{codec} {s0}-{s1}: the old way ({e})");
                continue;
            }
            let (now, (b, said)) = (times(&out), pictures(&out));
            let from = all.iter().position(|&t| t >= s0 - 0.001).unwrap();
            let want: Vec<f64> = all[from..].iter().filter(|&&t| t < s1).map(|t| t - all[from]).collect();
            let off = want.iter().zip(&now).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
            let same = b.iter().enumerate().filter(|(i, x)| was.get(from + i) == Some(x)).count();
            let sound = lines(&out, &["-ignore_editlist", "1", "-select_streams", "a", "-show_entries", "stream=duration", "-of", "csv=p=0"]);
            let worst = sound.iter().map(|l| (l.parse::<f64>().unwrap() - (s1 - s0)).abs()).fold(0.0, f64::max);
            println!("{codec} {s0}-{s1}: {} pictures of {}, at most {:.1} ms off, {same} to the bit, {} sound tracks at most {:.0} ms off, {} complaints", now.len(), want.len(), off * 1000.0, sound.len(), worst * 1000.0, said.lines().count());
            assert!(now.len() >= want.len() && now.len() <= want.len() + 3 && off < 0.003 && now[0].abs() < 0.002);
            assert!(said.is_empty() && echo_core::recorder::hidden_start(&out) < 0.02, "{said}");
            assert!(sound.len() == 7 && worst < 0.06);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
