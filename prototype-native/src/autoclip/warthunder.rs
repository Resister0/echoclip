//! War Thunder: the game's own local HUD feed on port 8111 names who shot whom down.
use super::{now_secs, Event, Hit, Src, Stop};
use serde_json::Value;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

pub const EVENTS: &[Event] = &[
    ("auto_wt_kill", "Shot down an enemy", true),
    ("auto_wt_death", "You were shot down", false),
];

const KILL_VERBS: &[&str] = &[
    "shot down", "destroyed", "abattu", "ha abbattuto", "abgeschossen", "ha derribado a", "сбил", "zestrzelił",
    "sestřelil", "düşürdü", "击落", "撃墜", "abateu", "збив", "oborio", "lelőtte", "격추", "збіў", "doborât", "擊落",
    "bắn hạ", "détruit", "ha distrutto", "zerstört", "ha destruido", "уничтожил", "zniszczył", "zničil", "imha etti",
    "击毁", "撃破", "destruiu", "знищив", "uništio", "megsemmisítette", "격파", "знішчыў", "distrus", "擊毀", "đã phá huỷ",
];
const CRASH_VERBS: &[&str] = &[
    "has crashed", "s'est écrasé", "si è schiantato", "ist abgestürzt", "se ha estrellado", "разбился", "rozbił się",
    "havaroval", "yere çakıldı", "坠毁", "墜落", "sofreu um acidente", "розбився", "se srušio", "összetörte", "추락했습니다",
    "разбіўся", "s-a prăbușit", "墜毀", "bị rơi",
];
const XOR_KEY: [u8; 128] = [
    130, 135, 151, 64, 141, 139, 70, 11, 187, 115, 148, 3, 229, 179, 131, 83,
    105, 107, 131, 218, 149, 175, 74, 35, 135, 229, 151, 172, 36, 88, 175, 54,
    78, 225, 90, 249, 241, 1, 75, 177, 173, 182, 76, 76, 250, 116, 40, 105,
    194, 139, 17, 23, 213, 182, 71, 206, 179, 183, 205, 85, 254, 249, 193, 36,
    255, 174, 144, 46, 73, 108, 78, 9, 146, 129, 78, 103, 188, 107, 156, 222,
    177, 15, 104, 186, 139, 128, 68, 5, 135, 94, 243, 78, 254, 9, 151, 50,
    192, 173, 159, 233, 187, 253, 77, 6, 145, 80, 137, 110, 224, 232, 238, 153,
    83, 0, 60, 166, 184, 34, 65, 50, 177, 189, 245, 40, 80, 224, 114, 174,
];

const URL: &str = "http://127.0.0.1:8111/hudmsg?lastEvt=0&lastDmg=";
const POLL_MS: u64 = 500;

fn clog_dir() -> Option<PathBuf> {
    if let Some(d) = super::steam_game("War Thunder").map(|p| p.join(".game_logs")) {
        if d.is_dir() {
            return Some(d);
        }
    }
    let d = super::local_app_data()?.join("WarThunder").join(".game_logs");
    d.is_dir().then_some(d)
}

fn decode(bytes: &[u8]) -> String {
    let out: Vec<u8> = bytes.iter().enumerate().map(|(i, b)| b ^ XOR_KEY[i % XOR_KEY.len()]).collect();
    String::from_utf8_lossy(&out).into_owned()
}

fn newest_clog(dir: &std::path::Path) -> Option<PathBuf> {
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if !p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("clog")) {
            continue;
        }
        let Some(meta) = std::fs::metadata(&p).ok() else { continue };
        let Some(t) = meta.created().or_else(|_| meta.modified()).ok() else { continue };
        if best.as_ref().is_none_or(|b| t > b.0) {
            best = Some((t, p));
        }
    }
    best.map(|b| b.1)
}

