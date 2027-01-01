//! 9 Nov: the card hover preview is the REAL clip again, like Echo on Windows (a muted looping <video>
//! after 450 ms, faded in, stopped after 20 s / when Echo isn't in front). The native app showed the 60-picture
//! flipbook (Echo's Linux / weak-PC fallback) - "a picture frame scrolling through pictures, too fast".
//! ffmpeg decodes the clip in real time (-re, one software thread - see start()), scaled + cropped to the hovered
//! picture's real screen size (size_for), 30 fps, no sound; the frames go straight into HoverVid.frame.
//! A frame the UI hasn't shown yet is dropped instead of queued (never falls behind, never piles up memory).
//! 11 Nov 2026: plays only while Echo's window is in front (may_play), checked at start and on every frame.
use crate::{AppWindow, HoverVid};
use slint::ComponentHandle;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// fallback size when the picture's size isn't known (HoverVid.want-w not set yet)
pub const W: u32 = 640;
pub const H: u32 = 360;

static GEN: AtomicU64 = AtomicU64::new(0);
static CHILD: Mutex<Option<Child>> = Mutex::new(None);

/// 11 Nov 2026 ("a higher quality hover preview"): the preview is made at the hovered picture's REAL size in screen
/// pixels (Thumb sets HoverVid.want-w / want-h; Echo's UI size and the system scale included), so it is drawn 1:1.
/// It was always 640 x 360, then scaled again by the GPU into a 200..780 px card = a second, blurry resample.
/// At most 960 px wide (Home's big clip): the GPU scales it up when it is drawn (the still under it stays sharp at
/// full size). ffmpeg at 1152..1920 wide cost 35-54 % of one core.
pub const HERO_MAX_W: u32 = 960;
pub fn size_for(a: &AppWindow, row: i32) -> (u32, u32) {
    let hv = a.global::<HoverVid>();
    let sf = a.window().scale_factor();
    let (lw, lh) = (hv.get_want_w(), hv.get_want_h());
    let (mut w, mut h) = if lw >= 16.0 && lh >= 9.0 {
        (lw * sf, lh * sf)
    } else if row as usize == crate::library::HOME_BASE {
        let w = a.global::<crate::HomeState>().get_hero_w() * sf;
        (w, w * 9.0 / 16.0)
    } else {
        return (W, H);
    };
    if w > HERO_MAX_W as f32 {
        h *= HERO_MAX_W as f32 / w;
        w = HERO_MAX_W as f32;
    }
    // even sizes (ffmpeg's crop), never tiny
    let even = |x: f32, min: u32| ((x / 2.0).round() as u32 * 2).max(min);
    (even(w, 64), even(h, 36))
}

/// 11 Nov 2026: no preview while you're tabbed out, especially on Linux, where a
/// window that isn't focused still gets hover events): a preview plays only while Echo's window is in front - the
/// Focused event (WIN_FOCUSED) AND winit's own focus state (a window that never got focus, e.g. shown from the tray
/// without activation on KDE Wayland, never sent Focused(false)), visible and not minimised.
/// ECHO_HOVER_ANYWAY=1: test hook, skips the focus part only (a test copy started from a script doesn't get focus).
pub fn may_play(a: &AppWindow) -> bool {
    use slint::winit_030::WinitWindowAccessor;
    static ANYWAY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let anyway = *ANYWAY.get_or_init(|| std::env::var_os("ECHO_HOVER_ANYWAY").is_some());
    a.window().is_visible()
        && (anyway || crate::WIN_FOCUSED.with(|f| f.get()))
        && a.window().with_winit_window(|w| (anyway || w.has_focus()) && w.is_minimized() != Some(true)).unwrap_or(false)
}

