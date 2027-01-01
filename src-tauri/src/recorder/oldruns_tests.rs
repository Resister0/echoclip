use super::*;
use crate::recorder::{brokenpiece::tests as scratch, log_path, save::PIECE_LIST, Recorder};
use crate::settings::Settings;
use std::process::{Command, Stdio};

fn old(n: u32) -> Arc<Old> {
    Arc::new(Old { wrote: SystemTime::UNIX_EPOCH + Duration::from_secs(n as u64), name: format!("{n}"), length: None, at: Place::File(PathBuf::from("/no/such/piece")) })
}

#[test]
fn old_and_new_pieces_stay_within_the_room() {
    let mut k = Kept { room: 6, runs: [(0..3).map(old).collect(), (3..6).map(old).collect()].into(), ..Default::default() };
    assert!(k.over(0).is_empty());
    let names = |v: Vec<Arc<Old>>| v.iter().map(|p| p.name.clone()).collect::<Vec<_>>().join(" ");
    assert_eq!(names(k.over(1)), "0", "the oldest goes first");
    assert_eq!(names(k.over(4)), "1 2 3");
    assert_eq!((k.runs.len(), k.runs[0].len()), (1, 2), "a run without pieces is gone");
    assert_eq!(names(k.over(50)), "4 5");
    assert!(k.runs.is_empty() && k.over(50).is_empty());
}

#[test]
fn what_was_taken_out_of_the_recording_doesnt_come_back() {
    let was = Seen { monitor: "A".into(), capture: "screen".into(), window: 0, desktop: true, mic: true, fps: 60 };
    assert!(!was.more_than(&was.clone()));
    for now in [
        Seen { monitor: "B".into(), ..was.clone() },
        Seen { capture: "window".into(), ..was.clone() },
        Seen { window: 7, ..was.clone() },
        Seen { mic: false, ..was.clone() },
        Seen { desktop: false, ..was.clone() },
        Seen { fps: 30, ..was.clone() },
    ] {
        assert!(was.more_than(&now), "{now:?}");
    }
    let quiet = Seen { mic: false, ..was.clone() };
    assert!(!quiet.more_than(&was), "a microphone that was switched on");
}

#[test]
fn a_zero_at_the_end_of_a_header_is_no_other_format() {
    let said = |end: &str| format!("[STREAM]\ncodec_name=h264\nextradata=\n00000000: 0000 0167 42c0 0cda  ...gB...\n00000010: ce0f {end}  ...\n\n[/STREAM]\n");
    assert_eq!(same_words(&said("c8")), same_words(&said("c800")));
    assert!(same_words(&said("c8")).contains("0000016742c00cdace0fc8\n[/STREAM]"));
    assert_ne!(same_words(&said("c8")), same_words(&said("c9")));
}

/// Whole clips over a restart: the drive and memory, H.264 and AV1. In a process of its own, with every folder in a scratch folder
#[test]
fn a_clip_reaches_back_over_a_restart() {
    scratch::in_scratch("oldruns", "recorder::oldruns::tests::clips_inside_scratch");
}

struct Kind {
    codec: &'static str,
    size: &'static str,
}

