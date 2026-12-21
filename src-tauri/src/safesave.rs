//! settings.json survives a crash or a power cut (16 Dec 2026, bug hunt A4). A save writes a new file, flushes it to
//! the disk and only then puts it in place; the last good file stays next to it as settings.json.bak. When the file is
//! there but can't be read (cut off, emptied by a power cut before the disk had it), the .bak is read instead of
//! starting over with defaults - which lost the clips folder, the Echo Cloud sign-in, the hotkeys and the rclone
//! password. No file at all is still a fresh start (a reset stays a reset).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

fn bak(p: &Path) -> PathBuf {
    p.with_extension("json.bak")
}

/// a file that holds JSON (an object)
fn good(text: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}')).is_ok_and(|v| v.is_object())
}

/// the settings text to use: the file, or its .bak when the file is there but damaged. None = no settings yet, or
/// neither can be read
pub fn read(p: &Path) -> Option<String> {
    let main = fs::read_to_string(p);
    match main {
        Ok(t) if good(&t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        _ => {
            let b = fs::read_to_string(bak(p)).ok().filter(|t| good(t));
            if b.is_some() {
                crate::recorder::log_line(&format!("settings: {} couldn't be read - using the copy from the last save", p.display()));
            }
            b
        }
    }
}

/// don't save over the file now: it's there but can't be read (a sync app holds it - the .bak is a save behind, so a
/// change built on it would undo the last one), or it's damaged and there's no good copy
/// 17 Dec 2026 (bug hunt 2, F4): damaged with no good copy used to refuse every change for ever ("try again in a
/// moment" never helped) - such a file is set aside as <name>.damaged-<time> and Echo goes on from its defaults.
pub fn unreadable(p: &Path) -> bool {
    let damaged = match fs::read_to_string(p) {
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => true,
        Err(e) => return e.kind() != std::io::ErrorKind::NotFound,
        Ok(t) => !good(&t),
    };
    if !damaged || read(p).is_some() {
        return false;
    }
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let aside = p.with_file_name(format!("{}.damaged-{secs}", p.file_name().unwrap_or_default().to_string_lossy()));
    match fs::rename(p, &aside) {
        Ok(()) => {
            crate::recorder::log_line(&format!("settings: {} was damaged and had no good copy - kept as {}, starting from the defaults", p.display(), aside.display()));
            false
        }
        Err(_) => true,
    }
}

/// write `text` to `p` safely: new file (`tmp`), flushed, the old good file kept as .bak, then put in place
pub fn write(p: &Path, tmp: &Path, text: &str) -> std::io::Result<()> {
    {
        // 17 Dec 2026 (bug hunt 2, F5): owner-only, like the recorder's save - it can hold the sign-in token in plain
        // text where there's no keyring (File::create gave 0644 and the .bak copied it)
        let mut o = fs::OpenOptions::new();
        o.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
        let mut f = o.open(tmp)?;
        // a .tmp left by an older Echo keeps its mode on open: set it
        #[cfg(unix)]
        let _ = fs::set_permissions(tmp, std::os::unix::fs::PermissionsExt::from_mode(0o600));
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
    }
    if fs::read_to_string(p).is_ok_and(|t| good(&t)) {
        let _ = fs::copy(p, bak(p));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_settings_file_reads_the_last_good_one() {
        let d = std::env::temp_dir().join(format!("echo-safesave-{}", std::process::id()));
        let _ = fs::create_dir_all(&d);
        let (p, tmp) = (d.join("settings.json"), d.join("settings.json.tmp"));
        assert_eq!(read(&p), None, "no file: a fresh start");
        write(&p, &tmp, r#"{"clips_dir":"D:\\Clips"}"#).unwrap();
        fs::rename(&tmp, &p).unwrap();
        write(&p, &tmp, r#"{"clips_dir":"D:\\Clips","fps":60}"#).unwrap();
        fs::rename(&tmp, &p).unwrap();
        assert!(read(&p).unwrap().contains("fps"));
        fs::write(&p, "").unwrap(); // a power cut before the disk had it
        assert!(read(&p).unwrap().contains("D:\\\\Clips"), "the last good one");
        assert!(!unreadable(&p));
        fs::remove_file(bak(&p)).unwrap();
        assert!(!unreadable(&p), "damaged and no copy: set aside, Echo goes on from its defaults");
        assert!(!p.exists());
        assert!(fs::read_dir(&d).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("settings.json.damaged-")));
        let _ = fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn settings_file_stays_private() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("echo-safesave-mode-{}", std::process::id()));
        let _ = fs::create_dir_all(&d);
        let (p, tmp) = (d.join("settings.json"), d.join("settings.json.tmp"));
        for _ in 0..2 {
            write(&p, &tmp, r#"{"ec_token":"x"}"#).unwrap();
            fs::rename(&tmp, &p).unwrap();
        }
        assert_eq!(fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        let _ = fs::remove_dir_all(&d);
    }
}
