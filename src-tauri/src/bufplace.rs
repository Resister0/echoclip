//! Where the replay buffer lies when it's on a drive: Echo's usual folder (diskcheck.rs), or one on a drive the person picked, so that the
//! constant writing doesn't wear the drive with the system (31 Dec 2026). Only a start of the recorder decides, in `place_buffer`: the picked
//! drive when it is there, Echo can write to it and the buffer has room, else the usual folder for this start. The next start asks again.
//!
//! The buffer's folder is emptied at every start, so inside a picked folder Echo has one of its own (`OWN`) and never touches the rest.
//! Off: `off:buffer_drive`, then every start takes the usual folder.

use crate::diskcheck::{buffer_need, on_drive};
use crate::recorder::{free_space, log_line, sidewrite, Recorder};
use crate::settings::Settings;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

pub static OFF: AtomicBool = AtomicBool::new(false);
/// Echo's own folder in the picked one. Its name says what it is: it stays behind when Echo is uninstalled
const OWN: &str = "Echo replay buffer"; // English for everybody

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The folder in use now, shared with the threads that read the buffer, and the usual one
#[derive(Clone)]
pub struct Place {
    now: Arc<Mutex<PathBuf>>,
    usual: PathBuf,
}

impl Place {
    pub fn new(usual: PathBuf) -> Place {
        Place { now: Arc::new(Mutex::new(usual.clone())), usual }
    }
    pub fn dir(&self) -> PathBuf {
        lock(&self.now).clone()
    }
}

/// Why the picked drive isn't used
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Why {
    Gone,
    Full,
    Shut,
}

impl Why {
    /// for the popup
    pub fn text(self) -> &'static str {
        match self {
            Why::Gone => "The drive you picked for it isn't there.",
            Why::Full => "The drive you picked for it is full.",
            Why::Shut => "Echo can't write to the folder you picked for it.",
        }
    }
}

/// Echo's folder in the picked one, None = nothing picked
fn own(picked: &str) -> Option<PathBuf> {
    let p = Path::new(picked.trim());
    // somebody can pick Echo's own folder the second time
    p.is_absolute().then(|| if p.file_name().is_some_and(|n| n == OWN) { p.into() } else { p.join(OWN) })
}

/// Can the buffer go there now? What it holds already counts as room
fn usable(dir: &Path, need: u64) -> Result<(), Why> {
    // never made anew: the place of a drive that isn't plugged in is an empty name on the system's drive
    if !dir.parent().is_some_and(Path::is_dir) {
        return Err(Why::Gone);
    }
    let no = |e: std::io::Error| if e.kind() == std::io::ErrorKind::StorageFull { Why::Full } else { Why::Shut };
    std::fs::create_dir_all(dir).map_err(no)?;
    sidewrite::echo_can(dir).map_err(no)?;
    if free_space(dir).is_some_and(|f| f + on_drive(dir) < need) { Err(Why::Full) } else { Ok(()) }
}

/// Which folder this start takes. `records` = a Record runs: its pieces are taken out of the folder in use, so that one stays while it works
fn choose(picked: Option<PathBuf>, usual: &Path, now: &Path, records: bool, usable: impl Fn(&Path) -> Result<(), Why>) -> (PathBuf, Option<Why>) {
    if records && (now == usual || usable(now).is_ok()) {
        return (now.into(), None);
    }
    match picked.map(|p| usable(&p).map(|_| p)) {
        None => (usual.into(), None),
        Some(Ok(p)) => (p, None),
        Some(Err(why)) => (usual.into(), Some(why)),
    }
}

/// a folder ffmpeg itself couldn't write into, for the rest of this run
static REFUSED: Mutex<Option<PathBuf>> = Mutex::new(None);
/// why the last start didn't take the picked drive, and whether the person was told
static MISSED: Mutex<(Option<Why>, bool)> = Mutex::new((None, true));

/// The picked drive can't be used right now
pub fn missed() -> Option<Why> {
    lock(&MISSED).0
}

/// ... once, for the popup
pub fn news() -> Option<Why> {
    let mut m = lock(&MISSED);
    if std::mem::replace(&mut m.1, true) { None } else { m.0 }
}

impl Recorder {
    /// The replay buffer's folder now. It changes only when the recorder starts
    pub fn buf_dir(&self) -> PathBuf {
        self.buf.dir()
    }

