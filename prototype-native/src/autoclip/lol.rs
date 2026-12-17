//! League of Legends: the Live Client Data API, a page the game itself serves on this PC while a match runs.
use super::{now_secs, Event, Hit, Src, Stop};
use echo_core::recorder::log_line;
use serde_json::Value;
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

pub const EVENTS: &[Event] = &[
    ("auto_lol_5", "Penta kill", true),
    ("auto_lol_4", "Quadra kill", true),
    ("auto_lol_3", "Triple kill", true),
    ("auto_lol_2", "Double kill", false),
    ("auto_lol_1", "Every kill", false),
    ("auto_lol_steal", "Stolen dragon, baron or herald", true),
    ("auto_lol_ace", "Team ace", true),
];
const BASE: &str = "https://127.0.0.1:2999/liveclientdata";

pub fn run(stop: Stop) {
    super::set_status(Src::Lol, "Waiting for a match");
    let addr = SocketAddr::from(([127, 0, 0, 1], 2999));
    let mut on: Option<(reqwest::blocking::Client, Lol)> = None;
    while !stop.nap(if on.is_some() { 1000 } else { 4000 }) {
        // no match, nobody listens: asking costs nothing
        if TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_err() {
            if on.take().is_some() { super::set_status(Src::Lol, "Waiting for a match"); }
            continue;
        }
        if on.is_none() {
            let Some(http) = client() else { continue };
            // no name while watching a match or a replay
            let Some(me) = get(&http, "activeplayername").and_then(|v| v.as_str().map(String::from)) else { continue };
            super::set_status(Src::Lol, "Connected");
            let mut l = Lol::new(&me);
            // every name the match knows this player by: eventdata was seen still naming players by their old summoner
            // name after Riot IDs came (17 Dec 2026, the Live Client Data's own issue list)
            if let Some(Value::Array(ps)) = get(&http, "playerlist") {
                l.also(&me, &ps);
            }
            log_line(&format!("auto-clips: League match found, {} name(s) for you", l.names.len()));
            on = Some((http, l));
        }
        if let Some((http, l)) = on.as_mut() {
            let Some(v) = get(http, "eventdata") else { continue };
            for h in l.feed(&v, now_secs()) { super::hit(Src::Lol, h); }
        }
    }
}

/// Only kept while a match runs. The game signs its page itself; nothing but this PC is ever asked.
fn client() -> Option<reqwest::blocking::Client> {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    reqwest::blocking::Client::builder().tls_danger_accept_invalid_certs(true).no_proxy().timeout(Duration::from_secs(3)).build().ok()
}

fn get(http: &reqwest::blocking::Client, p: &str) -> Option<Value> {
    serde_json::from_str(&http.get(format!("{BASE}/{p}")).send().ok()?.error_for_status().ok()?.text().ok()?).ok()
}

struct Lol {
    /// the names the events may use for this player
    names: Vec<String>,
    /// a kill by a name that isn't one of ours, said in the log once
    told: bool,
    seen: Option<i64>,
    streak: f64,
    /// the last kill and how many in this streak: a streak ends 10 s after a kill (30 s after the 4th)
    last: f64,
    n: u32,
}

