//! Clips Echo couldn't put into the clips folder, and how they get there later.
//!
//! Windows' ransomware protection (Controlled folder access) keeps programs it doesn't know out of Videos, and on Linux a folder can belong
//! to another account. Such a save was lost, and a finished clip that only couldn't be named was cleaned up as a leftover (error
//! reports, 21-30 Dec 2026, seven PCs). Now a refused clip is written into a folder of Echo's own, a clip without a name stays where it
//! is, and both stand on one list. `bring` moves them over: a minute after the start, with the clean-up, and once after a save that worked
//! when a clip or another clips folder has come since the last round (`DUE`).
//!
//! Only after the system said no to a folder that is there (`refused`). A drive that is away, or full, ends as before. Each round stops
//! at the first no: a program that keeps knocking at a closed folder looks like the thing the protection is for, and every try is a
//! message from Windows on the screen. Echo never deletes a clip from here. Off: `off:keep_refused` (what waits stays where it is).

use super::*;
use std::io::ErrorKind;

pub static OFF: AtomicBool = AtomicBool::new(false);

/// this much stays free on the drive of Echo's own folder: Windows and the replay buffer live there
const LEFT_FREE: u64 = 5_000_000_000;
/// and no more than this lies there
const MOST: u64 = 10_000_000_000;

/// The system's own no to `dir`, or to a file in it. Windows' protection answers 5, or 2 as if the folder wasn't there: with a folder above
/// it there, that is a no too. A drive or a network folder that is away answers 3, 53 or 67.
pub fn refused(e: &std::io::Error, dir: &Path) -> bool {
    says_no(e.kind(), e.raw_os_error(), || dir.is_dir() || dir.ancestors().skip(1).any(|a| a.is_dir()), cfg!(windows))
}

fn says_no(kind: ErrorKind, code: Option<i32>, there: impl FnOnce() -> bool, windows: bool) -> bool {
    kind == ErrorKind::PermissionDenied || (windows && code == Some(2) && there())
}

// ---------- what the status card says ----------

/// Why nothing can be written into the clips folder ("" = nothing known). Set by a write that was refused, gone with one that worked.
static BLOCKED: Mutex<String> = Mutex::new(String::new());
static NEWS: AtomicBool = AtomicBool::new(false);
static LAST: Mutex<Option<PathBuf>> = Mutex::new(None);
/// Something new since the last round. Without it each save knocked again for a clip that can't move
static DUE: AtomicBool = AtomicBool::new(false);