    /// A start, after the old recorder has ended
    pub(crate) fn place_buffer(&self, cfg: &Settings, secs: u32) {
        let now = self.buf_dir();
        // in memory it needs no drive, and none is woken up for it
        let picked = own(&cfg.buffer_dir).filter(|_| cfg.buffer_in != "memory" && !OFF.load(Ordering::Relaxed));
        let need = buffer_need(secs, cfg.bitrate_mbps, if cfg.app_tracks { 7 } else { 3 }, &cfg.codec);
        let look = |p: &Path| if lock(&REFUSED).as_deref() == Some(p) { Err(Why::Shut) } else { usable(p, need) };
        let records = self.session_secs().is_some();
        let (dir, why) = choose(picked, &self.buf.usual, &now, records, look);
        // a start during a Record that stays where it is didn't ask the picked drive
        if !records || why.is_some() {
            let mut m = lock(&MISSED);
            if m.0 != why {
                if let Some(w) = why {
                    log_line(&format!("buffer: the picked drive can't be used ({w:?}) - Echo's usual folder for now"));
                }
                *m = (why, why.is_none());
            }
        }
        if dir != now {
            crate::recorder::oldruns::leave(&now);
            log_line(&format!("buffer: now on {}", if dir == self.buf.usual { "the usual drive" } else { "the picked drive" })); // English for everybody
            *lock(&self.buf.now) = dir;
        }
    }

    /// Nothing recorded, and the buffer is on the picked drive: is it because ffmpeg may not write there? Windows' folder protection asks for
    /// each program by itself. Only when ffmpeg fails there and works in the usual folder: then the next start takes that one.
    pub(crate) fn drive_refuses_ffmpeg(&self) -> bool {
        let now = self.buf_dir();
        let can = sidewrite::ffmpeg_can;
        if now == self.buf.usual || std::fs::create_dir_all(&self.buf.usual).is_err() || can(&now) || !can(&self.buf.usual) {
            return false;
        }
        log_line("buffer: ffmpeg can't write to the picked drive, Echo can");
        *lock(&REFUSED) = Some(now);
        true
    }
}

/// The folder was picked anew: ffmpeg gets another try there
pub fn picked_anew() {
    *lock(&REFUSED) = None;
}

// ---- what can't be picked ----

/// A folder the buffer never belongs in: on another computer, in memory, or one a cloud program uploads file by file
pub fn wrong_place(p: &Path) -> bool {
    uploads(&p.to_string_lossy()) || elsewhere(p)
}

fn uploads(p: &str) -> bool {
    p.to_lowercase().split(['/', '\\']).any(|n| ["onedrive", "dropbox", "google drive", "googledrive", "my drive", "icloud"].iter().any(|c| n.starts_with(c))) // English for everybody
}

#[cfg(windows)]
fn elsewhere(p: &Path) -> bool {
    let s = p.to_string_lossy().replace('/', "\\");
    if s.starts_with("\\\\") {
        return true;
    }
    let root: Vec<u16> = s.chars().take(2).chain("\\\0".chars()).collect::<String>().encode_utf16().collect();
    // SAFETY: the path ends in a null and lives through the call.
    unsafe { windows::Win32::Storage::FileSystem::GetDriveTypeW(windows::core::PCWSTR(root.as_ptr())) == 4 } // DRIVE_REMOTE
}

#[cfg(not(windows))]
fn elsewhere(p: &Path) -> bool {
    let p = std::fs::canonicalize(p).unwrap_or_else(|_| p.into());
    std::fs::read_to_string("/proc/self/mounts").is_ok_and(|m| no_drive(&m, &p))
}

