//! Settings > Games > Add a game, the logic: what the pick list shows, and which program and name an answer means.
//! For a game Echo doesn't notice by itself (played in a window, not on its list); from then on Echo treats that
//! program as the game (echo-core recorder/mygames.rs). The dialogs are lib_set.rs add_game_dialog. 8 Dec 2026.

use echo_core::recorder::Program;

/// The first dialog's text: with or without programs to pick from
pub fn intro(empty: bool) -> &'static str {
    if empty {
        "Start the game, then come back here - or type the game's program name (the .exe file, e.g. mygame.exe)."
    } else {
        "Pick the game from the programs open now, or type its program name (the .exe file, e.g. mygame.exe)."
    }
}

/// The pick list's rows: (name, its program file, the answer it gives)
pub fn rows(progs: &[Program]) -> Vec<(String, String, String)> {
    progs
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let file = program_file(p);
            // the file name only when it says something the name doesn't
            let sub = if file.eq_ignore_ascii_case(&p.name) { String::new() } else { file };
            (p.name.clone(), sub, format!("p:{i}"))
        })
        .collect()
}

/// The program and the name to suggest for the dialog's answer: a row of the list ("p:<n>") or the typed program
/// name ("typed"). None = nothing usable (closed, empty field).
pub fn pick(answer: &str, typed: &str, progs: &[Program]) -> Option<(String, String)> {
    if let Some(i) = answer.strip_prefix("p:").and_then(|i| i.parse::<usize>().ok()) {
        let p = progs.get(i)?;
        return Some((if p.exe.is_empty() { p.stem.clone() } else { p.exe.clone() }, p.name.clone()));
    }
    if answer != "typed" {
        return None;
    }
    let key = echo_core::recorder::program_key(typed);
    if key.is_empty() {
        return None;
    }
    Some((typed.trim().trim_matches('"').to_string(), title_case(&key)))
}

/// "mygame.exe" under the name in the list (Windows), the program's own name on Linux
fn program_file(p: &Program) -> String {
    let f = p.exe.replace('\\', "/").rsplit('/').next().unwrap_or("").to_string();
    if f.is_empty() { p.stem.clone() } else { f }
}

/// "my_cool-game" -> "My Cool Game": a first guess at the name, changed in the next step
fn title_case(key: &str) -> String {
    key.split(['_', '-', ' ', '.'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prog(name: &str, stem: &str, exe: &str) -> Program {
        Program { name: name.into(), stem: stem.into(), exe: exe.into() }
    }

    #[test]
    fn answers() {
        let list = vec![prog("Tiny Game", "TinyGame", r"C:\Games\TinyGame.exe"), prog("osu!", "osu!", "")];
        assert_eq!(pick("p:0", "", &list), Some((r"C:\Games\TinyGame.exe".into(), "Tiny Game".into())));
        assert_eq!(pick("p:1", "", &list), Some(("osu!".into(), "osu!".into())));
        assert_eq!(pick("p:7", "", &list), None);
        assert_eq!(pick("typed", " \"my_cool-game.exe\" ", &list), Some(("my_cool-game.exe".into(), "My Cool Game".into())));
        assert_eq!(pick("typed", "   ", &list), None);
        assert_eq!(pick("", "x.exe", &list), None);
        assert_eq!(rows(&list)[0], ("Tiny Game".into(), "TinyGame.exe".into(), "p:0".into()));
        assert_eq!(rows(&list)[1].1, "", "the same as the name: no second line");
    }
}
