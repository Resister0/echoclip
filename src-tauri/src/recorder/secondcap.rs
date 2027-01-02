//! Records the second monitor into 2-second pieces, in a program of its own: gpu-screen-recorder on Linux, Echo's own capture in a second
//! Echo without a window on Windows (`helper`). The recorder's code keeps its state in statics, so two of them in one program would mix.
//! second.rs says when it runs.
//!
//! Modest on purpose: 30 pictures a second, 1080 lines at most, H.264, 8 Mbps at most, behind everything else. There is no slower way when
//! the graphics card says no. What the programs say goes back to second.rs and gets into the log from there: the recorder looks for its own
//! ffmpeg's errors in that file, and restarts for them.

use super::*;
use std::collections::VecDeque;
use std::process::ChildStdin;

type Res<T> = Result<T, String>;

const FPS: u32 = 30;
/// the shorter side of the picture is never more than this
const LINES: u32 = 1080;
const MBPS: u32 = 8;

/// A monitor as both systems list it
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Screen {
    pub name: String,
    pub w: u32,
    pub h: u32,
    pub main: bool,
}

/// How much later than the recorder's one of these pieces is finished, for the same moment (seconds). Mostly less than nothing: the recorder's
/// (at `fps`) come `wait` after their moment, because its pictures wait for their sound (`second.rs` `wait_of`), and here is no sound.
/// gpu-screen-recorder gives a picture out with the next one, and ffmpeg knows where it ends when another one comes: two pictures, measured
/// with a clock on the first one at 30, 60 and 120. The recorder's `wait` counts from its first one's arrival, so one of its own is on top.
/// Windows' pipe says how long each picture is, and what its encoder needs isn't measured
pub(super) fn late(fps: u32, wait: f64) -> f64 {
    let own = if cfg!(target_os = "linux") { 2.0 / FPS as f64 - 1.0 / fps.max(1) as f64 } else { 0.0 };
    own - wait
}

/// The monitors now. Can take long on Linux (linuxmon.rs)
pub(super) fn screens() -> Vec<Screen> {
    #[cfg(windows)]
    return crate::gpucap::list_monitors().into_iter().map(|m| Screen { name: m.name, w: m.width, h: m.height, main: m.primary }).collect();
    #[cfg(not(windows))]
    crate::linuxmon::list().into_iter().map(|m| Screen { name: m.name, w: m.w, h: m.h, main: m.main }).collect()
}

/// The picked second monitor, when it's connected and isn't the one Echo records already. `first` = the setting of that one ("" = the main one)
pub(super) fn pick<'a>(second: &str, first: &str, all: &'a [Screen]) -> Option<&'a Screen> {
    let recorded = all.iter().find(|s| s.name == first).or_else(|| all.iter().find(|s| s.main)).or(all.first())?;
    all.iter().find(|s| s.name == second && s.name != recorded.name)
}

/// The monitor `second` can't be recorded any more: unplugged, or it became the one Echo records. Asked while it runs, so it has to be quick:
/// on Linux the kernel's own list (gpu-screen-recorder's can take half a minute). A name that list doesn't have says nothing
#[cfg_attr(not(windows), allow(unused_variables))]
pub(super) fn gone(second: &str, first: &str) -> bool {
    #[cfg(windows)]
    {
        let all = screens();
        !all.is_empty() && pick(second, first, &all).is_none()
    }
    #[cfg(not(windows))]
    unplugged(Path::new("/sys/class/drm"), second)
}

/// `list` has a folder for each plug: "card1-DP-3", with "connected" or "disconnected" in its file `status`
#[cfg_attr(windows, allow(dead_code))]
fn unplugged(list: &Path, name: &str) -> bool {
    let plugs: Vec<String> = fs::read_dir(list).into_iter().flatten().flatten()
        .filter(|e| e.file_name().to_string_lossy().split_once('-').is_some_and(|(_, n)| n == name))
        .filter_map(|e| fs::read_to_string(e.path().join("status")).ok()).collect();
    !plugs.is_empty() && plugs.iter().all(|s| s.trim() == "disconnected")
}

/// Can a second monitor be recorded here at all? Not where the desktop asks which screen to share, nor through ffmpeg's X11 grab
pub(super) fn possible() -> bool {
    #[cfg(target_os = "linux")]
    return !crate::linuxutil::portal_capture() && !crate::linuxutil::x11_grab();
    #[cfg(not(target_os = "linux"))]
    cfg!(windows)
}

pub(super) fn mbps(cfg: &Settings) -> u32 {
    cfg.bitrate_mbps.clamp(2, MBPS)
}

