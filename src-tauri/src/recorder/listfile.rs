//! The cloud's list (cloud.json) and the share links (links.json) are read, changed and saved again, and every reader and saver goes
//! through here. A file that couldn't be read at that moment, because a sync program held it or a power cut had damaged it, counted as
//! empty, and the next change saved the empty list: clips removed from this PC came back, clips deleted from the cloud went up again, and
//! links could no longer be stopped (K7 check, 23 Dec 2026).
//!
//! Now:
//! - no file is an empty list, as always;
//! - one that is held gets about a second. Then the reader is shown the copy from before (`.bak`), and a change made in the same breath
//!   isn't saved: it would write over the good list;
//! - one that is damaged is put aside as `<name>.damaged-<time>` and the copy takes its place, or an empty list when there is none. It
//!   would refuse every change for ever otherwise.
//!
//! The copy is made while saving, at most every ten minutes.

use super::wholefile::write_patient;
use super::{log_line, now_unix};
use serde::de::DeserializeOwned;
use std::cell::RefCell;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const TRIES: u32 = 7;
const WAIT: Duration = Duration::from_millis(150);
const COPY_AGE: Duration = Duration::from_secs(600);

thread_local! {
    /// the lists this thread couldn't read when it last asked: what it saves next may be built on nothing
    static UNSURE: RefCell<HashSet<PathBuf>> = RefCell::default();
}

fn copy_of(p: &Path) -> PathBuf {
    p.with_extension("json.bak")
}

enum Got<T> {
    List(T),
    Nothing,
    Held(std::io::Error),
    Damaged,
}

fn look<T: DeserializeOwned>(p: &Path) -> Got<T> {
    match fs::read(p) {
        Ok(b) => serde_json::from_slice(&b).map_or(Got::Damaged, Got::List),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Got::Nothing,
        Err(e) => Got::Held(e),
    }
}

/// a second for a program that holds it, or that is just writing it in place
fn patiently<T: DeserializeOwned>(p: &Path) -> Got<T> {
    for _ in 1..TRIES {
        let got = look(p);
        if matches!(got, Got::List(_) | Got::Nothing) {
            return got;
        }
        std::thread::sleep(WAIT);
    }
    look(p)
}

pub(super) fn read<T: DeserializeOwned + Default>(p: &Path) -> T {
    let sure = |yes: bool| UNSURE.with_borrow_mut(|u| if yes { u.remove(p); } else { u.insert(p.to_path_buf()); });
    let mut got = patiently(p);
    if matches!(got, Got::Damaged) {
        // one thread at a time puts it right, and nobody saves meanwhile
        let _one = super::statelock::hold();
        got = look(p);
        if matches!(got, Got::Damaged) && mend::<T>(p) {
            got = look(p);
        }
    }
    let name = p.file_name().unwrap_or_default().to_string_lossy();
    match got {
        Got::List(l) => {
            sure(true);
            l
        }
        Got::Nothing => {
            sure(true);
            T::default()
        }
        Got::Held(e) => {
            sure(false);
            log_line(&format!("{name} can't be read right now ({e}) - nothing is changed in it until it can"));
            before(p).unwrap_or_default()
        }
        Got::Damaged => {
            sure(false);
            before(p).unwrap_or_default()
        }
    }
}

fn before<T: DeserializeOwned>(p: &Path) -> Option<T> {
    match look(&copy_of(p)) {
        Got::List(l) => Some(l),
        _ => None,
    }
}

/// The damaged file is kept aside, the copy or nothing takes its place. false = it stays where it is for now
fn mend<T: DeserializeOwned>(p: &Path) -> bool {
    let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let aside = p.with_file_name(format!("{name}.damaged-{}", now_unix()));
    let copy = before::<T>(p).and_then(|_| fs::read_to_string(copy_of(p)).ok());
    let done = match &copy {
        Some(text) => fs::copy(p, &aside).is_ok() && write_patient(p, text).is_ok(),
        None => fs::rename(p, &aside).is_ok(),
    };
    log_line(&format!("{name} was damaged - {}", match (done, copy.is_some()) {
        (true, true) => "put aside, the copy from before is used", // English for everybody
        (true, false) => "put aside, it starts empty", // English for everybody
        _ => "it can't be put aside right now", // English for everybody
    }));
    done
}

