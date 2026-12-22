//! Stalls of the window thread (7 Dec 2026: Home still hitched now and then after libmpv was kept loaded). A 100 ms
//! timer runs while Echo's window is in front; a gap over 150 ms between its ticks means the thread was busy with
//! something else. Each such gap goes in the log with the page and the newest mark before it ("Home opened", "player
//! started", "clip loading"), e.g. "ui: held 230 ms - home, 410 ms after: player started". At most 30 lines a run, so
//! a slow PC doesn't fill the log. Only while the window is in front: the timer stops itself when it isn't (no
//! wake-ups in the tray), and main.rs's once-a-second check of the shown window starts it again (`wake`).
//! No window here: `wake` gets a probe (hdr_home::stall_probe) that says whether the window is in front and its page.
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_millis(100);
const HELD: Duration = Duration::from_millis(150);
const MAX_LINES: u32 = 30;

thread_local! {
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
    static LINES: Cell<u32> = const { Cell::new(0) };
    static MARK: RefCell<(&'static str, Option<Instant>)> = const { RefCell::new(("", None)) };
    static TIMER: RefCell<Option<slint::Timer>> = const { RefCell::new(None) };
}

/// something that may hold the window happened now; a stall soon after names it
pub fn mark(what: &'static str) {
    MARK.with(|m| *m.borrow_mut() = (what, Some(Instant::now())));
}

/// the log line for a gap of `gap` on `view`, the newest mark `ago` before the stall began ("" = none in the last 5 s)
fn line(gap: Duration, view: &str, mark: &str, ago: Option<Duration>) -> String {
    let held = gap.saturating_sub(TICK).as_millis();
    match ago {
        Some(a) if !mark.is_empty() && a < Duration::from_secs(5) => format!("ui: held {held} ms - {view}, {} ms after: {mark}", a.as_millis()),
        _ => format!("ui: held {held} ms - {view}"),
    }
}

/// one tick at `now` after the one at `last`: the log line for a stall on `view`, if the gap was one (None also once
/// MAX_LINES lines were written - `lines` counts them)
fn tick(now: Instant, last: Instant, view: &str, lines: &mut u32, mark: (&str, Option<Instant>)) -> Option<String> {
    let gap = now - last;
    if gap < HELD || *lines >= MAX_LINES {
        return None;
    }
    *lines += 1;
    // how long before the stall began (the tick that should have come at last + TICK)
    let ago = mark.1.map(|t| (last + TICK).saturating_duration_since(t));
    Some(line(gap, view, mark.0, ago))
}

/// the window is shown and in front: watch for stalls (does nothing while the timer already runs). `probe` = None once
/// the window is gone, else (in front, page)
pub fn wake(probe: impl Fn() -> Option<(bool, String)> + 'static) {
    if TIMER.with(|t| t.borrow().as_ref().is_some_and(|t| t.running())) {
        return;
    }
    LAST.with(|l| l.set(None));
    let t = slint::Timer::default();
    t.start(slint::TimerMode::Repeated, TICK, move || {
        let now = Instant::now();
        let last = LAST.with(|l| l.replace(Some(now)));
        let Some((front, view)) = probe() else { return };
        // behind a game a slow tick is the PC being busy, not Echo: stop until the window is in front again
        if !front {
            TIMER.with(|t| t.borrow().as_ref().map(|t| t.stop()));
            return;
        }
        let Some(last) = last else { return };
        let mark = MARK.with(|m| *m.borrow());
        let mut n = LINES.with(|n| n.get());
        if let Some(l) = tick(now, last, &view, &mut n, mark) {
            LINES.with(|x| x.set(n));
            crate::lib_net::log_line(&l);
        }
    });
    TIMER.with(|x| *x.borrow_mut() = Some(t));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stall_line_names_the_newest_mark() {
        let ms = Duration::from_millis;
        assert_eq!(line(ms(330), "home", "player started", Some(ms(410))), "ui: held 230 ms - home, 410 ms after: player started");
        // an old mark (or none) isn't blamed
        assert_eq!(line(ms(330), "library", "player started", Some(ms(9000))), "ui: held 230 ms - library");
        assert_eq!(line(ms(330), "settings", "", None), "ui: held 230 ms - settings");
    }

    #[test]
    fn short_gaps_pass_and_the_lines_stop_at_the_cap() {
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        let mut n = 0;
        assert_eq!(tick(t0 + ms(120), t0, "home", &mut n, ("", None)), None);
        assert_eq!(tick(t0 + ms(400), t0, "home", &mut n, ("Home opened", Some(t0))).as_deref(), Some("ui: held 300 ms - home, 100 ms after: Home opened"));
        assert_eq!(n, 1);
        let mut full = MAX_LINES;
        assert_eq!(tick(t0 + ms(400), t0, "home", &mut full, ("", None)), None);
    }
}