/// How high the picture becomes (0 = as it is): a vertical monitor's shorter side is its width
#[cfg_attr(not(windows), allow(dead_code))]
fn height(s: &Screen) -> u32 {
    if s.w.min(s.h) <= LINES { 0 } else if s.w >= s.h { LINES } else { (s.h as u64 * LINES as u64 / s.w as u64) as u32 & !1 }
}

/// gpu-screen-recorder's arguments. It shrinks the picture into a box and keeps its shape, so the box is as long as an encoder allows
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn gsr_args(s: &Screen, mbps: u32, cursor: bool) -> Vec<String> {
    let (fps, key, kbps) = (FPS.to_string(), SEG.to_string(), (mbps * 1000).to_string());
    let mut a: Vec<String> = ["-w", &s.name, "-f", &fps, "-k", "h264", "-c", "mpegts", "-keyint", &key, "-cursor", if cursor { "yes" } else { "no" },
        "-fm", "cfr", "-v", "no", "-bm", "cbr", "-q", &kbps].map(String::from).to_vec();
    if s.w.min(s.h) > LINES {
        a.extend(["-s".into(), if s.w >= s.h { format!("4096x{LINES}") } else { format!("{LINES}x4096") }]);
    }
    a.extend(["-o".into(), "/dev/stdout".into()]);
    a
}

/// The last lines a program said, for the log
type Said = Arc<Mutex<VecDeque<String>>>;

pub(super) struct Shot {
    /// the program that records
    cap: Child,
    /// the one that cuts it into pieces
    ff: Child,
    /// Windows: the helper ends when this is closed
    line: Option<ChildStdin>,
    said: Said,
    pub began: Instant,
}

impl Shot {
    pub fn runs(&mut self) -> bool {
        matches!(self.cap.try_wait(), Ok(None)) && matches!(self.ff.try_wait(), Ok(None))
    }

    /// what it said since the last look
    pub fn said(&self) -> Vec<String> {
        self.said.lock().unwrap_or_else(|e| e.into_inner()).drain(..).collect()
    }

