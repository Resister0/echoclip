//! Tests of liverec.rs with real ffmpeg (skipped without one): pieces as the buffer writes them, a white flash and a beep at every second.
use super::*;

fn ff() -> String {
    std::env::var("ECHO_TEST_FFMPEG").unwrap_or_else(|_| "ffmpeg".into())
}

struct Made {
    dir: PathBuf,
    pieces: Vec<PathBuf>,
}
impl Drop for Made {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// `n` pieces of 2 s at 120 pictures a second. AV1 comes as Matroska with plain sound, the others as MPEG-TS with s302m
fn made(name: &str, enc: &[&str], tracks: usize, size: &str, n: usize) -> Option<Made> {
    let dir = std::env::temp_dir().join(format!("echo-liverec-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("buf")).unwrap();
    let (beep, secs) = ("if(lt(mod(t\\,1)\\,0.05)\\,sin(2*PI*1000*t)\\,0)", n * 2);
    let mut c = Command::new(ff());
    c.args(["-v", "error", "-y", "-f", "lavfi", "-i", &format!("color=black:s={size}:r=120:d={secs},drawbox=c=white:t=fill:enable='lt(mod(t\\,1)\\,0.05)'"),
        "-f", "lavfi", "-i", &format!("aevalsrc=0.5*{beep}|0.5*{beep}:s=48000:d={secs}"), "-map", "0:v"]);
    for _ in 0..tracks { c.args(["-map", "1:a"]); }
    let av1 = enc.iter().any(|e| e.contains("av1"));
    c.args(enc).args(["-af", "asetnsamples=4096", "-g", "240", "-pix_fmt", "yuv420p"]).args(if av1 { ["-c:a", "pcm_s16le", "-strict", "-2"] } else { ["-c:a", "s302m", "-strict", "-2"] })
        .args(["-f", "segment", "-segment_time", "2", "-reset_timestamps", "1", "-segment_format", if av1 { "matroska" } else { "mpegts" }]).arg(dir.join("buf").join("seg_%04d.ts"));
    let ok = c.stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    let mut pieces = recfeed::pieces_in(&dir.join("buf"));
    pieces.sort();
    if !ok || pieces.len() < n {
        eprintln!("{name}: this ffmpeg can't make the pieces - skipped");
        let _ = fs::remove_dir_all(&dir);
        return None;
    }
    pieces.truncate(n);
    Some(Made { dir, pieces })
}
const H264: &[&str] = &["-c:v", "libx264", "-preset", "ultrafast", "-bf", "0"];
const HEVC: &[&str] = &["-c:v", "libx265", "-preset", "ultrafast", "-x265-params", "bframes=0:log-level=none"];
const AV1: &[&str] = &["-c:v", "libsvtav1", "-preset", "12", "-svtav1-params", "scd=0:lp=2"];

/// a Record of `pieces` up to Stop, `between` is called after each piece
fn run(m: &Made, name: &str, pieces: &[PathBuf], between: &mut dyn FnMut(usize, &mut Rec)) -> (PathBuf, Box<Rec>) {
    // the folder's name is in the name of the small file in the temp folder
    let dir = m.dir.join(format!("{}-{name}", m.dir.file_name().unwrap().to_string_lossy()));
    fs::create_dir_all(&dir).unwrap();
    recfeed::write_info(&dir, 1_766_000_000);
    let mut r = Box::new(Rec::new(dir.clone()));
    for (i, p) in pieces.iter().enumerate() {
        assert!(r.queue(p, 1_766_000_002.0 + i as f64 * 2.0, None), "piece {i}");
        while r.step(false) {}
        between(i, &mut r);
    }
    (dir, r)
}
fn saved(m: &Made, dir: &Path) -> (PathBuf, recjoin::Times) {
    let rec = Recorder::new(Settings { clips_dir: m.dir.join("clips").to_string_lossy().into(), app_tracks: true, ..Default::default() });
    let out = dir.with_extension("mp4");
    let times = rec.finish_to(dir, &out, &|_, _| {}).unwrap();
    assert!(!dir.join(livemp4::FILE).exists(), "moved, not copied");
    (out, times)
}
fn ask(f: &Path, args: &[&str]) -> String {
    let o = Command::new(ff().replace("ffmpeg", "ffprobe")).args(["-v", "error"]).args(args).args(["-of", "csv=p=0"]).arg(f).output().unwrap();
    assert!(o.stderr.is_empty(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}
/// (pictures, beeps, flashes, the widest gap between a beep and its flash in ms), looking at sound track `t`
fn sync(f: &Path, t: usize) -> (usize, usize, usize, f64) {
    sync_from(f, t, 0)
}

/// without the first `skip` beeps
fn sync_from(f: &Path, t: usize, skip: usize) -> (usize, usize, usize, f64) {
    let o = Command::new(ff()).args(["-v", "error", "-i"]).arg(f).args(["-map", &format!("0:a:{t}"), "-ac", "1", "-ar", "48000", "-f", "s16le", "-"]).output().unwrap();
    assert!(o.stderr.is_empty(), "{}", String::from_utf8_lossy(&o.stderr));
    let s: Vec<i16> = o.stdout.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
    let (mut beeps, mut i) = (vec![], 0);
    while i < s.len() {
        if s[i].unsigned_abs() > 4000 { beeps.push(i as f64 / 48000.0); i += 24000; } else { i += 1; }
    }
    let o = Command::new(ff().replace("ffmpeg", "ffprobe")).args(["-v", "error", "-f", "lavfi"]).arg(format!("movie='{}',signalstats", ff_path(f)))
        .args(["-show_entries", "frame=pts_time:frame_tags=lavfi.signalstats.YAVG", "-of", "csv=p=0"]).output().unwrap();
    assert!(o.stderr.is_empty(), "{}", String::from_utf8_lossy(&o.stderr));
    let (mut flashes, mut before, mut n) = (vec![], 0.0, 0);
    for l in String::from_utf8_lossy(&o.stdout).lines() {
        let v: Vec<f64> = l.split(',').filter_map(|x| x.parse().ok()).collect();
        let [at, light, ..] = v[..] else { continue };
        if light > 100.0 && before <= 100.0 { flashes.push(at); }
        (before, n) = (light, n + 1);
    }
    let worst = beeps.iter().zip(&flashes).skip(skip).map(|(a, b)| (a - b).abs() * 1000.0).fold(0.0, f64::max);
    (n, beeps.len(), flashes.len(), worst)
}

/// From the first second to the last, in H.264 and AV1: every picture is there, the sound fits, and only the pieces of the last seconds
/// were ever on the drive
#[test]
fn a_record_is_ready_when_it_stops_and_its_sound_fits() {
    for (name, enc) in [("h264", H264), ("av1", AV1)] {
        let Some(m) = made(name, enc, 7, "160x120", 15) else { continue };
        let mut most = 0;
        let (dir, mut r) = run(&m, "a", &m.pieces, &mut |i, r| if i > 10 { most = most.max(raw_pieces(&r.dir).len()) });
        assert!(most <= 14, "{name}: {most} pieces at once");
        r.close(&|_| {}).unwrap();
        drop(r);
        assert!(raw_pieces(&dir).is_empty() && is_live(&dir));
        let (f, times) = saved(&m, &dir);
        assert_eq!(times.ends().len(), 15);
        for t in [0, 6] {
            let (n, beeps, flashes, worst) = sync(&f, t);
            assert_eq!((n, beeps, flashes), (3600, 30, 30), "{name}, track {t}");
            assert!(worst < 2.0, "{name}: sound {worst:.1} ms off the picture");
        }
        let secs: f64 = ask(&f, &["-show_entries", "format=duration"]).parse().unwrap();
        assert!((secs - 30.0).abs() < 0.05, "{name}: {secs} s");
        assert_eq!(ask(&f, &["-select_streams", "a", "-show_entries", "stream=index"]).lines().count(), 7);
    }
}

/// The encoder is killed, twice; Echo is killed; the PC comes back with the last fragment half written: nothing is missing, because the pieces
/// go only when all of them is in the file
#[test]
fn an_encoder_or_echo_that_dies_costs_nothing() {
    let Some(m) = made("dies", H264, 7, "160x120", 15) else { return };
    let kill = |r: &mut Rec| if let Some(v) = &mut r.voice { v.enc.kill() };
    let (a, mut r) = run(&m, "encoder", &m.pieces, &mut |i, r| if i == 8 || i == 12 { kill(r) });
    r.close(&|_| {}).unwrap();
    drop(r);
    let (b, mut r) = run(&m, "echo", &m.pieces, &mut |_, _| {});
    kill(&mut r);
    drop(r);
    // the drive still holds what came after the first look
    let (c, mut r) = run(&m, "power", &m.pieces, &mut |i, r| if i >= 9 { r.synced.0 = Arc::new(AtomicU8::new(WRITES)) });
    kill(&mut r);
    drop(r);
    let half = fs::File::options().write(true).open(c.join(livemp4::FILE)).unwrap();
    half.set_len(half.metadata().unwrap().len() - 700).unwrap();
    for d in [&a, &b, &c] {
        let (f, _) = saved(&m, d);
        let (n, beeps, flashes, worst) = sync(&f, 6);
        assert_eq!((n, beeps, flashes), (3600, 30, 30), "{}", d.display());
        assert!(worst < 2.0, "{}: sound {worst:.1} ms off the picture", d.display());
    }
}

/// A piece with a good start and nothing readable after it costs its own 2 seconds. One that somebody else holds open is waited for
#[test]
fn a_broken_piece_costs_only_itself_and_a_held_one_nothing() {
    let Some(m) = made("broken", H264, 3, "160x120", 12) else { return };
    let mut p = m.pieces.clone();
    let bad = m.dir.join("bad.ts");
    let mut b = fs::read(&p[8]).unwrap();
    for pk in b.as_chunks_mut::<188>().0.iter_mut().skip(2) { pk[1..].fill(0xFF); }
    fs::write(&bad, b).unwrap();
    p[8] = bad;
    let (dir, mut r) = run(&m, "a", &p, &mut |_, r| r.next_try = Instant::now());
    r.close(&|_| {}).unwrap();
    drop(r);
    let (f, times) = saved(&m, &dir);
    let (n, _, flashes, worst) = sync(&f, 2);
    assert_eq!((n, flashes, times.ends().len()), (2640, 22, 11));
    // the sound of the piece after it can start a few ms after its picture: the beginning of that beep was in the broken one
    assert!(worst < 10.0, "sound {worst:.1} ms off the picture");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let open = |r: &Rec, how| fs::set_permissions(r.dir.join("raw/000008.ts"), fs::Permissions::from_mode(how)).unwrap();
        let (dir, mut r) = run(&m, "b", &m.pieces, &mut |i, r| {
            if i == 8 { open(r, 0o000); }
            r.next_try = Instant::now();
        });
        open(&r, 0o644);
        r.close(&|_| {}).unwrap();
        drop(r);
        assert_eq!(sync(&saved(&m, &dir).0, 2).0, 2880);
    }
}

/// Stopped after three pieces, or with fewer sound tracks at its start
#[test]
fn a_short_record_and_one_that_starts_without_all_its_sound() {
    let (Some(m), Some(few)) = (made("short", H264, 7, "160x120", 9), made("few", H264, 1, "160x120", 2)) else { return };
    let (dir, mut r) = run(&m, "a", &m.pieces[..3], &mut |_, _| {});
    r.close(&|_| {}).unwrap();
    drop(r);
    assert_eq!(sync(&saved(&m, &dir).0, 6).0, 720);
    let all: Vec<PathBuf> = few.pieces.iter().chain(&m.pieces).cloned().collect();
    let (dir, mut r) = run(&m, "b", &all, &mut |_, _| {});
    r.close(&|_| {}).unwrap();
    drop(r);
    let (f, times) = saved(&m, &dir);
    let (n, _, _, worst) = sync(&f, 6);
    assert_eq!((n, times.ends().len()), (2160, 9), "the two first pieces are left out, not the tracks");
    assert!(worst < 2.0);
}

/// Another size in the middle: two recordings, each whole
#[test]
fn another_size_starts_a_second_recording() {
    let (Some(m), Some(other)) = (made("size", H264, 3, "160x120", 9), made("size2", H264, 3, "320x240", 8)) else { return };
    let all: Vec<PathBuf> = m.pieces.iter().chain(&other.pieces).cloned().collect();
    let (dir, mut r) = run(&m, "a", &all, &mut |_, _| {});
    r.close(&|_| {}).unwrap();
    drop(r);
    for (d, pictures, wide) in [(dir.with_extension("1"), 2160, "160"), (dir.clone(), 1920, "320")] {
        let (f, times) = saved(&m, &d);
        let (n, _, _, worst) = sync(&f, 2);
        assert_eq!((n, times.ends().len()), (pictures, pictures / 240), "{}", d.display());
        assert!(worst < 2.0, "{}: {worst:.1} ms", d.display());
        assert_eq!(ask(&f, &["-select_streams", "v", "-show_entries", "stream=width"]), wide);
        fs::rename(&f, m.dir.join(format!("{wide}.mp4"))).unwrap();
    }
}

/// Pictures half a step apart are fine, broken ones aren't
#[test]
fn a_few_lost_frames_are_no_fault_of_the_file() {
    let d = std::env::temp_dir().join(format!("echo-liverec-steps-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let f = d.join("a.mp4");
    let ok = Command::new(ff()).args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=160x90:r=60:d=4"])
        .args(["-vf", "setpts='(PTS*1500+if(gte(N,60),760,0)+if(gte(N,100),760,0)-if(eq(mod(N,20),0),760,0))'/1500", "-fps_mode", "passthrough", "-enc_time_base:v", "1:90000"])
        .args(["-video_track_timescale", "90000", "-c:v", "libx264", "-preset", "ultrafast", "-bf", "0"]).arg(&f).output().is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("no ffmpeg here that can make the file - skipped");
        return;
    }
    let on_the_grid = Command::new(ff()).args(["-v", "error", "-i"]).arg(&f).args(["-f", "null", "-"]).output().unwrap();
    assert!(String::from_utf8_lossy(&on_the_grid.stderr).contains("monoton"), "the file has to be one ffmpeg complains about");
    assert_eq!(decodes(&f, 0.0), Ok(()));
    let mut b = fs::read(&f).unwrap();
    let at = b.windows(4).position(|w| w == b"mdat").unwrap() + 20_000;
    b[at..at + 6000].fill(0);
    fs::write(&f, b).unwrap();
    assert!(decodes(&f, 0.0).is_err());
    fs::remove_dir_all(&d).unwrap();
}

/// A trial that fails, and a finished file that isn't right: the recording comes out the other way
#[test]
fn when_the_new_way_fails_the_old_one_has_every_piece() {
    let Some(m) = made("fails", H264, 3, "160x120", 9) else { return };
    let (dir, mut r) = run(&m, "a", &m.pieces, &mut |_, r| r.failed |= r.live.is_some());
    assert!(r.failed && r.close(&|_| {}).is_err());
    r.old_way().close();
    let (v, raw) = recfeed::contents(&dir).unwrap();
    assert_eq!((v.len(), raw.len(), is_live(&dir), dir.join(AGAIN).exists()), (9, 0, false, false));
    // cut off in the middle of that: the pieces are put back
    let (dir, r) = run(&m, "b", &m.pieces, &mut |_, r| r.failed |= r.live.is_some());
    drop(r);
    fs::copy(dir.join(ENDS), dir.join("raw").join(ENDS)).unwrap();
    fs::rename(dir.join("raw"), dir.join(AGAIN)).unwrap();
    fs::remove_file(dir.join(livemp4::FILE)).unwrap();
    fs::create_dir_all(dir.join("v")).unwrap();
    assert!(put_back(&dir));
    assert_eq!((recfeed::contents(&dir).unwrap().1.len(), is_live(&dir), dir.join(AGAIN).exists()), (9, false, false));
    // the index: ffmpeg makes the file of the fragments
    let (dir, mut r) = run(&m, "c", &m.pieces, &mut |_, _| {});
    r.close(&|_| {}).unwrap();
    drop(r);
    let rec = Recorder::new(Settings { clips_dir: m.dir.to_string_lossy().into(), ..Default::default() });
    let out = m.dir.join("copy.mp4");
    rec.copy_growing(&dir.join(livemp4::FILE), &out, 18.0, &[], &|_, _| {}).unwrap();
    let (n, beeps, _, worst) = sync(&out, 2);
    assert!(n == 2160 && beeps == 18 && worst < 2.0, "{n} pictures, {beeps} beeps, {worst:.1} ms");
    // no name for the finished file (its folder is gone): nothing has changed, and it's saved the next time
    assert!(rec.finish_to(&dir, &m.dir.join("no").join("c.mp4"), &|_, _| {}).is_err());
    assert!(is_live(&dir) && ready(&dir));
    // Echo ended when it was finished and had no name yet
    rec.finish_record(&dir, &m.dir.join("c.saving.tmp"), &|_, _| {}).unwrap();
    assert!(is_live(&dir) && ready(&dir) && !m.dir.join("c.saving.tmp").exists());
    #[cfg(target_os = "linux")]
    another_drive(&rec, &m, &dir);
    assert_eq!(sync(&saved(&m, &dir).0, 0).0, 2160);
}

#[test]
fn an_app_on_another_device_is_mixed_in_only_while_it_was_there() {
    // two frames of 7 tracks a second apart would be long: the times are checked at 0 and at the end of a short sound
    let n = RATE as usize / 100;
    let mut pcm = vec![0u8; n * 28];
    for f in pcm.as_chunks_mut::<28>().0 {
        f[0..2].copy_from_slice(&30000i16.to_le_bytes());
        f[16..18].copy_from_slice(&9000i16.to_le_bytes());
        f[18..20].copy_from_slice(&(-50i16).to_le_bytes());
    }
    let left = |d: &[u8], i: usize| (i16::from_le_bytes([d[i * 28], d[i * 28 + 1]]), i16::from_le_bytes([d[i * 28 + 2], d[i * 28 + 3]]));
    let mut a = pcm.clone();
    mix_in(&mut a, 7, &[(4, Some(vec![(0.0, 0.005)]))]);
    assert_eq!((left(&a, 0), left(&a, n - 1)), ((i16::MAX, -50), (30000, 0)), "as loud as it gets, never around to the other side");
    mix_in(&mut pcm, 7, &[(4, None)]);
    assert_eq!(left(&pcm, n - 1), (i16::MAX, -50));
}

/// A first picture of 300 kB, as at 1440p with a high bitrate: ffmpeg has to look further than usual, or the small MP4 can't be started
#[test]
fn a_piece_with_a_big_first_picture_is_taken() {
    let dir = std::env::temp_dir().join(format!("echo-liverec-big-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for (name, enc) in [("h264.ts", &["-c:v", "libx264", "-preset", "ultrafast", "-qp", "12"][..]), ("hevc.ts", &["-c:v", "libx265", "-preset", "ultrafast", "-x265-params", "qp=12:log-level=error"])] {
        let p = dir.join(name);
        let made = Command::new(ff()).args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=1280x720:r=10:d=1,noise=alls=60:allf=t", "-f", "lavfi", "-i", "sine=440:r=48000:d=1", "-map", "0:v", "-map", "1:a", "-ac", "2"])
            .args(enc).args(["-pix_fmt", "yuv420p", "-c:a", "s302m", "-strict", "-2", "-f", "mpegts"]).arg(&p).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
        if !made {
            eprintln!("{name}: this ffmpeg can't make it - skipped");
            continue;
        }
        assert!(p.metadata().unwrap().len() > 2_000_000);
        let x = take_apart(&p, &dir.join("small.mp4"), name == "hevc.ts", None).map_err(|e| format!("{name}: {e}")).unwrap();
        assert_eq!((x.video.pictures(), x.tracks), (10, 1), "{name}");
    }
    let _ = fs::remove_dir_all(&dir);
}

/// FAT32 ends a file at 4 GB: the first part has room for its index below that, and nothing is missing between the two
#[test]
fn a_drive_that_ends_a_file_early_gives_two_whole_recordings() {
    let Some(m) = made("limit", H264, 7, "160x120", 16) else { return };
    let (dir, mut r) = run(&m, "a", &m.pieces, &mut |i, r| if i == 12 { r.most = r.live.as_ref().map_or(0, |l| l.len() + l.index_len()) + 4_000_000 });
    assert!(dir.with_extension("1").is_dir());
    r.close(&|_| {}).unwrap();
    drop(r);
    let mut all = 0;
    for d in [dir.with_extension("1"), dir.clone()] {
        assert!(is_live(&d));
        let (f, times) = saved(&m, &d);
        // the second part's first few ms of sound lie in the first part's last piece (a piece has whole blocks of 4096), so its first beep is short
        let (n, beeps, flashes, worst) = sync_from(&f, 6, (d == dir) as usize);
        assert!(sync(&f, 6).3 < 86.0);
        let want = times.ends().len() * 2;
        assert_eq!((n, flashes), (want * 120, want), "{}", d.display());
        // the last packet of the first part reaches a few ms into the next beep, and a packet can't be cut
        assert!(beeps == want || (d != dir && beeps == want + 1), "{}: {beeps} beeps, not {want}", d.display());
        assert!(worst < 2.0, "{}: {worst:.1} ms", d.display());
        let secs: Vec<f64> = ask(&f, &["-show_entries", "stream=duration"]).lines().filter_map(|l| l.trim_matches(',').parse().ok()).collect();
        assert!(secs.iter().all(|s| (s - times.ends().len() as f64 * 2.0).abs() < 0.05), "{secs:?}");
        all += n;
    }
    assert_eq!(all, 16 * 240);
}

/// The part after a split that goes the old way: its pieces and their times keep their numbers
#[test]
fn the_second_part_can_go_the_old_way() {
    let (Some(m), Some(other)) = (made("size3", H264, 1, "160x120", 8), made("size4", H264, 1, "320x240", 8)) else { return };
    let all: Vec<PathBuf> = m.pieces.iter().chain(&other.pieces).cloned().collect();
    let (dir, mut r) = run(&m, "a", &all, &mut |i, r| if i == 14 { r.failed = true });
    assert!(first_of(&dir) == 8 && r.close(&|_| {}).is_err());
    r.old_way().close();
    let (v, raw) = recfeed::contents(&dir).unwrap();
    assert_eq!((v.len(), raw.len()), (8, 0));
    assert_eq!(recjoin::Times::of(&dir, v.first().map(|x| &x.0)).ends(), (8..16).map(|i| 1_766_000_002.0 + i as f64 * 2.0).collect::<Vec<_>>());
    assert_eq!(saved(&m, &dir.with_extension("1")).1.ends().len(), 8);
}

/// Not a single piece goes before its sound is in the file, also when no encoder can be started any more
#[test]
fn the_last_pieces_stay_until_their_sound_is_in() {
    let Some(m) = made("mute", H264, 7, "160x120", 12) else { return };
    let (dir, mut r) = run(&m, "a", &m.pieces, &mut |_, _| {});
    r.mute = true;
    if let Some(v) = &mut r.voice { v.enc.kill(); }
    r.close(&|_| {}).unwrap();
    assert!(raw_pieces(&dir).len() >= 3);
    drop(r);
    let (n, beeps, flashes, worst) = sync(&saved(&m, &dir).0, 6);
    assert_eq!((n, beeps, flashes), (2880, 24, 24));
    assert!(worst < 2.0, "{worst:.1} ms");
}

/// The drive was away and came back without the last things it was told: they are taken again from the pieces
#[test]
fn what_the_drive_lost_is_taken_again() {
    let Some(m) = made("lost", H264, 7, "160x120", 16) else { return };
    let (dir, mut r) = run(&m, "a", &m.pieces, &mut |i, r| if i == 12 {
        for f in ["a3.siz", livemp4::PIECES] {
            let f = fs::File::options().write(true).open(r.dir.join(f)).unwrap();
            f.set_len(f.metadata().unwrap().len() - 30).unwrap();
        }
    } else { r.next_write = Instant::now() });
    let t = Instant::now();
    while r.lost && t.elapsed() < Duration::from_secs(5) { r.step(false); }
    r.close(&|_| {}).unwrap();
    assert!(!r.lost);
    drop(r);
    let (f, times) = saved(&m, &dir);
    let (n, beeps, flashes, worst) = sync(&f, 6);
    assert_eq!((n, beeps, flashes, times.ends().len()), (3840, 32, 32, 16));
    assert!(worst < 2.0, "{worst:.1} ms");
}

/// Pieces that couldn't all be taken the old way are put back, and ones that were taken aren't touched
#[cfg(unix)]
#[test]
fn a_piece_is_never_deleted_before_it_is_kept_elsewhere() {
    use std::os::unix::fs::PermissionsExt as _;
    let Some(m) = made("kept", H264, 3, "160x120", 9) else { return };
    let (dir, r) = run(&m, "a", &m.pieces, &mut |_, r| r.failed |= r.live.is_some());
    let held = |d: &str, how| fs::set_permissions(dir.join(d).join("000004.ts"), fs::Permissions::from_mode(how)).unwrap();
    held("raw", 0o000);
    r.old_way().close();
    assert_eq!((recfeed::contents(&dir).unwrap().1.len(), dir.join("v").exists(), dir.join(AGAIN).exists()), (9, false, false));
    held("raw", 0o644);
    // all were taken, only the copies couldn't be deleted: the next start must not put those back
    let (dir, r) = run(&m, "b", &m.pieces, &mut |_, r| r.failed |= r.live.is_some());
    r.old_way().close();
    fs::create_dir_all(dir.join(AGAIN)).unwrap();
    fs::copy(&m.pieces[0], dir.join(AGAIN).join("000000.ts")).unwrap();
    fs::write(dir.join(TAKEN), b"").unwrap();
    assert!(ready(&dir) && !dir.join(AGAIN).exists());
    assert_eq!(recfeed::contents(&dir).unwrap().0.len(), 9);
}

/// A good piece that failed once, for a reason that has nothing to do with it, isn't called broken
#[test]
fn a_good_piece_is_never_left_out() {
    let Some(m) = made("good", H264, 3, "160x120", 12) else { return };
    let (dir, mut r) = run(&m, "a", &m.pieces, &mut |i, r| if i == 9 {
        (r.tries, r.suspect) = (1, true);
        let p = r.line[0].clone();
        r.trouble(&p, "a test", false);
        r.next_try = Instant::now();
    });
    r.close(&|_| {}).unwrap();
    assert!(left_out(&dir).is_empty() && !dir.join("aside").exists());
    // a copy that stopped in the middle isn't a saved recording
    let rec = Recorder::new(Settings { clips_dir: m.dir.to_string_lossy().into(), ..Default::default() });
    assert!(rec.copy_growing(&dir.join(livemp4::FILE), &m.dir.join("short.mp4"), 3600.0, &[], &|_, _| {}).is_err());
}

/// The small files are gone and the pieces were deleted: ffmpeg makes the recording of the fragments
#[test]
fn a_recording_without_its_index_is_still_saved() {
    let Some(m) = made("bare", H264, 3, "160x120", 9) else { return };
    let (dir, mut r) = run(&m, "a", &m.pieces, &mut |_, _| {});
    assert!(r.close(&|_| {}).unwrap());
    drop(r);
    for f in [livemp4::PIECES, "a1.siz"] { fs::remove_file(dir.join(f)).unwrap(); }
    let rec = Recorder::new(Settings { clips_dir: m.dir.to_string_lossy().into(), app_tracks: true, ..Default::default() });
    let out = m.dir.join("bare.mp4");
    rec.finish_to(&dir, &out, &|_, _| {}).unwrap();
    let (n, beeps, flashes, worst) = sync(&out, 2);
    assert!((n, beeps, flashes) == (2160, 18, 18) && worst < 2.0, "{n}, {beeps}, {flashes}, {worst:.1} ms");
    recfeed::clear(&dir);
    assert!(!dir.exists());
}

/// The game's folder is on another drive: copied there, and the drive that couldn't write the copy gets it once more
#[cfg(target_os = "linux")]
fn another_drive(rec: &Recorder, m: &Made, dir: &Path) {
    let there = PathBuf::from("/dev/shm").join(m.dir.file_name().unwrap());
    if fs::create_dir_all(&there).is_err() || fs::rename(dir.join(TRIED), there.join(TRIED)).is_ok() {
        return; // it's the same one here
    }
    fs::write(there.join("says-no"), b"").unwrap();
    let out = there.join("far.mp4");
    let r = rec.finish_to(dir, &out, &|_, _| {});
    let (long, near) = (out.metadata().map_or(0, |m| m.len()), dir.join(livemp4::FILE).metadata().unwrap().len());
    let left = fs::read_dir(&there).unwrap().count();
    let _ = fs::remove_dir_all(&there);
    assert!(r.is_ok() && long == near && left == 1, "{long} of {near}, {left} files");
}

/// The recorder goes on in H.264 by itself when HEVC fails, and the other way round: two recordings, and not one piece called broken
#[test]
fn another_codec_starts_a_second_recording() {
    let (Some(h264), Some(hevc)) = (made("codec4", H264, 3, "160x120", 9), made("codec5", HEVC, 3, "160x120", 9)) else { return };
    for (name, a, b) in [("down", &hevc, &h264), ("up", &h264, &hevc)] {
        let all: Vec<PathBuf> = a.pieces.iter().chain(&b.pieces).cloned().collect();
        let (dir, mut r) = run(&h264, name, &all, &mut |_, _| {});
        r.close(&|_| {}).unwrap();
        drop(r);
        assert!(!dir.with_extension("2").exists() && !dir.join("aside").exists(), "{name}");
        for d in [dir.with_extension("1"), dir] {
            let (n, beeps, flashes, worst) = sync(&saved(&h264, &d).0, 2);
            assert!((n, flashes) == (2160, 18) && (18..=19).contains(&beeps) && worst < 6.0, "{name} {}: {n}, {beeps}, {flashes}, {worst:.1} ms", d.display());
        }
    }
}

/// HEVC of the same size out of another encoder, after a restart in the middle: ffmpeg takes the header out of the pictures, so all after that
/// would be read with the wrong one
#[test]
fn another_hevc_encoder_starts_a_second_recording() {
    const OTHER: &[&str] = &["-c:v", "libx265", "-preset", "medium", "-x265-params", "bframes=0:ctu=32:ref=3:log-level=none"];
    let (Some(a), Some(b)) = (made("enc4", HEVC, 1, "160x120", 8), made("enc5", OTHER, 1, "160x120", 8)) else { return };
    let all: Vec<PathBuf> = a.pieces.iter().chain(&b.pieces).cloned().collect();
    let (dir, mut r) = run(&a, "a", &all, &mut |_, _| {});
    r.close(&|_| {}).unwrap();
    drop(r);
    assert!(!dir.with_extension("2").exists());
    for d in [dir.with_extension("1"), dir] {
        let (n, _, flashes, worst) = sync(&saved(&a, &d).0, 0);
        assert!((n, flashes) == (1920, 16) && worst < 6.0, "{}: {n}, {flashes}, {worst:.1} ms", d.display());
    }
}

/// The size changes while the drive is away: the pieces it lost come first again, and none is left out or taken twice
#[test]
fn a_split_while_the_drive_was_away_keeps_the_order() {
    let (Some(m), Some(other)) = (made("away4", H264, 3, "160x120", 10), made("away5", H264, 3, "320x240", 8)) else { return };
    let all: Vec<PathBuf> = m.pieces.iter().chain(&other.pieces).cloned().collect();
    let (dir, mut r) = run(&m, "a", &all, &mut |i, r| if i == 13 {
        // 9 is taken, 10 has the other size and is next; the drive forgot what it was told last
        assert_eq!((r.line[0].n, r.waiting.len()), (10, 0));
        let f = fs::File::options().write(true).open(r.dir.join(livemp4::PIECES)).unwrap();
        f.set_len(f.metadata().unwrap().len() - 5).unwrap();
        (r.lost, r.next_write) = (true, Instant::now());
        let p = r.line[0].clone();
        // not now: 9 and maybe more come first again
        assert!(r.split().is_err() && r.line[0].n < p.n && first_of(&r.dir) == 0);
    });
    r.close(&|_| {}).unwrap();
    drop(r);
    let mut n = 0;
    for i in ["1", "2", "3"] {
        let d = dir.with_extension(i);
        if d.is_dir() { n += sync(&saved(&m, &d).0, 1).0; }
    }
    assert_eq!(n + sync(&saved(&m, &dir).0, 1).0, 18 * 240);
    assert!(!dir.with_extension("2").exists(), "one split");
}

/// The drive says it couldn't write something it had taken: that part is anything now, also when the next answer is yes
#[test]
fn what_a_drive_refused_is_written_once_more() {
    let Some(m) = made("no", H264, 3, "160x120", 22) else { return };
    let spoil = |r: &Rec| {
        use std::io::Seek as _;
        let mut f = fs::File::options().write(true).open(r.dir.join(livemp4::FILE)).unwrap();
        f.seek(std::io::SeekFrom::End(-40_000)).unwrap();
        f.write_all(&[0u8; 20_000]).unwrap();
    };
    for at_stop in [false, true] {
        // `sure` = how long the file was at the latest when the drive was asked last. Only what came after that can be lost: with a yes that
        // came just before, the test once broke sound that was safe, and that nobody writes again
        let (mut said, mut spoiled, mut asked, mut sure) = (false, false, 0, 0);
        let (dir, mut r) = run(&m, if at_stop { "stop" } else { "run" }, &m.pieces, &mut |i, r| {
            let long = fs::metadata(r.dir.join(livemp4::FILE)).map_or(0, |m| m.len());
            if r.synced.1 != asked {
                (asked, sure) = (r.synced.1, long);
            }
            if !at_stop && !spoiled && i >= 11 && long > sure + 40_000 {
                fs::write(r.dir.join("says-no"), b"").unwrap();
                spoil(r);
                spoiled = true;
            }
            std::thread::sleep(Duration::from_millis(30));
            said |= r.refusals > 0;
            r.next_write = Instant::now();
        });
        if at_stop {
            fs::write(dir.join("says-no"), b"").unwrap();
        }
        assert!(r.close(&|_| {}).unwrap());
        assert!(at_stop || said);
        assert_eq!((r.refusals, r.lost, raw_pieces(&dir).len()), (1, false, 0));
        drop(r);
        let f = saved(&m, &dir).0;
        let o = Command::new(ff()).args(["-v", "error", "-i"]).arg(&f).args(["-map", "0", "-f", "null", "-"]).output().unwrap();
        assert!(o.stderr.is_empty(), "{}", String::from_utf8_lossy(&o.stderr));
        let (n, beeps, flashes, worst) = sync(&f, 2);
        assert!((n, beeps, flashes) == (5280, 44, 44) && worst < 2.0, "{n}, {beeps}, {flashes}, {worst:.1} ms");
    }
}

/// The last lines of the times are lost with the drive: bookmarks go by them
#[test]
fn the_times_come_back_with_the_pieces() {
    let Some(m) = made("times", H264, 1, "160x120", 14) else { return };
    let (dir, mut r) = run(&m, "a", &m.pieces, &mut |i, r| if i == 9 {
        let text = fs::read_to_string(r.dir.join(ENDS)).unwrap();
        fs::write(r.dir.join(ENDS), &text[..text.len() - 30]).unwrap();
        (r.lost, r.next_write) = (true, Instant::now());
    });
    r.close(&|_| {}).unwrap();
    drop(r);
    assert_eq!(saved(&m, &dir).1.ends(), (0..14).map(|i| 1_766_000_002.0 + i as f64 * 2.0).collect::<Vec<_>>());
}

/// An encoder that stands still without ending is ended after a while, and hears the pieces again
#[cfg(unix)]
#[test]
fn an_encoder_that_stands_still_holds_nothing_up() {
    let Some(m) = made("still", H264, 7, "160x120", 14) else { return };
    let (dir, mut r) = run(&m, "a", &m.pieces, &mut |i, r| if i == 9 {
        let id = r.voice.as_ref().unwrap().enc.id();
        assert!(Command::new("kill").args(["-STOP", &id.to_string()]).status().unwrap().success());
    });
    let t = Instant::now();
    r.close(&|_| {}).unwrap();
    assert!(t.elapsed() < Duration::from_secs(20), "{:?}", t.elapsed());
    drop(r);
    let (n, beeps, flashes, worst) = sync(&saved(&m, &dir).0, 6);
    assert!((n, beeps, flashes) == (3360, 28, 28) && worst < 2.0, "{n}, {beeps}, {flashes}, {worst:.1} ms");
}

/// No encoder starts any more, also not when the file is finished: the pieces whose sound is missing get a recording of their own.
/// Echo hears that the encoder is gone before the next piece, or only after it (a busy PC, 29 Dec 2026: this test counted on the first)
#[test]
fn sound_that_never_came_in_is_not_thrown_away() { no_sound_any_more("rest", false); }
#[test]
fn sound_that_never_came_in_heard_late() { no_sound_any_more("rest2", true); }

fn no_sound_any_more(name: &str, late: bool) {
    let Some(m) = made(name, H264, 3, "160x120", 12) else { return };
    let (dir, mut r) = run(&m, "a", &m.pieces, &mut |_, _| {});
    r.mute = true;
    let v = r.voice.as_mut().unwrap();
    v.enc.kill();
    if late {
        // its end isn't heard while piece 8 goes in
        let (open, from) = std::sync::mpsc::channel();
        v.from = from;
        assert!(r.step(true));
        drop(open);
    } else {
        let t0 = Instant::now();
        while !r.dead && t0.elapsed() < Duration::from_secs(20) { r.hear(); std::thread::sleep(Duration::from_millis(5)); }
    }
    assert!(!r.close(&|_| {}).unwrap());
    assert!(raw_pieces(&dir).len() >= 3);
    drop(r);
    fs::write(dir.join("mute"), b"").unwrap();
    let (f, _) = saved(&m, &dir);
    let pictures = sync(&f, 0).0;
    let mut rest: Vec<u32> = recfeed::pieces_in(&dir.with_extension("rest").join("raw")).iter().filter_map(|p| number(p)).collect();
    rest.sort();
    // 0 to 7 were in the file; the sound of 7 wasn't, and 8 to 11 waited. Heard late, the pictures of 8 are in it too, and its piece
    // is kept all the same
    assert_eq!(pictures, if late { 2160 } else { 1920 }, "{name}");
    assert!(rest[0] <= 7 && rest.iter().copied().eq(rest[0]..12), "{name}: {rest:?}");
}

/// After a split the first part's last pieces couldn't be deleted (a virus scanner): nobody joins them with pieces of another size
#[test]
fn pieces_of_the_part_before_belong_to_nobody() {
    let (Some(m), Some(other)) = (made("before4", H264, 1, "160x120", 8), made("before5", H264, 1, "320x240", 8)) else { return };
    let all: Vec<PathBuf> = m.pieces.iter().chain(&other.pieces).cloned().collect();
    let (dir, mut r) = run(&m, "a", &all, &mut |i, r| if i == 14 {
        fs::copy(&m.pieces[7], r.dir.join("raw").join("000007.ts")).unwrap();
        r.failed = true;
    });
    assert!(r.close(&|_| {}).is_err());
    assert_eq!(recfeed::contents(&dir).unwrap().1.len(), 8);
    r.old_way().close();
    assert_eq!(recfeed::contents(&dir).map(|(v, raw)| (v.len(), raw.len())).unwrap(), (8, 0));
}

/// A piece that can't be copied at Stop is tried again: the buffer is gone a moment later
#[cfg(unix)]
#[test]
fn a_piece_at_stop_gets_more_than_one_try() {
    use std::os::unix::fs::PermissionsExt as _;
    let Some(m) = made("late", H264, 1, "160x120", 1) else { return };
    let dir = m.dir.join("a");
    fs::create_dir_all(dir.join("raw")).unwrap();
    let may = |how| fs::set_permissions(dir.join("raw"), fs::Permissions::from_mode(how)).unwrap();
    let mut t = Taker::Live(Box::new(Rec::new(dir.clone())));
    may(0o500);
    assert!(!t.take(&m.pieces[0], 1_766_000_002.0, None, false));
    // held by a virus scanner, for longer than one look takes: that isn't an empty piece
    let hold = |how| fs::set_permissions(&m.pieces[0], fs::Permissions::from_mode(how)).unwrap();
    hold(0o000);
    let after = |ms, f: &(dyn Fn() + Sync), t: &mut Taker, last| std::thread::scope(|s| {
        s.spawn(move || { std::thread::sleep(Duration::from_millis(ms)); f(); });
        t.take(&m.pieces[0], 1_766_000_002.0, None, last)
    });
    let other = m.dir.join("b");
    fs::create_dir_all(&other).unwrap();
    let mut held = Taker::Live(Box::new(Rec::new(other.clone())));
    assert!(after(1500, &|| hold(0o644), &mut held, true));
    assert_eq!((raw_pieces(&other).len(), fs::read_to_string(other.join(ENDS)).unwrap().as_str()), (1, "1766000002.000\n"));
    let ok = std::thread::scope(|s| {
        s.spawn(|| { std::thread::sleep(Duration::from_millis(700)); may(0o700); });
        t.take(&m.pieces[0], 1_766_000_002.0, None, true)
    });
    assert!(ok && raw_pieces(&dir).len() == 1 && fs::read_to_string(dir.join(ENDS)).unwrap().lines().count() == 1);
}
