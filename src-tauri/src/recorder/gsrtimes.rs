//! Linux: which clock the picture and the sound run on. gpu-screen-recorder writes a time on every picture, evenly and from the PC's timer.
//! Until 2.0.64 Echo threw those away, stamped each picture with the time of day as it came out of the pipe and numbered them by count:
//! - The time of day can be set while Echo records (a PC that gets the right time a while after the start). Set forward by one to three
//!   seconds, ffmpeg took every picture for one from the future and waited for the sound to get there, for good. Clips had a picture that
//!   stopped and sound that went on, and nothing noticed: over three seconds the recorder is restarted (audio.rs), under one it's harmless.
//! - A picture that was never made moved all later ones forward by one, and the sound stayed behind until the next start.
//! - The sound began when ffmpeg was started and the picture when gpu-screen-recorder had its first one, and a clip lays both on 0. So all
//!   sound was late by that start. Windows waits for the first picture for the same reason (FIRST_PICTURE).
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]
use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// the server's switch off:gsr_times: the time of day again, and no wait
pub static OFF: AtomicBool = AtomicBool::new(false);

const STAMP: &str = "-use_wallclock_as_timestamps";

/// ffmpeg reads the pictures and the sound in step: a picture that is ahead waits in the pipe until its sound is there, up to 75 ms. The
/// kernel's own 64 KB are 17 ms at 30 Mbit/s, and while the pipe is full gpu-screen-recorder makes no pictures: 2.0.65 lost a quarter of
/// them at 120 fps. This is the most a program gets without root rights, room for 75 ms at 110 Mbit/s and enough up to 130 when tried.
#[cfg(target_os = "linux")]
const ROOM: i32 = 1 << 20;
/// Above this even that is too small, so those recordings keep the old way: there the sound is ahead, and no picture waits
const MOST_KBPS: u32 = 120_000;

/// The recorder ffmpeg's options for the pipe the pictures come through
pub(super) fn input(container: &str, pipe: &str, fps: u32, kbps: u32) -> Vec<String> {
    if kbps > MOST_KBPS {
        crate::recorder::log_line(&format!("gsr: {} Mbit/s is too much for the pictures' own times, the time of day is used", kbps / 1000));
    }
    args(container, pipe, fps, OFF.load(Ordering::Relaxed) || kbps > MOST_KBPS)
}

fn args(container: &str, pipe: &str, fps: u32, by_day: bool) -> Vec<String> {
    let mut a: Vec<String> = ["-thread_queue_size", "1024"].map(String::from).into();
    if by_day {
        a.extend([STAMP, "1"].map(String::from));
    }
    a.extend(["-probesize", "2000000", "-analyzeduration", "1000000", "-f", container, "-i", pipe, "-map", "1:v", "-c:v", "copy"].map(String::from));
    if by_day {
        // the moment a picture comes out of the pipe jitters (a big one arrives late), so only the first one's counts
        a.extend(["-bsf:v".into(), format!("setts=ts=STARTPTS+N/({}*TB)", fps.max(1))]);
    }
    a
}

/// do these options leave the pictures their own times? The sound then starts with them, without the time of day
pub(super) fn own(video: &[String]) -> bool {
    cfg!(target_os = "linux") && !video.iter().any(|a| a == STAMP)
}

/// How far the time of day may move against the PC's timer before the recorder starts anew. A sleep is always more. ffmpeg's own X11 grab
/// puts the time of day on its pictures, so there a small step does the harm described above
pub(super) fn step(grab: bool) -> f64 {
    if grab { 0.5 } else { 3.0 }
}

/// Waits for the first bytes in the picture's pipe. gpu-screen-recorder only opens it once somebody reads, and some ffmpegs only open it
/// when they have sound: so Echo opens it too and never reads. The file stays open until ffmpeg reads for sure, a pipe nobody reads would
/// end gpu-screen-recorder. Other ffmpegs read at once and can empty the pipe before Echo looks: with Matroska the next bytes come up to
/// 1.5 s later, and the sound would be early by that. So the kernel's notes about writes (inotify) are asked too, those stay.
pub(super) struct First {
    pipe: Option<File>,
    notes: Option<File>,
}

