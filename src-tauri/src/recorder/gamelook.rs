//! Linux: which game runs, for the watch loop and the sound loop together. Each of them read every program of the PC every 2 seconds, and the
//! sound loop read them once more for the game's family tree (24 Dec 2026). Now one answer serves both for 2.5 s, and whether a sound comes from
//! the game is asked upwards, from the program that plays to its parents: a few small files instead of all of them.
#![cfg(target_os = "linux")]

use std::sync::Mutex;
use std::time::{Duration, Instant};

type Game = Option<(String, u32, String)>;
static LAST: Mutex<Option<(Instant, Game)>> = Mutex::new(None);
const YOUNG: Duration = Duration::from_millis(2500);

/// The running game, at most 2.5 s old. `fresh` = look again now (a new sound with no game known: a game's sound can come before it's big
/// enough to count as one). The Flatpak always looks: there the game is there only while its sound is (gamecheck.rs).
pub(super) fn game(fresh: bool) -> Game {
    if crate::linuxutil::in_flatpak() {
        return super::linux_game();
    }
    let mut l = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, g)) = l.as_ref() {
        if good(!fresh, t.elapsed(), g.as_ref().map(|g| crate::linuxutil::pid_alive(g.1))) {
            return g.clone();
        }
    }
    let g = super::linux_game();
    *l = Some((Instant::now(), g.clone()));
    g
}
/// `alive` = None when no game was found
fn good(may: bool, age: Duration, alive: Option<bool>) -> bool {
    may && age < YOUNG && alive != Some(false)
}

/// `pid` is the game itself or something it started
pub(super) fn from(pid: u32, game: u32) -> bool {
    let mut p = pid;
    for _ in 0..64 {
        if p == game {
            return true;
        }
        match parent(p) {
            Some(up) if up > 1 && up != p => p = up,
            _ => return false,
        }
    }
    false
}
fn parent(pid: u32) -> Option<u32> {
    let st = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // "pid (comm) state ppid ..." - comm can contain spaces / brackets: read after the last ')'
    st.rfind(')').and_then(|i| st[i + 1..].split_whitespace().nth(1)?.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_serves_both_loops_until_the_game_closes() {
        let s = Duration::from_secs;
        assert!(good(true, s(1), Some(true)) && good(true, s(1), None));
        assert!(!good(true, s(1), Some(false)), "closed: look again now");
        assert!(!good(true, s(3), Some(true)) && !good(false, s(1), None));
    }

    #[test]
    fn a_program_the_game_started_belongs_to_it() {
        // sh starts a second sh, which waits for its own child: three levels
        let mut c = std::process::Command::new("sh").args(["-c", "sh -c 'sleep 20; true'; true"]).spawn().unwrap();
        let me = std::process::id();
        let mut kids = vec![];
        for _ in 0..100 {
            kids = super::super::audio::linux_process_tree(c.id());
            if kids.len() >= 3 { break; }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(kids.len() >= 3, "{kids:?}");
        assert!(kids.iter().all(|k| from(*k, c.id()) && from(*k, me)), "the same as the tree from above");
        assert!(!from(me, c.id()) && !from(1, me) && !from(u32::MAX, me));
        for k in kids.iter().rev() {
            let _ = std::process::Command::new("kill").arg(k.to_string()).status();
        }
        let _ = c.wait();
    }
}
