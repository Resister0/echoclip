//! Game detection: which game is in front (Windows: the foreground window and its exe; Linux: the full-screen window
//! or the process playing sound), the names Echo gives games, the remembered games list (games.json) with their icons,
//! the "not a game" list, finding a game in a clip's file name, and the game shown in the "Clip saved" popup.
//! A child module of recorder.rs: the same `impl Recorder`, and it sees the recorder's private helpers.

use super::*;

/// For the in-game "Clip saved" popup: the game's name and its icon as a data: URL (the popup window can't
/// load files), from a clip file stem like "FiveM 2026-11-04 15-50-51 (Echo)".
pub fn toast_game(stem: &str) -> (Option<String>, String) {
    let Some(g) = game_of_name(stem) else { return (None, String::new()) };
    let icon = toast_icon(&g);
    (Some(g), icon)
}
/// Where a game's icon can be, the best one first: taken from the game on this PC, the account's (game_sync.rs), the website's (gamepic.rs).
/// Some games have only the last two: Minecraft on Windows runs in Java's program, which has no picture of the game.
fn icon_files(icons: &Path, game: &str) -> [PathBuf; 3] {
    let site: String = game.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    [icons.join(format!("{}.png", safe_name(game))), icons.join("cloud").join(format!("{}.png", safe_name(&game.trim().to_lowercase()))), icons.join("site").join(format!("{site}.png"))]
}
pub(super) fn toast_icon(game: &str) -> String {
    icon_files(&app_dir().join("icons"), game).iter().find_map(|p| fs::read(p).ok().filter(|b| !b.is_empty() && b.len() < 200_000))
        .map(|b| format!("data:image/png;base64,{}", base64(&b))).unwrap_or_default()
}

/// "Valorant 2026-10-31 23-39-26 (edit)" -> Some("Valorant"); "Clip ..." / other names -> None.
pub(super) fn game_of_name(name: &str) -> Option<String> {
    let b = name.as_bytes();
    for i in 0..b.len() {
        if b[i] == b' ' && b.len() >= i + 20 && name.is_char_boundary(i + 1) && name.is_char_boundary(i + 20) {
            let d = &name[i + 1..i + 20];
            let ok = d.char_indices().all(|(k, c)| match k {
                4 | 7 | 13 | 16 => c == '-',
                10 => c == ' ',
                _ => c.is_ascii_digit(),
            });
            if ok {
                let g = name[..i].trim();
                return (!g.is_empty() && g != "Clip" && g != "Montage" && g != "Recording" && g != "Session").then(|| g.to_string());
            }
        }
    }
    None
}

/// 11 Nov 2026: this process is a copy of Echo under another exe name (a test copy "EchoQA.exe", a renamed
/// portable exe) - never a game. Maximised it counts as "full screen", and only the exact names echo / echoclip were
/// skipped: the running Echo switched its capture to the copy and restarted. Read once per exe (version info).
#[cfg(windows)]
pub(super) fn is_echo_process(pid: u32) -> bool {
    if pid == std::process::id() {
        return true;
    }
    crate::winutil::exe_path(pid).is_some_and(|exe| exe_is_echo_cached(&exe))
}

/// winutil::exe_is_echo, once per exe path (the game checks run every second or so)
#[cfg(windows)]
fn exe_is_echo_cached(exe: &str) -> bool {
    static SEEN: Mutex<Option<std::collections::HashMap<String, bool>>> = Mutex::new(None);
    let exe = exe.to_string();
    let mut g = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(std::collections::HashMap::new);
    if let Some(&b) = map.get(&exe) {
        return b;
    }
    let b = crate::winutil::exe_is_echo(&exe);
    if b {
        log_line(&format!("games: {exe} is a copy of Echo - never a game"));
    }
    if map.len() > 500 {
        map.clear();
    }
    map.insert(exe, b);
    b
}

/// Name of the game in front, for clip names. None = not a game (desktop, browser, Clipper...).
pub fn detect_game() -> Option<String> {
    #[cfg(windows)]
    {
        let (pid, stem, title) = crate::winutil::foreground_pid()?;
        if is_echo_process(pid) {
            return None;
        }
        return game_name(&stem, &title, front_fills(&stem));
    }
    #[cfg(target_os = "linux")]
    return linux_game().map(|g| g.0);
    #[allow(unreachable_code)]
    None
}

/// The game in front: (name, pid, exe path).
pub fn game_in_front() -> Option<(String, u32, String)> {
    #[cfg(windows)]
    {
        let (pid, stem, title) = crate::winutil::foreground_pid()?;
        if is_echo_process(pid) {
            return None;
        }
        let name = game_name(&stem, &title, front_fills(&stem))?;
        return Some((name, pid, crate::winutil::exe_path(pid).unwrap_or_default()));
    }
    #[cfg(target_os = "linux")]
    return super::gamelook::game(false);
    #[allow(unreachable_code)]
    None
}

/// VR check (winutil::vr_game): look at a program's libraries again? A "no" is asked again at most twice, 20 s apart
/// (a game loads its VR library a little after it starts), and a program that refused the look (anti-cheat) never:
/// every windowed program's module list was read every 20 s while a VR runtime ran, and anti-cheat logs that
/// (16 Dec 2026, bug hunt R23). `looks` = looks so far, None = it refused.
pub fn vr_look_again(uses: bool, looks: Option<u8>, since_secs: u64) -> bool {
    !uses && looks.is_some_and(|n| n < 3) && since_secs > 20
}

#[cfg(test)]
mod vr_look_tests {
    #[test]
    fn vr_check_runs_once_per_pid() {
        assert!(super::vr_look_again(false, Some(1), 21), "a game that loads its VR library late");
        assert!(!super::vr_look_again(false, Some(1), 5));
        assert!(!super::vr_look_again(false, Some(3), 600), "three looks: no more");
        assert!(!super::vr_look_again(false, None, 600), "it refused (anti-cheat): never again");
        assert!(!super::vr_look_again(true, Some(1), 600), "a VR game stays one");
    }
}

/// Name for a VR game found by winutil::vr_game() (None = you said it's not a game, or a browser etc.).
#[cfg(windows)]
pub fn vr_game_name(stem: &str, title: &str) -> Option<String> {
    game_name(stem, title, true)
}