impl First {
    /// as early as possible: what was written before isn't in the notes
    pub(super) fn open(pipe: &Path) -> First {
        let notes = notes(pipe); // before the open below, which may be what the writer waits for
        First { pipe: open(pipe), notes }
    }

    /// The moment of the first bytes, and the pipe to hold. None = the recorder was stopped. Never goes on without a picture: the sound would
    /// be late by the rest of the wait in every clip. The recorder's health check counts from here and starts it anew after 15 s, as it
    /// does when ffmpeg takes no sound. `asking` = the desktop's question which screen to record stands open
    pub(super) fn wait(self, stop: &AtomicBool, asking: &dyn Fn() -> bool) -> Option<(Instant, Option<File>)> {
        if self.pipe.is_none() {
            return Some((Instant::now(), None));
        }
        super::AUDIO_WROTE_AT.store(super::now_ms(), Ordering::Relaxed);
        loop {
            if stop.load(Ordering::Relaxed) {
                return None;
            }
            if self.written() {
                return Some((Instant::now(), self.pipe));
            }
            if asking() {
                super::AUDIO_WROTE_AT.store(super::now_ms(), Ordering::Relaxed);
            }
        }
    }

    /// Looks for 50 ms at most and answers the moment something comes
    #[cfg(target_os = "linux")]
    fn written(&self) -> bool {
        use std::os::fd::AsRawFd;
        #[repr(C)]
        struct PollFd { fd: i32, events: i16, revents: i16 }
        extern "C" {
            fn poll(fds: *mut PollFd, n: std::ffi::c_ulong, ms: i32) -> i32;
        }
        const POLLIN: i16 = 1;
        // -1 = poll leaves that one out
        let mut p = [&self.pipe, &self.notes].map(|f| PollFd { fd: f.as_ref().map_or(-1, |f| f.as_raw_fd()), events: POLLIN, revents: 0 });
        // SAFETY: two entries with poll's own layout, alive for the call; `self` keeps both descriptors open.
        unsafe { poll(p.as_mut_ptr(), 2, 50) };
        if p.iter().any(|p| p.revents & POLLIN != 0) {
            return true;
        }
        if p.iter().any(|p| p.revents != 0) {
            std::thread::sleep(Duration::from_millis(50)); // the other end is gone: poll answers at once then
        }
        false
    }

    #[cfg(not(target_os = "linux"))]
    fn written(&self) -> bool { true }
}

#[cfg(target_os = "linux")]
fn open(pipe: &Path) -> Option<File> {
    use std::os::unix::fs::OpenOptionsExt;
    const O_NONBLOCK: i32 = 0o4000; // else the open waits for the other end
    let f = std::fs::OpenOptions::new().read(true).custom_flags(O_NONBLOCK).open(pipe).ok()?;
    match widen(&f) {
        Ok(size) if size < ROOM => crate::recorder::log_line(&format!("gsr: the pictures' pipe holds only {} KB", size / 1024)),
        Ok(_) => {}
        Err(e) => crate::recorder::log_line(&format!("gsr: the pictures' pipe stays small ({e}) - pictures can get lost")),
    }
    Some(f)
}

/// Gives the pipe room for the pictures that wait for their sound. The memory is only taken while something waits.
/// The size belongs to the pipe, not to who opened it, so it stays when Echo closes its end.
#[cfg(target_os = "linux")]
fn widen(f: &File) -> std::io::Result<i32> {
    use std::os::fd::AsRawFd;
    extern "C" {
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    }
    const F_SETPIPE_SZ: i32 = 1031;
    // half and a quarter: a PC can allow less
    for size in [ROOM, ROOM / 2, ROOM / 4] {
        // SAFETY: a plain call with a number; `f` is open for it.
        if unsafe { fcntl(f.as_raw_fd(), F_SETPIPE_SZ, size) } >= size {
            return Ok(size);
        }
    }
    Err(std::io::Error::last_os_error())
}

