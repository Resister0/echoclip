//! Rust: the game's log reports deaths; player kills come from the combat log, which Echo turns on with a key bind.
use super::{now_secs, Event, Hit, Src, Stop};
use std::ffi::OsString;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

pub const EVENTS: &[Event] = &[
    ("auto_rust_kill", "You killed a player", true),
    ("auto_rust_death", "You died", false),
];

const DEATH_MARKER: &str = "|You died:";
const TRIGGERS: [&str; 3] = ["+jump", "+reload", "inventory.toggle"];
const COMBATLOG: &str = "combatlog";
/// Rows can show up in several dumps, so the same target within this window is one kill.
const DUPLICATE_SECS: f64 = 1.5;

fn with_suffix(p: &Path, suffix: &str) -> PathBuf {
    let mut s: OsString = p.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

fn fnv1a_hex(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// The file with `combatlog` added to jump, reload and inventory binds (none already having it).
fn patched(text: &str) -> Option<String> {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.split(newline).map(String::from).collect();
    let mut changed = 0usize;
    for line in &mut lines {
        let mut parts = line.splitn(3, ' ');
        let (Some(p0), Some(_), Some(commands)) = (parts.next(), parts.next(), parts.next()) else { continue };
        if p0 != "bind" || commands.contains('"') || commands.starts_with('~') {
            continue;
        }
        let list: Vec<&str> = commands.split(';').collect();
        if !list.iter().any(|c| TRIGGERS.contains(c)) || list.contains(&COMBATLOG) {
            continue;
        }
        line.push(';');
        line.push_str(COMBATLOG);
        changed += 1;
    }
    (changed > 0).then(|| lines.join(newline))
}

/// Writes the patched keys.cfg; returns the new text when it changed something.
fn patch_file(keys: &Path) -> Option<String> {
    let text = std::fs::read_to_string(keys).ok()?;
    let new_text = patched(&text)?;
    let backup = with_suffix(keys, ".echo-backup");
    if !backup.exists() && std::fs::copy(keys, &backup).is_err() {
        return None;
    }
    let tmp = with_suffix(keys, ".echo-tmp");
    if std::fs::write(&tmp, new_text.as_bytes()).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return None;
    }
    if std::fs::rename(&tmp, keys).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return None;
    }
    Some(new_text)
}

fn restore_at(keys: &Path, backup: &Path, hash: &str) {
    let Ok(cur) = std::fs::read(keys) else { return };
    if fnv1a_hex(&cur) != hash {
        return;
    }
    if let Ok(old) = std::fs::read(backup) {
        let _ = std::fs::write(keys, old);
    }
    let _ = std::fs::remove_file(backup);
}

/// Turned off: puts the player's own key binds back when Echo's change is still in them.
pub fn restore() {
    let Some(hash) = super::remembered("rust_keys_hash") else { return };
    if let Some(game) = super::steam_game("Rust") {
        let keys = game.join("cfg").join("keys.cfg");
        restore_at(&keys, &with_suffix(&keys, ".echo-backup"), &hash);
    }
    super::remember("rust_keys_hash", "");
}

/// Seconds since the epoch of the line's leading timestamp.
fn parse_line_time(line: &str) -> Option<f64> {
    let bar = line.find('|')?;
    let count = line[..bar].chars().count();
    if !(20..=30).contains(&count) || !line[bar + 1..].contains('|') {
        return None;
    }
    let stamp = &line[..bar];
    if let Ok(t) = chrono::DateTime::parse_from_rfc3339(stamp) {
        return Some(t.timestamp_millis() as f64 / 1000.0);
    }
    let naive = chrono::NaiveDateTime::parse_from_str(stamp, "%Y-%m-%dT%H:%M:%S%.f").ok()?;
    Some(naive.and_utc().timestamp_millis() as f64 / 1000.0)
}

#[derive(Default)]
struct Parser {
    combatlog_time: Option<f64>,
    kills: Vec<(String, f64)>,
}

