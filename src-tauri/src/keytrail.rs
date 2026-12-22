//! Keys on clips: which of a few keys and mouse buttons were down while a game was in front, with times, so the player
//! and the editor can draw them on a clip. Off until it's switched on (ON), and only a short fixed list (NAMES) is ever
//! noted - never what was typed: no other key, nothing while no game is in front, nothing while a game's chat is open.
//! The keys come from what Echo already hears for its hotkeys (hotkey_linux.rs key_event, hotkey.rs hook + mouse poll);
//! a key that set off one of Echo's own hotkeys isn't noted. The notes stay in memory for the length of the replay
//! buffer and go into a readable file next to the clip's other data when a clip is saved (<thumbs>/<stem>.keys.json);
//! nothing is sent anywhere. (21 Dec 2026)
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// the switch (Settings: "Show keys on clips"); off = nothing below is reached and the list is empty
pub static ON: AtomicBool = AtomicBool::new(false);
/// a game is in front: the app's game check sets it (every 3 s); on Windows each press also compares the window
pub static FRONT: AtomicBool = AtomicBool::new(false);

/// the keys that can be noted, by their id (index)
pub const NAMES: [&str; 21] = ["W", "A", "S", "D", "Space", "Shift", "Ctrl", "Q", "E", "R", "F", "1", "2", "3", "4", "5", "LMB", "RMB", "MMB", "M4", "M5"];

/// what a key press means here
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// one of NAMES
    Key(u8),
    /// a key that opens the chat in the game in front (Enter, Minecraft's T and /, CS2's Y and U); true = it's Enter,
    /// which also sends (closes) it - the others are just letters while the chat is open
    ChatOpen(bool),
    /// Enter or Esc while the chat is open
    ChatClose,
    /// anything else: never noted
    Other,
}

/// chat keys by game: (part of the game's name, its chat keys by NAMES-like name); every other game opens chat with Enter
const CHAT: &[(&str, &[&str])] = &[("minecraft", &["T", "/", "Enter"]), ("counter-strike", &["Y", "U"]), ("cs2", &["Y", "U"])];

/// the game's chat keys, by name ("T", "/", "Enter", "Y", "U")
pub fn chat_keys(game: &str) -> &'static [&'static str] {
    let g = game.to_lowercase();
    CHAT.iter().find(|c| g.contains(c.0)).map_or(&["Enter"], |c| c.1)
}

/// Linux (evdev) code -> what it is, for the game in front
pub fn linux_kind(code: u16, game: &str) -> Kind {
    let name = match code {
        17 => "W", 30 => "A", 31 => "S", 32 => "D", 57 => "Space", 42 | 54 => "Shift", 29 | 97 => "Ctrl",
        16 => "Q", 18 => "E", 19 => "R", 33 => "F", 2 => "1", 3 => "2", 4 => "3", 5 => "4", 6 => "5",
        272 => "LMB", 273 => "RMB", 274 => "MMB", 275 => "M4", 276 => "M5",
        28 | 96 => "Enter", 1 => "Esc", 20 => "T", 21 => "Y", 22 => "U", 53 => "/",
        _ => return Kind::Other,
    };
    kind_of(name, game)
}

/// Windows virtual-key code -> what it is, for the game in front
pub fn win_kind(vk: usize, game: &str) -> Kind {
    let name = match vk {
        0x57 => "W", 0x41 => "A", 0x53 => "S", 0x44 => "D", 0x20 => "Space", 0x10 | 0xA0 | 0xA1 => "Shift", 0x11 | 0xA2 | 0xA3 => "Ctrl",
        0x51 => "Q", 0x45 => "E", 0x52 => "R", 0x46 => "F", 0x31 => "1", 0x32 => "2", 0x33 => "3", 0x34 => "4", 0x35 => "5",
        0x01 => "LMB", 0x02 => "RMB", 0x04 => "MMB", 0x05 => "M4", 0x06 => "M5",
        0x0D => "Enter", 0x1B => "Esc", 0x54 => "T", 0x59 => "Y", 0x55 => "U", 0xBF => "/",
        _ => return Kind::Other,
    };
    kind_of(name, game)
}

fn kind_of(name: &str, game: &str) -> Kind {
    // a chat key opens the chat; Enter and Esc close it (the trail decides which one applies: open or closed)
    if chat_keys(game).contains(&name) { return Kind::ChatOpen(name == "Enter"); }
    if name == "Enter" || name == "Esc" { return Kind::ChatClose; }
    NAMES.iter().position(|n| *n == name).map_or(Kind::Other, |i| Kind::Key(i as u8))
}

/// The notes: (unix seconds, key id, down)
#[derive(Default, Debug)]
pub struct Trail {
    ev: Vec<(f64, u8, bool)>,
    down: u32,
    chat: bool,
}

