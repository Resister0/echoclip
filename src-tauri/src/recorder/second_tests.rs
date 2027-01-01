//! Tests of second.rs: from the two buffers to the file next to the clip, with real ffmpeg (skipped without one). Nothing is captured here
use super::secondfile::tests::{ask, first, in_step, made, seen, Made, T0};
use super::*;
use std::process::Command;

fn at(p: &Path, t: f64) {
    fs::File::options().write(true).open(p).unwrap().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs_f64(t)).unwrap();
}

/// the second monitor's buffer: its first piece begins at 2.7 s
fn buffer(b: &[PathBuf]) -> PathBuf {
    for (i, p) in b.iter().enumerate() {
        at(p, T0 + 2.7 + 2.0 * (i + 1) as f64 + 0.009 * ((i * 5) % 4) as f64);
    }
    b[0].parent().unwrap().into()
}

fn rec(m: &Made) -> Recorder {
    Recorder::new(Settings { clips_dir: m.dir.to_string_lossy().into(), max_storage_gb: 0, ..Default::default() })
}

fn beside_it(m: &Made) -> PathBuf {
    m.dir.join("CS2 2026-12-29 20-00-00 (second monitor) (Echo).mp4")
}

#[test]
fn a_clip_gets_its_second_file_next_to_it() {
    let Some((m, a, b)) = made("job-clip") else { return };
    // the clip has 6 s to 18 s
    let (file, _) = first(&m, &a, &[3, 4, 5, 6, 7, 8]);
    in_step(&file, 5);
    let none = Default::default();
    let clock = Clock::row_of(&(3..9).map(|i| (T0 + 2.0 * (i + 1) as f64, secondfile::long(&a[i], &none).unwrap())).collect::<Vec<_>>());
    let rec = rec(&m);
    let home = m.dir.join(liverec::HOME).join("clip-1.second");
    assert!(clip_pieces(&buffer(&b), &clock, &home, &file).unwrap());
    // the pieces of before and after the clip aren't in it: 6.7 s up to 18.7 s
    assert_eq!(Second::read_ends(&home).len(), 6);
    finish_home(&rec, &home);
    let out = beside_it(&m);
    in_step(&out, 5);
    let long: f64 = ask(&out, &["-show_entries", "format=duration"]).parse().unwrap();
    assert!((long - 11.3).abs() < 0.06, "{long}");
    assert!(!home.exists() && file.is_file());
    // another moment: nothing is made, and nothing stays behind
    let far = Clock::row_of(&[(T0 - 100.0, 2.0)]);
    assert!(!clip_pieces(&buffer(&b), &far, &home, &file).unwrap() && !home.exists());
}

#[test]
fn its_pieces_count_from_when_the_recorder_would_have_finished_them() {
    let t = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
    assert_eq!(earlier(t, 50_000), t - Duration::from_millis(50));
    assert_eq!(earlier(t, -16_667), t + Duration::from_micros(16_667));
}

