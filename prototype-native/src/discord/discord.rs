//! Echo's Discord Rich Presence.
//! "Playing Echo" + "Ready to clip" / "Clipping <game> with Echo" + "N clips saved", elapsed timer, "Get Echo" button. The picture is Echo's
//! logo, or the game's icon with the logo in its corner when echoclip.link has one (gamepic.rs). Talks to the local Discord app over its IPC pipe (no crate, no login, no token): echo-core's discordpipe.rs.
//! Settings > Sharing "Show in Discord" (discord_presence, on by default) + "Only while playing" (discord_game_only).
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

/// what Discord says when the mouse is on Echo's logo; English for everybody, like the lines beside it
const ABOUT: &str = "Echo - lightweight game clipper with instant replays";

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

/// what Discord shows; `pic` = the address of the game's icon
fn activity(game: Option<&str>, more: Option<&More>, pic: Option<&str>, since: u64) -> serde_json::Value {
    let n = CLIPS.load(Ordering::Relaxed);
    let (first, second) = match game {
        Some(g) => {
            let (first, second) = playinfo::lines(g, more, n);
            (with_echo(first), second)
        }
        None => ("Ready to clip".into(), playinfo::saved(n)),
    };
    let mut a = serde_json::json!({
        "type": 0,
        "timestamps": { "start": since },
        "assets": { "large_image": "echo", "large_text": ABOUT },
        "buttons": [ { "label": "Get Echo", "url": "https://echoclip.link" } ],
    });
    if let (Some(g), Some(at)) = (game, pic) {
        a["assets"] = serde_json::json!({ "large_image": at, "large_text": g, "small_image": "echo", "small_text": ABOUT });
    }
    a["details"] = first.into();
    if game.is_some() {
        // member list shows "Clipping <game> with Echo" instead of "Echo"
        a["status_display_type"] = 2.into();
    }
    if let Some(s) = second {
        a["state"] = s.into();
    }
    a
}

/// The member list shows this line alone, without the word Echo anywhere else. Discord takes 128 letters.
fn with_echo(line: String) -> String {
    if line.chars().count() <= 118 { line + " with Echo" } else { line } // English for everybody
}

/// how long a status goes without the game's icon after Discord said no to it
const NO_ICON: Duration = Duration::from_secs(3600);

/// Was it the game's icon that Discord didn't take? Only when it says so, or closes three times in a row right after getting one. One close alone is
/// a Discord that is restarted or logged out ("User logout"), and says nothing about the picture. `closes` starts again at 0 with each status it takes.
fn refused(e: &std::io::Error, closes: &mut u32) -> bool {
    let e = e.to_string(); // English for everybody
    *closes += e.starts_with("Discord closed") as u32;
    e.starts_with("Discord said") || *closes >= 3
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
            // when Discord refused a status with the game's icon
            let mut no_pic: Option<Instant> = None;
            let mut closes = 0;
            loop {
                std::thread::sleep(Duration::from_secs(2));
                let Some(rec) = crate::rec_core::rec() else { continue };
                let cfg = rec.settings();
                let game = rec.last_game.lock().ok().and_then(|g| g.as_ref().filter(|(_, t)| t.elapsed().as_secs() < 20).map(|(g, _)| g.clone()));
                // Settings > Sharing "Only while playing": hide the status when no game is detected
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
                let pic = cur_game.as_deref().filter(|_| no_pic.is_none_or(|t| t.elapsed() > NO_ICON) && !crate::crashmark::off("discord_icon")).and_then(crate::gamepic::of);
                let a = activity(cur_game.as_deref(), more.as_ref(), pic.as_deref(), game_since);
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
                    Ok(_) => (last_sent, closes) = (key, 0),
                    Err(e) => {
                        log(&format!("discord: update failed ({e}) - reconnecting"));
                        if pic.is_some() && refused(&e, &mut closes) {
                            log("discord: the status goes without the game's icon for an hour");
                            (no_pic, closes) = (Some(Instant::now()), 0);
                        }
                        pipe = None;
                    }
                }
            }
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_games_icon_has_echos_logo_in_its_corner() {
        let at = "https://echoclip.link/game-icons/minecraft-1.png";
        let a = activity(Some("Minecraft"), None, Some(at), 5);
        assert_eq!(a["details"], "Clipping Minecraft with Echo");
        assert_eq!((&a["assets"]["large_image"], &a["assets"]["small_image"]), (&at.into(), &"echo".into()));
        assert_eq!(a["assets"]["large_text"], "Minecraft");
        assert_eq!((&a["buttons"][0]["label"], &a["buttons"][0]["url"]), (&"Get Echo".into(), &"https://echoclip.link".into()));
        assert_eq!(a["timestamps"]["start"], 5);
        // no icon known, or no game: Echo's logo alone, as before
        for a in [activity(Some("Some game"), None, None, 5), activity(None, None, None, 5), activity(None, None, Some(at), 5)] {
            assert_eq!((&a["assets"]["large_image"], a["assets"].get("small_image")), (&"echo".into(), None));
        }
    }

    #[test]
    fn the_line_fits_into_discord() {
        assert_eq!(with_echo("Clipping Roblox".into()), "Clipping Roblox with Echo");
        for n in [100, 118, 119, 128] { assert!(with_echo("x".repeat(n)).len() <= 128); }
    }

    /// 26 Dec 2026: after logging out of Discord once, the icon stayed away until Echo's next start
    #[test]
    fn only_a_no_from_discord_takes_the_icon_away() {
        use std::io::{Error, ErrorKind};
        let logout = || Error::other(r#"Discord closed the connection: {"code":1000,"message":"User logout"}"#);
        let mut n = 0;
        assert!(refused(&Error::other("Discord said: {}"), &mut n));
        assert!(!refused(&logout(), &mut n) && !refused(&logout(), &mut n));
        // a Discord that went away without a word doesn't count
        assert!(!refused(&Error::new(ErrorKind::TimedOut, "no answer"), &mut n) && !refused(&ErrorKind::BrokenPipe.into(), &mut n));
        // the third one in a row, with no status taken in between
        assert!(refused(&logout(), &mut n));
    }
}