fn extract_nickname(decoded: &str) -> String {
    for line in decoded.split('\n') {
        if line.contains("successfully passed yuplay authorization, use jwt token") {
            // The nickname is the last word after the jwt token's bracket; log lines can have a timestamp bracket before it.
            if let Some(open) = line.rfind('[') {
                if let Some(nick) = line[open + 1..].split_whitespace().last() {
                    if !nick.is_empty() {
                        return nick.to_string();
                    }
                }
            }
        }
        if line.contains("\"nick\"") {
            for part in line.split(',') {
                if !part.contains("\"nick\"") {
                    continue;
                }
                // The value follows the key's colon; a log prefix ("settings: {") can hold earlier colons.
                let after = part.split("\"nick\"").nth(1).unwrap_or("");
                let Some(colon) = after.find(':') else { continue };
                let value = after[colon + 1..].trim().trim_start_matches('"');
                let nick = value.split('"').next().unwrap_or("").trim();
                if !nick.is_empty() {
                    return nick.to_string();
                }
            }
        }
    }
    String::new()
}

fn resolve_nick() -> String {
    let Some(dir) = clog_dir() else { return String::new() };
    let Some(clog) = newest_clog(&dir) else { return String::new() };
    let Ok(bytes) = std::fs::read(&clog) else { return String::new() };
    extract_nickname(&decode(&bytes))
}

/// UTF-16 code units, like .NET string indexing: a glyph outside the BMP counts as two.
fn u16_find(hay: &[u16], needle: &[u16]) -> Option<usize> {
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

fn process_damage(msg: &str, nickname: &str, now: f64) -> Option<Hit> {
    if msg.trim().is_empty() || nickname.is_empty() || !msg.contains(nickname) {
        return None;
    }
    let hit = |key: &'static str, label: &str, rank: u32| {
        Some(Hit { key, label: label.into(), rank, from: now, at: now, wait: 8.0 })
    };
    if CRASH_VERBS.iter().any(|v| msg.contains(v)) {
        return hit("auto_wt_death", "Death", 1);
    }
    // The attacker comes first, after any squadron tag, with up to two icon glyphs glued to the name:
    // "=TAG= ⋇Nick (Tiger II) destroyed ..."
    let m: Vec<u16> = msg.encode_utf16().collect();
    let n: Vec<u16> = nickname.encode_utf16().collect();
    let mut nick_paren = n.clone();
    nick_paren.extend(" (".encode_utf16());
    let idx = u16_find(&m, &nick_paren).or_else(|| u16_find(&m, &n));
    let after_tag = m.iter().position(|c| *c == b' ' as u16).map_or(0, |i| i + 1);
    let is_kill = match idx {
        None => false,
        Some(i) if i < 3 => true,
        Some(i) if after_tag > 0 && i >= after_tag && i < after_tag + 3 => {
            m[..i].iter().rposition(|c| *c == b' ' as u16) == Some(after_tag - 1)
        }
        _ => false,
    };
    if KILL_VERBS.iter().any(|v| msg.contains(v)) {
        return if is_kill { hit("auto_wt_kill", "Kill", 3) } else { hit("auto_wt_death", "Death", 1) };
    }
    None
}

pub fn run(stop: Stop) {
    super::set_status(Src::WarThunder, "Waiting for the game");
    let http = reqwest::blocking::Client::builder().no_proxy().timeout(Duration::from_secs(2)).build().ok();
    let mut last_id: i64 = 0;
    let mut baselined = false;
    let mut nickname = String::new();
    let mut nick_attempt: u32 = 0;
    let mut next_nick = now_secs();
    while !stop.yes() {
        let now = now_secs();
        if nickname.is_empty() && now >= next_nick {
            nickname = resolve_nick();
            if !nickname.is_empty() {
                log_line_wt(&format!("nickname resolved: {nickname}"));
            } else {
                next_nick = now + if nick_attempt < 60 { 1.0 } else { 5.0 };
                nick_attempt += 1;
            }
        }
        let Some(http) = &http else {
            super::set_status(Src::WarThunder, "Waiting for the game");
            if stop.nap(POLL_MS) { break; }
            continue;
        };
        let url = format!("{URL}{last_id}");
        let parsed = http.get(&url).send().ok().and_then(|r| r.error_for_status().ok()).and_then(|r| r.text().ok())
            .and_then(|t| serde_json::from_str::<Value>(&t).ok());
        match parsed {
            None => {
                super::set_status(Src::WarThunder, "Waiting for the game");
            }
            Some(v) => {
                super::set_status(Src::WarThunder, "Connected");
                let now = now_secs();
                if let Some(list) = v.get("damage").and_then(|d| d.as_array()) {
                    let mut new_msgs: Vec<&str> = vec![];
                    for d in list {
                        let id = d.get("id").and_then(|x| x.as_i64()).unwrap_or(0);
                        if !baselined {
                            last_id = last_id.max(id);
                            continue;
                        }
                        if id > last_id {
                            last_id = id;
                            if let Some(m) = d.get("msg").and_then(|x| x.as_str()) {
                                new_msgs.push(m);
                            }
                        }
                    }
                    baselined = true;
                    for m in new_msgs {
                        if let Some(h) = process_damage(m, &nickname, now) {
                            super::hit(Src::WarThunder, h);
                        }
                    }
                } else {
                    baselined = true;
                }
            }
        }
        if stop.nap(POLL_MS) { break; }
    }
}

