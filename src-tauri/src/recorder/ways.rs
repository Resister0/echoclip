//! Which ways of recording a start leaves out, and when a way that gives no picture has had its time (Windows). All of it is decided
//! here: `start()` (capture.rs) asks `leave_absent` and `skip` before it tries, `in_vain` while it waits for the first picture, and says
//! `worked` or, when nothing worked at all, `forget`.
//!
//! - The zero-copy way ("gpu") was left out for the whole run after one start without a picture in 13 seconds, also when it had recorded
//!   minutes before. A PC with an i7-7700 and 8 GB, full with Roblox and two browsers, had one slow start and then recorded with the
//!   processor, the heaviest way there is (23 Dec 2026). Out at once only on proof now: ffmpeg waited, frames went into the encoder and none
//!   came back for seconds (an RX 9060 XT, Dec 2026). Anything else that takes too long may simply be a full PC: this start goes on with the
//!   next way, and only a second start in a row leaves it out. A start of it with a picture takes both back. With AV1 or HEVC picked one start
//!   tries this way twice (plaincodec.rs): the PC is as full the second time, so that counts once.
//! - The other ways keep their own rule (encproof.rs): there an encoder that hangs while it opens looks just like a slow one.
//! - Encoders of makers whose card isn't in this PC aren't tried: on an Intel-only PC AMD's and NVIDIA's cost two minutes without
//!   recording. They are never the ones that work: AMF, NVENC and Quick Sync all need their own maker's card.
//! - The pictures' own times (framepipe.rs) were left out for the whole run after ffmpeg quit on them once. A full drive makes it quit in
//!   the same moment, so then only that start goes on without them. When ffmpeg quits on the stream without times as well, the times
//!   weren't the reason either (24 Dec 2026).
//! - A capture that ended with an error isn't waited for: its own line in the log says why, and it proves nothing about the encoder.

use super::*;

/// after the 3 seconds every start is watched (recstart.rs)
const FOR_A_PICTURE: Duration = Duration::from_secs(10);

struct Gpu {
    /// starts in a row that got no picture in time, without proof against the encoder
    slow: u32,
    /// the start that runs now is one of them already
    counted: bool,
    out: bool,
}

static GPU: Mutex<Gpu> = Mutex::new(Gpu::new());

impl Gpu {
    const fn new() -> Gpu {
        Gpu { slow: 0, counted: false, out: false }
    }
    /// `proof` = the encoder took frames and gave nothing back
    fn no_picture(&mut self, proof: bool) {
        if !std::mem::replace(&mut self.counted, true) {
            self.slow += 1;
        }
        self.out |= proof || self.slow >= 2;
    }
}

fn gpu() -> std::sync::MutexGuard<'static, Gpu> {
    GPU.lock().unwrap_or_else(|e| e.into_inner())
}

/// Leave `mode` out of this start? Then why: for the log, and for the error report
pub(super) fn skip(mode: &str) -> Option<(&'static str, &'static str)> {
    if mode == "gpu" && gpu().out {
        return Some(("it gave no picture earlier in this run", "no picture earlier in this run")); // English for everybody
    }
    super::encproof::skip(mode).then_some(("its encoder never opened earlier in this run", "ran without a result earlier in this run")) // English for everybody
}