/// `secs` seconds of pieces as the recorder's ffmpeg writes them: a white picture and a beep at every full second. false = no such ffmpeg
fn record(dir: &Path, k: &Kind, secs: u32) -> bool {
    let (av1, on) = (k.codec == "libsvtav1", "lt(mod(t,1),0.05)");
    let v = format!("color=black:s={}:r=60:d={secs},drawbox=color=white:t=fill:enable='{on}'", k.size);
    let a = format!("aevalsrc='0.8*sin(2*PI*1000*t)*{on}':s=48000:c=stereo:d={secs}");
    let mut c = Command::new("ffmpeg");
    c.args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i", &v, "-f", "lavfi", "-i", &a, "-map", "0:v", "-map", "1:a", "-map", "1:a", "-map", "1:a"]);
    c.args(["-c:v", k.codec, "-g", "120", "-pix_fmt", "yuv420p", "-preset", if av1 { "10" } else { "ultrafast" }]);
    if av1 { c.args(["-svtav1-params", "lp=2"]); }
    if !av1 {
        c.args(["-bf", "0", "-keyint_min", "120", "-sc_threshold", "0"]);
    }
    c.args(["-c:a", if av1 { "pcm_s16le" } else { "s302m" }, "-strict", "-2", "-ac", "2", "-f", "segment", "-segment_time", "2", "-segment_wrap", "50", "-reset_timestamps", "1"]);
    c.args(["-segment_format", if av1 { "matroska" } else { "mpegts" }, "-segment_list_type", "csv", "-segment_list"]).arg(dir.join(PIECE_LIST));
    c.stderr(Stdio::null());
    // 27 Dec 2026: the AV1 encoder froze once before its first picture, and the test waited for it for ten minutes
    let mut done = None;
    for _ in 0..2 {
        // (the place is the last word, and a new buffer has a new one)
        let mut c = again(&c);
        let Ok(mut f) = c.arg(membuf::target(dir)).spawn() else { return false };
        let since = Instant::now();
        while done.is_none() && since.elapsed() < Duration::from_secs(40) {
            done = f.try_wait().unwrap();
            std::thread::sleep(Duration::from_millis(20));
        }
        if done.is_some() {
            break;
        }
        let _ = f.kill();
        let _ = f.wait();
        // a new buffer, like the recorder at every start. The old one, only emptied, counted on from the piece that had begun: each piece got
        // the length of its neighbour, and sound and picture went apart by up to 75 ms
        if membuf::in_memory(dir) {
            membuf::open(dir, 60, 50_000_000);
        }
    }
    if !done.expect("ffmpeg froze twice while it made the test's clip").success() {
        return false;
    }
    std::thread::sleep(Duration::from_millis(300)); // the last bytes on their way into memory
    true
}

/// the same command once more (a `Command` can't be copied)
fn again(c: &Command) -> Command {
    let mut n = Command::new(c.get_program());
    n.args(c.get_args()).stderr(Stdio::null());
    n
}

/// (pictures, what the decoder complained about, sound minus picture at each flash in seconds)
fn look(clip: &Path) -> (usize, String, Vec<f64>) {
    let run = |args: &[&str]| Command::new("ffmpeg").args(["-nostdin", "-v", "error", "-i"]).arg(clip).args(args).arg("-").output().unwrap();
    // counted on the clip's own times: on a grid of 1/60 s ffmpeg complains about a clip whose second recording begins half a picture later
    let all = run(&["-map", "0:v", "-vf", "scale=1:1,format=gray", "-fps_mode", "passthrough", "-enc_time_base", "1:90000", "-f", "rawvideo"]);
    // the picture a thousand times a second, the sound 8000 times
    let v = run(&["-map", "0:v", "-vf", "scale=1:1,format=gray,fps=1000", "-f", "rawvideo"]).stdout;
    let a: Vec<i32> = run(&["-map", "0:a:0", "-ac", "1", "-ar", "8000", "-af", "aresample=async=1:first_pts=0", "-f", "s16le"]).stdout
        .chunks_exact(2).map(|b| i32::from(i16::from_le_bytes([b[0], b[1]])).abs()).collect();
    let beeps: Vec<f64> = (0..a.len()).filter(|&i| a[i] > 4000 && a[i.saturating_sub(800)..i].iter().all(|x| *x < 4000)).map(|i| i as f64 / 8000.0).collect();
    let flashes = (1..v.len()).filter(|&i| v[i] > 128 && v[i - 1] <= 128).map(|i| i as f64 / 1000.0);
    let off = flashes.map(|t| beeps.iter().map(|b| b - t).min_by(|x, y| x.abs().total_cmp(&y.abs())).unwrap_or(9.0)).collect();
    (all.stdout.len(), String::from_utf8_lossy(&all.stderr).into_owned(), off)
}

