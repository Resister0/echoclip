//! Games played through GeForce NOW: every one of them runs in NVIDIA's one program, and only its window's title says which ("Resident Evil 4
//! on GeForce NOW"). The game gets its own name, and never that program's icon (24 Dec 2026: a clip had both wrong, and names too long for a
//! folder all went into one called "GeForceNOW").

const PLAYER: &str = "geforcenow";

/// is this NVIDIA's streaming program? `stem` = its file name without ".exe"
pub(super) fn is_player(stem: &str) -> bool {
    stem.eq_ignore_ascii_case(PLAYER)
}

/// the game in that window's title; None = another program, or the title doesn't name one (its own menu)
pub(super) fn game(stem: &str, title: &str) -> Option<String> {
    if !is_player(stem) {
        return None;
    }
    let t: String = title.chars().filter(|c| !matches!(c, '®' | '™' | '©')).collect();
    let words: Vec<&str> = t.split_whitespace().collect();
    let (rest, end) = words.split_at(words.len().checked_sub(2)?);
    if !end[0].eq_ignore_ascii_case("geforce") || !end[1].eq_ignore_ascii_case("now") {
        return None;
    }
    // the small word between them, in the languages NVIDIA's program has
    const ON: &[&str] = &["on", "auf", "sur", "en", "su", "em", "no", "na", "op", "på", "w", "в", "-", "–", "—", "|"];
    let rest = match rest.split_last() {
        Some((last, name)) if ON.contains(&last.to_lowercase().as_str()) => name,
        _ => rest,
    };
    (!rest.is_empty()).then(|| rest.join(" "))
}

/// may this game's icon be taken from its program?
pub(super) fn own_icon(exe: &str) -> bool {
    !is_player(&super::games::exe_stem(exe))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_streamed_game_has_its_own_name() {
        for (title, name) in [
            ("Resident Evil 4 on GeForce NOW", "Resident Evil 4"),
            ("ARC Raiders on GeForce NOW", "ARC Raiders"),
            ("Red Dead Redemption 2 on GeForce NOW", "Red Dead Redemption 2"),
            ("Tom Clancy's Rainbow Six® Siege auf GeForce NOW", "Tom Clancy's Rainbow Six Siege"),
            ("Now You See Me on GeForce NOW", "Now You See Me"),
            ("Cyberpunk 2077 GeForce NOW", "Cyberpunk 2077"),
        ] {
            assert_eq!(game("GeForceNOW", title).as_deref(), Some(name), "{title}");
        }
    }

    #[test]
    fn its_menu_and_other_programs_stay_as_they_were() {
        for title in ["GeForce NOW", "on GeForce NOW", "", "NOW", "Settings"] {
            assert_eq!(game("GeForceNOW", title), None, "{title}");
        }
        assert_eq!(game("chrome", "Resident Evil 4 on GeForce NOW"), None, "a browser is never a game");
        assert_eq!(game("re4", "Resident Evil 4"), None);
    }

    #[test]
    fn its_icon_is_nobodys_game() {
        assert!(!own_icon(r"C:\Users\x\AppData\Local\NVIDIA Corporation\GeForceNOW\CEF\GeForceNOW.exe"));
        assert!(own_icon(r"C:\Games\re4.exe") && own_icon(""));
    }
}
