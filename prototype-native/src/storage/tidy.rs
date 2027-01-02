//! The checks behind the Storage window's This PC tab (storage.rs): clips saved twice (same game, their times overlap) with
//! the ones that can go, and very short ones (under 5 seconds). Favourites are never listed.
use crate::library::LibModel;
use crate::AppWindow;
use slint::ComponentHandle;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::UNIX_EPOCH;

struct Item {
    idx: usize,
    end: f64, // saved at (seconds): the time in the clip's name, else the file time
    /// `end` is the real save time (Echo's "<Game> YYYY-MM-DD HH-MM-SS" name). Copied-in or renamed clips only have the
    /// file time, which is when they were copied: those only count as saved twice when they are exact copies.
    saved: bool,
    dur: f64,
    size: u64,
    game: String,
    /// file name without extension (an edit is known by its name)
    name: String,
}

/// the lists (clip ids). A clip shows in one of them only.
struct Sorted {
    groups: Vec<Vec<usize>>,
    /// per group: the clips that can go (only those the kept clip really covers)
    ticks: Vec<Vec<usize>>,
    short: Vec<usize>,
}

fn sort_out(items: &[Item]) -> Sorted {
    let (groups, short) = sort_dups(items);
    let by: HashMap<usize, &Item> = items.iter().map(|i| (i.idx, i)).collect();
    let ticks = groups.iter().map(|g| keep_of(&g.iter().filter_map(|i| by.get(i).copied()).collect::<Vec<_>>()).1).collect();
    Sorted { groups, ticks, short }
}

/// (11 Nov 2026; before that the latest was always kept): two clips of
/// about the same length (within 25 %) = the hotkey pressed twice -> keep the LATEST (it holds the last seconds that may
/// matter). Different lengths (30 s + 3 min hotkeys) -> the short one lies inside the long one: keep the LONGEST -
/// keeping the latest short clip threw minutes of footage away.
fn similar(a: f64, b: f64) -> bool {
    a.min(b) >= 0.75 * a.max(b)
}

/// a group's clip to keep, and the ones that can go
fn keep_of(g: &[&Item]) -> (usize, Vec<usize>) {
    let Some(first) = g.first() else { return (usize::MAX, vec![]) };
    let latest = g.iter().fold(*first, |a, b| if b.end >= a.end { *b } else { a });
    let longest = g.iter().fold(*first, |a, b| if b.dur > a.dur { *b } else { a });
    let k = if similar(latest.dur, longest.dur) { latest } else { longest };
    // groups chain (each clip is compared with the one before): tick only what the KEPT clip covers - a 30-s clip that
    // reaches 8 s past the kept 3-min one stays unticked
    let ticks = g.iter().filter(|m| m.idx != k.idx && covers(k, m)).map(|m| m.idx).collect();
    (k.idx, ticks)
}

/// `a` holds `b`'s footage: about the same length and more than half overlaps, or `b` is shorter and 90 %+ inside `a`
fn covers(a: &Item, b: &Item) -> bool {
    let ov = a.end.min(b.end) - (a.end - a.dur).max(b.end - b.dur);
    let need = if similar(a.dur, b.dur) { 0.5 } else { 0.9 };
    ov > need * a.dur.min(b.dur)
}

