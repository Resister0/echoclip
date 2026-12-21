//! Games added by hand (Settings > Games > Add a game): the programs open now to pick from, adding one, and the list
//! the game detection checks first - so a game Echo never noticed by itself (played in a window, not on its list)
//! gets its name, its folder and its Game sound track. A child module of recorder.rs.

use super::*;

/// (program file name lower case without ".exe", game name), from settings.my_games (set_mixer keeps it current)
static MY_GAMES: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// settings.fullscreen_games: an unknown full-screen program counts as a game
static FULLSCREEN_GAMES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub(crate) fn fullscreen_games() -> bool {
    FULLSCREEN_GAMES.load(Ordering::Relaxed)
}

pub(super) fn set_my_games(c: &Settings) {
    FULLSCREEN_GAMES.store(c.fullscreen_games, Ordering::Relaxed);
    *MY_GAMES.lock().unwrap() = c.my_games.iter().filter(|g| !g.exe.is_empty()).map(|g| (g.exe.to_lowercase(), g.name.clone())).collect();
}

/// The name you gave this program, if you added it as a game. `stem` = its file name without ".exe".
pub(crate) fn my_game(stem: &str) -> Option<String> {
    let s = stem.to_lowercase();
    MY_GAMES.lock().unwrap().iter().find(|(e, _)| *e == s).map(|(_, n)| n.clone())
}

/// "C:\Games\My Game.exe" / "mygame.exe" / "mygame" -> "mygame" (what `my_games` keeps)
pub fn program_key(s: &str) -> String {
    let s = s.trim().trim_matches('"').replace('\\', "/");
    let file = s.rsplit('/').next().unwrap_or("").to_lowercase();
    file.strip_suffix(".exe").unwrap_or(&file).trim().to_string()
}

/// A program that could be a game, for the Add a game list.
#[derive(Clone, Debug)]
pub struct Program {
    /// the name Echo would give it (its window title or a tidied file name)
    pub name: String,
    /// its file name without ".exe"
    pub stem: String,
    /// its full path ("" when unknown)
    pub exe: String,
}

/// Programs open now that could be the game: Windows = programs with a window, Linux = Wine / Proton games, Steam
/// games and other programs using 100 MB or more. Echo, browsers, chat apps and the desktop are left out (the same
/// list detection skips), and so are games already on the list.
pub fn open_programs() -> Vec<Program> {
    let known: Vec<String> = games_seen().keys().map(|k| k.to_lowercase()).collect();
    let mut out: Vec<Program> = Vec::new();
    let mut add = |stem: String, title: String, exe: String| {
        let Some(name) = games::game_name_raw(&stem, &title, true) else { return };
        if out.iter().any(|p| p.stem.eq_ignore_ascii_case(&stem)) || known.contains(&name.to_lowercase()) || my_game(&stem).is_some() {
            return;
        }
        out.push(Program { name, stem, exe });
    };
    #[cfg(windows)]
    for (pid, stem, title) in crate::winutil::open_windows() {
        if !games::is_echo_process(pid) {
            add(stem, title, crate::winutil::exe_path(pid).unwrap_or_default());
        }
    }
    #[cfg(target_os = "linux")]
    for (stem, title, exe) in linux_programs() {
        add(stem, title, exe);
    }
    out.sort_by_key(|p| p.name.to_lowercase());
    out
}

