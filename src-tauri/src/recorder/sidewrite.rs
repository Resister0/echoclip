//! ffmpeg may not write into the clips folder, but Echo may: Windows' ransomware protection (Controlled folder access) asks for each
//! program by itself, and people allow EchoClip.exe and miss ffmpeg.exe. No clip was saved then, though the pieces were all there (an
//! error report of 2.0.66, 26 Dec 2026). ffmpeg writes next to the buffer now, and Echo copies the finished file over.
//! Only on proof, both at once: ffmpeg's own words say it couldn't create the file (`joinwhy::output_refused`), and Echo just wrote one
//! into the same folder. A drive that is gone, a full one, a folder nobody may write into and a broken piece all fail one of the two
//! and end as before; a save that works never comes here. Off: `off:side_write`.

use super::joinwhy::Join;
use super::*;

pub static OFF: AtomicBool = AtomicBool::new(false);

/// Can Echo itself write into `dir`?
pub fn echo_can(dir: &Path) -> std::io::Result<()> {
    // a name of its own each time: one left behind (it goes with the other leftovers), or a second look at the same moment, said no
    static N: AtomicU32 = AtomicU32::new(0);
    let test = dir.join(format!(".echo-{}-{}.saving.tmp", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let mut f = fs::File::create_new(&test)?; // a no ends it: nothing is there to delete, and that would be a second knock
    let r = f.write_all(b"echo");
    drop(f);
    let _ = fs::remove_file(&test);
    r
}

/// Can ffmpeg write into `dir`? It copies a few bytes of silence there, which needs no codec
pub(crate) fn ffmpeg_can(dir: &Path) -> bool {
    let test = dir.join(format!("try-{}.saving.tmp", std::process::id()));
    let child = ffmpeg().args(["-v", "quiet", "-y", "-f", "s16le", "-ar", "8000", "-i", "pipe:0", "-c", "copy", "-f", "s16le"]).arg(&test)
        .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    let ok = child.is_ok_and(|mut c| {
        drop(c.stdin.take().map(|mut p| p.write_all(&[0; 1600])));
        c.wait().is_ok_and(|s| s.success())
    });
    let there = fs::metadata(&test).is_ok_and(|m| m.len() > 0);
    let _ = fs::remove_file(&test);
    ok && there
}

/// Where ffmpeg writes instead. In the buffer's folder: the recorder writes there with the same ffmpeg. Each file gets its own name,
/// a clip's picture can be made while the next clip is saved.
fn beside(buf: &Path, out: &Path) -> PathBuf {
    let ext = out.extension().map_or("tmp".into(), |e| e.to_string_lossy().into_owned());
    static N: AtomicU32 = AtomicU32::new(0);
    buf.join(format!("beside-{}-{}.{ext}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)))
}

/// `make` writes a file to the place it gets. Refused at `out`, it writes beside and the file is brought over.
pub(super) fn or_beside(buf: &Path, out: &Path, make: impl Fn(&Path) -> Result<Join, String>) -> Result<Join, String> {
    let first = make(out)?;
    let Some(dir) = out.parent().filter(|_| first == Join::Refused) else { return Ok(first) };
    if let Err(e) = echo_can(dir) {
        let shut = super::keptclips::refused(&e, dir);
        log_line(&format!("save: ffmpeg couldn't write there, and neither can Echo (error {})", e.raw_os_error().unwrap_or(0)));
        return Ok(if shut { Join::Shut } else { first });
    }
    if OFF.load(Ordering::Relaxed) {
        return Ok(first);
    }
    let side = beside(buf, out);
    let made = make(&side);
    let end = match made {
        Ok(Join::Worked) => match fs::copy(&side, out) {
            Ok(_) => {
                crate::hiccups::note("side-write", 1, 1, log_line, || "save: ffmpeg may not write into the clips folder, Echo may - it wrote beside the buffer and Echo copied it over".into());
                Ok(Join::Worked)
            }
            Err(e) => {
                log_line(&format!("save: Echo couldn't copy the clip into the clips folder ({e})"));
                let _ = fs::remove_file(out);
                Ok(first)
            }
        },
        Ok(_) => Ok(first), // the refusal is what the person has to know
        Err(e) => Err(e),
    };
    let _ = fs::remove_file(&side);
    end
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn folders(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("echo-side-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (buf, clips) = (root.join("buf"), root.join("clips"));
        fs::create_dir_all(&buf).unwrap();
        fs::create_dir_all(&clips).unwrap();
        (root, buf, clips)
    }
    /// an ffmpeg that is kept out of `shut`
    fn ffmpeg_kept_out<'a>(shut: &'a Path, asked: &'a RefCell<Vec<PathBuf>>) -> impl Fn(&Path) -> Result<Join, String> + 'a {
        move |to| {
            asked.borrow_mut().push(to.into());
            if to.starts_with(shut) {
                return Ok(Join::Refused);
            }
            fs::write(to, b"clip").unwrap();
            Ok(Join::Worked)
        }
    }

    #[cfg(unix)]
    #[test]
    fn ffmpeg_is_asked_whether_it_can_write() {
        use std::os::unix::fs::PermissionsExt as _;
        if !ffmpeg().arg("-version").stdout(Stdio::null()).status().is_ok_and(|s| s.success()) { return }
        let (root, buf, _) = folders("ffmpeg-can");
        assert!(ffmpeg_can(&buf));
        assert_eq!(fs::read_dir(&buf).unwrap().count(), 0, "nothing stays behind");
        fs::set_permissions(&buf, fs::Permissions::from_mode(0o555)).unwrap();
        assert!(!ffmpeg_can(&buf));
        fs::set_permissions(&buf, fs::Permissions::from_mode(0o755)).unwrap();
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_clip_ffmpeg_may_not_write_is_copied_over() {
        let (root, buf, clips) = folders("kept-out");
        let (out, asked) = (clips.join("Clip.saving.tmp"), RefCell::new(vec![]));
        assert_eq!(or_beside(&buf, &out, ffmpeg_kept_out(&clips, &asked)), Ok(Join::Worked));
        assert_eq!(fs::read(&out).unwrap(), b"clip");
        assert_ne!(asked.borrow()[1], beside(&buf, &out), "two at once don't share a file");
        assert_eq!(fs::read_dir(&buf).unwrap().count(), 0, "nothing stays beside the buffer");
        assert_eq!(fs::read_dir(&clips).unwrap().count(), 1, "nor of the try in the clips folder");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn everything_else_goes_as_before() {
        let (root, buf, clips) = folders("as-before");
        let out = clips.join("Clip.saving.tmp");
        let run = |out: &Path, end: Join| {
            let asked = RefCell::new(0);
            let r = or_beside(&buf, out, |_| { *asked.borrow_mut() += 1; Ok(end) });
            let n = *asked.borrow();
            (r, n)
        };
        assert_eq!(run(&out, Join::Worked), (Ok(Join::Worked), 1), "a save that works");
        assert_eq!(run(&out, Join::Failed), (Ok(Join::Failed), 1), "a broken piece, a full drive");
        assert_eq!(run(&root.join("gone").join("Clip.saving.tmp"), Join::Refused), (Ok(Join::Refused), 1), "a drive that is gone");
        assert_eq!(run(&out, Join::Refused), (Ok(Join::Refused), 2), "refused beside too: still refused");
        let _ = fs::remove_dir_all(&root);
    }
}
