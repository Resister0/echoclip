//! Stalls of the window thread (7 Dec 2026: Home still hitched now and then after libmpv was kept loaded). A 100 ms
//! timer runs while Echo's window is in front; a gap over 150 ms between its ticks means the thread was busy with
//! something else. Each such gap goes in the log with the page and the newest marks before it ("Home opened", "player
//! started", "clip loading"), e.g. "ui: held 230 ms - home, 410 ms after: player started". At most 30 lines a run, so
//! a slow PC doesn't fill the log; the ones after that are counted, one line per 10 minutes (24 Dec 2026: a log had its 30 lines in half a
//! minute, and the hours after it looked like nothing was wrong). 23 Dec 2026: seven holds of a second in the Library had no mark, so what the Library does has some too
//! (list refresh, thumbnails, icons, rename, delete, memory trim, a dialog, moving the window), and the line says when the recorder stood
//! still as well: then it was the whole PC, not Echo's window. Only while the window is in front: the timer stops itself when it isn't (no
//! wake-ups in the tray), and main.rs's once-a-second check of the shown window starts it again (`wake`).
//! No window here: `wake` gets a probe (hdr_home::stall_probe) that says whether the window is in front and its page.
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_millis(100);
const HELD: Duration = Duration::from_millis(150);
const MAX_LINES: u32 = 30;
const EVERY: Duration = Duration::from_secs(600);

