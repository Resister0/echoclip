//! Whether a clip's smaller Echo Cloud copy is worth finishing, found out while it is made. 23 Dec 2026: a copy that saved
//! 7 % kept an upload waiting for 50 s. On 15 of my own clips a copy either saved 75-95 % or nothing at all.
//!
//! A clip can be busy at the start and calm later, so how the copy starts proves nothing: it only makes me look closer.
//! Then a few short spots all over the clip are encoded with the same encoder and compared with the same seconds of the
//! clip, and only they can stop the copy. No answer (the encoder has no room for a second job, ffprobe can't read the
//! clip) = the copy is finished like before.
//!
//! - it would save 15 % or more: always finished
//! - 2 to 15 %: finished, unless sending the whole clip on this PC's line takes less time than the rest of the copy
//! - less than 2 %: stopped
//!
//! A clip stopped here gets the mark "guess": uploads go on with the clip itself, and the daily sweep makes the whole copy
//! once when nobody uses the PC. So a wrong guess costs no storage for good.
use super::*;

/// Every picture of the smaller copy keeps its own time. A recording's times are uneven, and ffmpeg rounds them to one
/// step of the frame rate it guesses: a 62 fps clip it took for 58 had 196 of its 2160 pictures at the same moment as
/// another one, and looked choppy on its share page (Dec 2026). 1/90000 s is the step the recordings have.
pub fn keep_times() -> [&'static str; 4] { times_for(save::ffmpeg_major()) }
/// `-fps_mode` came with ffmpeg 5.1. With an older one (Ubuntu 22.04 has 4.4) every smaller copy failed and the whole clip went up.
fn times_for(major: u32) -> [&'static str; 4] {
    [if (1..=5).contains(&major) { "-vsync" } else { "-fps_mode" }, "passthrough", "-enc_time_base", "1:90000"]
}
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

/// What the Echo Cloud copy needs to save to be worth it (else the original goes up).
pub(super) const MIN_SAVING: f64 = 0.15;
/// What a copy made for an upload needs to save: it goes up while it's made, so throwing it away at the end only sent
/// the clip a second time. A Roblox clip took 123 s instead of about 70 over 7 % (23 Dec 2026).
const MIN_SAVING_UP: f64 = 0.02;
/// The server takes no bigger file in parts
const MOST: u64 = 4_900_000_000;

/// What would go up without a smaller copy: the clip itself, an AV1 clip as its H.264 copy (about twice the size).
pub(super) fn copy_base(path: &str, size: u64) -> u64 { if is_av1(path) { size * 2 } else { size } }
/// A copy bigger than this saves too little. An AV1 clip is never given up (3 Dec 2026): its link needs H.264 anyway,
/// and giving up only meant a second, full-size H.264 copy after it (120 fps 1440p: a quarter thrown away, then 518 MB
/// in 53 s, sent only once done). Its limit is just the room the upload in parts reserves on the server (H.264 at
/// about 2x AV1 here; 3x leaves room - "no limit" asked for more than the server takes and nothing went up early).
pub(super) fn copy_limit(path: &str, size: u64, up: bool) -> u64 {
    if is_av1(path) {
        return size.saturating_mul(3).clamp(50_000_000, MOST);
    }
    (copy_base(path, size) as f64 * (1.0 - if up { MIN_SAVING_UP } else { MIN_SAVING })) as u64
}
/// the room an upload in parts asks the server for
pub(super) fn copy_room(path: &str, size: u64) -> u64 { copy_limit(path, size, true).min(MOST) }

/// The mark next to a clip whose copy isn't worth it: `sig` = measured, "sig guess" = from the spots
pub(super) fn marked(no_gain: &Path, sig: &str, sure: bool) -> bool {
    let m = fs::read_to_string(no_gain).unwrap_or_default();
    m.trim() == sig || (!sure && m.trim() == guess_mark(sig))
}
pub(super) fn guess_mark(sig: &str) -> String { format!("{sig} guess") }

const SPOTS: usize = 5;
/// The copy has to go on at least this long (seconds) for the spots to be worth their time
const WORTH: f64 = 8.0;

/// Enough of the copy is there to look closer: 8 % of it, on a long clip 30 seconds. 8 % of a recording of 68 minutes took 277 s to make, and
/// the copy would have been twice as big (24 Dec 2026)
fn started(f: f64, dur: f64) -> bool { f >= 0.08 || f * dur >= 30.0 }

/// (start, length) of the spots in a clip of `dur` seconds
fn spots(dur: f64) -> Vec<(f64, f64)> {
    let len = (dur * 0.025).clamp(1.5, 6.0);
    (0..SPOTS).map(|i| ((dur * (0.1 + 0.2 * i as f64) - len / 2.0).max(0.0), len)).collect()
}

/// The clip's own video: when each packet shows and its size
fn packets(src: &Path, halt: &AtomicBool) -> Vec<(f64, u64)> {
    let mut c = hidden("ffprobe");
    c.args(["-v", "error", "-select_streams", "v:0", "-show_entries", "packet=pts_time,size", "-of", "csv=p=0"]).arg(src);
    output(c, halt).map(|o| read_packets(&String::from_utf8_lossy(&o))).unwrap_or_default()
}
/// What a program prints. None = it failed, or `halt` was set: then it's ended at once, on Windows it keeps the clip from
/// being deleted
fn output(mut c: Command, halt: &AtomicBool) -> Option<Vec<u8>> {
    use std::io::Read;
    if halt.load(Ordering::Relaxed) { return None; }
    let mut child = c.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let (mut all, mut buf) = (Vec::new(), vec![0u8; 65536]);
    let mut pipe = child.stdout.take()?;
    let whole = loop {
        if halt.load(Ordering::Relaxed) { break false; }
        match pipe.read(&mut buf) {
            Ok(0) => break true,
            Ok(n) => all.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break false,
        }
    };
    if !whole { let _ = child.kill(); }
    (child.wait().ok()?.success() && whole).then_some(all)
}
/// Set as soon as nobody waits for the answer any more: the upload was cancelled, the copy is done, another encoder tries
#[derive(Default)]
struct Halt(Arc<AtomicBool>);
impl Drop for Halt {
    fn drop(&mut self) { self.0.store(true, Ordering::Relaxed); }
}
fn read_packets(csv: &str) -> Vec<(f64, u64)> {
    csv.lines().filter_map(|l| {
        let mut it = l.split(',');
        Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
    }).collect()
}
fn between(p: &[(f64, u64)], from: f64, to: f64) -> u64 { p.iter().filter(|x| from <= x.0 && x.0 < to).map(|x| x.1).sum() }

/// `saves` = the share of the clip's size the whole copy would save, `left` = seconds until it's done, `send` = seconds
/// the whole clip takes to send (None = this PC's line isn't measured yet, or nothing waits for it)
fn stops(saves: f64, left: f64, send: Option<f64>) -> bool {
    saves < MIN_SAVING_UP || (saves < MIN_SAVING && send.is_some_and(|s| left > s))
}

/// One clip's copy while it is made
pub(super) struct Guess {
    src: PathBuf,
    size: u64,
    dur: f64,
    send: Option<f64>,
    t0: Instant,
    list: std::cell::OnceCell<Vec<(f64, u64)>>,
    /// the list on its way: a clip of 3 GB on a hard disk takes a while to read
    reading: std::cell::RefCell<Option<mpsc::Receiver<Vec<(f64, u64)>>>>,
    halt: Halt,
    asked: std::cell::Cell<bool>,
    answer: std::cell::RefCell<Option<mpsc::Receiver<Option<f64>>>>,
    /// what the whole copy would save, once the spots said so
    pub saves: std::cell::Cell<Option<f64>>,
}

impl Guess {
    /// `line` = this PC's upload speed in bytes a second (0 = not known), None = no upload waits for this copy
    pub fn new(src: &Path, size: u64, dur: f64, line: Option<f64>) -> Guess {
        let send = line.filter(|l| *l > 0.0).map(|l| size as f64 / l);
        Guess { src: src.into(), size, dur, send, t0: Instant::now(), list: Default::default(), reading: Default::default(), halt: Default::default(), asked: Default::default(), answer: Default::default(), saves: Default::default() }
    }
    /// a new try with another encoder starts over
    pub fn again(&mut self) { *self = Guess { t0: Instant::now(), list: Default::default(), reading: Default::default(), halt: Default::default(), asked: Default::default(), answer: Default::default(), saves: Default::default(), src: std::mem::take(&mut self.src), ..*self }; }

    /// `f` of the copy is done and `made` bytes long: true = stop it. `spot` = the encoder's command for one spot, up to
    /// where its output goes. `cap` = the most bits a second the encoder may use over a longer time ("16M").
    pub fn stop(&self, f: f64, made: u64, cap: Option<&str>, spot: &dyn Fn((f64, f64)) -> Option<Command>) -> bool {
        let left = self.t0.elapsed().as_secs_f64() * (1.0 - f) / f.max(0.001);
        if let Some(rx) = self.answer.borrow().as_ref() {
            if let Ok(Some(saves)) = rx.try_recv() {
                self.saves.set(Some(saves));
            }
            return self.saves.get().is_some_and(|s| stops(s, left, self.send));
        }
        if self.asked.get() || !started(f, self.dur) || left < WORTH {
            return false;
        }
        // far below the clip's size: nothing to look into, so the clip isn't read a second time for it
        if (made as f64) < f * self.size as f64 * 0.4 { return false; }
        if self.list.get().is_none() {
            let mut reading = self.reading.borrow_mut();
            let rx = reading.get_or_insert_with(|| {
                let (tx, rx) = mpsc::channel();
                let (src, halt) = (self.src.clone(), self.halt.0.clone());
                std::thread::spawn(move || { let _ = tx.send(packets(&src, &halt)); });
                rx
            });
            match rx.try_recv() {
                Ok(l) => { let _ = self.list.set(l); }
                Err(_) => return false,
            }
        }
        let Some(list) = self.list.get() else { return false };
        let video: u64 = list.iter().map(|x| x.1).sum();
        let so_far = between(list, 0.0, f * self.dur) as f64 / video.max(1) as f64;
        if so_far <= 0.0 || (made as f64) < so_far * self.size as f64 * (1.0 - MIN_SAVING) {
            return false;
        }
        self.asked.set(true);
        let at = spots(self.dur);
        let own: u64 = at.iter().map(|&(t, len)| between(list, t, t + len)).sum();
        let cap = cap.and_then(|c| c.trim_end_matches('M').parse::<f64>().ok()).map(|m| m * 125_000.0);
        let cmds: Option<Vec<(Command, Option<f64>)>> = at.into_iter().map(|x| Some((spot(x)?, cap.map(|c| c * x.1)))).collect();
        if let (Some(cmds), true) = (cmds, own > 0) {
            let (tx, rx) = mpsc::channel();
            // the copy keeps one sound track (160 kbit/s) next to the video
            let (size, sound, halt) = (self.size as f64, self.dur * 20_000.0, self.halt.0.clone());
            std::thread::spawn(move || {
                let _ = tx.send(spots_size(cmds, &halt).map(|n| 1.0 - (n as f64 / own as f64 * video as f64 + sound) / size));
            });
            *self.answer.borrow_mut() = Some(rx);
        }
        false
    }
}

/// Encodes the spots; how many bytes they came to, None = one of them failed
fn spots_size(cmds: Vec<(Command, Option<f64>)>, halt: &AtomicBool) -> Option<u64> {
    let mut n = 0;
    for (mut c, most) in cmds {
        c.args(["-f", "h264", "pipe:1"]);
        let o = output(c, halt).filter(|o| !o.is_empty())?;
        n += held(o.len() as u64, most);
    }
    Some(n)
}
/// A few seconds on their own may go over the encoder's cap, the whole copy can't: every spot starts with a full buffer.
/// Without this a busy clip came out 22 % bigger in the spots, and its whole copy was 20 % smaller (x264, 23 Dec 2026).
fn held(bytes: u64, most: Option<f64>) -> u64 { most.map_or(bytes, |m| bytes.min(m as u64)) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_ffmpeg_gets_the_option_it_knows() {
        assert!(times_for(4)[0] == "-vsync" && times_for(5)[0] == "-vsync");
        assert!(times_for(6)[0] == "-fps_mode" && times_for(99)[0] == "-fps_mode" && times_for(0)[0] == "-fps_mode");
    }

    /// Real ffmpeg (skipped without one): uneven times come out as they went in
    #[test]
    fn a_smaller_copy_keeps_every_picture_s_own_time() {
        let d = std::env::temp_dir().join(format!("echo-keeptimes-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let (src, copy) = (d.join("src.mp4"), d.join("copy.mp4"));
        let x264 = ["-c:v", "libx264", "-preset", "ultrafast"];
        let ff = |a: &[&str], out: &Path| Command::new("ffmpeg").args(["-v", "error", "-nostdin", "-y"]).args(a).args(keep_times()).args(x264).arg(out).output().is_ok_and(|o| o.status.success());
        let times = |p: &Path| -> Vec<i64> {
            let o = Command::new("ffprobe").args(["-v", "error", "-select_streams", "v", "-show_entries", "packet=pts_time", "-of", "csv=p=0"]).arg(p).output();
            let text = o.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
            let mut t: Vec<i64> = text.lines().filter_map(|l| l.trim_end_matches(',').parse::<f64>().ok()).map(|s| (s * 10_000.0).round() as i64).collect();
            t.sort();
            t
        };
        // 62 pictures a second, each up to 3 ms early or late
        let made = ff(&["-f", "lavfi", "-i", "testsrc2=s=64x64:r=60:d=2", "-vf", "settb=1/90000,setpts='(N*0.0161+0.003*sin(N*1.7))*90000'"], &src);
        if !made || times(&src).is_empty() {
            eprintln!("no ffmpeg with libx264 here - skipped");
            return;
        }
        assert!(ff(&["-i", &src.to_string_lossy()], &copy));
        let (a, b) = (times(&src), times(&copy));
        assert_eq!(a.len(), 120);
        assert!(a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| (x - y).abs() <= 1), "{a:?}\n{b:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_long_clip_is_looked_into_after_half_a_minute_of_it() {
        assert!(started(31.0 / 4084.0, 4084.0) && !started(20.0 / 4084.0, 4084.0));
        // up to six minutes as before
        assert!(started(0.08, 60.0) && !started(0.07, 60.0) && !started(0.079, 360.0));
    }

    #[test]
    fn a_copy_that_saves_a_lot_is_never_stopped() {
        for saves in [0.15, 0.2, 0.5, 0.95] {
            for left in [1.0, 600.0] {
                assert!(!stops(saves, left, None) && !stops(saves, left, Some(0.5)), "{saves} {left}");
            }
        }
        // hardly anything to save: stopped, whatever the line does
        assert!(stops(0.01, 10.0, None) && stops(-0.3, 10.0, Some(500.0)));
        // the clip of 23 Dec: 7 %, 70 s to send
        assert!(stops(0.07, 90.0, Some(70.0)) && !stops(0.07, 40.0, Some(70.0)) && !stops(0.07, 90.0, None));
    }

    /// a clip of 100 s, 1 MB a second, its video busy (3x) for the first 15 s
    fn guess(line: Option<f64>) -> Guess {
        let g = Guess::new(Path::new("/x.mp4"), 100_000_000, 100.0, line);
        let list = (0..1000).map(|i| (i as f64 / 10.0, if i < 150 { 230_770 } else { 76_923 })).collect();
        assert!(g.list.set(list).is_ok());
        Guess { t0: Instant::now() - Duration::from_secs(20), ..g }
    }

    #[test]
    fn the_cap_of_the_encoder_counts_in_the_spots() {
        // 1080p60 at 20 Mbit/s, 16 allowed: a spot of 2 s came out at 25 Mbit/s, the whole copy saves a fifth
        assert_eq!(held(6_250_000, Some(16.0 * 125_000.0 * 2.0)), 4_000_000);
        assert_eq!((held(1_000_000, Some(4_000_000.0)), held(6_250_000, None)), (1_000_000, 6_250_000));
    }

    #[test]
    fn a_program_nobody_waits_for_ends_at_once() {
        let g = guess(None);
        let flag = g.halt.0.clone();
        assert!(!flag.load(Ordering::Relaxed));
        drop(g);
        assert!(flag.load(Ordering::Relaxed));
        if cfg!(unix) {
            let mut c = Command::new("yes");
            c.arg("x");
            let (stop, t0) = (Arc::new(AtomicBool::new(false)), Instant::now());
            let s2 = stop.clone();
            std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(30)); s2.store(true, Ordering::Relaxed); });
            assert!(output(c, &stop).is_none() && t0.elapsed().as_secs() < 5);
            assert_eq!(output({ let mut e = Command::new("echo"); e.arg("hi"); e }, &AtomicBool::new(false)).as_deref(), Some(&b"hi\n"[..]));
        }
    }

    #[test]
    fn a_busy_start_alone_stops_nothing() {
        let g = guess(None);
        // half the clip's size, but so busy at the start that made / f looks like more than the clip
        let made = (between(g.list.get().unwrap(), 0.0, 15.0) / 2) as f64;
        assert!(made / 0.15 > 100_000_000.0);
        assert!(!g.stop(0.15, made as u64, None, &|_| panic!("nothing to look at")));
        assert!(!g.asked.get());
    }

    #[test]
    fn only_the_spots_can_stop_it() {
        let g = guess(None);
        let asked = std::cell::Cell::new(0);
        // as big as the clip so far; the encoder has no room for a second job
        assert!(!g.stop(0.15, 34_000_000, None, &|_| { asked.set(asked.get() + 1); None }));
        assert!(!g.stop(0.5, 80_000_000, None, &|_| { asked.set(asked.get() + 1); None }));
        assert_eq!(asked.get(), 1, "asked once, then left alone");
        for (saves, stop) in [(None, false), (Some(0.4), false), (Some(-0.1), true)] {
            let g = guess(None);
            let (tx, rx) = mpsc::channel();
            *g.answer.borrow_mut() = Some(rx);
            assert!(!g.stop(0.2, 90_000_000, None, &|_| None), "no answer yet");
            tx.send(saves).unwrap();
            assert_eq!(g.stop(0.2, 90_000_000, None, &|_| None), stop, "{saves:?}");
            assert_eq!(g.stop(0.3, 90_000_000, None, &|_| None), stop, "the answer stays");
        }
    }

    #[test]
    fn spots_lie_in_the_clip_and_a_short_rest_is_not_worth_them() {
        for d in [20.0, 92.0, 3600.0] {
            let s = spots(d);
            assert!(s.iter().all(|(t, l)| *t >= 0.0 && t + l <= d) && s.windows(2).all(|w| w[0].0 + w[0].1 < w[1].0), "{d}: {s:?}");
        }
        let g = guess(None);
        assert!(!g.stop(0.9, 95_000_000, None, &|_| panic!("nearly done")));
        assert_eq!(read_packets("0.000000,1200\n0.016,300,\nN/A,5\n\n"), [(0.0, 1200), (0.016, 300)]);
    }

    #[test]
    fn a_guess_keeps_uploads_from_trying_again_but_not_the_sweep() {
        let f = std::env::temp_dir().join(format!("echo-guess-{}", std::process::id()));
        fs::write(&f, guess_mark("5:6")).unwrap();
        assert!(marked(&f, "5:6", false) && !marked(&f, "5:6", true) && !marked(&f, "5:7", false));
        fs::write(&f, "5:6").unwrap();
        assert!(marked(&f, "5:6", false) && marked(&f, "5:6", true));
        let _ = fs::remove_file(&f);
        assert!(!marked(&f, "", false) || guess_mark("").trim() != "", "no mark, no answer");
        assert_eq!(copy_room("x.mp4", 5_300_000_000), 4_900_000_000, "never more than the server takes");
    }
}
