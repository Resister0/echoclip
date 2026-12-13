//! Apps you put on a sound track yourself (Settings > Audio > Add an app): the apps playing sound now to pick from,
//! adding and removing one, and the check that sorts them - for players and voice apps Echo doesn't know, or one you
//! want on another track (a browser that only plays music). A child module of recorder.rs; audio.rs asks here first.

use super::*;

/// One app, as the sorting needs it
struct Mine {
    /// its program's file name, lower case without ".exe"
    key: String,
    name: String,
    /// its track, counted as in APP_TRACKS (1 voice chat, 2 browsers, 3 music)
    track: usize,
}

/// settings.my_apps (set_mixer keeps it current)
static MINE: Mutex<Vec<Mine>> = Mutex::new(Vec::new());

/// Programs many apps run in: adding one would pull the others along, so they never are, and on Linux the name the app
/// gives its sound stream counts instead.
const HOSTS: &[&str] = &["electron", "python", "python3", "java", "javaw", "wine", "wine64", "wine-preloader", "wine64-preloader", "node", "gjs",
    "gst-launch-1.0", "msedgewebview2", "svchost", "explorer", "rundll32", "applicationframehost", "steam", "steamwebhelper", "echo", "clipper"];

/// The setting's words for a track, and back
fn track_of(word: &str) -> Option<usize> {
    ["game", "voice", "browser", "music"].iter().position(|w| *w == word).filter(|k| *k > 0)
}

pub(super) fn set_my_apps(c: &Settings) {
    *MINE.lock().unwrap() = c.my_apps.iter().filter(|m| !m.exe.is_empty())
        .filter_map(|m| Some(Mine { key: m.exe.to_lowercase(), name: m.name.clone(), track: track_of(&m.track)? })).collect();
}

/// The track you chose for this program (or sound stream name), and the name it got.
pub(super) fn my_app(program: &str) -> Option<(usize, String)> {
    let key = app_key(program);
    MINE.lock().unwrap().iter().find(|m| m.key == key).map(|m| (m.track, m.name.clone()))
}

/// The same for a sound stream on Linux
#[allow(dead_code)] // Linux
pub(super) fn my_stream(binary: &str, name: &str) -> Option<usize> {
    my_app(&stream_key(binary, name)).map(|(k, _)| k)
}

/// "PipeWire ALSA [sonora]" -> "sonora". Apps that play through ALSA on Linux name neither themselves nor their program;
/// this is all their stream says (13 Dec 2026).
pub(super) fn alsa_app(name: &str) -> Option<&str> {
    let rest = name.trim();
    if !rest.get(..14)?.eq_ignore_ascii_case("pipewire alsa ") {
        return None;
    }
    rest[14..].trim().strip_prefix('[')?.strip_suffix(']').map(str::trim).filter(|a| !a.is_empty())
}

/// What `my_apps` keeps of a program, a path or a stream name: "C:\Apps\Sonora.exe" / "PipeWire ALSA [sonora]" -> "sonora"
fn app_key(s: &str) -> String {
    program_key(alsa_app(s).unwrap_or(s))
}

/// A sound stream on Linux -> what to remember it by: its program, else (no program, or one many apps run in) its name.
#[allow(dead_code)] // Linux
fn stream_key(binary: &str, name: &str) -> String {
    let b = app_key(binary);
    if b.is_empty() || HOSTS.contains(&b.as_str()) { app_key(name) } else { b }
}

/// Windows: the program behind a sound session. A player built on Edge's web view plays from msedgewebview2.exe, which
/// many apps share, so I take the first program above it. `procs` = (pid, parent pid, file name).
#[allow(dead_code)] // Windows
fn session_program(procs: &[(u32, u32, String)], pid: u32) -> Option<String> {
    let mut p = procs.iter().find(|p| p.0 == pid)?;
    for _ in 0..10 {
        if !p.2.eq_ignore_ascii_case("msedgewebview2.exe") {
            return Some(p.2.clone());
        }
        p = procs.iter().find(|q| q.0 == p.1 && q.0 != p.0)?;
    }
    None
}

