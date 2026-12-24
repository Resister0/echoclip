//! What Echo tells somebody new, until their first clip: a try of the save key in the setup, one line when one of their first
//! three games starts, one line the first time the X button hides the window, and on the empty Home why nothing is recorded.
//! Only after a setup that was finished for the first time: whoever had Echo before never sees any of it.
//! Kept in native_ui.json: "first_games" = lines left, "first_x" = the X line is still to come.
use echo_core::recorder::Recorder;
use serde_json::json;
use std::cell::{Cell, RefCell};

const GAMES: &str = "first_games";
const X: &str = "first_x";

/// the setup was finished for the first time
pub fn begin() {
    crate::lib_fx::ui_set(GAMES, json!(3));
    crate::lib_fx::ui_set(X, json!(true));
    crate::dayone::begin();
}

// ---------- the try in the setup ----------
#[derive(Clone, Debug, PartialEq)]
enum Try {
    Wait,
    /// saved with this key; another key picked afterwards is tried anew
    Works(String),
    Failed(String),
}

thread_local! {
    static TRY: RefCell<Try> = const { RefCell::new(Try::Wait) };
    /// what the setup's page was drawn with
    static DRAWN: Cell<bool> = const { Cell::new(false) };
}

/// (it worked, the line). Without a key there is nothing to try
fn line(t: &Try, key: &str) -> Option<(bool, String)> {
    if key.is_empty() {
        return None;
    }
    Some(match t {
        Try::Works(k) if k == key => (true, "It works. Your clip is on Home.".into()),
        Try::Failed(why) => (false, why.clone()),
        _ => (false, format!("Try it now: press {key}.")),
    })
}

/// a clip can be saved right now. Not in the Flatpak, which records only after the setup, nor on a desktop without shortcuts
fn ready() -> bool {
    #[cfg(target_os = "linux")]
    if echo_core::hotkey::no_shortcuts() {
        return false;
    }
    crate::rec_core::rec_for_recording().is_some_and(|r| r.is_recording() && r.pause_reason().is_empty())
}

/// the save key as this PC shows it
fn shown(keys: &str) -> String {
    if keys.is_empty() { String::new() } else { crate::hdr_home::kde_show(keys).unwrap_or_else(|| crate::settings::key_parts(keys)).join("+") }
}

/// the line under the setup's save key
pub fn try_row(keys: &str) -> Option<(bool, String)> {
    if !ready() {
        return None;
    }
    TRY.with(|t| line(&t.borrow(), &shown(keys)))
}

fn save_keys() -> String {
    crate::rec_core::rec().and_then(|r| r.settings().hotkeys.first().map(|h| h.keys.clone())).unwrap_or_default()
}

/// once a second: the recorder starts while the setup is open already
pub fn tick(setup_open: bool) {
    if !setup_open {
        return;
    }
    let now = ready();
    if DRAWN.with(|d| d.replace(now)) != now {
        crate::setup::redraw();
    }
}

/// A save ended. In the setup it was the try; afterwards the first clip is made and the lines have done their work.
/// `a_save` = one was really tried (not a key pressed while recording is paused)
pub fn saved(setup_open: bool, a_save: bool, r: &Result<String, String>) {
    if a_save && !setup_open {
        crate::dayone::saved(r.is_ok());
        r.iter().for_each(|p| crate::clipcheck::saved(p));
    }
    if setup_open {
        TRY.with(|t| {
            *t.borrow_mut() = match r {
                Ok(_) => Try::Works(shown(&save_keys())),
                Err(e) => Try::Failed(e.clone()),
            }
        });
        crate::setup::redraw();
    } else if r.is_ok() && !crate::lib_fx::ui_get(GAMES).is_null() {
        crate::lib_fx::ui_set(GAMES, serde_json::Value::Null);
    }
}

// ---------- the first games ----------
/// looks (3 s each) before the line comes: a game that just opened may still change to exclusive fullscreen, where Windows allows
/// no popup
const LOOKS: u32 = 3;

#[derive(Default)]
pub struct Games {
    at: Option<(u32, u32)>, // the game's process, looks
}

impl Games {
    /// true once for each start of a game, when `may` holds at that moment
    fn step(&mut self, pid: Option<u32>, may: bool) -> bool {
        let Some(pid) = pid else {
            self.at = None;
            return false;
        };
        let n = self.at.filter(|a| a.0 == pid).map_or(0, |a| a.1);
        if n < LOOKS && !may {
            // not recording yet: counted from when it does
            self.at = Some((pid, 0));
            return false;
        }
        self.at = Some((pid, (n + 1).min(LOOKS + 1)));
        n + 1 == LOOKS
    }

