//! Settings > Cloud > Cloud limit (25 Dec 2026, asked for three times: "kind of like a dash-cam"): over it, the oldest clips go from the cloud.
//! Only clips that are surely this PC's own count and go (`Own`): the cloud may hold another PC's clips and favourites, and this PC doesn't
//! know them. One that is only in the cloud goes only when its file here went by itself ("Free up space after uploading", the Storage limit,
//! "delete after N days"): somebody who took it off this PC by hand wants the cloud's copy. Never a favourite, a clip with a share link, one
//! that goes up right now or is open in the editor, or one of the last day. No answer from the cloud or the account, or a list of favourites
//! that can't be read = nothing goes. Nor when what stays is over the limit by itself: then every new clip would be gone after a day.
//! Another PC on the same cloud has favourites of its own that this one can't see, so the last copy of a clip only goes while there is no
//! sign of one. The app asks before it stores a limit (lib_set.rs `cloud_limit`), so a stored one has their yes.
use super::*;
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// the server's switch off:cloud_limit
pub static OFF: AtomicBool = AtomicBool::new(false);
/// clips somebody is downloading, or that wait for it ("Download all"): they stay until they are here
pub static WANTED: std::sync::Mutex<BTreeSet<String>> = std::sync::Mutex::new(BTreeSet::new());
const DAY: u64 = 86_400;
/// one round deletes so many at most; the next round goes on
const MOST: usize = 100;

/// What this PC knows about where its cloud clips came from (in cloud.json). What it doesn't know stays in the cloud.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub(super) struct Own {
    /// uploaded from here, and when first (unix s; 1 = made here, sent before this was kept). 0 = it was downloaded: another PC's
    up: BTreeMap<String, u64>,
    /// ... and when last: "Shrink old clips" and Replace send a clip again, which makes it neither new nor this PC's
    last: BTreeMap<String, u64>,
    /// own ones whose file here went by itself
    freed: BTreeSet<String>,
    /// the limit took these; their file is still here
    limited: BTreeSet<String>,
    /// the limit (GB) that took them
    limited_at: u32,
    /// when this was first kept: a newer clip in the cloud that isn't noted here comes from another PC
    since: u64,
}
impl Own {
    /// `before` = the cloud had it already
    pub fn sent(&mut self, rel: &str, now: u64, before: bool) {
        let first = self.up.get(rel).copied();
        if self.since == 0 {
            self.since = now;
        }
        self.gone(rel);
        self.last.insert(rel.into(), now.max(1));
        // in the cloud already and never noted: whose it is says the file (`born_here`)
        if let Some(t) = first.or((!before).then_some(now.max(1))) {
            self.up.insert(rel.into(), t);
        }
    }
    /// somebody took it off this PC by hand (it may have gone by itself once and come back with Undo)
    pub fn by_hand(&mut self, rel: &str) {
        self.freed.remove(rel);
    }
    pub fn came_down(&mut self, rel: &str) {
        self.up.entry(rel.into()).or_insert(0);
        self.freed.remove(rel);
    }
    /// its file here went by itself; `born` = `born_here`, asked before that
    pub fn freed(&mut self, rel: &str, born: bool) {
        if self.is_own(rel, || born) {
            self.up.entry(rel.into()).or_insert(1);
            self.freed.insert(rel.into());
        }
    }
    fn drop_it(&mut self, rel: &str) {
        self.up.remove(rel);
        self.last.remove(rel);
        self.freed.remove(rel);
    }
    /// the limit took it from the cloud
    pub fn taken(&mut self, rel: &str, here: bool) {
        self.drop_it(rel);
        if here {
            self.limited.insert(rel.into());
        }
    }
    /// deleted from the cloud by hand
    pub fn gone(&mut self, rel: &str) {
        self.drop_it(rel);
        self.limited.remove(rel);
    }
    pub fn renamed(&mut self, old: &str, new: &str) {
        for m in [&mut self.up, &mut self.last] {
            if let Some(t) = m.remove(old) {
                m.insert(new.into(), t);
            }
        }
        for l in [&mut self.freed, &mut self.limited] {
            if l.remove(old) {
                l.insert(new.into());
            }
        }
    }
    /// The limit was raised or switched off (0): what it took may go up again, the newest first, as far as they fit into `room`.
    /// `clip` = (date, size) of a file that is still here
    fn let_back(&mut self, gb: u32, mut room: u64, clip: impl Fn(&str) -> Option<(u64, u64)>) -> bool {
        if self.limited.is_empty() || (gb > 0 && gb <= self.limited_at) {
            return false;
        }
        self.limited_at = gb;
        let was = self.limited.len();
        let mut list: Vec<(u64, u64, String)> = std::mem::take(&mut self.limited).into_iter().map(|r| { let (t, size) = clip(&r).unwrap_or((0, 0)); (t, size, r) }).collect();
        list.sort_by_key(|c| std::cmp::Reverse(c.0));
        for (_, size, rel) in list {
            if gb > 0 && size > room {
                room = 0; // older ones don't go before it
                self.limited.insert(rel);
            } else {
                room -= size.min(room);
            }
        }
        self.limited.len() != was
    }
    /// isn't uploaded again by itself, unless it's a favourite. Back in the cloud all the same = another PC has it too, and it stays there:
    /// the two would send and delete it for ever
    pub fn over_the_limit(&self, root: &Path) -> impl Fn(&str) -> bool {
        let name = |rel: &str| rel.rsplit('/').next().unwrap_or(rel).to_string();
        // moved to another folder since: nothing in the cloud follows, so only its name says it's the same one
        let moved: HashSet<String> = self.limited.iter().filter(|l| !root.join(l).exists()).map(|l| name(l)).collect();
        let there = self.limited.clone();
        move |rel| there.contains(rel) || moved.contains(&name(rel))
    }
    /// does another PC use this cloud too? The clips say it: one newer than these notes that never went up from here
    fn other_pc(&self, files: &[CloudFile]) -> bool {
        self.since > 0 && files.iter().any(|f| f.modified > self.since && self.up.get(&f.rel).map_or(!f.local, |t| *t == 0))
    }
    fn is_own(&self, rel: &str, born: impl FnOnce() -> bool) -> bool {
        !self.limited.contains(rel) && self.up.get(rel).map_or_else(born, |t| *t > 0)
    }
}
/// Was this file made on this PC? A clip's file is there before its last change; a download is made later and gets the clip's own date.
/// For clips uploaded before `Own` was kept. A drive that doesn't say = no.
pub(super) fn born_here(p: &Path) -> bool {
    fs::metadata(p).is_ok_and(|m| matches!((m.created(), m.modified()), (Ok(c), Ok(t)) if c <= t + Duration::from_secs(5)))
}

