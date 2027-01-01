//! Seeks while dragging on the player's seek strip or its yellow trim ends (10 Nov 2026: dragging a trim end made
//! the whole UI lag until the mouse stopped). A mouse sends 125-1000 moves a second; each one was a blocking mpv
//! seek on the UI thread. Now: at most one keyframe seek every GAP (the newest position wins, the rest are dropped),
//! sent without waiting for mpv (mpv itself also only runs the newest of the seeks it has queued). The exact seek on
//! release goes out right away.
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// ~40 seeks a second at most while dragging
const GAP: Duration = Duration::from_millis(25);
/// a pacer that waits for mpv's picture (with_ready) sends the next seek after this at the latest, picture or not
const MAX_WAIT: Duration = Duration::from_millis(400);
/// how often a waiting seek looks again whether it may go
const POLL: Duration = Duration::from_millis(5);
/// the mouse held still this long during a drag: on_rest's exact seek
const REST: Duration = Duration::from_millis(100);

thread_local! {
    // when any drag (the player's strip, a trim end, the editor's play head) last sent a seek. The player's 250 ms
    // tick reads mpv's state, and each read waits until mpv has finished seeking: it has to stay away during any of
    // them (21 Dec 2026: the editor's play head had a pacer of its own the tick didn't know, so the window froze
    // ~200 ms at each tick and a play head drag drew 7 frames a second).
    static LAST_ANY: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// any drag sent a seek in the last 300 ms: reads of mpv's state would wait for it (the player's tick, the editor's
/// frame hook)
pub fn any_busy() -> bool {
    LAST_ANY.with(|l| l.get()).is_some_and(|l| l.elapsed() < Duration::from_millis(300))
}

pub struct DragSeek {
    inner: Rc<Inner>,
}

struct Inner {
    last: Cell<Option<Instant>>,
    pending: Cell<Option<f64>>,
    timer: slint::Timer,
    send: Box<dyn Fn(f64)>,
    /// mpv has shown the last seek's picture (None = don't wait for it, the player's strip)
    ready: Option<Box<dyn Fn() -> bool>>,
    /// an exact seek once the mouse rests (on_rest), its timer, the drag's newest position and the last one sent exact
    rest: Option<Box<dyn Fn(f64)>>,
    rest_timer: slint::Timer,
    newest: Cell<Option<f64>>,
    rested: Cell<Option<f64>>,
}

impl Inner {
    /// the next seek may go: GAP since the last one, and (when it waits for pictures) mpv showed the last one or
    /// MAX_WAIT passed
    fn may_send(&self) -> bool {
        let since = self.last.get().map(|l| l.elapsed());
        since.is_none_or(|e| e >= GAP) && (self.ready.as_ref().is_none_or(|r| r()) || since.is_none_or(|e| e >= MAX_WAIT))
    }

    fn flush(&self) {
        if let Some(t) = self.pending.take() {
            self.last.set(Some(Instant::now()));
            LAST_ANY.with(|l| l.set(Some(Instant::now())));
            (self.send)(t);
        }
    }

    /// the mouse rested: the exact picture at the newest position, once per position (a keyframe seek still
    /// waiting for it is dropped - the exact one is newer and better)
    fn rest_now(&self) {
        let (Some(rest), Some(t)) = (self.rest.as_ref(), self.newest.get()) else { return };
        if self.rested.get() == Some(t) {
            return;
        }
        self.timer.stop();
        self.pending.set(None);
        self.last.set(Some(Instant::now()));
        LAST_ANY.with(|l| l.set(Some(Instant::now())));
        self.rested.set(Some(t));
        rest(t);
    }
}

impl DragSeek {
    /// `send(t)` = a fast seek to t seconds (called on the UI thread, never more than once per GAP)
    pub fn new(send: impl Fn(f64) + 'static) -> Self {
        DragSeek { inner: Rc::new(Inner { last: Cell::new(None), pending: Cell::new(None), timer: slint::Timer::default(), send: Box::new(send), ready: None, rest: None, rest_timer: slint::Timer::default(), newest: Cell::new(None), rested: Cell::new(None) }) }
    }

    /// Like new(), but the next seek waits until `ready()` says mpv has shown the last one (MAX_WAIT at most). For the
    /// editor's play head (21 Dec 2026): a keyframe seek there took mpv ~200 ms, a new one every 25 ms cancelled it,
    /// and the video showed no picture at all until the mouse stopped.
    pub fn with_ready(send: impl Fn(f64) + 'static, ready: impl Fn() -> bool + 'static) -> Self {
        DragSeek {
            inner: Rc::new(Inner { last: Cell::new(None), pending: Cell::new(None), timer: slint::Timer::default(), send: Box::new(send), ready: Some(Box::new(ready)), rest: None, rest_timer: slint::Timer::default(), newest: Cell::new(None), rested: Cell::new(None) }),
        }
    }

    /// When the mouse holds still for REST during the drag, `exact(t)` seeks to the exact frame there (21 Dec 2026:
    /// keyframe seeks alone showed a picture every ~2 s of video, too coarse to find one moment). One exact seek per
    /// spot; what the moves themselves send is up to `send` (the editor: exact where this PC is quick enough).
    pub fn on_rest(mut self, exact: impl Fn(f64) + 'static) -> Self {
        if let Some(i) = Rc::get_mut(&mut self.inner) {
            i.rest = Some(Box::new(exact));
        }
        self
    }

    /// the drag is at t seconds now
    pub fn drag(&self, t: f64) {
        let i = &self.inner;
        if i.rest.is_some() {
            i.newest.set(Some(t));
            let w = Rc::downgrade(&self.inner);
            i.rest_timer.start(slint::TimerMode::SingleShot, REST, move || {
                if let Some(i) = w.upgrade() {
                    i.rest_now();
                }
            });
        }
        if i.ready.is_some() {
            // waits for mpv's picture: the newest position waits, a timer looks every POLL whether it may go
            if i.may_send() {
                i.timer.stop();
                i.pending.set(Some(t));
                i.flush();
            } else {
                i.pending.set(Some(t));
                if !i.timer.running() {
                    let w = Rc::downgrade(&self.inner);
                    i.timer.start(slint::TimerMode::Repeated, POLL, move || {
                        if let Some(i) = w.upgrade() {
                            if i.pending.get().is_none() {
                                i.timer.stop();
                            } else if i.may_send() {
                                i.timer.stop();
                                i.flush();
                            }
                        }
                    });
                }
            }
            return;
        }
        let now = Instant::now();
        match i.last.get().map(|l| now.duration_since(l)) {
            Some(e) if e < GAP => {
                i.pending.set(Some(t));
                if !i.timer.running() {
                    let w = Rc::downgrade(&self.inner);
                    i.timer.start(slint::TimerMode::SingleShot, GAP - e, move || {
                        if let Some(i) = w.upgrade() {
                            i.flush();
                        }
                    });
                }
            }
            _ => {
                i.pending.set(None);
                i.last.set(Some(now));
                LAST_ANY.with(|l| l.set(Some(now)));
                (i.send)(t);
            }
        }
    }

    /// any drag sent a seek in the last 300 ms, this one or another (the 250 ms player tick leaves mpv alone then)
    pub fn busy(&self) -> bool {
        any_busy()
    }

    /// the drag is over: forget a seek that hasn't gone out yet (the caller sends the exact one)
    pub fn end(&self) {
        self.inner.timer.stop();
        self.inner.rest_timer.stop();
        self.inner.newest.set(None);
        self.inner.rested.set(None);
        self.inner.pending.set(None);
        // letting go frees the tick at once, as before; another drag's newer seek keeps it waiting
        let mine = self.inner.last.take();
        LAST_ANY.with(|l| if mine.is_some() && l.get() == mine { l.set(None) });
    }
}

/// The frame a trim drag shows: the end that moved; the start when the whole part moved (both ends by the same amount).
/// 21 Dec 2026: "the end that moved most" flipped between the two on a part move (equal moves, rounding decided), so the
/// video jumped between the part's start and end.
pub fn trim_frame(now: (f32, f32), last: (f32, f32)) -> f32 {
    let (d0, d1) = ((now.0 - last.0).abs(), (now.1 - last.1).abs());
    if d1 > d0 + 1e-4 {
        now.1
    } else {
        now.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_on_the_editors_play_head_keeps_the_player_tick_away() {
        let player = DragSeek::new(|_| {});
        let editor = DragSeek::new(|_| {});
        assert!(!player.busy());
        editor.drag(12.5);
        assert!(player.busy(), "the player's tick has to wait for the editor's seeks too");
        assert!(editor.busy());
        // letting go frees the tick at once (as before this was shared)
        editor.end();
        assert!(!player.busy());
        // the player's drag ending doesn't free it while the editor's drag still seeks
        editor.drag(3.0);
        player.end();
        assert!(player.busy());
    }

    #[test]
    fn the_play_head_waits_for_mpvs_picture_before_the_next_seek() {
        let sent = Rc::new(std::cell::RefCell::new(Vec::new()));
        let shown = Rc::new(Cell::new(true));
        let (s, r) = (sent.clone(), shown.clone());
        let head = DragSeek::with_ready(move |t| s.borrow_mut().push(t), move || r.get());
        head.drag(1.0);
        assert_eq!(*sent.borrow(), vec![1.0], "the first seek goes at once");
        // mpv is still seeking: a move later than GAP waits instead of cancelling that seek
        shown.set(false);
        head.inner.last.set(Some(Instant::now() - Duration::from_millis(60)));
        head.drag(2.0);
        assert_eq!(*sent.borrow(), vec![1.0]);
        // the picture is there: the newest position goes
        shown.set(true);
        head.drag(2.5);
        assert_eq!(*sent.borrow(), vec![1.0, 2.5]);
        // mpv never says so: after MAX_WAIT it goes anyway
        shown.set(false);
        head.inner.last.set(Some(Instant::now() - MAX_WAIT));
        head.drag(3.0);
        assert_eq!(*sent.borrow(), vec![1.0, 2.5, 3.0]);
        head.end();
    }

    #[test]
    fn a_resting_mouse_gets_the_exact_frame_once() {
        let quick = Rc::new(std::cell::RefCell::new(Vec::new()));
        let exact = Rc::new(std::cell::RefCell::new(Vec::new()));
        let (q, x) = (quick.clone(), exact.clone());
        let head = DragSeek::with_ready(move |t| q.borrow_mut().push(t), || false).on_rest(move |t| x.borrow_mut().push(t));
        head.drag(1.0);
        // mpv still busy: the next spot waits as a keyframe seek
        head.drag(1.4);
        assert_eq!(*quick.borrow(), vec![1.0]);
        // the mouse rests: the exact frame of the newest spot, and the waiting keyframe seek is dropped
        head.inner.rest_now();
        assert_eq!(*exact.borrow(), vec![1.4]);
        assert!(head.inner.pending.get().is_none());
        // resting longer at the same spot asks nothing more
        head.inner.rest_now();
        assert_eq!(*exact.borrow(), vec![1.4]);
        // letting go forgets it all (the editor sends its own exact seek then)
        head.end();
        head.inner.rest_now();
        assert_eq!(*exact.borrow(), vec![1.4]);
    }

    #[test]
    fn moving_the_whole_part_shows_its_start_every_time() {
        // equal moves with float noise: always the start
        assert_eq!(trim_frame((0.3000001, 0.5), (0.2, 0.4000002)), 0.3000001);
        assert_eq!(trim_frame((0.31, 0.51), (0.3, 0.5)), 0.31);
        // one end dragged: that end
        assert_eq!(trim_frame((0.2, 0.6), (0.2, 0.5)), 0.6);
        assert_eq!(trim_frame((0.25, 0.5), (0.2, 0.5)), 0.25);
    }
}
