//! 9 Nov: "efficiency mode" when Echo sits hidden in the tray. The old Echo got it for free: WebView2 put
//! its separate UI processes into Windows' efficiency mode. Here the UI and the recorder share ONE process, so the
//! whole process must NOT go into efficiency mode (EcoQoS + idle priority would slow the capture / audio threads
//! while a game runs - dropped frames, choppy sound). Instead, 30 s after the window was hidden:
//! - the always-on fast timers (editor playhead 16 ms, strip cuts 30 ms, RGB theme + background effect 33 ms) stop -
//!   each woke the UI thread 30-60 times a second for nothing while hidden;
//! - the UI thread alone gets EcoQoS (thread power throttling) + below-normal priority.
//! 24 Dec 2026: the RGB theme and the background effect only do something while Echo is the window in front, so their timers stop as soon as
//! it isn't (`keep_front`, `front`): with the window left open behind a game they woke this thread 60 times a second to look and return.
//! Shown again: the timers restart and the UI thread is back to normal. (Thumbnails / memory: main.rs, after 20 s.)
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};

static TRAY: AtomicBool = AtomicBool::new(false);

thread_local! {
    static SLEEPERS: RefCell<Vec<slint::Timer>> = const { RefCell::new(Vec::new()) };
    static FRONT: RefCell<Vec<slint::Timer>> = const { RefCell::new(Vec::new()) };
    static IN_FRONT: Cell<bool> = const { Cell::new(true) };
    static ASLEEP: Cell<bool> = const { Cell::new(false) };
}

/// keep a repeating timer alive for the whole session; it pauses while Echo is hidden (replaces mem::forget)
pub fn keep(t: slint::Timer) {
    if ASLEEP.with(|a| a.get()) {
        t.stop();
    }
    SLEEPERS.with(|s| s.borrow_mut().push(t));
}

/// `keep` for a timer that has nothing to do while another window is in front
pub fn keep_front(t: slint::Timer) {
    if !runs(IN_FRONT.with(|f| f.get()), ASLEEP.with(|a| a.get())) {
        t.stop();
    }
    FRONT.with(|s| s.borrow_mut().push(t));
}
fn runs(front: bool, asleep: bool) -> bool {
    front && !asleep
}

/// Echo came to the front, or another window did. The timers run a moment longer then, so they can still switch their effect off.
pub fn front(on: bool) {
    // test hook: the effects run without focus (a test copy must not take it from a game)
    if IN_FRONT.with(|f| f.replace(on)) == on || std::env::var_os("ECHO_FX_ANYWAY").is_some() {
        return;
    }
    if on {
        fronts();
    } else {
        slint::Timer::single_shot(std::time::Duration::from_millis(300), fronts);
    }
}
fn fronts() {
    let on = runs(IN_FRONT.with(|f| f.get()), ASLEEP.with(|a| a.get()));
    FRONT.with(|s| s.borrow().iter().filter(|t| t.running() != on).for_each(|t| if on { t.restart() } else { t.stop() }));
}

/// `asleep` for other threads
pub fn in_tray() -> bool {
    TRAY.load(Ordering::Relaxed)
}
/// Echo has been hidden for 30 s
pub fn asleep() -> bool {
    ASLEEP.with(|a| a.get())
}

/// hidden for 30 s
pub fn sleep() {
    if ASLEEP.with(|a| a.replace(true)) {
        return;
    }
    TRAY.store(true, Ordering::Relaxed);
    SLEEPERS.with(|s| s.borrow().iter().for_each(|t| t.stop()));
    fronts();
    ui_thread_eco(true);
    echo_core::recorder::log_line("idle: hidden 30 s - UI timers paused, UI thread in efficiency mode");
}

/// shown again
pub fn wake() {
    if !ASLEEP.with(|a| a.replace(false)) {
        return;
    }
    TRAY.store(false, Ordering::Relaxed);
    SLEEPERS.with(|s| s.borrow().iter().for_each(|t| t.restart()));
    fronts();
    ui_thread_eco(false);
    echo_core::recorder::log_line("idle: window back - UI timers running, UI thread normal");
}

/// EcoQoS + below-normal priority for the CALLING thread (the UI thread) only
#[cfg(windows)]
fn ui_thread_eco(on: bool) {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadInformation, SetThreadPriority, ThreadPowerThrottling, THREAD_POWER_THROTTLING_CURRENT_VERSION,
        THREAD_POWER_THROTTLING_EXECUTION_SPEED, THREAD_POWER_THROTTLING_STATE, THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_NORMAL,
    };
    let st = THREAD_POWER_THROTTLING_STATE {
        Version: THREAD_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: THREAD_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: if on { THREAD_POWER_THROTTLING_EXECUTION_SPEED } else { 0 },
    };
    // SAFETY: the current-thread pseudo handle; the throttling struct and its size outlive the call.
    unsafe {
        let t = GetCurrentThread();
        SetThreadInformation(t, ThreadPowerThrottling, &st as *const _ as *const _, std::mem::size_of::<THREAD_POWER_THROTTLING_STATE>() as u32);
        SetThreadPriority(t, if on { THREAD_PRIORITY_BELOW_NORMAL } else { THREAD_PRIORITY_NORMAL });
    }
}
#[cfg(not(windows))]
fn ui_thread_eco(_on: bool) {}

#[cfg(test)]
mod tests {
    /// behind another window or in the tray the effects' timers stand still; both have to be over before they run again
    #[test]
    fn effects_only_run_in_front() {
        assert!(super::runs(true, false));
        assert!(!super::runs(false, false) && !super::runs(true, true) && !super::runs(false, true));
    }
}
