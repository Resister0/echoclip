//! Ends the Windows graphics encoder the way Media Foundation asks for: no more pictures, shut down, and only then let go of it. Before 27
//! Dec 2026 it was only let go of. NVIDIA's encoder can still have work on one of Windows' threads then (RTWorkQ.DLL), which used memory
//! that was gone: Echo crashed in ntdll.dll, on NVIDIA cards only.
//!
//! 28 Dec 2026: shutting it down made that rarer (5 PCs in 100 a day, then 2), it didn't end it. Media Foundation doesn't say that work which
//! runs already is over when Shutdown comes back, and Echo ended the encoder right after it had given it a picture. So NVIDIA's gets a
//! thread of its own at the end: it finishes what it has (`empty`), is shut down, and is let go of 2 s later. On that thread nobody waits
//! for it: the next recording starts at once and the screen capture is free. The other makers' encoders end as before.

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
#[cfg(windows)]
use std::sync::atomic::{AtomicU64, AtomicUsize};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// switch `off:encoder_shutdown`: the encoder is only let go of, as before
pub static OFF: AtomicBool = AtomicBool::new(false);
/// switch `off:encoder_drain`: NVIDIA's ends like the others, without finishing its work and without the 2 s
pub static DRAIN_OFF: AtomicBool = AtomicBool::new(false);

/// it finishes one or two pictures in some ms; a driver that doesn't answer isn't waited for longer
#[cfg_attr(not(windows), allow(dead_code))]
const FINISH: Duration = Duration::from_millis(500);
/// how long an encoder that was shut down is still kept. It may count against the few encoders NVIDIA allows at a time, so not long
#[cfg_attr(not(windows), allow(dead_code))]
const KEEP: Duration = Duration::from_secs(2);

/// how many encoders there are, how many of them are just being shut down, and when the last one was (ms since 1970, 0 = none yet)
#[cfg(windows)]
static ALIVE: AtomicUsize = AtomicUsize::new(0);
#[cfg(windows)]
static ENDING: AtomicUsize = AtomicUsize::new(0);
#[cfg(windows)]
static ENDED: AtomicU64 = AtomicU64::new(0);
/// what still breaks this soon after an encoder's end most likely comes from it
#[cfg_attr(not(windows), allow(dead_code))]
const SOON: u64 = 5000;

#[cfg(windows)]
fn clock() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_millis() as u64)
}

/// For a crash report: was an encoder being shut down, had one just been, or did one run? None = there was none. Only reads numbers, so a
/// program that is going down can ask too.
#[cfg(windows)]
pub fn moment() -> Option<&'static str> {
    said(ENDING.load(SeqCst), clock().saturating_sub(ENDED.load(SeqCst)), ALIVE.load(SeqCst), crate::encsteps::doing())
}