/// the saved twice groups and the very short clips (clip ids)
fn sort_dups(items: &[Item]) -> (Vec<Vec<usize>>, Vec<usize>) {
    let mut games: HashMap<String, Vec<&Item>> = HashMap::new();
    // an edit is made from a clip, not saved by the hotkey
    for i in items.iter().filter(|i| i.dur > 0.0 && i.saved && crate::cleanup::edit_base(&i.name).is_none()) {
        games.entry(i.game.to_lowercase()).or_default().push(i);
    }
    let mut groups: Vec<Vec<usize>> = vec![];
    let mut keys: Vec<&String> = games.keys().collect();
    keys.sort();
    for k in keys {
        let mut g = games[k].clone();
        g.sort_by(|a, b| a.end.partial_cmp(&b.end).unwrap_or(std::cmp::Ordering::Equal));
        let mut cur: Vec<&Item> = vec![];
        for a in g {
            if let Some(prev) = cur.last() {
                // a clip covers [saved - length, saved]
                let (s1, s2) = (prev.end - prev.dur, a.end - a.dur);
                let ov = prev.end.min(a.end) - s1.max(s2);
                //: same-ish lengths = more than half overlaps (pressed twice); different lengths only when the
                // short clip lies (90 %+) inside the long one
                let need = if similar(prev.dur, a.dur) { 0.5 } else { 0.9 };
                if ov > need * prev.dur.min(a.dur) {
                    cur.push(a);
                    continue;
                }
            }
            if cur.len() > 1 {
                groups.push(cur.iter().map(|i| i.idx).collect());
            }
            cur = vec![a];
        }
        if cur.len() > 1 {
            groups.push(cur.iter().map(|i| i.idx).collect());
        }
    }
    // 30 Nov 2026: clips without a save time in their name: 8 clips copied in within a minute all "overlapped" and
    // were ticked for deleting. Only exact copies (same folder, same size, same length) count for those.
    let mut copies: HashMap<(String, u64), Vec<&Item>> = HashMap::new();
    for i in items.iter().filter(|i| i.dur > 0.0 && i.size > 0 && !i.saved && crate::cleanup::edit_base(&i.name).is_none()) {
        copies.entry((i.game.to_lowercase(), i.size)).or_default().push(i);
    }
    let mut keys: Vec<&(String, u64)> = copies.keys().collect();
    keys.sort();
    for k in keys {
        let g = &copies[k];
        if g.len() > 1 && g.iter().all(|i| (i.dur - g[0].dur).abs() < 0.5) {
            let mut g = g.clone();
            g.sort_by(|a, b| a.end.partial_cmp(&b.end).unwrap_or(std::cmp::Ordering::Equal));
            groups.push(g.iter().map(|i| i.idx).collect());
        }
    }
    let in_dup: std::collections::HashSet<usize> = groups.iter().flatten().cloned().collect();
    let short: Vec<usize> = items.iter().filter(|i| i.dur > 0.0 && i.dur < 5.0 && !in_dup.contains(&i.idx)).map(|i| i.idx).collect();
    (groups, short)
}

/// Echo's clip name "<Game> YYYY-MM-DD HH-MM-SS" (an old " (Echo)" after it is fine): the game and the save time in
/// seconds. Local time read as if it were UTC - only compared with other names, so that doesn't matter.
fn name_time(name: &str) -> Option<(String, f64)> {
    let b = name.as_bytes();
    let shape = "dddd-dd-dd dd-dd-dd";
    (0..b.len().checked_sub(shape.len())? + 1).rev().find_map(|at| {
        let w = &b[at..at + shape.len()];
        let fits = shape.bytes().zip(w).all(|(s, &c)| if s == b'd' { c.is_ascii_digit() } else { c == s });
        if !fits || (at > 0 && b[at - 1] != b' ') {
            return None;
        }
        let n = |from: usize, len: usize| std::str::from_utf8(&w[from..from + len]).ok()?.parse::<u32>().ok();
        let t = chrono::NaiveDate::from_ymd_opt(n(0, 4)? as i32, n(5, 2)?, n(8, 2)?)?.and_hms_opt(n(11, 2)?, n(14, 2)?, n(17, 2)?)?;
        Some((name[..at].trim().to_string(), t.and_utc().timestamp() as f64))
    })
}

pub fn probe_dur(ff: &Option<PathBuf>, p: &std::path::Path) -> Option<f64> {
    let ff = ff.as_ref()?;
    let mut c = std::process::Command::new(crate::edrender::ffprobe(ff));
    c.args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"]).arg(p);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let o = c.output().ok()?;
    String::from_utf8_lossy(&o.stdout).trim().parse().ok().filter(|d: &f64| *d > 0.0)
}