/// Linux: Wayland doesn't tell apps which window is in front, so look for a running game instead:
/// Steam games (steamapps/common/<Game>/), Wine / Proton / Lutris / Heroic games (*.exe), Minecraft.
/// Several running: the one using the most memory. Returns (name, pid, exe path).
#[cfg(target_os = "linux")]
pub fn linux_game() -> Option<(String, u32, String)> {
    // Flatpak: the sandbox only sees its own processes in /proc - on X11 the window in front (16 Dec 2026: a Void
    // Linux Xfce PC found no game at all by sound), else the game by its sound
    if crate::linuxutil::in_flatpak() {
        if crate::linuxutil::x11_session() && !X11_GAMES_OFF.load(std::sync::atomic::Ordering::Relaxed) {
            if let Some(g) = linux_game_from_window() {
                return Some(g);
            }
        }
        return linux_game_from_streams();
    }
    const WINE_HELPERS: &[&str] = &["wineserver", "services", "explorer", "winedevice", "plugplay", "svchost", "rpcss", "steam",
        "conhost", "start", "tabtip", "rundll32", "winemenubuilder", "steamwebhelper", "crashhandler", "crashreporter",
        "unitycrashhandler64", "easyanticheat", "easyanticheat_eos", "battleye", "beservice", "eosoverlayrenderer-win64-shipping",
        "iexplore", "msiexec", "wineboot", "winecfg", "proton", "pressure-vessel", "reaper", "steam-runtime", "gameoverlayui",
        "legendary", "galaxyclient", "epicgameslauncher", "socialclubhelper", "launcher", "rockstarservice", "subprocess"];
    let me = std::process::id();
    let mut best: Option<(u64, String, u32, String)> = None;
    for e in fs::read_dir("/proc").ok()?.flatten() {
        let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else { continue };
        if pid == me { continue; }
        let Ok(cmd) = fs::read(e.path().join("cmdline")) else { continue };
        if cmd.is_empty() { continue; }
        let args: Vec<String> = cmd.split(|b| *b == 0).filter(|a| !a.is_empty()).map(|a| String::from_utf8_lossy(a).into_owned()).collect();
        let exe = fs::read_link(e.path().join("exe")).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let a0 = args.first().cloned().unwrap_or_default().replace('\\', "/");
        let mut found: Option<(String, String)> = None; // (stem, title hint)
        let own = Path::new(if a0.to_lowercase().ends_with(".exe") { &a0 } else { &exe }).file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
        if super::mygames::my_game(&own).is_some() {
            found = Some((own, String::new())); // added by hand (Settings > Games)
        } else if a0.to_lowercase().ends_with(".exe") {
            // Wine / Proton: argv[0] is the Windows exe
            let stem = Path::new(&a0).file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
            if !WINE_HELPERS.contains(&stem.to_lowercase().as_str()) {
                let title = a0.split("/common/").nth(1).and_then(|r| r.split('/').next()).unwrap_or("").to_string();
                found = Some((stem, title));
            }
        } else if let Some(r) = exe.split("/steamapps/common/").nth(1) {
            // native Steam game
            let title = r.split('/').next().unwrap_or("").to_string();
            let stem = Path::new(&exe).file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
            if !title.to_lowercase().starts_with("proton") && !title.to_lowercase().starts_with("steamlinuxruntime") && !title.to_lowercase().starts_with("steamworks") {
                found = Some((stem, title));
            }
        } else if exe.ends_with("/java") && args.iter().any(|a| a.contains("minecraft")) {
            found = Some(("minecraft".into(), "Minecraft".into()));
        }
        let Some((stem, title)) = found else { continue };
        let Some(name) = game_name(&stem, &title, true) else { continue };
        let rss = fs::read_to_string(e.path().join("statm")).ok().and_then(|t| t.split_whitespace().nth(1).and_then(|x| x.parse::<u64>().ok())).unwrap_or(0);
        if rss < 25_000 && super::mygames::my_game(&stem).is_none() { continue; } // < ~100 MB: launchers / helpers, not the game
        if best.as_ref().map_or(true, |b| rss > b.0) {
            best = Some((rss, name, pid, if exe.is_empty() { a0.clone() } else { exe.clone() }));
        }
    }
    best.map(|(_, n, p, x)| (n, p, x))
}

/// server switch off:x11_games - the Flatpak goes back to finding games by their sound only
pub static X11_GAMES_OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(target_os = "linux")]
fn linux_game_from_window() -> Option<(String, u32, String)> {
    let wins = crate::linuxmon::x11_windows()?;
    // the window in front first (an unknown full-screen program counts there, as on Windows); then any window that
    // is surely a game - Steam's, Minecraft, a known or added one - while you look at something else (17 Dec 2026:
    // with Echo's settings in front the tester's game wasn't found)
    let front = wins.iter().filter(|w| w.1).find_map(|(w, _)| {
        let (stem, title, fs) = window_game(&w.instance, &w.class, &w.title, w.fullscreen)?;
        Some((game_name(&stem, &title, fs)?, w, true))
    });
    let (name, w, in_front) = front.or_else(|| wins.iter().filter(|w| !w.1).find_map(|(w, _)| {
        let (stem, title, sure) = window_game(&w.instance, &w.class, &w.title, false)?;
        Some((game_name(&stem, &title, sure)?, w, false))
    }))?;
    static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());
    if let Ok(mut said) = SAID.lock() {
        if !said.contains(&name) {
            log_line(&format!("game: {name} (Flatpak on X11: {} window - {} / {} \"{}\", full screen {})",
                if in_front { "the" } else { "a background" }, w.instance, w.class, w.title, w.fullscreen));
            said.push(name.clone());
        }
    }
    // the sandbox can't see the game's process: no pid (the same as a game found by its sound without one)
    Some((name, 0, w.instance.clone()))
}

/// X11 window classes (lowercase) of programs that are never the game, also full screen (a video in a browser) or with
/// a game's name in their title (a wiki tab, a chat, a launcher). Exact names: "zen" or "edge" inside a game's own
/// name must not count.
fn not_a_game_window(i: &str, c: &str) -> bool {
    const NOT: &[&str] = &["navigator", "firefox", "librewolf", "floorp", "zen", "zen-browser", "waterfox", "brave-browser", "opera",
        "vivaldi-stable", "microsoft-edge", "google-chrome", "chromium", "chromium-browser", "discord", "vesktop", "webcord", "legcord",
        "telegramdesktop", "code", "obs", "kate", "gedit", "mousepad", "xfce4-terminal", "konsole", "xterm", "thunar", "nautilus",
        "dolphin", "mpv", "vlc", "celluloid", "prismlauncher", "multimc", "atlauncher", "modrinth-app", "curseforge", "gdlauncher",
        "minecraft-launcher", "lutris", "heroic", "steam", "steamwebhelper"];
    NOT.iter().any(|x| i == *x || c == *x) || [i, c].iter().any(|s| s.contains("firefox") || s.contains("chrome") || s.contains("discord"))
}

