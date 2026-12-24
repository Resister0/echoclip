//! Pressing Record: how long the recorder's start is watched, and a second press that calls it off.
//!
//! With its own Recording settings a Record restarts the recorder. Every start waited 3 seconds to see that ffmpeg stays
//! up, so "Starting…" stood there for four or five seconds, and pressing the button again did nothing (23 Dec 2026).

use super::membuf;
use std::path::Path;
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// start_session's answer when the button or key was pressed again before the Record ran: nothing went wrong
pub const CALLED_OFF: &str = "Recording cancelled";

/// how long a start is watched before it counts as working
const FULL: Duration = Duration::from_secs(3);
/// how long ffmpeg has to go on after its first piece has something in it
const STEADY: Duration = Duration::from_millis(500);

const IDLE: u8 = 0;
const STARTING: u8 = 1;
/// called off: the recorder goes back to the Clipping settings
const LEAVING: u8 = 2;
static STATE: AtomicU8 = AtomicU8::new(IDLE);
/// Record was pressed again while the one called off is still leaving: it starts right after
static NEXT: AtomicBool = AtomicBool::new(false);
/// the recording modes that worked since Echo started
static WORKED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// one Record that starts; dropped = it didn't, and the next one may
pub(super) struct Start(bool);

impl Start {
    /// Err = one starts already, or this one was called off while it waited for the one before it
    pub(super) fn begin() -> Result<Start, String> {
        let free = || STATE.compare_exchange(IDLE, STARTING, Ordering::SeqCst, Ordering::SeqCst);
        match free() {
            Ok(_) => return Ok(Start(false)),
            Err(LEAVING) if !NEXT.swap(true, Ordering::SeqCst) => {}
            Err(_) => return Err("already recording".into()),
        }
        loop {
            std::thread::sleep(Duration::from_millis(30));
            if !NEXT.load(Ordering::SeqCst) {
                return Err(CALLED_OFF.into());
            }
            if free().is_ok() {
                // called off in this very moment: the same answer
                return if NEXT.swap(false, Ordering::SeqCst) { Ok(Start(false)) } else { drop(Start(false)); Err(CALLED_OFF.into()) };
            }
        }
    }

    /// The Record runs from here on (a press stops and saves it). false = it was called off before.
    pub(super) fn runs(&mut self) -> bool {
        self.0 = STATE.compare_exchange(STARTING, IDLE, Ordering::SeqCst, Ordering::SeqCst).is_ok();
        self.0
    }
}

impl Drop for Start {
    fn drop(&mut self) {
        if !self.0 {
            STATE.store(IDLE, Ordering::SeqCst);
        }
    }
}

/// a Record was asked for and doesn't run yet
pub fn starting() -> bool {
    NEXT.load(Ordering::SeqCst) || STATE.load(Ordering::SeqCst) == STARTING
}

/// Pressed again before it ran: it won't start. false = nothing is starting.
pub fn call_off() -> bool {
    NEXT.swap(false, Ordering::SeqCst) || STATE.compare_exchange(STARTING, LEAVING, Ordering::SeqCst, Ordering::SeqCst).is_ok()
}

pub(super) fn called_off() -> bool {
    STATE.load(Ordering::SeqCst) == LEAVING
}

/// this mode records on this PC
pub(super) fn worked(mode: &str) {
    let mut w = WORKED.lock().unwrap_or_else(|e| e.into_inner());
    if !w.iter().any(|m| m == mode) {
        w.push(mode.into());
    }
}

/// Windows: the pipe Echo's capture waits on for ffmpeg. A start that's called off can end ffmpeg before it opened the
/// pipe, and the capture would wait there for good, with the screen still being captured.
static PIPE: Mutex<Option<String>> = Mutex::new(None);
pub(super) fn waits_on(pipe: Option<String>) {
    *PIPE.lock().unwrap_or_else(|e| e.into_inner()) = pipe;
}
/// ffmpeg is gone: opens the pipe once, so a capture that still waits wakes up and sees that it's over. One ffmpeg did
/// open has only one place, so this does nothing there.
pub(super) fn let_go() {
    if let Some(p) = PIPE.lock().unwrap_or_else(|e| e.into_inner()).take() {
        wake(&p);
    }
}
/// Opens the pipe for a moment, for a capture that still waits for ffmpeg to connect. Windows only: Linux' pipe (a FIFO) holds whoever
/// opens it until somebody writes, also after its file is gone. gpu-screen-recorder that hangs never does, and the start, with every
/// save behind it, waited there for good. Nobody has to be woken there either: the thread in `gpu_input` ends that program by itself.
pub(super) fn wake(pipe: &str) {
    if cfg!(windows) {
        let _ = std::fs::OpenOptions::new().read(true).open(pipe);
    }
}

/// Watches a recorder that was just started. true = nothing more to wait for: pictures are in its first piece and it
/// went on for half a second, or the Record was called off (`off`). false = the full time is over or ffmpeg quit: the
/// caller looks closer. Only a mode that worked before since Echo started is let through early; an encoder that is
/// tried for the first time still gets the full time, because some quit only after a second or two.
pub(super) fn watch(child: &mut Child, buf: &Path, mode: &str, off: bool) -> bool {
    let known = WORKED.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|m| m == mode);
    watch_for(child, buf, known, &|| off && called_off(), FULL)
}

