//! A clip's new name as a file name: what Windows can't have in one goes, except straight quotes, which become curly
//! ones (“Plant bomb”) so a quoted name stays quoted, and colons, which become the look-alike "꞉" (21 Dec 2026: a
//! game called "SCP: Secret Laboratory" lost its colon).

/// `"a" b` -> `“a” b`: quotes alternate opening and closing, ":" becomes "꞉" (U+A789), \ / * ? < > | are dropped
pub fn clean(name: &str) -> String {
    let mut open = true;
    name.trim()
        .chars()
        .filter_map(|c| match c {
            '"' => {
                let q = if open { '\u{201C}' } else { '\u{201D}' };
                open = !open;
                Some(q)
            }
            ':' => Some(LOOKALIKE),
            c if r#"\/*?<>|"#.contains(c) => None,
            c => Some(c),
        })
        .collect()
}

/// Windows has no ":" in file and folder names; this one looks the same
pub const LOOKALIKE: char = '\u{A789}';

/// A folder name typed by hand (a new folder, a rename): its colons stay as the look-alike, then the library's usual
/// rules. Only typed names: a folder Echo names after a game keeps the old rule, so a game's clips never split over
/// two folders ("SCP Secret Laboratory" and "SCP꞉ Secret Laboratory"); after a rename its new clips follow anyway.
pub fn typed_folder(typed: &str) -> String {
    crate::library::clean_folder(&typed.replace(':', &LOOKALIKE.to_string()))
}

/// a clip's new name from what was typed: `clean`, no dots at the start or end (16 Dec 2026: a name starting with "."
/// hid the clip from the library after a restart - it skips dot files - while it still counted for the Storage limit)
pub fn clip_name(typed: &str) -> String {
    clean(typed).trim().trim_start_matches('.').trim_end_matches('.').trim().to_string()
}

/// may a rename to `new` go ahead although a file is there? Only when it is the clip itself (a change of upper / lower
/// case on Windows or a drive that ignores case). On Linux "Ace" and "ace" are two clips: it overwrote the other one
pub fn taken_by_another(new: &std::path::Path, clip: &std::path::Path) -> bool {
    if !new.exists() {
        return false;
    }
    let real = |p: &std::path::Path| std::fs::canonicalize(p).ok();
    real(new).is_none() || real(new) != real(clip)
}

#[cfg(test)]
mod tests {
    use super::{clean, clip_name, taken_by_another};

    #[test]
    fn a_name_cannot_start_with_a_dot() {
        assert_eq!(clip_name(" ..hidden. "), "hidden");
        assert_eq!(clip_name("CS2 ace."), "CS2 ace");
        assert_eq!(clip_name("..."), "");
        assert_eq!(clip_name("a.b"), "a.b");
    }

    #[test]
    fn case_only_rename_does_not_overwrite_on_linux() {
        let d = std::env::temp_dir().join(format!("echo-casename-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let ace = d.join("Ace.mp4");
        std::fs::write(&ace, "a").unwrap();
        assert!(!taken_by_another(&d.join("New.mp4"), &ace), "a free name");
        assert!(!taken_by_another(&ace, &ace), "itself");
        let other = d.join("ace.mp4");
        let two_files = std::fs::write(&other, "b").is_ok() && std::fs::read(&ace).ok().as_deref() == Some(b"a".as_slice());
        if two_files {
            assert!(taken_by_another(&other, &ace), "\"ace\" is another clip here: no overwrite");
        } else {
            assert!(!taken_by_another(&other, &ace), "a drive that ignores case: the same clip, the rename goes");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn quotes_stay_and_the_rest_goes() {
        assert_eq!(clean(r#""Plant bomb""#), "\u{201C}Plant bomb\u{201D}");
        assert_eq!(clean(r#"He said "go" and "stop""#), "He said \u{201C}go\u{201D} and \u{201C}stop\u{201D}");
        assert_eq!(clean("a/b:c?d"), "ab\u{A789}cd");
    }

    #[test]
    fn a_typed_folder_keeps_its_colon_as_the_look_alike() {
        assert_eq!(super::typed_folder("SCP: Secret Laboratory"), "SCP\u{A789} Secret Laboratory");
        assert_eq!(super::typed_folder("FiveM / Staff: evidence\\"), "FiveM/Staff\u{A789} evidence");
        assert_eq!(crate::library::clean_folder("SCP: Secret Laboratory"), "SCP Secret Laboratory", "game folders keep the old rule");
    }
}