/// ffmpeg playing `clip` over and over at its own speed as raw pictures of this size, for the hover preview and for the
/// moving pictures of a person's page (page_vid.rs). `blur` = how soft, 0 = sharp.
pub fn decoder(ff: &std::path::Path, clip: &std::path::Path, (w_px, h_px): (u32, u32), fps: u32, blur: f32) -> std::process::Command {
    let soft = if blur > 0.0 { format!(",gblur=sigma={blur:.1}") } else { String::new() };
    let mut c = crate::sheets::quiet_cmd(ff);
    // -threads 1, NO hardware decoding: measured on the developer's PC (1080p clip, 4 s) - hwaccel auto 406 MB private /
    // d3d11va 319 MB (GPU frame buffers mapped in), default threads 149 MB, -threads 1 = 49 MB at ~15 % of one core
    // 11 Nov 2026: deblocking is ON again (was -skip_loop_filter all): skipping it leaves blocks that pile up until the
    // next keyframe - the main reason the preview looked "low quality". Measured on a GPU-encoded 1080p60 20 Mbps
    // clip, one core: old (640 px, no deblocking, bilinear) 22 %, now (540 px card, deblocking, bicubic) 27 %;
    // picture vs a full-quality reference (SSIM) 0.895 -> 0.998.
    // A trimmed clip has up to two seconds of pictures before its start that nobody sees (mp4box.rs). -stream_loop counts them, so each
    // round ended with a picture that stood still for that long (24 Dec 2026). There the jump in time is taken out; -re would wait for it
    // all the same, and whoever reads the pictures keeps the pace anyway.
    let hidden = echo_core::recorder::hidden_start(clip);
    let (pace, even): (&[&str], _) = if hidden > 0.2 {
        (&[], format!("setpts='if(isnan(PREV_INPTS),PTS-STARTPTS,PREV_OUTPTS+if(gt(PTS-PREV_INPTS,{:.3}/TB),1/(60*TB),PTS-PREV_INPTS))',", hidden * 0.8))
    } else {
        (&["-re"], String::new())
    };
    c.args(["-hide_banner", "-loglevel", "error", "-threads", "1", "-stream_loop", "-1"]).args(pace).arg("-i").arg(clip);
    c.args([
        "-an",
        "-sn",
        "-vf",
        // bicubic at the card's size costs ~2 % of a core more than bilinear and is sharper; the size is capped at
        // 960 px (size_for) - bicubic at 1728 x 972 measured 84 % of one core (11 Nov 2026)
        &format!("{even}fps={fps},scale={w_px}:{h_px}:force_original_aspect_ratio=increase:flags=bicubic,crop={w_px}:{h_px}{soft}"),
        "-pix_fmt",
        "rgb24",
        "-f",
        "rawvideo",
        "pipe:1",
    ]);
    c
}

/// Clips whose pictures came too late (4K at 120 on an old processor, or a PC that is busy right now): for a minute their picture stays still
/// instead of a preview in slow motion that takes a whole core (24 Dec 2026)
static LATE: Mutex<Vec<(PathBuf, Instant)>> = Mutex::new(Vec::new());
fn was_late(clip: &Path) -> bool {
    let mut l = LATE.lock().unwrap_or_else(|e| e.into_inner());
    l.retain(|x| x.1.elapsed() < Duration::from_secs(60));
    l.iter().any(|x| x.0 == clip)
}

/// How late the pictures come, counted from the first one: ffmpeg's own start says nothing. A stutter is caught up again, so only a second and
/// more for 20 pictures in a row counts. A clip can also stand still for seconds (a screen recording without a new picture): ffmpeg says nothing
/// then and gives them all at once, so one long wait doesn't count, until there were more than three.
#[derive(Default)]
struct Late {
    first: Option<Instant>,
    last: Option<Instant>,
    waits: u32,
    n: u32,
    row: u32,
}
impl Late {
    /// a picture came at `now`; true = they come too late
    fn came(&mut self, now: Instant) -> bool {
        let wait = self.last.map_or(Duration::ZERO, |l| now.saturating_duration_since(l));
        self.last = Some(now);
        let first = self.first.get_or_insert(now);
        if wait > Duration::from_millis(500) && self.waits < 3 {
            self.waits += 1;
            *first += wait;
        }
        let due = Duration::from_secs_f64(self.n as f64 / 30.0);
        self.n += 1;
        self.row = if now.saturating_duration_since(*first) > due + Duration::from_secs(1) { self.row + 1 } else { 0 };
        self.row >= 20
    }
}

