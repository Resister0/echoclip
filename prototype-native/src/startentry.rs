//! Linux: "Start with your PC" is one file in the autostart folder, and there can be more than one Echo on a PC. A build made by hand
//! never touches another copy's entry (10 Nov 2026: a test build kept taking over the installed Echo's). The same rule held for a newer
//! AppImage next to an old one: the old one went on starting, and turning the switch off in the new one changed nothing (K7 check,
//! 23 Dec 2026). A published Echo takes the entry over now, and takes it away when the switch is off. Only from another Echo: an entry that
//! starts a script of your own, or Echo through `env`, stays as it is.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Leave,
    Write,
    Remove,
}

/// `me` = this copy's file, `entry` = the file the entry starts and whether it's still there (None = no entry, or not Echo's form),
/// `by_hand` = a build without a published version
pub fn act(me: &str, entry: Option<(&str, bool)>, by_hand: bool, on: bool) -> Act {
    match entry {
        Some((path, true)) if path != me && (by_hand || !an_echo(path)) => Act::Leave,
        _ if on => Act::Write,
        _ => Act::Remove,
    }
}

/// Is this file another Echo, by its name? The names of its program (rec_core.rs is_release_exe), or an AppImage whose name begins with Echo
fn an_echo(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or_default().to_lowercase();
    matches!(name.as_str(), "echo" | "echoclip" | "echo-clips") || (name.starts_with("echo") && name.ends_with(".appimage"))
}

/// 0.1.0 = the version in Cargo.toml, for every build that isn't published
pub fn by_hand(version: &str) -> bool {
    version == "0.1.0"
}

/// the file an entry's `Exec=` line starts
pub fn started_by(entry: &str) -> Option<String> {
    let exec = entry.lines().find_map(|l| l.strip_prefix("Exec="))?.trim();
    let path = match exec.strip_prefix('"') {
        Some(r) => r.split('"').next(),
        None => exec.split_whitespace().next(),
    };
    path.filter(|p| !p.is_empty()).map(String::from)
}

#[cfg(target_os = "linux")]
pub fn set(on: bool, me: &str) {
    use echo_core::recorder::log_line;
    use std::path::{Path, PathBuf};
    let dir = std::env::var("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".config")).join("autostart");
    let file = dir.join("echo.desktop");
    let entry = std::fs::read_to_string(&file).ok().and_then(|s| started_by(&s));
    let there = entry.as_deref().is_some_and(|p| Path::new(p).exists());
    let act = act(me, entry.as_deref().map(|p| (p, there)), by_hand(&crate::lib_set::app_version()), on);
    if let Some(other) = entry.as_deref().filter(|p| *p != me && there) {
        // with every change of a setting it was the same line again
        static SAID: std::sync::Mutex<Option<Act>> = std::sync::Mutex::new(None);
        if SAID.lock().unwrap_or_else(|e| e.into_inner()).replace(act) != Some(act) {
            log_line(&match act {
                Act::Leave => format!("autostart: left alone - it starts another file ({other})"),
                Act::Write => format!("autostart: it started another Echo ({other}), now this one"),
                Act::Remove => format!("autostart: off, also for the other Echo it started ({other})"),
            });
        }
    }
    match act {
        Act::Leave => {}
        Act::Write => {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(&file, format!("[Desktop Entry]\nType=Application\nName=Echo\nExec=\"{me}\" --autostart\nIcon=link.echoclip.Echo\nX-GNOME-Autostart-enabled=true\n"));
        }
        Act::Remove => {
            let _ = std::fs::remove_file(&file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_echo_takes_the_entry_over_and_a_test_build_never_does() {
        let old = Some(("/home/a/Echo-2.0.60.AppImage", true));
        let new = "/home/a/Echo-2.0.64.AppImage";
        assert_eq!(act(new, old, false, true), Act::Write);
        assert_eq!(act(new, old, false, false), Act::Remove, "the switch is off: no Echo starts");
        assert_eq!(act("/home/a/dev/echo", old, true, true), Act::Leave);
        assert_eq!(act("/home/a/dev/echo", old, true, false), Act::Leave);
        // its own entry, none, or one whose Echo is gone: every copy does what its switch says
        for entry in [None, Some((new, true)), Some(("/home/a/gone.AppImage", false))] {
            for by_hand in [true, false] {
                assert_eq!(act(new, entry, by_hand, true), Act::Write);
                assert_eq!(act(new, entry, by_hand, false), Act::Remove);
            }
        }
        assert!(by_hand("0.1.0") && !by_hand("2.0.64") && !by_hand("2.0.64-beta.1"));
    }

    #[test]
    fn an_entry_of_your_own_stays() {
        let me = "/home/a/Echo-2.0.64.AppImage";
        let own = started_by("Exec=/usr/bin/env QT_QPA_PLATFORM=xcb /home/a/Echo-2.0.64.AppImage --autostart").unwrap();
        for path in [own.as_str(), "/home/a/start-echo.sh", "/usr/bin/flatpak"] {
            for on in [true, false] {
                assert_eq!(act(me, Some((path, true)), false, on), Act::Leave, "{path}");
            }
        }
        for path in ["/usr/bin/echo-clips", "/usr/bin/echoclip", "/home/a/Applications/Echo_1a2b.AppImage", "/opt/echo.appimage"] {
            assert_eq!(act(me, Some((path, true)), false, true), Act::Write, "{path}");
        }
        assert_eq!(act("/home/a/My.AppImage", Some(("/home/a/My.AppImage", true)), false, false), Act::Remove, "its own file, whatever its name");
    }

    #[test]
    fn the_entrys_file_is_read_with_and_without_quotes() {
        assert_eq!(started_by("[Desktop Entry]\nExec=\"/opt/my games/Echo.AppImage\" --autostart\n").as_deref(), Some("/opt/my games/Echo.AppImage"));
        assert_eq!(started_by("Exec=/usr/bin/echo-clips --autostart").as_deref(), Some("/usr/bin/echo-clips"));
        assert_eq!(started_by("[Desktop Entry]\nName=Echo\n"), None);
    }
}