/// takes the encoders without a card out of `order` (places in `all`), the log says so when that changes
#[cfg(windows)]
pub(super) fn leave_absent(order: &mut Vec<usize>, all: &[&str]) {
    static SAID: Mutex<Vec<&str>> = Mutex::new(Vec::new());
    let gone = crate::encgpu::absent(&crate::encgpu::makers_now());
    order.retain(|&i| !gone.contains(&all[i]));
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if *said != gone {
        log_line(&format!("start: ways left out because their graphics card isn't in this PC: {}", if gone.is_empty() { "none".into() } else { gone.join(", ") }));
        *said = gone;
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Times {
    On,
    /// left out by this start, for a reason that has nothing to do with them
    OffOnce,
    /// left out until Echo restarts, unless the stream without them fails in this start too
    Off,
    /// left out, and the stream without them was started since
    Proven,
}

static TIMES: Mutex<Times> = Mutex::new(Times::On);

fn times() -> std::sync::MutexGuard<'static, Times> {
    TIMES.lock().unwrap_or_else(|e| e.into_inner())
}

/// Do the zero-copy way's pictures go to ffmpeg without their own times?
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn bare() -> bool {
    *times() != Times::On
}

/// ffmpeg couldn't write its file: it would have quit with any input
fn no_write(said: &str) -> bool {
    [r"No space left on device", r"Permission denied", r"Input/output error"].iter().any(|w| said.contains(w))
}

impl Times {
    fn refused(said: &str) -> Times {
        if no_write(said) { Times::OffOnce } else { Times::Off }
    }
    fn next_start(self) -> Times {
        match self {
            Times::OffOnce | Times::On => Times::On,
            Times::Off | Times::Proven => Times::Proven,
        }
    }
    fn bare_quit(self) -> Times {
        if self == Times::Proven { self } else { Times::On }
    }
}

/// ffmpeg quit on pictures with their own times (`said` = its reason): this start tries the bare stream now
pub(super) fn times_refused(said: &str) {
    *times() = Times::refused(said);
}

/// A way failed. The zero-copy one can only be the bare stream here
pub(super) fn bare_ended(mode: &str) {
    if mode == "gpu" {
        let mut t = times();
        *t = t.bare_quit();
    }
}

/// a start begins
pub(super) fn begin() {
    gpu().counted = false;
    super::plaincodec::begin();
    let mut t = times();
    *t = t.next_start();
}

enum Waited {
    Picture,
    /// ffmpeg ended by itself
    Quit,
    /// the capture ended with an error
    Failed,
    TimeOver,
}

fn wait(child: &mut Child, failed: &AtomicBool, limit: Duration, picture: &dyn Fn() -> bool) -> Waited {
    let began = Instant::now();
    loop {
        if picture() {
            return Waited::Picture;
        }
        if !matches!(child.try_wait(), Ok(None)) {
            return Waited::Quit;
        }
        if failed.load(Ordering::Relaxed) {
            return Waited::Failed;
        }
        if began.elapsed() >= limit {
            return Waited::TimeOver;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Waits for this try's first picture. True = none came and ffmpeg still waits for it: the caller ends it and goes on with the next way.
/// `failed` = this try's own mark that its capture ended with an error
pub(super) fn in_vain(child: &mut Child, mode: &str, failed: &AtomicBool) -> bool {
    match wait(child, failed, FOR_A_PICTURE, &|| FIRST_PICTURE.lock().is_ok_and(|p| p.is_some())) {
        Waited::Picture | Waited::Quit => false,
        Waited::Failed => true,
        Waited::TimeOver => {
            let mut then = "this mode doesn't work here"; // English for everybody
            let proof = mode == "gpu" && super::writewatch::was_opened() && crate::encwatch::silent();
            if !proof {
                super::plaincodec::too_late();
            }
            if mode == "gpu" {
                let mut g = gpu();
                g.no_picture(proof);
                if !g.out {
                    then = "the next start tries it once more"; // English for everybody
                }
            }
            log_line(&format!("{mode}: no picture after 13 s, {} - {then}", super::writewatch::who_stood_still(mode)));
            true
        }
    }
}

/// Does the start that just went through count as one with a picture? Only Echo's own pipe on Windows (`piped`) marks its first one.
/// gpu-screen-recorder and ffmpeg's own screen grab don't, so there a recorder that runs counts: a PC that came down to that grab after a
/// driver update was never brought back to the graphics card. A Record called off in its first moment never counts without the mark.
pub(super) fn picture(piped: bool) -> bool {
    counts(FIRST_PICTURE.lock().is_ok_and(|p| p.is_some()), cfg!(windows) && piped, super::recstart::called_off())
}

fn counts(marked: bool, marks: bool, called_off: bool) -> bool {
    marked || (!marks && !called_off)
}

/// A start went through with `mode`. Without a `picture` (above) it says nothing. `gpu_first` = the zero-copy way was the first choice, not
/// another card picked in Settings; `lost` = H.264 stands in for a format that recorded earlier in this run (plaincodec.rs)
pub(super) fn worked(mode: &str, picture: bool, gpu_first: bool, lost: bool) {
    if picture {
        super::gpuagain::started(mode, gpu_first, lost);
    }
    if mode == "gpu" && picture {
        *gpu() = Gpu::new();
    }
}

/// The zero-copy way gets another chance, whatever this run saw of it (gpuagain.rs)
pub(super) fn try_gpu() {
    *gpu() = Gpu::new();
}

/// No way worked at all, so this start proved nothing: the next one tries everything again
pub(super) fn forget() {
    super::encproof::forget();
    super::pipeproof::forget();
    *gpu() = Gpu::new();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_slow_start_doesnt_cost_the_graphics_card() {
        // nothing was fed: ffmpeg never opened the pipe, or the encoder's set-up took too long
        let mut g = Gpu::new();
        g.no_picture(false);
        assert!(!g.out, "one slow start");
        g.no_picture(false);
        assert!(!g.out, "the same start with H.264 in place of AV1 or HEVC: still one");
        g.counted = false; // `begin`
        g.no_picture(false);
        assert!(g.out, "two in a row");
        let mut g = Gpu::new();
        g.no_picture(false);
        g.no_picture(true);
        assert!(g.out, "proof counts in the second try as well");
        // a card whose encoder takes frames and gives nothing back
        let mut g = Gpu::new();
        g.no_picture(true);
        assert!(g.out);
    }

    #[test]
    fn a_full_drive_doesnt_cost_the_pictures_their_times() {
        let full = Times::refused("av_interleaved_write_frame(): No space left on device");
        assert_eq!((full, full.next_start()), (Times::OffOnce, Times::On));
        assert!(no_write("Error opening output seg.ts: Permission denied"));
        // an ffmpeg that can't read them, and the bare stream records: out for the whole run
        let off = Times::refused("[ivf @ 0x1] Invalid data found when processing input");
        assert_eq!(off, Times::Off);
        assert_eq!(off.next_start(), Times::Proven);
        assert_eq!(off.next_start().next_start().bare_quit(), Times::Proven, "a later failure has another reason");
        // both fail in one start: the times weren't it
        assert_eq!(off.bare_quit(), Times::On);
        assert_eq!(Times::On.next_start(), Times::On);
    }

    /// (one test: the state is shared)
    #[test]
    fn only_its_own_starts_count_for_the_zero_copy_way() {
        assert!(skip("gpu").is_none());
        begin();
        gpu().no_picture(false);
        worked("cpu-qsv", true, true, false);
        worked("gpu", false, true, false);
        assert_eq!(gpu().slow, 1, "another way that worked, or a start called off, changes nothing");
        worked("gpu", true, true, false);
        // the driver is replaced, and the start comes down to a backup in which ffmpeg grabs the screen itself: no mark of a first picture
        assert!(!super::super::gpuagain::waits());
        worked("cpu-nvenc", counts(false, true, false), true, false);
        assert!(!super::super::gpuagain::waits(), "over the pipe without a picture: says nothing");
        worked("cpu-nvenc", counts(false, false, false), true, false);
        assert!(super::super::gpuagain::waits(), "the graphics card is tried again later");
        worked("gpu", true, true, false);
        begin();
        gpu().no_picture(false);
        assert!(skip("gpu").is_none(), "a good start in between: not two in a row");
        begin();
        gpu().no_picture(false);
        assert_eq!(skip("gpu").unwrap().1, "no picture earlier in this run");
        assert!(skip("cpu-nvenc").is_none());
        gpu().out = true;
        *gpu() = Gpu::new(); // what `forget` does, without the marks of the other files' tests
        assert!(skip("gpu").is_none());
    }

    #[test]
    fn a_start_counts_by_its_first_picture_where_echo_sees_one() {
        assert!(counts(true, true, false) && counts(true, true, true), "over the pipe, with its picture");
        assert!(!counts(false, true, false), "over the pipe, none came");
        assert!(counts(false, false, false), "ffmpeg's own grab, or Linux: it runs");
        assert!(!counts(false, false, true), "a Record called off in its first moment");
    }

    #[cfg(unix)]
    #[test]
    fn a_capture_that_failed_isnt_waited_for() {
        let (no, long) = (|| false, Duration::from_secs(20));
        let (t, mut c) = (Instant::now(), Command::new("sleep").arg("30").spawn().unwrap());
        assert!(matches!(wait(&mut c, &AtomicBool::new(true), long, &no), Waited::Failed));
        assert!(matches!(wait(&mut c, &AtomicBool::new(true), long, &|| true), Waited::Picture), "a picture came before it");
        assert!(matches!(wait(&mut c, &AtomicBool::new(false), Duration::from_millis(150), &no), Waited::TimeOver));
        let _ = c.kill();
        let _ = c.wait();
        assert!(matches!(wait(&mut c, &AtomicBool::new(true), long, &no), Waited::Quit), "ffmpeg's own end says more");
        assert!(t.elapsed() < Duration::from_secs(10));
    }
}