thread_local! {
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
    static LINES: Cell<u32> = const { Cell::new(0) };
    /// the stalls after the last line that was written
    static MORE: RefCell<More> = const { RefCell::new(More { since: None, n: 0, worst: Duration::ZERO, view: String::new() }) };
    /// the newest last, each name once
    static MARKS: RefCell<Vec<(&'static str, Instant)>> = const { RefCell::new(Vec::new()) };
    /// the stall found at the last tick: written one tick later, when the recorder has noticed its own pause too
    static FOUND: RefCell<Option<String>> = const { RefCell::new(None) };
    static TIMER: RefCell<Option<slint::Timer>> = const { RefCell::new(None) };
}

/// The stalls that got no line of their own, and the worst of them
struct More {
    since: Option<Instant>,
    n: u32,
    worst: Duration,
    view: String,
}
impl More {
    fn add(&mut self, gap: Duration, view: &str, now: Instant) {
        self.since.get_or_insert(now);
        self.n += 1;
        if gap > self.worst {
            (self.worst, self.view) = (gap, view.into());
        }
    }
    /// what is due: ten minutes after the first of them
    fn due(&mut self, now: Instant) -> Option<String> {
        self.since.take_if(|t| now - *t >= EVERY)?;
        let l = format!("ui: held {} more times in 10 min, the longest {} ms - {}", self.n, self.worst.saturating_sub(TICK).as_millis(), self.view); // English for everybody
        (self.n, self.worst) = (0, Duration::ZERO);
        Some(l)
    }
}

/// something that may hold the window happened now; a stall soon after names it
pub fn mark(what: &'static str) {
    MARKS.with(|m| keep(&mut m.borrow_mut(), what, Instant::now()));
}

/// Three are enough: something small that happens often (a list refresh) mustn't push out the clip that was loading
fn keep(marks: &mut Vec<(&'static str, Instant)>, what: &'static str, now: Instant) {
    marks.retain(|m| m.0 != what);
    marks.push((what, now));
    if marks.len() > 3 {
        marks.remove(0);
    }
}

/// the log line for a gap of `gap` on `view`; `marks` = each mark and how long before the stall began it was, the newest first
fn line(gap: Duration, view: &str, marks: &[(&str, Duration)]) -> String {
    let mut l = format!("ui: held {} ms - {view}", gap.saturating_sub(TICK).as_millis()); // English for everybody
    // an old one isn't blamed
    for (mark, ago) in marks.iter().filter(|m| m.1 < Duration::from_secs(5)) {
        l += &format!(", {} ms after: {mark}", ago.as_millis()); // English for everybody
    }
    l
}

/// the line with the recorder's own pause of the same seconds, when it had one
fn with_pause(line: &str, ms: Option<u64>) -> String {
    ms.map_or(line.to_string(), |ms| format!("{line}; the recorder stood still for {ms} ms too")) // English for everybody
}

/// the stall of the last tick goes in the log
fn tell() {
    if let Some(l) = FOUND.with(|f| f.borrow_mut().take()) {
        crate::lib_net::log_line(&with_pause(&l, echo_core::longpause::lately()));
    }
}

/// one tick at `now` after the one at `last`: the log line for a stall on `view`, if the gap was one (None also once
/// MAX_LINES lines were written - `lines` counts them)
fn tick(now: Instant, last: Instant, view: &str, lines: &mut u32, marks: &[(&'static str, Instant)]) -> Option<String> {
    let gap = now - last;
    if gap < HELD || *lines >= MAX_LINES {
        return None;
    }
    *lines += 1;
    // how long before the stall began (the tick that should have come at last + TICK)
    let ago: Vec<(&str, Duration)> = marks.iter().rev().map(|m| (m.0, (last + TICK).saturating_duration_since(m.1))).collect();
    Some(line(gap, view, &ago))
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
        tell();
        let Some((front, view)) = probe() else { return };
        // behind a game a slow tick is the PC being busy, not Echo: stop until the window is in front again
        if !front {
            TIMER.with(|t| t.borrow().as_ref().map(|t| t.stop()));
            return;
        }
        let Some(last) = last else { return };
        let mut n = LINES.with(|n| n.get());
        if let Some(l) = MARKS.with(|m| tick(now, last, &view, &mut n, &m.borrow())) {
            LINES.with(|x| x.set(n));
            FOUND.with(|f| *f.borrow_mut() = Some(l));
        } else if now - last >= HELD {
            MORE.with(|m| m.borrow_mut().add(now - last, &view, now));
        }
        if let Some(l) = MORE.with(|m| m.borrow_mut().due(now)) {
            crate::lib_net::log_line(&l);
        }
    });
    TIMER.with(|x| *x.borrow_mut() = Some(t));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stall_line_names_the_newest_marks() {
        let ms = Duration::from_millis;
        assert_eq!(line(ms(330), "home", &[("player started", ms(410))]), "ui: held 230 ms - home, 410 ms after: player started");
        assert_eq!(line(ms(330), "home", &[("list refresh", ms(20)), ("clip loading", ms(1532)), ("Home opened", ms(8000))]), "ui: held 230 ms - home, 20 ms after: list refresh, 1532 ms after: clip loading");
        // an old mark (or none) isn't blamed
        assert_eq!(line(ms(330), "library", &[("player started", ms(9000))]), "ui: held 230 ms - library");
        assert_eq!(line(ms(330), "settings", &[]), "ui: held 230 ms - settings");
        assert_eq!(with_pause("ui: held 230 ms - home", None), "ui: held 230 ms - home");
        assert_eq!(with_pause("ui: held 2818 ms - library", Some(1689)), "ui: held 2818 ms - library; the recorder stood still for 1689 ms too");
    }

    #[test]
    fn a_mark_that_comes_often_doesnt_push_out_the_others() {
        let t0 = Instant::now();
        let mut m = vec![];
        keep(&mut m, "clip loading", t0);
        for i in 1..20 {
            keep(&mut m, "list refresh", t0 + Duration::from_millis(i));
        }
        assert_eq!(m, [("clip loading", t0), ("list refresh", t0 + Duration::from_millis(19))]);
        keep(&mut m, "delete", t0);
        keep(&mut m, "rename", t0);
        assert_eq!(m.iter().map(|x| x.0).collect::<Vec<_>>(), ["list refresh", "delete", "rename"]);
    }

    #[test]
    fn stalls_after_the_last_line_are_counted() {
        let (t0, ms) = (Instant::now(), Duration::from_millis);
        let mut m = More { since: None, n: 0, worst: Duration::ZERO, view: String::new() };
        assert_eq!(m.due(t0), None);
        m.add(ms(200), "library", t0);
        m.add(ms(720), "community", t0 + ms(500));
        m.add(ms(180), "library", t0 + ms(900));
        assert_eq!(m.due(t0 + ms(599_000)), None);
        assert_eq!(m.due(t0 + EVERY).as_deref(), Some("ui: held 3 more times in 10 min, the longest 620 ms - community"));
        assert_eq!(m.due(t0 + EVERY * 3), None, "said once");
        m.add(ms(300), "home", t0 + EVERY * 3);
        assert_eq!(m.due(t0 + EVERY * 4).as_deref(), Some("ui: held 1 more times in 10 min, the longest 200 ms - home"));
    }

    #[test]
    fn short_gaps_pass_and_the_lines_stop_at_the_cap() {
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        let mut n = 0;
        assert_eq!(tick(t0 + ms(120), t0, "home", &mut n, &[]), None);
        assert_eq!(tick(t0 + ms(400), t0, "home", &mut n, &[("Home opened", t0)]).as_deref(), Some("ui: held 300 ms - home, 100 ms after: Home opened"));
        assert_eq!(n, 1);
        let mut full = MAX_LINES;
        assert_eq!(tick(t0 + ms(400), t0, "home", &mut full, &[]), None);
    }
}
