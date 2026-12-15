//! What the Discord status says besides the game's name: the FiveM server you're on ("Clipping SADRP") and the mode you play
//! in Counter-Strike 2 ("Clipping Counter-Strike 2 (Competitive)"). Only the status uses it, never a clip's name or folder.
//!
//! FiveM writes the server into its window's title ("FiveM® by Cfx.re - <server>"), which Windows hands to any program: Echo
//! doesn't look into the game. Counter-Strike 2 tells its mode in the state it sends for auto-clips (autoclip/cs2.rs).
//! Anything unclear shows the game's name alone, as before. Tests run everywhere.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// more than the plain name of the game
#[derive(Debug, Clone, PartialEq)]
pub enum More {
    Server(String),
    Mode(&'static str),
}

const FIVEM: &str = "FiveM";
const CS2: &str = "Counter-Strike 2";
/// a server's name is cut after this many letters (Discord takes 128 for the whole line)
const LONGEST: usize = 60;
/// Counter-Strike 2 sends its state at least every 20 s; older than this and the game is closed
const MODE_HOLDS: Duration = Duration::from_secs(50);

static MODE: Mutex<Option<(&'static str, Instant)>> = Mutex::new(None);

/// the game's state said this mode (None = in the menu)
pub fn note_cs2(mode: Option<&str>) {
    *MODE.lock().unwrap_or_else(|e| e.into_inner()) = mode.and_then(cs2_mode).map(|m| (m, Instant::now()));
}

/// Valve's names for the modes, as the game's own menu calls them. Premier says "competitive" too.
fn cs2_mode(raw: &str) -> Option<&'static str> {
    Some(match raw {
        "competitive" => "Competitive",
        "scrimcomp2v2" => "Wingman",
        "casual" => "Casual",
        "deathmatch" => "Deathmatch",
        "gungameprogressive" => "Arms Race",
        _ => return None,
    })
}

/// does `game` need the window titles read (FiveM only)?
pub fn reads_titles(game: &str) -> bool {
    game == FIVEM
}

/// what to add for `game`; `titles` = (program, window title) of the open windows, asked only when the game needs them
pub fn more(game: &str, titles: impl FnOnce() -> Vec<(String, String)>) -> Option<More> {
    match game {
        FIVEM => titles().iter().filter(|(exe, _)| exe.to_ascii_lowercase().starts_with("fivem")).find_map(|(_, t)| fivem_server(t)).map(More::Server),
        CS2 => MODE.lock().unwrap_or_else(|e| e.into_inner()).filter(|(_, at)| at.elapsed() < MODE_HOLDS).map(|(m, _)| More::Mode(m)),
        _ => None,
    }
}

/// "3 clips saved", nothing before the first one
pub fn saved(clips: u32) -> Option<String> {
    (clips > 0).then(|| format!("{clips} clip{} saved", if clips == 1 { "" } else { "s" }))
}

/// The status's two lines. The first one also stands in the member list.
pub fn lines(game: &str, more: Option<&More>, clips: u32) -> (String, Option<String>) {
    let saved = saved(clips);
    match more {
        Some(More::Server(s)) => (format!("Clipping {s}"), Some(saved.map_or(game.to_string(), |n| format!("{game} · {n}")))),
        Some(More::Mode(m)) => (format!("Clipping {game} ({m})"), saved),
        None => (format!("Clipping {game}"), saved),
    }
}

/// the server's name out of FiveM's window title
fn fivem_server(title: &str) -> Option<String> {
    let (_, name) = title.split_once("by Cfx.re - ")?;
    tidy(name)
}

/// Server names are small adverts: "^1[EU] SADRP ^7| Serious RP | discord.gg/sadrp | 24/7". What's left is the first part that
/// is a name: no colour codes, no tags in brackets, no link and no address.
fn tidy(raw: &str) -> Option<String> {
    let mut s = String::new();
    let mut it = raw.chars().filter(|c| !c.is_control()).peekable();
    while let Some(c) = it.next() {
        if c == '^' && it.peek().is_some_and(char::is_ascii_digit) {
            it.next();
        } else {
            s.push(c);
        }
    }
    let s = s.replace(" - ", "|").replace(" – ", "|");
    s.split(['|', '•', '·', '»', '«', '│', '┃', '★', '✦', '➤']).find_map(|part| {
        let part = no_tags(part);
        let part = part.split_whitespace().collect::<Vec<_>>().join(" ");
        let named = part.chars().filter(|c| c.is_alphanumeric()).count() >= 2 && part.chars().any(char::is_alphabetic);
        (named && !part.split(' ').any(is_link)).then(|| short(&part))
    })
}

/// "[EU] SADRP (18+)" -> "SADRP"
fn no_tags(s: &str) -> String {
    let mut depth = 0;
    s.chars().filter(|c| match c {
        '[' | '(' | '{' => { depth += 1; false }
        ']' | ')' | '}' => { depth = (depth - 1).max(0); false }
        _ => depth == 0,
    }).collect()
}

/// a web address or an IP: "discord.gg/x", "sadrp.com", "10.0.0.5:30120" - not "4.0" or "St."
fn is_link(word: &str) -> bool {
    let w = word.trim_end_matches(['.', ',', '!', ':']);
    if w.contains("://") || w.to_ascii_lowercase().starts_with("www.") {
        return true;
    }
    let host = w.split(['/', ':']).next().unwrap_or(w);
    let parts: Vec<&str> = host.split('.').collect();
    let number = |p: &&str| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit());
    let last = parts[parts.len() - 1];
    (parts.len() == 4 && parts.iter().all(|p| number(&p)))
        || (parts.len() > 1 && parts.iter().all(|p| !p.is_empty()) && last.len() >= 2 && last.chars().all(|c| c.is_ascii_alphabetic()))
}

