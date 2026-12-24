//! The files of an update on Windows that looks like a restart. The setup puts the new Echo into a folder of its own next to the
//! running one (`update-<pid>`, src-tauri/windows/hooks.nsh "/SWAP="); when everything is there, Echo exchanges the files itself,
//! by renaming: the file in use gets another name (Windows allows that for a program that runs), the new one takes its place.
//! That is over in a moment, and until then not one file of the installed Echo was touched. updrun.rs is the update itself;
//! here are only the files, so all of it is tested without Windows.
//!
//! Never a mix of old and new files: before the first rename I write down what goes where (`update-swap.json`). A rename that
//! fails puts everything back. After a power cut in the middle the next start of Echo reads that list and goes back to the
//! old version, or finishes when Echo itself was already the new one. EchoClip.exe is the last file, so the one that
//! starts is the old one until all others are there. Its own two renames come right after each other, and a cut exactly between
//! them leaves no EchoClip.exe: then the setup has to run once more, and it writes every file.
//! The new version's folder and the list belong together: as long as the list is there, that folder stays (`drop_stage`).
#![cfg_attr(not(windows), allow(dead_code))]

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

/// the new version's folder: this + the number of the Echo that wants it
pub const STAGE: &str = "update-";
/// the setup's last step in that folder: the new version's number, and how many files it wrote
const READY: &str = "ready.txt";
/// the new Echo's first sign, in the same folder: it got as far as waiting for the old one (updrun.rs `wait_for_old`)
pub const HERE: &str = "here.txt";
const NOTE: &str = "update-swap.json";
pub const EXE: &str = "EchoClip.exe";
/// without one of these it's no whole Echo (a virus scanner can take a file away again)
const NEEDED: [&str; 6] = [EXE, "uninstall.exe", "libmpv-2.dll", "tools/ffmpeg.exe", "tools/ffprobe.exe", "tools/rclone.exe"];
/// The dev channel's C runtime. Windows loads these before Echo's first line, so without one of them no start could mend anything.
/// They hardly ever change: the same file in both versions stays where it is.
const RUNTIME: [&str; 3] = ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"];
/// a setup that can do this has it in its version details (hooks.nsh)
const MARK: &str = "EchoSwap1";
/// the new version lies next to the old one for a moment: about 450 MB, and the replay buffer goes on meanwhile
const ROOM: u64 = 1_500_000_000;
/// Below this no setup may start at all. It unpacks about 450 MB into the temp folder while it writes, and empties each file of the
/// installed Echo before it has the new one: on a full drive that left a broken EchoClip.exe
const LEAST: u64 = 800_000_000;
/// Tools Echo runs without. A virus scanner or a company's rules may never let them stay
const TOOLS: [&str; 2] = ["tools/ffprobe.exe", "tools/rclone.exe"];
/// one rename is tried for two seconds: a virus scanner may look at the file just then
const TRIES: u32 = if cfg!(test) { 3 } else { 20 };

/// Does this setup know the new way? An older one (Beta back to Stable, a paused version) doesn't, and would close Echo with
/// nothing on the screen. The version details stand at the front of the file, not packed.
pub fn knows(setup: &Path) -> bool {
    let mut head = Vec::new();
    let read = std::fs::File::open(setup).and_then(|f| f.take(8 << 20).read_to_end(&mut head));
    let mark: Vec<u8> = MARK.encode_utf16().flat_map(u16::to_le_bytes).collect();
    read.is_ok() && head.windows(mark.len()).any(|w| w == mark)
}

