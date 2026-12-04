//! League of Legends: the Live Client Data API, a page the game itself serves on this PC while a match runs.
use super::{now_secs, Event, Hit, Src, Stop};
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
            on = Some((http, Lol::new(&me)));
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
    me: String,
    seen: Option<i64>,
    streak: f64,
}

impl Lol {
    /// "Name#TAG": the events only have the name
    fn new(me: &str) -> Lol {
        Lol { me: me.split('#').next().unwrap_or(me).to_string(), seen: None, streak: 0.0 }
    }
    fn feed(&mut self, v: &Value, now: f64) -> Vec<Hit> {
        let Some(ev) = v["Events"].as_array() else { return vec![] };
        let last = ev.iter().filter_map(|e| e["EventID"].as_i64()).max().unwrap_or(-1);
        let Some(seen) = self.seen.replace(last) else { return vec![] };
        // a new match counts from 0 again
        let seen = if last < seen { -1 } else { seen };
        let mine = |e: &Value, k: &str| e[k].as_str().map(|n| n.split('#').next().unwrap_or(n)) == Some(self.me.as_str());
        let mut out = vec![];
        for e in ev.iter().filter(|e| e["EventID"].as_i64().is_some_and(|i| i > seen)) {
            let mut add = |key, label: &str, rank, from, wait| out.push(Hit { key, label: label.into(), rank, from, at: now, wait });
            let steal = e["Stolen"].as_str() == Some("True") || e["Stolen"].as_bool() == Some(true);
            match e["EventName"].as_str().unwrap_or("") {
                "ChampionKill" if mine(e, "KillerName") => {
                    // up to 10 s between the kills of a streak, 30 s for the last one
                    if now - self.streak > 31.0 { self.streak = now; }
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
}