fn log_line_wt(s: &str) {
    echo_core::recorder::log_line(&format!("auto-clips: War Thunder: {s}"));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(text: &str) -> Vec<u8> {
        text.bytes().enumerate().map(|(i, b)| b ^ XOR_KEY[i % XOR_KEY.len()]).collect()
    }

    #[test]
    fn clog_decodes_and_reads_nick() {
        let jwt = "[12:00:00] auth: successfully passed yuplay authorization, use jwt token [abc] PilotOne\n";
        assert_eq!(extract_nickname(&decode(&encode(jwt))), "PilotOne");
        let vdf = "line one\nsettings: {\"nick\": \"Pilot_Two\", \"x\": 1}\n";
        assert_eq!(extract_nickname(&decode(&encode(vdf))), "Pilot_Two");
        assert_eq!(extract_nickname("{\"nick\":\"Pilot_Three\"}"), "Pilot_Three");
        assert_eq!(extract_nickname("nothing here"), "");
        assert_eq!(decode(&encode("Привет, 撃墜")), "Привет, 撃墜");
    }

    #[test]
    fn kill_death_crash() {
        let me = "Nick";
        let h = process_damage("Nick (Tiger II) destroyed T-34", me, 10.0).unwrap();
        assert_eq!((h.key, h.label.as_str(), h.rank), ("auto_wt_kill", "Kill", 3));
        let h = process_damage("=TAG= Nick (Tiger II) shot down Enemy (Spitfire)", me, 10.0).unwrap();
        assert_eq!(h.key, "auto_wt_kill");
        let h = process_damage("Enemy (Tiger II) destroyed Nick (T-34)", me, 10.0).unwrap();
        assert_eq!((h.key, h.label.as_str(), h.rank), ("auto_wt_death", "Death", 1));
        let h = process_damage("Nick has crashed", me, 10.0).unwrap();
        assert_eq!(h.key, "auto_wt_death");
        assert!(process_damage("Enemy destroyed Other", me, 10.0).is_none());
        assert!(process_damage("  ", me, 10.0).is_none());
        assert!(process_damage("Nick (Tiger II) hit Enemy", me, 10.0).is_none());
        assert!(process_damage("Nick (Tiger II) destroyed Enemy", "", 10.0).is_none());
    }

    #[test]
    fn tag_range_counts_utf16_units() {
        let me = "Nick";
        // one glyph glued to the name after the tag is still the killer
        let h = process_damage("=TAG= 🎮Nick (Tiger II) destroyed Enemy", me, 1.0).unwrap();
        assert_eq!(h.key, "auto_wt_kill");
        // two glyphs are three code units after the tag: not the killer anymore
        let h = process_damage("=TAG= 🎮🎮Nick (Tiger II) destroyed Enemy", me, 1.0).unwrap();
        assert_eq!(h.key, "auto_wt_death");
        // a non-BMP glyph in the name itself still finds the killer at the start
        let h = process_damage("😀Nick destroyed Enemy", "😀Nick", 1.0).unwrap();
        assert_eq!(h.key, "auto_wt_kill");
    }
}
