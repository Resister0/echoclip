//! Why the recorder didn't start, as the person reads it. Linux: when it was neither the graphics driver nor gpu-screen-recorder: ffmpeg
//! refused something, a folder can't be written, or a drive is full. The last line of `start()` said "update your graphics drivers" for
//! all of it (23 Dec 2026).

use super::*;

static WHY: Mutex<Option<String>> = Mutex::new(None);

/// the ways this start tried and why each one didn't work, for the error report
static TRIES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Another way failed (`fails` = all of them so far, empty = a start begins). ENC_FAILS is the short text for the performance numbers.
pub(super) fn tried(fails: &[String]) {
    if let Ok(mut f) = ENC_FAILS.lock() { *f = fails.join(" | ").chars().take(900).collect(); }
    *TRIES.lock().unwrap_or_else(|e| e.into_inner()) = fails.to_vec();
}

impl Recorder {
    /// The last start's ways in their order, each with the one reason that says most ("cpu-nvenc: no picture after 13 s, ...")
    pub fn start_tries() -> Vec<String> {
        TRIES.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|t| crate::failtext::one_reason(t)).collect()
    }
}

pub(super) fn clear() {
    *WHY.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// ffmpeg ended by itself while gpu-screen-recorder still ran (gpu-screen-recorder ends after it, its pipe is gone)
pub(super) fn ffmpeg_quit(child: &mut Child, log_pos: u64) {
    if cfg!(windows) || crate::gsrwatch::end().is_some() || !matches!(child.try_wait(), Ok(Some(_))) {
        return;
    }
    std::thread::sleep(Duration::from_millis(200)); // its last lines
    let why = enc_fail_reason(log_pos);
    if input_ended(child.try_wait().ok().flatten().is_some_and(|s| s.success()), &why) {
        // nothing came any more: gpu-screen-recorder went first, and what it said is known in a moment
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(400) {
            if crate::gsrwatch::end().is_some() { return; }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    note(format!("ffmpeg stopped ({why})"));
}
/// ffmpeg quit because its picture ended, not because of something it refused
fn input_ended(fine: bool, why: &str) -> bool {
    fine || ["End of file", "Invalid data found"].iter().any(|w| why.contains(w)) // English for everybody
}

/// the X11 screen grab (ffmpeg itself) couldn't be started
#[cfg(target_os = "linux")]
pub(super) fn no_grab(e: &std::io::Error) {
    note(format!("ffmpeg couldn't be started for the screen grab ({e})"));
}
#[cfg(target_os = "linux")]
/// it started and ended: which program that was, and what can help
pub(super) fn grab_ended(why: &str) -> String {
    if let Some(full) = no_room(why) { return full; }
    let more = if crate::linuxutil::gsr_missing() && crate::linuxutil::store_has_gsr(&crate::linuxutil::os_release()) { format!(". Installing gpu-screen-recorder can help: {}", crate::linuxutil::install_cmd("gpu-screen-recorder")) } else { String::new() };
    format!("Recorder failed to start: ffmpeg's screen grab stopped ({why}){more}")
}

/// gpu-screen-recorder started and ended by itself
pub(super) fn gsr_ended(why: &str) -> String {
    #[cfg(target_os = "linux")]
    if let Some(v) = crate::linuxutil::flatpak_without_driver().filter(|_| why.contains(crate::gsrwatch::NO_GL)) {
        return format!("Recorder failed to start: Echo's Flatpak has no matching part for your NVIDIA driver ({v}) - run \"flatpak update\" in a terminal and restart Echo. If it stays, use Echo's AppImage (echoclip.link/linux)");
    }
    // the picture is drawn by the processor: after a driver update without a restart, or with no driver at all (an RTX 5080, 31 Dec 2026)
    #[cfg(target_os = "linux")]
    if why.contains("llvmpipe") && !crate::linuxutil::in_flatpak() {
        return format!("Recorder failed to start: your graphics driver isn't running - restart the PC. If that doesn't help, install the driver again ({why})");
    }
    no_room(why).unwrap_or_else(|| format!("Recorder failed to start: gpu-screen-recorder stopped ({why})"))
}

/// a place with less than this is full: the files that didn't fit are a few KB, a piece of the buffer is some MB
const FULL: u64 = 32 << 20;

/// A program couldn't write because something is full: which place it is. /run/user is memory and small, and nobody thinks of it (a
/// Debian PC whose gpu-screen-recorder was a Flatpak, 23 Dec 2026). The system's own words stay in the text: they keep it out of the
/// error reports, since a full drive isn't Echo's fault.
fn no_room(why: &str) -> Option<String> {
    if !why.contains(r"No space left on device") {
        return None;
    }
    let mut places: Vec<PathBuf> = ["XDG_RUNTIME_DIR", "HOME"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect();
    places.extend([std::env::temp_dir(), crate::diskcheck::buffer_dir()]);
    let free: Vec<(String, u64)> = places.iter().filter_map(|p| Some((p.display().to_string(), free_space(p)?))).collect();
    Some(match fullest(&free) {
        Some(place) => format!("Recorder failed to start: {place} is full. Free up space, then restart Echo ({why})"),
        None => format!("Recorder failed to start: a drive or the temporary memory is full. Free up space, then restart Echo ({why})"),
    })
}

/// the place with the least room, when it's full; None = they all have room by now
fn fullest(places: &[(String, u64)]) -> Option<&str> {
    places.iter().filter(|p| p.1 < FULL).min_by_key(|p| p.1).map(|p| p.0.as_str())
}

/// Every way was tried and none recorded: a monitor that isn't there or a locked screen is no encoder problem, and Echo looks for both
/// by itself (noscreen.rs)
pub(super) fn nothing_worked() -> String {
    #[cfg(windows)] // not one monitor on the desktop right now
    if crate::gpucap::no_monitor() {
        return "Recorder failed to start: no monitor found - Echo starts recording by itself once one is on".into();
    }
    if crate::lockstart::seen() {
        return crate::lockstart::TEXT.into();
    }
    if let Some(chip) = crate::otherchip::why() {
        return chip.into();
    }
    "Recorder failed to start: no video encoder worked on this PC - update your graphics drivers (NVIDIA / AMD / Intel) and restart the PC".into()
}

/// the pipe to ffmpeg couldn't be made
#[cfg(target_os = "linux")]
pub(super) fn no_pipe() {
    note(format!("Echo can't write to the temp folder ({})", std::env::temp_dir().display()));
}

fn note(why: String) {
    *WHY.lock().unwrap_or_else(|e| e.into_inner()) = Some(why);
}

/// for the end of `start()`: the whole sentence
pub(super) fn take() -> Option<String> {
    WHY.lock().unwrap_or_else(|e| e.into_inner()).take().map(|w| no_room(&w).unwrap_or_else(|| format!("Recorder failed to start: {w}")))
}

/// The buffer folder can't be made: the system's bare "Permission denied (os error 13)" named no folder
pub(super) fn no_buffer(e: std::io::Error) -> String {
    let own = cfg!(target_os = "linux") && !std::path::Path::new("/.flatpak-info").exists() && e.kind() == std::io::ErrorKind::PermissionDenied;
    let hint = if own { " - check that you own the .cache folder in your home folder" } else { "" };
    format!("Echo can't write its replay buffer ({e}){hint}")
}

#[cfg(test)]
mod room_tests {
    use super::*;

    #[test]
    fn the_tries_are_the_last_starts() {
        tried(&["gpu: skipped, no picture earlier in this run".into(), "cpu-x264: ffmpeg quit with exit code 1 / cpu-x264: no picture after 13 s, the capture stood still".into()]);
        assert_eq!(Recorder::start_tries(), ["gpu: skipped, no picture earlier in this run", "cpu-x264: no picture after 13 s, the capture stood still"]);
        tried(&[]);
        assert!(Recorder::start_tries().is_empty() && ENC_FAILS.lock().unwrap().is_empty());
    }

    #[test]
    fn a_full_drive_is_named() {
        let p = |n: &str, free: u64| (n.to_string(), free);
        assert_eq!(fullest(&[p("/run/user/1000", 0), p("/tmp", 8 << 30), p("/home/a", 20 << 20)]), Some("/run/user/1000"));
        assert_eq!(fullest(&[p("/run/user/1000", 1 << 30), p("/home/a", 40 << 20)]), None, "room again: no guess");
        assert_eq!(fullest(&[]), None);
        let why = "exit status: 1: Failed to write file: write() failed: No space left on device";
        let t = gsr_ended(why);
        assert!(t.contains("is full. Free up space") && t.contains(why), "{t}");
        #[cfg(target_os = "linux")]
        assert!(gsr_ended("exit status: 1: failed to load opengl (your opengl environment is not properly setup. It's using llvmpipe").contains("driver isn't running"));
        assert_eq!(gsr_ended("signal: 6 (SIGABRT)"), "Recorder failed to start: gpu-screen-recorder stopped (signal: 6 (SIGABRT))");
    }
}

#[cfg(unix)]
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reason_is_ffmpegs_and_only_when_it_quit() {
        clear();
        let mut runs = Command::new("sleep").arg("5").spawn().unwrap();
        ffmpeg_quit(&mut runs, 0);
        assert_eq!(take(), None);
        let _ = runs.kill();
        let _ = runs.wait();
        ffmpeg_quit(&mut runs, u64::MAX);
        assert!(take().unwrap().starts_with("Recorder failed to start: ffmpeg stopped ("));
        assert_eq!(take(), None, "said once");
        assert!(input_ended(true, "") && input_ended(false, "pipe:3: End of file") && !input_ended(false, "Permission denied"));
        #[cfg(target_os = "linux")]
        assert!(grab_ended("exit status: 1").contains("ffmpeg's screen grab stopped (exit status: 1)"));
        assert!(no_buffer(std::io::Error::from_raw_os_error(30)).contains("replay buffer") && !no_buffer(std::io::Error::from_raw_os_error(30)).contains(".cache"));
    }

    /// The real thing, on a PC without gpu-screen-recorder (GitHub's Ubuntu 24.04, under Xvfb): an `ffmpeg` in front of the real one plays
    /// the graphics chip and refuses or hangs as soon as it's asked for. ECHO_TEST_BUF = the scratch home, so it never runs by itself
    #[test]
    #[ignore = "needs an X11 screen of its own, and no gpu-screen-recorder"]
    fn a_chip_that_refuses_still_gets_recorded() {
        let home = PathBuf::from(std::env::var_os("ECHO_TEST_BUF").expect("ECHO_TEST_BUF"));
        assert!(crate::diskcheck::buffer_dir().starts_with(&home) && std::env::temp_dir().starts_with(&home), "not in the scratch home");
        let r = Recorder::new(Settings { clips_dir: home.join("clips").to_string_lossy().into_owned(), mic: false, ..Settings::default() });
        let t = Instant::now();
        let said = r.start();
        eprintln!("start: {said:?} after {:.1} s, mode {}", t.elapsed().as_secs_f32(), r.mode.lock().unwrap());
        std::thread::sleep(Duration::from_secs(8));
        let (age, sick) = (r.buffer_age(), r.health());
        r.stop();
        assert_eq!(said, Ok(()));
        assert!(age.is_some_and(|a| a < 5.0), "no piece in the buffer");
        assert_eq!(sick, None);
    }
}
