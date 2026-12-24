//! Plays a Community clip straight from its address. It has an mpv of its own on a thread of its own, so Echo's player, the one for
//! my clips, never gives up its place, and a slow connection never holds the window. mpv draws each frame into memory; the window
//! is only told that there is a new one and picks up the newest when it gets to it.
use crate::mpv::{Mpv, UPDATE_FRAME};
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub type Frame = SharedPixelBuffer<Rgba8Pixel>;

#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Load(String),
    /// the next Load starts at this second
    From(f64),
    Pause(bool),
    /// after a drag: plays on from there, also when that is the end
    On,
    /// to this second; true = still dragging, the next one may already be on its way
    Seek(f64, bool),
    /// 0 to 100
    Volume(f64),
    Speed(f64),
    /// how many real pixels wide the picture is on screen, and how round its corners are there
    Wide(u32, u32),
    /// over and over without its sound (under the mouse in a list); before Load
    Loop,
    Stop,
}

enum Msg {
    Do(Do),
    Frame,
}

/// what the player's side knows about how a clip plays, for the log (clipnote.rs)
#[derive(Clone, Debug, Default)]
pub struct Made {
    pub fps: f64,
    pub size: (i32, i32),
    pub decoder: String,
    pub draw: super::clipnote::Took,
}

/// what the bar under the picture shows
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now {
    pub at: f64,
    pub dur: f64,
    /// how far it's here already, in seconds
    pub ahead: f64,
    pub paused: bool,
    /// waits for the connection
    pub wait: bool,
    pub end: bool,
    pub failed: bool,
}

#[derive(Default)]
struct Shared {
    frame: Mutex<Option<Frame>>,
    now: Mutex<Now>,
    made: Mutex<Made>,
    /// the window was told and didn't come yet: telling it again would only pile up
    told: AtomicBool,
}

pub struct Player {
    tx: Sender<Msg>,
    s: Arc<Shared>,
}

impl Player {
    /// `tell` is called on the player's thread when there is something new to take
    pub fn start(tell: impl Fn() + Send + 'static) -> Player {
        let (tx, rx) = channel();
        let s = Arc::new(Shared::default());
        let (t2, s2) = (tx.clone(), s.clone());
        std::thread::spawn(move || {
            run(rx, t2, s2, tell);
            crate::memtrim::give_back();
        });
        Player { tx, s }
    }
    pub fn go(&self, d: Do) {
        let _ = self.tx.send(Msg::Do(d));
    }
    /// the newest frame, if there is a new one, and where it stands
    pub fn take(&self) -> (Option<Frame>, Now) {
        self.s.told.store(false, Ordering::SeqCst);
        (self.s.frame.lock().unwrap_or_else(|e| e.into_inner()).take(), self.s.now.lock().unwrap_or_else(|e| e.into_inner()).clone())
    }
    pub fn made(&self) -> Made {
        self.s.made.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.go(Do::Stop);
    }
}

/// The jumps while the line is dragged, paced like in Echo's own player (ed_play.rs): one at a time, each waits for the picture of the one
/// before (sent on every move they cancelled each other and the video stood still). Exact ones where this PC is quick enough; else
/// keyframes, and the exact picture once the mouse rests.
#[derive(Default)]
struct Drag {
    want: Option<f64>,
    pace: crate::ed_play::ExactPace,
    /// a keyframe is shown for this second, since then
    near: Option<(f64, Instant)>,
}
const REST: Duration = Duration::from_millis(150);
impl Drag {
    /// what to send now: (second, exact)
    fn next(&mut self, shown: bool, now: Instant) -> Option<(f64, bool)> {
        if !shown {
            return None;
        }
        if let Some(t) = self.want.take() {
            let exact = self.pace.exact();
            self.near = (!exact).then_some((t, now));
            return Some((t, exact));
        }
        let (t, _) = self.near.take_if(|(_, at)| now.duration_since(*at) > REST)?;
        Some((t, true))
    }
}

/// A clip that didn't open or broke off is loaded again by itself: most often the server or the line was gone for a moment (22 Dec 2026: two
/// clips in one second). Three times, each a little later; only then does the page say that it doesn't play.
#[derive(Default)]
struct Again {
    tries: usize,
    /// when to load it again, and from which second on
    due: Option<(Instant, f64)>,
}
/// a clip that takes longer to show its first picture gets a line in the log
const SLOW: Duration = Duration::from_millis(1500);
const LATER: [Duration; 3] = [Duration::from_millis(700), Duration::from_millis(2000), Duration::from_millis(4000)];
impl Again {
    /// it failed while it stood at `at`; false = that was the last try
    fn plan(&mut self, at: f64, now: Instant) -> bool {
        let Some(wait) = LATER.get(self.tries) else { return false };
        self.tries += 1;
        self.due = Some((now + *wait, at.max(0.0)));
        true
    }
    /// the second to load it from, once it's time
    fn next(&mut self, now: Instant) -> Option<f64> {
        self.due.take_if(|(at, _)| now >= *at).map(|(_, from)| from)
    }
    /// it plays: the next failure starts from the first try again
    fn played(&mut self, since: f64) {
        if since > 5.0 {
            self.tries = 0;
        }
    }
}