    /// Ends it, in three seconds at most. The capture first: then ffmpeg reads the end and closes its last piece
    pub fn end(&mut self) {
        drop(self.line.take());
        PERF_PIDS[2..].iter().for_each(|p| p.store(0, Ordering::Relaxed));
        #[cfg(target_os = "linux")]
        if matches!(self.cap.try_wait(), Ok(None)) {
            let _ = sys_cmd("kill").args(["-INT", &self.cap.id().to_string()]).status();
        }
        let began = Instant::now();
        for (c, most) in [(&mut self.cap, 2000), (&mut self.ff, 3000)] {
            while matches!(c.try_wait(), Ok(None)) && began.elapsed() < Duration::from_millis(most) {
                std::thread::sleep(Duration::from_millis(50));
            }
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Drop for Shot {
    fn drop(&mut self) {
        self.end();
    }
}

/// Reads all a program says, so that it never waits for somebody to read it, and keeps the newest lines
fn listen(from: impl std::io::Read + Send + 'static, said: &Said) {
    let said = said.clone();
    let _ = std::thread::Builder::new().spawn(move || {
        for l in std::io::BufRead::split(std::io::BufReader::new(from), b'\n').map_while(Result::ok) {
            let l = String::from_utf8_lossy(&l).trim().chars().take(300).collect::<String>();
            if !l.is_empty() {
                let mut s = said.lock().unwrap_or_else(|e| e.into_inner());
                if s.len() >= 40 {
                    s.pop_front();
                }
                s.push_back(l);
            }
        }
    });
}

/// ffmpeg that cuts what `input` says into the pieces of the buffer `dir`
fn cutter(input: &[String], dir: &Path, secs: u32) -> Command {
    let mut c = ffmpeg();
    c.args(["-hide_banner", "-loglevel", "error", "-y"]).args(input)
        .args(["-map", "0:v", "-c:v", "copy", "-f", "segment", "-segment_time", &SEG.to_string(), "-segment_wrap", &membuf::wrap_for(secs).to_string(),
            "-reset_timestamps", "1", "-segment_format", "mpegts"]).arg(membuf::target(dir))
        .stdout(Stdio::null()).stderr(Stdio::piped());
    c
}

/// Starts it. `dir` = the open buffer
#[cfg(target_os = "linux")]
pub(super) fn start(s: &Screen, cfg: &Settings, dir: &Path) -> Res<Shot> {
    let said = Said::default();
    let mut c = sys_cmd("nice");
    c.args(["-n", "10", "gpu-screen-recorder"]).args(gsr_args(s, mbps(cfg), cfg.capture_cursor)).env("LANGUAGE", "en")
        .stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut cap = crate::childtie::spawn(c).map_err(err)?;
    let out = cap.stdout.take();
    if let Some(e) = cap.stderr.take() {
        listen(e, &said);
    }
    // without the limits ffmpeg looks at the stream for five seconds, and the first two pieces are finished late
    let input = ["-thread_queue_size", "1024", "-probesize", "2000000", "-analyzeduration", "1000000", "-f", "mpegts", "-i", "pipe:0"].map(String::from);
    let mut c = cutter(&input, dir, cfg.buffer_seconds());
    c.stdin(out.map_or_else(Stdio::null, Stdio::from));
    finish_start(cap, None, c, said)
}

#[cfg(windows)]
pub(super) fn start(s: &Screen, cfg: &Settings, dir: &Path) -> Res<Shot> {
    use std::os::windows::process::CommandExt;
    static N: AtomicU32 = AtomicU32::new(0);
    let said = Said::default();
    let pipe = format!(r"\\.\pipe\echo_second_{}_{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
    let mut c = Command::new(std::env::current_exe().map_err(err)?);
    // CREATE_NO_WINDOW, BELOW_NORMAL_PRIORITY_CLASS
    c.args([HELPER, &pipe, &s.name, &mbps(cfg).to_string(), &height(s).to_string(), if cfg.capture_cursor { "1" } else { "0" }])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(0x0800_0000 | 0x0000_4000);
    let mut cap = crate::childtie::spawn(c).map_err(err)?;
    let line = cap.stdin.take();
    // it says READY as soon as the pipe is there for ffmpeg
    let (tx, rx) = std::sync::mpsc::channel();
    if let Some(o) = cap.stdout.take() {
        let said = said.clone();
        let _ = std::thread::Builder::new().spawn(move || {
            let mut r = std::io::BufReader::new(o);
            let mut first = String::new();
            let _ = std::io::BufRead::read_line(&mut r, &mut first);
            let _ = tx.send(first.trim() == READY);
            listen(r, &said);
        });
    }
    if !rx.recv_timeout(Duration::from_secs(10)).unwrap_or(false) {
        let _ = cap.kill();
        let _ = cap.wait();
        return Err("the second Echo didn't start".into()); // English for everybody
    }
    let input: Vec<String> = crate::framepipe::input_args("h264", &pipe).into_iter().take_while(|a| a != "-map").collect();
    finish_start(cap, line, cutter(&input, dir, cfg.buffer_seconds()), said)
}

#[cfg(not(any(windows, target_os = "linux")))]
pub(super) fn start(_: &Screen, _: &Settings, _: &Path) -> Res<Shot> {
    Err("not on this system".into()) // English for everybody
}

#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
fn finish_start(mut cap: Child, line: Option<ChildStdin>, cutter: Command, said: Said) -> Res<Shot> {
    match crate::childtie::spawn(cutter) {
        Ok(mut ff) => {
            if let Some(e) = ff.stderr.take() {
                listen(e, &said);
            }
            // part of recording for the performance numbers, and no work an update has to wait for
            PERF_PIDS[2].store(cap.id(), Ordering::Relaxed);
            PERF_PIDS[3].store(ff.id(), Ordering::Relaxed);
            Ok(Shot { cap, ff, line, said, began: Instant::now() })
        }
        Err(e) => {
            let _ = cap.kill();
            let _ = cap.wait();
            Err(ffstart::cant_start(e))
        }
    }
}

// ---- the second Echo on Windows ----

#[cfg_attr(not(windows), allow(dead_code))]
const HELPER: &str = "--second-monitor";
#[cfg_attr(not(windows), allow(dead_code))]
const READY: &str = "ready";

/// Was this Echo started to record the second monitor? Then it does that until the first one lets go of its line, and true comes back.
/// Asked before anything else at the start: no window, no settings, nothing of the first Echo is touched
pub fn helper() -> bool {
    #[cfg(windows)]
    {
        let a: Vec<String> = std::env::args().skip(1).collect();
        if a.first().is_some_and(|x| x == HELPER) {
            if let [_, pipe, monitor, mbps, height, cursor] = &a[..] {
                record(pipe, monitor, mbps.parse().unwrap_or(MBPS), height.parse().unwrap_or(LINES), cursor == "1");
            }
            return true;
        }
    }
    false
}

#[cfg(windows)]
fn record(pipe: &str, monitor: &str, mbps: u32, height: u32, cursor: bool) {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetErrorMode(mode: u32) -> u32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn SetProcessDpiAwarenessContext(context: isize) -> i32;
    }
    // SAFETY: two settings of this process, plain numbers in. SEM_NOGPFAULTERRORBOX: when it breaks, it ends at once instead of behind a box of
    // Windows'. DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, which Echo's window asks for otherwise: without it a monitor at 125 % has the wrong
    // size, and one in HDR can't be recorded.
    unsafe {
        SetErrorMode(2);
        SetProcessDpiAwarenessContext(-4);
    }
    logline::SAY.store(true, Ordering::Relaxed); // the log is the first Echo's
    crate::gpuprio::LOW.store(true, Ordering::Relaxed);
    let p = match crate::gpucap::create_pipe(pipe) {
        Ok(p) => p,
        Err(e) => return log_line(&e),
    };
    log_line(READY);
    let stop = Arc::new(AtomicBool::new(false));
    let s = stop.clone();
    std::thread::spawn(move || {
        // nothing ever comes: it ends when the first Echo lets go of it, or is gone
        let _ = std::io::Read::read(&mut std::io::stdin(), &mut [0u8; 8]);
        s.store(true, Ordering::Relaxed);
        // an encoder that hangs, or a pipe ffmpeg never opened
        std::thread::sleep(Duration::from_millis(1800));
        std::process::exit(0);
    });
    let o = crate::gpucap::Opts { fps: FPS, bitrate_mbps: mbps, gop: FPS * SEG, target_h: height, monitor: monitor.into(), codec: "h264".into(), smart_bitrate: false,
        smart_quality: 72, rc: Default::default(), window: 0, cursor, stretch: true, timed: true };
    crate::gpucap::run(p, stop, o, log_line);
    log_flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(name: &str, w: u32, h: u32, main: bool) -> Screen {
        Screen { name: name.into(), w, h, main }
    }

    #[test]
    fn only_a_connected_monitor_that_isnt_recorded_already() {
        let all = [s("DP-2", 2560, 1440, true), s("DP-3", 1080, 1920, false)];
        let name = |second: &str, first: &str| pick(second, first, &all).map(|x| x.name.as_str());
        assert_eq!(name("DP-3", ""), Some("DP-3"));
        assert_eq!(name("DP-3", "DP-2"), Some("DP-3"));
        assert_eq!(name("DP-2", "DP-3"), Some("DP-2"), "the game runs on the other one");
        assert_eq!(name("DP-2", ""), None, "that one is recorded");
        assert_eq!(name("DP-2", "HDMI-1"), None, "the picked one is away, so the main one is recorded");
        assert_eq!(name("HDMI-1", ""), None);
        assert_eq!(name("", ""), None);
        assert_eq!(pick("DP-3", "", &all[1..]), None, "the only one left");
        assert_eq!(pick("DP-3", "", &[]), None);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn pictures_that_wait_for_no_sound_are_finished_sooner() {
        // the same changes of one monitor in both files: 99 ms apart, next to an Echo at 120 whose pieces came 160 ms after their moment
        assert!((late(120, 0.160) + 0.099).abs() < 0.005, "{}", late(120, 0.160));
        assert!(late(30, 0.0) > 0.0 && late(0, 0.1).is_finite());
    }

    #[test]
    fn an_unplugged_monitor_is_noticed() {
        let d = std::env::temp_dir().join(format!("echo-plugs-{}", std::process::id()));
        for (plug, s) in [("card0-DP-3", "disconnected\n"), ("card1-DP-2", "connected\n"), ("card1-DP-3", "connected\n"), ("card1-HDMI-A-1", "disconnected\n")] {
            fs::create_dir_all(d.join(plug)).unwrap();
            fs::write(d.join(plug).join("status"), s).unwrap();
        }
        assert!(!unplugged(&d, "DP-3"), "the other card has one of that name");
        assert!(unplugged(&d, "HDMI-A-1") && !unplugged(&d, "DisplayPort-0") && !unplugged(&d.join("no"), "DP-3"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_shorter_side_is_1080_at_most() {
        assert_eq!(height(&s("a", 1920, 1080, false)), 0);
        assert_eq!(height(&s("a", 1080, 1920, false)), 0);
        assert_eq!(height(&s("a", 2560, 1440, false)), 1080);
        assert_eq!(height(&s("a", 1440, 2560, false)), 1920);
        assert_eq!(height(&s("a", 2160, 3840, false)), 1920);
        let size = |w, h| gsr_args(&s("a", w, h, false), 8, true).windows(2).find(|x| x[0] == "-s").map(|x| x[1].clone());
        assert_eq!(size(1920, 1080), None);
        assert_eq!(size(3440, 1440).as_deref(), Some("4096x1080"));
        assert_eq!(size(1440, 2560).as_deref(), Some("1080x4096"));
        // a start of the recorder ends every gpu-screen-recorder with this in its line (capture.rs)
        assert!(!gsr_args(&s("DP-3", 1920, 1080, false), 8, true).join(" ").contains("clipper_v_"));
    }
}
