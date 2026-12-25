//! Echo's Discord Rich Presence.
//! "Playing Echo" + "Ready to clip" / "Clipping <game>" + "N clips saved", elapsed timer, Echo logo, "Get Echo"
//! button. Talks to the local Discord app over its IPC pipe (no crate, no login, no token): echo-core's discordpipe.rs.
//! Settings > App "Show in Discord" (discord_presence, on by default) + "Only while playing" (discord_game_only).
//! "Show server and game mode" (discord_details): "Clipping <FiveM server>", "Clipping Counter-Strike 2 (Competitive)" -
//! echo-core's playinfo.rs finds the words; the server switch `off:discord_details` turns it off.
//! Nothing is sent when Discord isn't running; on quit Discord clears the status itself (pipe closes).
//! Started only by the Echo that records (rec_core::wire), so two copies never fight over the status.

use echo_core::discordpipe::{connect, places, send, Pipe};
use echo_core::playinfo::{self, More};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Developer Portal app "Echo" (public id, not a secret). Art asset key "echo" = the logo.
const CLIENT_ID: &str = "1568425616208953395";

/// clips saved since Echo started (rec_core's save bumps it)
pub static CLIPS: AtomicU32 = AtomicU32::new(0);

/// how often the same status is sent again
const AGAIN: Duration = Duration::from_secs(120);

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// the open windows as (program, title), for FiveM's server name. Linux has no FiveM.
fn titles() -> Vec<(String, String)> {
    #[cfg(windows)]
    return echo_core::winutil::open_windows().into_iter().map(|(_, exe, title)| (exe, title)).collect();
    #[cfg(not(windows))]
    Vec::new()
}

/// what Discord shows
fn activity(game: Option<&str>, more: Option<&More>, since: u64) -> serde_json::Value {
    let n = CLIPS.load(Ordering::Relaxed);
    let (first, second) = match game {
        Some(g) => playinfo::lines(g, more, n),
        None => ("Ready to clip".into(), playinfo::saved(n)),
    };
    let mut a = serde_json::json!({
        "type": 0,
        "timestamps": { "start": since },
        "assets": { "large_image": "echo", "large_text": "Echo - instant replays and clips" },
        "buttons": [ { "label": "Get Echo", "url": "https://echoclip.link" } ],
    });
    a["details"] = first.into();
    if game.is_some() {
        // member list shows "Clipping <game>" instead of "Echo"
        a["status_display_type"] = 2.into();
    }
    if let Some(s) = second {
        a["state"] = s.into();
    }
    a
}

pub fn start() {
    let log = echo_core::recorder::log_line;
    std::thread::Builder::new()
        .name("discord".into())
        .spawn(move || {
            let started = now_ms();
            let mut pipe: Option<Pipe> = None;
            // the usual Discord was there but too slow, so another one shows the status: the usual one's places, asked again later
            let mut usual: Vec<String> = vec![];
            let mut last_sent = String::new();
            let mut last_try = Instant::now() - Duration::from_secs(60);
            let mut last_send = Instant::now() - Duration::from_secs(60);
            let mut cur_game: Option<String> = None;
            let mut game_since = started;
            let mut logged_missing = String::new();
            let mut more: Option<More> = None;
            let mut looked: Option<Instant> = None;
            let mut said_more = false;
            loop {
                std::thread::sleep(Duration::from_secs(2));
                let Some(rec) = crate::rec_core::rec() else { continue };
                let cfg = rec.settings();
                let game = rec.last_game.lock().ok().and_then(|g| g.as_ref().filter(|(_, t)| t.elapsed().as_secs() < 20).map(|(g, _)| g.clone()));
                // Settings > App "Only while playing": hide the status when no game is detected
                let on = cfg.discord_presence && (!cfg.discord_game_only || game.is_some());
                if game != cur_game {
                    game_since = if game.is_some() { now_ms() } else { started };
                    cur_game = game.clone();
                    (more, looked) = (None, None);
                }
                if !on {
                    if let Some(mut p) = pipe.take() {
                        let _ = send(&mut p, 1, &serde_json::json!({ "cmd": "SET_ACTIVITY", "args": { "pid": std::process::id() }, "nonce": now_ms().to_string() }));
                        log("discord: status cleared");
                    }
                    last_sent.clear();
                    continue;
                }
                if pipe.is_none() {
                    if last_try.elapsed() < Duration::from_secs(20) {
                        continue;
                    }
                    last_try = Instant::now();
                    match connect(&places(), CLIENT_ID) {
                        // the server's switch: only the first Discord that is there, as before 25 Dec 2026
                        Ok(f) if !f.before.is_empty() && crate::crashmark::off("discord_next") => continue,
                        Ok(f) => {
                            // without the name: a sent log can be read by anyone with its link
                            log(if f.before.is_empty() { "discord: connected" } else { "discord: connected, not with the first one that is there" });
                            logged_missing.clear();
                            (pipe, usual) = (Some(f.pipe), f.before);
                            last_sent.clear();
                        }
                        Err(why) => {
                            let line = if why.is_empty() { "discord: Discord isn't running (no status shown)".into() } else { format!("discord: no status, it runs but didn't take the call ({})", why.join("; ")) };
                            if line != logged_missing {
                                log(&line);
                                logged_missing = line;
                            }
                            continue;
                        }
                    }
                }
                match cur_game.as_deref().filter(|_| cfg.discord_details && !crate::crashmark::off("discord_details")) {
                    // going through the windows takes a few ms: every 10 s is plenty for a server name
                    Some(g) if playinfo::reads_titles(g) && looked.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) => {}
                    Some(g) => {
                        more = playinfo::more(g, titles);
                        looked = Some(Instant::now());
                    }
                    None => (more, looked) = (None, None),
                }
                if more.is_some() && !said_more {
                    said_more = true;
                    log("discord: the status shows more than the game (its server or mode)"); // never which one: the log can be sent
                }
                let a = activity(cur_game.as_deref(), more.as_ref(), game_since);
                let key = a.to_string();
                // Discord allows ~5 updates / 20 s. The same one again every two minutes: a Discord that loaded its window anew has forgotten it
                if key == last_sent && (last_send.elapsed() < AGAIN || crate::crashmark::off("discord_next")) || last_send.elapsed() < Duration::from_secs(5) {
                    continue;
                }
                let msg = serde_json::json!({ "cmd": "SET_ACTIVITY", "args": { "pid": std::process::id(), "activity": a }, "nonce": now_ms().to_string() });
                last_send = Instant::now();
                if key == last_sent && !usual.is_empty() {
                    // back to the usual one as soon as it answers; the other one's status goes when its pipe closes
                    if let Ok(f) = connect(&usual, CLIENT_ID) {
                        log("discord: back with the first one");
                        (pipe, usual) = (Some(f.pipe), f.before);
                    }
                }
                let Some(p) = pipe.as_mut() else { continue };
                match send(p, 1, &msg) {
                    Ok(_) => last_sent = key,
                    Err(e) => {
                        log(&format!("discord: update failed ({e}) - reconnecting"));
                        pipe = None;
                    }
                }
            }
        })
        .ok();
}
