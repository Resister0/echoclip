//! Two or more clouds are read as one list (rclone's "union"), and that list counts as fine as long as a single cloud answers. When one of
//! them didn't, its clips were gone from Echo's own list: cloud-only clips left the library, and the sync uploaded clips a second time
//! that were up already (K7 check, 23 Dec 2026). So when clips are missing that were there before, I ask each cloud by itself.
//!
//! - All answer and none has the clip: it was deleted there, it leaves the list as always.
//! - One doesn't answer: the missing clips stay until it does. Which cloud each was in isn't known, so one that was deleted in another cloud
//!   on that very day stays as long; the clouds that answer are used as always.
//! - One cloud only: rclone's error says it already, nobody is asked twice. And nobody is asked while no clip is missing.

use super::{CloudFile, log_line};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};

/// What the clouds said one by one
#[derive(Default)]
struct Answers {
    /// one gave none
    silent: bool,
    /// the files the others have
    there: HashSet<String>,
}

/// `now` = the common list, `known` = the one from before
pub(super) fn whole(now: Vec<CloudFile>, known: &[CloudFile], accounts: &[crate::settings::CloudAccount]) -> Vec<CloudFile> {
    if accounts.len() < 2 {
        return now;
    }
    merge(now, known, || ask(accounts))
}

fn merge(mut now: Vec<CloudFile>, known: &[CloudFile], ask: impl FnOnce() -> Answers) -> Vec<CloudFile> {
    let have: HashSet<&str> = now.iter().map(|f| f.rel.as_str()).collect();
    let mut gone: Vec<CloudFile> = known.iter().filter(|f| !have.contains(f.rel.as_str())).cloned().collect();
    if gone.is_empty() {
        return now;
    }
    let said = ask();
    if !said.silent {
        gone.retain(|f| said.there.contains(if f.path.is_empty() { &f.rel } else { &f.path }));
    }
    now.extend(gone);
    now
}

fn ask(accounts: &[crate::settings::CloudAccount]) -> Answers {
    static WAS: AtomicBool = AtomicBool::new(false);
    let mut a = Answers::default();
    let mut who = String::new();
    for acc in accounts {
        match super::clouds::rclone_out(&["lsf", "-R", "--files-only", &super::clouds::acc_path(acc, "Echo")]) {
            Ok(list) => a.there.extend(list.lines().map(|l| l.trim_end_matches('\r').to_string())),
            Err(e) if e.contains("not found") => {} // no Echo folder there (yet)
            Err(_) => {
                a.silent = true;
                who = acc.provider.clone();
            }
        }
    }
    if a.silent != WAS.swap(a.silent, Ordering::Relaxed) {
        log_line(&if a.silent { format!("cloud: {who} doesn't answer - its clips stay in the list") } else { "cloud: all clouds answer again".to_string() });
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(l: &[&str]) -> Vec<CloudFile> {
        l.iter().map(|r| CloudFile { rel: r.to_string(), path: format!("2026/12/{r}"), ..Default::default() }).collect()
    }
    fn names(l: &[CloudFile]) -> Vec<&str> {
        l.iter().map(|f| f.rel.as_str()).collect()
    }

    #[test]
    fn a_silent_clouds_clips_stay_in_the_list() {
        let known = files(&["a.mp4", "b.mp4", "c.mp4"]);
        let l = merge(files(&["b.mp4", "new.mp4"]), &known, || Answers { silent: true, ..Default::default() });
        assert_eq!(names(&l), ["b.mp4", "new.mp4", "a.mp4", "c.mp4"], "not uploaded again, still in the library");
    }

    #[test]
    fn a_clip_that_was_deleted_in_the_cloud_goes() {
        let known = files(&["a.mp4", "b.mp4", "c.mp4"]);
        // every cloud answers, and one of them still has c: the common list was cut short
        let there = ["2026/12/b.mp4", "2026/12/c.mp4"].iter().map(|s| s.to_string()).collect();
        let l = merge(files(&["b.mp4"]), &known, || Answers { silent: false, there });
        assert_eq!(names(&l), ["b.mp4", "c.mp4"]);
    }

    #[test]
    fn nobody_is_asked_while_everything_is_there() {
        let known = files(&["a.mp4"]);
        assert_eq!(names(&merge(files(&["a.mp4", "b.mp4"]), &known, || panic!("asked for nothing"))), ["a.mp4", "b.mp4"]);
        assert_eq!(names(&whole(files(&["b.mp4"]), &known, &[])), ["b.mp4"], "one cloud: its own error says it");
    }
}