/// (it ended, it broke off): when the connection goes for good mpv says "end" in the middle of the clip as well
fn ended(eof: bool, at: f64, dur: f64) -> (bool, bool) {
    let near = dur <= 0.0 || dur - at < 2.0;
    (eof && near, eof && !near)
}

/// the size mpv draws at: as wide as the picture on screen, 16:9, at most 1920 (Full HD; a bigger clip is scaled down)
pub fn size(wide: u32) -> (i32, i32) {
    let w = wide.clamp(320, 1920) & !15;
    (w as i32, (w * 9 / 16) as i32)
}

/// mpv's thread: there is a new frame
extern "C" fn woke(ctx: *mut c_void) {
    // SAFETY: ctx is the boxed Sender in run(); it is freed only after mpv and its render context are gone.
    let tx = unsafe { &*(ctx as *const Sender<Msg>) };
    let _ = tx.send(Msg::Frame);
}

fn run(rx: Receiver<Msg>, tx: Sender<Msg>, s: Arc<Shared>, tell: impl Fn()) {
    // dropped in the opposite order: mpv first, then what its callback points at
    let ctx = Box::new(tx);
    let born = Instant::now();
    // frames come out in memory; "Play clips without the graphics card" holds here too
    let hwdec = if crate::mpv::ON_CPU.load(Ordering::Relaxed) { "no" } else { "auto-copy-safe" };
    let started = Mpv::new(hwdec, None).and_then(|mut m| m.create_sw_render_context(woke, &*ctx as *const Sender<Msg> as *mut c_void).map(|_| m));
    let say = |f: Option<Frame>, n: Now| {
        let fresh = f.is_some();
        if let Some(f) = f {
            *s.frame.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
        }
        let mut old = s.now.lock().unwrap_or_else(|e| e.into_inner());
        if (fresh || *old != n) && !s.told.swap(true, Ordering::SeqCst) {
            tell();
        }
        *old = n;
    };
    let m = match started {
        Ok(m) => m,
        Err(e) => {
            crate::lib_net::log_line(&format!("community: the player didn't start: {e}"));
            say(None, Now { failed: true, ..Default::default() });
            return;
        }
    };
    // it comes over the internet: more read ahead than for the files on this PC, and no waiting for a minute. What was watched stays
    // for going back, up to 16 MB (mpv's own limit is 50): with the 32 ahead that is all of a usual clip
    for (k, v) in [("cache", "yes"), ("demuxer-max-bytes", "32MiB"), ("demuxer-max-back-bytes", "16MiB"), ("network-timeout", "15"), ("user-agent", crate::lib_net::UA)] {
        m.set(k, v);
    }
    // the window has stood still for seconds when somebody opened a clip (24 Dec 2026): the log says when mpv was ready and when the first picture came
    let ready = born.elapsed();
    let (mut asked, mut waits, mut known) = (born, true, false);
    let (mut wh, mut loaded, mut failed) = (size(960), false, false);
    let mut round = 0;
    let mut drag = Drag::default();
    // what's loaded, whether the person paused it, where it stood last and from where it has played since it was loaded
    let (mut url, mut held, mut stood, mut from) = (String::new(), false, 0.0, 0.0);
    let mut again_at = Again::default();
    // loaded again but not playing yet, and where somebody jumped to meanwhile
    let (mut opening, mut wish) = (false, None);
    loop {
        // while the line is dragged it looks more often: the next jump goes out as soon as the last one shows its picture
        let first = match rx.recv_timeout(Duration::from_millis(if drag.want.is_some() || drag.near.is_some() || !m.seek_shown() { 12 } else if loaded { 120 } else { 1000 })) {
            Ok(x) => Some(x),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let (mut frame, mut again) = (false, false);
        for x in first.into_iter().chain(rx.try_iter()) {
            match x {
                Msg::Frame => frame = true,
                Msg::Do(Do::Stop) => {
                    m.set("pause", "yes"); // silent now: closing mpv takes a moment
                    return;
                }
                Msg::Do(Do::Load(u)) => {
                    (loaded, failed, held, stood, url) = (true, false, false, from, u);
                    (opening, wish) = (false, None);
                    again_at = Again::default();
                    m.take_failed();
                    asked = Instant::now();
                    m.command(&["loadfile", &url, "replace"]);
                    m.set("pause", "no");
                }
                Msg::Do(Do::From(t)) => {
                    from = t.max(0.0);
                    m.set("start", &format!("{from:.3}"));
                }
                Msg::Do(Do::Pause(on)) => {
                    held = on;
                    // play at the end starts over
                    if !on && !opening && again_at.due.is_none() && m.val("eof-reached").as_deref() == Some("yes") {
                        m.command(&["seek", "0", "absolute"]);
                    }
                    m.set("pause", if on { "yes" } else { "no" });
                }
                Msg::Do(Do::On) => {
                    held = false;
                    m.set("pause", "no");
                }
                // it's about to be loaded again: from there then
                Msg::Do(Do::Seek(t, _)) if again_at.due.is_some() => {
                    stood = t;
                    if let Some(d) = again_at.due.as_mut() {
                        d.1 = t;
                    }
                }
                Msg::Do(Do::Seek(t, _)) if opening => {
                    stood = t;
                    wish = Some(t);
                }
                Msg::Do(Do::Seek(t, true)) => drag.want = Some(t),
                Msg::Do(Do::Seek(t, false)) => {
                    (drag.want, drag.near) = (None, None);
                    m.seek_sent(true);
                    m.command_async(&["seek", &format!("{t:.3}"), "absolute+exact"]);
                }
                Msg::Do(Do::Loop) => {
                    m.set("aid", "no");
                    m.set("loop-file", "inf");
                }
                Msg::Do(Do::Volume(v)) => m.set("volume", &format!("{:.0}", v.clamp(0.0, 100.0))),
                Msg::Do(Do::Speed(v)) => m.set("speed", &format!("{v:.2}")),
                Msg::Do(Do::Wide(w, r)) => {
                    let r = (r as f32 * size(w).0 as f32 / w.max(1) as f32).round() as usize;
                    again = (size(w), r) != (wh, round);
                    (wh, round) = (size(w), r);
                }
            }
        }
        m.drain_events();
        drag.pace.note(m.exact_ms());
        if let Some((t, exact)) = drag.next(m.seek_shown(), Instant::now()) {
            m.seek_sent(exact);
            m.command_async(&["seek", &format!("{t:.3}"), if exact { "absolute+exact" } else { "absolute+keyframes" }]);
        }
        let new = frame && m.update() & UPDATE_FRAME != 0;
        let t = Instant::now();
        let pic = if loaded && (new || again) { draw(&m, wh, round) } else { None };
        if pic.is_some() {
            let mut x = s.made.lock().unwrap_or_else(|e| e.into_inner());
            x.draw.add(t.elapsed());
            x.size = wh;
            if std::mem::take(&mut waits) && ready + asked.elapsed() > SLOW {
                crate::lib_net::log_line(&format!("community: a clip's first picture came after {} ms, its player was ready after {} ms", asked.elapsed().as_millis(), ready.as_millis()));
            }
        }
        if let Some(t) = again_at.next(Instant::now()) {
            (drag.want, drag.near, from, opening) = (None, None, t, true);
            m.set("start", &format!("{t:.3}"));
            m.arm_first_frame();
            m.command(&["loadfile", &url, "replace"]);
            m.set("pause", if held { "yes" } else { "no" });
        }
        if m.take_failed() && !failed && again_at.due.is_none() {
            (failed, opening, wish) = (!again_at.plan(stood, Instant::now()), false, None);
            crate::lib_net::log_line(&format!("community: a clip didn't play{}: {}", if failed { "" } else { ", once more" }, m.last_error()));
        }
        if opening && m.has_played() {
            opening = false;
            if let Some(t) = wish.take() {
                m.seek_sent(true);
                m.command_async(&["seek", &format!("{t:.3}"), "absolute+exact"]);
            }
        }
        // nothing of mpv's counts until it plays again: before that it still says "end" for the one that broke off
        if again_at.due.is_some() || opening {
            let dur = s.now.lock().unwrap_or_else(|e| e.into_inner()).dur;
            say(pic, Now { at: stood, dur, ahead: stood, paused: held, wait: true, ..Default::default() });
            continue;
        }
        // mpv answers nothing until the jump's picture is there, and that picture waits for this thread: only draw meanwhile
        if !m.seek_shown() {
            let n = s.now.lock().unwrap_or_else(|e| e.into_inner()).clone();
            say(pic, n);
            continue;
        }
        if !waits && !std::mem::replace(&mut known, true) {
            let (fps, decoder) = (m.get_f64("container-fps").unwrap_or(0.0), m.get("hwdec-current").unwrap_or_default());
            let mut x = s.made.lock().unwrap_or_else(|e| e.into_inner());
            (x.fps, x.decoder) = (fps, if decoder.is_empty() || decoder == "no" { "the processor".into() } else { decoder });
        }
        let at = m.val_f64("time-pos").unwrap_or(0.0);
        let yes = |k: &str| m.val(k).as_deref() == Some("yes");
        let dur = m.val_f64("duration").unwrap_or(0.0);
        let (end, broke) = ended(yes("eof-reached"), at, dur);
        if broke && !failed && again_at.plan(at, Instant::now()) {
            stood = at;
            crate::lib_net::log_line(&format!("community: the line to a clip broke at {at:.0} s, once more"));
            continue;
        }
        if at > 0.0 && !end && !broke {
            stood = at;
            again_at.played(at - from);
        }
        let now = Now { at, dur, ahead: m.val_f64("demuxer-cache-time").unwrap_or(at), paused: yes("pause"), wait: yes("paused-for-cache"), end, failed: failed || broke };
        say(pic, now);
    }
}

fn draw(m: &Mpv, (w, h): (i32, i32), round: usize) -> Option<Frame> {
    let mut buf = Frame::new(w as u32, h as u32);
    let bytes = buf.make_mut_bytes();
    if !m.render_sw(w, h, w as usize * 4, bytes) {
        return None;
    }
    for px in bytes.chunks_exact_mut(4) {
        px[3] = 255;
    }
    corners(bytes, w as usize, h as usize, round);
    Some(buf)
}

/// Rounds the picture's corners in the picture itself (24 Dec 2026). The window did it before, with `clip` around the whole player: everything
/// in it was cut out again for each picture, about a quarter of the page's drawing. On a PC with slow graphics a clip came at 15 a second.
fn corners(px: &mut [u8], w: usize, h: usize, r: usize) {
    let r = r.min(w / 2).min(h / 2);
    for y in 0..r {
        for x in 0..r {
            let far = (r as f32 - x as f32 - 0.5).hypot(r as f32 - y as f32 - 0.5);
            let a = ((r as f32 + 0.5 - far).clamp(0.0, 1.0) * 255.0).round() as u8;
            for (x, y) in [(x, y), (w - 1 - x, y), (x, h - 1 - y), (w - 1 - x, h - 1 - y)] {
                px[(y * w + x) * 4 + 3] = a;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_connection_that_breaks_off_is_not_the_end_of_the_clip() {
        assert_eq!(ended(true, 29.6, 30.0), (true, false));
        assert_eq!(ended(true, 11.0, 30.0), (false, true));
        assert_eq!(ended(false, 29.9, 30.0), (false, false));
        assert_eq!(ended(true, 0.0, 0.0), (true, false), "a clip whose length nobody knows");
    }

    #[test]
    fn a_clip_that_did_not_open_is_tried_three_times_and_then_said() {
        let (mut a, t) = (Again::default(), Instant::now());
        for wait in LATER {
            assert!(a.plan(12.0, t));
            assert_eq!(a.next(t), None, "not at once");
            assert_eq!(a.next(t + wait), Some(12.0));
            assert_eq!(a.next(t + wait), None, "once each");
            a.played(1.0);   // a second of it isn't playing yet
        }
        assert!(!a.plan(12.0, t), "now the page says it");
        a.played(6.0);
        assert!(a.plan(40.0, t), "it played: the next break starts over");
    }

    #[test]
    fn a_dragged_line_sends_one_jump_at_a_time() {
        let (mut d, t) = (Drag::default(), Instant::now());
        d.want = Some(3.0);
        assert_eq!(d.next(true, t), Some((3.0, true)));
        (4..9).for_each(|n| d.want = Some(n as f64));
        assert_eq!(d.next(false, t), None, "the picture of the last one isn't there");
        assert_eq!(d.next(true, t), Some((8.0, true)), "only the newest place");
        assert_eq!(d.next(true, t + REST * 2), None, "it was exact already");
        // a slow PC: keyframes on the way, the exact picture when the mouse rests
        (1..=2).for_each(|n| d.pace.note((n, 900, true)));
        d.want = Some(5.0);
        assert_eq!(d.next(true, t), Some((5.0, false)));
        assert_eq!(d.next(true, t + REST / 2), None);
        assert_eq!(d.next(true, t + REST * 2), Some((5.0, true)));
        assert_eq!(d.next(true, t + REST * 9), None);
    }

    #[test]
    fn the_corners_are_round_and_the_rest_is_whole() {
        let (w, h) = (96, 54);
        let mut px = vec![255u8; w * h * 4];
        corners(&mut px, w, h, 20);
        let a = |x: usize, y: usize| px[(y * w + x) * 4 + 3];
        for (x, y) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1), (5, 5)] {
            assert_eq!(a(x, y), 0, "{x} {y}");
        }
        for (x, y) in [(20, 0), (0, 20), (48, 27), (w - 21, h - 1), (6, 6)] {
            assert!(a(x, y) >= 128, "{x} {y}: {}", a(x, y));
        }
        assert_eq!(px.chunks_exact(4).filter(|p| p[..3] != [255; 3]).count(), 0, "only how see-through they are changes");
        let whole = px.clone();
        corners(&mut px, w, h, 0);
        assert_eq!(px, whole);
        corners(&mut px, w, h, 500); // more than fits
    }

    #[test]
    fn never_bigger_than_full_hd_and_always_16_by_9() {
        assert_eq!(size(1920), (1920, 1080));
        assert_eq!(size(3840), (1920, 1080));
        assert_eq!(size(700), (688, 387));
        assert_eq!(size(0), (320, 180));
    }

    #[test]
    fn the_window_is_told_once_until_it_looks() {
        let s = Shared::default();
        assert!(!s.told.swap(true, Ordering::SeqCst));
        assert!(s.told.swap(true, Ordering::SeqCst), "the second one stays quiet");
        let (tx, _rx) = channel();
        let p = Player { tx, s: Arc::new(s) };
        p.take();
        assert!(!p.s.told.load(Ordering::SeqCst));
    }

    /// needs mpv and ffmpeg: `cargo test a_server_that_fails -- --ignored`. The server says 503 twice, then sends only two thirds of
    /// the clip and says 503 once or twice more; it still plays to its end, and pausing it meanwhile is kept
    #[test]
    #[ignore]
    fn a_server_that_fails_for_a_moment_does_not_stop_the_clip() {
        use std::io::{Read, Write};
        let f = std::env::temp_dir().join(format!("echo-play-{}.mp4", std::process::id()));
        let made = std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=1280x720:r=30:d=12", "-f", "lavfi", "-i", "sine=d=12", "-c:v", "libx264", "-b:v", "6M", "-movflags", "+faststart"])
            .arg(&f).status();
        assert!(made.is_ok_and(|s| s.success()));
        let clip = std::fs::read(&f).unwrap();
        let _ = std::fs::remove_file(&f);
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/s/abc.mp4", l.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(vec![]));
        let seen = asked.clone();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let (clip, seen) = (clip.clone(), seen.clone());
                std::thread::spawn(move || {
                    let (mut c, mut b) = (c, [0u8; 4096]);
                    let n = c.read(&mut b).unwrap_or(0);
                    let head = String::from_utf8_lossy(&b[..n]).to_lowercase();
                    let from = head.split("range: bytes=").nth(1).and_then(|r| r.split('-').next()?.parse::<usize>().ok()).unwrap_or(0).min(clip.len());
                    let nth = {
                        let mut s = seen.lock().unwrap();
                        s.push(from);
                        s.len()
                    };
                    if nth <= 2 || (4..=5).contains(&nth) {
                        let _ = c.write_all(b"HTTP/1.1 503 No\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
                        return;
                    }
                    let end = if nth == 3 { (clip.len() * 2 / 3).max(from) } else { clip.len() };
                    let _ = write!(c, "HTTP/1.1 206 Partial\r\ncontent-type: video/mp4\r\naccept-ranges: bytes\r\ncontent-range: bytes {from}-{}/{}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", clip.len() - 1, clip.len(), clip.len() - from);
                    let _ = c.write_all(&clip[from..end]);
                });
            }
        });
        let p = Player::start(|| {});
        p.go(Do::Volume(0.0));
        p.go(Do::Load(url));
        let (t, mut waited, mut last, mut back) = (Instant::now(), false, 0.0f64, 0.0f64);
        loop {
            let (_, n) = p.take();
            assert!(!n.failed, "gave up at {last}: {:?}", asked.lock().unwrap());
            waited |= n.wait;
            back = back.max(last - n.at);
            last = n.at;
            if n.end {
                break;
            }
            assert!(t.elapsed() < Duration::from_secs(50), "stuck at {last}: {:?}", asked.lock().unwrap());
            std::thread::sleep(Duration::from_millis(40));
        }
        assert!(waited && last > 11.0, "ended at {last}");
        assert!(back < 1.0, "it jumped back {back} s");
    }
}