/// A game Echo knows or has seen: its sound is on the Game track already, and as an app of yours it would stop being one.
fn is_game(key: &str) -> bool {
    let Some(name) = games::game_name_raw(key, "", true) else { return false };
    games::game_name_raw(key, "", false).is_some() || games_seen().keys().any(|g| g.eq_ignore_ascii_case(&name))
}

/// Can you choose a track for this program? Not for a game or a program many apps run in.
fn can_add(key: &str) -> Result<(), String> {
    if key.is_empty() {
        return Err("Type the app's program name, e.g. myplayer.exe".into());
    }
    if HOSTS.contains(&key) {
        return Err("Other apps run in that program too - pick the app itself".into());
    }
    if is_game(key) {
        return Err("That's a game: its sound is on the Game track".into());
    }
    Ok(())
}

/// The apps that play sound right now, by name, each with the track it's on now (None = only in the desktop sound). Asks
/// the sound system (pactl, the audio sessions), so never on the window's thread.
pub fn apps_playing() -> Vec<(Program, Option<&'static str>)> {
    let mut keys: Vec<(String, Option<usize>)> = Vec::new();
    #[cfg(target_os = "linux")]
    {
        let game = linux_game().map(|g| linux_process_tree(g.1)).unwrap_or_default();
        for s in linux_sink_inputs().unwrap_or_default() {
            if !s.pid.is_some_and(|p| game.contains(&p)) {
                keys.push((stream_key(&s.binary, &s.name), linux_app_group(&s.binary, &s.name)));
            }
        }
    }
    #[cfg(windows)]
    {
        let procs = crate::winutil::processes();
        for (pid, _) in crate::winutil::audio_sessions(&super::outdev::desktop()).unwrap_or_default() {
            keys.extend(session_program(&procs, pid).map(|p| (app_key(&p), app_group(&p))));
        }
    }
    choices(keys)
}

fn choices(mut keys: Vec<(String, Option<usize>)>) -> Vec<(Program, Option<&'static str>)> {
    keys.sort();
    keys.dedup_by(|a, b| a.0 == b.0);
    keys.retain(|(k, _)| can_add(k).is_ok());
    keys.into_iter().map(|(k, t)| (Program { name: app_shown(&k), stem: k, exe: String::new() }, t.map(|t| APP_TRACKS[t]))).collect()
}

impl Recorder {
    /// Puts an app (a path, file name or stream name) on a track from now on: "music", "voice" or "browser". Chosen
    /// again = moved. Gives its name back.
    pub fn add_app(&self, program: &str, name: &str, track: &str) -> Result<String, String> {
        let key = app_key(program);
        can_add(&key)?;
        track_of(track).ok_or("Pick a track for the app")?;
        let name = if name.trim().is_empty() { app_shown(&key) } else { name.trim().to_string() };
        let mut c = self.cfg.lock().unwrap();
        c.my_apps.retain(|m| m.exe != key);
        c.my_apps.push(crate::settings::MyApp { exe: key.clone(), name: name.clone(), track: track.into() });
        let _ = c.save();
        set_mixer(&c);
        log_line(&format!("audio: '{name}' put on the {track} track by hand (program '{key}')"));
        Ok(name)
    }