/// Linux: (file name, a title hint, path) of this user's bigger programs. In the Flatpak only Echo's own processes
/// are visible: on X11 the open windows stand in (17 Dec 2026), else the list is empty and the name is typed instead.
#[cfg(target_os = "linux")]
fn linux_programs() -> Vec<(String, String, String)> {
    let mut v = Vec::new();
    if crate::linuxutil::in_flatpak() {
        if crate::linuxutil::x11_session() {
            for (w, _) in crate::linuxmon::x11_windows().unwrap_or_default() {
                if let Some((stem, title, _)) = games::window_game(&w.instance, &w.class, &w.title, true) {
                    v.push((stem, title, w.instance));
                }
            }
        }
        return v;
    }
    let me = std::process::id();
    let Ok(dir) = fs::read_dir("/proc") else { return v };
    for e in dir.flatten() {
        let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else { continue };
        if pid == me {
            continue;
        }
        let rss = fs::read_to_string(e.path().join("statm")).ok().and_then(|t| t.split_whitespace().nth(1).and_then(|x| x.parse::<u64>().ok())).unwrap_or(0);
        if rss < 25_000 {
            continue; // under ~100 MB: helpers and small tools
        }
        let Ok(cmd) = fs::read(e.path().join("cmdline")) else { continue };
        let a0 = cmd.split(|b| *b == 0).next().map(|a| String::from_utf8_lossy(a).replace('\\', "/")).unwrap_or_default();
        let exe = fs::read_link(e.path().join("exe")).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        // Wine / Proton: argv[0] is the Windows exe; else the program itself
        let path = if a0.to_lowercase().ends_with(".exe") { a0.clone() } else { exe.clone() };
        let stem = Path::new(&path).file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
        // the desktop's own programs live in /usr (plasma-keyboard showed up); games there are in /usr/games
        if stem.is_empty() || (path.starts_with("/usr/") && !path.starts_with("/usr/games/")) {
            continue;
        }
        let title = path.split("/common/").nth(1).and_then(|r| r.split('/').next()).unwrap_or("").to_string();
        v.push((stem, title, path));
    }
    v
}

impl Recorder {
    /// Adds a game by hand: from now on `exe` (a path or file name) is the game `name`, also in a window. It shows in
    /// Your games right away, and if you had said it's not a game, that's undone.
    pub fn add_game(&self, exe: &str, name: &str) -> Result<String, String> {
        let key = program_key(exe);
        let name: String = name.chars().filter(|c| !r#"\/:*?"<>|"#.contains(*c)).collect::<String>().trim().to_string();
        if key.is_empty() || name.is_empty() {
            return Err("Type the game's program name, e.g. mygame.exe".into());
        }
        {
            let mut c = self.cfg.lock().unwrap();
            c.my_games.retain(|g| g.exe != key && !g.name.eq_ignore_ascii_case(&name));
            c.my_games.push(crate::settings::MyGame { exe: key.clone(), name: name.clone() });
            c.not_games.retain(|g| !g.eq_ignore_ascii_case(&name) && !g.eq_ignore_ascii_case(&key));
            let _ = c.save();
            set_mixer(&c);
        }
        remember_game(&name, if exe.contains('/') || exe.contains('\\') { exe } else { &key });
        log_line(&format!("games: added '{name}' by hand (program '{key}')"));
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_names() {
        assert_eq!(program_key(r#""C:\Games\My Game.exe""#), "my game");
        assert_eq!(program_key("MyGame.EXE"), "mygame");
        assert_eq!(program_key("/home/a/Games/osu/osu!"), "osu!");
        assert_eq!(program_key("  "), "");
    }

    #[test]
    fn added_games_win() {
        let mut c = Settings { my_games: vec![crate::settings::MyGame { exe: "tinygame".into(), name: "Tiny Game".into() }], ..Default::default() };
        set_my_games(&c);
        // not full screen, not on Echo's list - still a game, with the name you gave it
        assert_eq!(games::game_name_raw("TinyGame", "", false).as_deref(), Some("Tiny Game"));
        // full screen off: an unknown full-screen program isn't a game, a known one and an added one still are
        c.fullscreen_games = false;
        set_my_games(&c);
        assert_eq!(games::game_name_raw("SomeEditor", "Some Editor", true), None);
        assert_eq!(games::game_name_raw("cs2", "", true).as_deref(), Some("Counter-Strike 2"));
        assert_eq!(games::game_name_raw("TinyGame", "", true).as_deref(), Some("Tiny Game"));
        set_my_games(&Settings::default());
        assert_eq!(games::game_name_raw("TinyGame", "", false), None);
        assert_eq!(games::game_name_raw("SomeEditor", "Some Editor", true).as_deref(), Some("Some Editor"));
    }
}