#[cfg_attr(not(windows), allow(dead_code))]
fn said(ending: usize, since: u64, alive: usize, doing: &'static str) -> Option<&'static str> {
    match () {
        _ if ending > 0 => Some("while an encoder was shut down"), // English for everybody
        _ if since < SOON => Some("right after an encoder ended"), // English for everybody
        _ if alive > 0 => Some(doing),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    /// no more pictures come
    End,
    /// the pictures still inside are finished
    Drain,
    /// the pictures still inside are thrown away
    Flush,
    /// its threads and its event queue stop
    Shutdown,
}

/// Does the parts in order. One that fails doesn't keep the next ones from being done: the last one is what counts.
/// Returns the first thing that went wrong.
pub fn end(mut part: impl FnMut(Part) -> Result<(), String>) -> Option<String> {
    let mut bad = None;
    for p in [Part::End, Part::Flush, Part::Shutdown] {
        if let Err(x) = part(p) {
            bad.get_or_insert(format!("{p:?}: {x}"));
        }
    }
    bad
}

/// The same for NVIDIA's: its work is finished first. `fed` = it got a picture (one that never did may never answer). When it doesn't finish,
/// what is inside is thrown away as before.
pub fn end_idle(fed: bool, mut part: impl FnMut(Part) -> Result<(), String>) -> Option<String> {
    let mut idle = Err(String::new());
    let mut bad = part(Part::End).err().map(|x| format!("{:?}: {x}", Part::End));
    if fed {
        idle = part(Part::Drain);
        if let Err(x) = &idle {
            bad.get_or_insert(format!("{:?}: {x}", Part::Drain));
        }
    }
    let rest: &[Part] = if idle.is_ok() { &[Part::Shutdown] } else { &[Part::Flush, Part::Shutdown] };
    for p in rest {
        if let Err(x) = part(*p) {
            bad.get_or_insert(format!("{p:?}: {x}"));
        }
    }
    bad
}

/// what the encoder says while it finishes
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Said {
    /// a finished picture has to be taken
    Output,
    /// all of it is finished
    Done,
    /// something that doesn't matter now, like a wish for the next picture
    Other,
    /// nothing right now
    Nothing,
}

/// Takes what still comes out until the encoder says that it's done. `nap` waits a moment and says whether there is time left.
pub fn empty(mut next: impl FnMut() -> Result<Said, String>, mut take: impl FnMut() -> Result<(), String>, mut nap: impl FnMut() -> bool) -> Result<(), String> {
    loop {
        match next()? {
            Said::Done => return Ok(()),
            Said::Output => take()?,
            Said::Other => {}
            Said::Nothing => {
                if !nap() {
                    return Err("it didn't finish in time".into()); // English for everybody
                }
            }
        }
    }
}

/// The encoders that are ending or still kept
#[derive(Default)]
pub struct Kept {
    /// how many, and the round: a new round ends every wait of the one before
    now: Mutex<(usize, u64)>,
    moved: Condvar,
}

impl Kept {
    pub const fn new() -> Self {
        Kept { now: Mutex::new((0, 0)), moved: Condvar::new() }
    }

    /// One more. With two there already they go now, so a setting that is changed again and again doesn't pile them up.
    pub fn add(&self) -> u64 {
        let mut n = self.now.lock().unwrap_or_else(|e| e.into_inner());
        if n.0 >= 2 {
            n.1 += 1;
            self.moved.notify_all();
        }
        n.0 += 1;
        n.1
    }

    /// waits `long`, or until it is asked to go
    pub fn wait(&self, round: u64, long: Duration) {
        let n = self.now.lock().unwrap_or_else(|e| e.into_inner());
        drop(self.moved.wait_timeout_while(n, long, |n| n.1 == round));
    }

    pub fn gone(&self) {
        self.now.lock().unwrap_or_else(|e| e.into_inner()).0 -= 1;
        self.moved.notify_all();
    }

    /// All of them go now. True = there were some and they are gone, so a new encoder that was refused can be tried once more.
    pub fn clear(&self, long: Duration) -> bool {
        let mut n = self.now.lock().unwrap_or_else(|e| e.into_inner());
        if n.0 == 0 {
            return false;
        }
        n.1 += 1;
        self.moved.notify_all();
        let (n, _) = self.moved.wait_timeout_while(n, long, |n| n.0 > 0).unwrap_or_else(|e| e.into_inner());
        n.0 == 0
    }
}

static KEPT: Kept = Kept::new();

/// Echo is about to end: the ones still kept go first, while everything they need is there. Doesn't wait for long, nor when there are none.
pub fn quit() {
    KEPT.clear(Duration::from_millis(600));
}

/// Makes an encoder. When that fails while an old one is still kept, that one goes and it's tried once more: NVIDIA allows only a few at a time
pub fn make<T>(new: impl Fn() -> Result<T, String>) -> Result<T, String> {
    make_with(&KEPT, new)
}

fn make_with<T>(kept: &Kept, new: impl Fn() -> Result<T, String>) -> Result<T, String> {
    // asked before the first try: an encoder that fails on the way is one of the kept ones itself
    let old = kept.now.lock().unwrap_or_else(|e| e.into_inner()).0 > 0;
    new().or_else(|x| if old && kept.clear(Duration::from_secs(1)) { new() } else { Err(x) })
}

/// Held next to the encoder from the moment it exists, so a start that fails halfway ends it too
#[cfg(windows)]
pub use win::Ender;

#[cfg(windows)]
mod win {
    use super::*;
    use std::mem::ManuallyDrop;
    use std::sync::Arc;
    use windows::core::Interface;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    /// an encoder on its way to the thread that ends it
    struct Going(IMFTransform);
    // SAFETY: a hardware encoder is free-threaded (made in the multithreaded apartment, where the new thread is too), and the thread that fed
    // it doesn't call it any more.
    unsafe impl Send for Going {}

    pub struct Ender {
        mft: IMFTransform,
        nvidia: bool,
        fed: AtomicBool,
        log: fn(&str),
    }

    impl Ender {
        pub fn new(mft: IMFTransform, nvidia: bool, log: fn(&str)) -> Self {
            ALIVE.fetch_add(1, SeqCst);
            crate::encsteps::setup();
            Ender { mft, nvidia, fed: AtomicBool::new(false), log }
        }

        /// it got a picture
        pub fn fed(&self) {
            self.fed.store(true, SeqCst);
        }
    }

    impl Drop for Ender {
        fn drop(&mut self) {
            ALIVE.fetch_sub(1, SeqCst);
            ENDED.store(clock(), SeqCst); // it's let go of right after this, switched off or not
            if OFF.load(SeqCst) {
                return;
            }
            let (log, fed) = (self.log, self.fed.load(SeqCst));
            if !self.nvidia || DRAIN_OFF.load(SeqCst) {
                return finish(log, || end(|p| part(&self.mft, p)));
            }
            let round = KEPT.add();
            let going = Arc::new(Mutex::new(Some(Going(self.mft.clone()))));
            let theirs = going.clone();
            let started = std::thread::Builder::new().name("encoder end".into()).spawn(move || {
                // SAFETY: COM start-up on this thread, for the calls below.
                let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                let mft = theirs.lock().unwrap_or_else(|e| e.into_inner()).take();
                if let Some(Going(mft)) = mft {
                    finish(log, || end_idle(fed, |p| part(&mft, p)));
                    KEPT.wait(round, KEEP);
                    ENDED.store(clock(), SeqCst); // what breaks now comes from here
                    drop(mft);
                }
                KEPT.gone();
            });
            if started.is_err() {
                // no thread to spare on this PC: on the spot, as for the others
                finish(log, || end(|p| part(&self.mft, p)));
                KEPT.gone();
            }
        }
    }

    fn finish(log: fn(&str), end: impl FnOnce() -> Option<String>) {
        ENDING.fetch_add(1, SeqCst);
        let since = Instant::now();
        let bad = end();
        ENDING.fetch_sub(1, SeqCst);
        ENDED.store(clock(), SeqCst);
        let ms = since.elapsed().as_millis();
        if bad.is_some() || ms > 300 {
            log(&format!("gpu: the encoder ended in {ms} ms{}", bad.map(|x| format!(" ({x})")).unwrap_or_default()));
        }
    }

    fn part(mft: &IMFTransform, p: Part) -> Result<(), String> {
        // SAFETY: calls on a living encoder, from the one thread that still uses it.
        unsafe {
            match p {
                Part::End => mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0),
                Part::Flush => mft.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0),
                Part::Shutdown => mft.cast::<IMFShutdown>().and_then(|s| s.Shutdown()),
                Part::Drain => return drain(mft),
            }
        }
        .map_err(|x| x.to_string())
    }

    fn drain(mft: &IMFTransform) -> Result<(), String> {
        let text = |x: windows::core::Error| x.to_string();
        let events: IMFMediaEventGenerator = mft.cast().map_err(text)?;
        // SAFETY: as in `part`.
        unsafe { mft.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0) }.map_err(text)?;
        let since = Instant::now();
        let next = || {
            // SAFETY: asks the encoder's own event queue, without waiting.
            let kind = match unsafe { events.GetEvent(MF_EVENT_FLAG_NO_WAIT).and_then(|e| e.GetType()) } {
                Ok(k) => k as i32,
                Err(x) if x.code() == MF_E_NO_EVENTS_AVAILABLE => return Ok(Said::Nothing),
                Err(x) => return Err(text(x)),
            };
            Ok(match kind {
                k if k == METransformDrainComplete.0 => Said::Done,
                k if k == METransformHaveOutput.0 => Said::Output,
                k if k == MEError.0 => return Err("the encoder reports an error".into()), // English for everybody
                _ => Said::Other,
            })
        };
        let take = || {
            let mut out = [MFT_OUTPUT_DATA_BUFFER::default()];
            // SAFETY: the encoder brings its own sample; it and the events are taken out once and let go of here.
            unsafe {
                let r = mft.ProcessOutput(0, &mut out, &mut 0);
                drop((ManuallyDrop::take(&mut out[0].pSample), ManuallyDrop::take(&mut out[0].pEvents)));
                match r {
                    Err(x) if x.code() != MF_E_TRANSFORM_STREAM_CHANGE => Err(text(x)),
                    _ => Ok(()),
                }
            }
        };
        empty(next, take, || {
            std::thread::sleep(Duration::from_millis(2));
            since.elapsed() < FINISH
        })
    }
}

