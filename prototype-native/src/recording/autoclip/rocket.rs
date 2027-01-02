//! Rocket League: its official Stats API, a local stream of what happens in the match. It's off in the game until
//! PacketSendRate is above 0 in its settings file.
use super::{now_secs, Event, Hit, Src, Stop};
use echo_core::recorder::log_line;
use serde_json::Value;
use std::io::Read;
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

pub const EVENTS: &[Event] = &[
    ("auto_rl_goal", "Goal", true),
    ("auto_rl_epic", "Epic save", true),
    ("auto_rl_hat", "Hat trick", true),
    ("auto_rl_save", "Every save", false),
    ("auto_rl_assist", "Assist", false),
    ("auto_rl_demo", "Demolition", false),
];
const PORT: u16 = 49123;
const SECTION: &str = "[TAGame.MatchStatsExporter_TA]";

/// The settings files the Stats API may be switched on in, the one the game reads first. 17 Dec 2026: the official page
/// (rocketleague.com/developer/stats-api) says <Install Dir>\TAGame\Config\TAStatsAPI.ini, or DefaultStatsAPI.ini if
/// that doesn't exist - Echo changed a copy under Documents first, and goals were never seen (first player report).
/// The Documents copies stay on the list after the game's own (they're changed too, in case a version reads them).
fn inis() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = vec![];
    let games = super::steam_game("rocketleague").into_iter();
    #[cfg(windows)]
    let games = games.chain(epic_game());
    for g in games {
        let c = g.join("TAGame/Config");
        v.push(if c.join("TAStatsAPI.ini").is_file() { c.join("TAStatsAPI.ini") } else { c.join("DefaultStatsAPI.ini") });
    }
    let mut homes = vec![];
    if let Ok(h) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
        homes.push(PathBuf::from(&h).join("Documents"));
        homes.push(PathBuf::from(&h).join("OneDrive").join("Documents"));
    }
    for r in super::steam_roots() { homes.push(r.join("steamapps/compatdata/252950/pfx/drive_c/users/steamuser/Documents")); }
    v.extend(homes.into_iter().map(|d| d.join("My Games/Rocket League/TAGame/Config/TAStatsAPI.ini")));
    v.into_iter().filter(|p| p.is_file()).collect()
}

/// the one the game reads
fn ini() -> Option<PathBuf> {
    inis().into_iter().next()
}

/// Epic's list of installed games ("Sugar" = Rocket League)
#[cfg(windows)]
fn epic_game() -> Option<PathBuf> {
    let d = PathBuf::from(std::env::var("ProgramData").ok()?).join("Epic/EpicGamesLauncher/Data/Manifests");
    std::fs::read_dir(d).ok()?.flatten().find_map(|e| {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(e.path()).ok()?).ok()?;
        (v["AppName"] == "Sugar").then(|| v["InstallLocation"].as_str().map(PathBuf::from))?
    })
}

/// The file's text with PacketSendRate set, and what it was before ("" = not there).
/// the Stats API port the game's ini sets (Port= in the same section), else the game's own 49123. 17 Dec 2026 (bug
/// hunt 2, A8): a port changed for another overlay tool showed "Ready" while Echo knocked on 49123 for ever.
fn port_in(t: &str) -> u16 {
    let mut inside = false;
    for l in t.lines() {
        let x = l.trim();
        if x.starts_with('[') {
            inside = x.eq_ignore_ascii_case(SECTION);
            continue;
        }
        if inside && x.to_ascii_lowercase().replace(' ', "").starts_with("port=") {
            if let Some(p) = x.split('=').nth(1).and_then(|v| v.trim().parse().ok()).filter(|p| *p > 0) {
                return p;
            }
        }
    }
    PORT
}

fn with_rate(t: &str, rate: &str) -> (String, String) {
    let nl = if t.contains("\r\n") { "\r\n" } else { "\n" };
    let mut old = String::new();
    let (mut out, mut inside, mut done) = (vec![], false, false);
    for l in t.lines() {
        let x = l.trim();
        if x.starts_with('[') {
            if inside && !done && !rate.is_empty() {
                out.push(format!("PacketSendRate={rate}"));
                done = true;
            }
            inside = x.eq_ignore_ascii_case(SECTION);
        }
        if inside && x.to_ascii_lowercase().replace(' ', "").starts_with("packetsendrate=") {
            old = x.split('=').nth(1).unwrap_or("").trim().to_string();
            if !done && !rate.is_empty() { out.push(format!("PacketSendRate={rate}")); }
            done = true;
            continue;
        }
        out.push(l.to_string());
    }
    if !done && !rate.is_empty() {
        if !inside { out.push(SECTION.into()); }
        out.push(format!("PacketSendRate={rate}"));
    }
    (out.join(nl) + nl, old)
}