/// What game_name() gets for the window in front: (stem, title, counts as full screen). Steam marks its games'
/// windows "steam_app_<id>" (Proton and native) - one is a game in a window too; Echo's own window never is.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(super) fn window_game(instance: &str, class: &str, title: &str, fullscreen: bool) -> Option<(String, String, bool)> {
    let (i, c) = (instance.to_lowercase(), class.to_lowercase());
    if ["echo", "echo-native-proto", "echoclip", "link.echoclip.echo"].iter().any(|e| i == *e || c == *e) {
        return None;
    }
    if !c.starts_with("steam_app_") && !i.starts_with("steam_app_") && not_a_game_window(&i, &c) {
        return None;
    }
    // Minecraft (Java): GLFW names the window class after its first title ("Minecraft* 1.21.4"), older versions and
    // launchers differ - its title starts with Minecraft in all of them; a browser / chat / launcher with it isn't it
    if title.trim_start().to_lowercase().starts_with("minecraft") && !i.contains("launcher") && !c.contains("launcher") {
        return Some(("minecraft".into(), "Minecraft".into(), true));
    }
    let stem = instance.trim_end_matches(".exe").trim_end_matches(".EXE").to_string();
    let stem = if stem.is_empty() { class.to_string() } else { stem };
    if stem.is_empty() {
        return None;
    }
    let steam = c.starts_with("steam_app_") || i.starts_with("steam_app_");
    // a steam_app_ instance says nothing about the game: the title names it
    let stem = if stem.to_lowercase().starts_with("steam_app_") && !title.trim().is_empty() { title.trim().to_string() } else { stem };
    Some((stem, title.to_string(), fullscreen || steam))
}

#[cfg(test)]
mod one_name_tests {
    use super::{fills_like_a_game, first_try, game_name_raw, icon_files, is_desktop_entry, is_java, same_game, seen_as, Path};

    #[test]
    fn java_s_picture_is_no_game_s_and_each_game_is_tried_once() {
        assert!(is_java(r"C:\Program Files\Java\bin\javaw.exe") && is_java("java"));
        assert!(!is_java(r"D:\Games\VRChat\VRChat.exe") && !is_java(r"C:\javaw\Game.exe"));
        assert!(first_try("icon test") && !first_try("icon test") && first_try("icon test 2") && !first_try(""));
    }

    #[test]
    fn a_game_without_an_icon_of_its_own_takes_the_account_s_or_the_website_s() {
        let d = Path::new("icons");
        assert_eq!(icon_files(d, "Counter-Strike 2"), [d.join("Counter-Strike_2.png"), d.join("cloud").join("counter-strike_2.png"), d.join("site").join("counterstrike2.png")]);
    }
    fn seen(l: &[(&str, &str)]) -> Vec<(String, String)> { l.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() }

    /// 23 Dec 2026: a game whose window is called "SCPSL" while it loads and by its real name later had two folders
    #[test]
    fn a_maximised_drawing_or_video_program_is_no_game() {
        for (exe, title) in [("PaintDotNet", "photo.png - paint.net 5.1"), ("Photoshop", "Untitled-1"), ("Resolve", "DaVinci Resolve"), ("blender", "Blender 5.0")] {
            assert_eq!(game_name_raw(exe, title, true), None, "{exe}");
        }
        assert_eq!(game_name_raw("PaintTheTown", "Paint The Town Red", true).as_deref(), Some("Paint The Town Red"), "a game with a name like that");
    }
    /// 2 Jan 2027: every folder opened in Arke was a game of its own, Cursor was the game "Grok Build"
    #[test]
    fn a_desktop_program_that_fills_the_screen_is_no_game_and_leaves_the_list() {
        for (exe, title) in [("Arke", "Desktop - Arke"), ("Arke", "Documents - Arke"), ("Cursor", "Grok Build 3.37.9"), ("msrdc", "Remote Desktop")] {
            assert_eq!(game_name_raw(exe, title, true), None, "{title}");
        }
        assert!(is_desktop_entry(r"C:\Users\a\AppData\Local\Arke\Arke.exe") && is_desktop_entry("cursor"));
        assert!(!is_desktop_entry(r"D:\Games\Cursor Quest\CursorQuest.exe") && !is_desktop_entry("") && !is_desktop_entry("code"));
    }
    #[test]
    fn a_maximised_window_counts_only_for_a_game_seen_before() {
        let s = seen(&[("SmallGame", "Small Game")]);
        assert!(!fills_like_a_game(true, "SomeEditor", &s), "a desktop program on a screen without a taskbar");
        assert!(fills_like_a_game(true, "smallgame", &s), "a game Echo had on its list stays one");
        assert!(fills_like_a_game(false, "NewGame", &s), "full screen or without a title bar");
    }
    #[test]
    fn a_program_name_never_beats_the_name_seen_before() {
        let s = seen(&[("TinyGame-Win64-Shipping", "Tiny Game"), ("TinyGame-Win64-Shipping", "TinyGame"), ("other", "Other Game")]);
        assert_eq!(seen_as(&s, "tinygame-win64-shipping").as_deref(), Some("Tiny Game"));
        assert_eq!(seen_as(&s, "new"), None);
        // an emulator shows each game's title, two games can both be a Game.exe, and osu! shows the song
        assert_eq!(seen_as(&seen(&[("emu", "Kart Race"), ("emu", "Space Jump")]), "emu"), None);
        assert_eq!(seen_as(&seen(&[("Game", "Kart Story")]), "game"), None);
        assert_eq!(seen_as(&seen(&[("osu!", "osu! - Artist - Song")]), "osu!"), None);
        assert!(same_game("NewOne", "New One") && !same_game("osu!", "osu! - Artist - Song"));
        // only the file name is known: nothing better to say
        assert_eq!(seen_as(&seen(&[("emu", "emu")]), "emu"), None);
        assert_eq!(game_name_raw("SCPSL", "SCPSL", true).as_deref(), Some("SCP Secret Laboratory"));
        assert_eq!(game_name_raw("SCPSL", "SCP: Secret Laboratory", true).as_deref(), Some("SCP Secret Laboratory"));
        // its title carries the edition and a version, too long for a name
        assert_eq!(game_name_raw("isaac-ng", "Binding of Isaac: Repentance+ v1.9.7.12", false).as_deref(), Some("The Binding of Isaac"));
        // unknown programs as before: the title, else the tidied file name
        assert_eq!(game_name_raw("NewOne-Win64-Shipping", "New One", true).as_deref(), Some("New One"));
        assert_eq!(game_name_raw("NewOne-Win64-Shipping", "", true).as_deref(), Some("NewOne"));
        // GeForce NOW: the game's own name, also one longer than a title may be; its menu as before
        assert_eq!(game_name_raw("GeForceNOW", "Resident Evil 4 on GeForce NOW", true).as_deref(), Some("Resident Evil 4"));
        assert_eq!(game_name_raw("GeForceNOW", "The Elder Scrolls V: Skyrim Special Edition on GeForce NOW", true).as_deref(), Some("The Elder Scrolls V Skyrim Special Edition"));
        assert_eq!(game_name_raw("GeForceNOW", "GeForce NOW", true).as_deref(), Some("GeForce NOW"));
    }
}