impl Parser {
    fn feed(&mut self, line: &str) -> Option<Hit> {
        if let Some(time) = parse_line_time(line) {
            let bar = line.find('|').unwrap();
            let second = line[bar + 1..].find('|').unwrap() + bar + 1;
            let message = &line[second + 1..];
            self.combatlog_time = (message.starts_with("time ") && message.contains(" attacker ")).then_some(time);
            if line.contains(DEATH_MARKER) {
                return Some(Hit { key: "auto_rust_death", label: "Death".into(), rank: 1, from: time, at: time, wait: 8.0 });
            }
            return None;
        }
        let dump = self.combatlog_time?;
        self.combat_row(line, dump)
    }

    // Columns: time attacker [id] target [id] weapon ammo area distance old_hp new_hp info hits integrity travel mismatch desync
    fn combat_row(&mut self, line: &str, dump: f64) -> Option<Hit> {
        let cols: Vec<&str> = line.split(' ').filter(|c| !c.is_empty()).collect();
        if cols.len() < 14 || cols[1] != "you" || !cols[0].ends_with('s') {
            return None;
        }
        // The server formats the age with its own culture, so it can use a comma
        let ago: f64 = cols[0][..cols[0].len() - 1].replace(',', ".").parse().ok()?;
        // Players show as player_<id>, other prefabs like player_corpse must not count
        let target = if cols[2].starts_with("player_") {
            cols[2].to_string()
        } else if cols[3] == "player" {
            format!("player_{}", cols[4])
        } else {
            String::new()
        };
        if target.len() <= 7 || !target.as_bytes()[7..].iter().all(|b| b.is_ascii_digit()) {
            return None;
        }
        if !cols[3..cols.len() - 5].iter().any(|c| *c == "killed" || *c == "(killed)") {
            return None;
        }
        let kill_time = dump - ago;
        if self.kills.iter().any(|(t, kt)| t == &target && (kt - kill_time).abs() < DUPLICATE_SECS) {
            return None;
        }
        self.kills.push((target, kill_time));
        Some(Hit { key: "auto_rust_kill", label: "Kill".into(), rank: 3, from: kill_time, at: kill_time, wait: 8.0 })
    }
}

