//! Threads the recorder's start needs. When the PC is out of resources Windows refuses a new one (error 1450), and Rust's plain
//! `thread::spawn` ends in a crash then: on the watch loop's thread that left Echo open and never recording again (two Windows 11
//! PCs, 23 Dec 2026). Here the start ends with an error instead, and Echo tries again as after any other failed start.
//!
//! The trigger is only the system's own answer to that very call: where the thread starts, everything runs as before. It's no fault
//! of an encoder either, so no mode is left out for it and the one that worked last is kept.

use super::*;

static WHY: Mutex<Option<String>> = Mutex::new(None);

/// runs `f` on a thread of its own; true = the system has none to give, `check` says so
pub(super) fn refused(f: impl FnOnce() + Send + 'static) -> bool {
    keep(std::thread::Builder::new().spawn(f).err())
}

fn keep(e: Option<std::io::Error>) -> bool {
    let no = e.is_some();
    if let Some(e) = e {
        *WHY.lock().unwrap_or_else(|x| x.into_inner()) = Some(format!("Recorder failed to start: this PC is out of resources ({e}). Close a few programs or restart the PC"));
    }
    no
}

/// Err once after a thread was refused
pub(super) fn check() -> Result<(), String> {
    WHY.lock().unwrap_or_else(|x| x.into_inner()).take().map_or(Ok(()), Err)
}

/// The sound's thread was refused while ffmpeg runs already: ends ffmpeg and the capture that may still wait for it on `pipe`
pub(super) fn give_up(stop: &AtomicBool, child: &mut Child, pipe: Option<String>) -> Result<(), String> {
    stop.store(true, Ordering::Relaxed);
    let _ = child.kill();
    let _ = child.wait();
    super::recstart::waits_on(pipe);
    super::recstart::let_go();
    check()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_thread_is_an_error_once_and_no_crash() {
        let (tx, rx) = std::sync::mpsc::channel();
        assert!(!refused(move || { let _ = tx.send(1); }), "it runs");
        assert_eq!(rx.recv(), Ok(1));
        assert_eq!(check(), Ok(()));
        assert!(keep(Some(std::io::Error::from_raw_os_error(11))));
        assert!(check().unwrap_err().contains("out of resources"));
        assert_eq!(check(), Ok(()), "the next start isn't stopped by it");
    }
}