#[test]
fn how_long_the_recorders_pieces_take_is_measured() {
    // a real start: the first one late, the others some ms around 0.16
    let around = [0.71, 0.16, 0.21, 0.171, 0.134, 0.177, 0.131, 0.186];
    let row = |from: usize| (from..from + 8).map(|i| (T0 + 2.0 * (i + 1) as f64 + around[i % 8], 2.0)).collect::<Vec<_>>();
    let w = wait_of(T0, &row(0)).unwrap();
    assert!((w - 0.177).abs() < 0.001, "{w}");
    assert_eq!(wait_of(T0, &row(3)), None, "the first ones are gone: switched on while Echo recorded for a while");
    assert_eq!(wait_of(T0, &row(0)[..4]), None);
    assert_eq!(wait_of(T0 + 5.0, &row(0)), None, "from before that start");
    // out of the buffer
    let dir = std::env::temp_dir().join(format!("echo-wait-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for (i, (t, _)) in row(0).iter().enumerate() {
        fs::write(dir.join(format!("seg_{i:04}.ts")), b"").unwrap();
        at(&dir.join(format!("seg_{i:04}.ts")), *t);
    }
    if cfg!(target_os = "linux") {
        assert!((measured(&dir, T0).unwrap() - 0.177).abs() < 0.001);
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_record_takes_the_pieces_while_it_runs() {
    let Some((m, a, b)) = made("job-record") else { return };
    let (file, _) = first(&m, &a, &(0..12).collect::<Vec<_>>());
    let rec = rec(&m);
    let dir = m.dir.join(liverec::HOME).join("1766000000");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(recfeed::ENDS), (1..=12).map(|i| format!("{:.3}\n", T0 + 2.0 * i as f64)).collect::<String>()).unwrap();
    // a piece from before the Record isn't taken
    let buf = buffer(&b);
    at(&b[10], T0 - 1.0);
    follow(&dir, &|| buf.clone(), &AtomicBool::new(true), &LATE);
    let home = secondfile::home(&dir);
    assert_eq!(Second::read_ends(&home).len(), 10);
    // Echo starts and finds both: the second one waits until the first one is saved
    assert!(left_over(&rec, &home) && home.is_dir() && !beside_it(&m).exists());
    assert!(!left_over(&rec, &dir));
    record_ready(&dir, &file);
    assert!(home.is_dir(), "after a crash the first one gets its bookmarks before this one is made");
    fs::remove_dir_all(&dir).unwrap();
    assert!(left_over(&rec, &home));
    // the game's file stays the newest: the storage limit spares that one
    assert!(modified(&beside_it(&m)).unwrap() < modified(&file).unwrap());
    in_step(&beside_it(&m), 10);
    assert!(!home.exists());
}

/// The recorder's wait is measured again after each of its starts, so while a Record runs its pieces' times can go up by some ms: the last
/// one was taken twice then, and everything before it lay 2 s too early
#[test]
fn a_new_measurement_takes_no_piece_twice() {
    let Some((m, _, b)) = made("job-late") else { return };
    let dir = m.dir.join(liverec::HOME).join("1766000001");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(recfeed::ENDS), format!("{:.3}\n", T0 + 2.0)).unwrap();
    let buf = buffer(&b);
    let (stop, late) = (Arc::new(AtomicBool::new(false)), Arc::new(std::sync::atomic::AtomicI64::new(-120_000)));
    let (d, s, l) = (dir.clone(), stop.clone(), late.clone());
    let w = std::thread::spawn(move || follow(&d, &|| buf.clone(), &s, &l));
    let home = secondfile::home(&dir);
    let began = Instant::now();
    while Second::read_ends(&home).len() < b.len() && began.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(50));
    }
    late.store(-127_000, Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(2300));
    stop.store(true, Ordering::Relaxed);
    w.join().unwrap();
    assert_eq!(Second::read_ends(&home).len(), b.len());
}

#[test]
fn what_was_cut_off_is_finished_at_the_next_start() {
    let Some((m, a, b)) = made("job-left") else { return };
    let (file, clock) = first(&m, &a, &(0..12).collect::<Vec<_>>());
    let rec = rec(&m);
    let home = m.dir.join(liverec::HOME).join("1766000000.second");
    let fill = || {
        let mut s = Second::new(&home);
        for (i, p) in b.iter().enumerate() {
            s.add(p, T0 + 2.7 + 2.0 * (i + 1) as f64).unwrap();
        }
    };
    // the first file was ready, this one not yet
    fill();
    note_first(&home, &file, &clock);
    lock(&BUSY).push(home.clone());
    assert!(left_over(&rec, &home) && home.is_dir(), "somebody works on it");
    lock(&BUSY).retain(|h| *h != home);
    assert!(left_over(&rec, &home));
    in_step(&beside_it(&m), 10);
    // the first one is gone: what is there is saved, without sound
    fill();
    assert!(left_over(&rec, &home) && !home.exists());
    let name = |p: &Path| p.file_name().unwrap().to_string_lossy().into_owned();
    let silent: Vec<PathBuf> = fs::read_dir(&m.dir).unwrap().flatten().map(|e| e.path()).filter(|p| name(p).starts_with("Recording ") && name(p).contains(secondfile::TAIL)).collect();
    assert_eq!(silent.len(), 1, "{silent:?}");
    assert_eq!(ask(&silent[0], &["-select_streams", "a", "-show_entries", "stream=index"]), "");
    assert!(seen(&beside_it(&m)).0.len() > 9);
    // a clip whose first file is gone leaves nothing
    let clip = m.dir.join(liverec::HOME).join("clip-7.second");
    fs::create_dir_all(&clip).unwrap();
    finish_home(&rec, &clip);
    assert!(!clip.exists());
}

