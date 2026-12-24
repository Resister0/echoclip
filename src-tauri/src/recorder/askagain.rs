//! A capture part that breaks (a sound device that goes, the graphics card's capture) asks for a new start of the recorder, once a
//! minute at most. The second one within that minute was thrown away: its capture had ended for good, and the sound or the picture
//! was missing until something else restarted the recorder (23 Dec 2026). Now it waits here until the minute is over. When that didn't
//! help either, the next one waits longer: each start empties the buffer, and a device that breaks every time must not cost the clips.

use super::*;

static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static WAITS: Mutex<Option<String>> = Mutex::new(None);
/// how many that waited didn't help
static NO_HELP: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
const APART: u64 = 60;
const LONGER: [u64; 3] = [APART, 5 * 60, 30 * 60];

/// now, or once the minute is over
pub(super) fn ask_restart(why: &str) {
    if now_unix().saturating_sub(LAST.load(Ordering::Relaxed)) < APART {
        log_line(&format!("{why} - restarting once a minute at most, this one waits"));
        *WAITS.lock().unwrap_or_else(|e| e.into_inner()) = Some(why.into());
        return;
    }
    // the last one held for a good while: it did help
    if now_unix().saturating_sub(LAST.load(Ordering::Relaxed)) > LONGER[1] && WAITS.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
        NO_HELP.store(0, Ordering::Relaxed);
    }
    LAST.store(now_unix(), Ordering::Relaxed);
    log_line(&format!("{why} - restarting the recorder"));
    RESTART_REC.store(true, Ordering::Relaxed);
}

/// one that waited is due (for health(), whose restart fixes it)
pub(super) fn due() -> Option<String> {
    due_at(now_unix())
}
fn due_at(now: u64) -> Option<String> {
    if now.saturating_sub(LAST.load(Ordering::Relaxed)) < LONGER[NO_HELP.load(Ordering::Relaxed).min(2)] {
        return None;
    }
    let why = WAITS.lock().unwrap_or_else(|e| e.into_inner()).take()?;
    NO_HELP.fetch_add(1, Ordering::Relaxed);
    LAST.store(now, Ordering::Relaxed);
    Some(why)
}

/// the recorder starts for any reason: every capture is new
pub(super) fn started() {
    *WAITS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// A capture's thread ended. In the recorder's first 10 seconds nobody asked for a new start, because start() tries the next way
/// itself - but start() is done after 1-3 of them, and a graphics driver that failed once more left clips without a picture.
/// `stop` = this way was given up or the recorder stopped. `handed` = ffmpeg gets its picture from this capture: where the backup's
/// couldn't start, ffmpeg grabs the screen itself under the same `stop` and records fine, and a new start would only empty the buffer.
#[cfg(any(windows, test))]
pub(super) fn ended_early(began: Instant, stop: &AtomicBool, handed: &AtomicBool, why: &str) {
    while !stop.load(Ordering::Relaxed) && began.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(100));
    }
    if !stop.load(Ordering::Relaxed) && handed.load(Ordering::Relaxed) {
        ask_restart(why);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_break_within_a_minute_is_kept_for_later() {
        let t = now_unix();
        LAST.store(t, Ordering::Relaxed);
        ask_restart("the headset is gone");
        assert_eq!(due_at(t + 30), None, "one a minute");
        assert_eq!(due_at(t + 61), Some("the headset is gone".into()));
        assert_eq!(due_at(t + 400), None, "once");
        // broken again right after that start: 5 minutes, then 30
        ask_restart("the headset is gone");
        assert_eq!((due_at(t + 61 + 61), due_at(t + 61 + 301).is_some()), (None, true));
        ask_restart("the headset is gone");
        assert_eq!((due_at(t + 362 + 301), due_at(t + 362 + 1801).is_some()), (None, true));
        NO_HELP.store(0, Ordering::Relaxed);
        // a new start in between made new captures
        LAST.store(t, Ordering::Relaxed);
        ask_restart("again");
        started();
        assert_eq!(due_at(t + 61), None);
        // a way that start() gave up, or a stopped recorder, asks for nothing
        LAST.store(t, Ordering::Relaxed);
        ended_early(Instant::now(), &AtomicBool::new(true), &AtomicBool::new(true), "x");
        assert_eq!(due_at(t + 61), None);
        // the backup's capture ended after 5 s: with ffmpeg's own screen grab in use nothing is missing, else the picture is
        let Some(began) = Instant::now().checked_sub(Duration::from_secs(10)) else { return };
        ended_early(began, &AtomicBool::new(false), &AtomicBool::new(false), "x");
        assert_eq!(due_at(t + 61), None);
        ended_early(began, &AtomicBool::new(false), &AtomicBool::new(true), "the picture is gone");
        assert_eq!(due_at(t + 61), Some("the picture is gone".into()));
    }
}
