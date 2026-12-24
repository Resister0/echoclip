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
    ("auto_cs2_death", "Mark where you died", true),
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
                if round_done(&v) { super::no_more(Src::Cs2); }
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

/// the next kill of the round belongs to the clip this long
const WAIT: f64 = 14.0;

/// No more kills of mine in this round: it's over, or I'm dead
fn round_done(v: &Value) -> bool {
    let me = v["provider"]["steamid"].as_str();
    let (p, over) = (&v["player"], matches!(v["round"]["phase"].as_str(), Some("over" | "freezetime")));
    me.is_some() && (over || p["steamid"].as_str() != me || p["state"]["health"].as_u64() == Some(0))
}

#[derive(Default)]
struct Cs2 {
    kills: Option<u64>,
    first: f64,
    /// the last state of my own player had health left
    alive: bool,
}

impl Cs2 {
    fn feed(&mut self, v: &Value, now: f64) -> Vec<Hit> {
        // a dead player's state is the one of whoever is being watched
        let me = v["provider"]["steamid"].as_str();
        let p = &v["player"];
        let phase = v["map"]["phase"].as_str().unwrap_or("");
        let mode = v["map"]["mode"].as_str().unwrap_or("");
        if me.is_none() { return vec![]; }
        // a death: my health drops to 0, or the game shows someone else while I was alive (it does that right after
        // you die; a player who never was alive here - a spectator - never counts). Not in warmup or deathmatch.
        let mine = p["steamid"].as_str() == me;
        let hp = if mine { p["state"]["health"].as_u64() } else { Some(0) };
        let mut out = vec![];
        if hp == Some(0) && std::mem::take(&mut self.alive) && phase == "live" && mode != "deathmatch" {
            // a kill in the same moment as the death (a trade) comes in the same update: read on
            out.push(Hit { key: "auto_cs2_death", label: "Death".into(), rank: 0, from: now, at: now, wait: 0.0 });
        }
        if hp.is_some_and(|h| h > 0) { self.alive = true; }
        if !mine { return out; }
        let Some(k) = p["state"]["round_kills"].as_u64() else { return out };
        let old = self.kills.replace(k);
        let Some(old) = old else { return out };
        // no rounds in a deathmatch: it would count up for minutes
        if k <= old || phase == "warmup" || mode == "deathmatch" { return out; }
        if old == 0 { self.first = now; }
        // a round's kills belong together, so the clip waits for the next one longer than for other games. 8 s made two clips of many
        // rounds. A single kill, knife or Zeus starts at itself: with "every kill" on, a second clip had the first kill in it again
        let mut add = |key, label: &str, rank| {
            let alone = matches!(key, "auto_cs2_1" | "auto_cs2_knife" | "auto_cs2_zeus");
            out.push(Hit { key, label: label.into(), rank, from: if alone { now } else { self.first }, at: now, wait: WAIT })
        };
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
    fn hp(id: &str, health: u64, phase: &str) -> Value {
        json!({"provider": {"steamid": "1"}, "map": {"phase": phase, "mode": "competitive"},
            "player": {"steamid": id, "state": {"round_kills": 0, "health": health}}})
    }
    #[test]
    fn a_death_is_marked_once_and_only_while_playing() {
        let mut c = Cs2::default();
        assert!(c.feed(&hp("1", 100, "live"), 1.0).is_empty());
        let h = c.feed(&hp("1", 0, "live"), 5.0);
        assert_eq!((h.len(), h[0].key, h[0].at), (1, "auto_cs2_death", 5.0));
        // then the game shows a teammate: no second death
        assert!(c.feed(&hp("2", 80, "live"), 6.0).is_empty());
        // next round, alive again, killed: the switch to a teammate is the death
        c.feed(&hp("1", 100, "live"), 30.0);
        assert_eq!(c.feed(&hp("2", 100, "live"), 41.0)[0].key, "auto_cs2_death");
        // a spectator watching others never dies, nor does a death in warmup count
        let mut s = Cs2::default();
        assert!(s.feed(&hp("2", 100, "live"), 1.0).is_empty() && s.feed(&hp("3", 0, "live"), 2.0).is_empty());
        let mut w = Cs2::default();
        w.feed(&hp("1", 100, "warmup"), 1.0);
        assert!(w.feed(&hp("1", 0, "warmup"), 2.0).is_empty());
    }
    fn state(id: &str, kills: u64, phase: &str, weapon: &str, kind: &str) -> Value {
        json!({"provider": {"steamid": "1"}, "map": {"mode": "competitive", "phase": phase},
            "player": {"steamid": id, "state": {"round_kills": kills}, "weapons": {"weapon_0": {"name": weapon, "type": kind, "state": "active"}}}})
    }
    #[test]
    fn the_kill_you_traded_your_life_for_counts() {
        let mut c = Cs2::default();
        let at = |id: &str, health: u64, kills: u64| {
            let mut v = state(id, kills, "live", "weapon_ak47", "Rifle");
            v["player"]["state"]["health"] = json!(health);
            v
        };
        c.feed(&at("1", 100, 0), 1.0);
        c.feed(&at("1", 100, 2), 10.0);
        let h = c.feed(&at("1", 0, 3), 14.0);
        assert_eq!(h.iter().map(|h| h.key).take(2).collect::<Vec<_>>(), ["auto_cs2_death", "auto_cs2_3"]);
        assert!(c.feed(&at("2", 80, 4), 15.0).is_empty(), "a teammate's kills aren't mine");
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
    fn the_round_is_done_when_its_over_or_im_dead() {
        let v = |id: &str, hp: u64, round: &str| json!({"provider": {"steamid": "1"}, "round": {"phase": round}, "player": {"steamid": id, "state": {"health": hp}}});
        assert!(!round_done(&v("1", 40, "live")) && !round_done(&json!({})));
        assert!(round_done(&v("1", 40, "over")) && round_done(&v("1", 0, "live")) && round_done(&v("2", 100, "live")));
    }
    #[test]
    fn a_single_kill_starts_at_itself() {
        let mut c = Cs2::default();
        let f = |c: &mut Cs2, k, t| c.feed(&state("1", k, "live", "weapon_ak47", "Rifle"), t);
        f(&mut c, 0, 1.0);
        f(&mut c, 1, 10.0);
        let h = f(&mut c, 2, 45.0);
        assert_eq!(h.iter().map(|h| (h.key, h.from)).collect::<Vec<_>>(), [("auto_cs2_2", 10.0), ("auto_cs2_1", 45.0)]);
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