    /// the watch loop's look, every 3 s
    pub fn look(&mut self, game: Option<(&str, u32)>, recording: bool, whole_games: bool) {
        // Record whole games has a popup of its own at the same moment
        if !self.step(game.map(|g| g.1), recording && !whole_games) {
            return;
        }
        let left = crate::lib_fx::ui_get(GAMES).as_u64().unwrap_or(0);
        let (Some((name, _)), Some(r)) = (game, crate::rec_core::rec_for_recording()) else { return };
        if left == 0 || !crate::popup::can_show() {
            return; // over an exclusive fullscreen game: nothing was said, so it doesn't count
        }
        let Some((title, sub)) = words(name, r) else { return };
        crate::lib_fx::ui_set(GAMES, json!(left - 1));
        crate::rec_core::toast(&title, &sub, true);
    }
}

fn words(game: &str, r: &Recorder) -> Option<(String, String)> {
    let c = r.settings();
    let k = c.hotkeys.first().filter(|k| !k.keys.is_empty())?;
    #[cfg(target_os = "linux")]
    if echo_core::hotkey::no_shortcuts() {
        return None;
    }
    // the watch loop's thread doesn't know KDE's own keys (hdr_home.rs reads them on the window's thread)
    #[cfg(target_os = "linux")]
    let key = echo_core::hotkey::kde_keys().map_or_else(|| Some(plain(&k.keys)), |m| m.get(&k.keys).cloned().filter(|x| !x.is_empty()))?;
    #[cfg(not(target_os = "linux"))]
    let key = plain(&k.keys);
    Some((format!("Echo is recording {game}"), format!("Press {key} to save the last {}", crate::rec_core::fmt_len(k.seconds))))
}
fn plain(keys: &str) -> String {
    crate::settings::key_parts(keys).join("+")
}

// ---------- the X button ----------
/// the window was just hidden to the tray
pub fn hidden() {
    if crate::lib_fx::ui_get(X) != true || !crate::rec_core::rec_for_recording().is_some_and(|r| r.is_recording()) {
        return;
    }
    crate::lib_fx::ui_set(X, serde_json::Value::Null);
    crate::rec_core::toast("Echo is still on", "The X button hides Echo and recording goes on. To quit, use the tray icon.", true);
}

// ---------- the empty Home ----------
/// (say "Not recording", the line under it) while nothing is kept; ("", "") while Echo records or is just starting. Waiting for a
/// game is no fault, so its headline stays.
pub fn home_line(paused: &str, on: bool, starting: bool, why: &str) -> (bool, String) {
    match paused {
        "" if on || starting => (false, String::new()),
        "nogame" | "window" | "idle" => (false, why.into()),
        _ => (true, why.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_try_goes_green_for_the_key_that_saved() {
        assert_eq!(line(&Try::Wait, ""), None);
        assert_eq!(line(&Try::Wait, "Alt+F10"), Some((false, "Try it now: press Alt+F10.".into())));
        assert!(line(&Try::Works("Alt+F10".into()), "Alt+F10").unwrap().0);
        assert_eq!(line(&Try::Works("Alt+F10".into()), "F9"), Some((false, "Try it now: press F9.".into())), "another key was picked since");
        assert_eq!(line(&Try::Failed("Nothing to save yet".into()), "F9"), Some((false, "Nothing to save yet".into())));
    }

    #[test]
    fn one_line_for_each_start_of_a_game() {
        let mut g = Games::default();
        let looks = |g: &mut Games, pid: Option<u32>, may: bool, n: u32| (0..n).filter(|_| g.step(pid, may)).count();
        assert_eq!(looks(&mut g, Some(5), true, LOOKS - 1), 0, "not while it still opens");
        assert_eq!(looks(&mut g, Some(5), true, 50), 1);
        assert_eq!(looks(&mut g, None, true, 1), 0);
        assert_eq!(looks(&mut g, Some(6), true, 10), 1, "started again");
        assert_eq!(looks(&mut g, Some(7), false, 10), 0, "nothing is recorded");
        assert_eq!(looks(&mut g, Some(7), true, 10), 1, "it records now");
        assert_eq!(looks(&mut g, Some(7), false, 3) + looks(&mut g, Some(7), true, 10), 0, "a pause later on isn't a new start");
    }

    #[test]
    fn home_says_when_nothing_is_kept() {
        assert_eq!(home_line("", true, false, "x"), (false, String::new()));
        assert_eq!(home_line("", false, true, "x"), (false, String::new()));
        assert_eq!(home_line("nogame", false, false, "x"), (false, "x".into()));
        assert_eq!(home_line("privacy", false, false, "x"), (true, "x".into()));
        assert_eq!(home_line("", false, false, "No monitor found"), (true, "No monitor found".into()));
    }
}