/// a clip in the cloud as the limit sees it
#[derive(Clone)]
struct One {
    size: u64,
    /// the clip's own date, or when it was first uploaded if that was later: an old clip sent up by hand isn't the oldest at once
    modified: u64,
    /// ... or last: nothing goes on the day it was sent
    last: u64,
    here: bool,
    stays: bool,
}

/// what a limit would do
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Would {
    pub clips: usize,
    /// ... of them only in the cloud: gone everywhere
    pub only: usize,
    pub bytes: u64,
    /// what this PC's clips use in the cloud now
    pub total: u64,
    /// ... of it favourites and clips with a link
    pub stays: u64,
}

fn staying(list: &[One]) -> u64 {
    list.iter().filter(|c| c.stays).map(|c| c.size).sum()
}

/// which ones go, oldest first, until the rest fits
fn pick(list: &[One], limit: u64, now: u64) -> Vec<usize> {
    let mut total: u64 = list.iter().map(|c| c.size).sum();
    if staying(list) >= limit {
        return vec![]; // it can't be kept: only yesterday's clips would go, one after the other
    }
    let mut order: Vec<usize> = (0..list.len()).filter(|&i| !list[i].stays && list[i].modified > 0 && list[i].modified.max(list[i].last) + DAY < now).collect();
    order.sort_by_key(|&i| list[i].modified);
    order.retain(|&i| {
        let goes = total > limit;
        if goes {
            total -= list[i].size;
        }
        goes
    });
    order
}
fn would(list: &[One], limit: u64, now: u64) -> Would {
    let go = pick(list, limit, now);
    Would {
        clips: go.len(),
        only: go.iter().filter(|&&i| !list[i].here).count(),
        bytes: go.iter().map(|&i| list[i].size).sum(),
        total: list.iter().map(|c| c.size).sum(),
        stays: staying(list),
    }
}