/// play `clip` on card `row` (a view row); replaces any running preview. `(w, h)` = size_for().
pub fn start(a: &AppWindow, row: i32, clip: PathBuf, (w_px, h_px): (u32, u32)) {
    stop(a);
    if !may_play(a) || was_late(&clip) {
        return;
    }
    let Some(ff) = crate::sheets::ffmpeg() else { return };
    let gen = GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let mut c = decoder(&ff, &clip, (w_px, h_px), 30, 0.0);
    let Ok(mut child) = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { return };
    let job = echo_core::recorder::jobname::plays(child.id(), "preview under the mouse");
    let Some(mut out) = child.stdout.take() else {
        let _ = child.kill();
        return;
    };
    *CHILD.lock().unwrap_or_else(|e| e.into_inner()) = Some(child);
    let w = a.as_weak();
    let busy = Arc::new(AtomicBool::new(false));
    std::thread::Builder::new()
        .name("hover-video".into())
        .spawn(move || {
            let _job = job;
            let mut buf = vec![0u8; (w_px * h_px * 3) as usize];
            // ffmpeg's -re still reads the first half second as fast as it can (newer ffmpeg: 20 frames in the first
            // 0.25 s), so the preview started sped up. Each frame waits for its own time: frame n at n / 30 s.
            let t0 = Instant::now();
            let (mut n, mut late) = (0u32, Late::default());
            while GEN.load(Ordering::SeqCst) == gen && out.read_exact(&mut buf).is_ok() {
                if late.came(Instant::now()) {
                    crate::lib_net::log_line("preview under the mouse: the pictures came too late (a busy PC, or a clip that is hard to decode) - it stays still for a minute");
                    LATE.lock().unwrap_or_else(|e| e.into_inner()).push((clip, Instant::now()));
                    let _ = w.upgrade_in_event_loop(move |a| if GEN.load(Ordering::SeqCst) == gen { stop(&a) });
                    break;
                }
                let due = t0 + Duration::from_secs_f64(n as f64 / 30.0);
                n += 1;
                if let Some(wait) = due.checked_duration_since(Instant::now()) {
                    std::thread::sleep(wait);
                }
                // the UI hasn't drawn the last frame yet: skip this one
                if busy.swap(true, Ordering::SeqCst) {
                    continue;
                }
                let px = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::clone_from_slice(&buf, w_px, h_px);
                let b = busy.clone();
                let _ = w.upgrade_in_event_loop(move |a| {
                    b.store(false, Ordering::SeqCst);
                    if GEN.load(Ordering::SeqCst) == gen {
                        // Echo went behind another window / to the tray / minimised without a focus event: stop
                        if !may_play(&a) {
                            stop(&a);
                            return;
                        }
                        let h = a.global::<HoverVid>();
                        h.set_frame(slint::Image::from_rgb8(px));
                        h.set_row(row);
                    }
                });
            }
        })
        .ok();
}

/// stop the preview (mouse left, 20 s, Echo lost focus, the list changed)
pub fn stop(a: &AppWindow) {
    GEN.fetch_add(1, Ordering::SeqCst);
    if let Some(mut c) = CHILD.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = c.kill();
        // reap it off the UI thread
        std::thread::spawn(move || {
            let _ = c.wait();
        });
    }
    let h = a.global::<HoverVid>();
    if h.get_row() != -1 {
        h.set_row(-1);
        h.set_frame(slint::Image::default());
    }
}

/// A Community clip plays in its picture while the mouse rests on it (ui/feed_play.slint). It asks for the file itself, not
/// the clip's page, so it doesn't count as a view. One at a time, no sound, at the picture's own size, and only while Echo
/// is in front and "Play clips under the mouse" is on; the player is gone again the moment the mouse leaves.
pub mod feed {
    use crate::community::clip::left;
    use crate::community::onscreen::Place;
    use crate::community::play::{Do, Player};
    use crate::{AppWindow, Fp};
    use slint::{ComponentHandle, Timer, TimerMode};
    use std::cell::{Cell, RefCell};
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    thread_local! {
        static ON: RefCell<Option<(Player, Timer)>> = const { RefCell::new(None) };
        static GEN: Cell<u64> = const { Cell::new(0) };
    }
    /// a picture is never drawn wider than this: the card is small and it runs next to everything else
    const WIDEST: f32 = 960.0;