/// May this update go the new way? Else why not (for the log), and it goes the way it always did: the setup closes Echo and
/// writes over it. `open` = an exchange before this one couldn't be ended, `free` = bytes free on Echo's drive, 0 = unknown.
pub fn way(knows: bool, off: bool, failed_before: bool, open: bool, crash_loop: bool, free: u64) -> Result<(), &'static str> {
    if !knows {
        Err("the setup is older")
    } else if open {
        // that setup writes every file, so it's over with it
        Err("an exchange before this one isn't over")
    } else if off {
        Err("the server switched the new one off")
    } else if failed_before {
        Err("the new one failed for this version")
    } else if crash_loop {
        // Echo may not live long enough to exchange anything; that setup works on without it
        Err("the last starts ended at once")
    } else if free != 0 && free < ROOM {
        Err("the drive is nearly full")
    } else {
        Ok(())
    }
}

/// Is there room for an update, whichever way? `drives` = bytes free on Echo's drive and on the temp folder's, 0 = unknown.
pub fn fits(drives: [u64; 2]) -> bool {
    drives.iter().all(|&free| free == 0 || free >= LEAST)
}

/// size and the second it was written: a rename keeps both
type Stamp = (u64, u64);

fn stamp(p: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(p).ok().filter(|m| m.is_file())?;
    Some((m.len(), m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs()))
}

#[derive(Clone, Debug, PartialEq)]
struct One {
    /// below Echo's folder, with /
    name: String,
    new: Stamp,
    /// None = this version didn't have it yet
    old: Option<Stamp>,
}

#[derive(Clone, Debug, PartialEq)]
struct Note {
    stage: String,
    /// what the old files' names end with
    tag: String,
    files: Vec<One>,
}

impl Note {
    fn text(&self) -> String {
        let files: Vec<Value> = self.files.iter().map(|f| json!([f.name, f.new, f.old])).collect();
        json!({ "stage": self.stage, "tag": self.tag, "files": files }).to_string()
    }

    fn read(text: &str) -> Option<Note> {
        let v: Value = serde_json::from_str(text).ok()?;
        let stamp = |v: &Value| Some((v.get(0)?.as_u64()?, v.get(1)?.as_u64()?));
        let inside = |s: &str| !s.is_empty() && Path::new(s).components().all(|c| matches!(c, Component::Normal(_)));
        let mut files = Vec::new();
        for f in v["files"].as_array()? {
            let name = f[0].as_str().filter(|s| inside(s))?.to_string();
            files.push(One { name, new: stamp(&f[1])?, old: if f[2].is_null() { None } else { Some(stamp(&f[2])?) } });
        }
        let word = |k: &str| v[k].as_str().filter(|s| inside(s)).map(String::from);
        Some(Note { stage: word("stage")?, tag: word("tag")?, files }).filter(|n| !n.files.is_empty())
    }
}

fn old_of(dir: &Path, name: &str, tag: &str) -> PathBuf {
    dir.join(format!("{name}{tag}"))
}

fn list(at: &Path, below: &str, out: &mut Vec<String>) -> Result<(), String> {
    for e in std::fs::read_dir(at).map_err(|e| e.to_string())? {
        let e = e.map_err(|e| e.to_string())?;
        let name = format!("{below}{}", e.file_name().to_string_lossy());
        let kind = e.file_type().map_err(|e| e.to_string())?;
        if kind.is_dir() {
            list(&e.path(), &format!("{name}/"), out)?;
        } else if kind.is_file() && name != READY && name != HERE {
            out.push(name);
        }
    }
    Ok(())
}

/// The new version is all there: its number, else what is missing
pub fn whole(stage: &Path) -> Result<String, String> {
    let ready = std::fs::read_to_string(stage.join(READY)).map_err(|_| "the setup didn't finish".to_string())?;
    let mut words = ready.split_whitespace();
    let (Some(version), Some(wrote)) = (words.next(), words.next().and_then(|n| n.parse::<usize>().ok())) else {
        return Err("the setup didn't finish".into());
    };
    // a tool the installed Echo doesn't have either is no reason: it never stays on this PC
    let dir = stage.parent().unwrap_or(stage);
    let never: Vec<&str> = TOOLS.into_iter().filter(|n| !stage.join(n).exists() && !dir.join(n).exists()).collect();
    if let Some(n) = NEEDED.iter().find(|n| !never.contains(n) && stamp(&stage.join(n)).is_none_or(|s| s.0 == 0)) {
        return Err(format!("{n} is missing"));
    }
    // the others (Vulkan, the dev channel's C runtime) have no fixed names here: the setup says how many it wrote
    let mut names = Vec::new();
    list(stage, "", &mut names)?;
    if names.len() + never.len() < wrote {
        return Err(format!("{} of {wrote} files are missing", wrote - never.len() - names.len()));
    }
    Ok(version.to_string())
}

