//! Linux: moving a clip or screenshot to the Trash, never deleting it for good. Used by the library's Delete
//! (prototype-native/src/linux.rs) and by the recorder's own deletes (Storage limit, "delete after N days":
//! Recorder::delete_clip). Before 15 Dec 2026 the recorder ran `gio trash` and deleted the file for good when that
//! failed (Flatpak on KDE with an old Trash portal, a second drive, no gio) while the toast said "went to the Trash".

use crate::linuxutil;
use crate::recorder::{log_line, sys_cmd};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

/// Delete = Trash, never a permanent delete. gio first (GLib: the home Trash, other drives, and the Trash portal
/// inside the Flatpak); without gio the desktop's Trash portal (Flatpak) or the freedesktop Trash spec by hand
/// (~/.local/share/Trash, or $topdir/.Trash/$uid / $topdir/.Trash-$uid on other drives). If none works the file
/// stays and the caller shows the error - the old code deleted it for good while the toast said "Trash".
pub fn trash(p: &Path) -> Result<(), String> {
    let gone = |p: &Path| std::fs::symlink_metadata(p).is_err();
    let gio = sys_cmd("gio").arg("trash").arg(p).stdout(Stdio::null()).stderr(Stdio::null()).status();
    if gio.as_ref().is_ok_and(|s| s.success()) && gone(p) {
        return Ok(());
    }
    let r = if linuxutil::in_flatpak() {
        portal_trash(p).or_else(|e| if private_trash_dirs() { portal_trash(p) } else { Err(e) })
    } else {
        spec_trash(p)
    };
    match r {
        Ok(()) if gone(p) => Ok(()),
        Ok(()) => Err("Couldn't move it to the Trash - nothing was deleted".into()),
        Err(e) => {
            log_line(&format!("trash: {} -> {e} (gio: {})", p.display(), match &gio { Ok(s) => s.to_string(), Err(e) => format!("not found ({e})") }));
            Err(format!("Couldn't move it to the Trash, so nothing was deleted ({e})"))
        }
    }
}

/// 8 Dec 2026: xdg-desktop-portal up to 1.22 (Fedora 44, Bazzite, Nobara) trashes nothing unless ~/.local/share/Trash/
/// files and info are mode 700, and KDE makes them 755 - every Delete in the Flatpak failed on KDE (newer portals drop
/// the rule). The Flatpak may touch that folder (xdg-data/Trash in the manifest): make the two folders private, as the
/// portal itself creates them. true = something changed, worth one more try.
fn private_trash_dirs() -> bool {
    use std::os::unix::fs::PermissionsExt;
    let Some(home) = std::env::var_os("HOME") else { return false };
    let mut changed = false;
    for d in ["files", "info"] {
        let p = Path::new(&home).join(".local/share/Trash").join(d);
        let Ok(m) = std::fs::metadata(&p) else { continue };
        if m.is_dir() && m.permissions().mode() & 0o777 != 0o700 && std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).is_ok() {
            log_line(&format!("trash: made {} private (700) - the Trash portal needs that", p.display()));
            changed = true;
        }
    }
    changed
}

/// The Flatpak's Trash portal (org.freedesktop.portal.Trash.TrashFile: 1 = done).
fn portal_trash(p: &Path) -> Result<(), String> {
    use std::os::fd::IntoRawFd;
    // 8 Dec 2026: read-write, like GLib's own Trash client - the portal won't trash a file the app only opened to read,
    // and answered 0 ("said no") for every clip in the Flatpak (a Bazzite player couldn't delete anything)
    let f = std::fs::OpenOptions::new().read(true).write(true).open(p).map_err(|e| e.to_string())?;
    // SAFETY: the fd was just taken out of the File, so the OwnedFd is its only owner.
    let fd = unsafe { dbus::arg::OwnedFd::new(f.into_raw_fd()) };
    let c = dbus::blocking::Connection::new_session().map_err(|e| e.to_string())?;
    let px = c.with_proxy("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", Duration::from_secs(20));
    let (r,): (u32,) = px.method_call("org.freedesktop.portal.Trash", "TrashFile", (fd,)).map_err(|e| format!("the desktop's Trash didn't answer: {e}"))?;
    if r == 1 {
        Ok(())
    } else {
        Err("the desktop's Trash said no".into())
    }
}