pub fn run(stop: Stop) {
    let Some(game) = super::steam_game("Rust") else {
        super::set_status(Src::Rust, "Rust isn't installed on this PC");
        return;
    };
    let log = game.join("output_log.txt");
    let keys = game.join("cfg").join("keys.cfg");
    let bind_keys = || {
        if let Some(new_text) = patch_file(&keys) {
            super::remember("rust_keys_hash", &fnv1a_hex(new_text.as_bytes()));
        }
    };
    bind_keys();
    super::set_status(Src::Rust, "Waiting for the game");
    let mut open: Option<u64> = None;
    let mut rest: Vec<u8> = vec![];
    let mut parser = Parser::default();
    let mut next_binds = now_secs() + 5.0;
    while !stop.nap(500) {
        let now = now_secs();
        if now >= next_binds {
            // the game may have rewritten keys.cfg on exit or start
            bind_keys();
            next_binds = now + 5.0;
        }
        let Some(len) = std::fs::metadata(&log).ok().map(|m| m.len()) else {
            if open.take().is_some() {
                rest.clear();
                parser = Parser::default();
                super::set_status(Src::Rust, "Waiting for the game");
            }
            continue;
        };
        let Some(pos) = open.as_mut() else {
            // what happened before now is old
            open = Some(len);
            super::set_status(Src::Rust, "Reading the game's log");
            continue;
        };
        if len < *pos {
            *pos = 0;
            rest.clear();
            parser = Parser::default();
        }
        if len == *pos {
            continue;
        }
        let Ok(mut f) = std::fs::File::open(&log) else { continue };
        let mut t = vec![];
        if f.seek(SeekFrom::Start(*pos)).is_err() || f.take(1 << 20).read_to_end(&mut t).is_err() {
            continue;
        }
        *pos += t.len() as u64;
        rest.extend_from_slice(&t);
        let Some(end) = rest.iter().rposition(|c| *c == b'\n') else { continue };
        let tail = rest.split_off(end + 1);
        let chunk = std::mem::replace(&mut rest, tail);
        for line in String::from_utf8_lossy(&chunk).lines() {
            let line = line.trim_end_matches('\r');
            if let Some(h) = parser.feed(line) {
                if super::recent(h.at) {
                    super::hit(Src::Rust, h);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts() -> f64 {
        chrono::DateTime::parse_from_rfc3339("2026-05-18T21:29:29.994Z").unwrap().timestamp_millis() as f64 / 1000.0
    }

    #[test]
    fn binds_patched_and_restored() {
        let src = "bind z +jump;\r\nbind x ~+reload;\r\nbind c \"say hi;+jump\";\r\nbind v +reload;combatlog\r\nbind b +jump;+reload\r\nplain line";
        let out = patched(src).unwrap();
        assert_eq!(out, "bind z +jump;;combatlog\r\nbind x ~+reload;\r\nbind c \"say hi;+jump\";\r\nbind v +reload;combatlog\r\nbind b +jump;+reload;combatlog\r\nplain line");
        assert!(patched(&out).is_none());
        assert!(patched("bind z +forward\n").is_none());

        let dir = std::env::temp_dir().join(format!("echo-rust-bind-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let keys = dir.join("keys.cfg");
        let _ = std::fs::write(&keys, src);
        let new_text = patch_file(&keys).unwrap();
        assert_eq!(std::fs::read_to_string(&keys).unwrap(), new_text);
        assert_eq!(std::fs::read_to_string(with_suffix(&keys, ".echo-backup")).unwrap(), src);
        assert!(!with_suffix(&keys, ".echo-tmp").exists());
        restore_at(&keys, &with_suffix(&keys, ".echo-backup"), "wrong");
        assert_eq!(std::fs::read_to_string(&keys).unwrap(), new_text);
        restore_at(&keys, &with_suffix(&keys, ".echo-backup"), &fnv1a_hex(new_text.as_bytes()));
        assert_eq!(std::fs::read_to_string(&keys).unwrap(), src);
        assert!(!with_suffix(&keys, ".echo-backup").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn death_row_and_combat_rows() {
        let mut p = Parser::default();
        assert!(p.feed("server: You died: killed by you").is_none());
        let line = "2026-05-18T21:29:29.994Z|0xad1c|You died: by wolf";
        let h = p.feed(line).unwrap();
        assert_eq!((h.key, h.label.as_str(), h.at), ("auto_rust_death", "Death", ts()));
        assert!(p.feed("2026-05-18T21:29:29.994Z|0xad1c|random message").is_none());
        assert!(p.feed("3.50s you player_76561198012345678 killed 1 2 3 4 5 6 7 8 9 10").is_none());
        assert!(p.feed("2026-05-18T21:29:29.994Z|0xad1c|time 21:29:29 attacker you").is_none());

        let row = "3,50s you player_76561198012345678 killed a b c d e f g h i j";
        let h = p.feed(row).unwrap();
        assert_eq!((h.key, h.label.as_str(), h.rank, h.at), ("auto_rust_kill", "Kill", 3, ts() - 3.5));
        // same target shortly after is the same dump again
        let row2 = "3,90s you player_76561198012345678 killed a b c d e f g h i j";
        assert!(p.feed(row2).is_none());
        // a different target (second column form) counts, a prefab does not
        let row3 = "1.00s you hits player 76561198000000002 killed a b c d e f g h";
        let h = p.feed(row3).unwrap();
        assert_eq!(h.key, "auto_rust_kill");
        assert_eq!(h.at, ts() - 1.0);
        let row4 = "0.50s you player_corpse killed a b c d e f g h i j";
        assert!(p.feed(row4).is_none());
        let row5 = "0.50s you corpse box killed a b c d e f g h i j";
        assert!(p.feed(row5).is_none());
        // no timestamped dump header before it: ignored
        let mut q = Parser::default();
        assert!(q.feed(row).is_none());
    }
}