/// Saves the list, unless the one this change was made to couldn't be read
pub(super) fn save(p: &Path, text: &str) {
    if UNSURE.with_borrow(|u| u.contains(p)) {
        log_line(&format!("{}: a change isn't saved, the list couldn't be read before it", p.file_name().unwrap_or_default().to_string_lossy()));
        return;
    }
    if let Some(d) = p.parent() {
        let _ = fs::create_dir_all(d);
    }
    if write_patient(p, text).is_ok() && old(&copy_of(p)) {
        let _ = fs::write(copy_of(p), text);
    }
}

fn old(copy: &Path) -> bool {
    fs::metadata(copy).and_then(|m| m.modified()).map_or(true, |t| t.elapsed().is_ok_and(|a| a > COPY_AGE))
}

/// Forgets the list for good (signed out)
pub(super) fn remove(p: &Path) {
    let _ = fs::remove_file(p);
    let _ = fs::remove_file(copy_of(p));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("echo-listfile-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }
    fn add(p: &Path, one: &str) {
        let mut l: Vec<String> = read(p);
        l.push(one.into());
        save(p, &serde_json::to_string(&l).unwrap());
    }

    #[test]
    fn a_list_that_isnt_there_is_a_new_one() {
        let d = dir("new");
        let p = d.join("deeper/cloud.json");
        add(&p, "a");
        add(&p, "b");
        assert_eq!(read::<Vec<String>>(&p), ["a", "b"]);
        remove(&p);
        assert!(!p.exists() && !copy_of(&p).exists());
        assert!(read::<Vec<String>>(&p).is_empty());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_damaged_list_is_put_aside_and_the_copy_goes_on() {
        let d = dir("damaged");
        let p = d.join("links.json");
        add(&p, "a");
        fs::write(&p, "[\"a\", \"b").unwrap();
        add(&p, "c");
        assert_eq!(read::<Vec<String>>(&p), ["a", "c"]);
        // no copy either: it starts empty, and what could be read of the old one is kept
        remove(&p);
        fs::write(&p, [0u8; 40]).unwrap();
        add(&p, "d");
        assert_eq!(read::<Vec<String>>(&p), ["d"]);
        assert!(fs::read_dir(&d).unwrap().flatten().any(|f| f.file_name().to_string_lossy().starts_with("links.json.damaged-")));
        let _ = fs::remove_dir_all(&d);
    }

    /// a folder in the file's place can't be read as a file and isn't "not there", like one another program holds
    #[test]
    fn a_change_to_a_list_that_cant_be_read_isnt_saved() {
        let d = dir("held");
        let p = d.join("cloud.json");
        add(&p, "a");
        let kept = d.join("kept");
        fs::rename(&p, &kept).unwrap();
        fs::create_dir(&p).unwrap();
        let mut l: Vec<String> = read(&p);
        assert_eq!(l, ["a"], "shown: the copy from before");
        l.push("b".into());
        fs::remove_dir(&p).unwrap();
        fs::rename(&kept, &p).unwrap();
        save(&p, &serde_json::to_string(&l).unwrap());
        assert_eq!(fs::read_to_string(&p).unwrap(), "[\"a\"]", "let go of in between: still the old list");
        add(&p, "c");
        assert_eq!(read::<Vec<String>>(&p), ["a", "c"], "and the next change is fine");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn nobody_reads_or_writes_the_two_lists_by_himself() {
        for (name, text) in [("clouds.rs", include_str!("clouds.rs")), ("shares.rs", include_str!("shares.rs")), ("cloudsave.rs", include_str!("../cloudsave.rs"))] {
            for l in text.lines().filter(|l| l.contains("\"cloud.json\"") || l.contains("\"links.json\"")) {
                assert!(l.contains("listfile::"), "{name}: {l}");
            }
        }
    }
}