thread_local! {
    static DURS: std::cell::RefCell<HashMap<PathBuf, f64>> = std::cell::RefCell::new(HashMap::new());
}

/// what the checks found (clip ids)
pub struct Checks {
    /// every clip of every "saved twice" group, and the ones that can go (the kept one never)
    pub twice: Vec<usize>,
    pub twice_tick: Vec<usize>,
    pub twice_groups: usize,
    pub short: Vec<usize>,
    pub durs: HashMap<usize, f64>,
}

pub fn checks(a: &AppWindow, lib: &LibModel, done: impl FnOnce(&AppWindow, Checks) + Send + 'static) {
    analyse(lib, a.as_weak(), move |a, s, durs| {
        let twice_tick = s.ticks.into_iter().flatten().collect();
        done(a, Checks { twice_groups: s.groups.len(), twice: s.groups.into_iter().flatten().collect(), twice_tick, short: s.short, durs });
    });
}

/// the clips (favourites left out) sorted into the lists on a thread; durations without Echo's .dur are read
/// with ffprobe once and remembered
fn analyse(lib: &LibModel, w: slint::Weak<AppWindow>, done: impl FnOnce(&AppWindow, Sorted, HashMap<usize, f64>) + Send + 'static) {
    let favs = lib.favs.borrow().clone();
    let known: HashMap<PathBuf, f64> = DURS.with(|d| d.borrow().clone());
    let list: Vec<(Item, PathBuf, Option<f64>)> = (0..lib.len())
        .map(|i| (i, lib.clip(i)))
        // (a clip that's only in the cloud takes no space here)
        .filter(|(_, c)| !c.gone.get() && c.cloud.is_none() && !favs.contains(&c.name))
        .map(|(i, c)| {
            let stamp = name_time(&c.name);
            let end = stamp.as_ref().map(|s| s.1).unwrap_or_else(|| c.mtime.duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0));
            // the game in the name too: a "Mixed" folder holds clips of different games
            let game = match &stamp {
                Some((g, _)) => format!("{}/{}", c.game, g),
                None => c.game.clone(),
            };
            let dur = c.dur.or_else(|| known.get(&c.path).copied());
            (Item { idx: i, end, saved: stamp.is_some(), dur: 0.0, size: c.size, game, name: c.name.clone() }, c.path.clone(), dur)
        })
        .collect();
    std::thread::spawn(move || {
        let ff = crate::sheets::ffmpeg();
        let mut found: Vec<(PathBuf, f64)> = vec![];
        let items: Vec<Item> = list
            .into_iter()
            .map(|(mut it, p, dur)| {
                let dur = dur.or_else(|| {
                    let d = probe_dur(&ff, &p);
                    if let Some(d) = d {
                        found.push((p.clone(), d));
                    }
                    d
                });
                it.dur = dur.unwrap_or(0.0);
                it
            })
            .collect();
        let sorted = sort_out(&items);
        let durs: HashMap<usize, f64> = items.iter().map(|i| (i.idx, i.dur)).collect();
        let _ = w.upgrade_in_event_loop(move |a| {
            DURS.with(|d| d.borrow_mut().extend(found));
            done(&a, sorted, durs);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn it(idx: usize, end: f64, dur: f64) -> Item {
        Item { idx, end, saved: true, dur, size: 1_000_000, game: "GameX".into(), name: format!("c{idx}") }
    }

    /// 30 Nov 2026: 8 clips copied in within a minute (no time in their names) were one "saved twice" group; now only
    /// the exact copy (same size, same length) is
    #[test]
    fn copied_in_clips_only_group_exact_copies() {
        let mut items: Vec<Item> = (0..8).map(|i| Item { saved: false, size: 170_000_000 + i as u64, ..it(i, 1000.0 + 8.0 * i as f64, 185.0) }).collect();
        items[4].size = items[2].size;
        let (groups, _) = sort_dups(&items);
        assert_eq!(groups, vec![vec![2, 4]]);
    }

    /// an edit (its file time = when it was edited) isn't a double save, even when that time falls inside a clip
    #[test]
    fn edits_are_left_out() {
        let mut items = vec![it(0, 1000.0, 182.0), it(1, 850.0, 8.0)];
        items[1].name = "c0 (trim) (trim)".into();
        let (groups, _) = sort_dups(&items);
        assert!(groups.is_empty());
    }

    #[test]
    fn save_time_from_the_name() {
        let (g, t) = name_time("Minecraft 2026-11-05 23-44-34 (Echo)").unwrap();
        assert_eq!(g, "Minecraft");
        let (_, t2) = name_time("Counter-Strike 2 2026-11-05 23-45-04").unwrap();
        assert_eq!(t2 - t, 30.0);
        assert!(name_time("Vice_Clip_25 (1)").is_none());
        assert!(name_time("lmfao local truck").is_none());
    }

    ///: the 3-min hotkey, then the 30-s one 2 s later (93 % of it inside) - keep the 3-min clip, tick the 30-s one
    #[test]
    fn long_then_short_keeps_the_long_one() {
        let items = vec![it(0, 1000.0, 180.0), it(1, 1002.0, 30.0)];
        let (groups, _) = sort_dups(&items);
        assert_eq!(groups, vec![vec![0, 1]]);
        let g: Vec<&Item> = items.iter().collect();
        assert_eq!(keep_of(&g), (0, vec![1]));
    }

    /// the hotkey pressed twice (same length): the latest is kept, as before
    #[test]
    fn pressed_twice_keeps_the_latest() {
        let items = vec![it(0, 1000.0, 30.0), it(1, 1012.0, 30.0)];
        let (groups, _) = sort_dups(&items);
        assert_eq!(groups, vec![vec![0, 1]]);
        let g: Vec<&Item> = items.iter().collect();
        assert_eq!(keep_of(&g), (1, vec![0]));
    }

    /// a short clip only partly inside a long one (< 90 %) isn't a duplicate: both stay
    #[test]
    fn short_sticking_out_is_not_grouped() {
        // long covers [820, 1000]; short covers [980, 1010]: 20 of its 30 s inside = 67 %
        let items = vec![it(0, 1000.0, 180.0), it(1, 1010.0, 30.0)];
        let (groups, _) = sort_dups(&items);
        assert!(groups.is_empty());
    }

    /// a 10-min clip and an 11-s clip that only touch at the end (5 s of it inside) aren't a pair
    #[test]
    fn ten_minutes_and_eleven_seconds_touching_are_not_grouped() {
        let items = vec![it(0, 1000.0, 600.0), it(1, 1006.0, 11.0)];
        let (groups, _) = sort_dups(&items);
        assert!(groups.is_empty());
        // fully inside (saved earlier): grouped, the 10-min clip kept
        let items = vec![it(0, 1000.0, 600.0), it(1, 900.0, 11.0)];
        let (groups, _) = sort_dups(&items);
        assert_eq!(groups, vec![vec![1, 0]]);
        let g: Vec<&Item> = groups[0].iter().map(|&i| &items[i]).collect();
        assert_eq!(keep_of(&g), (0, vec![1])); // the 10-min clip is also the latest
    }

    /// a chain: 3 min, a 30 s inside it, another 30 s 8 s later (joined through the first 30 s) - only the one the
    /// kept 3-min clip covers is ticked; the last one holds footage the 3-min clip doesn't have
    #[test]
    fn chain_ticks_only_what_the_kept_clip_covers() {
        let items = vec![it(0, 1000.0, 180.0), it(1, 1002.0, 30.0), it(2, 1010.0, 30.0)];
        let (groups, _) = sort_dups(&items);
        assert_eq!(groups, vec![vec![0, 1, 2]]);
        let g: Vec<&Item> = items.iter().collect();
        assert_eq!(keep_of(&g), (0, vec![1]));
    }
}
