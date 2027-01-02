//! The game's icon in the Discord status.
//! echoclip.link has a list of games with an icon (cloud/site/game-icons/, made with cloud/tools/game_icons.py). Echo loads the whole list, so the server isn't told which game is played, and gives Discord the address of the
//! picture. A game that isn't in it, no list, or the switch `off:discord_icon`: the status shows Echo's logo, as before.
//!
//! The same pictures for the library: Echo takes a game's icon from the running game, so a game whose clips came from another app has none.
//! small.json holds all of them in one file, again so that the server isn't told which game somebody has.

use base64::Engine;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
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
pub fn key(name: &str) -> String {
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
    let game = game.strip_suffix(" on GeForce NOW").unwrap_or(game); // English for everybody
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

/// where the website's picture of a game's folder is kept on this PC (may not exist)
pub fn icon_file(folder: &str) -> PathBuf {
    at(&crate::settings::path().parent().map(|p| p.join("icons").join("site")).unwrap_or_default(), &key(folder))
}

fn at(dir: &Path, key: &str) -> PathBuf {
    dir.join(format!("{key}.png"))
}

/// goes up when pictures arrived: whoever showed a letter looks again
pub static CAME: AtomicU32 = AtomicU32::new(0);

/// A folder has no icon: is its game on the website's list, or did Steam install it here? Once per folder and run, in the background; the sidebar is drawn again when
/// the pictures are here.
pub fn missing(folder: &str) {
    static ASKED: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let k = key(folder);
    if k.is_empty() || cfg!(test) {
        return; // a test never loads anything
    }
    {
        let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        if asked.contains(&k) {
            return;
        }
        asked.push(k.clone());
    }
    let file = icon_file(folder);
    crate::lib_net::bg(
        move || fetch(&k, &file),
        |new| {
            if new {
                CAME.fetch_add(1, Ordering::Relaxed);
                crate::UI_SYNC.with(|f| {
                    if let Some(f) = f.borrow().as_ref() {
                        f(true)
                    }
                });
            }
        },
    );
}

/// true = the picture of `k` is there now
fn fetch(k: &str, file: &Path) -> bool {
    // one after the other: the first one brings the pictures of all games
    static ONE: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    let mut list = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let load = |name: &str| echo_core::net::get_json(&format!("{AT}{name}")).map_err(|e| echo_core::recorder::log_line(&format!("game icons: {e}"))).ok();
    let icons = &*list.get_or_insert_with(|| load("list.json").map(|v| read(&v)).unwrap_or_default());
    if !icons.contains_key(k) {
        return steam(k, file);
    }
    if !file.is_file() {
        let (Some(all), Some(dir)) = (load("small.json"), file.parent()) else { return false };
        let n = keep(icons, &all, dir);
        echo_core::recorder::log_line(&format!("game icons: {n} from the website"));
    }
    file.is_file()
}

/// not on the list: a game Steam installed here has its icon in Steam's folder
fn steam(k: &str, file: &Path) -> bool {
    let (Some(png), Some(dir)) = (crate::steampic::find(k), file.parent()) else { return false };
    let tmp = file.with_extension("tmp");
    let there = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&tmp, png)).and_then(|_| std::fs::rename(&tmp, file)).is_ok();
    if there {
        echo_core::recorder::log_line("game icons: one from Steam");
    }
    there
}

/// small.json's pictures as files, one for each name in the list
fn keep(icons: &HashMap<String, String>, small: &serde_json::Value, dir: &Path) -> usize {
    let _ = std::fs::create_dir_all(dir);
    let one = |(k, f): (&String, &String)| {
        let png = base64::engine::general_purpose::STANDARD.decode(small["pictures"][f.as_str()].as_str()?).ok()?;
        if k.is_empty() || *k != key(k) || !png.starts_with(b"\x89PNG\r\n\x1a\n") {
            return None;
        }
        let (to, tmp) = (at(dir, k), dir.join(format!("{k}.tmp")));
        std::fs::write(&tmp, png).ok()?;
        std::fs::rename(&tmp, &to).ok()
    };
    icons.iter().filter_map(one).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_small_pictures_become_files_and_nothing_else_does() {
        let png = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG\r\n\x1a\nrest");
        let small = serde_json::json!({ "pictures": { "cs-1.png": png, "bad-1.png": "bm8gcGljdHVyZQ==" } });
        let icons = HashMap::from([("counterstrike2", "cs-1.png"), ("cs2", "cs-1.png"), ("bad", "bad-1.png"), ("gone", "gone-1.png"), ("../up", "cs-1.png")].map(|(a, b)| (a.to_string(), b.to_string())));
        let dir = std::env::temp_dir().join(format!("echo-gamepic-{}", std::process::id()));
        assert_eq!(keep(&icons, &small, &dir), 2);
        assert!(at(&dir, &key("Counter-Strike 2")).is_file() && at(&dir, "cs2").is_file());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// the list as it is on the website
    #[test]
    fn games_find_their_picture() {
        let icons = read(&serde_json::from_str(include_str!("../../../cloud/site/game-icons/list.json")).unwrap());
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