/// The freedesktop.org Trash spec 1.0, files only (Echo deletes clips and screenshots, never folders).
fn spec_trash(p: &Path) -> Result<(), String> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    let meta = std::fs::symlink_metadata(p).map_err(|e| e.to_string())?;
    let name = p.file_name().ok_or("no file name")?.to_owned();
    let parent = std::fs::canonicalize(p.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    let abs = parent.join(&name);
    let dev = meta.dev();
    let uid = std::fs::metadata("/proc/self").map(|m| m.uid()).map_err(|e| e.to_string())?;
    let mkdir = |d: &Path| std::fs::DirBuilder::new().recursive(true).mode(0o700).create(d);

    // 1. the home Trash, when the file is on the same drive (a rename, never a copy of a big clip)
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from);
    let data = std::env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()).map(PathBuf::from).or_else(|| home.map(|h| h.join(".local/share")));
    let mut base: Option<(PathBuf, String)> = None; // (trash dir, Path= value)
    if let Some(data) = data {
        let mut probe = data.clone();
        while std::fs::metadata(&probe).is_err() {
            if !probe.pop() {
                break;
            }
        }
        if std::fs::metadata(&probe).is_ok_and(|m| m.dev() == dev) {
            base = Some((data.join("Trash"), abs.to_string_lossy().into_owned()));
        }
    }
    // 2. another drive: its top folder's .Trash/$uid (admin-made, sticky, not a link), else .Trash-$uid
    if base.is_none() {
        let mut top = parent.clone();
        while let Some(up) = top.parent() {
            if std::fs::metadata(up).map_or(true, |m| m.dev() != dev) {
                break;
            }
            top = up.to_path_buf();
        }
        let rel = abs.strip_prefix(&top).map(|r| r.to_string_lossy().into_owned()).unwrap_or_else(|_| abs.to_string_lossy().into_owned());
        let shared = top.join(".Trash");
        let shared_ok = std::fs::symlink_metadata(&shared).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink() && m.mode() & 0o1000 != 0);
        let mine = shared.join(uid.to_string());
        if shared_ok && mkdir(&mine).is_ok() {
            base = Some((mine, rel));
        } else {
            let own = top.join(format!(".Trash-{uid}"));
            match std::fs::symlink_metadata(&own) {
                Ok(m) if m.is_dir() && !m.file_type().is_symlink() && m.uid() == uid => base = Some((own, rel)),
                Ok(_) => return Err(format!("{} isn't a usable Trash folder", own.display())),
                Err(_) => {
                    mkdir(&own).map_err(|e| format!("no Trash on this drive ({e})"))?;
                    base = Some((own, rel));
                }
            }
        }
    }
    let (trash, orig) = base.ok_or("no Trash folder")?;
    let (files, info) = (trash.join("files"), trash.join("info"));
    mkdir(&files).map_err(|e| e.to_string())?;
    mkdir(&info).map_err(|e| e.to_string())?;

    // a free name: "clip.mp4", then "clip.2.mp4", "clip.3.mp4"… - the .trashinfo is made first with create_new,
    // which reserves the name (spec)
    let n = name.to_string_lossy().into_owned();
    let (stem, ext) = match n.rfind('.') {
        Some(i) if i > 0 => (n[..i].to_string(), n[i..].to_string()),
        _ => (n.clone(), String::new()),
    };
    let body = format!("[Trash Info]\nPath={}\nDeletionDate={}\n", url_escape(&orig), chrono::Local::now().format("%Y-%m-%dT%H:%M:%S"));
    for k in 1..1000u32 {
        let cand = if k == 1 { n.clone() } else { format!("{stem}.{k}{ext}") };
        let inf = info.join(format!("{cand}.trashinfo"));
        let mut f = match std::fs::OpenOptions::new().write(true).create_new(true).open(&inf) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        };
        let dest = files.join(&cand);
        if std::fs::symlink_metadata(&dest).is_ok() {
            drop(f);
            let _ = std::fs::remove_file(&inf);
            continue;
        }
        use std::io::Write;
        if let Err(e) = f.write_all(body.as_bytes()).and_then(|_| f.sync_all()) {
            drop(f);
            let _ = std::fs::remove_file(&inf);
            return Err(e.to_string());
        }
        drop(f);
        return match std::fs::rename(p, &dest) {
            Ok(()) => {
                log_line(&format!("trash: {} -> {} (no gio, Trash spec)", p.display(), dest.display()));
                Ok(())
            }
            Err(e) => {
                let _ = std::fs::remove_file(&inf);
                Err(e.to_string())
            }
        };
    }
    Err("the Trash is full of files with this name".into())
}

/// Path= in a .trashinfo is URL-escaped (RFC 2396); "/" stays.
fn url_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // the Trash spec by hand: the clip is moved (never deleted) and the .trashinfo says where it came from
    #[test]
    fn spec_trash_moves_the_clip_and_never_deletes_it() {
        let d = std::env::temp_dir().join(format!("echo-trash-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("clips")).unwrap();
        std::env::set_var("XDG_DATA_HOME", d.join("data"));
        let clip = d.join("clips/My clip 1.mp4");
        std::fs::write(&clip, b"video").unwrap();
        spec_trash(&clip).unwrap();
        assert!(!clip.exists());
        assert_eq!(std::fs::read(d.join("data/Trash/files/My clip 1.mp4")).unwrap(), b"video");
        let info = std::fs::read_to_string(d.join("data/Trash/info/My clip 1.mp4.trashinfo")).unwrap();
        assert!(info.contains("Path=") && info.contains("My%20clip%201.mp4"), "{info}");
        // the same name again gets a new name, the first one stays
        std::fs::write(&clip, b"second").unwrap();
        spec_trash(&clip).unwrap();
        assert_eq!(std::fs::read(d.join("data/Trash/files/My clip 1.2.mp4")).unwrap(), b"second");
        // a file that isn't there: an error, nothing else happens
        assert!(spec_trash(&d.join("clips/gone.mp4")).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