#[cfg(test)]
mod window_game_tests {
    use super::window_game;
    #[test]
    fn a_window_found_game_keeps_its_sound() {
        // Proton: wine plays "cs2.exe"; a native game's binary = the window's program; Discord is never the game
        assert!(super::stream_is_game("cs2.exe", "cs2.exe", "Counter-Strike 2", "cs2.exe", &[]));
        assert!(super::stream_is_game("Celeste", "Celeste", "Celeste", "Celeste", &[]));
        assert!(!super::stream_is_game("Discord", "Discord", "Celeste", "Celeste", &[]));
        assert!(!super::stream_is_game("", "", "Celeste", "Celeste", &[]));
    }
    /// the Flatpak on X11 finds the game in front, by hand on a scratch X server with a stand-in game window:
    /// DISPLAY=:7 FLATPAK_ID=x XDG_SESSION_TYPE=x11 cargo test -- --ignored front_window
    #[test]
    #[ignore]
    fn the_front_window_game_live() {
        assert_eq!(super::game_in_front().map(|g| g.0), Some("Minecraft".into()), "behind Echo's window");
        assert!(super::super::mygames::open_programs().iter().any(|p| p.name == "Minecraft"), "Add a game lists it");
    }

    #[test]
    fn the_window_in_front_names_the_game() {
        // Proton: the exe as instance, Steam's mark as class - a game in a window too
        assert_eq!(window_game("cs2.exe", "steam_app_730", "Counter-Strike 2", false), Some(("cs2".into(), "Counter-Strike 2".into(), true)));
        assert_eq!(window_game("steam_app_1086940", "steam_app_1086940", "Baldur's Gate 3", false),
            Some(("Baldur's Gate 3".into(), "Baldur's Gate 3".into(), true)));
        assert_eq!(window_game("Minecraft* 1.21.4", "Minecraft* 1.21.4", "Minecraft* 1.21.4 - Singleplayer", false).map(|g| g.0), Some("minecraft".into()));
        // an ordinary program keeps its own full-screen answer (game_name decides), Echo itself is never a game
        assert_eq!(window_game("Navigator", "firefox", "YouTube", true), None, "a full-screen video isn't a game");
        assert_eq!(window_game("ZenlessZoneZero.exe", "steam_app_2295300", "ZenlessZoneZero", false).map(|g| g.0), Some("ZenlessZoneZero".into()));
        assert_eq!(window_game("gimp", "Gimp", "picture", false).map(|g| g.2), Some(false));
        assert_eq!(window_game("echo-native-proto", "Echo", "Echo", true), None);
        // Minecraft however its launcher names the window; not a wiki tab or the launcher
        assert_eq!(window_game("java", "java", "Minecraft 1.12.2", false).map(|g| g.0), Some("minecraft".into()));
        assert_eq!(window_game("GLFW-Application", "GLFW-Application", "Minecraft* 1.21.4 - Multiplayer (3rd-party Server)", false).map(|g| g.0), Some("minecraft".into()));
        assert_ne!(window_game("Navigator", "firefox", "Minecraft Wiki - Mozilla Firefox", false).map(|g| g.0), Some("minecraft".into()));
        assert_ne!(window_game("prismlauncher", "PrismLauncher", "Minecraft 1.21 - Prism Launcher", false).map(|g| g.0), Some("minecraft".into()));
        assert_eq!(window_game("", "", "", true), None);
    }
}

/// Flatpak version of linux_game(): the playing sound streams (pactl) say which program plays them.
/// Wine / Proton games (Steam, Lutris, Heroic) show up as "<game>.exe" or as wine with the exe as the app
/// name; which native games count: stream_game().
/// A game that hasn't made a sound yet isn't found (logged once per game when it is).
#[cfg(target_os = "linux")]
fn linux_game_from_streams() -> Option<(String, u32, String)> {
    let known_stems = known_game_stems();
    for st in linux_sink_inputs().unwrap_or_default() {
        let Some((name, exe)) = stream_game(&st.binary, &st.name, &known_stems) else { continue };
        static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());
        if let Ok(mut said) = SAID.lock() {
            if !said.contains(&name) {
                log_line(&format!("game: {name} (Flatpak: found by its sound - stream {}, {} / {})", st.index, st.binary, st.name));
                said.push(name.clone());
            }
        }
        return Some((name, st.pid.unwrap_or(0), exe));
    }
    None
}

/// the file names (lowercase, no ".exe") of the games Echo has seen
pub fn known_game_stems() -> Vec<String> {
    games_seen().values().filter_map(|x| Path::new(&x.replace('\\', "/")).file_stem().map(|s| s.to_string_lossy().to_lowercase())).collect()
}

/// A sound stream's game, by its binary and app name: (game name, exe). Wine / Proton games show up as "<game>.exe"
/// or as wine with the exe as the app name; a native game counts once it was seen as a game before or added by hand, or
/// when it's in NATIVE or Minecraft.
pub fn stream_game(binary: &str, app_name: &str, known_stems: &[String]) -> Option<(String, String)> {
    const WINE: &[&str] = &["wine", "wine64", "wine-preloader", "wine64-preloader", "wineserver", "proton"];
    const NOT_GAMES: &[&str] = &["steam", "steamwebhelper", "pipewire", "wireplumber", "kwin_wayland", "plasmashell", "gnome-shell",
        "speech-dispatcher", "sd_espeak-ng", "xdg-desktop-portal", "telegram-desktop", "signal-desktop", "slack", "zoom", "teams",
        "mpv", "totem", "celluloid", "haruna", "smplayer", "kdeconnectd", "obs", "gpu-screen-recorder", "echo", "echo-clips"];
    // native Linux games known by their program: found the first time too (exact names - game_name()'s list goes by prefix,
    // and "cod" would take codium)
    const NATIVE: &[&str] = &["cs2", "dota2"];
    #[cfg(target_os = "linux")]
    if linux_app_group(binary, app_name).is_some() { return None; }
    // a stream can come without its program (native CS2 on PipeWire: only application.name = "cs2") - its name stands in
    let nameless = binary.is_empty();
    let binary = if nameless { app_name.trim() } else { binary };
    let b = binary.to_lowercase();
    // "wine" standing in for itself names no game
    if NOT_GAMES.contains(&b.as_str()) || (nameless && WINE.contains(&b.as_str())) { return None; }
    let (stem, exe) = if b.ends_with(".exe") {
        (Path::new(binary).file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default(), binary.to_string())
    } else if WINE.contains(&b.as_str()) {
        // wine plays the sound; the app name is usually the game's exe ("GTA5.exe") or its title
        let n = app_name.trim();
        if n.is_empty() || n.eq_ignore_ascii_case("wine") || n.to_lowercase().contains("wine ") { return None; }
        (n.trim_end_matches(".exe").trim_end_matches(".EXE").to_string(), n.to_string())
    } else if app_name.to_lowercase().contains("minecraft") {
        ("minecraft".to_string(), "Minecraft".to_string())
    } else if NATIVE.contains(&b.as_str()) || super::mygames::my_game(&b).is_some() || (!b.is_empty() && known_stems.contains(&b)) {
        (binary.to_string(), binary.to_string())
    } else { return None };
    let title = if stem == "minecraft" { "Minecraft".to_string() } else { String::new() };
    Some((game_name(&stem, &title, true)?, exe))
}