    pub fn setup(a: &AppWindow) {
        let g = a.global::<Fp>();
        let w = a.as_weak();
        g.on_play(move |id, wide| {
            if let Some(a) = w.upgrade() {
                play(&a, &id, wide);
            }
        });
        let w = a.as_weak();
        g.on_stop(move || {
            if let Some(a) = w.upgrade() {
                stop(&a);
            }
        });
    }

    fn allowed(a: &AppWindow) -> bool {
        crate::HOVER_PLAY.load(Ordering::Relaxed) && crate::hover_vid::may_play(a) && !crate::crashmark::off("feed_play")
    }

    fn play(a: &AppWindow, id: &str, wide: f32) {
        stop(a);
        if !allowed(a) || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return;
        }
        let gen = GEN.with(|g| g.replace(g.get() + 1) + 1);
        let w = a.as_weak();
        let p = Player::start(move || {
            let _ = w.upgrade_in_event_loop(move |a| frame(&a, gen));
        });
        p.go(Do::Loop);
        p.go(Do::Wide((wide * a.window().scale_factor()).min(WIDEST) as u32, 0));
        p.go(Do::Load(format!("{}/s/{id}.mp4", crate::lib_net::ec_api())));
        // the window went behind another one, or the page with the picture is gone
        let (w, seen) = (a.as_weak(), Cell::new(-1));
        let t = Timer::default();
        t.start(TimerMode::Repeated, Duration::from_millis(900), move || {
            let Some(a) = w.upgrade() else { return };
            let g = a.global::<Fp>();
            if seen.replace(g.get_alive()) == g.get_alive() || !allowed(&a) {
                // not from inside its own timer
                slint::Timer::single_shot(Duration::ZERO, move || {
                    if GEN.with(|g| g.get()) == gen {
                        a.global::<Fp>().set_owner(0);
                        stop(&a);
                    }
                });
            }
        });
        ON.with(|x| *x.borrow_mut() = Some((p, t)));
    }

    fn frame(a: &AppWindow, gen: u64) {
        if GEN.with(|g| g.get()) != gen {
            return;
        }
        let Some((pic, now)) = ON.with(|p| p.borrow().as_ref().map(|p| p.0.take())) else { return };
        let g = a.global::<Fp>();
        if let Some(b) = pic {
            super::shown::put(a, Place::Card, b);
            g.set_left(left(now.at, now.dur).into());
            g.set_has(true);
        }
    }

    pub fn stop(a: &AppWindow) {
        GEN.with(|g| g.set(g.get() + 1));
        if ON.with(|p| p.borrow_mut().take()).is_some() {
            let g = a.global::<Fp>();
            g.set_has(false);
            super::shown::clear(a, Place::Card);
            g.set_left("".into());
        }
    }
}

/// The picture of a playing Community clip in the window: on the clip's page and under the mouse in a list (community/onscreen.rs has the texture)
pub mod shown {
    use crate::community::onscreen::{self, Place, PLACES};
    use crate::community::play::Frame;
    use crate::{AppWindow, Cc, EdPeek, Fp};
    use slint::{ComponentHandle, Image};

