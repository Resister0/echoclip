//! Dota 2: Valve's Game State Integration, the same way as Counter-Strike 2. The game only sends it with
//! -gamestateintegration in its launch options, so that's the one thing to set up in Steam.
use super::{now_secs, Event, Hit, Src, Stop};
use serde_json::Value;
use std::net::TcpListener;
use std::path::PathBuf;

pub const EVENTS: &[Event] = &[
    ("auto_dota_5", "Rampage", true),
    ("auto_dota_4", "Ultra kill", true),
    ("auto_dota_3", "Triple kill", true),
    ("auto_dota_2", "Double kill", false),
    ("auto_dota_1", "Every kill", false),
    ("auto_dota_win", "Victory", true),
    ("auto_dota_death", "Mark where you died", true),
];
const PORT: u16 = 47392;
const FILE: &str = "gamestate_integration_echo.cfg";
/// Dota's own multi-kill window: the next kill within 18 s counts on
const CHAIN: f64 = 18.0;
const FLAG: &str = "-gamestateintegration";

fn cfg_file() -> Option<PathBuf> {
    super::steam_game("dota 2 beta").map(|p| p.join("game").join("dota").join("cfg").join("gamestate_integration").join(FILE))
}

fn cfg_text(token: &str) -> String {
    format!(
        "\"Echo auto-clips\"\n{{\n  \"uri\" \"http://127.0.0.1:{PORT}/\"\n  \"timeout\" \"3.0\"\n  \"buffer\" \"0.1\"\n  \"throttle\" \"0.1\"\n  \"heartbeat\" \"20.0\"\n  \"auth\" {{ \"token\" \"{token}\" }}\n  \"data\"\n  {{\n    \"provider\" \"1\"\n    \"map\" \"1\"\n    \"player\" \"1\"\n  }}\n}}\n"
    )
}

pub fn remove() {
    if let Some(f) = cfg_file() { let _ = std::fs::remove_file(f); }
}

/// Has the launch option been added? Steam keeps it in each account's localconfig.vdf.
fn has_flag() -> bool {
    super::steam_roots().iter().any(|r| {
        std::fs::read_dir(r.join("userdata")).into_iter().flatten().flatten()
            .any(|u| std::fs::read_to_string(u.path().join("config").join("localconfig.vdf")).is_ok_and(|t| t.contains(FLAG)))
    })
}

pub fn run(stop: Stop) {
    let token = super::token();
    match cfg_file() {
        None => super::set_status(Src::Dota, &super::not_found("Dota 2")),
        Some(f) => {
            let text = cfg_text(&token);
            let same = std::fs::read_to_string(&f).is_ok_and(|t| t == text);
            let ok = same || f.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::write(&f, text).is_ok();
            super::set_status(Src::Dota, match (ok, has_flag(), same) {
                (false, ..) => "Couldn't write into the game's cfg folder",
                (true, false, _) => "Add -gamestateintegration to Dota 2's launch options in Steam (Properties > General)",
                (true, true, true) => "Ready",
                (true, true, false) => "Set up. Restart the game once if it's open",
            });
        }
    }
    let l = loop {
        if let Ok(l) = TcpListener::bind(("127.0.0.1", PORT)) { break l; }
        if stop.nap(3000) { return; }
        match TcpListener::bind(("127.0.0.1", PORT)) {
            Ok(l) => break l,
            Err(_) => super::set_status(Src::Dota, "Another program uses the address Echo needs"),
        }
    };
    let _ = l.set_nonblocking(true);
    let mut st = Dota::default();
    while !stop.nap(50) {
        while let Ok((s, _)) = l.accept() {
            if let Some(v) = super::cs2::request(s) {
                if v["auth"]["token"].as_str() != Some(&token) { continue; }
                super::set_status(Src::Dota, "Connected");
                for h in st.feed(&v, now_secs()) { super::hit(Src::Dota, h); }
            }
        }
    }
}

#[derive(Default)]
struct Dota {
    game: String,
    kills: Option<u64>,
    deaths: Option<u64>,
    /// kills in a row, each within CHAIN of the one before
    chain: u64,
    first: f64,
    last: f64,
    won: bool,
}

