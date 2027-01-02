//! Skia can't draw on every graphics driver, and Slint only finds that out when the window is made: Echo ended there, in the
//! tray too, so it didn't record, and no switch or newer version could reach that PC. This file goes back to femtovg by itself:
//! - the driver says no: noted, and Echo starts once more with femtovg. The window's loop ends with an error then, or (on Linux, where
//!   Slint asks the desktop for its colours first and makes the window later) goes on for good without any window;
//! - the driver takes Echo down without a word: a number is written before the window is made and before its first picture, and
//!   taken away once each has worked. Two starts in a row that never got there count as a no.
//! A no holds for this version of Echo. A power cut in that one second is no proof, that's why it takes two.
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

const VERSION: &str = match option_env!("ECHO_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
const NO: &str = "no";
/// starts in a row that broke off before I believe that it's the driver
const TWICE: u32 = 2;
/// looks for the window, four a second: 20 seconds. Slint makes it as soon as the loop runs, also for an Echo that stays in the tray
const LOOKS: u32 = 80;

/// what this start writes down as its number, 0 = femtovg draws and nothing is written
static MINE: AtomicU32 = AtomicU32::new(0);
/// 0 = no window yet, 1 = made, 2 = its first picture is being drawn, 3 = drawn
static STEP: AtomicU32 = AtomicU32::new(0);

fn file() -> PathBuf {
    echo_core::recorder::app_dir_pub().join("skia-start")
}

/// how many starts of this version broke off, None = it's a no. Another version's file says nothing about this one
fn broken(text: Option<&str>, version: &str) -> Option<u32> {
    let Some((v, how)) = text.and_then(|t| t.trim().split_once(' ')) else { return Some(0) };
    if v != version {
        return Some(0);
    }
    if how == NO {
        return None;
    }
    Some(how.parse().unwrap_or(0)).filter(|n| *n < TWICE)
}

fn past() -> Option<u32> {
    broken(std::fs::read_to_string(file()).ok().as_deref(), VERSION)
}

fn put(how: &str) {
    let _ = std::fs::write(file(), format!("{VERSION} {how}"));
}

/// engine.rs, before anything is drawn: may Skia have a go on this PC?
pub fn may_try() -> bool {
    past().is_some()
}

/// rec_core::wire, once this Echo holds the recorder's lock (a second click on Echo's icon makes no window and proves nothing).
/// `window` = is Echo's window there?
pub fn starting(window: impl Fn() -> bool + 'static) {
    if !crate::engine::skia() {
        if cfg!(feature = "skia") && !may_try() {
            echo_core::recorder::log_line("engine: Skia didn't start on this PC, femtovg draws");
        }
        return;
    }
    let n = past().unwrap_or(0) + 1;
    MINE.store(n, SeqCst);
    put(&n.to_string());
    let looks = std::cell::Cell::new(0);
    LOOK.with(|t| {
        t.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(250), move || {
            looks.set(looks.get() + 1);
            if window() {
                window_made();
            } else if looks.get() >= LOOKS && refused("no window came") {
                LOOK.with(|t| t.stop());
                return crate::lib_set::restart_now();
            }
            if STEP.load(SeqCst) != 0 || looks.get() >= LOOKS {
                LOOK.with(|t| t.stop());
            }
        });
    });
}

thread_local! {
    static LOOK: slint::Timer = slint::Timer::default();
}

/// Echo's window is there. A start in the tray on Wayland drops it again at once (rec_core.rs) and says so itself
pub fn window_made() {
    if MINE.load(SeqCst) != 0 && STEP.compare_exchange(0, 1, SeqCst, SeqCst).is_ok() {
        works();
    }
}

fn works() {
    let _ = std::fs::remove_file(file());
}

/// the window's first picture: `done` = it's on the screen. A window out of the tray gets here hours after the start
pub fn first_picture(done: bool) {
    let n = MINE.load(SeqCst);
    if n == 0 || STEP.load(SeqCst) == 3 {
        return;
    }
    if !done {
        STEP.store(2, SeqCst);
        put(&n.to_string());
    } else if STEP.load(SeqCst) == 2 {
        STEP.store(3, SeqCst);
        works();
    }
}

/// No window: the loop ended with an error, or runs without one. true = it was Skia that didn't start: Echo should start once more
pub fn refused(error: &str) -> bool {
    if MINE.load(SeqCst) == 0 || STEP.load(SeqCst) != 0 {
        return false;
    }
    put(NO);
    echo_core::recorder::log_line(&format!("engine: Skia can't start here ({error}), Echo starts again with femtovg"));
    // without the note the next one would try Skia again, and the one after it
    past().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_broken_starts_or_one_plain_no_end_skia_for_this_version() {
        assert_eq!(broken(None, "2.0.67"), Some(0));
        assert_eq!(broken(Some("2.0.67 1"), "2.0.67"), Some(1), "one can be a power cut");
        assert_eq!(broken(Some("2.0.67 2"), "2.0.67"), None);
        assert_eq!(broken(Some("2.0.67 no\n"), "2.0.67"), None);
        // the next version gets a new try, and a file cut off halfway is no proof
        assert_eq!(broken(Some("2.0.67 no"), "2.0.68"), Some(0));
        for t in ["", "2.0.67", "2.0.67 ", "2.0.67 x"] {
            assert_eq!(broken(Some(t), "2.0.67"), Some(0), "{t:?}");
        }
    }
}
