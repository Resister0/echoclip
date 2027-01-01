//! Which hotkeys a key press runs, and a second look for presses the keyboard hook never got. A save key counted only with exactly its own
//! modifiers: somebody who held Shift to sprint pressed it and nothing happened, without a word. Both key readers (hotkey.rs,
//! hotkey_linux.rs) ask here.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub const CTRL: u8 = 1;
pub const ALT: u8 = 2;
pub const SHIFT: u8 = 4;
pub const WIN: u8 = 8;
pub fn mods(ctrl: bool, alt: bool, shift: bool, win: bool) -> u8 {
    (ctrl as u8 * CTRL) | (alt as u8 * ALT) | (shift as u8 * SHIFT) | (win as u8 * WIN)
}

/// server switch off:loose_keys: only the exact combination counts again
pub static LOOSE_OFF: AtomicBool = AtomicBool::new(false);
/// server switch off:key_backup: the second look is off (Windows)
pub static BACKUP_OFF: AtomicBool = AtomicBool::new(false);
/// Windows: the game's window, 0 = no game; compared with the window in front at the press itself
#[cfg(windows)]
pub static GAME_WIN: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// Linux: the app's own look at the window in front. It asks the X server for every window, so only for a press that needs it
#[cfg(not(windows))]
pub static LOOK: std::sync::OnceLock<fn() -> bool> = std::sync::OnceLock::new();

/// a game is in front right now
pub fn in_game() -> bool {
    #[cfg(windows)]
    {
        let w = GAME_WIN.load(Relaxed);
        w != 0 && crate::winutil::foreground_hwnd() == w
    }
    #[cfg(not(windows))]
    LOOK.get().is_some_and(|f| f())
}

/// What a press runs: the exact hotkeys, else in a game the ones that fit with more modifiers held. true = the second case
pub fn on_press(set: &[(u8, u32)], held: u8, alt_key: bool) -> (Vec<u32>, bool) {
    let exact = pick(set, held, false, alt_key);
    if !exact.is_empty() || held == 0 || LOOSE_OFF.load(Relaxed) {
        return (exact, false);
    }
    let more = pick(set, held, true, alt_key);
    if more.is_empty() || !in_game() { (vec![], false) } else { (more, true) }
}

/// Clips (their seconds), a screenshot (0) and a bookmark (MAX) keep a moment. Record, mute, Show / hide and Privacy switch something, so
/// those stay exact.
fn keeps_a_moment(id: u32) -> bool {
    id == u32::MAX || id < u32::MAX - 100
}

/// `set` = (modifiers, id) of the hotkeys on the pressed key. The exact combination wins. With none, and `loose` (a game is in front), the
/// one with the most modifiers that are all held: Shift (sprint), Ctrl (crouch) and Alt are held in games all the time. `alt_key` = Alt
/// with this key belongs to the system (Alt+F4, Alt+Tab, Alt+Enter ...). The Windows key never counts as extra.
pub fn pick(set: &[(u8, u32)], held: u8, loose: bool, alt_key: bool) -> Vec<u32> {
    let exact: Vec<u32> = set.iter().filter(|c| c.0 == held).map(|c| c.1).collect();
    if !exact.is_empty() || !loose {
        return exact;
    }
    let fits = |c: &&(u8, u32)| {
        let extra = held & !c.0;
        c.0 & !held == 0 && extra & WIN == 0 && !(alt_key && extra & ALT != 0) && keeps_a_moment(c.1)
    };
    let most = set.iter().filter(fits).map(|c| c.0.count_ones()).max();
    set.iter().filter(fits).filter(|c| Some(c.0.count_ones()) == most).map(|c| c.1).collect()
}