impl Dota {
    fn feed(&mut self, v: &Value, now: f64) -> Vec<Hit> {
        let p = &v["player"];
        let m = &v["map"];
        // watching a match or a replay sends every player (team2, team3, ...) and no "kills" of its own
        let Some(k) = p["kills"].as_u64() else { return vec![] };
        if p["activity"].as_str().is_some_and(|a| a != "playing") { return vec![]; }
        let game = m["matchid"].as_str().map(String::from).unwrap_or_else(|| m["matchid"].to_string());
        if game != self.game {
            *self = Dota { game, ..Default::default() };
        }
        let mut out = vec![];
        // the throne falls: the last seconds of the match
        let won = m["win_team"].as_str().is_some_and(|w| w != "none" && Some(w) == p["team_name"].as_str());
        if won && !self.won {
            out.push(Hit { key: "auto_dota_win", label: "Victory".into(), rank: 5, from: now - 10.0, at: now, wait: 4.0 });
        }
        self.won |= won;
        let state = m["game_state"].as_str().unwrap_or("");
        let live = state.ends_with("GAME_IN_PROGRESS") || state.ends_with("PRE_GAME");
        // a death is only marked (deaths.rs)
        if let Some(d) = p["deaths"].as_u64() {
            if self.deaths.replace(d).is_some_and(|old| d > old) && live {
                out.push(Hit { key: "auto_dota_death", label: "Death".into(), rank: 0, from: now, at: now, wait: 0.0 });
            }
        }
        let old = self.kills.replace(k);
        let Some(old) = old else { return out };
        if k <= old || !live { return out; }
        if now - self.last > CHAIN || self.chain == 0 {
            self.chain = 0;
            self.first = now;
        }
        // two kills can arrive in one update
        self.chain += k - old;
        self.last = now;
        let mut add = |key, label: &str, rank| out.push(Hit { key, label: label.into(), rank, from: self.first, at: now, wait: CHAIN });
        match self.chain {
            1 => add("auto_dota_1", "Kill", 1),
            2 => add("auto_dota_2", "Double kill", 2),
            3 => add("auto_dota_3", "Triple kill", 3),
            4 => add("auto_dota_4", "Ultra kill", 4),
            _ => add("auto_dota_5", "Rampage", 6),
        }
        // "every kill" also keeps the second, third, ... when their own switches are off
        if self.chain > 1 { add("auto_dota_1", "Kill", 1); }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn state(kills: u64, game_state: &str, win: &str) -> Value {
        json!({"provider": {"name": "Dota 2", "appid": 570}, "map": {"matchid": "7001", "game_state": game_state, "win_team": win},
            "player": {"activity": "playing", "kills": kills, "team_name": "radiant"}})
    }
    const LIVE: &str = "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS";
    #[test]
    fn kills_within_18_seconds_chain_up() {
        let mut d = Dota::default();
        assert!(d.feed(&state(0, LIVE, "none"), 1.0).is_empty());
        d.feed(&state(1, LIVE, "none"), 10.0);
        d.feed(&state(2, LIVE, "none"), 20.0);
        let h = d.feed(&state(3, LIVE, "none"), 35.0);
        assert_eq!((h[0].key, h[0].label.as_str(), h[0].from), ("auto_dota_3", "Triple kill", 10.0));
        // too late for the chain: a new one starts
        let h = d.feed(&state(4, LIVE, "none"), 60.0);
        assert_eq!((h[0].label.as_str(), h[0].from), ("Kill", 60.0));
        // two in one update, then three more
        d.feed(&state(6, LIVE, "none"), 62.0);
        d.feed(&state(7, LIVE, "none"), 65.0);
        assert_eq!(d.feed(&state(9, LIVE, "none"), 70.0)[0].label, "Rampage");
    }
    #[test]
    fn joining_late_watching_and_other_states_are_no_kill() {
        assert!(Dota::default().feed(&state(5, LIVE, "none"), 1.0).is_empty());
        let mut d = Dota::default();
        d.feed(&state(0, LIVE, "none"), 1.0);
        assert!(d.feed(&state(1, "DOTA_GAMERULES_STATE_POST_GAME", "none"), 2.0).is_empty());
        let watching = json!({"map": {"matchid": "7001", "game_state": LIVE}, "player": {"team2": {"player0": {"kills": 9}}}});
        assert!(d.feed(&watching, 3.0).is_empty());
    }
    #[test]
    fn a_win_once_and_a_new_match_starts_over() {
        let mut d = Dota::default();
        d.feed(&state(3, LIVE, "none"), 1.0);
        let h = d.feed(&state(3, "DOTA_GAMERULES_STATE_POST_GAME", "radiant"), 50.0);
        assert_eq!((h.len(), h[0].label.as_str(), h[0].from), (1, "Victory", 40.0));
        assert!(d.feed(&state(3, "DOTA_GAMERULES_STATE_POST_GAME", "radiant"), 51.0).is_empty());
        // a loss is no clip
        let mut d = Dota::default();
        assert!(d.feed(&state(0, "DOTA_GAMERULES_STATE_POST_GAME", "dire"), 1.0).is_empty());
        // the next match counts from its own 0
        let mut d = Dota::default();
        d.feed(&state(12, LIVE, "none"), 1.0);
        let next = json!({"map": {"matchid": "7002", "game_state": LIVE, "win_team": "none"}, "player": {"activity": "playing", "kills": 0, "team_name": "dire"}});
        assert!(d.feed(&next, 2.0).is_empty());
        assert_eq!(d.feed(&state(1, LIVE, "none").tap(|v| v["map"]["matchid"] = "7002".into()), 3.0)[0].label, "Kill");
    }
    #[test]
    fn a_death_is_marked_while_the_match_runs() {
        let mut d = Dota::default();
        let at = |n: u64, gs: &str| state(0, gs, "none").tap(|v| v["player"]["deaths"] = n.into());
        assert!(d.feed(&at(0, LIVE), 1.0).is_empty());
        let h = d.feed(&at(1, LIVE), 9.0);
        assert_eq!((h.len(), h[0].key, h[0].at), (1, "auto_dota_death", 9.0));
        assert!(d.feed(&at(1, LIVE), 10.0).is_empty());
        // joining with deaths already counted, or after the match: nothing
        let mut late = Dota::default();
        assert!(late.feed(&at(4, LIVE), 1.0).is_empty());
        assert!(late.feed(&at(5, "DOTA_GAMERULES_STATE_POST_GAME"), 2.0).is_empty());
    }
    #[test]
    fn the_file_names_the_port_and_token() {
        let t = cfg_text("x");
        assert!(t.contains("\"token\" \"x\"") && t.contains("47392") && t.contains("\"player\" \"1\""));
    }
    trait Tap { fn tap(self, f: impl FnOnce(&mut Self)) -> Self; }
    impl Tap for Value { fn tap(mut self, f: impl FnOnce(&mut Self)) -> Self { f(&mut self); self } }
}