impl Trail {
    /// one press or release at `t`. front = a game is in front; hot = it set off one of Echo's hotkeys; keep = seconds kept
    pub fn feed(&mut self, t: f64, k: Kind, down: bool, front: bool, hot: bool, keep: f64) {
        if !front {
            self.chat = false;
            return self.let_go(t);
        }
        match k {
            // closed: it opens the chat; open: only Enter sends it (a "t" typed in Minecraft's chat is a letter)
            Kind::ChatOpen(enter) if down => {
                if !self.chat {
                    self.chat = true;
                    self.let_go(t);
                } else if enter {
                    self.chat = false;
                }
            }
            Kind::ChatClose if down => self.chat = false,
            Kind::Key(id) if !self.chat => {
                let bit = 1u32 << id;
                if down && self.down & bit == 0 && !hot {
                    self.down |= bit;
                    self.ev.push((t, id, true));
                } else if !down && self.down & bit != 0 {
                    self.down &= !bit;
                    self.ev.push((t, id, false));
                }
            }
            _ => {}
        }
        let old = t - keep;
        if self.ev.first().is_some_and(|e| e.0 < old) { self.ev.retain(|e| e.0 >= old); }
    }

    /// every key that's down goes up (no game in front, the chat opened)
    fn let_go(&mut self, t: f64) {
        for id in 0..NAMES.len() as u8 {
            if self.down & (1 << id) != 0 { self.ev.push((t, id, false)); }
        }
        self.down = 0;
    }

    /// switched off: nothing is kept
    pub fn clear(&mut self) { *self = Trail::default(); }

    /// the notes inside a clip from `start` to `end`, as seconds into the clip; a key already down at the start is down at 0
    pub fn within(&self, start: f64, end: f64) -> Vec<(f64, u8, bool)> {
        let mut held = 0u32;
        for e in self.ev.iter().filter(|e| e.0 < start) {
            if e.2 { held |= 1 << e.1 } else { held &= !(1 << e.1) }
        }
        let mut out: Vec<(f64, u8, bool)> = (0..NAMES.len() as u8).filter(|i| held & (1 << i) != 0).map(|i| (0.0, i, true)).collect();
        out.extend(self.ev.iter().filter(|e| e.0 >= start && e.0 <= end).map(|e| (((e.0 - start) * 1000.0).round() / 1000.0, e.1, e.2)));
        out
    }
}

static TRAIL: Mutex<Option<Trail>> = Mutex::new(None);
/// seconds the notes are kept: the replay buffer and a little more (the app sets it)
pub static KEEP: Mutex<f64> = Mutex::new(330.0);
/// the game in front, for its chat keys (the app's game check sets it)
pub static GAME: Mutex<String> = Mutex::new(String::new());
/// Windows: the game's window; a press while another window is in front isn't noted (the game check runs every 3 s,
/// so alt-tab to a chat would otherwise be noted for up to 3 s)
#[cfg(windows)]
pub static HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// a key from the hotkey code; does nothing at all while switched off
pub fn note(k: impl FnOnce(&str) -> Kind, down: bool, hot: bool) {
    if !ON.load(Ordering::Relaxed) { return; }
    let kind = k(&GAME.lock().map(|g| g.clone()).unwrap_or_default());
    if kind == Kind::Other { return; }
    let keep = KEEP.lock().map_or(330.0, |k| *k);
    let front = FRONT.load(Ordering::Relaxed);
    #[cfg(windows)]
    let front = front && crate::winutil::foreground_hwnd() == HWND.load(Ordering::Relaxed);
    if let Ok(mut t) = TRAIL.lock() { t.get_or_insert_with(Trail::default).feed(now(), kind, down, front, hot, keep); }
}

/// the mouse poll on Windows reads left and right only while this is true
pub fn wanted() -> bool { ON.load(Ordering::Relaxed) && FRONT.load(Ordering::Relaxed) }

/// the app's game check: which game is in front (None = none); leaving a game lets go of every key
pub fn set_front(game: Option<&str>) {
    let front = game.is_some();
    if let (Some(g), Ok(mut cur)) = (game, GAME.lock()) { if *cur != g { *cur = g.to_string(); } }
    if FRONT.swap(front, Ordering::Relaxed) && !front && ON.load(Ordering::Relaxed) {
        if let Ok(mut t) = TRAIL.lock() { if let Some(t) = t.as_mut() { t.feed(now(), Kind::Other, false, false, false, 0.0); } }
    }
}

/// switched on or off; off empties the list
pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
    if !on { if let Ok(mut t) = TRAIL.lock() { *t = None; } }
}