/// By hand, next to an Echo that records (it is only read): how far are the two recordings of one monitor apart?
///   ECHO_TRY_SCREEN=DP-2:2560x1440 ECHO_TRY_BUFFER=<its folder with seg_*.ts> ECHO_TRY_FPS=120 ECHO_TRY_WAIT=0.16 (that Echo's) ECHO_TRY_OUT=<folder>
///   cargo test next_to_a_running_echo -- --ignored
/// Both files are left in ECHO_TRY_OUT. Something has to move on that monitor
#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn next_to_a_running_echo() {
    let get = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} is missing"));
    let (screen, from, out) = (get("ECHO_TRY_SCREEN"), PathBuf::from(get("ECHO_TRY_BUFFER")), PathBuf::from(get("ECHO_TRY_OUT")));
    let (name, size) = screen.split_once(':').unwrap();
    let (w, h) = size.split_once('x').unwrap();
    let screen = secondcap::Screen { name: name.into(), w: w.parse().unwrap(), h: h.parse().unwrap(), main: false };
    let (mine, his) = (out.join("mine"), out.join("his"));
    for d in [&mine, &his] { fs::create_dir_all(d).unwrap(); }
    let t0 = SystemTime::now();
    let mut shot = secondcap::start(&screen, &Settings::default(), &mine).unwrap();
    std::thread::sleep(Duration::from_secs(18));
    assert!(shot.runs(), "{:?}", shot.said());
    let mut all: Vec<(SystemTime, PathBuf)> = fs::read_dir(&from).unwrap().flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "ts")).map(|p| (modified(&p).unwrap(), p)).filter(|p| p.0 > t0 + Duration::from_secs(5)).collect();
    all.sort();
    all.pop(); // being written
    let none = Default::default();
    let (mut row, mut list) = (vec![], String::new());
    for (t, p) in &all {
        let to = his.join(p.file_name().unwrap());
        fs::copy(p, &to).unwrap();
        row.push((t.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs_f64(), secondfile::long(&to, &none).unwrap()));
        list += &format!("file '{}'\nduration {}\n", to.display(), row[row.len() - 1].1);
    }
    shot.end();
    eprintln!("{:?}\n{row:?}", shot.said());
    fs::write(out.join("list.txt"), list).unwrap();
    let file = out.join("CS2 2026-12-29 20-00-00 (Echo).mp4");
    assert!(Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "concat", "-safe", "0", "-i"]).arg(out.join("list.txt"))
        .args(["-map", "0", "-c:v", "copy", "-c:a", "aac"]).arg(&file).status().unwrap().success());
    let home = out.join(liverec::HOME).join("clip-1.second");
    LATE.store((secondcap::late(get("ECHO_TRY_FPS").parse().unwrap(), get("ECHO_TRY_WAIT").parse().unwrap()) * 1e6) as i64, Ordering::Relaxed);
    assert!(clip_pieces(&mine, &Clock::row_of(&row), &home, &file).unwrap());
    finish_home(&Recorder::new(Settings { clips_dir: out.to_string_lossy().into(), max_storage_gb: 0, ..Default::default() }), &home);
    assert!(out.join("CS2 2026-12-29 20-00-00 (second monitor) (Echo).mp4").is_file());
}