#[test]
#[ignore]
fn clips_inside_scratch() {
    let Some(root) = scratch::scratch() else { return };
    let (small, large) = ("160x90", "320x180");
    let seen = Seen { monitor: "A".into(), mic: true, ..Default::default() };
    let muted = Seen { mic: false, ..seen.clone() };
    let mut n = 0;
    // the old run, the new one, in memory?, what the new recorder records, a pause in between: pictures in the clip of 8 seconds
    let mut one = |codec: &'static str, other: &'static str, memory: bool, now: &Seen, pause: bool| -> Option<(usize, String, Vec<f64>)> {
        n += 1;
        let dir = root.join(format!("buf{n}"));
        let clips = root.join("clips").to_string_lossy().to_string();
        let mut rec = Recorder::new(Settings { clips_dir: clips, app_tracks: false, codec: if codec == "libx264" { "h264" } else { "av1" }.into(), ..Default::default() });
        rec.buf = crate::bufplace::Place::new(dir.clone());
        let begin = |s: &Seen| {
            restart(&dir, s.clone(), 60);
            membuf::close(&dir);
            empty(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            if memory {
                membuf::open(&dir, 60, 50_000_000);
                assert!(membuf::in_memory(&dir));
            }
        };
        begin(&seen);
        if !record(&dir, &Kind { codec, size: small }, 10) {
            println!("no ffmpeg with {codec} here - skipped");
            return None;
        }
        membuf::stopped(&dir);
        times(&dir, 5);
        if pause {
            rec.set_pause("privacy");
            rec.set_pause("");
        }
        begin(now);
        assert!(record(&dir, &Kind { codec, size: other }, 4));
        times(&dir, 0);
        let clip = root.join(format!("clip{n}.mp4"));
        rec.save_to(Some(8), Some(clip.clone())).unwrap();
        let seen = look(&clip);
        clear(&dir);
        membuf::close(&dir);
        let left: Vec<_> = std::fs::read_dir(dir.join("old")).into_iter().flatten().flatten().map(|e| e.file_name()).filter(|f| f != PIECE_LIST).collect();
        assert!(left.is_empty(), "old pieces are left: {left:?}");
        assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("save_")), "files of the save are left");
        Some(seen)
    };
    for (codec, memory) in [("libx264", false), ("libx264", true), ("libsvtav1", false), ("libsvtav1", true)] {
        let Some((pictures, said, off)) = one(codec, small, memory, &seen, false) else { continue };
        // three pieces from before the restart (the last one of it stays out) and two new ones
        assert_eq!((pictures, said.as_str()), (600, ""), "{codec}, in memory: {memory}\n{}", std::fs::read_to_string(log_path()).unwrap_or_default());
        assert!(off.len() >= 9 && off.iter().all(|o| o.abs() < 0.02), "{codec}, in memory: {memory}: {off:?}");
    }
    // another size, a microphone that was switched off, a pause: the new pieces alone
    for (what, other, now, pause) in [("size", large, &seen, false), ("microphone", small, &muted, false), ("pause", small, &seen, true)] {
        let Some((pictures, said, _)) = one("libx264", other, false, now, pause) else { continue };
        assert_eq!((pictures, said.as_str()), (240, ""), "{what}");
    }
    after_the_game(&root);
    let log = std::fs::read_to_string(log_path()).unwrap_or_default();
    assert!(n == 1 || log.contains("3 piece(s) from before") && log.contains("another format"), "{log}");
}

/// The game closed and the recorder stopped: its last moments can be saved, until privacy mode or a new start
fn after_the_game(root: &Path) {
    for (codec, memory, pictures) in [("libx264", false, 600), ("libx264", true, 600), ("libsvtav1", true, 480)] {
        let dir = root.join(format!("after_{codec}_{memory}"));
        let mut rec = Recorder::new(Settings { clips_dir: root.join("clips").to_string_lossy().to_string(), app_tracks: false, codec: if codec == "libx264" { "h264" } else { "av1" }.into(), ..Default::default() });
        rec.buf = crate::bufplace::Place::new(dir.clone());
        std::fs::create_dir_all(&dir).unwrap();
        if memory {
            membuf::open(&dir, 60, 50_000_000);
        }
        if !record(&dir, &Kind { codec, size: "160x90" }, 10) {
            continue;
        }
        crate::recorder::REC_STARTED_MS.store(0, Ordering::Relaxed);
        rec.set_pause("nogame");
        assert!(!rec.saves_after_game(), "pieces of an Echo from before");
        rec.set_pause("");
        crate::recorder::REC_STARTED_MS.store(1, Ordering::Relaxed);
        rec.set_pause("nogame");
        membuf::stopped(&dir);
        times(&dir, 60);
        assert!(rec.saves_after_game());
        let clip = root.join(format!("after_{codec}_{memory}.mp4"));
        rec.save_to(Some(8), Some(clip.clone())).unwrap();
        let (n, said, off) = look(&clip);
        assert_eq!((n, said.as_str()), (pictures, ""), "{codec}, in memory: {memory}");
        assert!(off.iter().all(|o| o.abs() < 0.02), "{codec}: {off:?}");
        rec.set_pause("privacy");
        assert!(!rec.saves_after_game(), "privacy mode");
        membuf::close(&dir);
    }
}

