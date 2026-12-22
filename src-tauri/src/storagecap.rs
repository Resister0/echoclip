//! The Storage limit (Settings > Storage): which clips make room when the clips folder is over it, and what the app
//! tells the player afterwards. Until 7 Dec 2026 the oldest clips went without a word, favourites too - Clean up
//! always kept favourites, the limit didn't. Now: oldest first, never a favourite, never the newest clip; the recorder
//! leaves a report (LAST) that the app turns into "N oldest clips went to the Trash · Undo" and one heads-up when the
//! folder gets close (90 %) or only favourites are left over the limit.
use std::sync::Mutex;

/// one clip as the limit sees it
pub struct Clip {
    pub size: u64,
    pub fav: bool,
}

/// `clips` newest first -> (the indices that go, oldest first; the folder's size afterwards). The newest clip and
/// favourites always stay, even when that leaves the folder over the limit.
pub fn pick(clips: &[Clip], limit: u64) -> (Vec<usize>, u64) {
    let mut total: u64 = clips.iter().map(|c| c.size).sum();
    let mut out = vec![];
    for i in (1..clips.len()).rev() {
        if total <= limit {
            break;
        }
        if clips[i].fav {
            continue;
        }
        total = total.saturating_sub(clips[i].size);
        out.push(i);
    }
    (out, total)
}

/// how full the folder is for the heads-up: 0 = fine, 1 = 90 % of the limit or more, 2 = over it with nothing left
/// that may go (favourites / the newest clip)
pub fn level(total: u64, limit: u64) -> u8 {
    if limit == 0 {
        0
    } else if total > limit {
        2
    } else if total >= limit / 10 * 9 {
        1
    } else {
        0
    }
}

/// what one check did: the clips that went to the Trash (path, name), and the folder's size and limit after it.
/// stuck = clips that had to go but couldn't (no Trash on that drive, the file in use): they stay, nothing is deleted
/// for good (15 Dec 2026), and the app says so instead of "your favourites are over the limit"
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub gone: Vec<(String, String)>,
    pub total: u64,
    pub limit: u64,
    pub stuck: usize,
}

static LAST: Mutex<Option<Report>> = Mutex::new(None);

/// the recorder after a save; a second save before the app looked adds its clips to the first report
pub fn put(r: Report) {
    if let Ok(mut l) = LAST.lock() {
        match l.as_mut() {
            Some(old) => {
                old.gone.extend(r.gone);
                old.total = r.total;
                old.limit = r.limit;
                old.stuck = r.stuck;
            }
            None => *l = Some(r),
        }
    }
}

/// the app, once a save is done
pub fn take() -> Option<Report> {
    LAST.lock().ok().and_then(|mut l| l.take())
}

/// the recorder after a save: `clips` (path, name, size) newest first, `favs` by name, `gb` = the limit (0 = none).
/// Moves the clips that must go with `delete` (the Trash) and leaves the report for the app.
pub fn enforce(clips: Vec<(String, String, u64)>, favs: &[String], gb: u64, delete: impl Fn(&str) -> Result<(), String>, log: impl Fn(&str)) {
    if gb == 0 {
        return;
    }
    let limit = gb * 1_000_000_000;
    let sizes: Vec<Clip> = clips.iter().map(|(_, name, size)| Clip { size: *size, fav: favs.contains(name) }).collect();
    let (out, mut total) = pick(&sizes, limit);
    let (mut gone, mut stuck) = (vec![], 0);
    for i in out {
        let (path, name, size) = &clips[i];
        log(&format!("storage: removing oldest clip {name} (limit {gb} GB)"));
        match delete(path) {
            Ok(()) => gone.push((path.clone(), name.clone())),
            Err(e) => {
                total += size; // still there
                stuck += 1;
                log(&format!("storage: couldn't remove {name}: {e}"));
            }
        }
    }
    put(Report { gone, total, limit, stuck });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(size: u64, fav: bool) -> Clip {
        Clip { size, fav }
    }

    #[test]
    fn the_oldest_clips_go_first_until_the_folder_fits() {
        // newest first: 10 + 20 + 30 + 40 = 100; limit 60 -> only the oldest (40) goes
        let (out, total) = pick(&[c(10, false), c(20, false), c(30, false), c(40, false)], 60);
        assert_eq!(out, vec![3]);
        assert_eq!(total, 60);
        // limit 25 -> 40, 30 and 20 go, the newest (10) stays
        let (out, total) = pick(&[c(10, false), c(20, false), c(30, false), c(40, false)], 25);
        assert_eq!(out, vec![3, 2, 1]);
        assert_eq!(total, 10);
    }

    #[test]
    fn favourites_and_the_newest_clip_always_stay() {
        // the oldest is a favourite: the next oldest goes instead
        let (out, total) = pick(&[c(10, false), c(20, false), c(50, true)], 60);
        assert_eq!(out, vec![1]);
        assert_eq!(total, 60);
        // only favourites and the newest are left: nothing goes, the folder stays over
        let (out, total) = pick(&[c(100, false), c(50, true)], 60);
        assert!(out.is_empty());
        assert_eq!(total, 150);
        assert_eq!(level(total, 60), 2);
    }

    #[test]
    fn the_heads_up_comes_at_ninety_percent() {
        assert_eq!(level(89, 100), 0);
        assert_eq!(level(90, 100), 1);
        assert_eq!(level(100, 100), 1);
        assert_eq!(level(101, 100), 2);
        assert_eq!(level(5_000_000_000_000, 0), 0, "no limit, no heads-up");
    }

    #[test]
    fn a_clip_that_cant_be_removed_still_counts_and_isnt_reported() {
        let _ = take();
        let clips = vec![("new.mp4".into(), "new".into(), 10), ("mid.mp4".into(), "mid".into(), 20), ("old.mp4".into(), "old".into(), 30), ("fav.mp4".into(), "fav".into(), 40)];
        enforce(clips, &["fav".to_string()], 0, |_| Ok(()), |_| {});
        assert!(take().is_none(), "no limit: nothing checked");
        let clips = vec![("new.mp4".into(), "new".into(), 10_000_000_000), ("mid.mp4".into(), "mid".into(), 20_000_000_000), ("old.mp4".into(), "old".into(), 30_000_000_000), ("fav.mp4".into(), "fav".into(), 40_000_000_000)];
        enforce(clips, &["fav".to_string()], 55, |p| if p == "mid.mp4" { Err("in use".into()) } else { Ok(()) }, |_| {});
        let r = take().unwrap();
        assert_eq!(r.gone, vec![("old.mp4".to_string(), "old".to_string())]);
        assert_eq!(r.total, 70_000_000_000, "mid stayed; the favourite stays");
        assert_eq!(level(r.total, r.limit), 2);
        assert_eq!(r.stuck, 1, "the app says a clip couldn't go, not that favourites are over");
    }

    #[test]
    fn two_saves_before_the_app_looks_add_up() {
        let _ = take();
        put(Report { gone: vec![("a.mp4".into(), "a".into())], total: 90, limit: 100, stuck: 0 });
        put(Report { gone: vec![("b.mp4".into(), "b".into())], total: 95, limit: 100, stuck: 0 });
        let r = take().unwrap();
        assert_eq!(r.gone.len(), 2);
        assert_eq!(r.total, 95);
        assert!(take().is_none());
    }
}