    /// Takes your choice for an app away again: Echo sorts it by itself.
    pub fn remove_app(&self, key: &str) {
        let mut c = self.cfg.lock().unwrap();
        c.my_apps.retain(|m| !m.exe.eq_ignore_ascii_case(key));
        let _ = c.save();
        set_mixer(&c);
        log_line(&format!("audio: '{key}' is sorted by Echo again"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_sound_streams() {
        assert_eq!(alsa_app("PipeWire ALSA [sonora]"), Some("sonora"));
        assert_eq!(alsa_app("pipewire alsa [my player]"), Some("my player"));
        for n in ["PipeWire ALSA []", "PipeWire ALSA", "Sonora", "", "ÆØÅ æøå æøå æøå"] {
            assert_eq!(alsa_app(n), None, "{n}");
        }
        assert_eq!(stream_key("", "PipeWire ALSA [sonora]"), "sonora");
        assert_eq!(stream_key("MyPlayer", "Playback"), "myplayer");
        assert_eq!(stream_key("electron", "Harmony"), "harmony", "a program many apps run in: the stream's own name");
        assert_eq!(app_key(r"C:\Apps\My Player.exe"), "my player");
    }

    #[test]
    fn a_web_view_is_the_app_above_it() {
        let p = |a, b, n: &str| (a, b, n.to_string());
        let procs = [p(5, 1, "Harmony.exe"), p(6, 5, "msedgewebview2.exe"), p(7, 6, "msedgewebview2.exe"), p(8, 99, "msedgewebview2.exe"), p(9, 9, "msedgewebview2.exe")];
        assert_eq!(session_program(&procs, 7).as_deref(), Some("Harmony.exe"));
        assert_eq!(session_program(&procs, 5).as_deref(), Some("Harmony.exe"));
        for pid in [8, 9, 1234] {
            assert_eq!(session_program(&procs, pid), None, "{pid}");
        }
    }

    /// One test for everything that changes the list: it's one list for the whole program
    #[test]
    fn an_added_app_is_on_its_track_and_nothing_else_moves() {
        assert_eq!(app_group("harmony.exe"), None);
        let all = ["discord", "zoom", "firefox", "spotify", "sonora", "steam", "cs2"].map(|a| (a, app_group(a)));
        let mine = |exe: &str, name: &str, track: &str| crate::settings::MyApp { exe: exe.into(), name: name.into(), track: track.into() };
        let set = |v: Vec<crate::settings::MyApp>| set_my_apps(&Settings { my_apps: v, ..Default::default() });
        set(vec![mine("harmony", "Harmony", "music"), mine("tavern", "Tavern Voice", "voice"), mine("plexamp", "Plexamp", "browser"),
            mine("", "x", "music"), mine("cs2", "x", "game"), mine("cs2", "x", "nonsense")]);
        assert_eq!((app_group("Harmony.exe"), app_group("tavern")), (Some(3), Some(1)));
        assert_eq!(app_group("plexamp"), Some(2), "your choice comes before Echo's own list");
        assert_eq!(app_shown("tavern.exe"), "Tavern Voice");
        assert_eq!(games::game_name_raw("harmony", "Harmony", true), None, "a full-screen player isn't a game");
        for (a, was) in &all {
            assert_eq!(app_group(a), *was, "{a}");
        }
        assert!(is_call_app("discord") && !is_call_app("tavern"), "what counts as a call stays Echo's own list");
        #[cfg(target_os = "linux")]
        {
            assert_eq!(linux_app_group("", "PipeWire ALSA [harmony]"), Some(3));
            assert_eq!(linux_app_group("electron", "Harmony"), Some(3));
            assert_eq!(linux_app_group("electron", "Other"), None);
            assert_eq!(linux_app_group("", "PipeWire ALSA [discord-phoenix]"), Some(1), "as before");
        }
        set(vec![]);
        assert_eq!((app_group("harmony"), app_group("plexamp")), (None, Some(3)));
    }

    #[test]
    fn what_can_be_picked() {
        for a in ["", "steam", "java", "electron", "echo", "cs2"] {
            assert!(can_add(a).is_err(), "{a}");
        }
        let got = choices([("quartz", None), ("spotify", Some(3)), ("java", None), ("", None), ("quartz", None), ("cs2", None)].map(|(a, t)| (a.to_string(), t)).to_vec());
        let got: Vec<_> = got.iter().map(|(p, t)| (p.name.as_str(), *t)).collect();
        assert_eq!(got, [("Quartz", None), ("Spotify", Some("Music"))]);
        assert_eq!((track_of("voice"), track_of("music"), track_of("game"), track_of("")), (Some(1), Some(3), None, None));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn known_players_are_found_by_their_alsa_name() {
        assert_eq!(linux_app_group("", "PipeWire ALSA [sonora]"), Some(3));
        assert_eq!(linux_app_group("", "PipeWire ALSA [spotify]"), Some(3));
        assert_eq!(linux_app_group("", "PipeWire ALSA [some-game]"), None);
        assert_eq!(app_shown("PipeWire ALSA [sonora]"), "Sonora");
    }
}