/// The kernel's notes about writes to this file; None = it has none to give (a PC can run out of them), then only the pipe is looked at
#[cfg(target_os = "linux")]
fn notes(pipe: &Path) -> Option<File> {
    use std::os::{fd::{AsRawFd, FromRawFd}, unix::ffi::OsStrExt};
    extern "C" {
        fn inotify_init1(flags: i32) -> i32;
        fn inotify_add_watch(fd: i32, path: *const std::ffi::c_char, mask: u32) -> i32;
    }
    const NONBLOCK_CLOEXEC: i32 = 0o2004000;
    const IN_MODIFY: u32 = 2;
    let path = std::ffi::CString::new(pipe.as_os_str().as_bytes()).ok()?;
    // SAFETY: a plain call; the new descriptor belongs to nobody else, so the File may own and close it.
    let f = unsafe {
        let fd = inotify_init1(NONBLOCK_CLOEXEC);
        if fd < 0 { return None }
        File::from_raw_fd(fd)
    };
    // SAFETY: `f` is open, `path` ends in a zero byte and lives over the call.
    (unsafe { inotify_add_watch(f.as_raw_fd(), path.as_ptr(), IN_MODIFY) } >= 0).then_some(f)
}

#[cfg(not(target_os = "linux"))]
fn open(_: &Path) -> Option<File> { None }
#[cfg(not(target_os = "linux"))]
fn notes(_: &Path) -> Option<File> { None }

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn the_pictures_keep_their_own_times() {
        let new = args("mpegts", "/run/p", 60, false);
        assert!(!new.iter().any(|a| a.contains("wallclock") || a.contains("setts")), "{new:?}");
        assert_eq!(own(&new), cfg!(target_os = "linux"));
        // the switch brings all of the old way back
        let old = args("mpegts", "/run/p", 60, true);
        assert!(old.contains(&STAMP.to_string()) && old.last().unwrap().contains("N/(60*TB)") && !own(&old));
        assert!(step(true) < 1.0 && step(false) == 3.0);
    }

    #[cfg(target_os = "linux")]
    fn fifo(name: &str) -> std::path::PathBuf {
        let pipe = std::env::temp_dir().join(format!("echo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_file(&pipe);
        assert!(Command::new("mkfifo").arg(&pipe).status().unwrap().success());
        pipe
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_sound_waits_for_the_first_picture() {
        let pipe = fifo("first");
        let (stop, no) = (AtomicBool::new(false), || false);
        // never before the picture, in no try. How soon after it: the best of three, a PC that builds next to this wakes a thread late
        let soon = (0..3).map(|_| {
            let p = pipe.clone();
            // opens like gpu-screen-recorder (waits for a reader) and writes 300 ms later
            let w = std::thread::spawn(move || {
                use std::io::Write;
                let mut f = std::fs::OpenOptions::new().write(true).open(p).unwrap();
                std::thread::sleep(Duration::from_millis(300));
                let before = Instant::now();
                f.write_all(b"picture").unwrap();
                before
            });
            let (at, hold) = First::open(&pipe).wait(&stop, &no).unwrap();
            let before = w.join().unwrap();
            assert!(hold.is_some() && at >= before, "the sound was {:?} too early", before - at);
            at - before
        }).min().unwrap();
        assert!(soon < Duration::from_millis(100), "{soon:?}");
        // nothing comes: it never goes on by itself, only the stop ends it
        let t = Instant::now();
        std::thread::scope(|s| {
            s.spawn(|| { std::thread::sleep(Duration::from_millis(400)); stop.store(true, Ordering::Relaxed) });
            assert!(First::open(&pipe).wait(&stop, &no).is_none());
        });
        assert!(t.elapsed() >= Duration::from_millis(400));
        let _ = std::fs::remove_file(&pipe);
        assert!(First::open(&pipe).wait(&stop, &no).unwrap().1.is_none(), "no pipe: at once");
    }

    /// Pictures that wait for their sound have room, also after Echo closed its end
    #[cfg(target_os = "linux")]
    #[test]
    fn the_pipe_holds_the_pictures_that_wait_for_their_sound() {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let pipe = fifo("room");
        let first = First::open(&pipe);
        let reader = std::fs::OpenOptions::new().read(true).custom_flags(0o4000).open(&pipe); // ffmpeg, which asks for no size
        let mut w = std::fs::OpenOptions::new().write(true).custom_flags(0o4000).open(&pipe).unwrap(); // full = an error, no wait
        drop(first);
        let mut held = 0;
        while let Ok(n) = w.write(&[0u8; 4096]) { held += n; }
        let _ = std::fs::remove_file(&pipe);
        assert!(reader.is_ok() && held >= 200_000, "{held} bytes");
    }

    #[test]
    fn a_bitrate_the_pipe_has_no_room_for_keeps_the_old_way() {
        let own = |kbps| !input("mpegts", "/run/p", 60, kbps).contains(&STAMP.to_string());
        assert!(own(30_000) && own(MOST_KBPS) && !own(MOST_KBPS + 1) && !own(500_000));
    }

    /// ffmpeg read the first bytes before Echo looked
    #[cfg(target_os = "linux")]
    #[test]
    fn a_pipe_that_was_emptied_still_counts() {
        use std::io::{Read, Write};
        let pipe = fifo("emptied");
        let first = First::open(&pipe);
        let mut w = std::fs::OpenOptions::new().write(true).open(&pipe).unwrap(); // first, a reader's open waits for it
        let mut reader = File::open(&pipe).unwrap();
        w.write_all(b"header").unwrap();
        reader.read_exact(&mut [0u8; 6]).unwrap();
        let stop = AtomicBool::new(false);
        let got = std::thread::scope(|s| {
            s.spawn(|| { std::thread::sleep(Duration::from_millis(500)); stop.store(true, Ordering::Relaxed) });
            first.wait(&stop, &|| false)
        });
        assert!(got.is_some(), "the write was missed");
        let _ = std::fs::remove_file(&pipe);
    }

    /// Real ffmpeg, a stream that lost three seconds of pictures, and one whose times run over their 33 bits (26 hours of recording):
    /// picture and sound of every piece end together
    #[test]
    fn lost_pictures_and_a_day_of_recording_leave_no_piece_with_sound_alone() {
        let dir = std::env::temp_dir().join(format!("echo-times-{}", std::process::id()));
        for (name, how) in [("lost", ["-vf", "select='not(between(t,5,8))'"]), ("day", ["-output_ts_offset", "95440"])] {
            let d = dir.join(name);
            std::fs::create_dir_all(&d).unwrap();
            let src = d.join("src.ts");
            let made = Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=s=160x90:r=60:d=14"]).args(how)
                .args(["-fps_mode", "vfr", "-c:v", "libx264", "-preset", "ultrafast", "-g", "120", "-bf", "0", "-f", "mpegts"]).arg(&src).stderr(Stdio::null()).status();
            if !made.is_ok_and(|s| s.success()) {
                eprintln!("no ffmpeg with libx264 here - skipped");
                let _ = std::fs::remove_dir_all(&dir);
                return;
            }
            let ok = Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo:d=14"])
                .args(args("mpegts", "pipe:0", 60, false)).args(["-map", "0:a", "-c:a", "s302m", "-strict", "-2", "-f", "segment", "-segment_time", "2", "-reset_timestamps", "1", "-segment_format", "mpegts"])
                .arg(d.join("p-%02d.ts")).stdin(std::fs::File::open(&src).unwrap()).status().unwrap().success();
            assert!(ok, "{name}");
            let mut pieces: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("p-"))).collect();
            pieces.sort();
            assert!(pieces.len() >= 6, "{name}: {}", pieces.len());
            for p in pieces {
                let o = Command::new("ffprobe").args(["-v", "error", "-show_entries", "stream=duration", "-of", "csv=p=0"]).arg(&p).output().unwrap();
                let l: Vec<f64> = String::from_utf8_lossy(&o.stdout).lines().filter_map(|x| x.trim().trim_end_matches(',').parse().ok()).collect();
                assert!(l.len() >= 2 && (l[0] - l[1]).abs() < 0.2, "{name} {p:?}: {l:?}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