fn watch_for(child: &mut Child, buf: &Path, known: bool, off: &dyn Fn() -> bool, full: Duration) -> bool {
    let t = Instant::now();
    let mut first: Option<Instant> = None;
    while t.elapsed() < full {
        if off() {
            return true;
        }
        if !matches!(child.try_wait(), Ok(None)) {
            return false;
        }
        if known && first.is_none() && has_bytes(buf) {
            first = Some(Instant::now());
        }
        if first.is_some_and(|f| f.elapsed() >= STEADY) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    false
}

/// ffmpeg writes nothing into a piece before every track has something, the picture included. A piece in memory is only
/// listed once it has bytes.
pub(super) fn has_bytes(buf: &Path) -> bool {
    membuf::list(buf).is_ok_and(|v| v.iter().any(|(_, p)| std::fs::metadata(p).map_or(true, |m| m.len() > 0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pipe_is_opened_once_after_the_end() {
        let f = std::env::temp_dir().join(format!("echo-pipe-{}", std::process::id()));
        let _ = std::fs::write(&f, "x");
        waits_on(Some(f.to_string_lossy().into_owned()));
        let_go();
        assert!(PIPE.lock().unwrap().is_none(), "opened, and not a second time");
        let_go();
        let _ = std::fs::remove_file(&f);
    }

    /// gpu-screen-recorder that hangs before it opens its output: nobody ever writes into this one
    #[cfg(target_os = "linux")]
    #[test]
    fn a_pipe_nobody_writes_into_holds_nothing_up() {
        let f = std::env::temp_dir().join(format!("echo-fifo-{}", std::process::id()));
        let _ = std::fs::remove_file(&f);
        assert!(std::process::Command::new("mkfifo").arg(&f).status().unwrap().success());
        let (tx, rx) = std::sync::mpsc::channel();
        let name = f.to_string_lossy().into_owned();
        std::thread::spawn(move || {
            wake(&name);
            let _ = tx.send(());
        });
        assert!(rx.recv_timeout(Duration::from_secs(5)).is_ok(), "still waiting");
        let _ = std::fs::remove_file(&f);
    }

    /// everything about one Record at a time, in one test: the state is shared
    #[test]
    fn a_second_press_calls_the_start_off_and_a_third_starts_again() {
        assert!(!starting() && !call_off(), "nothing starts, so there's nothing to call off");

        // a start nobody interrupts
        let mut s = Start::begin().unwrap();
        assert!(starting());
        assert!(Start::begin().is_err_and(|e| e == "already recording"));
        assert!(s.runs());
        assert!(!starting() && !call_off(), "it runs: the next press stops and saves it");
        drop(s);

        // called off before it ran
        let mut s = Start::begin().unwrap();
        assert!(call_off() && called_off());
        assert!(!starting() && !call_off(), "the button is free again at once");
        assert!(!s.runs());

        // pressed again while the first one leaves: it waits, then starts
        let next = std::thread::spawn(|| Start::begin().map(|mut s| s.runs()));
        while !starting() {
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(s);
        assert_eq!(next.join().unwrap(), Ok(true));

        // and that one can be called off while it waits
        let s = Start::begin().unwrap();
        assert!(call_off());
        let next = std::thread::spawn(|| Start::begin().map(|_| ()));
        while !starting() {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(call_off());
        assert_eq!(next.join().unwrap(), Err(CALLED_OFF.to_string()));
        drop(s);
        assert!(Start::begin().is_ok(), "a start that failed leaves nothing behind");
        assert!(!starting());
    }

    #[cfg(unix)]
    #[test]
    fn only_a_mode_that_worked_is_let_through_early() {
        let dir = std::env::temp_dir().join(format!("echo-recstart-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let run = |secs: &str| std::process::Command::new("sleep").arg(secs).spawn().unwrap();
        let end = |mut c: Child| {
            let _ = c.kill();
            let _ = c.wait();
        };
        let (full, never) = (Duration::from_millis(1500), || false);

        // an empty piece proves nothing: the full time
        std::fs::write(dir.join("seg_0000.ts"), b"").unwrap();
        let (mut c, t) = (run("20"), Instant::now());
        assert!(!watch_for(&mut c, &dir, true, &never, full));
        assert!(t.elapsed() >= full);

        // called off: at once
        let t = Instant::now();
        assert!(watch_for(&mut c, &dir, false, &|| true, full));
        assert!(t.elapsed() < STEADY);

        // bytes in the piece: early for a mode that worked before, the full time for a new one
        std::fs::write(dir.join("seg_0000.ts"), b"G").unwrap();
        let t = Instant::now();
        assert!(watch_for(&mut c, &dir, true, &never, full));
        assert!(t.elapsed() >= STEADY && t.elapsed() < full);
        assert!(!watch_for(&mut c, &dir, false, &never, full));
        end(c);

        // ffmpeg quit: known at once, and never taken for working
        let (mut c, t) = (run("0"), Instant::now());
        assert!(!watch_for(&mut c, &dir, true, &never, full));
        assert!(t.elapsed() < full);
        end(c);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
