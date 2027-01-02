//! Tests of secondfile.rs (and the pictures second_tests.rs uses) with real ffmpeg (skipped without one): both monitors flash at the same moments, the game's has a beep with each. The
//! seconds without one lie irregularly, so a file that is off by whole seconds shows too.
use super::*;

pub(in crate::recorder) const T0: f64 = 1_766_000_000.0;

fn ff(tool: &str) -> Command {
    let ff = std::env::var("ECHO_TEST_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
    let mut c = Command::new(ff.replace("ffmpeg", tool));
    c.args(["-v", "error"]).stdin(Stdio::null());
    c
}

pub(in crate::recorder) struct Made {
    pub dir: PathBuf,
}
impl Drop for Made {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// when there is a flash: `ahead` = how much later this recorder began
fn on(ahead: f64) -> String {
    let t = format!("(t+{ahead})");
    format!("lt(mod({t}\\,1)\\,0.05)*(1-eq(mod(floor({t})\\,5)\\,3))*(1-eq(mod(floor({t})\\,7)\\,0))")
}

/// 2-second pieces of `n` * 2 s in `dir/<name>`; `beeps` = with seven sound tracks
fn pieces(m: &Made, name: &str, fps: u32, ahead: f64, n: usize, size: &str, beeps: bool) -> Option<Vec<PathBuf>> {
    let d = m.dir.join(name);
    fs::create_dir_all(&d).unwrap();
    let mut c = ff("ffmpeg");
    c.args(["-y", "-f", "lavfi", "-i", &format!("color=black:s={size}:r={fps}:d={},drawbox=c=white:t=fill:enable='{}'", n * 2, on(ahead))]);
    if beeps {
        let b = format!("0.5*sin(2*PI*1000*t)*{}", on(ahead));
        c.args(["-f", "lavfi", "-i", &format!("aevalsrc={b}|{b}:s=48000:d={}", n * 2), "-map", "0:v"]);
        for _ in 0..7 { c.args(["-map", "1:a"]); }
        // the recorder's blocks are 4096 long, but a plain join of those isn't in step, and this is only to make a first file that is
        c.args(["-af", "asetnsamples=480", "-c:a", "s302m", "-strict", "-2"]);
    }
    c.args(["-c:v", "libx264", "-preset", "ultrafast", "-bf", "0", "-g", &(fps * 2).to_string(), "-pix_fmt", "yuv420p", "-f", "segment", "-segment_time", "2", "-reset_timestamps", "1", "-segment_format", "mpegts"])
        .arg(d.join("seg_%04d.ts"));
    if !c.stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()) {
        eprintln!("this ffmpeg can't make the pieces - skipped");
        return None;
    }
    let mut v: Vec<PathBuf> = fs::read_dir(&d).unwrap().flatten().map(|e| e.path()).collect();
    v.sort();
    assert!(v.len() >= n);
    v.truncate(n);
    Some(v)
}

/// a folder for one test, the game's pieces (from T0 on) and the second monitor's (2.7 s later, vertical)
pub(in crate::recorder) fn made(name: &str) -> Option<(Made, Vec<PathBuf>, Vec<PathBuf>)> {
    let m = Made { dir: std::env::temp_dir().join(format!("echo-second-test-{name}-{}", std::process::id())) };
    let _ = fs::remove_dir_all(&m.dir);
    fs::create_dir_all(&m.dir).unwrap();
    let a = pieces(&m, "a", 60, 0.0, 12, "320x180", true)?;
    let b = pieces(&m, "b", 30, 2.7, 11, "180x320", false)?;
    Some((m, a, b))
}

/// the game's file out of the pieces `take`, and its clock
pub(in crate::recorder) fn first(m: &Made, a: &[PathBuf], take: &[usize]) -> (PathBuf, Clock) {
    let list = m.dir.join("list.txt");
    fs::write(&list, take.iter().map(|i| format!("file '{}'\nduration 2\n", a[*i].display())).collect::<String>()).unwrap();
    let f = m.dir.join("CS2 2026-12-29 20-00-00 (Echo).mp4");
    let mut c = ff("ffmpeg");
    c.args(["-y", "-f", "concat", "-safe", "0", "-i"]).arg(&list).args(["-map", "0", "-c:v", "copy", "-c:a", "aac", "-b:a", "160k", "-metadata:s:a:0", "handler_name=Mix", "-metadata:s:a:2", "handler_name=Mic, own"]).arg(&f);
    assert!(c.status().unwrap().success());
    // finished a little sooner or later every time
    let none = Default::default();
    let clock = Clock::row_of(&take.iter().map(|i| (T0 + 2.0 * (i + 1) as f64 + 0.011 * ((i * 7) % 3) as f64, long(&a[*i], &none).unwrap())).collect::<Vec<_>>());
    (f, clock)
}

fn second(m: &Made, b: &[PathBuf], take: &[usize]) -> PathBuf {
    let home = m.dir.join("1766000000.second");
    let _ = fs::remove_dir_all(&home);
    let mut s = Second::new(&home);
    for i in take {
        s.add(&b[*i], T0 + 2.7 + 2.0 * (i + 1) as f64 + 0.009 * ((i * 5) % 4) as f64).unwrap();
    }
    assert_eq!(s.pieces(), take.len());
    home
}

pub(in crate::recorder) fn ask(f: &Path, args: &[&str]) -> String {
    let o = ff("ffprobe").args(args).args(["-of", "csv=p=0"]).arg(f).output().unwrap();
    assert!(o.stderr.is_empty(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n").trim().to_string()
}

/// (when it flashes, when it beeps), in seconds
pub(in crate::recorder) fn seen(f: &Path) -> (Vec<f64>, Vec<f64>) {
    let o = ff("ffmpeg").arg("-i").arg(f).args(["-map", "0:a:0", "-ac", "1", "-ar", "48000", "-f", "s16le", "-"]).output().unwrap();
    assert!(o.stderr.is_empty(), "{}", String::from_utf8_lossy(&o.stderr));
    let s: Vec<i16> = o.stdout.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
    let (mut beeps, mut i) = (vec![], 0);
    while i < s.len() {
        if s[i].unsigned_abs() > 4000 { beeps.push(i as f64 / 48000.0); i += 24000; } else { i += 1; }
    }
    let o = ff("ffprobe").args(["-f", "lavfi"]).arg(format!("movie='{}',signalstats", f.to_string_lossy().replace('\\', "/").replace(':', "\\:"))).args(["-show_entries", "frame=pts_time:frame_tags=lavfi.signalstats.YAVG", "-of", "csv=p=0"]).output().unwrap();
    assert!(o.stderr.is_empty(), "{}", String::from_utf8_lossy(&o.stderr));
    let (mut flashes, mut before) = (vec![], 0.0);
    for l in String::from_utf8_lossy(&o.stdout).lines() {
        let v: Vec<f64> = l.split(',').filter_map(|x| x.parse().ok()).collect();
        let [at, light, ..] = v[..] else { continue };
        if light > 100.0 && before <= 100.0 { flashes.push(at); }
        before = light;
    }
    (flashes, beeps)
}

/// every flash has its beep within 50 ms (one picture is 33). `more` = flashes in a hole of the other file have none
pub(in crate::recorder) fn in_step(f: &Path, at_least: usize) {
    let (flashes, beeps) = seen(f);
    let far = |x: f64, all: &[f64]| all.iter().map(|y| (x - y).abs()).fold(f64::MAX, f64::min);
    let good = flashes.iter().filter(|x| far(**x, &beeps) < 0.05).count();
    assert!(good >= at_least, "{good} in step\n{flashes:?}\n{beeps:?}");
    // at the very ends one of the two can be cut
    let lost = flashes.iter().filter(|x| far(**x, &beeps) >= 0.05).count();
    assert!(lost <= 1, "{lost} out of step\n{flashes:?}\n{beeps:?}");
}

#[test]
fn a_clip_gets_the_same_moments_and_every_sound_track() {
    let Some((m, a, b)) = made("clip") else { return };
    let (file, clock) = first(&m, &a, &(0..10).collect::<Vec<_>>());
    let home = second(&m, &b, &(0..9).collect::<Vec<_>>());
    finish(&home, Some(&First { file: &file, clock: &clock, all: true })).unwrap();
    let f = home.join(livemp4::FILE);
    in_step(&f, 9);
    // from 2.7 s on, and it ends where the first one ends
    let long: f64 = ask(&f, &["-show_entries", "format=duration"]).parse().unwrap();
    assert!((long - 17.3).abs() < 0.06, "{long}");
    let v: f64 = ask(&f, &["-select_streams", "v", "-show_entries", "stream=duration"]).parse().unwrap();
    assert!((v - 17.3).abs() < 0.06, "{v}");
    assert_eq!(ask(&f, &["-select_streams", "a", "-show_entries", "stream=index"]).lines().count(), 7);
    let names = ask(&f, &["-select_streams", "a", "-show_entries", "stream_tags=handler_name"]);
    assert!(names.starts_with("Mix") && names.contains("Mic, own"), "{names}");
    assert_eq!(ask(&f, &["-select_streams", "v", "-show_entries", "stream=width,height"]), "180,320");
    // no picture that only flashes by
    let long: Vec<f64> = ask(&f, &["-select_streams", "v", "-show_entries", "packet=duration_time"]).lines().filter_map(|l| l.parse().ok()).collect();
    assert!(long.iter().rev().skip(1).all(|d| *d > 0.02), "{long:?}");
}

/// how much later than the flash the beep is, the middle of all
fn gap(f: &Path) -> f64 {
    let (flashes, beeps) = seen(f);
    let mut d: Vec<f64> = flashes.iter().filter_map(|x| beeps.iter().map(|y| y - x).min_by(|a, b| a.abs().total_cmp(&b.abs()))).collect();
    d.sort_by(f64::total_cmp);
    d[d.len() / 2]
}

/// Clips come with their sound cut in three ways: the encoder's silent first packet hidden, played, or the whole track later. What is heard at a
/// moment is the same in all of them, so the second file has to be too
#[test]
fn every_way_a_clip_begins_gives_the_same_moment() {
    let Some((m, a, b)) = made("begins") else { return };
    let (file, clock) = first(&m, &a, &(0..10).collect::<Vec<_>>());
    let out = |file: &Path| {
        let home = second(&m, &b, &(0..9).collect::<Vec<_>>());
        finish(&home, Some(&First { file, clock: &clock, all: true })).unwrap();
        gap(&home.join(livemp4::FILE))
    };
    let normal = out(&file);
    let played = m.dir.join("played.mp4");
    assert!(ff("ffmpeg").args(["-y", "-i"]).arg(&file).args(["-map", "0", "-c", "copy", "-avoid_negative_ts", "make_zero"]).arg(&played).status().unwrap().success());
    let at = ask(&played, &["-select_streams", "a:0", "-show_entries", "packet=pts_time"]);
    assert!(at.starts_with("0.000000"), "{:?}", at.lines().next());
    let late = m.dir.join("late.mp4");
    assert!(ff("ffmpeg").args(["-y", "-i"]).arg(&file).args(["-itsoffset", "0.03", "-i"]).arg(&file).args(["-map", "0:v", "-map", "1:a", "-c", "copy"]).arg(&late).status().unwrap().success());
    let (played, late) = (out(&played), out(&late));
    assert!((played - normal).abs() < 0.003 && (late - normal - 0.03).abs() < 0.003, "{normal} {played} {late}");
}

/// a clip's sound can begin after its picture: what is heard at a moment stays at that moment
#[test]
fn sound_that_begins_late_stays_where_it_is() {
    let Some((m, a, b)) = made("late") else { return };
    let (file, clock) = first(&m, &a, &(0..10).collect::<Vec<_>>());
    let late = m.dir.join("late.mp4");
    let mut c = ff("ffmpeg");
    c.args(["-y", "-i"]).arg(&file).args(["-itsoffset", "0.2", "-i"]).arg(&file).args(["-map", "0:v", "-map", "1:a:0", "-map", "0:a:1", "-c", "copy"]).arg(&late);
    assert!(c.status().unwrap().success());
    let home = second(&m, &b, &(0..9).collect::<Vec<_>>());
    finish(&home, Some(&First { file: &late, clock: &clock, all: true })).unwrap();
    let f = home.join(livemp4::FILE);
    let (flashes, beeps) = seen(&f);
    let near = flashes.iter().filter(|x| beeps.iter().any(|y| (y - *x - 0.2).abs() < 0.05)).count();
    assert!(near >= 9, "{flashes:?}\n{beeps:?}");
    // the second track has none of it
    let other = m.dir.join("other.mp4");
    assert!(ff("ffmpeg").args(["-y", "-i"]).arg(&f).args(["-map", "0:v", "-map", "0:a:1", "-c", "copy"]).arg(&other).status().unwrap().success());
    in_step(&other, 9);
}

#[test]
fn a_hole_in_either_recording_moves_nothing() {
    let Some((m, a, b)) = made("holes") else { return };
    let all: Vec<usize> = (0..12).collect();
    // the second monitor lost two pieces
    let (file, clock) = first(&m, &a, &all);
    let home = second(&m, &b, &[0, 1, 2, 5, 6, 7, 8]);
    finish(&home, Some(&First { file: &file, clock: &clock, all: true })).unwrap();
    in_step(&home.join(livemp4::FILE), 8);
    // the game's recorder was away for four seconds: its file goes on without them, and so does the other
    let (file, clock) = first(&m, &a, &[0, 1, 2, 3, 6, 7, 8, 9]);
    assert!((clock.long() - 16.0).abs() < 0.05);
    let home = second(&m, &b, &(0..9).collect::<Vec<_>>());
    finish(&home, Some(&First { file: &file, clock: &clock, all: true })).unwrap();
    let f = home.join(livemp4::FILE);
    let long: f64 = ask(&f, &["-show_entries", "format=duration"]).parse().unwrap();
    assert!((long - 13.3).abs() < 0.08, "{long}");
    let (flashes, beeps) = seen(&f);
    let far = |x: f64| flashes.iter().map(|y| (x - y).abs()).fold(f64::MAX, f64::min);
    assert!(beeps.len() >= 6 && beeps.iter().all(|x| far(*x) < 0.05), "{flashes:?}\n{beeps:?}");
}

/// A Record: the mix alone, its clock through the folder. Then the way out: no sound to be had = saved without
#[test]
fn a_record_has_the_mix_and_without_a_first_file_it_is_silent() {
    let Some((m, a, b)) = made("record") else { return };
    let (file, clock) = first(&m, &a, &(0..12).collect::<Vec<_>>());
    let clock = Clock::read(&clock.text()).unwrap();
    let home = second(&m, &b, &(0..10).collect::<Vec<_>>());
    assert!(finish(&home, Some(&First { file: &m.dir.join("gone.mp4"), clock: &clock, all: false })).is_err());
    finish(&home, Some(&First { file: &file, clock: &clock, all: false })).unwrap();
    let f = home.join(livemp4::FILE);
    in_step(&f, 10);
    assert_eq!(ask(&f, &["-select_streams", "a", "-show_entries", "stream=index"]).lines().count(), 1);
    // once more after a crash right before it got its name, and then without the first one
    finish(&home, Some(&First { file: &file, clock: &clock, all: false })).unwrap();
    in_step(&f, 10);
    finish(&home, None).unwrap();
    assert_eq!(ask(&f, &["-select_streams", "a", "-show_entries", "stream=index"]), "");
    assert_eq!(ask(&f, &["-count_packets", "-select_streams", "v", "-show_entries", "stream=nb_read_packets"]), "600");
    // another moment altogether
    let far = Clock::row_of(&[(T0 + 900.0, 2.0), (T0 + 902.0, 2.0)]);
    assert!(finish(&home, Some(&First { file: &file, clock: &far, all: false })).is_err());
}

#[test]
fn a_clock_turns_times_into_places() {
    // three pieces, four seconds nothing, two pieces
    let c = Clock::row_of(&[(102.01, 2.0), (104.0, 2.0), (106.02, 2.0), (112.0, 2.0), (114.0, 2.0)]);
    let near = |a: f64, b: f64| assert!((a - b).abs() < 0.03, "{a} {b}");
    near(c.place(101.0), 1.0);
    near(c.place(99.0), -1.0);
    near(c.place(105.5), 5.5);
    near(c.place(108.0), 6.0);
    near(c.place(111.0), 7.0);
    near(c.place(115.0), 11.0);
    near(c.when(3, 7.0), 111.0);
    near(c.long(), 10.0);
    let s = c.span().unwrap();
    near(s.0, 100.0);
    near(s.1, 114.0);
    // the first two were finished with the third, the sixth a second late
    let c = Clock::row_of(&[(105.5, 2.0), (105.5, 2.0), (106.0, 2.0), (108.0, 2.0), (110.0, 2.0), (113.0, 2.0), (114.0, 2.0)]);
    for (when, at) in [(100.5, 0.5), (103.0, 3.0), (111.0, 11.0), (113.5, 13.5)] {
        near(c.place(when), at);
    }
    assert!(Clock::default().span().is_none() && Clock::read("").is_none());
}

#[test]
fn names_say_that_it_is_the_second_monitor() {
    let b = |s: &str| beside(Path::new(s)).file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(b("/c/CS2 2026-12-29 20-00-00 (Echo).mp4"), "CS2 2026-12-29 20-00-00 (second monitor) (Echo).mp4");
    assert_eq!(b("/c/CS2 2026-12-29 20-00-00 (Echo) (2).mp4"), "CS2 2026-12-29 20-00-00 (Echo) (2) (second monitor).mp4");
    // a new name keeps saying it
    assert_eq!(renamed("CS2 (second monitor) (Echo)", "Friends (Echo)".into()), "Friends (second monitor) (Echo)");
    assert_eq!(renamed("CS2 (second monitor)", "Friends".into()), "Friends (second monitor)");
    assert_eq!(renamed("CS2 (second monitor) (Echo)", "Friends (second monitor) (Echo)".into()), "Friends (second monitor) (Echo)");
    assert_eq!(renamed("CS2 (Echo)", "Friends (Echo)".into()), "Friends (Echo)");
    assert!(is_second("CS2 2026-12-29 20-00-00 (second monitor) (Echo) (trim)") && !is_second("CS2 2026-12-29 20-00-00 (Echo)"));
    let h = home(Path::new("/c/.records/1766000000"));
    assert_eq!((h.to_str().unwrap(), first_of(&h).unwrap().to_str().unwrap()), ("/c/.records/1766000000.second", "/c/.records/1766000000"));
    assert_eq!(first_of(Path::new("/c/.records/1766000000")), None);
}