fn short(s: &str) -> String {
    if s.chars().count() <= LONGEST {
        return s.to_string();
    }
    let cut: String = s.chars().take(LONGEST).collect();
    format!("{}…", cut.rsplit_once(' ').map_or(cut.as_str(), |(a, _)| a).trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(exe: &str, t: &str) -> Vec<(String, String)> {
        vec![("Discord".into(), "FiveM by Cfx.re - not the game".into()), (exe.into(), t.into())]
    }

    #[test]
    fn the_server_comes_out_of_fivems_title() {
        let on = |t: &str| more("FiveM", || win("FiveM_b3889_GTAProcess", t));
        assert_eq!(on("FiveM® by Cfx.re - SADRP"), Some(More::Server("SADRP".into())));
        assert_eq!(on("FiveM® by Cfx.re - ^1[EU] SADRP ^7| Serious RP | discord.gg/sadrp"), Some(More::Server("SADRP".into())));
        // the menu, the loading window, a title that changed its form: the game's name alone
        for t in ["FiveM® by Cfx.re", "FiveM", "Grand Theft Auto V", "FiveM® by Cfx.re - "] {
            assert_eq!(on(t), None, "{t}");
        }
        // another program's window says nothing about the game, and no other game asks for the titles
        assert_eq!(more("FiveM", || win("chrome", "FiveM® by Cfx.re - SADRP")), None);
        assert_eq!(more("GTA V", || panic!("titles read for another game")), None);
    }

    #[test]
    fn only_the_name_is_left() {
        for (raw, want) in [
            ("San Andreas Department RP", Some("San Andreas Department RP")),
            ("NoPixel 4.0 | WL", Some("NoPixel 4.0")),
            ("St. Louis RP - Season 2", Some("St. Louis RP")),
            ("www.sadrp.com | SADRP", Some("SADRP")),
            ("sadrp.gg | [ENG] SADRP (18+) | QBCore", Some("SADRP")),
            ("★ Ночной Город RP ★", Some("Ночной Город RP")),
            ("10.0.0.5:30120", None), // a friend's server without a name: never its address
            ("sadrp.com/join", None),
            ("^1^2 | [EU] | !!", None),
            ("24/7", None),
        ] {
            assert_eq!(tidy(raw).as_deref(), want, "{raw}");
        }
        let long = tidy(&"Roleplay ".repeat(20)).unwrap();
        assert!(long.chars().count() <= LONGEST + 1 && long.ends_with("Roleplay…"), "{long}");
    }

    #[test]
    fn cs2s_mode_shows_until_the_menu() {
        let now = || more("Counter-Strike 2", Vec::new);
        note_cs2(Some("competitive"));
        assert_eq!(now(), Some(More::Mode("Competitive")));
        assert_eq!(more("Counter-Strike: Source", Vec::new), None);
        note_cs2(Some("scrimcomp2v2"));
        assert_eq!(now(), Some(More::Mode("Wingman")));
        note_cs2(Some("a mode of next year"));
        assert_eq!(now(), None);
        note_cs2(Some("casual"));
        note_cs2(None);
        assert_eq!(now(), None);
    }

    #[test]
    fn the_status_lines() {
        let s = More::Server("SADRP".into());
        assert_eq!(lines("FiveM", Some(&s), 0), ("Clipping SADRP".into(), Some("FiveM".into())));
        assert_eq!(lines("FiveM", Some(&s), 3), ("Clipping SADRP".into(), Some("FiveM · 3 clips saved".into())));
        assert_eq!(lines("Counter-Strike 2", Some(&More::Mode("Wingman")), 1), ("Clipping Counter-Strike 2 (Wingman)".into(), Some("1 clip saved".into())));
        assert_eq!(lines("Rust", None, 0), ("Clipping Rust".into(), None));
    }
}
