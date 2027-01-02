//! Tests of livemp4.rs with real ffmpeg (skipped without one): the file has to be exactly what ffmpeg itself makes of the same pieces,
//! also after a cut at any place.
use super::*;
use std::process::{Command, Stdio};

fn append(p: &Path, d: &[u8]) -> io::Result<()> {
    OpenOptions::new().append(true).open(p).and_then(|mut f| f.write_all(d))
}
fn ff() -> String {
    std::env::var("ECHO_TEST_FFMPEG").unwrap_or_else(|_| "ffmpeg".into())
}
fn probe(f: &Path, args: &[&str]) -> String {
    let o = Command::new(ff().replace("ffmpeg", "ffprobe")).args(["-v", "error"]).args(args).args(["-of", "csv=p=0"]).arg(f).output().unwrap();
    assert!(o.stderr.is_empty(), "{}: {}", f.display(), String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n").trim().to_string()
}
/// every packet (or, decoded, every picture) of one stream with its time and a checksum
fn all_of(f: &Path, stream: &str, decoded: bool) -> Vec<String> {
    let mut c = Command::new(ff());
    c.args(["-v", "error", "-i"]).arg(f).args(["-map", stream]);
    if !decoded { c.args(["-c", "copy"]); }
    let o = c.args(["-fps_mode", "passthrough", "-f", "framemd5", "-"]).output().unwrap();
    assert!(o.status.success() && o.stderr.is_empty(), "{} {stream}: {}", f.display(), String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).lines().filter(|l| !l.starts_with('#')).map(|l| l.split(',').map(str::trim).collect::<Vec<_>>().join(",")).collect()
}

struct Made {
    dir: PathBuf,
    pieces: Vec<PathBuf>,
    heads: Vec<Vec<u8>>,
    /// for each piece, the sound that goes with it
    sound: Vec<Vec<Packets>>,
    /// what ffmpeg wrote of the same sound
    m4a: PathBuf,
}
impl Drop for Made {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// The encoder's own output can be read back whole. Ubuntu 26.04's SVT-AV1 (2.3.0) makes a last picture no decoder takes, now and
/// then, also in a plain file without Echo.
fn reads_back(ffmpeg: &str, f: &Path) -> bool {
    Command::new(ffmpeg).args(["-v", "error", "-i"]).arg(f).args(["-map", "0:v", "-f", "null", "-"]).output().is_ok_and(|o| o.status.success() && o.stderr.is_empty())
}

/// `n` pieces of 2 s with 3 sound tracks; None = this ffmpeg hasn't got the encoder
fn made(name: &str, enc: &[&str], n: usize) -> Option<Made> {
    let dir = std::env::temp_dir().join(format!("echo-livemp4-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let secs = (n * 2).to_string();
    let ok = Command::new(ff()).args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=320x180:r=60", "-t", &secs]).args(enc)
        .args(["-g", "120", "-pix_fmt", "yuv420p", "-video_track_timescale", "90000", "-f", "segment", "-segment_time", "2", "-reset_timestamps", "1",
            "-segment_format_options", "video_track_timescale=90000", "-segment_format", "mp4"])
        .arg(dir.join("p%03d.mp4")).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    let mut pieces: Vec<PathBuf> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "mp4")).collect();
    pieces.sort();
    if !ok || pieces.len() != n || !pieces.iter().all(|p| reads_back(&ff(), p)) {
        eprintln!("{name}: this ffmpeg can't make the pieces - skipped");
        let _ = fs::remove_dir_all(&dir);
        return None;
    }
    let sound = |out: &std::ffi::OsStr| {
        let mut c = Command::new(ff());
        c.args(["-v", "error", "-y"]);
        for hz in [300, 500, 700] { c.args(["-f", "lavfi", "-i", &format!("sine={hz}:r=48000")]); }
        c.args(["-map", "0", "-map", "1", "-map", "2", "-t", &secs, "-ac", "2", "-c:a", "aac", "-b:a", "160k", "-f", "mp4",
            "-movflags", "+frag_keyframe+empty_moov+default_base_moof", "-frag_duration", "2000000"]).arg(out);
        c
    };
    let m4a = dir.join("sound.m4a");
    assert!(sound(m4a.as_os_str()).status().unwrap().success());
    let mut child = sound("pipe:1".as_ref()).stdout(Stdio::piped()).spawn().unwrap();
    let (mut pipe, mut heads, mut got) = (Pipe::new(child.stdout.take().unwrap()), vec![], vec![]);
    while let Some(h) = pipe.next().unwrap() {
        match h { Heard::Heads(h) => heads = h, Heard::Packets(p) => got.push(p) }
    }
    assert!(child.wait().unwrap().success());
    assert_eq!(heads.len(), 3);
    // the encoder's fragments don't end where the pieces do: the rest goes with the last one
    let mut each: Vec<Vec<Packets>> = (0..n).map(|_| vec![]).collect();
    for (i, p) in got.into_iter().enumerate() {
        let at = &mut each[i.min(n - 1)];
        at.resize(p.len().max(at.len()), Packets::default());
        for (t, p) in p.into_iter().enumerate() { at[t].sizes.extend(p.sizes); at[t].data.extend(p.data); }
    }
    Some(Made { dir, pieces, heads, sound: each, m4a })
}

fn written(m: &Made, name: &str, upto: usize) -> (PathBuf, Live) {
    let dir = m.dir.join(name);
    fs::create_dir_all(&dir).unwrap();
    let mut live = None;
    for i in 0..upto {
        let v = Video::read(&m.pieces[i]).unwrap();
        assert_eq!(v.pictures(), 120);
        let l = live.get_or_insert_with(|| Live::new(&dir, &v, m.heads.clone()).unwrap());
        assert!(v.goes_with(l.kind()));
        l.add(i as u32, &v, (i + 1) as f64 * 2.0, &m.sound[i]).unwrap();
    }
    (dir.join(FILE), live.unwrap())
}
fn names() -> Vec<String> {
    ["Mix", "Desktop", "Voice chat: Discord"].map(String::from).to_vec()
}

const KINDS: [(&str, &[&str]); 5] = [
    ("h264", &["-c:v", "libx264", "-preset", "ultrafast", "-bf", "0"]),
    ("h264-b", &["-c:v", "libx264", "-preset", "veryfast", "-bf", "2", "-flags", "+cgop"]),
    ("hevc", &["-c:v", "libx265", "-preset", "ultrafast", "-bf", "0", "-x265-params", "log-level=none", "-tag:v", "hvc1"]),
    ("av1", &["-c:v", "libsvtav1", "-preset", "10", "-svtav1-params", "lp=2"]),
    ("av1-aom", &["-c:v", "libaom-av1", "-cpu-used", "8", "-usage", "realtime"]),
];

/// While it grows and when it is finished: every picture and every packet is the one that went in, at its time, nothing in between
#[test]
fn the_file_holds_what_went_in_growing_and_finished() {
    for (name, enc) in KINDS {
        let Some(m) = made(name, enc, 5) else { continue };
        // what ffmpeg makes of the same pieces
        let (list, want) = (m.dir.join("list.txt"), m.dir.join("want.mp4"));
        fs::write(&list, m.pieces.iter().map(|p| format!("file '{}'\nduration 2\n", p.display())).collect::<String>()).unwrap();
        assert!(Command::new(ff()).args(["-v", "error", "-y", "-f", "concat", "-safe", "0", "-i"]).arg(&list).args(["-c", "copy"]).arg(&want).status().unwrap().success());
        let pictures: Vec<String> = all_of(&want, "0:v", true).iter().map(|l| l.rsplit(',').next().unwrap().to_string()).collect();
        assert_eq!(pictures.len(), 600, "{name}");
        let (f, mut live) = written(&m, "a", 5);
        for finished in [false, true] {
            if finished { live.finish(&names()).unwrap(); }
            let got = all_of(&f, "0:v", true);
            assert_eq!(got.iter().map(|l| l.rsplit(',').next().unwrap().to_string()).collect::<Vec<_>>(), pictures, "{name}, finished: {finished}");
            // evenly 60 a second from the first to the last
            let times: Vec<f64> = probe(&f, &["-select_streams", "v:0", "-show_entries", "frame=pts_time"]).lines().map(|l| l.trim_matches(',').parse().unwrap()).collect();
            assert!(times.iter().enumerate().all(|(i, t)| (t - i as f64 / 60.0).abs() < 0.0002), "{name}, finished: {finished}: {:?}", &times[..3]);
            for t in 0..3 {
                // the packet's own checksum: one for what goes along with it (how much of the start to leave out) can follow
                let sums = |v: Vec<String>| v.iter().map(|l| l.split(',').nth(5).unwrap().to_string()).collect::<Vec<_>>();
                assert_eq!(sums(all_of(&f, &format!("0:a:{t}"), false)), sums(all_of(&m.m4a, &format!("0:a:{t}"), false)), "{name}: sound {t}, finished: {finished}");
            }
        }
        let secs: f64 = probe(&f, &["-show_entries", "format=duration"]).parse().unwrap();
        assert!((secs - 10.0).abs() < 0.05, "{name}: {secs} s");
        // the encoder's silent start is left out
        assert_eq!(probe(&f, &["-select_streams", "a", "-show_entries", "stream=start_time"]).lines().map(|l| l.trim_matches(',').parse::<f64>().unwrap()).fold(0.0, |a: f64, b| a.max(b.abs())), 0.0);
        assert_eq!(probe(&f, &["-select_streams", "a", "-show_entries", "stream_tags=handler_name"]), names().join("\n"));
        // Echo's own reader of clips understands it
        assert_eq!(super::super::mp4box::sound_tracks(&f).iter().map(|t| t.name.clone()).collect::<Vec<_>>(), names());
        let v = super::super::mp4box::video_info(&f).unwrap();
        assert!((v.w, v.h) == (320, 180) && (v.fps - 60.0).abs() < 0.01, "{v:?}");
        // and back again, for the case that something is wrong with the index
        let (len, before) = (live.len(), fs::metadata(&f).unwrap().len());
        assert!(before > len);
        live.unfinish().unwrap();
        assert_eq!((fs::metadata(&f).unwrap().len(), all_of(&f, "0:v", true).len()), (len, 600));
    }
}

/// Cut off at many places, with zeros, with the side files short: everything up to the last whole piece is there, and it goes on from it
#[test]
fn a_file_that_was_cut_off_loses_only_its_last_piece() {
    let Some(m) = made("cut", KINDS[0].1, 5) else { return };
    let (f, live) = written(&m, "whole", 5);
    let ends: Vec<u64> = fs::read_to_string(m.dir.join("whole").join(PIECES)).unwrap().lines().map(|l| Added::read(l).unwrap().end).collect();
    assert_eq!((ends.len(), ends[4]), (5, live.len()));
    drop(live);
    let again = |name: &str, spoil: &dyn Fn(&Path)| -> (PathBuf, Live) {
        let d = m.dir.join(name);
        fs::create_dir_all(&d).unwrap();
        for e in fs::read_dir(f.parent().unwrap()).unwrap().flatten() { fs::copy(e.path(), d.join(e.file_name())).unwrap(); }
        spoil(&d);
        let l = Live::reopen(&d, 30, &|_| true).unwrap();
        (d.join(FILE), l)
    };
    let cut = |p: PathBuf, n: u64| OpenOptions::new().write(true).open(p).unwrap().set_len(n).unwrap();
    let zeros = |p: PathBuf, from: u64| { let n = fs::metadata(&p).unwrap().len(); cut(p.clone(), from); cut(p, n) };
    let last = ends[4] - ends[3];
    type Case<'a> = (&'a str, usize, Box<dyn Fn(&Path) + 'a>);
    let cases: Vec<Case> = vec![
        ("nothing", 5, Box::new(|_| {})),
        ("in-its-head", 4, Box::new(|d| cut(d.join(FILE), ends[3] + 20))),
        ("in-its-data", 4, Box::new(|d| cut(d.join(FILE), ends[3] + last / 2))),
        ("one-byte-short", 4, Box::new(|d| cut(d.join(FILE), ends[4] - 1))),
        ("zeros", 3, Box::new(|d| zeros(d.join(FILE), ends[2] + 1000))),
        ("line-not-whole", 4, Box::new(|d| { let n = fs::metadata(d.join(PIECES)).unwrap().len(); cut(d.join(PIECES), n - 3) })),
        ("lines-zeroed", 4, Box::new(|d| { let n = fs::metadata(d.join(PIECES)).unwrap().len(); zeros(d.join(PIECES), n - 9) })),
        ("sizes-short", 4, Box::new(|d| { let n = fs::metadata(side(d, 2)).unwrap().len(); cut(side(d, 2), n - 4) })),
        ("sizes-zeroed", 4, Box::new(|d| { let n = fs::metadata(side(d, 0)).unwrap().len(); zeros(side(d, 0), n - 24) })),
        // written on past its last line, and the front already changed by a Stop that didn't get further
        ("too-long", 5, Box::new(|d| { append(&d.join(FILE), &[7; 5000]).unwrap(); append(&side(d, 1), &[1; 40]).unwrap() })),
    ];
    for (name, want, spoil) in &cases {
        let (f, mut live) = again(name, spoil.as_ref());
        assert_eq!((live.count()[0], live.secs()), (*want as u64 * 120, *want as f64 * 2.0), "{name}");
        assert_eq!((live.last(), live.place_of(1)), (Some(*want as u32 - 1), Some((2.0, 4.0))), "{name}");
        // the pieces after it go in again, as they would after a drive that came back
        for i in *want..5 {
            live.add(i as u32, &Video::read(&m.pieces[i]).unwrap(), (i + 1) as f64 * 2.0, &m.sound[i]).unwrap();
        }
        live.finish(&names()).unwrap();
        assert_eq!(all_of(&f, "0:v", true).len(), 600, "{name}");
        assert_eq!(all_of(&f, "0:a:1", false).len(), all_of(&m.m4a, "0:a:1", false).len(), "{name}");
    }
}

/// A piece that can't be written leaves nothing behind
#[test]
fn a_write_that_fails_can_be_tried_again() {
    let Some(m) = made("again", KINDS[0].1, 3) else { return };
    let (f, mut live) = written(&m, "a", 2);
    let (len, v) = (live.len(), Video::read(&m.pieces[2]).unwrap());
    // the last table can't be written: all before it is in the files already
    let (at, away) = (side(f.parent().unwrap(), 3), m.dir.join("away"));
    fs::rename(&at, &away).unwrap();
    assert!(live.add(2, &v, 6.0, &m.sound[2]).is_err());
    assert_eq!((live.len(), fs::metadata(&f).unwrap().len()), (len, len));
    fs::rename(&away, &at).unwrap();
    live.open_again().unwrap();
    live.add(2, &v, 6.0, &m.sound[2]).unwrap();
    live.finish(&names()).unwrap();
    assert_eq!(all_of(&f, "0:v", true).len(), 360);
}

/// 13.5 hours without recording them: places over 4 GB, times over 32 bits, and the index is still written in seconds
#[test]
fn half_a_day_has_room() {
    let Some(m) = made("long", KINDS[0].1, 1) else { return };
    let (f, mut live) = written(&m, "a", 1);
    let line = Added::read(fs::read_to_string(f.parent().unwrap().join(PIECES)).unwrap().lines().next().unwrap()).unwrap();
    let n = 24_300u32;
    let gap = 700_000; // 17 GB with holes in between, the drive holds only what was written
    let rows: Vec<Vec<u8>> = (0..4).map(|t| fs::read(side(f.parent().unwrap(), t)).unwrap()).collect();
    let data = { let mut b = vec![0; (line.end - line.at) as usize]; live.f.seek(SeekFrom::Start(line.at)).unwrap(); live.f.read_exact(&mut b).unwrap(); b };
    for (t, r) in rows.iter().enumerate() { append(&side(f.parent().unwrap(), t), &r.repeat(n as usize - 1)).unwrap(); }
    for i in 1..n {
        let at = line.at + i as u64 * gap;
        live.note(&Added { end: at + data.len() as u64, at, ..line.clone() });
    }
    // only the last piece's data is really there
    live.f.seek(SeekFrom::Start(live.len - data.len() as u64)).unwrap();
    live.f.write_all(&data).unwrap();
    let t0 = std::time::Instant::now();
    live.finish(&names()).unwrap();
    eprintln!("13.5 hours: the index took {:.1} s, {} MB", t0.elapsed().as_secs_f64(), (fs::metadata(&f).unwrap().len() - live.len()) / 1_000_000);
    assert!(live.len() > 1 << 33 && live.time > u32::MAX as u64);
    let secs: f64 = probe(&f, &["-show_entries", "format=duration"]).parse().unwrap();
    assert!((secs - n as f64 * 2.0).abs() < 1.0, "{secs}");
    // the last pictures of it can be shown
    let o = Command::new(ff()).args(["-v", "error", "-ss", &format!("{}", n * 2 - 2), "-i"]).arg(&f).args(["-map", "0:v", "-f", "framemd5", "-"]).output().unwrap();
    assert!(o.stderr.is_empty(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout).lines().filter(|l| !l.starts_with('#')).count(), 120);
}

/// The encoder gives its last sound after the last picture: it goes in alone, and is there again after a cut
#[test]
fn sound_alone_goes_on_after_the_last_piece() {
    let Some(m) = made("tail", KINDS[0].1, 3) else { return };
    let dir = m.dir.join("a");
    fs::create_dir_all(&dir).unwrap();
    let vs: Vec<Video> = m.pieces.iter().map(|p| Video::read(p).unwrap()).collect();
    assert!((vs[0].secs() - 2.0).abs() < 0.001, "{}", vs[0].secs());
    let mut live = Live::new(&dir, &vs[0], m.heads.clone()).unwrap();
    for (i, v) in vs.iter().enumerate() { live.add(i as u32, v, (i + 1) as f64 * 2.0, &[]).unwrap(); }
    for s in &m.sound { live.add_sound(s).unwrap(); }
    live.add_sound(&[]).unwrap();
    drop(live);
    let mut live = Live::reopen(&dir, 30, &|_| true).unwrap();
    assert_eq!((live.last(), live.secs()), (Some(2), 6.0));
    live.finish(&names()).unwrap();
    let f = dir.join(FILE);
    assert_eq!((all_of(&f, "0:v", true).len(), all_of(&f, "0:a:2", false).len()), (360, all_of(&m.m4a, "0:a:2", false).len()));
}

/// A virus scanner holds one small file while a piece goes in, and another one while the first is cut back: the rows of a failed try stay
/// behind, and the next ones still have to be in their place
#[test]
fn what_a_failed_write_leaves_behind_shifts_nothing() {
    let Some(m) = made("left", KINDS[0].1, 5) else { return };
    let (f, mut live) = written(&m, "a", 2);
    let dir = f.parent().unwrap();
    for (t, junk) in [(0, 36), (1, 8), (3, 4)] {
        OpenOptions::new().append(true).open(side(dir, t)).unwrap().write_all(&vec![7u8; junk]).unwrap();
    }
    OpenOptions::new().append(true).open(dir.join(PIECES)).unwrap().write_all(b"123 half a li").unwrap();
    for i in 2..5 {
        live.add(i as u32, &Video::read(&m.pieces[i]).unwrap(), (i as f64 + 1.0) * 2.0, &m.sound[i]).unwrap();
    }
    drop(live);
    let mut live = Live::reopen(dir, 5, &|_| false).unwrap();
    assert_eq!((live.last(), live.pieces()), (Some(4), 5));
    live.finish(&names()).unwrap();
    assert_eq!(all_of(&f, "0:v", true).len(), 600);
    // one that lost its end: nothing goes in after a hole
    live.unfinish().unwrap();
    let small = OpenOptions::new().write(true).open(side(dir, 2)).unwrap();
    small.set_len(small.metadata().unwrap().len() - 40).unwrap();
    assert!(live.open_again().is_err());
    assert!(live.add(5, &Video::read(&m.pieces[4]).unwrap(), 12.0, &m.sound[4]).is_err());
}

/// The small files are gone or don't go with the recording, and its pieces were deleted: the file isn't touched, ffmpeg can still read it
#[test]
fn a_file_is_never_cut_down_to_a_damaged_index() {
    let Some(m) = made("damaged", KINDS[0].1, 4) else { return };
    let (f, mut live) = written(&m, "a", 4);
    let (dir, long) = (f.parent().unwrap(), live.len());
    let asked = std::cell::RefCell::new(vec![]);
    let gone = |last: Option<u32>| { asked.borrow_mut().push(last); false };
    // finished, and the last step missing: that's no damage, all of it is there
    live.finish(&names()).unwrap();
    drop(live);
    assert_eq!(Live::reopen(dir, 3, &gone).unwrap().pieces(), 4);
    let keep = |p: &Path| (p.to_path_buf(), fs::read(p).unwrap());
    for small in [side(dir, 0), side(dir, 2), dir.join(PIECES)] {
        let (p, was) = keep(&small);
        fs::remove_file(&p).unwrap();
        assert_eq!(Live::reopen(dir, 3, &gone).err().unwrap(), DAMAGED);
        // only its end is missing
        fs::write(&p, &was[..was.len() - 30]).unwrap();
        assert_eq!(Live::reopen(dir, 3, &gone).err().unwrap(), DAMAGED);
        assert_eq!(f.metadata().unwrap().len(), long);
        fs::write(&p, &was).unwrap();
    }
    assert_eq!(asked.borrow().as_slice(), [None, Some(2), None, Some(2), None, Some(2)]);
    // and a new one never starts over it
    assert!(Live::new(dir, &Video::read(&m.pieces[0]).unwrap(), m.heads.clone()).is_err());
    assert_eq!(f.metadata().unwrap().len(), long);
    assert_eq!(all_of(&f, "0:v", false).len(), 480);
    // the pieces are there: it goes on after the last whole one
    fs::write(dir.join(PIECES), b"").unwrap();
    assert_eq!(Live::reopen(dir, 3, &|_| true).unwrap().pieces(), 0);
    remove(dir);
    assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
}

/// The recorder starts again in the middle and shows its pictures 3 later than decoded, where they were shown at once before (or the other way
/// round): the pictures stay where their sound is
#[test]
fn pieces_with_and_without_a_delay_stay_in_time() {
    let Some(m) = made("delay", KINDS[0].1, 4) else { return };
    let frame = TICKS as i32 / 60;
    for late_first in [true, false] {
        let dir = m.dir.join(format!("d{late_first}"));
        fs::create_dir_all(&dir).unwrap();
        let video = |i: usize| {
            let mut v = Video::read(&m.pieces[i]).unwrap();
            if (i < 2) == late_first { v.pictures.iter_mut().for_each(|p| p.2 += 3 * frame); }
            v
        };
        let mut live = Live::new(&dir, &video(0), m.heads.clone()).unwrap();
        for i in 0..4 { live.add(i as u32, &video(i), (i as f64 + 1.0) * 2.0, &m.sound[i]).unwrap(); }
        for finished in [false, true] {
            if finished { live.finish(&names()).unwrap(); }
            let times: Vec<f64> = probe(&dir.join(FILE), &["-select_streams", "v", "-show_entries", "packet=pts_time"]).lines().map(|l| l.trim_matches(',').parse().unwrap()).collect();
            assert_eq!(times.len(), 480);
            for (i, t) in times.iter().enumerate() { assert!((t - i as f64 / 60.0).abs() < 0.001, "late first {late_first}, finished {finished}: picture {i} at {t}"); }
        }
    }
}