    fn show(a: &AppWindow, p: Place, i: Image) {
        match p {
            Place::Page => a.global::<Cc>().set_frame(i),
            Place::Card => a.global::<Fp>().set_frame(i),
            Place::Peek => a.global::<EdPeek>().set_frame(i),
        }
    }
    pub fn put(a: &AppWindow, p: Place, b: Frame) {
        match onscreen::put(p, b) {
            Some(i) => show(a, p, i),
            None => a.window().request_redraw(),
        }
    }
    pub fn clear(a: &AppWindow, p: Place) {
        show(a, p, Image::default());
        if onscreen::clear(p) {
            a.window().request_redraw();
        }
    }
    /// The other value than the last time. Kept here and never read back from the window: Slint draws once more when something changes that was
    /// read for this drawing, so on a screen of 144 Hz and more each picture of a clip drew the whole window twice (28 Dec 2026)
    fn turn(p: Place) -> bool {
        thread_local!(static TICKS: std::cell::Cell<[bool; PLACES.len()]> = const { std::cell::Cell::new([false; PLACES.len()]) });
        let mut t = TICKS.get();
        t[p as usize] = !t[p as usize];
        TICKS.set(t);
        t[p as usize]
    }
    /// before the window draws, with its OpenGL context current
    pub fn draw(gl: Option<&glow::Context>, a: &AppWindow) {
        onscreen::draw(gl, |p, i| match (i, p) {
            (Some(i), _) => show(a, p, i),
            // the same texture with new contents: a property that flips has the picture drawn again. Without it the picture under the
            // mouse stood still, its round corners are drawn from a copy
            (None, Place::Page) => a.global::<Cc>().set_tick(turn(p)),
            (None, Place::Card) => a.global::<Fp>().set_tick(turn(p)),
            (None, Place::Peek) => a.global::<EdPeek>().set_tick(turn(p)),
        });
    }
    /// The window's OpenGL context goes: nothing may show a texture of it any more. The window itself is told a moment later: Slint 1.18 holds
    /// it while it puts it away, and a changed picture asks for a drawing, which ended Echo (29 Dec 2026: Wayland, closed to the tray with a
    /// Community clip on screen; Slint 1.19.1 lets go first). Nothing is drawn in between, a window that comes back draws in a later turn
    pub fn lost(a: Option<AppWindow>) {
        onscreen::lost();
        if let Some(a) = a {
            let _ = a.as_weak().upgrade_in_event_loop(|a| PLACES.into_iter().for_each(|p| show(&a, p, Image::default())));
        }
    }
}

#[cfg(test)]
mod tick_tests {
    use i_slint_core::properties::{Property, PropertyTracker};
    use std::{cell::Cell, pin::pin, rc::Rc};

    /// The window as Slint keeps it: what is read while it draws is watched, a change of it asks for one more drawing
    fn drawings(flip: impl Fn(std::pin::Pin<&Property<bool>>)) -> u32 {
        let asked = Rc::new(Cell::new(0));
        let n = asked.clone();
        let window = pin!(PropertyTracker::<false, _>::new_with_dirty_handler(move || n.set(n.get() + 1)));
        let tick = pin!(Property::new(false));
        let window = window.as_ref();
        for i in 0..11 {
            window.evaluate_as_dependency_root(|| {
                flip(tick.as_ref());
                tick.as_ref().get(); // the picture reads it
            });
            if i == 0 {
                asked.set(0); // the first drawing had to come anyway
            }
        }
        asked.get()
    }

    #[test]
    fn a_new_picture_doesnt_ask_for_a_second_drawing() {
        let mine = Cell::new(false);
        assert_eq!(drawings(|t| { mine.set(!mine.get()); t.set(mine.get()) }), 0);
        assert_eq!(drawings(|t| t.set(!t.get())), 10, "read back from the window: twice each time");
        let me = include_str!("hover_vid.rs");
        let draw = me.split("pub fn draw(").nth(1).and_then(|s| s.split("pub fn lost(").next()).unwrap();
        assert!(draw.contains("set_tick(turn(p))") && !draw.contains("get_"), "nothing is read from the window while it draws");
    }
}

#[cfg(test)]
mod lost_tests {
    use i_slint_core::properties::{Property, PropertyTracker};
    use std::{cell::RefCell, pin::pin, rc::Rc};