/// The setup came to its end, and one of the files Echo can't be without is gone again: a virus scanner took it. Written over the
/// installed one it would be taken there, too, and nothing that runs would be left
pub fn taken(stage: &Path) -> bool {
    stage.join(READY).exists() && NEEDED.iter().filter(|n| !TOOLS.contains(n)).any(|n| stamp(&stage.join(n)).is_none_or(|s| s.0 == 0))
}

/// Everything really on the drive before anything is exchanged (a power cut right after leaves no empty files), and no virus
/// scanner holds one of them any more. `patience` = how long all of them may take.
pub fn settle(stage: &Path, patience: Duration) -> Result<(), String> {
    let mut names = Vec::new();
    list(stage, "", &mut names)?;
    let t = std::time::Instant::now();
    for n in names {
        loop {
            match std::fs::OpenOptions::new().write(true).open(stage.join(&n)).and_then(|f| f.sync_all()) {
                Ok(()) => break,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound || t.elapsed() >= patience => return Err(format!("{n}: {e}")),
                Err(_) => std::thread::sleep(Duration::from_millis(200)),
            }
        }
    }
    Ok(())
}

fn mv(from: &Path, to: &Path) -> Result<(), String> {
    let mut last = String::new();
    for n in 0..TRIES {
        if n > 0 {
            std::thread::sleep(Duration::from_millis(100));
        }
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(e.to_string()),
            Err(e) => last = e.to_string(),
        }
    }
    Err(last)
}

/// The file at `to` goes to `aside` and `from` takes its place, one right after the other. When the second step can't be done
/// yet (a virus scanner looks at the new file), the first is taken back before the next try: `to` is never missing while I wait.
fn change(to: &Path, aside: &Path, from: &Path) -> Result<(), String> {
    for p in [to, aside].iter().filter_map(|p| p.parent()) {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let mut last = String::new();
    // a virus scanner that wants to look at the new file does it now, while the old one is still in its place
    let _ = std::fs::File::open(from).and_then(|mut f| f.read(&mut [0u8; 4096]));
    for n in 0..TRIES {
        if n > 0 {
            std::thread::sleep(Duration::from_millis(100));
        }
        // it isn't there when a cut came between the two steps
        let moved = to.exists();
        if moved {
            if let Err(e) = std::fs::rename(to, aside) {
                last = e.to_string();
                continue;
            }
        }
        let Err(e) = std::fs::rename(from, to) else { return Ok(()) };
        if moved {
            mv(aside, to).map_err(|b| format!("{e}, and the way back: {b}"))?;
        }
        last = e.to_string();
        if e.kind() == std::io::ErrorKind::NotFound {
            break;
        }
    }
    Err(last)
}

/// one file's old version out of the way, the new one in its place
fn forward(dir: &Path, note: &Note, f: &One) -> Result<(), String> {
    let (to, old, new) = (dir.join(&f.name), old_of(dir, &f.name, &note.tag), dir.join(&note.stage).join(&f.name));
    if f.old.is_some() {
        return change(&to, &old, &new);
    }
    if let Some(p) = to.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    mv(&new, &to)
}

/// and back; nothing to do for a file that wasn't exchanged yet
fn backward(dir: &Path, note: &Note, f: &One) -> Result<(), String> {
    let (to, old, new) = (dir.join(&f.name), old_of(dir, &f.name, &note.tag), dir.join(&note.stage).join(&f.name));
    if f.old.is_some() {
        return if old.exists() { change(&to, &new, &old) } else { Ok(()) };
    }
    if new.exists() || !to.exists() {
        return Ok(());
    }
    if let Some(p) = new.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    mv(&to, &new)
}

/// All of them, also when one can't: the first problem is told. Only when EchoClip.exe itself has to stay the new one, the others
/// stay new with it: the next start is one whole version then, too.
fn all_back(dir: &Path, note: &Note) -> Result<(), String> {
    let mut bad = Ok(());
    for f in note.files.iter().rev() {
        if let Err(e) = backward(dir, note, f) {
            bad = bad.and(Err(format!("{}: {e}", f.name)));
            if f.name == EXE {
                break;
            }
        }
    }
    bad
}

/// is an exchange in this folder not over yet?
pub fn open(dir: &Path) -> bool {
    dir.join(NOTE).exists()
}

/// The folder of a new version that isn't used goes - but not while the list is there: a file that couldn't go back is only in
/// order again with both (`repair`). False = it stays.
pub fn drop_stage(dir: &Path, stage: &Path) -> bool {
    if open(dir) {
        return false;
    }
    let _ = std::fs::remove_dir_all(stage);
    true
}

/// The list, open for nobody else on Windows while the files change places: an Echo started in that moment leaves them alone.
fn note_file(dir: &Path, write: bool) -> std::io::Result<std::fs::File> {
    let mut o = std::fs::OpenOptions::new();
    o.read(!write).write(write).create(write).truncate(write);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.share_mode(0);
    }
    o.open(dir.join(NOTE))
}

