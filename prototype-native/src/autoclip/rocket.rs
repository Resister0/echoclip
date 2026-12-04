//! Rocket League: its official Stats API, a local stream of what happens in the match. It's off in the game until
//! PacketSendRate is above 0 in its settings file.
use super::{now_secs, Event, Hit, Src, Stop};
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

/// The settings file: the player's own one, else the one next to the game.
fn ini() -> Option<PathBuf> {
    let mut homes = vec![];
    if let Ok(h) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
        homes.push(PathBuf::from(&h).join("Documents"));
        homes.push(PathBuf::from(&h).join("OneDrive").join("Documents"));
    }
    for r in super::steam_roots() { homes.push(r.join("steamapps/compatdata/252950/pfx/drive_c/users/steamuser/Documents")); }
    let mut v: Vec<PathBuf> = homes.into_iter().map(|d| d.join("My Games/Rocket League/TAGame/Config/TAStatsAPI.ini")).collect();
    let games = super::steam_game("rocketleague").into_iter();
    #[cfg(windows)]
    let games = games.chain(epic_game());
    for g in games {
        v.push(g.join("TAGame/Config/TAStatsAPI.ini"));
        v.push(g.join("TAGame/Config/DefaultStatsAPI.ini"));
    }
    v.into_iter().find(|p| p.is_file())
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
    if let Some(f) = ini() {
        if let Ok(t) = std::fs::read_to_string(&f) { let _ = std::fs::write(&f, with_rate(&t, if old == "none" { "" } else { &old }).0); }
    }
    super::remember("rl_rate", "");
}

fn set_up() -> &'static str {
    let Some(f) = ini() else { return "Rocket League isn't installed on this PC (or wasn't started yet)" };
    let Ok(t) = std::fs::read_to_string(&f) else { return "Couldn't read the game's settings file" };
    let (new, old) = with_rate(&t, "4");
    // somebody else's overlay may need a faster one: any rate will do
    if old.parse::<f32>().is_ok_and(|r| r > 0.0) { return "Ready"; }
    if std::fs::write(&f, new).is_err() { return "Couldn't change the game's settings file"; }
    super::remember("rl_rate", if old.is_empty() { "none" } else { &old });
    "Set up. Restart the game once if it's open"
}

pub fn run(stop: Stop) {
    super::set_status(Src::Rocket, set_up());
    let addr = SocketAddr::from(([127, 0, 0, 1], PORT));
    while !stop.nap(4000) {
        let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_millis(300)) else { continue };
        let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
        super::set_status(Src::Rocket, "Connected");
        let (mut rl, mut b, mut buf) = (Rl::default(), Vec::new(), [0u8; 16384]);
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
}

impl Rl {
    fn feed(&mut self, v: &Value, now: f64) -> Vec<Hit> {
        let own;
        // the payload is an object, or the same as text
        let d = match &v["Data"] {
            Value::String(s) => {
                own = serde_json::from_str(s).unwrap_or(Value::Null);
                &own
            }
            o => o,
        };
        let mut out = vec![];
        match v["Event"].as_str().unwrap_or("") {
            "UpdateState" => {
                let g = &d["Game"];
                self.replay = g["bReplay"] == true;
                // only a spectator gets everybody's speed
                self.watching = d["Players"].as_array().is_some_and(|p| p.iter().any(|x| x.get("Speed").is_some()));
                if !self.replay && !self.watching && g["bHasTarget"] == true {
                    if let Some(n) = g["Target"]["Name"].as_str().filter(|n| !n.is_empty()) { self.me = n.into(); }
                }
            }
            "GoalReplayStart" => self.replay = true,
            "GoalReplayEnd" | "RoundStarted" | "CountdownBegin" => self.replay = false,
            "MatchCreated" | "MatchDestroyed" => *self = Rl::default(),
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
}
