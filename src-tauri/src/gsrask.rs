//! Linux: questions to other programs that get an answer or run out of time: gpu-screen-recorder's list of monitors and its options.
//! The recorder's start used to wait for them without a limit. On a Debian 13 PC (22 Dec 2026), where gpu-screen-recorder is a script
//! around its Flatpak, one never came back: nothing was recorded and no key did anything until Echo was restarted.
//!
//! After the limit the program is ended with everything it started, since a Flatpak lives on when only its script is ended. That alone
//! proves nothing about recording (STANDARDS K7): a slow PC answers late too, and then records fine. So gpu-screen-recorder is started
//! as always, with the monitor's name from the X server. Only when that start brings no picture either, Echo takes ffmpeg's X11 grab,
//! until Echo restarts. Who never comes here: a gpu-screen-recorder that answers in time, Wayland and NVIDIA (the grab can't do those),
//! a start whose question on the desktop nobody answered yet, and one whose picture arrives though the program never says so (an old
//! version, or a script around it that keeps its lines): then the buffer has something in it.

use std::ffi::c_int;
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// A PC with 4 GB and little of it free needed 9 s for its own window: 30 is far more than a slow one takes
pub const LIMIT: Duration = Duration::from_secs(30);

pub struct Said {
    /// it ended without an error
    pub ok: bool,
    pub out: String,
    pub err: String,
}

#[derive(Debug, PartialEq)]
pub enum No {
    /// it couldn't be started (not installed)
    NotStarted,
    /// no answer in time; it was ended
    Late,
}

/// Runs a program of the system and reads what it says, for `limit` at most
pub fn ask(program: &str, args: &[&str], limit: Duration) -> Result<Said, No> {
    let began = Instant::now();
    let mut c = crate::recorder::sys_cmd(program);
    c.args(args).stdout(Stdio::piped()).stderr(Stdio::piped()).process_group(0);
    let mut child = c.spawn().map_err(|_| No::NotStarted)?;
    let (out, err) = (child.stdout.take().map(listen), child.stderr.take().map(listen));
    let ok = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st.success(),
            Ok(None) if began.elapsed() < limit => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                end(child);
                return Err(No::Late);
            }
        }
    };
    Ok(Said { ok, out: heard(out), err: heard(err) })
}

/// what came so far, and a word when that's all
type Ear = (Arc<Mutex<Vec<u8>>>, mpsc::Receiver<()>);

/// Reads on a thread nobody waits for: a program inside a Flatpak can hold the output open after the one I started has ended
fn listen(mut from: impl Read + Send + 'static) -> Ear {
    let (tx, rx) = mpsc::channel();
    let got = Arc::new(Mutex::new(Vec::new()));
    let g = got.clone();
    let _ = std::thread::Builder::new().spawn(move || {
        let mut b = [0u8; 4096];
        while let Ok(n @ 1..) = from.read(&mut b) {
            g.lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(&b[..n]);
        }
        let _ = tx.send(());
    });
    (got, rx)
}

fn heard(ear: Option<Ear>) -> String {
    let Some((got, all)) = ear else { return String::new() };
    let _ = all.recv_timeout(Duration::from_secs(1));
    let b = got.lock().unwrap_or_else(|e| e.into_inner());
    String::from_utf8_lossy(&b).into_owned()
}

/// Ends a program and everything it started: its process group, and what left that group (a sandbox opens one of its own)
fn end(mut child: Child) {
    extern "C" {
        fn kill(pid: c_int, sig: c_int) -> c_int;
    }
    const SIGKILL: c_int = 9;
    let pid = child.id() as c_int;
    let below = below(pid, &parents()); // before the end: afterwards they have another parent
    // SAFETY: plain kill(2) on the group made for this child and on its own descendants, looked up a moment ago; the child isn't waited
    // for yet, so its number can't belong to another program
    unsafe {
        kill(-pid, SIGKILL);
        for p in below {
            kill(p, SIGKILL);
        }
    }
    // one that hangs in a driver doesn't go at once: nobody waits for that
    let _ = std::thread::Builder::new().spawn(move || {
        let _ = child.wait();
    });
}

/// (pid, its parent) of every process
fn parents() -> Vec<(c_int, c_int)> {
    let Ok(rd) = std::fs::read_dir("/proc") else { return vec![] };
    rd.flatten().filter_map(|e| {
        let pid = e.file_name().to_string_lossy().parse().ok()?;
        let stat = std::fs::read_to_string(e.path().join("stat")).ok()?;
        // "pid (name) state parent ..."; the name can hold spaces and brackets
        let parent = stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()?;
        Some((pid, parent))
    }).collect()
}

fn below(root: c_int, all: &[(c_int, c_int)]) -> Vec<c_int> {
    let mut found = vec![root];
    let mut i = 0;
    while i < found.len() {
        let of = found[i];
        let new: Vec<c_int> = all.iter().filter(|(p, parent)| *parent == of && !found.contains(p)).map(|(p, _)| *p).collect();
        found.extend(new);
        i += 1;
    }
    found.split_off(1)
}