    /// Slint's window with a picture on it: it is locked while it is put away, and a changed picture asks it for a drawing
    #[test]
    fn the_picture_goes_after_the_window_is_put_away() {
        let window = Rc::new(RefCell::new(()));
        let w = window.clone();
        let drawing = pin!(PropertyTracker::<false, _>::new_with_dirty_handler(move || drop(w.try_borrow().expect("asked for a drawing while locked"))));
        let picture = pin!(Property::new(7));
        drawing.as_ref().evaluate_as_dependency_root(|| picture.as_ref().get());
        let locked = window.borrow_mut();
        let at_once = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| picture.as_ref().set(0)));
        assert!(at_once.is_err(), "the crash itself");
        drop(locked);
        let me = include_str!("hover_vid.rs");
        let lost = me.split("pub fn lost(").nth(1).and_then(|s| s.split("\n    }\n").next()).unwrap();
        assert!(lost.contains("upgrade_in_event_loop(|a| PLACES"), "{lost}");
        // nothing else in the hook's last call touches the window either
        let main = include_str!("../main.rs");
        let hook = main.split("RenderingState::RenderingTeardown => {").nth(1).and_then(|s| s.split("_ => {}").next()).unwrap();
        assert!(!hook.contains(".set_") && !hook.contains("request_redraw"), "{hook}");
    }
}

#[cfg(test)]
mod late_tests {
    use super::*;

    #[test]
    fn only_a_preview_that_stays_behind_is_stopped() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let runs = |times: Vec<u64>| { let mut l = Late::default(); times.into_iter().any(|ms| l.came(at(ms))) };
        assert!(!runs((0..600).map(|n| n * 1000 / 30).collect()));
        assert!(runs((0..300).map(|n| n * 66).collect()), "half as fast as it should");
        assert!(runs((0..60).map(|n| n * 900).collect()), "one picture now and then");
        // it stands still for 2.5 s, then those pictures come at once
        assert!(!runs((0..600u64).map(|n| if (90..165).contains(&n) { 5500 } else { n * 1000 / 30 }).collect()));
    }
}

/// The small window that plays a clip on the Editor page while the mouse rests on its card (ui/ed_peek.slint). It uses the player a
/// Community clip has (community/play.rs): an mpv of its own, without sound, over and over, and it jumps to where the line is dragged.
/// It is there only while the window is: closing it ends the player.
pub mod peek {
    use crate::community::onscreen::Place;
    use crate::community::play::{Do, Player};
    use super::shown;
    use crate::{AppWindow, Ed, EdPeek};
    use slint::{ComponentHandle, Timer, TimerMode};
    use std::cell::{Cell, RefCell};
    use std::path::Path;
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    struct Now {
        player: Player,
        /// closes the window when Echo isn't in front any more or the page is gone
        _watch: Timer,
        /// the clip's length, once mpv knows it
        dur: f64,
        /// the second it was sent to, until it is there
        aim: Option<(f64, Instant)>,
    }

    thread_local! {
        static ON: RefCell<Option<Now>> = const { RefCell::new(None) };
        static GEN: Cell<u64> = const { Cell::new(0) };
    }

    /// the second to jump to: the very end would only show the start again, the clip goes round
    fn target(part: f32, dur: f64) -> f64 {
        (f64::from(part.clamp(0.0, 1.0)) * dur).min((dur - 0.1).max(0.0))
    }

    /// During a jump the player still says where it was, and the line went back there for a moment. It stays where it was put until the player
    /// is there (a clip that just began again counts), a second and a half at most.
    fn arrived(at: f64, aim: f64, dur: f64, waited: Duration) -> bool {
        let off = (at - aim).abs();
        off.min((dur - off).abs()) < 0.5 || waited > Duration::from_millis(1500)
    }

    fn allowed(a: &AppWindow) -> bool {
        crate::HOVER_PLAY.load(Ordering::Relaxed)
            && super::may_play(a)
            && !crate::crashmark::off("editor_peek")
            && a.get_view() == "editor"
            && !a.get_player_open()
            && !a.global::<Ed>().get_open()
    }