/// The mount `p` lies on is no drive in this PC. `mounts` = /proc/self/mounts
#[cfg_attr(windows, allow(dead_code))]
fn no_drive(mounts: &str, p: &Path) -> bool {
    let on = mounts.lines().filter_map(|l| {
        let mut w = l.split(' ').skip(1);
        Some((w.next()?.replace("\\040", " "), w.next()?))
    });
    let kind = on.filter(|(at, _)| p.starts_with(at)).max_by_key(|(at, _)| at.len()).map_or("", |m| m.1);
    // the Flatpak's folders come through fuse.portal, and NTFS drives can come through FUSE too
    let fuse = kind.starts_with("fuse.") && !["fuse.portal", "fuse.ntfs-3g", "fuse.ntfs", "fuse.exfat", "fuse.mergerfs"].contains(&kind);
    fuse || ["nfs", "nfs4", "cifs", "smb3", "smbfs", "9p", "tmpfs", "ramfs"].contains(&kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("echo-bufplace-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_picked_drive_is_used_only_while_it_works() {
        let (usual, far) = (Path::new("/usual"), PathBuf::from("/far"));
        let ok = |_: &Path| Ok(());
        let gone = |_: &Path| Err(Why::Gone);
        assert_eq!(choose(None, usual, usual, false, gone), ("/usual".into(), None), "nothing picked: nothing is asked");
        assert_eq!(choose(Some(far.clone()), usual, usual, false, ok), (far.clone(), None));
        assert_eq!(choose(Some(far.clone()), usual, &far, false, gone), ("/usual".into(), Some(Why::Gone)));
        assert_eq!(choose(None, usual, &far, false, ok), ("/usual".into(), None), "taken back");
        // while a Record runs: the drive that came back waits, the one that went doesn't stay
        assert_eq!(choose(Some(far.clone()), usual, usual, true, ok), ("/usual".into(), None));
        assert_eq!(choose(Some("/other".into()), usual, &far, true, ok), (far.clone(), None));
        assert_eq!(choose(Some(far.clone()), usual, &far, true, gone), ("/usual".into(), Some(Why::Gone)));
    }

    #[test]
    fn a_place_is_looked_at_before_it_is_used() {
        let d = scratch("usable");
        let own = own(&d.to_string_lossy()).unwrap();
        assert_eq!(own, d.join(OWN));
        assert_eq!(super::own(&own.to_string_lossy()), Some(own.clone()), "no folder in the folder");
        assert!(super::own("").is_none() && super::own("Clips").is_none());
        assert_eq!(usable(&own, 1), Ok(()));
        assert_eq!(usable(&own, u64::MAX / 2), Err(Why::Full));
        assert_eq!(usable(&d.join("away").join(OWN), 1), Err(Why::Gone));
        assert!(!d.join("away").exists(), "the drive's folder is never made");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o555)).unwrap();
            assert_eq!(usable(&own, 1), Err(Why::Shut));
            std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// what else lies in the picked folder is somebody's
    #[test]
    fn a_start_moves_the_buffer_and_leaves_everything_else_alone() {
        let d = scratch("move");
        let (usual, far) = (d.join("usual"), d.join("far"));
        std::fs::create_dir_all(&usual).unwrap();
        std::fs::create_dir_all(&far).unwrap();
        for f in [usual.join("seg_0001.ts"), far.join("seg_0001.ts"), far.join("holiday.mp4")] {
            std::fs::write(f, "x").unwrap();
        }
        let mut cfg = Settings { buffer_dir: far.to_string_lossy().into(), bitrate_mbps: 1, ..Default::default() };
        let mut rec = Recorder::new(cfg.clone());
        rec.buf = Place::new(usual.clone());
        rec.place_buffer(&cfg, 15);
        assert_eq!((rec.buf_dir(), missed()), (far.join(OWN), None));
        assert!(!usual.join("seg_0001.ts").exists(), "the old folder is empty");
        std::fs::write(far.join(OWN).join("seg_0002.ts"), "x").unwrap();
        // picked, but in memory: the drive isn't needed
        cfg.buffer_in = "memory".into();
        rec.place_buffer(&cfg, 15);
        assert_eq!(rec.buf_dir(), usual);
        assert!(!far.join(OWN).exists() && far.join("seg_0001.ts").exists() && far.join("holiday.mp4").exists());
        // the drive is unplugged, said once, and back
        cfg.buffer_in = "drive".into();
        std::fs::rename(&far, d.join("unplugged")).unwrap();
        rec.place_buffer(&cfg, 15);
        assert_eq!((rec.buf_dir(), missed(), news(), news()), (usual.clone(), Some(Why::Gone), Some(Why::Gone), None));
        rec.place_buffer(&cfg, 15);
        assert_eq!(news(), None);
        std::fs::rename(d.join("unplugged"), &far).unwrap();
        rec.place_buffer(&cfg, 15);
        assert_eq!((rec.buf_dir(), missed()), (far.join(OWN), None));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn other_computers_memory_and_cloud_folders_are_no_place() {
        let m = "/dev/sda1 / ext4 rw 0 0\ntmpfs /tmp tmpfs rw 0 0\nnas:/v /mnt/nas nfs4 rw 0 0\n/dev/sdb1 /run/media/a/My\\040Disk fuseblk rw 0 0\nportal /run/user/1000/doc fuse.portal rw 0 0\nr: /home/a/remote fuse.rclone rw 0 0\n";
        let no = |p: &str| no_drive(m, Path::new(p));
        assert!(no("/tmp/x") && no("/mnt/nas/buf") && no("/home/a/remote/x"));
        assert!(!no("/home/a/x") && !no("/run/media/a/My Disk/x") && !no("/run/user/1000/doc/ab/x") && !no("/tmpfiles"));
        assert!(uploads(r"C:\Users\a\OneDrive - Firm\x") && uploads("/home/a/Dropbox") && uploads(r"G:\My Drive"));
        assert!(!uploads(r"D:\Games\buffer"));
    }
}