pub fn blocked() -> String {
    BLOCKED.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn set_blocked(why: &str) {
    *BLOCKED.lock().unwrap_or_else(|e| e.into_inner()) = why.into();
}

/// The recorder has just taken another clips folder: what waits goes there at once, so it's there when the Library shows that folder
pub fn new_folder(clips: PathBuf) {
    DUE.store(true, Ordering::Relaxed);
    worked(clips);
}

/// Echo's own folder. A report takes the names in it out, as those in the clips folder (errsend.rs)
pub fn folder() -> PathBuf {
    Shelf::mine().dir
}

/// The recorder's start couldn't make the clips folder. true once: nobody was told yet
pub fn news() -> bool {
    NEWS.swap(false, Ordering::Relaxed)
}

/// The recorder's start makes the clips folder anyway, so a no is known here before the first clip.
pub(super) fn at_start(clips: &str, e: &std::io::Error) {
    let no = joinwhy::no_start(clips, e);
    if no.kept.is_some() {
        static ONCE: AtomicBool = AtomicBool::new(false);
        set_blocked(&no.text);
        if !ONCE.swap(true, Ordering::Relaxed) {
            NEWS.store(true, Ordering::Relaxed);
        }
    }
}

/// `said` is the message of a clip that was kept: where it lies
pub fn kept_at(said: &str) -> Option<PathBuf> {
    joinwhy::is_kept(said).then(|| LAST.lock().unwrap_or_else(|e| e.into_inner()).clone())?
}

// ---------- the list ----------

/// one clip: where it lies now, and its place inside the clips folder ("CS2/CS2 2026-12-30 01-00-00 (Echo).mp4")
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Kept {
    at: PathBuf,
    rel: String,
}

static LIST: Mutex<()> = Mutex::new(());

struct Shelf {
    list: PathBuf,
    dir: PathBuf,
}

impl Shelf {
    fn mine() -> Shelf {
        let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        // not next to the settings: that folder can travel with a Windows account, and videos are big
        let base = if cfg!(windows) { env("LOCALAPPDATA") } else { env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share"))) };
        Shelf { list: app_dir().join("kept-clips.json"), dir: base.map_or_else(app_dir, |b| b.join("EchoClip")).join("Kept clips") } // English for everybody
    }

    /// An error is not an empty list: only the list keeps a clip without a name from the clean-up
    fn read(&self) -> std::io::Result<Vec<Kept>> {
        match fs::read(&self.list) {
            Ok(t) => serde_json::from_slice(&t).map_err(|e| std::io::Error::new(ErrorKind::InvalidData, e)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(vec![]),
            Err(e) => Err(e),
        }
    }

    fn damaged(&self) -> PathBuf {
        self.list.with_extension("damaged.json")
    }

    /// To change it. One that can't be understood is put aside, and from then on no finished-looking file is cleaned up here (`whole`)
    fn open(&self) -> std::io::Result<Vec<Kept>> {
        match self.read() {
            Err(e) if e.kind() == ErrorKind::InvalidData => {
                log_line("kept: the list was damaged - put aside, a new one begins");
                fs::rename(&self.list, self.damaged()).map(|_| vec![])
            }
            r => r,
        }
    }

    fn write(&self, v: &[Kept]) -> std::io::Result<()> {
        if v.is_empty() {
            return if self.list.exists() { fs::remove_file(&self.list) } else { Ok(()) };
        }
        let tmp = self.list.with_extension("json.tmp");
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&serde_json::to_vec(v)?)?;
        f.sync_all()?; // on the disk before it takes the old one's place: a power cut must not leave an empty list
        drop(f);
        rename_waiting(&tmp, &self.list)
    }

    fn add(&self, at: &Path, rel: &str) -> std::io::Result<()> {
        let _one = LIST.lock().unwrap_or_else(|e| e.into_inner());
        let mut v = self.open()?;
        v.push(Kept { at: at.into(), rel: rel.into() });
        self.write(&v)
    }

    /// The list, and a clip in Echo's folder that isn't on it: Echo ended between the two steps of `keep`
    fn all(&self) -> std::io::Result<Vec<Kept>> {
        let mut v = self.open()?;
        v.retain(|k| !k.at.starts_with(&self.dir) || k.at.exists()); // somebody took it from here
        for p in fs::read_dir(&self.dir).into_iter().flatten().flatten().map(|e| e.path()) {
            if p.extension().is_some_and(|x| x == "mp4") && !v.iter().any(|k| k.at == p) {
                let rel = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                v.push(Kept { at: p, rel });
            }
        }
        Ok(v)
    }

    /// Is a file with this name a whole clip that waits for its name? With a list that can't be read, every one may be
    fn whole(&self) -> impl Fn(&std::ffi::OsStr) -> bool {
        let list = self.read().ok().filter(|_| !self.damaged().exists());
        move |n| match &list {
            Some(v) => v.iter().any(|k| k.at.file_name() == Some(n)),
            None => n.to_string_lossy().to_lowercase().ends_with(".saving.tmp"),
        }
    }

    /// Half files in Echo's folder from before `old`: Echo or the PC ended in the middle of a save. They count towards `MOST`
    fn sweep(&self, old: SystemTime) {
        let whole = self.whole();
        for e in fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let n = e.file_name();
            if n.to_string_lossy().ends_with(".saving.tmp") && !whole(&n) && modified(&e.path()).is_some_and(|t| t < old) {
                let _ = fs::remove_file(e.path());
            }
        }
    }

    /// Where a clip of about `need` bytes is written, None = no room for it
    fn place(&self, name: &std::ffi::OsStr, need: u64, free: impl FnOnce(&Path) -> Option<u64>) -> Option<PathBuf> {
        fs::create_dir_all(&self.dir).ok()?;
        let used: u64 = fs::read_dir(&self.dir).ok()?.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum();
        if used + need > MOST || free(&self.dir)? < need + LEFT_FREE {
            return None;
        }
        // one that is there can be a whole clip that waits, and ffmpeg writes over what it finds
        let at = self.dir.join(name);
        std::iter::once(at.with_extension("saving.tmp")).chain((2..100).map(|k| at.with_extension(format!("{k}.saving.tmp")))).find(|p| !p.exists())
    }

    /// The finished file gets its name in Echo's folder and goes on the list
    fn keep(&self, tmp: &Path, rel: &str) -> std::io::Result<PathBuf> {
        let name = Path::new(rel).file_name().unwrap_or_default();
        let at = save::free_name(self.dir.join(name));
        if let Err(e) = rename_waiting(tmp, &at) {
            log_line(&format!("kept: no name for it yet ({e})"));
            return self.add(tmp, rel).map(|_| tmp.into());
        }
        if let Err(e) = self.add(&at, rel) {
            log_line(&format!("kept: the list couldn't be written ({e}) - the clip goes into the clips folder itself later"));
        }
        Ok(at)
    }

    /// Moves what waits into `clips`. How many got there.
    fn bring(&self, clips: &Path) -> usize {
        let _one = LIST.lock().unwrap_or_else(|e| e.into_inner());
        let mut all = self.all().unwrap_or_else(|e| {
            log_line(&format!("kept: the list can't be read ({e})"));
            vec![]
        });
        if all.is_empty() {
            return 0;
        }
        // Those in Echo's own folder first. One that lies in a closed folder may not leave it either, and must not hold up the others
        all.sort_by_key(|k| !k.at.starts_with(&self.dir));
        let (mut moved, mut rest, mut no) = (0, vec![], None);
        for k in all {
            if no.is_some() {
                rest.push(k);
                continue;
            }
            match over(&k, clips) {
                Ok(true) => moved += 1,
                Ok(false) => {} // gone: somebody took it or deleted it
                Err(e) => {
                    log_line(&format!("kept: a clip stays where it is for now (error {})", e.raw_os_error().unwrap_or(0)));
                    if refused(&e, clips) {
                        no = Some(k);
                    } else {
                        rest.push(k);
                    }
                }
            }
        }
        rest.extend(no); // at the end: the next round begins with another one
        if let Err(e) = self.write(&rest) {
            log_line(&format!("kept: the list couldn't be written ({e})")); // what is gone from its place is left out next time
        }
        if moved > 0 {
            log_line(&format!("kept: {moved} clip(s) moved into the clips folder, {} left", rest.len()));
            set_blocked("");
        }
        moved
    }
}

/// One clip to its place. false = it isn't there any more. Never over a file that exists.
fn over(k: &Kept, clips: &Path) -> std::io::Result<bool> {
    if !k.at.exists() {
        // With its whole folder: a drive that is away now. On Linux its place is still there then, and empty
        let others = k.at.parent().and_then(|d| fs::read_dir(d).ok()).is_some_and(|mut d| d.next().is_some());
        return if others { Ok(false) } else { Err(ErrorKind::NotFound.into()) };
    }
    let rel = Path::new(&k.rel);
    if !rel.components().all(|c| matches!(c, std::path::Component::Normal(_))) {
        return Err(ErrorKind::InvalidInput.into());
    }
    let to = clips.join(rel);
    fs::create_dir_all(to.parent().unwrap_or(clips))?;
    let to = save::free_name(to);
    match fs::rename(&k.at, &to) {
        Err(e) if e.kind() == ErrorKind::CrossesDevices => across(&k.at, &to)?,
        r => r?,
    }
    Ok(true)
}

/// To another drive: a copy under a temporary name first, and the clip here goes last
fn across(from: &Path, to: &Path) -> std::io::Result<()> {
    // may the clip here go at all? Asked before gigabytes are copied for nothing
    match sidewrite::echo_can(from.parent().unwrap_or(from)) {
        Err(e) if e.kind() != ErrorKind::StorageFull => return Err(e), // a full drive lets go of a file all the same
        _ => {}
    }
    let tmp = to.with_extension("saving.tmp");
    let made = fs::copy(from, &tmp).and_then(|n| {
        if n != fs::metadata(from)?.len() || n != fs::metadata(&tmp)?.len() {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        // really on the other drive before the first file goes: somebody may pull it out right after
        fs::File::options().write(true).open(&tmp)?.sync_all()?;
        rename_waiting(&tmp, to)
    });
    if made.is_err() {
        if tmp.exists() {
            let _ = fs::remove_file(&tmp);
        }
        return made;
    }
    // the library sorts by the time of the file
    if let (Some(t), Ok(f)) = (modified(from), fs::File::options().write(true).open(to)) {
        let _ = f.set_modified(t);
    }
    // open in a player: the copy goes again, or each round would leave one more
    fs::remove_file(from).inspect_err(|_| {
        let _ = fs::remove_file(to);
    })
}

// ---------- what a save asks ----------

/// Echo may not write where the clip should go: the file it's written into instead. An error is what the person reads: the clip is lost.
pub(super) fn instead(fin: &Path, pieces: &[(SystemTime, PathBuf)], no: &joinwhy::No, test: bool) -> Result<PathBuf, String> {
    if no.kept.is_none() || test {
        return Err(no.text.clone());
    }
    set_blocked(&no.text);
    let need = pieces.iter().filter_map(|(_, p)| fs::metadata(p).ok()).map(|m| m.len()).sum();
    let at = if OFF.load(Ordering::Relaxed) { None } else { Shelf::mine().place(fin.file_name().unwrap_or_default(), need, free_space) };
    at.ok_or_else(|| {
        log_line("save: the clip couldn't be kept either"); // English for everybody
        no.text.clone()
    })
}

/// The clip is written: its name, the list, and what the person reads
pub(super) fn keep(tmp: &Path, fin: &Path, clips: &str, no: &joinwhy::No) -> String {
    match Shelf::mine().keep(tmp, &inside(clips, fin)) {
        Ok(at) => {
            log_line(&format!("save: kept as {} until Echo may write into the clips folder", at.display()));
            *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(at);
            DUE.store(true, Ordering::Relaxed);
            no.kept.unwrap_or_default().into()
        }
        Err(e) => {
            log_line(&format!("save: the clip couldn't be kept ({e})"));
            no.text.clone()
        }
    }
}

/// A finished clip that couldn't be named stays in the clips folder. true = it's on the list, and the clean-up leaves it alone
pub(super) fn name_later(tmp: &Path, fin: &Path, clips: &str) -> bool {
    let on = !OFF.load(Ordering::Relaxed) && Shelf::mine().add(tmp, &inside(clips, fin)).is_ok();
    DUE.fetch_or(on, Ordering::Relaxed);
    on
}

fn inside(clips: &str, fin: &Path) -> String {
    fin.strip_prefix(clips).map_or_else(|_| fin.file_name().unwrap_or_default().to_os_string(), |r| r.as_os_str().to_os_string()).to_string_lossy().into_owned()
}

/// For the clean-up of the clips folder: is this unfinished-looking file a whole clip?
pub(super) fn whole() -> impl Fn(&std::ffi::OsStr) -> bool {
    Shelf::mine().whole()
}

/// A save just worked, so the folder is open. In a thread of its own: another drive takes time, and the next save must not wait for it
pub(super) fn worked(clips: PathBuf) {
    set_blocked("");
    if !OFF.load(Ordering::Relaxed) && DUE.swap(false, Ordering::Relaxed) {
        let _ = std::thread::Builder::new().spawn(move || Shelf::mine().bring(&clips));
    }
}

impl Recorder {
    /// Clips that wait for the clips folder go there now, if they may. Not into one that is known to be closed: nothing changes there before a
    /// save works, another one is picked or Echo starts again
    pub fn bring_kept(&self) -> usize {
        Shelf::mine().sweep(SystemTime::now() - Duration::from_secs(3600));
        if OFF.load(Ordering::Relaxed) || !blocked().is_empty() { 0 } else { Shelf::mine().bring(&self.clips_dir()) }
    }
}

#[cfg(test)]
#[path = "keptclips_tests.rs"]
mod tests;