/// the files have changed places; `keep` or `undo` ends it
pub struct Swap {
    /// the new version's number, from the setup itself
    pub version: String,
    dir: PathBuf,
    note: Note,
    held: std::fs::File,
}

/// the same bytes in both
fn same(a: &Path, b: &Path) -> bool {
    std::fs::read(a).ok().zip(std::fs::read(b).ok()).is_some_and(|(a, b)| a == b)
}

/// The new version from `stage` in place of the one in `dir`. An error = all old files are back where they were. When one isn't, the
/// error says so, the list stays, and `repair` puts it back.
pub fn swap(dir: &Path, stage: &Path, pid: u32) -> Result<Swap, String> {
    if open(dir) {
        return Err("an exchange before this one isn't over".into()); // its list would be gone
    }
    let version = whole(stage)?;
    let mut names = Vec::new();
    list(stage, "", &mut names)?;
    names.retain(|n| !(RUNTIME.contains(&n.as_str()) && same(&dir.join(n), &stage.join(n))));
    names.sort_by_key(|n| (n == EXE, n.clone()));
    let mut files = Vec::new();
    for name in names {
        let new = stamp(&stage.join(&name)).ok_or_else(|| format!("{name} can't be read"))?;
        files.push(One { new, old: stamp(&dir.join(&name)), name });
    }
    let folder = stage.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let note = Note { stage: folder, tag: format!(".{pid}.old"), files };
    for f in &note.files {
        // left by an earlier Echo that had the same number. One that stays would be taken for this version's file on the way back
        let left = old_of(dir, &f.name, &note.tag);
        let _ = std::fs::remove_file(&left);
        if left.exists() {
            return Err(format!("{}{} is still in use", f.name, note.tag));
        }
    }
    let mut held = note_file(dir, true).map_err(|e| e.to_string())?;
    if let Err(e) = held.write_all(note.text().as_bytes()).and_then(|_| held.sync_all()) {
        drop(held);
        let _ = std::fs::remove_file(dir.join(NOTE));
        return Err(e.to_string());
    }
    let done = Swap { version, dir: dir.to_path_buf(), note, held };
    let bad = done.note.files.iter().find_map(|f| forward(dir, &done.note, f).err().map(|e| format!("{}: {e}", f.name)));
    match bad {
        None => Ok(done),
        Some(e) => Err(match done.undo() {
            Ok(()) => e,
            Err(b) => format!("{e}; not all old files are back yet: {b}"),
        }),
    }
}