#[cfg(test)]
mod native_stream_tests {
    use super::stream_game;

    /// the Flatpak on Wayland: a native game no games.json knows yet was never found by its sound
    #[test]
    fn a_native_game_is_found_the_first_time() {
        let name = |binary: &str, app: &str| stream_game(binary, app, &[]).map(|g| g.0);
        assert_eq!(name("cs2", "SDL Application").as_deref(), Some("Counter-Strike 2"));
        assert_eq!(name("dota2", "SDL Application").as_deref(), Some("Dota 2"));
        assert_eq!(name("wine-preloader", "Garry's Mod").as_deref(), Some("Garry's Mod"), "Proton as before");
        // a tester's CS2 (TUXEDO OS, 27 Dec 2026): the stream names no program
        assert_eq!(name("", "cs2").as_deref(), Some("Counter-Strike 2"));
        assert!(super::stream_is_game("", "cs2", "Counter-Strike 2", "cs2", &[]), "its sound goes on the game track");
        assert_eq!(name("", "eldenring.exe").as_deref(), Some("Elden Ring"), "a Proton game without its program");
        for app in ["speech-dispatcher-dummy", "Firefox", "mpv", "SDL Application", "wine", "wine-preloader", "Proton", ""] {
            assert_eq!(name("", app), None, "{app}");
        }
        for other in ["codium", "cs2-helper", "someplayer", ""] {
            assert_eq!(name(other, "SDL Application"), None, "{other}");
        }
    }
}

/// Flatpak: the game came from its window (no pid the sandbox can follow) - does this sound stream belong to it? By the
/// stream's own game name, or its binary = the window's program (17 Dec 2026: the Game track went silent there).
pub fn stream_is_game(binary: &str, app_name: &str, game: &str, game_exe: &str, known_stems: &[String]) -> bool {
    let stem = |s: &str| Path::new(&s.replace('\\', "/")).file_stem().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
    stream_game(binary, app_name, known_stems).is_some_and(|(n, _)| n == game)
        || (!binary.is_empty() && !game_exe.is_empty() && stem(binary) == stem(game_exe))
}

/// games.json (game name -> exe) without entries that are Echo itself or a desktop program (`DESKTOP_APPS`). 11 Nov 2026: a maximised test copy of
/// Echo was remembered as the game "Echo" (Settings > Games, the sidebar's game icons, Home's game shelves). Such
/// entries are dropped from the file, with their icon, the first time it is read - so it cleans itself after an update.
pub(super) fn games_seen() -> std::collections::BTreeMap<String, String> {
    let p = app_dir().join("games.json");
    let mut m: std::collections::BTreeMap<String, String> =
        fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let bad: Vec<String> = m.iter().filter(|(k, v)| is_echo_entry(k, v) || is_desktop_entry(v)).map(|(k, _)| k.clone()).collect();
    if !bad.is_empty() {
        for k in &bad {
            m.remove(k);
            let _ = fs::remove_file(app_dir().join("icons").join(format!("{}.png", safe_name(k))));
        }
        let _ = fs::write(&p, serde_json::to_string_pretty(&m).unwrap_or_default());
        log_line(&format!("games: dropped {} from the game list (Echo itself or a desktop program, not games)", bad.join(", ")));
    }
    keep_seen(&m);
    m
}

/// a games.json entry that is Echo: named "Echo", an Echo exe name, a test copy of Echo in the Temp folder, or an exe
/// whose version info says Echo. (No "echo…" prefix rule on its own: "Echoes of …" games stay games.)
fn is_echo_entry(name: &str, exe: &str) -> bool {
    let stem = Path::new(&exe.replace('\\', "/")).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    if name.trim().eq_ignore_ascii_case("echo") || matches!(stem.as_str(), "echo" | "echoclip" | "echo-clips" | "echo-native-proto" | "echoproto") {
        return true;
    }
    #[cfg(windows)]
    {
        let tmp = std::env::temp_dir().to_string_lossy().to_lowercase();
        let tmp = tmp.trim_end_matches('\\');
        if stem.starts_with("echo") && !tmp.is_empty() && exe.to_lowercase().starts_with(tmp) {
            return true;
        }
        if Path::new(exe).is_file() && exe_is_echo_cached(exe) {
            return true;
        }
    }
    false
}

/// Games seen while recording ("games.json": name -> exe) + their icons, for the sidebar / Settings > Games.
pub fn remember_game(name: &str, exe: &str) {
    remember_game_pid(name, exe, 0);
}

/// remember_game() + the running game's pid (Linux: Steam app id / Wine's .exe of the process find its icon).
pub fn remember_game_pid(name: &str, exe: &str, pid: u32) {
    if is_echo_entry(name, exe) {
        return; // Echo itself is never remembered as a game
    }
    let p = app_dir().join("games.json");
    let mut m: std::collections::BTreeMap<String, String> = games_seen();
    let icon = app_dir().join("icons").join(format!("{}.png", safe_name(name)));
    // the same name in one word, from while the game was loading: out of the list (its clips stay)
    let stem = exe_stem(exe);
    let bare: Vec<String> = m.iter().filter(|(k, e)| *e == exe && !k.eq_ignore_ascii_case(name) && k.eq_ignore_ascii_case(tidy_stem(&stem)) && same_game(k, name)).map(|(k, _)| k.clone()).collect();
    if bare.is_empty() && m.get(name).map_or(false, |e| e == exe) {
        // a game seen before still without an icon gets another try (once per run)
        if super::streamed::own_icon(exe) {
            #[cfg(target_os = "linux")]
            linux_game_icon(name, exe, pid, &icon);
            #[cfg(windows)]
            windows_game_icon(name, exe, &icon);
        }
        return;
    }
    for k in &bare {
        m.remove(k);
    }
    m.insert(name.into(), exe.into());
    keep_seen(&m);
    let _ = fs::create_dir_all(app_dir());
    let _ = fs::write(&p, serde_json::to_string_pretty(&m).unwrap_or_default());
    if !super::streamed::own_icon(exe) {
        return; // the streaming program's icon isn't the game's: the folder keeps its letter
    }
    #[cfg(target_os = "linux")]
    linux_game_icon(name, exe, pid, &icon);
    #[cfg(windows)]
    windows_game_icon(name, exe, &icon);
}