/// a saved clip from `start` to `end` (unix seconds): its keys into <thumbs>/<stem>.keys.json, nothing when there are none.
/// The file: {"v":1,"keys":[[seconds, "W", 1], [seconds, "W", 0], ...]}
pub fn write(clip: &str, thumbs: &std::path::Path, start: f64, end: f64) {
    if !ON.load(Ordering::Relaxed) { return; }
    let ev = TRAIL.lock().ok().and_then(|t| t.as_ref().map(|t| t.within(start, end))).unwrap_or_default();
    if ev.is_empty() { return; }
    let Some(stem) = std::path::Path::new(clip).file_stem() else { return };
    let rows: Vec<serde_json::Value> = ev.iter().map(|e| serde_json::json!([e.0, NAMES[e.1 as usize], e.2 as u8])).collect();
    let _ = std::fs::create_dir_all(thumbs);
    let _ = std::fs::write(thumbs.join(format!("{}.keys.json", stem.to_string_lossy())), serde_json::json!({ "v": 1, "keys": rows }).to_string());
}

#[cfg(test)]
mod tests {
    use super::*;
    const W: Kind = Kind::Key(0);
    #[test]
    fn only_listed_keys_with_a_game_in_front_and_no_repeats() {
        let mut t = Trail::default();
        t.feed(1.0, W, true, true, false, 300.0);
        t.feed(1.1, W, true, true, false, 300.0); // held: no second note
        t.feed(1.5, Kind::Other, true, true, false, 300.0);
        t.feed(2.0, W, false, true, false, 300.0);
        assert_eq!(t.ev, vec![(1.0, 0, true), (2.0, 0, false)]);
        // no game in front: nothing, and what was down goes up
        t.feed(3.0, W, true, true, false, 300.0);
        t.feed(4.0, Kind::Key(1), true, false, false, 300.0);
        assert_eq!(t.ev.last(), Some(&(4.0, 0, false)));
        assert_eq!(t.ev.len(), 4);
        // the code tables: only the list, nothing else
        assert_eq!(linux_kind(17, "Some Game"), W);
        assert_eq!(linux_kind(36, "Some Game"), Kind::Other); // J
        assert_eq!(win_kind(0x41, "Some Game"), Kind::Key(1));
        assert_eq!(win_kind(0x4A, "Some Game"), Kind::Other);
    }
    #[test]
    fn nothing_while_a_chat_is_open() {
        let mut t = Trail::default();
        let mc = |code| linux_kind(code, "Minecraft");
        t.feed(1.0, mc(17), true, true, false, 300.0); // W down
        t.feed(2.0, mc(20), true, true, false, 300.0); // T opens the chat: W lets go
        t.feed(2.5, mc(30), true, true, false, 300.0); // typing "a": not noted
        t.feed(2.6, mc(20), true, true, false, 300.0); // a "t" in the chat doesn't close it
        t.feed(2.7, mc(17), true, true, false, 300.0); // "w": still not noted
        t.feed(2.8, mc(17), false, true, false, 300.0);
        t.feed(3.0, mc(1), true, true, false, 300.0); // Esc closes it
        t.feed(3.5, mc(30), true, true, false, 300.0); // A again in the game
        assert_eq!(t.ev, vec![(1.0, 0, true), (2.0, 0, false), (3.5, 1, true)]);
        // a game whose chat key is Enter: Enter opens, Enter closes
        let mut t = Trail::default();
        let g = |code| linux_kind(code, "Valorant");
        t.feed(1.0, g(28), true, true, false, 300.0);
        t.feed(1.5, g(17), true, true, false, 300.0);
        t.feed(2.0, g(28), true, true, false, 300.0);
        t.feed(2.5, g(17), true, true, false, 300.0);
        assert_eq!(t.ev, vec![(2.5, 0, true)]);
        // CS2: Y opens, Enter closes; T is not a chat key there
        assert_eq!(linux_kind(21, "Counter-Strike 2"), Kind::ChatOpen(false));
        assert_eq!(linux_kind(28, "Counter-Strike 2"), Kind::ChatClose);
        assert_eq!(linux_kind(20, "Counter-Strike 2"), Kind::Other);
    }
    #[test]
    fn a_hotkey_press_is_not_drawn_and_old_notes_go() {
        let mut t = Trail::default();
        t.feed(1.0, Kind::Key(19), true, true, true, 10.0); // M4 set off the save key
        t.feed(1.2, Kind::Key(19), false, true, false, 10.0);
        assert!(t.ev.is_empty());
        t.feed(2.0, W, true, true, false, 10.0);
        t.feed(3.0, W, false, true, false, 10.0);
        t.feed(20.0, W, true, true, false, 10.0);
        assert_eq!(t.ev, vec![(20.0, 0, true)]);
    }
    #[test]
    fn a_clip_starts_with_what_was_held() {
        let mut t = Trail::default();
        t.feed(1.0, W, true, true, false, 300.0);
        t.feed(5.0, Kind::Key(4), true, true, false, 300.0);
        t.feed(6.0, Kind::Key(4), false, true, false, 300.0);
        t.feed(9.0, W, false, true, false, 300.0);
        assert_eq!(t.within(4.0, 8.0), vec![(0.0, 0, true), (1.0, 4, true), (2.0, 4, false)]);
        t.clear();
        assert!(t.within(0.0, 100.0).is_empty());
    }
}