impl Lol {
    /// "Name#TAG": the events only have the name
    fn new(me: &str) -> Lol {
        Lol { names: vec![me.split('#').next().unwrap_or(me).to_string()], told: false, seen: None, streak: 0.0, last: f64::NEG_INFINITY, n: 0 }
    }
    /// the active player's other names from playerlist (riotIdGameName, summonerName)
    fn also(&mut self, me: &str, ps: &[Value]) {
        let short = me.split('#').next().unwrap_or(me);
        let mine = ps.iter().find(|p| p["riotId"].as_str() == Some(me) || p["riotIdGameName"].as_str() == Some(short) || p["summonerName"].as_str() == Some(me));
        for k in ["riotIdGameName", "summonerName"] {
            if let Some(n) = mine.and_then(|p| p[k].as_str()).map(|n| n.split('#').next().unwrap_or(n)).filter(|n| !n.is_empty()) {
                if !self.names.iter().any(|x| x == n) { self.names.push(n.to_string()); }
            }
        }
    }
    fn feed(&mut self, v: &Value, now: f64) -> Vec<Hit> {
        let Some(ev) = v["Events"].as_array() else { return vec![] };
        let last = ev.iter().filter_map(|e| e["EventID"].as_i64()).max().unwrap_or(-1);
        let Some(seen) = self.seen.replace(last) else { return vec![] };
        // a new match counts from 0 again
        let seen = if last < seen { -1 } else { seen };
        let names = self.names.clone();
        let mine = |e: &Value, k: &str| e[k].as_str().map(|n| n.split('#').next().unwrap_or(n)).is_some_and(|n| names.iter().any(|x| x == n));
        // a kill whose name is none of ours is in the log once a match, with the names compared
        if !self.told {
            if let Some(e) = ev.iter().find(|e| e["EventID"].as_i64().is_some_and(|i| i > seen) && e["EventName"] == "ChampionKill" && !mine(e, "KillerName") && !mine(e, "VictimName")) {
                self.told = true;
                log_line(&format!("auto-clips: League kill by someone else (\"{}\" vs your {} name(s))", e["KillerName"].as_str().unwrap_or("?"), names.len()));
            }
        }
        let mut out = vec![];
        for e in ev.iter().filter(|e| e["EventID"].as_i64().is_some_and(|i| i > seen)) {
            let mut add = |key, label: &str, rank, from, wait| out.push(Hit { key, label: label.into(), rank, from, at: now, wait });
            let steal = e["Stolen"].as_str() == Some("True") || e["Stolen"].as_bool() == Some(true);
            match e["EventName"].as_str().unwrap_or("") {
                "ChampionKill" if mine(e, "KillerName") => {
                    // up to 10 s between the kills of a streak, 30 s for the last one. 17 Dec 2026 (bug hunt 2, A5):
                    // counted from the streak's FIRST kill, a double could start at an unrelated kill 20 s before
                    let limit = if self.n >= 4 { 31.0 } else { 11.0 };
                    if now - self.last > limit {
                        self.streak = now;
                        self.n = 0;
                    }
                    self.n += 1;
                    self.last = now;
                    add("auto_lol_1", "Kill", 1, now, 11.0);
                }
                "Multikill" if mine(e, "KillerName") => {
                    let from = if now - self.streak < 60.0 { self.streak } else { now };
                    match e["KillStreak"].as_i64().unwrap_or(0) {
                        2 => add("auto_lol_2", "Double kill", 2, from, 11.0),
                        3 => add("auto_lol_3", "Triple kill", 3, from, 11.0),
                        4 => add("auto_lol_4", "Quadra kill", 5, from, 31.0),
                        n if n >= 5 => add("auto_lol_5", "Penta kill", 7, from, 5.0),
                        _ => {}
                    }
                }
                "DragonKill" if steal && mine(e, "KillerName") => add("auto_lol_steal", "Dragon steal", 4, now, 8.0),
                "BaronKill" if steal && mine(e, "KillerName") => add("auto_lol_steal", "Baron steal", 6, now, 8.0),
                "HeraldKill" if steal && mine(e, "KillerName") => add("auto_lol_steal", "Herald steal", 4, now, 8.0),
                "Ace" if mine(e, "Acer") => add("auto_lol_ace", "Team ace", 4, now, 8.0),
                _ => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_new_events_and_only_mine() {
        let mut l = Lol::new("Riot Tuxedo#EUW");
        let mut ev = vec![json!({"EventID": 0, "EventName": "GameStart", "EventTime": 0.0}), json!({"EventID": 1, "EventName": "Multikill", "KillerName": "Riot Tuxedo", "KillStreak": 5})];
        // joined later: what was there already is old
        assert!(l.feed(&json!({"Events": ev}), 5.0).is_empty());
        ev.push(json!({"EventID": 2, "EventName": "ChampionKill", "KillerName": "Riot Tuxedo", "VictimName": "Riot Gene"}));
        ev.push(json!({"EventID": 3, "EventName": "ChampionKill", "KillerName": "Riot Gene", "VictimName": "Riot Tuxedo"}));
        let h = l.feed(&json!({"Events": ev}), 100.0);
        assert_eq!((h.len(), h[0].key), (1, "auto_lol_1"));
        ev.push(json!({"EventID": 4, "EventName": "Multikill", "KillerName": "Riot Tuxedo", "KillStreak": 3}));
        ev.push(json!({"EventID": 5, "EventName": "BaronKill", "Stolen": "True", "KillerName": "Riot Tuxedo"}));
        ev.push(json!({"EventID": 6, "EventName": "BaronKill", "Stolen": "False", "KillerName": "Riot Tuxedo"}));
        ev.push(json!({"EventID": 7, "EventName": "Ace", "Acer": "Riot Tuxedo", "AcingTeam": "ORDER"}));
        let h = l.feed(&json!({"Events": ev}), 112.0);
        assert_eq!(h.iter().map(|x| x.label.as_str()).collect::<Vec<_>>(), ["Triple kill", "Baron steal", "Team ace"]);
        // the clip starts at the streak's first kill
        assert_eq!(h[0].from, 100.0);
        assert!(l.feed(&json!({"Events": ev}), 113.0).is_empty());
    }
    #[test]
    fn a_double_starts_at_its_own_first_kill() {
        let mut l = Lol::new("Me#EUW");
        let kill = |id| json!({"EventID": id, "EventName": "ChampionKill", "KillerName": "Me"});
        let mut ev = vec![json!({"EventID": 0, "EventName": "GameStart"})];
        l.feed(&json!({"Events": ev}), 0.0);
        ev.push(kill(1));
        l.feed(&json!({"Events": ev}), 1.0);
        ev.push(kill(2));
        l.feed(&json!({"Events": ev}), 21.0);
        ev.push(kill(3));
        ev.push(json!({"EventID": 4, "EventName": "Multikill", "KillerName": "Me", "KillStreak": 2}));
        let h = l.feed(&json!({"Events": ev}), 29.0);
        let d = h.iter().find(|x| x.label == "Double kill").expect("a double");
        assert_eq!(d.from, 21.0);
    }

    #[test]
    fn an_old_summoner_name_in_the_events_still_counts() {
        let mut l = Lol::new("New Name#EUW");
        l.also("New Name#EUW", &[json!({"riotId": "New Name#EUW", "riotIdGameName": "New Name", "summonerName": "OldName"}),
            json!({"riotId": "Other#EUW", "riotIdGameName": "Other", "summonerName": "Other"})]);
        let mut ev = vec![json!({"EventID": 0, "EventName": "GameStart"})];
        l.feed(&json!({"Events": ev}), 0.0);
        ev.push(json!({"EventID": 1, "EventName": "ChampionKill", "KillerName": "OldName", "VictimName": "Other"}));
        assert_eq!(l.feed(&json!({"Events": ev}), 5.0).len(), 1);
    }

}