/// One hotkey's key, read from Windows' own key state next to the hook. It answers true when the key went down and the hook still hadn't
/// got it a moment later: Windows drops a hook that once answered too slowly, and says nothing. That is the proof, "no keys for a while"
/// isn't: a quiet player looks the same.
#[derive(Default, Clone, Copy)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Second {
    known: bool,
    down: bool,
    since: Option<u64>,
}
/// how long the hook may take, and how old its own note of this press may be (it hears a press before the key state changes)
const WAIT_MS: u64 = 60;
const SEEN_MS: u64 = 400;
#[cfg_attr(not(windows), allow(dead_code))]
impl Second {
    /// `hook` = when the hook last saw this key go down, `now` on the same clock (ms)
    pub fn look(&mut self, down: bool, hook: u64, now: u64) -> bool {
        // held already at the first look: that press was before this one's time
        if !std::mem::replace(&mut self.known, true) {
            self.down = down;
            return false;
        }
        if down && !self.down {
            self.since = Some(now);
        }
        self.down = down;
        let Some(at) = self.since else { return false };
        if hook + SEEN_MS >= at {
            self.since = None;
            return false;
        }
        if now.saturating_sub(at) < WAIT_MS {
            return false;
        }
        self.since = None;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MUTE: u32 = u32::MAX - 2;
    const PRIVACY: u32 = u32::MAX - 4;
    const MARK: u32 = u32::MAX;

    #[test]
    fn sprinting_or_crouching_still_saves() {
        let alt_f10 = [(ALT, 30)];
        for held in [ALT, ALT | SHIFT, ALT | CTRL, ALT | SHIFT | CTRL] {
            assert_eq!(pick(&alt_f10, held, true, false), vec![30], "{held}");
        }
        assert_eq!(pick(&[(0, 60)], SHIFT, true, false), vec![60]);
        assert_eq!(pick(&[(0, 0), (0, MARK)], SHIFT, true, false), vec![0, MARK], "screenshot and bookmark on one key");
        assert!(pick(&alt_f10, SHIFT, true, false).is_empty(), "its own modifier isn't held");
    }

    #[test]
    fn outside_a_game_only_the_exact_keys_count() {
        assert_eq!(pick(&[(0, 60)], 0, false, false), vec![60]);
        assert!(pick(&[(0, 60)], CTRL, false, false).is_empty(), "Ctrl+F5 in a browser");
    }

    #[test]
    fn the_exact_one_wins_and_switches_stay_exact() {
        let set = [(0, 30), (SHIFT, PRIVACY), (CTRL, 120)];
        assert_eq!(pick(&set, SHIFT, true, false), vec![PRIVACY]);
        assert_eq!(pick(&set, CTRL, true, false), vec![120]);
        assert_eq!(pick(&set, CTRL | SHIFT, true, false), vec![120], "the nearest one, and never Privacy");
        for id in [MUTE, PRIVACY, u32::MAX - 1, u32::MAX - 3] {
            assert!(pick(&[(0, id)], SHIFT, true, false).is_empty());
        }
    }

    #[test]
    fn the_systems_own_keys_save_nothing() {
        assert!(pick(&[(0, 30)], ALT, true, true).is_empty(), "Alt+F4 with F4 as the save key");
        assert_eq!(pick(&[(0, 30)], SHIFT, true, true), vec![30]);
        assert_eq!(pick(&[(0, 30)], ALT, true, false), vec![30]);
        assert!(pick(&[(0, 30)], WIN, true, false).is_empty(), "Win+G and the like");
    }

    /// (time, key down, when the hook saw it) -> the times it answered true
    fn run(steps: &[(u64, bool, u64)]) -> Vec<u64> {
        let mut s = Second::default();
        steps.iter().filter(|(t, d, h)| s.look(*d, *h, *t)).map(|x| x.0).collect()
    }

    #[test]
    fn a_press_the_hook_missed_counts_once() {
        assert_eq!(run(&[(10_000, false, 0), (10_025, true, 0), (10_050, true, 0), (10_100, true, 0), (10_125, true, 0), (10_150, false, 0)]), vec![10_100]);
        assert_eq!(run(&[(10_000, false, 0), (10_025, true, 0), (10_050, false, 0), (10_100, false, 0)]), vec![10_100], "a very short press");
    }

    #[test]
    fn a_press_the_hook_got_is_left_alone() {
        assert!(run(&[(10_000, false, 0), (10_025, true, 10_020), (10_050, true, 10_020), (10_100, true, 10_020), (12_000, true, 10_020)]).is_empty());
        assert!(run(&[(10_000, false, 0), (10_025, true, 0), (10_050, true, 10_045), (10_200, true, 10_045)]).is_empty(), "the hook was a little late");
        assert!(run(&[(10_000, true, 0), (10_100, true, 0), (10_200, false, 0)]).is_empty(), "held since before the first look");
        assert!(run(&[(10_000, false, 0), (60_000, false, 0)]).is_empty(), "nobody presses anything");
    }
}