/// the last list of monitors ran out of time
static LATE: AtomicBool = AtomicBool::new(false);
/// and the start after it brought no picture: the X11 grab until Echo restarts
static HUNG: AtomicBool = AtomicBool::new(false);
static AGAIN: AtomicBool = AtomicBool::new(false);

pub(crate) fn note_list(late: bool) {
    LATE.store(late, Ordering::Relaxed);
}
/// gpu-screen-recorder didn't answer this start's first question, so it isn't asked a second one
pub(crate) fn late() -> bool {
    LATE.load(Ordering::Relaxed)
}
/// gpu-screen-recorder hangs here (linuxutil::x11_grab)
pub fn hung() -> bool {
    HUNG.load(Ordering::Relaxed)
}

/// After a start whose list ran out of time: no picture either? Waits up to `LIMIT` for one. True = the start is tried once more, with
/// the X11 grab. `buffered` = ffmpeg has written something, which it does only once the picture came.
pub(crate) fn grab_instead(buffered: &dyn Fn() -> bool) -> bool {
    if !late() || hung() || crate::linuxutil::x11_grab() || !crate::linuxutil::x11_grab_if(true) {
        return false;
    }
    if !gives_nothing(LIMIT, buffered, &|| crate::gsrwatch::settle(Duration::from_millis(300)), &crate::gsrwatch::silent) {
        return false;
    }
    crate::recorder::log_line("gsr: gpu-screen-recorder didn't answer and gives no picture - ffmpeg records the X11 screen until Echo restarts");
    HUNG.store(true, Ordering::Relaxed);
    AGAIN.store(true, Ordering::Relaxed);
    true
}
/// `settled` waits a moment: true = the program counts its pictures, or it ended. `silent` = it runs, counts none and asks nothing
fn gives_nothing(limit: Duration, buffered: &dyn Fn() -> bool, settled: &dyn Fn() -> bool, silent: &dyn Fn() -> bool) -> bool {
    let began = Instant::now();
    while !buffered() && !settled() {
        if began.elapsed() >= limit {
            return silent();
        }
    }
    false
}
/// true once after `grab_instead` said yes
pub(crate) fn again() -> bool {
    AGAIN.swap(false, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_hangs_is_ended_with_everything_it_started() {
        let f = std::env::temp_dir().join(format!("echo-gsrask-{}", std::process::id()));
        let _ = std::fs::remove_file(&f);
        // one child in its group, one in a session of its own, like a sandbox
        let script = format!("sleep 60 & echo $! >> '{0}'; setsid sleep 60 & echo $! >> '{0}'; wait", f.display());
        let t = Instant::now();
        assert_eq!(ask("sh", &["-c", &script], Duration::from_millis(800)).err(), Some(No::Late));
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
        let pids: Vec<String> = std::fs::read_to_string(&f).unwrap().lines().map(String::from).collect();
        let _ = std::fs::remove_file(&f);
        assert_eq!(pids.len(), 2);
        // gone, or dead and not yet collected
        let lives = |p: &str| std::fs::read_to_string(format!("/proc/{p}/stat")).is_ok_and(|s| !s.contains(") Z"));
        while pids.iter().any(|p| lives(p)) {
            assert!(t.elapsed() < Duration::from_secs(10), "still there: {pids:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_slow_answer_is_an_answer() {
        let s = ask("sh", &["-c", "sleep 0.5; echo 'DP-2|2560x1440'; echo hint >&2; exit 3"], Duration::from_secs(20)).ok().unwrap();
        assert_eq!((s.ok, s.out.as_str(), s.err.as_str()), (false, "DP-2|2560x1440\n", "hint\n"));
        assert_eq!(ask("echo-no-such-program", &[], LIMIT).err(), Some(No::NotStarted));
        // its output held open by a program it left behind: what it said still counts
        let t = Instant::now();
        assert_eq!(ask("sh", &["-c", "sleep 9 & echo done"], LIMIT).ok().unwrap().out, "done\n");
        assert!(t.elapsed() < Duration::from_secs(8), "{:?}", t.elapsed());
    }

    #[test]
    fn a_picture_that_isnt_reported_is_still_a_picture() {
        let (yes, no) = (|| true, || false);
        let wait = || {
            std::thread::sleep(Duration::from_millis(10));
            false
        };
        let short = Duration::from_millis(60);
        assert!(gives_nothing(short, &no, &wait, &yes));
        assert!(!gives_nothing(LIMIT, &yes, &wait, &yes), "no line about it, but the buffer fills");
        assert!(!gives_nothing(LIMIT, &no, &yes, &no), "it counts its pictures, or it ended");
        assert!(!gives_nothing(short, &no, &wait, &no), "the desktop's question stands open");
        let t = Instant::now();
        assert!(!gives_nothing(LIMIT, &|| t.elapsed() > Duration::from_millis(80), &wait, &yes), "it came late");
        assert!(t.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn only_its_own_programs() {
        let all = [(1, 0), (10, 1), (11, 10), (12, 11), (20, 1), (21, 20)];
        assert_eq!(below(10, &all), [11, 12]);
        assert!(below(12, &all).is_empty() && below(99, &all).is_empty());
    }
}
