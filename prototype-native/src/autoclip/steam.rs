//! Steam achievements: Steam keeps, per game, when each one was reached, in a small file on this PC.
use super::{now_secs, Event, Hit, Src, Stop};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const EVENTS: &[Event] = &[("auto_steam_ach", "Achievement", true)];

fn files() -> Vec<PathBuf> {
    super::steam_roots().into_iter().filter_map(|r| std::fs::read_dir(r.join("appcache/stats")).ok())
        .flat_map(|d| d.flatten().map(|e| e.path()))
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("UserGameStats_") && n.ends_with(".bin")))
        .collect()
}

pub fn run(stop: Stop) {
    if super::steam_roots().is_empty() {
        super::set_status(Src::Steam, "Steam isn't installed on this PC");
        return;
    }
    super::set_status(Src::Steam, "Ready");
    let mut seen: HashMap<PathBuf, (Option<SystemTime>, BTreeSet<(String, i64)>)> = HashMap::new();
    let mut first = true;
    loop {
        for p in files() {
            let t = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
            if seen.get(&p).is_some_and(|s| s.0 == t) { continue; }
            let now = now_secs();
            let new = read(&p);
            let old = seen.insert(p, (t, new.clone())).map(|s| s.1);
            if first { continue; }
            // a file that is new here holds everything ever reached: only what's from the last minutes counts
            let n = new.iter().filter(|a| old.as_ref().is_none_or(|o| !o.contains(a)) && (now - a.1 as f64).abs() < 120.0).map(|a| a.1).max();
            if let Some(at) = n {
                let at = (at as f64).min(now);
                super::hit(Src::Steam, Hit { key: "auto_steam_ach", label: "Achievement".into(), rank: 1, from: at, at: now, wait: 5.0 });
            }
        }
        first = false;
        if stop.nap(2000) { return; }
    }
}

fn read(p: &Path) -> BTreeSet<(String, i64)> { std::fs::read(p).map(|b| times(&b)).unwrap_or_default() }

/// The AchievementTimes in one of those files (Valve's binary key-values): (which one, when).
fn times(b: &[u8]) -> BTreeSet<(String, i64)> {
    let mut out = BTreeSet::new();
    let mut path: Vec<String> = vec![];
    let mut i = 0;
    let text = |i: &mut usize| -> Option<String> {
        let n = b.get(*i..)?.iter().position(|c| *c == 0)?;
        let s = String::from_utf8_lossy(&b[*i..*i + n]).to_string();
        *i += n + 1;
        Some(s)
    };
    while let Some(&k) = b.get(i) {
        i += 1;
        if k == 8 || k == 11 {
            if path.pop().is_none() { break; }
            continue;
        }
        let Some(name) = text(&mut i) else { break };
        match k {
            0 => {
                if path.len() > 16 { break; }
                path.push(name)
            }
            1 => {
                if text(&mut i).is_none() { break; }
            }
            2 | 3 | 4 | 6 => {
                let Some(v) = b.get(i..i + 4) else { break };
                i += 4;
                if path.last().is_some_and(|p| p == "AchievementTimes") && k == 2 {
                    let t = i32::from_le_bytes(v.try_into().unwrap()) as i64;
                    out.insert((format!("{}/{name}", path[..path.len() - 1].join("/")), t));
                }
            }
            7 | 10 => i += 8,
            _ => break,
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_the_times() {
        let mut b = vec![];
        let sub = |b: &mut Vec<u8>, n: &str| { b.push(0); b.extend(n.bytes()); b.push(0) };
        let int = |b: &mut Vec<u8>, n: &str, v: i32| { b.push(2); b.extend(n.bytes()); b.push(0); b.extend(v.to_le_bytes()) };
        sub(&mut b, "cache");
        int(&mut b, "crc", 7);
        sub(&mut b, "1");
        int(&mut b, "data", 3);
        sub(&mut b, "AchievementTimes");
        int(&mut b, "0", 1700000000);
        int(&mut b, "1", 1700000100);
        b.extend([8, 8, 8, 8]);
        assert_eq!(times(&b), BTreeSet::from([("cache/1/0".to_string(), 1700000000), ("cache/1/1".to_string(), 1700000100)]));
        // cut off in the middle: what's there, no panic
        for n in 0..b.len() { times(&b[..n]); }
    }
    /// Steam's own files on this PC, if there are any: cargo test steam_here -- --ignored --nocapture
    #[test]
    #[ignore]
    fn steam_here() {
        for p in files() { println!("{} {}", p.file_name().unwrap().to_string_lossy().split('_').last().unwrap_or(""), read(&p).len()); }
    }
}