impl Swap {
    /// the new version runs: this is how it stays
    pub fn keep(self) {
        drop(self.held);
        let _ = std::fs::remove_file(self.dir.join(NOTE));
    }

    /// the old version again. The list stays when a file can't go back, for the next start.
    pub fn undo(self) -> Result<(), String> {
        let r = all_back(&self.dir, &self.note);
        drop(self.held);
        if r.is_ok() {
            let _ = std::fs::remove_file(self.dir.join(NOTE));
        }
        r
    }
}

#[derive(Debug, PartialEq)]
pub enum Fixed {
    /// nothing was left open, or another Echo is at it right now
    Nothing,
    /// all new files were in place already, or are now
    New,
    /// the old version is back
    Old,
    /// the files are others than in the list (a setup ran since): only the list went
    Strange,
}

/// where one file of the list stands
struct At {
    /// the new one is in its place
    new: bool,
    /// it can become the old one again / the new one
    back: bool,
    on: bool,
}

/// None = something else lies there: a setup wrote it since
fn placed(dir: &Path, note: &Note, f: &One) -> Option<At> {
    let to = stamp(&dir.join(&f.name));
    let kept = f.old.is_some() && stamp(&old_of(dir, &f.name, &note.tag)) == f.old;
    let ready = stamp(&dir.join(&note.stage).join(&f.name)) == Some(f.new);
    let new = if kept {
        // moved aside: the new one is there, or a cut came between the two renames
        if to.is_some() && to != Some(f.new) {
            return None;
        }
        to.is_some()
    } else if to == f.old {
        false
    } else if to == Some(f.new) {
        true
    } else {
        return None;
    };
    Some(At { new, back: kept || !new || f.old.is_none(), on: new || ready })
}

/// At Echo's start: an exchange that a power cut or a crash ended in the middle. `back` = this Echo is the old one and
/// tries again to put back what was held before.
pub fn repair(dir: &Path, back: bool) -> Result<Fixed, String> {
    // it can't be opened = it isn't there, or the Echo that exchanges the files right now holds it
    let Ok(mut held) = note_file(dir, false) else { return Ok(Fixed::Nothing) };
    let mut text = String::new();
    let _ = held.read_to_string(&mut text);
    // it was written to the end before the first rename: one that can't be read means nothing was renamed
    let known = Note::read(&text).and_then(|n| Some((n.files.iter().map(|f| placed(dir, &n, f)).collect::<Option<Vec<At>>>()?, n)));
    let r = match known {
        None => Ok(Fixed::Strange),
        Some((at, note)) => {
            // on to the new version when Echo itself is the new one, else back - or the other way, when only that can still be done
            let exe = note.files.iter().zip(&at).any(|(f, a)| f.name == EXE && a.new);
            let (can_back, can_on) = (at.iter().all(|a| a.back), at.iter().all(|a| a.on));
            if can_on && (exe && !back || !can_back) {
                let mut rest = note.files.iter().zip(&at).filter(|(_, a)| !a.new);
                rest.try_for_each(|(f, _)| forward(dir, &note, f).map_err(|e| format!("{}: {e}", f.name))).map(|_| Fixed::New)
            } else if can_back {
                all_back(dir, &note).map(|_| Fixed::Old)
            } else {
                Ok(Fixed::Strange)
            }
        }
    };
    drop(held);
    if r.is_ok() {
        let _ = std::fs::remove_file(dir.join(NOTE));
    }
    r
}

/// the number in "update-<number>"
fn stage_pid(name: &str) -> Option<u32> {
    name.strip_prefix(STAGE).filter(|n| n.bytes().all(|b| b.is_ascii_digit()))?.parse().ok()
}

