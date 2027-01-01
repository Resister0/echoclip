//! Quit and Restart wait for a clip that's being saved (16 Dec 2026, bug hunt R27).

use crate::rec_core::rec;
use echo_core::recorder;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// `then` once no clip is being saved (30 s at most): Quit or Restart in the seconds of a save ended Echo in the
/// middle of it, and the next start wiped the buffer - the clip was gone without a word (16 Dec 2026). The window
/// keeps working meanwhile; a second click while it waits does nothing more.
pub fn after_saves(then: fn()) {
    static WAITING: AtomicBool = AtomicBool::new(false);
    let Some(r) = rec().filter(|r| r.saving()) else { return then() };
    if WAITING.swap(true, Ordering::SeqCst) {
        return;
    }
    recorder::log_line("quit: a clip is being saved - waiting for it");
    crate::notes::say(crate::notes::Kind::Info, "Saving your clip first - Echo closes when it's done");
    std::thread::spawn(move || {
        if !wait_while(|| r.saving(), Duration::from_secs(30), Duration::from_millis(200)) {
            recorder::log_line("quit: the save took over 30 s - going on without it");
        }
        let _ = slint::invoke_from_event_loop(move || {
            WAITING.store(false, Ordering::SeqCst);
            then();
        });
    });
}

/// `then` on the UI thread once no clip is being saved (30 s at most), for a job that can't wait on a worker. 17 Dec
/// 2026 (bug hunt 2, W4): a clicked update ended Echo at once, in the middle of a save - the clip was lost.
pub fn when_saved(then: impl FnOnce() + 'static) {
    let Some(r) = rec().filter(|r| r.saving()) else { return then() };
    recorder::log_line("update: a clip is being saved - the update waits for it");
    let then = std::cell::RefCell::new(Some(then));
    let t = std::rc::Rc::new(slint::Timer::default());
    let t2 = std::rc::Rc::downgrade(&t);
    let start = Instant::now();
    t.start(slint::TimerMode::Repeated, Duration::from_millis(200), move || {
        if r.saving() && start.elapsed() < Duration::from_secs(30) {
            return;
        }
        if let Some(t) = t2.upgrade() {
            t.stop();
        }
        HELD.with(|h| h.borrow_mut().retain(|x| x.running()));
        if let Some(f) = then.borrow_mut().take() {
            f();
        }
    });
    HELD.with(|h| h.borrow_mut().push(t));
}

thread_local! {
    /// when_saved's timers, kept alive until they fire
    static HELD: std::cell::RefCell<Vec<std::rc::Rc<slint::Timer>>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// On a worker: wait for a clip being saved (30 s at most) before a folder is renamed or merged - the save's last step
/// renames its .saving.tmp in the old folder, and a moved one was swept an hour later (16 Dec 2026, bug hunt L8)
pub fn until_saved() {
    wait_for_saves("folders: a clip is being saved - the folder change waits for it");
}

/// the same for whoever says in the log what waits
pub fn wait_for_saves(line: &str) {
    if let Some(r) = rec().filter(|r| r.saving()) {
        recorder::log_line(line);
        let _ = wait_while(|| r.saving(), Duration::from_secs(30), Duration::from_millis(200));
    }
}

/// a file still being written (a save's .saving.tmp, an export's .render.tmp, a download's .part): a merge leaves it
pub fn in_the_making(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.ends_with(".tmp") || n.ends_with(".part")
}

/// waits while `busy` says so, `max` at most; false = it was still busy then
fn wait_while(busy: impl Fn() -> bool, max: Duration, step: Duration) -> bool {
    let t = Instant::now();
    while busy() {
        if t.elapsed() >= max {
            return false;
        }
        std::thread::sleep(step);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::wait_while;

    #[test]
    fn merge_skips_files_being_saved() {
        assert!(super::in_the_making("2026-12-16 21-04-11.saving.tmp"));
        assert!(super::in_the_making("clip.render.TMP"));
        assert!(super::in_the_making("clip.mp4.part"));
        assert!(!super::in_the_making("2026-12-16 21-04-11.mp4"));
    }
    use std::cell::Cell;
    use std::time::Duration;

    #[test]
    fn quit_waits_for_a_running_save() {
        let looks = Cell::new(0);
        // the save ends after a few looks: Quit goes on then, not before
        assert!(wait_while(|| { looks.set(looks.get() + 1); looks.get() < 4 }, Duration::from_secs(5), Duration::from_millis(1)));
        assert_eq!(looks.get(), 4);
        // a save that never ends doesn't keep Echo open for ever
        assert!(!wait_while(|| true, Duration::from_millis(30), Duration::from_millis(5)));
        // nothing being saved: no wait at all
        assert!(wait_while(|| false, Duration::ZERO, Duration::from_secs(9)));
    }
}
