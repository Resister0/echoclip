//! "Continue with Discord" in the Echo Cloud sign-in, the part without the window: opens Discord's "allow Echo?" page
//! in the browser and asks the server every 2 seconds until the browser is done (up to 10 minutes, or until Cancel).
//! The token comes straight from the server to Echo; the browser only ever sees a hash. The box is in cloud.rs (ec_discord).

use crate::rec_core::rec;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const TITLE: &str = "Finish in your browser";
/// the waiting box's text with the code. The browser asks "does Echo show this code?" before it signs Echo in, so a
/// sign-in link someone else sent can't hand them your account (15 Dec 2026, cloud/src/discordauth.js)
pub fn msg(code: &str) -> String {
    format!("Allow Echo on Discord's page in your browser. When it asks, check that it shows the code {code}. Echo signs in by itself as soon as you're done.")
}

/// the code from the hash the browser gets: its first 8 letters as XXXX-XXXX (the server's echoCode())
pub fn code(hash: &str) -> String {
    let h = hash.get(..8).unwrap_or(hash).to_uppercase();
    match h.get(..4) {
        Some(a) => format!("{a}-{}", &h[4..]),
        None => h,
    }
}
/// the two sign-in buttons in Settings > Cloud (their act names come from settings.rs)
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SignIn {
    Email,
    Discord,
}
impl SignIn {
    pub fn parse(act: &str) -> Option<Self> {
        [("ecsignin", Self::Email), ("ecdiscord", Self::Discord)].into_iter().find(|(k, _)| *k == act).map(|(_, v)| v)
    }
}

const EVERY: Duration = Duration::from_secs(2);
const LONGEST: Duration = Duration::from_secs(600);

/// stop asking: too long, or the server couldn't be reached several times in a row
fn give_up(waited: Duration, errors_in_a_row: u32) -> bool {
    waited >= LONGEST || errors_in_a_row >= 5
}

/// "run out" from the server ends the wait only once it knew this sign-in: the browser opens Discord's page a moment
/// after Echo starts asking, and until then the server has never heard of it
fn run_out(seen: bool, waited: Duration) -> bool {
    seen || waited >= Duration::from_secs(120)
}

/// the whole sign-in, in the background: opens Discord's page, then waits for the browser. `stop` = Cancel.
/// Opening asks the server first, which took 2.5 s on a slow connection and held the window (13 Dec 2026).
/// (secret, hash) = echocloud_discord_keys(), made before the box opens so it can show the code.
pub fn run(stop: &AtomicBool, secret: &str, hash: &str) -> Result<String, String> {
    let rc = rec().ok_or_else(|| "Echo Cloud didn't sign you in. Try again.".to_string())?;
    let url = rc.echocloud_discord_begin(hash)?;
    if stop.load(Ordering::Relaxed) {
        return Err(String::new()); // cancelled before the page opened: no browser any more
    }
    crate::open_url(&url);
    wait(secret, stop)
}

/// asks until the browser is done, then connects Echo Cloud with that token. Err("") = cancelled.
fn wait(secret: &str, stop: &AtomicBool) -> Result<String, String> {
    let rc = rec().ok_or_else(String::new)?;
    let (from, mut errors, mut seen) = (Instant::now(), 0, false);
    crate::lib_net::log_line("discord sign-in: waiting for the browser");
    loop {
        if stop.load(Ordering::Relaxed) {
            crate::lib_net::log_line("discord sign-in: cancelled");
            return Err(String::new());
        }
        match rc.echocloud_discord_poll(secret) {
            Ok(Some((token, email))) => {
                crate::lib_net::log_line("discord sign-in: the browser is done, connecting");
                if let Err(e) = rc.cloud_connect("echocloud", &email, &token, "", &Default::default()) {
                    crate::lib_net::log_line(&format!("discord sign-in: connecting failed: {e}"));
                    return Err(e);
                }
                return Ok(email);
            }
            Ok(None) => (errors, seen) = (0, true),
            // "run out" from the server ends it; a lost connection is tried again a few times
            Err(e) if e.contains("run out") && run_out(seen, from.elapsed()) => {
                crate::lib_net::log_line(&format!("discord sign-in: {e}"));
                return Err(e);
            }
            Err(e) if e.contains("run out") => {}
            Err(e) => {
                crate::lib_net::log_line(&format!("discord sign-in: asking failed: {e}"));
                errors += 1;
            }
        }
        if give_up(from.elapsed(), errors) {
            return Err("Signing in with Discord took too long. Try again.".into());
        }
        std::thread::sleep(EVERY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn asks_for_ten_minutes_and_through_short_drops() {
        assert!(!give_up(Duration::from_secs(30), 0));
        assert!(!give_up(Duration::from_secs(30), 4));
        assert!(give_up(Duration::from_secs(30), 5));
        assert!(give_up(Duration::from_secs(600), 0));
    }
    #[test]
    fn run_out_only_after_the_browser_got_there() {
        assert!(!run_out(false, Duration::from_secs(1)));
        assert!(run_out(true, Duration::from_secs(1)));
        assert!(run_out(false, Duration::from_secs(120)));
    }
    #[test]
    fn the_code_matches_the_browsers() {
        // the server's echoCode() of the same hash (cloud/test/discordauth.test.mjs)
        assert_eq!(code("3fa9c210aaaa"), "3FA9-C210");
        assert_eq!(code("ab"), "AB");
        assert!(msg("3FA9-C210").contains("3FA9-C210"));
    }
    #[test]
    fn the_two_sign_in_buttons() {
        assert_eq!(SignIn::parse("ecsignin"), Some(SignIn::Email));
        assert_eq!(SignIn::parse("ecdiscord"), Some(SignIn::Discord));
        assert_eq!(SignIn::parse("ecsignout"), None);
    }
}
