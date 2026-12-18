//! PUBG: Battlegrounds: the match replays it saves on this PC list every knock, kill and death.
use super::{Event, Hit, Src, Stop};
use base64::Engine;
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const EVENTS: &[Event] = &[
    ("auto_pubg_kill", "Kill", true),
    ("auto_pubg_death", "Death", false),
];

fn json_window(content: &str) -> Option<&str> {
    let start = content.find('{')?;
    let end = content.rfind('}')?;
    (end >= start).then(|| &content[start..=end])
}

fn remove_clan_tag(name: &str) -> String {
    let mut s = name.to_string();
    loop {
        let Some(a) = s.find('[') else { break };
        let Some(rel) = s[a + 1..].find(']') else { break };
        s.replace_range(a..=a + 1 + rel, "");
    }
    s.trim().to_string()
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

struct MatchInfo {
    timestamp_ms: i64,
    nick: String,
}

fn parse_match_info(content: &str) -> Option<MatchInfo> {
    let v: Value = serde_json::from_str(json_window(content)?).ok()?;
    let ts = v.get("Timestamp")?;
    let timestamp_ms = ts.as_i64().or_else(|| ts.as_str().and_then(|s| s.trim().parse().ok()))?;
    let nick = v.get("RecordUserNickName")?.as_str()?.to_string();
    Some(MatchInfo { timestamp_ms, nick })
}

#[derive(Default)]
struct EventData {
    instigator: Option<String>,
    victim: Option<String>,
    bdno: bool,
}

fn parse_event(content: &str) -> Option<(EventData, i64)> {
    let v: Value = serde_json::from_str(json_window(content)?).ok()?;
    let raw: String = v.get("data")?.as_str()?.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = base64::engine::general_purpose::STANDARD.decode(raw).ok()?;
    let data: Value = serde_json::from_slice(&bytes).ok()?;
    let text = |k: &str| data.get(k).and_then(|x| x.as_str()).map(String::from);
    let bdno = data.get("bDBNO").and_then(|x| x.as_bool()).unwrap_or(false);
    let time1 = v.get("time1").and_then(|x| x.as_i64()).unwrap_or(0);
    Some((EventData { instigator: text("instigatorName"), victim: text("victimName"), bdno }, time1))
}

/// The hit a replay event stands for. `dbn` = it came from a DBNO file (downs); the flag is for kill files only.
fn classify(dbn: bool, data: &EventData, me: &str) -> Option<(&'static str, &'static str, u32)> {
    if me.is_empty() || (!dbn && data.bdno) {
        return None;
    }
    let victim = remove_clan_tag(data.victim.as_deref()?);
    if victim.is_empty() {
        return None;
    }
    if same(&victim, me) {
        return Some(("auto_pubg_death", "Death", 1));
    }
    let instigator = remove_clan_tag(data.instigator.as_deref()?);
    if !instigator.is_empty() && same(&instigator, me) {
        return Some(("auto_pubg_kill", "Kill", 3));
    }
    None
}

fn process_dir(dir: &Path, info: &MatchInfo) {
    let me = remove_clan_tag(&info.nick);
    if me.is_empty() {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir.join("events")) else { return };
    let mut files: Vec<(bool, PathBuf)> = vec![];
    for e in rd.flatten() {
        let Some(name) = e.file_name().to_str().map(String::from) else { continue };
        if name.starts_with("DBNO") {
            files.push((true, e.path()));
        } else if name.starts_with("kill") {
            files.push((false, e.path()));
        }
    }
    files.sort();
    let mut hits: Vec<Hit> = vec![];
    for (dbn, path) in files {
        let Ok(content) = std::fs::read_to_string(&path) else { continue };
        let Some((data, time1)) = parse_event(&content) else { continue };
        let Some((key, label, rank)) = classify(dbn, &data, &me) else { continue };
        let at = (info.timestamp_ms + time1 as i64) as f64 / 1000.0;
        if super::recent(at) {
            hits.push(Hit { key, label: label.into(), rank, from: at, at, wait: 8.0 });
        }
    }
    hits.sort_by(|a, b| a.at.total_cmp(&b.at));
    for h in hits {
        super::hit(Src::Pubg, h);
    }
}

fn is_dir(p: &Path) -> bool {
    p.is_dir()
}

fn subdirs(dir: &Path) -> HashSet<PathBuf> {
    std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default()
}

pub fn run(stop: Stop) {
    let root = super::local_app_data().map(|d| d.join("TslGame").join("Saved").join("Demos"));
    // replays that were already there are from before now
    let mut seen: HashSet<PathBuf> = root.as_ref().filter(|r| is_dir(r)).map(|r| subdirs(r)).unwrap_or_default();
    super::set_status(Src::Pubg, if root.as_ref().is_some_and(|r| r.is_dir()) { "Ready" } else { "Waiting for the game" });
    while !stop.nap(2500) {
        let Some(root) = &root else { continue };
        super::set_status(Src::Pubg, if root.is_dir() { "Ready" } else { "Waiting for the game" });
        let current = subdirs(root);
        let mut new_dirs: Vec<PathBuf> = current.difference(&seen).cloned().collect();
        seen = current;
        new_dirs.sort();
        for dir in new_dirs {
            let info = dir.join("PUBG.replayinfo");
            // the game writes the info file a moment after the folder
            let mut waited = 0u64;
            while !info.is_file() && waited < 10_000 {
                if stop.nap(500) {
                    return;
                }
                waited += 500;
            }
            if !info.is_file() {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(&info) else { continue };
            let Some(mi) = parse_match_info(&content) else { continue };
            process_dir(&dir, &mi);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b64(text: &str) -> String {
        base64::engine::general_purpose::STANDARD.encode(text.as_bytes())
    }

    fn event_file(instigator: Option<&str>, victim: Option<&str>, bdno: bool, time1: i64) -> String {
        let payload = format!(
            "{{\"instigatorName\":{},\"victimName\":{},\"bDBNO\":{}}}",
            instigator.map_or("null".into(), |s| format!("\"{s}\"")),
            victim.map_or("null".into(), |s| format!("\"{s}\"")),
            bdno
        );
        format!("{{\"time1\":{time1},\"data\":\"{}\"}}", b64(&payload))
    }

    #[test]
    fn window_and_parser() {
        let mi = parse_match_info("junk\n{\"Timestamp\":1700000000123,\"RecordUserNickName\":\"[CLAN]Me\",\"x\":1}\nmore").unwrap();
        assert_eq!((mi.timestamp_ms, mi.nick.as_str()), (1700000000123, "[CLAN]Me"));
        assert!(parse_match_info("{\"RecordUserNickName\":\"Me\"}").is_none());
        let mi2 = parse_match_info("{\"Timestamp\":\"1700000000000\",\"RecordUserNickName\":\"Me\"}").unwrap();
        assert_eq!(mi2.timestamp_ms, 1700000000000);
        let (ev, t) = parse_event(&event_file(Some("[A]Killer"), Some("Victim"), false, 2500)).unwrap();
        assert_eq!((ev.instigator.as_deref(), ev.victim.as_deref(), ev.bdno, t), (Some("[A]Killer"), Some("Victim"), false, 2500));
        assert!(parse_event("{}").is_none());
        assert!(parse_event("{\"data\":\"!!!\"}").is_none());
    }

    #[test]
    fn clan_tags_removed() {
        assert_eq!(remove_clan_tag("[TAG]Player"), "Player");
        assert_eq!(remove_clan_tag("[A][B] Player [C] "), "Player");
        assert_eq!(remove_clan_tag("NoTag"), "NoTag");
        assert_eq!(remove_clan_tag("[unclosed"), "[unclosed");
        assert_eq!(remove_clan_tag("x] [y]z"), "x] z");
        assert_eq!(remove_clan_tag("[ ]"), "");
    }

    #[test]
    fn classification() {
        let dbn = |inst: Option<&str>, vic: Option<&str>, bdno| EventData {
            instigator: inst.map(String::from),
            victim: vic.map(String::from),
            bdno,
        };
        let me = "Me";
        // DBNO file: flag ignored; downed someone is a kill, own knock is a death
        assert_eq!(classify(true, &dbn(Some("[X]Me"), Some("Enemy"), true), me), Some(("auto_pubg_kill", "Kill", 3)));
        assert_eq!(classify(true, &dbn(Some("Enemy"), Some("me"), true), me), Some(("auto_pubg_death", "Death", 1)));
        // kill file: bDBNO is handled by the DBNO files already
        assert_eq!(classify(false, &dbn(Some("Me"), Some("Enemy"), true), me), None);
        assert_eq!(classify(false, &dbn(Some("Enemy"), Some("Me"), true), me), None);
        assert_eq!(classify(false, &dbn(Some("Me"), Some("Enemy"), false), me), Some(("auto_pubg_kill", "Kill", 3)));
        assert_eq!(classify(false, &dbn(Some("Me"), Some("Enemy2"), false), me), Some(("auto_pubg_kill", "Kill", 3)));
        assert_eq!(classify(false, &dbn(Some("Other"), Some("[Z]ME"), false), me), Some(("auto_pubg_death", "Death", 1)));
        assert_eq!(classify(false, &dbn(Some("Other"), Some("Enemy"), false), me), None);
        assert_eq!(classify(false, &dbn(None, Some("Enemy"), false), me), None);
        assert_eq!(classify(true, &dbn(Some("Me"), Some("[TAG]"), false), me), None);
        assert_eq!(classify(false, &dbn(Some("Me"), None, false), me), None);
        // timestamp math
        assert_eq!((1700000000000i64 + 2500) as f64 / 1000.0, 1700000002.5);
    }
}