/// Each game is tried once per run: true = now, by whoever asked first
fn first_try(name: &str) -> bool {
    static TRIED: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let Ok(mut t) = TRIED.lock() else { return false };
    let new = !name.is_empty() && !t.iter().any(|x| x == name);
    if new {
        t.push(name.to_string());
    }
    new
}

/// Java's own program: its picture is the coffee cup, never the game's (Minecraft has one on the website's list)
#[cfg(any(windows, test))]
fn is_java(exe: &str) -> bool {
    matches!(exe_stem(exe).to_lowercase().as_str(), "java" | "javaw")
}

/// Windows: the icon in the game's .exe. It was only tried when a game was seen for the very first time (28 Dec 2026): an update that
/// had the file open, or no ffmpeg yet, and the game kept its letter for good.
#[cfg(windows)]
fn windows_game_icon(name: &str, exe: &str, icon: &Path) {
    if exe.is_empty() || is_java(exe) || icon.exists() || !first_try(name) { return; }
    let _ = fs::create_dir_all(app_dir().join("icons"));
    let Some(px) = crate::winutil::exe_icon_bgra(exe, 64) else {
        log_line(&format!("game icon: {name} - none in its program"));
        return;
    };
    // raw pixels -> PNG with ffmpeg
    let raw = std::env::temp_dir().join(format!("echo_icon-{}.raw", safe_name(name)));
    if fs::write(&raw, &px).is_ok() {
        let _ = ffmpeg().args(["-hide_banner", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "bgra", "-s", "64x64", "-i"])
            .arg(&raw).args(["-frames:v", "1"]).arg(icon).stdout(Stdio::null()).stderr(Stdio::null()).status();
        let _ = fs::remove_file(&raw);
    }
}

/// Linux: the game's icon from Steam / Lutris / Heroic / its .exe / its app menu entry (gameicon_linux.rs).
/// Each game is tried once per run; nothing found = the folder keeps its letter.
#[cfg(target_os = "linux")]
fn linux_game_icon(name: &str, exe: &str, pid: u32, icon: &Path) {
    if icon.exists() || !first_try(name) { return; }
    let _ = fs::create_dir_all(app_dir().join("icons"));
    // in the background: a search through Wine prefixes can take a moment (the library picks the file up when it's there)
    let (name, exe, icon) = (name.to_string(), exe.to_string(), icon.to_path_buf());
    std::thread::spawn(move || match crate::gameicon_linux::make(&name, &exe, pid, &icon, ffmpeg) {
        Some(src) => log_line(&format!("game icon: {name} <- {src}")),
        None => log_line(&format!("game icon: {name} - none found")),
    });
}

/// Start-up: games in games.json without an icon get one, in the background (once per run).
pub fn backfill_game_icons() {
    let games = games_seen();
    let all = games.into_iter().filter(|(_, e)| super::streamed::own_icon(e)).map(|(n, e)| (app_dir().join("icons").join(format!("{}.png", safe_name(&n))), n, e));
    #[cfg(target_os = "linux")]
    for (icon, name, exe) in all {
        linux_game_icon(&name, &exe, 0, &icon);
    }
    #[cfg(windows)]
    {
        let all: Vec<_> = all.filter(|(icon, _, exe)| !icon.exists() && Path::new(exe).is_file()).collect();
        std::thread::spawn(move || all.iter().for_each(|(icon, name, exe)| windows_game_icon(name, exe, icon)));
    }
}

#[allow(dead_code)]
/// `fullscreen`: the window covers its whole monitor (on Windows `front_fills`). Unknown apps only count as games when they do
/// (so Bitwarden, Lightshot, Echo itself… in a normal window aren't "games").
pub(super) fn game_name(stem: &str, title: &str, fullscreen: bool) -> Option<String> {
    let name = game_name_raw(stem, title, fullscreen)?;
    let not = NOT_GAMES.lock().unwrap();
    let (n, s) = (name.to_lowercase(), stem.to_lowercase());
    if not.iter().any(|x| *x == n || *x == s) { None } else { Some(name) }
}

/// Desktop programs that were taken for games because their window filled the screen. Their entries in games.json are
/// dropped (`games_seen`), unless you added the program as a game yourself.
const DESKTOP_APPS: &[&str] = &[
    // drawing, video and 3D programs (26 Dec 2026: "Clipping paintdotnet" in Discord)
    "paintdotnet", "photoshop", "illustrator", "gimp", "gimp-3", "gimp-3.0", "krita", "inkscape", "clipstudiopaint", "affinity",
    "adobe premiere pro", "afterfx", "resolve", "capcut", "shotcut", "kdenlive", "blender", "figma", // English for everybody
    // 2 Jan 2027: a code editor, remote desktops, a screenshot tool, and a file manager whose every folder became a game
    "cursor", "msrdc", "mstsc", "screen-snap", "screen-snap-gui", "arke",
];

/// a games.json entry of one of those programs
fn is_desktop_entry(exe: &str) -> bool {
    let stem = exe_stem(exe).to_lowercase();
    DESKTOP_APPS.contains(&stem.as_str()) && super::mygames::my_game(&stem).is_none()
}

/// Does the window in front fill its screen like a game does?
#[cfg(windows)]
pub(super) fn front_fills(stem: &str) -> bool {
    use crate::winutil::{foreground_fullscreen, foreground_maximised};
    foreground_fullscreen() && fills_like_a_game(foreground_maximised(), stem, &SEEN.lock().unwrap())
}

/// A maximised window with a title bar covers the whole monitor where there is no taskbar (a second screen, a taskbar
/// that hides), so for an unknown program it says nothing. One that was a game before stays one: small games are played like that too.
#[cfg_attr(not(windows), allow(dead_code))]
fn fills_like_a_game(maximised: bool, stem: &str, seen: &[(String, String)]) -> bool {
    !maximised || seen.iter().any(|(s, _)| s.eq_ignore_ascii_case(stem))
}