pub fn restore() {
    let Some(old) = super::remembered("rl_rate") else { return };
    for f in inis() {
        if let Ok(t) = std::fs::read_to_string(&f) { let _ = std::fs::write(&f, with_rate(&t, if old == "none" { "" } else { &old }).0); }
    }
    super::remember("rl_rate", "");
}

fn set_up() -> String {
    let all = inis();
    let Some(f) = all.first().cloned() else { return "Rocket League isn't installed on this PC (or wasn't started yet)".into() };
    let Ok(t) = std::fs::read_to_string(&f) else { return "Couldn't read the game's settings file".into() };
    let (_, old) = with_rate(&t, "4");
    // somebody else's overlay may need a faster one: any rate will do
    let on = |t: &str| with_rate(t, "").1.parse::<f32>().is_ok_and(|r| r > 0.0);
    if on(&t) {
        log_line(&format!("auto-clips: Rocket League's Stats API is on in {}", f.display()));
        return "Ready".into();
    }
    let mut first_err = None;
    for (i, g) in all.iter().enumerate() {
        let Ok(t) = std::fs::read_to_string(g) else { continue };
        if on(&t) { continue; }
        if let Err(e) = std::fs::write(g, with_rate(&t, "4").0) {
            log_line(&format!("auto-clips: couldn't change {}: {e}", g.display()));
            if i == 0 { first_err = Some(e); }
        }
    }
    if let Some(e) = first_err {
        // a default Epic install is under Program Files: only an administrator may change the file there
        return if e.kind() == std::io::ErrorKind::PermissionDenied {
            format!("Windows won't let Echo change {} - open it as administrator and set PacketSendRate=4 under {SECTION}, then restart the game", f.display())
        } else {
            format!("Couldn't change the game's settings file ({e})")
        };
    }
    super::remember("rl_rate", if old.is_empty() { "none" } else { &old });
    log_line(&format!("auto-clips: Rocket League's Stats API switched on in {}", f.display()));
    "Set up. Restart the game once if it's open".into()
}

pub fn run(stop: Stop) {
    let s = set_up();
    if s.starts_with("Rocket League isn't installed") && super::flatpak() {
        super::set_status(Src::Rocket, &super::not_found("Rocket League"));
    } else {
        super::set_status(Src::Rocket, &s);
    }
    let port = ini().and_then(|f| std::fs::read_to_string(f).ok()).map_or(PORT, |t| port_in(&t));
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    while !stop.nap(4000) {
        let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_millis(300)) else { continue };
        let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
        super::set_status(Src::Rocket, "Connected");
        log_line(&format!("auto-clips: Rocket League's Stats API answered on port {port}"));
        let (mut rl, mut b, mut buf) = (Rl { ids: steam_ids(), ..Rl::default() }, Vec::new(), [0u8; 16384]);
        while !stop.yes() {
            match s.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    b.extend_from_slice(&buf[..n]);
                    for v in messages(&mut b) {
                        for h in rl.feed(&v, now_secs()) { super::hit(Src::Rocket, h); }
                    }
                    if b.len() > 4 << 20 { break; }
                }
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                Err(_) => break,
            }
        }
        super::set_status(Src::Rocket, "Ready");
    }
}

/// The whole messages at the front of `b`: JSON objects one after the other.
fn messages(b: &mut Vec<u8>) -> Vec<Value> {
    let mut out = vec![];
    let mut it = serde_json::Deserializer::from_slice(b).into_iter::<Value>();
    let mut used = 0;
    let mut broken = false;
    loop {
        match it.next() {
            Some(Ok(v)) => {
                used = it.byte_offset();
                out.push(v);
            }
            Some(Err(e)) => {
                broken = !e.is_eof();
                break;
            }
            None => break,
        }
    }
    // what can't be read goes, up to the next object
    if broken { used = b[used + 1..].iter().position(|c| *c == b'{').map_or(b.len(), |i| used + 1 + i); }
    b.drain(..used);
    out
}

#[derive(Default)]
struct Rl {
    /// whose car the camera is on, while playing
    me: String,
    replay: bool,
    watching: bool,
    /// this PC's Steam accounts: a player whose PrimaryId is "Steam|<one of them>|0" is you (when the camera target is
    /// empty while playing - the API names it a spectator target)
    ids: Vec<String>,
    /// said in the log once per match: who Echo thinks is you
    told: bool,
}

/// the Steam accounts that signed in on this PC (loginusers.vdf)
fn steam_ids() -> Vec<String> {
    super::steam_roots().iter().filter_map(|r| std::fs::read_to_string(r.join("config/loginusers.vdf")).ok())
        .flat_map(|t| vdf_ids(&t)).collect()
}

