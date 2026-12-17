//! Counter-Strike 2: Valve's Game State Integration. The game sends its state to a local address that a small file in
//! its cfg folder names. While you play, it only holds your own numbers.
use super::{now_secs, Event, Hit, Src, Stop};
use serde_json::Value;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

pub const EVENTS: &[Event] = &[
    ("auto_cs2_5", "Ace", true),
    ("auto_cs2_4", "4 kills in a round", true),
    ("auto_cs2_3", "3 kills in a round", true),
    ("auto_cs2_2", "2 kills in a round", false),
    ("auto_cs2_1", "Every kill", false),
    ("auto_cs2_knife", "Knife kill", true),
    ("auto_cs2_zeus", "Zeus kill", true),
];
const PORT: u16 = 47391;
const FILE: &str = "gamestate_integration_echo.cfg";

fn cfg_file() -> Option<PathBuf> {
    super::steam_game("Counter-Strike Global Offensive").map(|p| p.join("game").join("csgo").join("cfg").join(FILE))
}

fn cfg_text(token: &str) -> String {
    format!(
        "\"Echo auto-clips\"\n{{\n  \"uri\" \"http://127.0.0.1:{PORT}/\"\n  \"timeout\" \"3.0\"\n  \"buffer\" \"0.1\"\n  \"throttle\" \"0.1\"\n  \"heartbeat\" \"20.0\"\n  \"auth\" {{ \"token\" \"{token}\" }}\n  \"data\"\n  {{\n    \"provider\" \"1\"\n    \"map\" \"1\"\n    \"round\" \"1\"\n    \"player_id\" \"1\"\n    \"player_state\" \"1\"\n    \"player_weapons\" \"1\"\n  }}\n}}\n"
    )
}

/// Our file goes when the switch is turned off.
pub fn remove() {
    if let Some(f) = cfg_file() { let _ = std::fs::remove_file(f); }
}

pub fn run(stop: Stop) {
    let token = super::token();
    match cfg_file() {
        None => super::set_status(Src::Cs2, &super::not_found("Counter-Strike 2")),
        Some(f) => {
            let text = cfg_text(&token);
            if std::fs::read_to_string(&f).is_ok_and(|t| t == text) {
                super::set_status(Src::Cs2, "Ready");
            } else if std::fs::write(&f, text).is_ok() {
                super::set_status(Src::Cs2, "Set up. Restart the game once if it's open");
            } else {
                super::set_status(Src::Cs2, "Couldn't write into the game's cfg folder");
            }
        }
    }
    // switched off and on again at once: the old one needs a moment to let go of it
    let l = loop {
        if let Ok(l) = TcpListener::bind(("127.0.0.1", PORT)) { break l; }
        if stop.nap(3000) { return; }
        match TcpListener::bind(("127.0.0.1", PORT)) {
            Ok(l) => break l,
            Err(_) => super::set_status(Src::Cs2, "Another program uses the address Echo needs"),
        }
    };
    let _ = l.set_nonblocking(true);
    let mut st = Cs2::default();
    while !stop.nap(50) {
        while let Ok((s, _)) = l.accept() {
            if let Some(v) = request(s) {
                if v["auth"]["token"].as_str() != Some(&token) { continue; }
                super::set_status(Src::Cs2, "Connected");
                echo_core::playinfo::note_cs2(v["map"]["mode"].as_str()); // the Discord status
                for h in st.feed(&v, now_secs()) { super::hit(Src::Cs2, h); }
            }
        }
    }
}

/// One small HTTP request with a JSON body.
pub(super) fn request(mut s: TcpStream) -> Option<Value> {
    s.set_nonblocking(false).ok()?;
    s.set_read_timeout(Some(Duration::from_millis(700))).ok()?;
    let mut b = vec![];
    let mut buf = [0u8; 8192];
    let body = loop {
        let n = s.read(&mut buf).ok()?;
        if n == 0 { return None; }
        b.extend_from_slice(&buf[..n]);
        if b.len() > 512 * 1024 { return None; }
        let Some(i) = b.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
        let len = std::str::from_utf8(&b[..i]).ok()?.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:")?.trim().parse::<usize>().ok())?;
        if b.len() >= i + 4 + len { break b[i + 4..i + 4 + len].to_vec(); }
    };
    let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    serde_json::from_slice(&body).ok()
}

#[derive(Default)]
struct Cs2 {
    kills: Option<u64>,
    first: f64,
}

