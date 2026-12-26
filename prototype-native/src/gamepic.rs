//! The game's icon in the Discord status.
//! echoclip.link has a list of games with an icon (cloud/site/game-icons/, made with cloud/tools/game_icons.py). Echo loads the whole list, so the server isn't told which game is played, and gives Discord the address of the
//! picture. A game that isn't in it, no list, or the switch `off:discord_icon`: the status shows Echo's logo, as before.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const AT: &str = "https://echoclip.link/game-icons/";
/// the list is asked for again after this long, or after the shorter time when it didn't come
const FRESH: Duration = Duration::from_secs(24 * 3600);
const AGAIN: Duration = Duration::from_secs(3600);

struct List {
    icons: HashMap<String, String>,
    next: Option<Instant>,
}
static LIST: Mutex<Option<List>> = Mutex::new(None);

/// letters and numbers only, small: "SCP: Secret Laboratory" = "SCP Secret Laboratory"
fn key(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// name -> file, only names that can be a file of ours
fn read(v: &serde_json::Value) -> HashMap<String, String> {
    let ours = |f: &str| f.len() <= 64 && f.strip_suffix(".png").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'));
    let Some(m) = v["icons"].as_object() else { return HashMap::new() };
    m.iter().filter_map(|(k, f)| Some((k.clone(), f.as_str().filter(|f| ours(f))?.to_string()))).collect()
}

/// the picture's address for `game`
fn find(icons: &HashMap<String, String>, game: &str) -> Option<String> {
    let game = game.strip_suffix(" on GeForce NOW").unwrap_or(game);
    icons.get(&key(game)).map(|f| format!("{AT}{f}"))
}

/// The address of the game's picture, None = not known (yet). Loads the list in the background when it's time.
pub fn of(game: &str) -> Option<String> {
    let mut g = LIST.lock().unwrap_or_else(|e| e.into_inner());
    let l = g.get_or_insert_with(|| List { icons: HashMap::new(), next: None });
    if l.next.is_none_or(|t| Instant::now() >= t) {
        l.next = Some(Instant::now() + AGAIN);
        std::thread::spawn(|| match echo_core::net::get_json(&format!("{AT}list.json")) {
            Ok(v) => {
                let icons = read(&v);
                if !icons.is_empty() {
                    *LIST.lock().unwrap_or_else(|e| e.into_inner()) = Some(List { icons, next: Some(Instant::now() + FRESH) });
                }
            }
            Err(e) => echo_core::recorder::log_line(&format!("discord: no list of game pictures ({e})")),
        });
    }
    find(&l.icons, game)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the list as it is on the website
    #[test]
    fn games_find_their_picture() {
        let icons = read(&serde_json::from_str(include_str!("../../cloud/site/game-icons/list.json")).unwrap());
        for g in ["Minecraft", "Roblox", "FiveM", "Valorant", "Counter-Strike 2", "SCP: Secret Laboratory", "SCP Secret Laboratory", "Resident Evil 4 on GeForce NOW"] {
            let at = find(&icons, g).unwrap_or_else(|| panic!("{g} has no picture"));
            assert!(at.starts_with("https://echoclip.link/game-icons/") && at.len() < 128, "{at}");
        }
        assert_eq!(find(&icons, "A game nobody knows"), None);
        assert_eq!(find(&icons, ""), None);
    }

    #[test]
    fn only_our_own_files_are_taken() {
        let v = serde_json::json!({ "icons": { "a": "a-1.png", "b": "../b.png", "c": "https://x.y/c.png", "d": 4, "e": ".png", "f": "f.gif" } });
        assert_eq!(read(&v), HashMap::from([("a".to_string(), "a-1.png".to_string())]));
        assert!(read(&serde_json::json!("nothing")).is_empty());
    }
}
