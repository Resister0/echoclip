//! Which ffmpeg runs, and what a person reads when it can't be started.
//!
//! Windows looks for a program called only "ffmpeg" next to EchoClip.exe, in System32 and in the Windows folder before it looks in the
//! PATH. So a stray ffmpeg.exe in one of those ran instead of Echo's own copy, the one it is tested with (an error report from a
//! Windows 10 PC with a nightly build, 23 Dec 2026). Once `ensure_ffmpeg` picked Echo's copy, it is started by its full path.
//! Who else meets this: every Windows PC with Echo's copy, and there it is the file that ran before too, unless a stray one was in the
//! way. A PC without Echo's copy, and Linux, look the name up as before.
//!
//! When Windows won't start the file, "is it installed?" was the wrong question: a missing one gives another error. An antivirus
//! or a company's rules can hold it back (two reports right after an update, 23 Dec 2026).

use super::*;

/// the folder with Echo's own ffmpeg.exe and ffprobe.exe (Windows)
static OWN: Mutex<Option<PathBuf>> = Mutex::new(None);

/// `ensure_ffmpeg` found Echo's own copy in `dir`
pub(super) fn picked(dir: &Path) {
    let old = OWN.lock().unwrap_or_else(|e| e.into_inner()).replace(dir.to_path_buf());
    if cfg!(windows) && old.is_none() {
        log_line("ffmpeg: Echo's own copy");
    }
}

/// what to start for `name`: Echo's own ffmpeg / ffprobe by its full path, everything else as it is
pub(super) fn program(name: &str) -> std::ffi::OsString {
    own(name).map_or_else(|| name.into(), PathBuf::into_os_string)
}

/// Echo's own copy of "ffmpeg" or "ffprobe", None = there is none (any more), or another program
pub fn own(name: &str) -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let dir = OWN.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
    file_in(&dir, name).filter(|p| p.is_file())
}

fn file_in(dir: &Path, name: &str) -> Option<PathBuf> {
    matches!(name, "ffmpeg" | "ffprobe").then(|| dir.join(format!("{name}.exe")))
}

/// ffmpeg couldn't be started: the sentence for the person, and a line in the log that tells a file nobody may run from one that is
/// held open or can't be read
pub(super) fn cant_start(e: std::io::Error) -> String {
    if cfg!(windows) {
        log_line(&match own("ffmpeg") {
            None => format!("ffmpeg: Windows didn't start it ({e}), Echo has no copy of its own here"),
            Some(p) => format!("ffmpeg: Windows didn't start {} ({e}), the file {}", p.display(), match fs::File::open(&p) {
                Ok(f) => format!("opens and has {} bytes", f.metadata().map_or(0, |m| m.len())), // English for everybody
                Err(o) => format!("doesn't open either ({o})"), // English for everybody
            }),
        });
    }
    no_ffmpeg(e.raw_os_error(), e.kind() == std::io::ErrorKind::NotFound, cfg!(windows))
        .unwrap_or_else(|| format!("Could not start ffmpeg (is it installed?): {e}"))
}

/// Windows' own numbers: 5 = access denied, 225 = a virus was found in it, 1260 and 4551 = a rule on this PC blocks it. None = the
/// usual question fits: on Linux ffmpeg comes from the system, and these numbers mean other things there.
fn no_ffmpeg(code: Option<i32>, missing: bool, windows: bool) -> Option<String> {
    match code {
        _ if !windows => None,
        Some(n @ (5 | 225 | 1260 | 4551)) => Some(format!("Windows or a security program doesn't let Echo start ffmpeg.exe. Allow it there, or install Echo again (os error {n})")),
        _ if missing => Some("Echo's ffmpeg is missing. Install Echo again".into()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blocked_ffmpeg_is_not_called_missing() {
        for n in [5, 225, 1260, 4551] {
            let t = no_ffmpeg(Some(n), false, true).unwrap();
            assert!(t.contains("security program") && t.ends_with(&format!("(os error {n})")), "{t}");
            assert!(t.len() < 140, "the error reports cut a line there: {t}");
            assert_eq!(no_ffmpeg(Some(n), false, false), None, "other errors on Linux");
        }
        // Rust's own "program not found" has no number
        assert!(no_ffmpeg(None, true, true).unwrap().contains("missing"));
        assert_eq!(no_ffmpeg(None, true, false), None, "Linux: ffmpeg is the system's, the question stays");
        assert_eq!(no_ffmpeg(Some(8), false, true), None, "out of memory");
    }

    #[test]
    fn only_ffmpeg_and_ffprobe_get_echos_folder() {
        let d = Path::new("tools");
        assert_eq!(file_in(d, "ffmpeg"), Some(d.join("ffmpeg.exe")));
        assert_eq!(file_in(d, "ffprobe"), Some(d.join("ffprobe.exe")));
        assert_eq!(file_in(d, "rclone"), None);
        assert_eq!(program("taskkill"), std::ffi::OsString::from("taskkill"));
        #[cfg(not(windows))]
        assert_eq!(program("ffmpeg"), std::ffi::OsString::from("ffmpeg"));
    }
}