impl Cs2 {
    fn feed(&mut self, v: &Value, now: f64) -> Vec<Hit> {
        // a dead player's state is the one of whoever is being watched
        let me = v["provider"]["steamid"].as_str();
        let p = &v["player"];
        if me.is_none() || p["steamid"].as_str() != me { return vec![]; }
        let Some(k) = p["state"]["round_kills"].as_u64() else { return vec![] };
        let phase = v["map"]["phase"].as_str().unwrap_or("");
        let mode = v["map"]["mode"].as_str().unwrap_or("");
        let old = self.kills.replace(k);
        let Some(old) = old else { return vec![] };
        // no rounds in a deathmatch: it would count up for minutes
        if k <= old || phase == "warmup" || mode == "deathmatch" { return vec![]; }
        if old == 0 { self.first = now; }
        let mut out = vec![];
        let mut add = |key, label: &str, rank| out.push(Hit { key, label: label.into(), rank, from: self.first, at: now, wait: 8.0 });
        // 17 Dec 2026 (bug hunt 2, A3): multi-kills only where a round ends them - Arms Race and one-long-round servers
        // counted on, and every kill after the 4th saved an "Ace". There a kill is a kill.
        let rounds = mode.is_empty() || ["competitive", "casual", "scrimcomp2v2", "premier"].contains(&mode);
        match (k, rounds) {
            (1, _) | (_, false) => add("auto_cs2_1", "Kill", 1),
            (2, _) => add("auto_cs2_2", "2K", 2),
            (3, _) => add("auto_cs2_3", "3K", 3),
            (4, _) => add("auto_cs2_4", "4K", 4),
            (5, _) => add("auto_cs2_5", "Ace", 6),
            _ => {}
        }
        // "every kill" also keeps the second, third, ... when their own switches are off
        if k > 1 && rounds { add("auto_cs2_1", "Kill", 1); }
        let active = p["weapons"].as_object().and_then(|w| w.values().find(|x| x["state"] == "active"));
        if let Some(w) = active {
            if w["type"] == "Knife" { add("auto_cs2_knife", "Knife kill", 5); }
            if w["name"] == "weapon_taser" { add("auto_cs2_zeus", "Zeus kill", 5); }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn state(id: &str, kills: u64, phase: &str, weapon: &str, kind: &str) -> Value {
        json!({"provider": {"steamid": "1"}, "map": {"mode": "competitive", "phase": phase},
            "player": {"steamid": id, "state": {"round_kills": kills}, "weapons": {"weapon_0": {"name": weapon, "type": kind, "state": "active"}}}})
    }
    #[test]
    fn a_triple_starts_at_the_first_kill() {
        let mut c = Cs2::default();
        let f = |c: &mut Cs2, k, t| c.feed(&state("1", k, "live", "weapon_ak47", "Rifle"), t);
        assert!(f(&mut c, 0, 1.0).is_empty());
        f(&mut c, 1, 10.0);
        f(&mut c, 2, 14.0);
        let h = f(&mut c, 3, 20.0);
        assert_eq!((h[0].key, h[0].label.as_str(), h[0].from, h[0].at), ("auto_cs2_3", "3K", 10.0, 20.0));
        // the next round starts at 0 again
        assert!(f(&mut c, 0, 40.0).is_empty());
        assert_eq!(f(&mut c, 1, 50.0)[0].from, 50.0);
        f(&mut c, 2, 51.0);
        assert_eq!(f(&mut c, 5, 52.0)[0].label, "Ace");
    }
    #[test]
    fn not_while_watching_and_not_in_warmup() {
        let mut c = Cs2::default();
        c.feed(&state("1", 0, "live", "weapon_ak47", "Rifle"), 1.0);
        assert!(c.feed(&state("2", 4, "live", "weapon_ak47", "Rifle"), 2.0).is_empty());
        assert!(c.feed(&state("1", 1, "warmup", "weapon_ak47", "Rifle"), 3.0).is_empty());
    }
    #[test]
    fn arms_race_never_saves_an_ace() {
        let mut c = Cs2::default();
        let f = |c: &mut Cs2, k| {
            let mut v = state("1", k, "live", "weapon_ak47", "Rifle");
            v["map"]["mode"] = json!("gungameprogressive");
            c.feed(&v, k as f64)
        };
        f(&mut c, 0);
        for k in 1..=10 {
            let h = f(&mut c, k);
            assert!(h.iter().all(|h| h.label == "Kill"), "kill {k}: {h:?}");
        }
    }
    #[test]
    fn joining_in_the_middle_is_no_kill() {
        assert!(Cs2::default().feed(&state("1", 3, "live", "weapon_ak47", "Rifle"), 2.0).is_empty());
    }
    #[test]
    fn knife_and_zeus() {
        let mut c = Cs2::default();
        c.feed(&state("1", 0, "live", "weapon_knife", "Knife"), 1.0);
        assert!(c.feed(&state("1", 1, "live", "weapon_knife", "Knife"), 2.0).iter().any(|h| h.label == "Knife kill"));
        assert!(c.feed(&state("1", 2, "live", "weapon_taser", "Taser"), 3.0).iter().any(|h| h.label == "Zeus kill"));
    }
    #[test]
    fn the_request_is_read_whole_and_needs_the_token() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let a = l.local_addr().unwrap();
        let t = std::thread::spawn(move || request(l.accept().unwrap().0));
        let mut c = TcpStream::connect(a).unwrap();
        c.write_all(b"POST / HTTP/1.1\r\nContent-Type: application/json\r\nContent-Length: 27\r\n\r\n{\"auth\":").unwrap();
        std::thread::sleep(Duration::from_millis(50));
        c.write_all(b"{\"token\":\"abcdef\"}}").unwrap();
        assert_eq!(t.join().unwrap().unwrap()["auth"]["token"], "abcdef");
        assert!(cfg_text("x").contains("\"token\" \"x\""));
    }
}