/// the pieces in the buffer end every 2 s, the newest one `ago` seconds ago
fn times(dir: &Path, ago: u64) {
    let v = membuf::list(dir).unwrap();
    let last = v.len() as u64 - 1;
    let at = |i: usize| SystemTime::now() - Duration::from_secs(ago + 2 * (last - i as u64));
    if membuf::in_memory(dir) || !v[0].1.exists() {
        return membuf::set_times(dir, at);
    }
    let mut names: Vec<PathBuf> = v.into_iter().map(|x| x.1).collect();
    names.sort();
    for (i, p) in names.iter().enumerate() {
        std::fs::File::options().write(true).open(p).unwrap().set_modified(at(i)).unwrap();
    }
}

#[test]
fn a_piece_somebody_reads_is_tried_again() {
    let busy = || std::io::Error::from_raw_os_error(32);
    let mut n = 0;
    assert!(patient(patience(), || { n += 1; if n < 4 { Err(busy()) } else { Ok(()) } }).is_ok());
    assert_eq!(n, 4);
    // what won't change isn't waited for, and the wait is shared
    n = 0;
    assert!(patient(patience(), || { n += 1; Err(std::io::ErrorKind::NotFound.into()) }).is_err());
    assert_eq!(n, 1);
    assert!(patient(Instant::now(), || { n += 1; Err(busy()) }).is_err());
    assert_eq!(n, 2);
}

#[cfg(unix)]
#[test]
fn a_buffer_folder_that_is_a_link_leaves_the_other_folder_alone() {
    let d = std::env::temp_dir().join(format!("echo-oldruns-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("theirs/pictures")).unwrap();
    std::fs::write(d.join("theirs/letter.txt"), b"x").unwrap();
    let buf = d.join("buffer");
    std::os::unix::fs::symlink(d.join("theirs"), &buf).unwrap();
    empty(&buf);
    assert!(std::fs::symlink_metadata(&buf).is_err() && d.join("theirs/letter.txt").is_file() && d.join("theirs/pictures").is_dir());
    std::fs::remove_dir_all(&d).unwrap();
}

/// Windows: a program that reads a piece for a moment costs the buffer nothing, and no piece stays behind
#[cfg(windows)]
#[test]
fn a_locked_piece_stops_nothing() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = std::env::temp_dir().join(format!("echo-oldruns-lock-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let hold = |n: usize| {
        std::fs::create_dir_all(&dir).unwrap(); // `empty` takes the folder too
        for i in 0..6 {
            std::fs::write(dir.join(format!("seg_{i:04}.ts")), b"x").unwrap();
            std::thread::sleep(Duration::from_millis(20));
        }
        // read, and neither moved nor deleted meanwhile
        let f = std::fs::File::options().read(true).share_mode(1).open(dir.join(format!("seg_{n:04}.ts"))).unwrap();
        std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(300)); drop(f); })
    };
    let t = hold(3);
    assert_eq!(step_aside(&dir, 1).len(), 5, "all but the last one");
    t.join().unwrap();
    let t = hold(2);
    empty(&dir);
    t.join().unwrap();
    assert!(!dir.exists());
    let t = hold(1);
    assert_eq!(membuf::wipe(&dir), 6);
    t.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