#[cfg(all(test, windows))]
#[path = "encshut_tests.rs"]
mod made_up;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_encoder_is_always_shut_down_and_that_comes_last() {
        for fails in [None, Some(Part::End), Some(Part::Flush), Some(Part::Shutdown)] {
            let mut did = vec![];
            let bad = end(|p| {
                did.push(p);
                if fails == Some(p) { Err("no".into()) } else { Ok(()) }
            });
            assert_eq!(did, [Part::End, Part::Flush, Part::Shutdown]);
            assert_eq!(bad, fails.map(|p| format!("{p:?}: no")));
        }
    }

    #[test]
    fn a_crash_says_what_the_encoder_was_doing() {
        assert_eq!(said(1, u64::MAX, 1, "x"), Some("while an encoder was shut down"), "the next one may run already");
        assert_eq!(said(0, 40, 1, "x"), Some("right after an encoder ended"));
        assert_eq!(said(0, SOON, 1, "while an encoder ran (frame in)"), Some("while an encoder ran (frame in)"));
        assert_eq!(said(0, u64::MAX, 0, "x"), None, "none in this run");
    }

    /// the encoder is held by its Ender before anything can fail, and the Ender goes before the rest of the encoder
    #[test]
    fn the_recorder_holds_it_from_the_start() {
        let src = &include_str!("gpucap.rs").replace("\r\n", "\n"); // as git puts it on a Windows PC
        let (made, first) = (src.find("let mft = picked.ok_or").unwrap(), src.find("let attrs = mft.GetAttributes()").unwrap());
        assert!(src[made..first].contains("encshut::Ender::new(mft.clone(), nvidia, log)"));
        assert!(src.contains("struct Encoder {\n    /// goes first"));
        // a picture handed in at the last moment is what it was still working on
        let (slept, fed) = (src.find("std::thread::sleep(due - now);").unwrap(), src.find("|| enc.feed(tex, taken, dur)").unwrap());
        assert!(src[slept..fed].contains("if stop.load(Ordering::Relaxed) { break; }"));
        assert!(src.contains("let mut enc = crate::encshut::make("));
    }
    #[test]
    fn nvidias_finishes_its_work_first() {
        let run = |fed: bool, fails: Option<Part>| {
            let mut did = vec![];
            let bad = end_idle(fed, |p| {
                did.push(p);
                if fails == Some(p) { Err("no".into()) } else { Ok(()) }
            });
            assert_eq!(bad, fails.filter(|f| did.contains(f)).map(|p| format!("{p:?}: no")));
            did
        };
        assert_eq!(run(true, None), [Part::End, Part::Drain, Part::Shutdown], "nothing is left to throw away");
        assert_eq!(run(true, Some(Part::Drain)), [Part::End, Part::Drain, Part::Flush, Part::Shutdown]);
        assert_eq!(run(false, None), [Part::End, Part::Flush, Part::Shutdown], "it never got a picture");
        for fails in [Part::End, Part::Flush, Part::Shutdown] {
            for fed in [true, false] {
                assert_eq!(run(fed, Some(fails)).last(), Some(&Part::Shutdown));
            }
        }
    }

    #[test]
    fn what_still_comes_out_is_taken() {
        let run = |says: &[Result<Said, String>], time: usize| {
            let (mut i, mut taken, mut naps) = (0, 0, 0);
            let r = empty(|| { i += 1; says.get(i - 1).cloned().unwrap_or(Ok(Said::Nothing)) }, || { taken += 1; Ok(()) }, || { naps += 1; naps < time });
            (r.is_ok(), taken, naps)
        };
        use Said::*;
        assert_eq!(run(&[Ok(Other), Ok(Output), Ok(Nothing), Ok(Output), Ok(Done), Ok(Output)], 250), (true, 2, 1));
        assert_eq!(run(&[Ok(Output)], 250), (false, 1, 250), "it never says that it's done");
        assert_eq!(run(&[Ok(Nothing), Err("gone".into())], 250), (false, 0, 1));
        assert!(empty(|| Ok(Output), || Err("no".into()), || true).is_err(), "an output that can't be taken ends it");
    }

    #[test]
    fn a_kept_encoder_makes_room_for_a_new_one() {
        use std::sync::Arc;
        let kept = Arc::new(Kept::new());
        let keep = |long: Duration| {
            let (k, round) = (kept.clone(), kept.add());
            std::thread::spawn(move || { let t = Instant::now(); k.wait(round, long); k.gone(); t.elapsed() })
        };
        let hour = Duration::from_secs(3600);
        // it goes by itself
        assert!(keep(Duration::from_millis(30)).join().unwrap() >= Duration::from_millis(30));
        assert!(!kept.clear(hour), "none there: nothing to wait for");
        // a third one sends the first two away and stays itself
        let (a, b) = (keep(hour), keep(hour));
        let c = keep(hour);
        a.join().unwrap();
        b.join().unwrap();
        assert!(!c.is_finished());
        // a new encoder that is refused gets another try once it is gone
        let tries = std::cell::Cell::new(0);
        let r = make_with(&kept, || { tries.set(tries.get() + 1); if tries.get() == 1 { Err("no room".into()) } else { Ok(()) } });
        assert!(r.is_ok() && tries.get() == 2);
        c.join().unwrap();
        tries.set(0);
        assert_eq!(make_with(&kept, || { tries.set(tries.get() + 1); Err::<(), _>("no".into()) }), Err("no".into()));
        assert_eq!(tries.get(), 1, "without one that is kept the error is its own");
        tries.set(0);
        let fails = || { tries.set(tries.get() + 1); keep(Duration::from_millis(20)); Err::<(), _>("no".into()) };
        assert!(make_with(&kept, fails).is_err() && tries.get() == 1, "the one that just failed is no reason to try again");
    }
}