pub(super) fn game_name_raw(stem: &str, title: &str, fullscreen: bool) -> Option<String> {
    let s = stem.to_lowercase();
    // a game you added by hand is one, in a window too, with the name you gave it
    if let Some(n) = super::mygames::my_game(&s) {
        return Some(n);
    }
    const IGNORE: &[&str] = &[
        "explorer", "clipper", "applicationframehost", "searchhost", "searchapp", "shellexperiencehost", "startmenuexperiencehost",
        "lockapp", "taskmgr", "chrome", "msedge", "firefox", "brave", "opera", "opera_gx", "discord", "spotify", "steam",
        "steamwebhelper", "epicgameslauncher", "code", "devenv", "obs64", "medal", "claude", "cmd", "powershell", "windowsterminal",
        "wt", "notepad", "textinputhost", "systemsettings", "battle.net", "riotclientux", "riotclientservices", "eadesktop",
        "ubisoftconnect", "upc", "galaxyclient", "vlc", "mpc-hc64", "photos", "whatsapp", "telegram", "teams", "ms-teams",
        "echo", "echoclip", "filen", "bitwarden", "lightshot", "1password", "keepass", "keepassxc", "snippingtool", "screenclippinghost",
        // Sonela's own apps (24 Nov 2026: Lasso's frozen screen covers the monitor -> Echo took it for a game and recorded
        // only Lasso's window; Aimdot's overlay is a full-monitor window too)
        "lasso", "aimdot", "aimdot-settings",
        "sharex", "greenshot", "nvidia app", "radeonsoftware", "amdrsserv", "msiafterburner", "rtss", "outlook", "winword",
        "excel", "powerpnt", "onenote", "slack", "zoom", "notion", "obsidian", "signal", "thunderbird", "mspaint", "notepad++",
        // Linux desktop programs that showed up as "games" (xalia = KDE's gamepad accessibility helper)
        "xalia", "plasmashell", "kwin_wayland", "kwin_x11", "krunner", "konsole", "dolphin", "kate", "gwenview", "okular",
        "systemsettings5", "gnome-shell", "nautilus", "gnome-terminal-server", "kitty", "alacritty", "wezterm", "foot",
        "vesktop", "webcord", "legcord", "lutris", "heroic", "bottles", "steam_webhelper", "xdg-desktop-portal-kde",
    ];
    if IGNORE.contains(&s.as_str()) || DESKTOP_APPS.contains(&s.as_str()) || is_call_app(&s) || VOICE_OTHER.contains(&s.as_str()) || super::myapps::my_app(&s).is_some() {
        return None;
    }
    const KNOWN: &[(&str, &str)] = &[
        ("fivem", "FiveM"), ("gta5", "GTA V"), ("gtav", "GTA V"), ("playgtav", "GTA V"), ("valorant", "Valorant"),
        ("cs2", "Counter-Strike 2"), ("csgo", "CS GO"), ("fortniteclient", "Fortnite"), ("r5apex", "Apex Legends"),
        ("rocketleague", "Rocket League"), ("league of legends", "League of Legends"), ("overwatch", "Overwatch 2"),
        ("destiny2", "Destiny 2"), ("eldenring", "Elden Ring"), ("cod", "Call of Duty"), ("rainbowsix", "Rainbow Six Siege"),
        ("tslgame", "PUBG"), ("robloxplayerbeta", "Roblox"), ("dota2", "Dota 2"), ("rustclient", "Rust"),
        ("marvel-win64", "Marvel Rivals"), ("helldivers2", "Helldivers 2"), ("escapefromtarkov", "Escape from Tarkov"),
        ("eft", "Escape from Tarkov"), ("project8", "Deadlock"), ("deadlock", "Deadlock"), ("bf2042", "Battlefield 2042"),
        ("rdr2", "Red Dead Redemption 2"), ("minecraft", "Minecraft"), ("thefinals", "The Finals"), ("discovery", "The Finals"),
        ("palworld", "Palworld"), ("sotgame", "Sea of Thieves"), ("warframe", "Warframe"), ("forzahorizon5", "Forza Horizon 5"),
        ("scpsl", "SCP Secret Laboratory"), ("isaac-ng", "The Binding of Isaac"),
    ];
    for (k, name) in KNOWN {
        if s.starts_with(k) {
            return Some(name.to_string());
        }
    }
    if (s == "javaw" || s == "java") && title.to_lowercase().contains("minecraft") {
        return Some("Minecraft".into());
    }
    // Settings > Games "Full-screen apps count as games" off: only the known games above and the added ones
    if s == "javaw" || s == "java" || !fullscreen || !super::mygames::fullscreen_games() {
        return None;
    }
    let streamed = super::streamed::game(stem, title);
    let title = streamed.as_deref().unwrap_or(title);
    // unknown: short window title if it looks like a name, else a tidied exe name
    let clean = |x: &str| -> String {
        x.chars().filter(|c| !r#"\/:*?"<>|"#.contains(*c)).collect::<String>().trim().to_string()
    };
    let t = clean(title);
    let untitled = t.is_empty();
    let t = if (t.chars().count() <= 32 || streamed.is_some()) && t.chars().any(|c| c.is_alphabetic()) { t } else { String::new() };
    let n = clean(tidy_stem(stem));
    // no title, or one that is only the program's file name ("NewOne" while it loads): the same name written out, as
    // it was seen before ("New One"), wins, so one game never gets two folders
    if untitled || t.eq_ignore_ascii_case(&n) {
        if let Some(name) = seen_as(&SEEN.lock().unwrap(), stem) {
            return Some(name);
        }
    }
    [t, n].into_iter().find(|x| !x.is_empty())
}

/// a program's file name without the endings game engines add ("MyGame-Win64-Shipping" -> "MyGame")
fn tidy_stem(stem: &str) -> &str {
    let mut n = stem;
    for suf in ["-Win64-Shipping", "-WinGDK-Shipping", "_x64", "-Shipping", "Win64", "_dx12", "_dx11", "_BE"] {
        if let Some(i) = n.find(suf) {
            n = &n[..i];
        }
    }
    n
}

/// (program file name, game name) of the games seen so far: games.json without reading it for every look at the window in front
static SEEN: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

fn keep_seen(m: &std::collections::BTreeMap<String, String>) {
    *SEEN.lock().unwrap() = m.iter().map(|(name, exe)| (exe_stem(exe), name.clone())).collect();
}

pub(super) fn exe_stem(exe: &str) -> String {
    Path::new(&exe.replace('\\', "/")).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// two names of one game: the same letters and digits ("NewOne", "New One")
pub fn same_game(a: &str, b: &str) -> bool {
    let bare = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    bare(a) == bare(b)
}

/// The name this program's file name was seen written out as. Any other name it had says nothing: every RPG Maker game
/// is a Game.exe, an emulator shows each game's title, and osu! the song that plays.
fn seen_as(seen: &[(String, String)], stem: &str) -> Option<String> {
    seen.iter().find(|(s, n)| s.eq_ignore_ascii_case(stem) && !n.eq_ignore_ascii_case(tidy_stem(s)) && same_game(n, tidy_stem(s))).map(|(_, n)| n.clone())
}

/// names you said are not games (Settings > Games > remove)
pub(super) static NOT_GAMES: Mutex<Vec<String>> = Mutex::new(Vec::new());

impl Recorder {
    /// Move older top-level clips named "<Game> 2026-..." into their game's folder. Returns how many moved.
    /// A game named anywhere in a file name ("FiveM_2026…", "Valorant clip 3", "GTA V - Moments"), from the
    /// games Echo knows (seen, folders, rules) plus common names. Longest match wins.
    pub(super) fn guess_game(&self, name: &str) -> Option<String> {
        let norm = |s: &str| format!(" {} ", s.to_lowercase().chars()
            .map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect::<String>()
            .split_whitespace().collect::<Vec<_>>().join(" "));
        const HINTS: &[(&str, &str)] = &[
            ("fivem", "FiveM"), ("grand theft auto v", "GTA V"), ("gta v", "GTA V"), ("gtav", "GTA V"), ("gta5", "GTA V"),
            ("valorant", "Valorant"), ("counter strike 2", "Counter-Strike 2"), ("cs2", "Counter-Strike 2"), ("fortnite", "Fortnite"),
            ("apex legends", "Apex Legends"), ("rocket league", "Rocket League"), ("league of legends", "League of Legends"),
            ("overwatch", "Overwatch 2"), ("minecraft", "Minecraft"), ("roblox", "Roblox"), ("call of duty", "Call of Duty"),
            ("warzone", "Call of Duty"), ("rainbow six", "Rainbow Six Siege"), ("pubg", "PUBG"), ("dota 2", "Dota 2"),
            ("marvel rivals", "Marvel Rivals"), ("helldivers 2", "Helldivers 2"), ("tarkov", "Escape from Tarkov"),
            ("elden ring", "Elden Ring"), ("destiny 2", "Destiny 2"), ("red dead redemption 2", "Red Dead Redemption 2"),
        ];
        let n = norm(name);
        // names without spaces too ("MedalTVGrandTheftAutoVFiveM2026…"): compare with spaces removed, for names of 5+ letters
        let compact = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        let nc = compact(name);
        let not = self.settings().not_games;
        let mut cands: Vec<(String, String, bool)> = self.list_games().into_iter().map(|g| (norm(&g.name), g.name, true)).collect();
        cands.extend(HINTS.iter().map(|(k, v)| (norm(k), v.to_string(), false)));
        cands.into_iter()
            .filter(|(k, v, _)| k.trim().len() >= 3 && k.trim() != n.trim() && !v.eq_ignore_ascii_case("echo")
                && !["exported clips", "shared clips", "clips", "videos", "highlights", "exports", "screenshots", "gifs", "audio", "sounds"].contains(&v.to_lowercase().as_str())
                && !not.iter().any(|x| x.eq_ignore_ascii_case(v)))
            .filter_map(|(k, v, known)| {
                let word = n.contains(k.as_str());
                let kc = compact(&k);
                (word || (kc.len() >= 5 && nc.contains(&kc))).then(|| (known, word, k.len(), v))
            })
            // games Echo already knows beat built-in names, whole words beat glued-together text, then the longest
            .max_by_key(|(known, word, len, _)| (*known, *word, *len))
            .map(|(_, _, _, v)| v)
            // other apps (Medal…) call FiveM clips "Grand Theft Auto V (Legacy)": those go to FiveM, but only for
            // people who play FiveM (played with Echo open, a FiveM folder, or FiveM installed)
            .map(|v| if v == "GTA V" && self.fivem_player() { "FiveM".to_string() } else { v })
    }

    /// Does this person play FiveM? A FiveM game/folder Echo knows, or FiveM installed (Windows: %LOCALAPPDATA%\FiveM).
    pub fn fivem_player(&self) -> bool {
        if self.settings().not_games.iter().any(|x| x.eq_ignore_ascii_case("FiveM")) {
            return false;
        }
        let seen: std::collections::BTreeMap<String, String> = games_seen();
        if seen.keys().any(|k| k.eq_ignore_ascii_case("FiveM")) || self.clips_dir().join("FiveM").is_dir() {
            return true;
        }
        #[cfg(windows)]
        if let Ok(la) = std::env::var("LOCALAPPDATA") {
            if Path::new(&la).join("FiveM").join("FiveM.exe").exists() {
                return true;
            }
        }
        false
    }

    /// Known games (seen while recording, clip folders, rules) with icons.
    pub fn list_games(&self) -> Vec<GameInfo> {
        let mut names: std::collections::BTreeSet<String> = Default::default();
        let seen: std::collections::BTreeMap<String, String> = games_seen();
        names.extend(seen.keys().cloned());
        let rules: Vec<String> = self.settings().games.iter().map(|g| g.name.to_lowercase()).collect();
        let is_game = |n: &str| seen.keys().any(|k| k.eq_ignore_ascii_case(n)) || rules.contains(&n.to_lowercase());
        // top-level folders only: sub-folders you made ("FiveM/Evidence") aren't games
        names.extend(self.clip_dirs().into_iter().map(|d| d.0).filter(|n| !n.is_empty() && !n.contains('/')));
        names.extend(self.settings().games.iter().map(|g| g.name.clone()));
        let not = self.settings().not_games;
        names.retain(|n| !not.iter().any(|x| x.eq_ignore_ascii_case(n)));
        names.into_iter().map(|name| {
            // the file's path (the window loads it like a thumbnail) instead of the whole picture as base64
            // in every library refresh
            let p = app_dir().join("icons").join(format!("{}.png", safe_name(&name)));
            let icon = if p.exists() { p.to_string_lossy().to_string() } else { String::new() };
            let game = is_game(&name) || !icon.is_empty();
            GameInfo { name, icon, game }
        }).collect()
    }

    /// Removes a wrongly detected "game" from the list (its clips stay where they are).
    /// `never` = also never treat it as a game again (clip names, game folders, Game audio track).
    pub fn forget_game(&self, name: &str, never: bool) {
        let path = app_dir().join("games.json");
        let mut seen: std::collections::BTreeMap<String, String> = games_seen();
        seen.retain(|k, _| !k.eq_ignore_ascii_case(name));
        let _ = fs::write(&path, serde_json::to_string(&seen).unwrap_or_default());
        let _ = fs::remove_file(app_dir().join("icons").join(format!("{}.png", safe_name(name))));
        let mut c = self.cfg.lock().unwrap();
        c.games.retain(|g| !g.name.eq_ignore_ascii_case(name));
        c.not_games.retain(|g| !g.eq_ignore_ascii_case(name));
        c.my_games.retain(|g| !g.name.eq_ignore_ascii_case(name));
        if never {
            c.not_games.push(name.to_string());
        }
        let _ = c.save();
        set_mixer(&c);
        log_line(&format!("games: removed '{name}'{}", if never { " (never a game)" } else { "" }));
    }
}
