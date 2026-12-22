//! Plays a Community clip straight from its address. It has an mpv of its own on a thread of its own, so Echo's player, the one for
//! my clips, never gives up its place, and a slow connection never holds the window. mpv draws each frame into memory; the window
//! is only told that there is a new one and picks up the newest when it gets to it.
use crate::mpv::{Mpv, UPDATE_FRAME};
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub type Frame = SharedPixelBuffer<Rgba8Pixel>;

#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Load(String),
    Pause(bool),
    /// to this second; true = still dragging, so near it is good enough
    Seek(f64, bool),
    /// 0 to 100
    Volume(f64),
    Speed(f64),
    /// how many real pixels wide the picture is on screen
    Wide(u32),
    Stop,
}

enum Msg {
    Do(Do),
    Frame,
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
        std::thread::spawn(move || run(rx, t2, s2, tell));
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
}
impl Drop for Player {
    fn drop(&mut self) {
        self.go(Do::Stop);
    }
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
    let started = Mpv::new("auto-copy-safe", None).and_then(|mut m| m.create_sw_render_context(woke, &*ctx as *const Sender<Msg> as *mut c_void).map(|_| m));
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
    // it comes over the internet: more read ahead than for the files on this PC, and no waiting for a minute
    for (k, v) in [("cache", "yes"), ("demuxer-max-bytes", "32MiB"), ("network-timeout", "15"), ("user-agent", crate::lib_net::UA)] {
        m.set(k, v);
    }
    let (mut wh, mut loaded, mut failed) = (size(960), false, false);
    loop {
        let first = match rx.recv_timeout(Duration::from_millis(if loaded { 120 } else { 1000 })) {
            Ok(x) => Some(x),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let (mut frame, mut again) = (false, false);
        for x in first.into_iter().chain(rx.try_iter()) {
            match x {
                Msg::Frame => frame = true,
                Msg::Do(Do::Stop) => return,
                Msg::Do(Do::Load(url)) => {
                    (loaded, failed) = (true, false);
                    m.command(&["loadfile", &url, "replace"]);
                    m.set("pause", "no");
                }
                Msg::Do(Do::Pause(on)) => {
                    // play at the end starts over
                    if !on && m.val("eof-reached").as_deref() == Some("yes") {
                        m.command(&["seek", "0", "absolute"]);
                    }
                    m.set("pause", if on { "yes" } else { "no" });
                }
                Msg::Do(Do::Seek(t, rough)) => m.command_async(&["seek", &format!("{t:.3}"), if rough { "absolute+keyframes" } else { "absolute+exact" }]),
                Msg::Do(Do::Volume(v)) => m.set("volume", &format!("{:.0}", v.clamp(0.0, 100.0))),
                Msg::Do(Do::Speed(v)) => m.set("speed", &format!("{v:.2}")),
                Msg::Do(Do::Wide(w)) => {
                    again = size(w) != wh;
                    wh = size(w);
                }
            }
        }
        m.drain_events();
        let new = frame && m.update() & UPDATE_FRAME != 0;
        let pic = if loaded && (new || again) { draw(&m, wh) } else { None };
        if m.take_failed() && !failed {
            failed = true;
            crate::lib_net::log_line(&format!("community: a clip didn't play: {}", m.last_error()));
        }
        let at = m.val_f64("time-pos").unwrap_or(0.0);
        let yes = |k: &str| m.val(k).as_deref() == Some("yes");
        let now = Now { at, dur: m.val_f64("duration").unwrap_or(0.0), ahead: m.val_f64("demuxer-cache-time").unwrap_or(at), paused: yes("pause"), wait: yes("paused-for-cache"), end: yes("eof-reached"), failed };
        say(pic, now);
    }
}

fn draw(m: &Mpv, (w, h): (i32, i32)) -> Option<Frame> {
    let mut buf = Frame::new(w as u32, h as u32);
    let bytes = buf.make_mut_bytes();
    if !m.render_sw(w, h, w as usize * 4, bytes) {
        return None;
    }
    for px in bytes.chunks_exact_mut(4) {
        px[3] = 255;
    }
    Some(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