/// the 17-digit account ids that open a block in loginusers.vdf
fn vdf_ids(t: &str) -> Vec<String> {
    t.lines().map(str::trim).filter_map(|l| l.strip_prefix('"')?.strip_suffix('"').map(str::to_string))
        .filter(|s| s.len() == 17 && s.bytes().all(|b| b.is_ascii_digit())).collect()
}

impl Rl {
    fn feed(&mut self, v: &Value, now: f64) -> Vec<Hit> {
        let own;
        // "Event" / "Data" as the official page writes them; "event" / "data" as some builds were seen sending
        let data = if v.get("Data").is_some() { &v["Data"] } else { &v["data"] };
        let event = v.get("Event").or_else(|| v.get("event")).and_then(|e| e.as_str()).unwrap_or("");
        // the payload is an object, or the same as text
        let d = match data {
            Value::String(s) => {
                own = serde_json::from_str(s).unwrap_or(Value::Null);
                &own
            }
            o => o,
        };
        let mut out = vec![];
        match event {
            "UpdateState" => {
                let g = &d["Game"];
                self.replay = g["bReplay"] == true;
                // only a spectator gets everybody's speed
                self.watching = d["Players"].as_array().is_some_and(|p| p.iter().any(|x| x.get("Speed").is_some()));
                if !self.replay && !self.watching && g["bHasTarget"] == true {
                    if let Some(n) = g["Target"]["Name"].as_str().filter(|n| !n.is_empty()) { self.me = n.into(); }
                }
                // no camera target while playing: this PC's Steam account among the players
                if !self.watching && self.me.is_empty() {
                    let mine = d["Players"].as_array().and_then(|p| p.iter().find(|x| {
                        let id = x["PrimaryId"].as_str().unwrap_or("");
                        self.ids.iter().any(|i| id.split('|').nth(1) == Some(i.as_str()))
                    }));
                    if let Some(n) = mine.and_then(|x| x["Name"].as_str()).filter(|n| !n.is_empty()) { self.me = n.into(); }
                }
                if !self.told && !self.replay && d["Players"].as_array().is_some_and(|p| !p.is_empty()) {
                    self.told = true;
                    log_line(&format!("auto-clips: Rocket League match: {} players, camera target {}, spectating {}, you are {}",
                        d["Players"].as_array().map_or(0, Vec::len), g["bHasTarget"], self.watching,
                        if self.me.is_empty() { "not known yet (no camera target, no Steam account matched)" } else { "known" }));
                }
            }
            "GoalReplayStart" => self.replay = true,
            "GoalReplayEnd" | "RoundStarted" | "CountdownBegin" => self.replay = false,
            "MatchCreated" | "MatchDestroyed" => *self = Rl { ids: std::mem::take(&mut self.ids), ..Rl::default() },
            "StatfeedEvent" if !self.replay && !self.watching && !self.me.is_empty() && d["MainTarget"]["Name"].as_str() == Some(&self.me) => {
                let mut add = |key, label: &str, rank| out.push(Hit { key, label: label.into(), rank, from: now, at: now, wait: 2.0 });
                match d["EventName"].as_str().unwrap_or("") {
                    "Goal" => add("auto_rl_goal", "Goal", 3),
                    "HatTrick" => add("auto_rl_hat", "Hat trick", 5),
                    "EpicSave" => add("auto_rl_epic", "Epic save", 4),
                    "Save" => add("auto_rl_save", "Save", 2),
                    "Assist" => add("auto_rl_assist", "Assist", 1),
                    "Demolish" => add("auto_rl_demo", "Demolition", 1),
                    _ => {}
                }
            }
            "GoalScored" if !self.replay && !self.watching && !self.me.is_empty() && d["Scorer"]["Name"].as_str() == Some(&self.me) => {
                out.push(Hit { key: "auto_rl_goal", label: "Goal".into(), rank: 3, from: now, at: now, wait: 2.0 });
            }
            "GoalScored" => log_line(&format!("auto-clips: Rocket League goal not counted as yours (replay {}, spectating {}, you known {})",
                self.replay, self.watching, !self.me.is_empty())),
            _ => {}
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn target(n: &str, replay: bool) -> Value {
        json!({"Event": "UpdateState", "Data": {"Players": [{"Name": "PlayerA"}], "Game": {"bReplay": replay, "bHasTarget": true, "Target": {"Name": n}}}})
    }
    #[test]
    fn my_goal_counts_once_and_not_in_its_replay() {
        let mut r = Rl::default();
        let goal = json!({"Event": "GoalScored", "Data": {"Scorer": {"Name": "PlayerA", "Shortcut": 1, "TeamNum": 0}}});
        assert!(r.feed(&goal, 1.0).is_empty());
        r.feed(&target("PlayerA", false), 2.0);
        assert_eq!(r.feed(&goal, 3.0)[0].label, "Goal");
        r.feed(&json!({"Event": "GoalReplayStart", "Data": {}}), 4.0);
        // the replay's camera is on somebody else, and the goal is sent again
        r.feed(&target("PlayerB", true), 5.0);
        assert!(r.feed(&goal, 6.0).is_empty());
        assert_eq!(r.me, "PlayerA");
    }
    #[test]
    fn others_and_spectators_dont_count() {
        let mut r = Rl::default();
        r.feed(&target("PlayerA", false), 1.0);
        let save = |n: &str| json!({"Event": "StatfeedEvent", "Data": json!({"EventName": "EpicSave", "MainTarget": {"Name": n}}).to_string()});
        assert!(r.feed(&save("PlayerB"), 2.0).is_empty());
        assert_eq!(r.feed(&save("PlayerA"), 3.0)[0].label, "Epic save");
        r.feed(&json!({"Event": "UpdateState", "Data": {"Players": [{"Name": "PlayerA", "Speed": 1200}], "Game": {"bHasTarget": true, "Target": {"Name": "PlayerA"}}}}), 4.0);
        assert!(r.feed(&save("PlayerA"), 5.0).is_empty());
    }
    #[test]
    fn messages_in_pieces() {
        let mut b = b"{\"Event\":\"A\"}\r\n{\"Event\":\"B\"}{\"Eve".to_vec();
        assert_eq!(messages(&mut b).len(), 2);
        b.extend_from_slice(b"nt\":\"C\"}");
        assert_eq!(messages(&mut b)[0]["Event"], "C");
        assert!(b.is_empty());
        let mut b = b"x{\"Event\":\"D\"}".to_vec();
        messages(&mut b);
        assert_eq!(messages(&mut b)[0]["Event"], "D");
    }
    #[test]
    fn the_settings_file_and_back() {
        let t = "[Other]\r\nA=1\r\n[TAGame.MatchStatsExporter_TA]\r\nPort=49123\r\nPacketSendRate=0\r\n[Last]\r\nB=2\r\n";
        let (n, old) = with_rate(t, "4");
        assert!(n.contains("Port=49123\r\nPacketSendRate=4\r\n[Last]") && old == "0");
        assert_eq!(with_rate(&n, &old).0, t);
        let (n, old) = with_rate("[TAGame.MatchStatsExporter_TA]\nPort=1\n", "4");
        assert!(n.ends_with("Port=1\nPacketSendRate=4\n") && old.is_empty());
        assert_eq!(with_rate(&n, "").0, "[TAGame.MatchStatsExporter_TA]\nPort=1\n");
        assert_eq!(with_rate("", "4").0, "[TAGame.MatchStatsExporter_TA]\nPacketSendRate=4\n");
    }
    #[test]
    fn the_port_comes_from_the_ini() {
        let t = format!("[Other]\nPort=1\n{SECTION}\nPacketSendRate=4\nPort=50000\n");
        assert_eq!(port_in(&t), 50000);
        assert_eq!(port_in(&format!("{SECTION}\nPacketSendRate=4\n")), PORT);
        assert_eq!(port_in("[Other]\nPort=1\n"), PORT);
    }

    #[test]
    fn a_steam_account_on_this_pc_is_you_without_a_camera_target() {
        let mut rl = Rl { ids: vdf_ids("\"users\"\n{\n\t\"76561198000000001\"\n\t{\n\t\t\"AccountName\"\t\t\"x\"\n\t}\n}"), ..Rl::default() };
        assert_eq!(rl.ids, ["76561198000000001"]);
        let state = serde_json::json!({"event": "UpdateState", "data": {"Players": [
            {"Name": "Other", "PrimaryId": "Steam|76561198000000009|0"},
            {"Name": "Me", "PrimaryId": "Steam|76561198000000001|0"}],
            "Game": {"bReplay": false, "bHasTarget": false, "Target": {"Name": ""}}}});
        assert!(rl.feed(&state, 1.0).is_empty());
        let goal = serde_json::json!({"Event": "GoalScored", "Data": {"Scorer": {"Name": "Me"}}});
        assert_eq!(rl.feed(&goal, 2.0).len(), 1);
        let theirs = serde_json::json!({"Event": "GoalScored", "Data": {"Scorer": {"Name": "Other"}}});
        assert!(rl.feed(&theirs, 3.0).is_empty());
        // a new match keeps the accounts
        rl.feed(&serde_json::json!({"Event": "MatchCreated", "Data": {}}), 4.0);
        assert_eq!(rl.ids.len(), 1);
    }

}