    pub fn setup(a: &AppWindow, file: fn(i32, bool) -> Option<std::path::PathBuf>) {
        let g = a.global::<EdPeek>();
        let w = a.as_weak();
        g.on_play(move |i, edit, wide| {
            let Some(a) = w.upgrade() else { return false };
            match file(i, edit) {
                Some(f) if allowed(&a) => {
                    play(&a, &f, wide);
                    true
                }
                _ => false,
            }
        });
        let w = a.as_weak();
        g.on_seek(move |part, dragging| {
            let sent = ON.with(|o| {
                let mut o = o.borrow_mut();
                let Some(n) = o.as_mut().filter(|n| n.dur > 0.0) else { return false };
                let to = target(part, n.dur);
                n.aim = Some((to, Instant::now()));
                n.player.go(Do::Seek(to, dragging));
                true
            });
            if let Some(a) = w.upgrade().filter(|_| sent) {
                a.global::<EdPeek>().set_at(part.clamp(0.0, 1.0));
            }
        });
        let w = a.as_weak();
        g.on_stop(move || {
            if let Some(a) = w.upgrade() {
                stop(&a);
            }
        });
    }

    fn play(a: &AppWindow, file: &Path, wide: f32) {
        stop(a);
        let gen = GEN.with(|g| g.replace(g.get() + 1) + 1);
        let w = a.as_weak();
        let player = Player::start(move || {
            let _ = w.upgrade_in_event_loop(move |a| frame(&a, gen));
        });
        let sf = a.window().scale_factor();
        player.go(Do::Loop);
        player.go(Do::Screen(60.0));
        player.go(Do::Wide((wide * sf) as u32, (10.0 * sf) as u32)); // T.r-m
        player.go(Do::Load(file.to_string_lossy().into_owned()));
        let w = a.as_weak();
        let watch = Timer::default();
        watch.start(TimerMode::Repeated, Duration::from_millis(500), move || {
            let Some(a) = w.upgrade() else { return };
            if !allowed(&a) {
                // not from inside its own timer
                Timer::single_shot(Duration::ZERO, move || {
                    if GEN.with(|g| g.get()) == gen {
                        a.global::<EdPeek>().set_open(false);
                        stop(&a);
                    }
                });
            }
        });
        ON.with(|o| *o.borrow_mut() = Some(Now { player, _watch: watch, dur: 0.0, aim: None }));
    }

    fn frame(a: &AppWindow, gen: u64) {
        if GEN.with(|g| g.get()) != gen {
            return;
        }
        let Some((pic, now, jumps)) = ON.with(|o| {
            o.borrow_mut().as_mut().map(|n| {
                let (pic, now) = n.player.take();
                n.dur = now.dur;
                if n.aim.is_some_and(|(to, since)| arrived(now.at, to, now.dur, since.elapsed())) {
                    n.aim = None;
                }
                (pic, now, n.aim.is_some())
            })
        }) else {
            return;
        };
        let g = a.global::<EdPeek>();
        if let Some(b) = pic {
            shown::put(a, Place::Peek, b);
            g.set_has(true);
        }
        if now.dur > 0.0 && !jumps {
            g.set_at((now.at / now.dur).clamp(0.0, 1.0) as f32);
        }
    }

    fn stop(a: &AppWindow) {
        GEN.with(|g| g.set(g.get() + 1));
        if ON.with(|o| o.borrow_mut().take()).is_some() {
            let g = a.global::<EdPeek>();
            g.set_has(false);
            shown::clear(a, Place::Peek);
            g.set_at(0.0);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_line_jumps_to_its_second() {
            assert_eq!(target(0.5, 20.0), 10.0);
            assert_eq!(target(1.0, 20.0), 19.9, "the end itself would show the start");
            assert_eq!(target(2.0, 0.05), 0.0);
            assert_eq!(target(-1.0, 20.0), 0.0);
        }

        #[test]
        fn the_line_stays_where_it_was_put_until_the_player_is_there() {
            let ms = Duration::from_millis;
            assert!(!arrived(3.0, 12.0, 20.0, ms(80)), "the place from before the jump");
            assert!(arrived(12.05, 12.0, 20.0, ms(80)));
            assert!(arrived(0.1, 19.9, 20.0, ms(300)), "round once more");
            assert!(arrived(3.0, 12.0, 20.0, ms(1600)), "a jump that never ends");
        }
    }
}
