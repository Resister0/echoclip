//! The microphone's noise filter: a small model that is downloaded once (RNNoise); without it ffmpeg's own simpler filter is used. The
//! download used to stand in the way of the recorder's start: on a network that blocks the address without an answer it took about 50 s
//! before anything was recorded, at every start and again for each encoder that was tried (K7 check, 23 Dec 2026).
//!
//! Now a thread of its own fetches it. A start waits 3 seconds at most for that, which is plenty on a network that works (85 KB), so a
//! new Echo has the good filter from its first clip on as before. Else the simpler one records, and the next start of the recorder takes
//! the model when it's there: a restart for it would empty the replay buffer.

use super::wholefile::download_checked;
use super::{app_dir, log_line};
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const URL: &str = "https://raw.githubusercontent.com/GregorR/rnnoise-models/master/somnolent-hogwash-2018-09-01/sh.rnnn";
const SUM: &str = "sha256:70bb6685eb0c2a1d18e2918dca3fbfbd39317010b1802eb1b6ea73a92f3fdec0";
/// a start waits this long for the download, once
const PATIENCE: Duration = Duration::from_secs(3);
/// no new try before (Wi-Fi that comes up after signing in has it by then)
const AGAIN: Duration = Duration::from_secs(600);

#[derive(Clone, Copy)]
enum Fetch {
    Never,
    Runs,
    Failed(Instant),
}
static FETCH: Mutex<Fetch> = Mutex::new(Fetch::Never);

fn may_start(f: Fetch) -> bool {
    match f {
        Fetch::Never => true,
        Fetch::Runs => false,
        Fetch::Failed(at) => at.elapsed() > AGAIN,
    }
}

fn whole(p: &Path) -> bool {
    std::fs::metadata(p).is_ok_and(|m| m.len() > 1000)
}

/// The model's file; None = ffmpeg's own filter for now
pub(super) fn denoise_model() -> Option<PathBuf> {
    let p = app_dir().join("rnnoise-sh.rnnn");
    if !whole(&p) {
        let _ = std::fs::create_dir_all(app_dir());
        let to = p.clone();
        // under another name until its fingerprint was checked: a start may look at any moment
        let new = p.with_extension("new");
        soon(&FETCH, PATIENCE, move || download_checked(URL, &new, SUM).and_then(|_| std::fs::rename(&new, &to).map_err(|e| e.to_string())));
    }
    whole(&p).then_some(p)
}

/// runs `get` on its own thread, when it's time for that, and waits `patience` for it at most
fn soon(state: &'static Mutex<Fetch>, patience: Duration, get: impl FnOnce() -> Result<(), String> + Send + 'static) {
    let set = |f: Fetch| *state.lock().unwrap_or_else(|e| e.into_inner()) = f;
    if !may_start(*state.lock().unwrap_or_else(|e| e.into_inner())) {
        return;
    }
    set(Fetch::Runs);
    let (done, wait) = channel();
    let ran = std::thread::Builder::new().spawn(move || {
        let began = Instant::now();
        let r = get();
        *state.lock().unwrap_or_else(|e| e.into_inner()) = if r.is_ok() { Fetch::Never } else { Fetch::Failed(Instant::now()) };
        match r {
            Err(e) => log_line(&format!("audio: noise model download failed ({e}), using afftdn")),
            Ok(()) if began.elapsed() > patience => log_line("audio: the noise model is there, used from the recorder's next start"),
            Ok(()) => {}
        }
        let _ = done.send(());
    });
    match ran {
        Ok(_) => {
            let _ = wait.recv_timeout(patience);
        }
        Err(_) => set(Fetch::Never), // no thread to give: the next start tries again
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[test]
    fn a_download_that_hangs_holds_no_start_up() {
        static STATE: Mutex<Fetch> = Mutex::new(Fetch::Never);
        static TRIES: AtomicU32 = AtomicU32::new(0);
        let short = Duration::from_millis(100);
        let t = Instant::now();
        // five encoders are tried in one start: one download, one wait
        for _ in 0..5 {
            soon(&STATE, short, || {
                TRIES.fetch_add(1, Ordering::SeqCst);
                std::thread::sleep(Duration::from_secs(2));
                Err("no answer".into())
            });
        }
        assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
        assert_eq!(TRIES.load(Ordering::SeqCst), 1);
        assert!(!may_start(Fetch::Runs) && !may_start(Fetch::Failed(Instant::now())));
        if let Some(old) = Instant::now().checked_sub(AGAIN + Duration::from_secs(1)) {
            assert!(may_start(Fetch::Failed(old)));
        }
    }

    #[test]
    fn a_network_that_works_has_it_for_this_start() {
        static STATE: Mutex<Fetch> = Mutex::new(Fetch::Never);
        static THERE: AtomicU32 = AtomicU32::new(0);
        soon(&STATE, Duration::from_secs(20), || {
            std::thread::sleep(Duration::from_millis(50));
            THERE.store(1, Ordering::SeqCst);
            Ok(())
        });
        assert_eq!(THERE.load(Ordering::SeqCst), 1, "waited for");
    }
}