/// "EchoClip.exe.1234.old" is what `swap` (or the setup, hooks.nsh EchoMoveHeld) left of "EchoClip.exe"; None = somebody else's
fn old_name(name: &str) -> Option<&str> {
    let (real, pid) = name.strip_suffix(".old")?.rsplit_once('.')?;
    (!real.is_empty() && !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit())).then_some(real)
}

/// The files of the version before, and folders of updates that never came to an end. `runs` = is this still a running Echo?
/// What is still in use (another Windows account's Echo from the same folder) stays for the next time. How many went.
/// An old file whose place is empty gets its name back: better the old ffmpeg than none.
pub fn clean(dir: &Path, runs: impl Fn(u32) -> bool) -> usize {
    if open(dir) {
        return 0;
    }
    let mut gone = 0;
    let mut dirs = vec![dir.to_path_buf()];
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())) {
        match stage_pid(&e.file_name().to_string_lossy()) {
            Some(pid) if !runs(pid) => gone += usize::from(std::fs::remove_dir_all(e.path()).is_ok()),
            Some(_) => {}
            None => dirs.push(e.path()),
        }
    }
    for e in dirs.iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(real) = old_name(&name).filter(|_| e.file_type().is_ok_and(|t| t.is_file())).map(|n| e.path().with_file_name(n)) else { continue };
        if !real.exists() {
            let _ = std::fs::rename(e.path(), real);
        } else {
            gone += usize::from(std::fs::remove_file(e.path()).is_ok());
        }
    }
    gone
}

/// What is wrong in Windows' list of programs (winget reads it, too) about the Echo in `dir`, version `mine`: (the folder, the
/// version). The setup writes the new version's folder there for a moment and puts it right at its end, and Echo writes the version
/// once the new one runs: a power cut, an ended setup or a second one started by hand can leave either wrong.
/// `uninstaller` and `shown` = what stands there. The entry of an Echo in another folder is right as it is.
pub fn listed_wrong(uninstaller: &str, shown: &str, dir: &str, mine: &str) -> (bool, bool) {
    let slash = ['\\', '/'];
    let here = |d: &str| d.eq_ignore_ascii_case(dir.trim_end_matches(slash));
    let at = uninstaller.trim_matches('"').rsplit_once(slash).map_or("", |x| x.0);
    let stage = at.rsplit_once(slash).is_some_and(|(above, last)| stage_pid(last).is_some() && here(above));
    (stage, (stage || here(at)) && shown != mine)
}

#[cfg(test)]
mod tests {
    use super::way;

    #[test]
    fn which_way_an_update_goes() {
        let gb = 1_000_000_000;
        assert!(way(true, false, false, false, false, 20 * gb).is_ok() && way(true, false, false, false, false, 0).is_ok(), "0 = the drive didn't say");
        assert!(way(false, false, false, false, false, 20 * gb).is_err(), "an older setup would close Echo without a word");
        assert!(way(true, true, false, false, false, 20 * gb).is_err(), "switched off on the server");
        assert!(way(true, false, true, false, false, 20 * gb).is_err(), "one try per version");
        assert!(way(true, false, false, true, false, 20 * gb).is_err(), "a file that couldn't go back: the setup writes every one");
        assert!(way(true, false, false, false, true, 20 * gb).is_err(), "an Echo that keeps crashing");
        assert!(way(true, false, false, false, false, gb).is_err(), "a full drive");
    }

    #[test]
    fn a_full_drive_stops_both_ways() {
        let gb = 1_000_000_000;
        assert!(super::fits([20 * gb, 20 * gb]) && super::fits([gb, gb]), "enough for the ordinary setup");
        assert!(!super::fits([20 * gb, gb / 2]), "the setup unpacks in the temp folder");
        assert!(!super::fits([gb / 2, 20 * gb]));
        assert!(super::fits([0, 0]) && !super::fits([0, 1]), "0 = the drive didn't say");
    }
}

/// with real folders
#[cfg(test)]
#[path = "updswap_tests.rs"]
mod disk;