/// held while the limit takes a clip from the cloud, and while one is taken off this PC because the cloud has it (`cloud_remove_local`): each
/// looks at the other's copy first, and both at once would leave none
pub(super) static TAKING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// the clips that stay are over the limit by themselves: how big they are (0 = they aren't). Nothing goes then, and the app says so once
pub static FULL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// how many went since the app last looked
static WENT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub fn take() -> Option<usize> {
    Some(WENT.swap(0, Ordering::Relaxed)).filter(|n| *n > 0)
}

impl Recorder {
    /// this PC's clips among `files`, and what the limit may not touch. None = the favourites can't be read
    fn limit_list(&self, files: &[CloudFile], linked: &HashSet<String>) -> Option<(Vec<String>, Vec<One>)> {
        let favs = self.favorites_sure()?;
        let (root, st) = (self.clips_dir(), self.cloud_state());
        let alone = !st.own.other_pc(files);
        // the same name isn't enough: another PC can have named one of its clips the same
        let same = |f: &CloudFile| fs::metadata(root.join(&f.rel)).is_ok_and(|m| self.same_clip(&st, &f.rel, f.size, m.len()));
        let mine = files.iter().filter(|f| if f.local { st.own.is_own(&f.rel, || born_here(&root.join(&f.rel))) && same(f) } else { alone && st.own.freed.contains(&f.rel) });
        Some(mine.map(|f| {
            let stays = linked.contains(&f.rel) || self.is_held(&f.rel, &f.name, &favs, &root);
            let sent = st.own.up.get(&f.rel).copied().unwrap_or(0);
            let last = st.own.last.get(&f.rel).copied().unwrap_or(0);
            (f.rel.clone(), One { size: f.size, modified: if sent > 1 { sent.max(f.modified) } else { f.modified }, last, here: f.local, stays })
        }).unzip())
    }
    /// a favourite, going up, coming down, or open in the editor
    fn is_held(&self, rel: &str, name: &String, favs: &[String], root: &Path) -> bool {
        let down = clouds::DL_PROGRESS.lock().is_ok_and(|d| d.contains_key(rel)) || WANTED.lock().is_ok_and(|w| w.contains(rel));
        down || favs.contains(name) || up_busy(rel) || autodel::is_edited(&root.join(rel).to_string_lossy())
    }
    /// this PC's copy of `rel` went without anybody asking for it (`born` = `born_here`, asked before that)
    pub(super) fn went_by_itself(&self, rel: &str, born: bool) {
        let _held = super::statelock::hold();
        let mut st = self.cloud_state();
        st.own.freed(rel, born);
        self.save_cloud_state(&st);
    }
    /// the clips with a share link: what this PC knows, and what the account says (a link made on the website)
    fn linked_now(&self) -> Result<HashSet<String>, String> {
        Ok(self.links().into_keys().chain(self.account_links()?).collect())
    }

    /// what `gb` would delete, asked of the cloud now. For the question before it's stored
    pub fn cloud_limit_would(&self, gb: u32) -> Result<Would, String> {
        let files = self.cloud_refresh()?;
        let (_, list) = self.limit_list(&files, &self.linked_now()?).ok_or(autodel::NO_FAVS)?;
        Ok(would(&list, gb as u64 * 1_000_000_000, now_unix()))
    }

    /// every sync, with the list it has just read. true = clips went
    pub(super) fn cloud_limit_keep(&self, gb: u32, files: &[CloudFile]) -> bool {
        let (limit, now) = (gb as u64 * 1_000_000_000, now_unix());
        FULL.store(0, Ordering::Relaxed);
        if OFF.load(Ordering::Relaxed) {
            return false;
        }
        let Some((_, list)) = (if gb > 0 { self.limit_list(files, &HashSet::new()) } else { Some(Default::default()) }) else { return false };
        // a clip that comes down stays only for now: that is no reason to say something
        let full = |l: &[One]| {
            let over = gb > 0 && staying(l) >= limit && WANTED.lock().is_ok_and(|w| w.is_empty());
            FULL.store(if over { staying(l) } else { 0 }, Ordering::Relaxed);
        };
        full(&list);
        if gb == 0 || pick(&list, limit, now).is_empty() {
            let used: u64 = list.iter().map(|c| c.size).sum();
            let root = self.clips_dir();
            let _held = super::statelock::hold();
            let mut st = self.cloud_state();
            if st.own.let_back(gb, limit.saturating_sub(used), |r| fs::metadata(root.join(r)).ok().map(|m| (clouds::local_modified(&root.join(r).to_string_lossy()), m.len()))) {
                self.save_cloud_state(&st);
            }
            return false;
        }
        // something would go: only now the account is asked for its links
        let linked = match self.linked_now() {
            Ok(l) => l,
            Err(e) => {
                log_line(&format!("cloud limit: the share links can't be read, nothing goes ({e})"));
                return false;
            }
        };
        let Some((rels, list)) = self.limit_list(files, &linked) else { return false };
        full(&list);
        let (mut n, mut only) = (0, 0);
        for i in pick(&list, limit, now).into_iter().take(MOST) {
            std::thread::sleep(Duration::from_millis(50)); // somebody freeing up space by hand gets in between
            let _one = TAKING.lock().unwrap_or_else(|e| e.into_inner());
            // a round takes minutes with a slow cloud: a star, an edit, a link or another limit since then counts
            let name = Path::new(&rels[i]).file_stem().unwrap_or_default().to_string_lossy().to_string();
            let Some(favs) = self.favorites_sure() else { break };
            if self.settings().cloud_max_gb != gb || self.links().contains_key(&rels[i]) || self.is_held(&rels[i], &name, &favs, &self.clips_dir()) {
                continue;
            }
            // taken off this PC by hand since the list was read: the cloud's is the only one now
            if list[i].here && !self.clips_dir().join(&rels[i]).exists() && !self.cloud_state().own.freed.contains(&rels[i]) {
                continue;
            }
            if let Err(e) = self.cloud_delete_by(&rels[i], true) {
                log_line(&format!("cloud limit: {} stays: {e}", rels[i]));
                break;
            }
            n += 1;
            only += usize::from(!list[i].here);
        }
        if n > 0 {
            let _held = super::statelock::hold();
            let mut st = self.cloud_state();
            st.own.limited_at = gb;
            self.save_cloud_state(&st);
        }
        if n > 0 {
            log_line(&format!("cloud limit: the {n} oldest clips went from the cloud (limit {gb} GB, {only} of them only there)"));
            WENT.fetch_add(n, Ordering::Relaxed);
        }
        n > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: u64 = 1_766_000_000;

    fn c(size: u64, days: u64) -> One {
        One { size, modified: NOW - days * DAY - 60, last: 0, here: false, stays: false }
    }

    #[test]
    fn the_oldest_go_until_the_rest_fits() {
        let l = [c(30, 5), c(30, 90), c(30, 40), c(30, 2)];
        assert_eq!(pick(&l, 120, NOW), [0usize; 0]);
        assert_eq!(pick(&l, 119, NOW), [1]);
        assert_eq!(pick(&l, 60, NOW), [1, 2]);
        assert_eq!(would(&l, 60, NOW), Would { clips: 2, only: 2, bytes: 60, total: 120, stays: 0 });
    }

    #[test]
    fn favourites_links_and_the_last_day_stay_even_over_the_limit() {
        let fav = One { stays: true, ..c(50, 300) };
        let new = One { modified: NOW - 3600, ..c(50, 0) };
        let undated = One { modified: 0, ..c(50, 0) };
        let here = One { here: true, ..c(10, 3) };
        let again = One { last: NOW - 3600, ..c(50, 200) };
        let l = [fav, new, undated, here, again];
        assert_eq!(pick(&l, 51, NOW), [3]);
        assert_eq!(would(&l, 51, NOW), Would { clips: 1, only: 0, bytes: 10, total: 210, stays: 50 });
        // the favourite fills it by itself: nothing else can make room
        assert_eq!(pick(&l, 50, NOW), [0usize; 0]);
    }

    #[test]
    fn a_newer_clip_that_never_went_up_from_here_is_another_pcs() {
        let f = |rel: &str, modified: u64, local: bool| CloudFile { rel: rel.into(), modified, local, ..Default::default() };
        let mut o = Own::default();
        assert!(!o.other_pc(&[f("a.mp4", NOW, false)]), "nothing noted yet: it can't be told");
        o.sent("mine.mp4", NOW, false);
        o.sent("freed.mp4", NOW, false);
        o.freed("freed.mp4", true);
        // one from before the notes, one that is here and waits for its first note, and the own ones
        let own = [f("old.mp4", NOW - DAY, false), f("here.mp4", NOW + 9, true), f("mine.mp4", NOW + 9, true), f("freed.mp4", NOW + 9, false)];
        assert!(!o.other_pc(&own));
        assert!(o.other_pc(&[f("b.mp4", NOW + 9, false)]));
        o.came_down("c.mp4");
        assert!(o.other_pc(&[f("c.mp4", NOW + 9, true)]), "downloaded here since");
    }

    #[test]
    fn a_clock_that_is_wrong_deletes_nothing_new() {
        // the PC's clock is years behind: every clip looks like it was made later than now
        assert_eq!(pick(&[c(50, 10), c(50, 20)], 1, NOW - 400 * DAY), [0usize; 0]);
    }

    #[test]
    fn only_clips_that_are_surely_from_here_go() {
        let (yes, no) = (|| true, || false);
        let mut o = Own::default();
        assert!(o.is_own("old.mp4", yes) && !o.is_own("old.mp4", no), "sent before this was kept: the file says it");
        o.sent("a.mp4", NOW, false);
        assert!(o.is_own("a.mp4", no));
        o.came_down("b.mp4");
        assert!(!o.is_own("b.mp4", yes), "another PC's");
        o.freed("b.mp4", true);
        assert!(!o.freed.contains("b.mp4"), "... also when its file here went");
        o.freed("a.mp4", false);
        o.freed("old.mp4", true);
        assert!(o.freed.contains("a.mp4") && o.freed.contains("old.mp4"));
        o.renamed("a.mp4", "CS2/a.mp4");
        assert!(o.freed.contains("CS2/a.mp4") && !o.freed.contains("a.mp4") && o.is_own("CS2/a.mp4", no));
        // Shrink or Replace sends another PC's again: still not ours. One that was never noted: the file says it, as before
        o.sent("b.mp4", NOW, true);
        o.sent("c.mp4", NOW, true);
        assert!(!o.is_own("b.mp4", yes) && o.is_own("c.mp4", yes) && !o.is_own("c.mp4", no));
        // ours sent again keeps its place in the row
        o.sent("CS2/a.mp4", NOW + 5 * DAY, true);
        assert_eq!((o.up["CS2/a.mp4"], o.last["CS2/a.mp4"], o.freed.contains("CS2/a.mp4")), (NOW, NOW + 5 * DAY, false));
        // it went by itself, came back with Undo, and then somebody took it off this PC
        o.freed("CS2/a.mp4", false);
        o.by_hand("CS2/a.mp4");
        assert!(!o.freed.contains("CS2/a.mp4"));
        // played or edited again: it came from here all the same
        o.came_down("CS2/a.mp4");
        assert!(o.is_own("CS2/a.mp4", no) && !o.freed.contains("CS2/a.mp4"));
    }

    #[test]
    fn what_the_limit_took_comes_back_only_by_hand_or_as_a_favourite() {
        let mut o = Own::default();
        let root = std::env::temp_dir().join(format!("echo-taken-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.mp4"), b"x").unwrap();
        o.sent("a.mp4", NOW, false);
        o.taken("a.mp4", true);
        let out = o.over_the_limit(&root);
        assert!(out("a.mp4") && !out("CS2/a.mp4") && !out("b.mp4"));
        fs::remove_file(root.join("a.mp4")).unwrap();
        assert!(o.over_the_limit(&root)("CS2/a.mp4"), "sorted into a folder: it isn't sent up as a new one");
        let _ = fs::remove_dir_all(&root);
        assert!(!o.is_own("a.mp4", || true), "it's in the cloud again: another PC sent it, and the two would go round in a circle");
        o.sent("a.mp4", NOW + 9, false);
        assert!(!o.over_the_limit(&root)("a.mp4") && o.is_own("a.mp4", || false));
        o.gone("a.mp4");
        let none = Own { since: NOW, ..Default::default() };
        assert_eq!(o, none);
        o.taken("b.mp4", false);
        assert_eq!(o, none, "nothing left of it anywhere");
    }

    #[test]
    fn a_higher_limit_or_none_lets_them_go_up_again() {
        let took = || Own { limited: ["a", "b", "c"].map(String::from).into(), limited_at: 50, ..Default::default() };
        let clip = |r: &str| Some(match r { "a" => (1, 10), "b" => (3, 10), _ => (2, 10) });
        let left = |gb: u32, room: u64| { let mut o = took(); let some = o.let_back(gb, room, clip); assert_eq!(some, o != Own { limited_at: o.limited_at, ..took() }); o.limited.into_iter().collect::<String>() };
        assert_eq!((left(50, 99), left(25, 99)), ("abc".into(), "abc".into()), "the same limit or a lower one");
        assert_eq!((left(100, 25), left(100, 99)), ("a".into(), String::new()), "the newest first, as far as they fit");
        assert_eq!(left(0, 0), "", "no limit any more");
        // the same limit again changes nothing more
        let mut o = took();
        assert!(o.let_back(100, 25, clip) && !o.let_back(100, 99, clip));
    }

    #[test]
    fn a_download_is_not_taken_for_a_clip_made_here() {
        let p = std::env::temp_dir().join(format!("echo-born-{}.mp4", std::process::id()));
        fs::write(&p, b"x").unwrap();
        if fs::metadata(&p).unwrap().created().is_err() {
            return; // this drive doesn't say
        }
        assert!(born_here(&p));
        fs::File::options().write(true).open(&p).unwrap().set_modified(SystemTime::now() - Duration::from_secs(60)).unwrap(); // the clip's own date
        assert!(!born_here(&p));
        let _ = fs::remove_file(&p);
        assert!(!born_here(&p));
    }

    /// Against a real cloud, a folder on this PC: HOME, XDG_CONFIG_HOME and TMPDIR on a scratch folder with rclone in it, ECHO_LIMIT_CLOUD = an
    /// empty folder there.
    #[test]
    #[ignore]
    fn over_the_limit_the_oldest_go_from_a_real_cloud() {
        let Ok(cloud) = std::env::var("ECHO_LIMIT_CLOUD") else { return };
        let dir = std::env::temp_dir().join("limit-clips");
        fs::create_dir_all(&dir).unwrap();
        let rec = Recorder::new(Settings { clips_dir: dir.to_string_lossy().to_string(), ..Default::default() });
        rec.cloud_connect("folder", "", "", "", &std::collections::HashMap::from([("path".to_string(), cloud)])).unwrap();
        // 400 MB each, made of nothing: a day apart, "g" the oldest
        let clip = |n: &str, days: u64| {
            let p = dir.join(n);
            let f = fs::File::create(&p).unwrap();
            f.set_len(400_000_000).unwrap();
            f.set_modified(SystemTime::now() - Duration::from_secs(days * DAY + 60)).unwrap();
            rec.upload_inner(&p.to_string_lossy(), false, false).unwrap();
        };
        for (i, n) in ["a.mp4", "b.mp4", "c.mp4", "d.mp4", "fav.mp4", "g.mp4", "kept.mp4"].iter().enumerate() {
            clip(n, i as u64);
        }
        let names = || { let mut l: Vec<String> = rec.cloud_refresh().unwrap().into_iter().map(|f| f.rel).collect(); l.sort(); l };
        assert_eq!(rec.cloud_limit_would(1).unwrap().clips, 0, "all of them went up just now");
        // ... on the day they were made
        let mut st = rec.cloud_state();
        let dates: std::collections::HashMap<String, u64> = rec.cloud_refresh().unwrap().into_iter().map(|f| (f.rel, f.modified)).collect();
        st.own.up.iter_mut().chain(&mut st.own.last).for_each(|(rel, t)| *t = dates[rel]);
        rec.save_cloud_state(&st);
        rec.set_favorite("fav", true).unwrap();
        assert!(rec.free_or_later("d.mp4", &dir.join("d.mp4").to_string_lossy())); // "Free up space after uploading"
        // freed by itself, back with Undo, and then by hand: only the cloud's copy is wanted
        assert!(rec.free_or_later("kept.mp4", &dir.join("kept.mp4").to_string_lossy()));
        clip("kept.mp4", 6);
        rec.cloud_remove_local(&dir.join("kept.mp4").to_string_lossy()).unwrap();
        let now_would = || rec.cloud_limit_would(1).unwrap();
        assert_eq!(now_would(), Would { clips: 4, only: 1, bytes: 1_600_000_000, total: 2_400_000_000, stays: 400_000_000 });
        // somebody downloads the only copy again
        WANTED.lock().unwrap().insert("d.mp4".into());
        assert_eq!((now_would().stays, now_would().only), (800_000_000, 0));
        WANTED.lock().unwrap().clear();
        // the same name, but not the same clip
        let long = |n: u64| fs::File::options().write(true).open(dir.join("b.mp4")).unwrap().set_len(n).unwrap();
        let date = fs::metadata(dir.join("b.mp4")).unwrap().modified().unwrap();
        long(300_000_000);
        assert_eq!(now_would().total, 2_000_000_000);
        long(400_000_000);
        fs::File::options().write(true).open(dir.join("b.mp4")).unwrap().set_modified(date).unwrap();
        // favourites that fill it by themselves
        let star = |on: bool| ["a", "b"].iter().for_each(|n| { rec.set_favorite(n, on).unwrap(); });
        star(true);
        let mut s = rec.settings();
        s.cloud_max_gb = 1;
        rec.apply(s);
        assert!(!rec.cloud_limit_keep(1, &rec.cloud_refresh().unwrap()) && FULL.load(Ordering::Relaxed) == 1_200_000_000);
        assert_eq!((now_would().clips, now_would().stays), (0, 1_200_000_000));
        star(false);
        let mut s = rec.settings();
        s.cloud_max_gb = 0;
        rec.apply(s);
        // another PC's, one of them downloaded here
        fs::write(dir.join("x"), b"x").unwrap();
        for n in ["other pc.mp4", "theirs.mp4"] {
            rclone_out(&["copyto", &dir.join("x").to_string_lossy(), &format!("echo:Echo/{n}")]).unwrap();
        }
        names();
        rec.cloud_download("theirs.mp4").unwrap();
        assert_eq!(names(), ["a.mp4", "b.mp4", "c.mp4", "d.mp4", "fav.mp4", "g.mp4", "kept.mp4", "other pc.mp4", "theirs.mp4"]);
        // there is another PC now: what is only in the cloud ("d") may be a favourite there
        assert_eq!(now_would(), Would { clips: 3, only: 0, bytes: 1_200_000_000, total: 2_000_000_000, stays: 400_000_000 });
        assert_eq!(rec.cloud_limit_would(3).unwrap().clips, 0);

        // not the stored limit: nothing goes
        assert!(!rec.cloud_limit_keep(1, &rec.cloud_refresh().unwrap()));
        let store = |gb: u32| { let mut s = rec.settings(); s.cloud_max_gb = gb; rec.apply(s); };
        store(2);
        assert!(!rec.cloud_limit_keep(2, &rec.cloud_refresh().unwrap()), "it fits exactly");
        assert_eq!(names(), ["a.mp4", "b.mp4", "c.mp4", "d.mp4", "fav.mp4", "g.mp4", "kept.mp4", "other pc.mp4", "theirs.mp4"]);
        store(1);
        assert!(rec.cloud_sync(), "through the whole round, as every five minutes");
        let rest = ["a.mp4", "d.mp4", "fav.mp4", "kept.mp4", "other pc.mp4", "theirs.mp4"];
        assert_eq!(names(), rest, "the favourite, the last day, the one kept by hand, the only copies and the other PC's stay");
        assert_eq!(take(), Some(3));
        assert!(!rec.cloud_limit_keep(1, &rec.cloud_refresh().unwrap()), "nothing left that may go");
        // every new clip is uploaded: what went stays out, a star sends it up again
        let mut s = rec.settings();
        (s.cloud_upload, s.cloud_since) = ("all".into(), 1); // also the ones from before the cloud was connected
        rec.apply(s);
        fs::create_dir_all(dir.join("CS2")).unwrap();
        fs::rename(dir.join("c.mp4"), dir.join("CS2/c.mp4")).unwrap();
        rec.cloud_sync();
        assert_eq!(names(), rest, "nor does the next round upload what went, moved or not");
        fs::rename(dir.join("CS2/c.mp4"), dir.join("c.mp4")).unwrap();
        rec.set_favorite("b", true).unwrap();
        rec.cloud_sync();
        assert!(names().contains(&"b.mp4".to_string()));
        store(0);
        rec.cloud_sync();
        assert!(["a", "b", "c", "g"].iter().all(|n| names().contains(&format!("{n}.mp4"))), "no limit: everything goes up again");
        assert!(["a", "b", "c", "fav", "g"].iter().all(|n| dir.join(format!("{n}.mp4")).exists()), "the files on this PC are never touched");
    }

    /// Against Echo Cloud's own server code on this PC (harness.mjs, never the real one): ECHO_CLOUD_API = its address, HOME, XDG_CONFIG_HOME
    /// and TMPDIR on a scratch folder, with a stand-in for rclone in it that lists what that server has.
    #[test]
    #[ignore]
    fn over_the_limit_the_oldest_go_from_echo_cloud() {
        let Ok(api) = std::env::var("ECHO_CLOUD_API") else { return };
        assert!(api.starts_with("http://127.0.0.1:"));
        use std::io::Write;
        let dir = std::env::temp_dir().join("limit-clips");
        fs::create_dir_all(&dir).unwrap();
        let acc = crate::settings::CloudAccount { id: 1, provider: "echocloud".into(), label: "Echo Cloud".into(), root: String::new() };
        let rec = Recorder::new(Settings {
            clips_dir: dir.to_string_lossy().to_string(), cloud: "echocloud".into(), cloud_accounts: vec![acc], ec_token: "tok_harness_test".into(), ec_api: api.clone(), ..Default::default()
        });
        // 250 MB each, made of nothing; "g" the oldest
        for (n, days) in [("new", 0u64), ("b", 1), ("c", 2), ("only", 3), ("fav", 4), ("web", 5), ("g", 6)] {
            let p = dir.join(format!("{n}.mp4"));
            let f = fs::File::create(&p).unwrap();
            (&f).write_all(n.as_bytes()).unwrap(); // two clips with the same bytes are one in Echo Cloud
            f.set_len(250_000_000).unwrap();
            f.set_modified(SystemTime::now() - Duration::from_secs(days * DAY + 60)).unwrap();
            rec.upload_inner(&p.to_string_lossy(), false, false).unwrap();
        }
        let names = || { let mut l: Vec<String> = rec.cloud_refresh().unwrap().into_iter().map(|f| f.rel).collect(); l.sort(); l };
        assert_eq!(names(), ["b.mp4", "c.mp4", "fav.mp4", "g.mp4", "new.mp4", "only.mp4", "web.mp4"]);
        assert_eq!(rec.cloud_limit_would(1).unwrap().clips, 0, "all of them went up just now");
        let mut st = rec.cloud_state();
        let dates: std::collections::HashMap<String, u64> = rec.cloud_refresh().unwrap().into_iter().map(|f| (f.rel, f.modified)).collect();
        st.own.up.iter_mut().chain(&mut st.own.last).for_each(|(rel, t)| *t = dates[rel]);
        rec.save_cloud_state(&st);
        rec.set_favorite("fav", true).unwrap();
        assert!(rec.free_or_later("only.mp4", &dir.join("only.mp4").to_string_lossy()));
        // a link made on the website: only the account knows it
        let state = || crate::net::get_json(&format!("{api}/__state")).unwrap();
        let key = |n: &str| state()["r2"].as_array().unwrap().iter().filter_map(|o| o["key"].as_str().map(String::from)).find(|k| k.ends_with(&format!("/{n}.mp4")));
        let path = key("web").unwrap().split_once("/Echo/").map(|p| format!("Echo/{}", p.1)).unwrap();
        ec_call(&api, "POST", "/share", "tok_harness_test", Some(serde_json::json!({ "path": path }))).unwrap();
        assert!(rec.links().is_empty());
        let would = rec.cloud_limit_would(1).unwrap();
        assert_eq!(would, Would { clips: 3, only: 1, bytes: 750_000_000, total: 1_750_000_000, stays: 500_000_000 });
        let mut s = rec.settings();
        s.cloud_max_gb = 1;
        rec.apply(s);
        rec.cloud_sync();
        assert_eq!(names(), ["b.mp4", "fav.mp4", "new.mp4", "web.mp4"], "the three oldest went, not the favourite nor the one with a link");
        assert_eq!(take(), Some(3));
        println!("on the server: {:?}", state()["r2"].as_array().unwrap().iter().map(|o| format!("{} {}", o["key"], o["size"])).collect::<Vec<_>>());
        assert!(!rec.cloud_limit_keep(1, &rec.cloud_refresh().unwrap()), "nothing left that may go");
        assert!(["new", "b", "c", "fav", "web", "g"].iter().all(|n| dir.join(format!("{n}.mp4")).exists()), "the files on this PC are never touched");
    }
}
