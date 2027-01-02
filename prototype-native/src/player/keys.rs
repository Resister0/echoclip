//! Keys on clips, the app side (21 Dec 2026): switches echo-core's keytrail on and off from the settings, tells it
//! whether a game is in front, saves a clip's keys next to it (<thumbs>/<stem>.keys.json) and works out what the player
//! draws at a moment: which keys are down, how far a key let go has faded, and the bars of "With a trail".
use echo_core::keytrail;
use std::path::{Path, PathBuf};

/// one note from the file: seconds into the clip, key id, down
pub type Ev = (f32, u8, bool);

/// a key let go fades out over this long in "Only what's pressed"
pub const FADE: f32 = 0.45;
/// "With a trail" shows the last 1.5 s
pub const SPAN: f32 = 1.5;
/// its lanes: W A S D Space, left and right click
pub const LANES: [u8; 7] = [0, 1, 2, 3, 4, 16, 17];

/// the settings changed (and at start): on / off, and how long the notes are kept (the replay buffer and a little)
pub fn apply(on: bool, buffer_secs: f64) {
    if let Ok(mut k) = keytrail::KEEP.lock() { *k = buffer_secs + 30.0; }
    keytrail::set_on(on);
}

/// the game check (every 3 s), `running` = the game Echo found. Windows: the game in front, and its window (each press
/// is checked against it). Linux can't always tell which window is in front, so a running game counts only while the X
/// server says the window in front is that game's or fills the screen (and isn't a browser); without an X server (a
/// game only in Wayland) no keys are noted.
pub fn front(running: Option<&str>) {
    if !keytrail::ON.load(std::sync::atomic::Ordering::Relaxed) { return keytrail::set_front(None); }
    #[cfg(windows)]
    let found = {
        let _ = running;
        let g = echo_core::recorder::detect_game();
        if g.is_some() { keytrail::HWND.store(echo_core::winutil::foreground_hwnd(), std::sync::atomic::Ordering::Relaxed); }
        g
    };
    #[cfg(target_os = "linux")]
    let found = running.filter(|g| echo_core::linuxmon::x11_front().is_some_and(|w| front_is_game(g, &w.instance, &w.class, &w.title, w.fullscreen))).map(String::from);
    #[cfg(not(any(windows, target_os = "linux")))]
    let found: Option<String> = { let _ = running; None };
    keytrail::set_front(found.as_deref());
}

/// Linux, for one press: the window in front is the game Echo found in the last 10 s
#[cfg(target_os = "linux")]
pub fn game_in_front() -> bool {
    let Some(r) = crate::rec_core::rec() else { return false };
    let g = r.last_game.lock().ok().and_then(|g| g.as_ref().filter(|(_, t)| t.elapsed().as_secs() < 10).map(|(n, _)| n.clone()));
    g.is_some_and(|g| echo_core::linuxmon::x11_front().is_some_and(|w| front_is_game(&g, &w.instance, &w.class, &w.title, w.fullscreen)))
}

/// Linux: the X window in front belongs to the game `g` (its tests run everywhere)
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn front_is_game(g: &str, instance: &str, class: &str, title: &str, fullscreen: bool) -> bool {
    const BROWSERS: [&str; 8] = ["firefox", "chrom", "brave", "vivaldi", "opera", "edge", "librewolf", "zen"];
    let low = |s: &str| s.to_lowercase();
    let (g, i, c, t) = (low(g), low(instance), low(class), low(title));
    if BROWSERS.iter().any(|b| i.contains(b) || c.contains(b)) { return false; }
    let named = !g.is_empty() && (t.contains(&g) || i.contains(&g) || c.contains(&g) || c.starts_with("steam_app_"));
    named || fullscreen
}

fn file(clip: &Path, thumbs: &Path) -> Option<PathBuf> {
    clip.file_stem().map(|s| thumbs.join(format!("{}.keys.json", s.to_string_lossy())))
}

/// a saved clip from `start` to `end` (unix seconds): its keys next to its bookmarks
pub fn write(clip: &str, start: f64, end: f64) {
    keytrail::write(clip, &crate::library::find_clips_dir().join(".thumbs"), start, end);
}

/// a clip's keys, for the player; none when it has no file or the file isn't one I know
pub fn read(clip: &Path, thumbs: &Path) -> Vec<Ev> {
    let Some(s) = file(clip, thumbs).and_then(|f| std::fs::read_to_string(f).ok()) else { return vec![] };
    parse(&s)
}

/// the file's text -> notes; keys by name, so an unknown name (a newer Echo's) is skipped
pub fn parse(s: &str) -> Vec<Ev> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(s) else { return vec![] };
    v["keys"].as_array().map_or(vec![], |rows| {
        rows.iter().filter_map(|r| {
            let id = keytrail::NAMES.iter().position(|n| Some(*n) == r[1].as_str())? as u8;
            Some((r[0].as_f64()? as f32, id, r[2].as_u64()? == 1))
        }).collect()
    })
}

/// at `t` (seconds into the clip): per key id, 1 = down, then down to 0 over FADE once let go; and when it last went down
pub fn state_at(ev: &[Ev], t: f32) -> ([f32; 21], [f32; 21]) {
    let mut a = [0f32; 21];
    let mut since = [f32::MAX; 21];
    let mut down_at = [f32::NAN; 21];
    let mut up_at = [f32::NAN; 21];
    for e in ev.iter().take_while(|e| e.0 <= t) {
        let i = e.1 as usize;
        if i >= 21 { continue; }
        if e.2 { down_at[i] = e.0; up_at[i] = f32::NAN; } else { up_at[i] = e.0; }
    }
    for i in 0..21 {
        if down_at[i].is_nan() { continue; }
        a[i] = if up_at[i].is_nan() { 1.0 } else { (1.0 - (t - up_at[i]) / FADE).clamp(0.0, 0.98) };
        since[i] = down_at[i];
    }
    (a, since)
}

/// "Only what's pressed": the keys to show, oldest press first
pub fn shown(a: &[f32; 21], since: &[f32; 21]) -> Vec<(u8, f32)> {
    let mut v: Vec<(u8, f32)> = (0..21u8).filter(|i| a[*i as usize] > 0.0).map(|i| (i, a[i as usize])).collect();
    v.sort_by(|x, y| since[x.0 as usize].total_cmp(&since[y.0 as usize]));
    v
}

/// "With a trail" at `t`: (lane, y0, y1) per press in the last SPAN, 0 = now, 1 = SPAN ago; y0 = when it went down
pub fn bars(ev: &[Ev], t: f32) -> Vec<(i32, f32, f32)> {
    let mut out = vec![];
    for (lane, id) in LANES.iter().enumerate() {
        let mut down: Option<f32> = None;
        let mut push = |a: f32, b: f32| {
            if b >= t - SPAN && a <= t { out.push((lane as i32, ((t - a) / SPAN).min(1.0), ((t - b.min(t)) / SPAN).max(0.0))); }
        };
        for e in ev.iter().filter(|e| e.1 == *id && e.0 <= t) {
            if e.2 { down = Some(e.0); } else if let Some(d) = down.take() { push(d, e.0); }
        }
        if let Some(d) = down { push(d, t); }
    }
    out
}

/// the word a key shows as in "Only what's pressed"
pub fn label(id: u8) -> String {
    match keytrail::NAMES.get(id as usize).copied().unwrap_or("") {
        "LMB" => crate::i18n::tr("Left click"),
        "RMB" => crate::i18n::tr("Right click"),
        "MMB" => crate::i18n::tr("Middle click"),
        "M4" | "M5" => crate::mousekeys::label(if id == 19 { "Mouse4" } else { "Mouse5" }).unwrap_or_default(),
        n => n.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_reads_back_and_skips_names_it_doesnt_know() {
        let s = r#"{"v":1,"keys":[[0,"W",1],[1.25,"LMB",1],[1.5,"LMB",0],[2,"Jump",1],[3,"W",0]]}"#;
        assert_eq!(parse(s), vec![(0.0, 0, true), (1.25, 16, true), (1.5, 16, false), (3.0, 0, false)]);
        assert!(parse("not json").is_empty());
    }

    #[test]
    fn down_keys_are_lit_and_let_go_ones_fade() {
        let ev = vec![(0.0, 0, true), (1.0, 1, true), (1.2, 1, false), (2.0, 0, false)];
        let (a, since) = state_at(&ev, 1.1);
        assert_eq!((a[0], a[1], a[2]), (1.0, 1.0, 0.0));
        let (a, _) = state_at(&ev, 1.2 + FADE / 2.0);
        assert!(a[1] > 0.4 && a[1] < 0.6, "half faded: {}", a[1]);
        assert_eq!(a[0], 1.0);
        let (a, _) = state_at(&ev, 3.0);
        assert_eq!((a[0], a[1]), (0.0, 0.0));
        // oldest press first
        let (a, s2) = state_at(&ev, 1.1);
        assert_eq!(shown(&a, &s2).iter().map(|k| k.0).collect::<Vec<_>>(), vec![0, 1]);
        assert_eq!(since[0], 0.0);
    }

    #[test]
    fn trail_bars_cover_the_last_second_and_a_half() {
        let ev = vec![(0.0, 0, true), (0.5, 0, false), (1.0, 16, true)];
        // at 1.2: W held 0..0.5 -> y0 = 1.2/1.5 = 0.8, y1 = 0.7/1.5; left click still down -> from 0.2/1.5 to 0
        let b = bars(&ev, 1.2);
        assert_eq!(b.len(), 2);
        assert_eq!(b[0].0, 0);
        assert!((b[0].1 - 0.8).abs() < 1e-4 && (b[0].2 - 0.7 / 1.5).abs() < 1e-4);
        assert_eq!(b[1].0, 5);
        assert!(b[1].2 == 0.0);
        // much later the W press has scrolled out
        assert_eq!(bars(&ev, 3.0).iter().filter(|b| b.0 == 0).count(), 0);
    }

    #[test]
    fn linux_counts_only_the_games_own_window_or_a_full_screen_one() {
        assert!(front_is_game("Counter-Strike 2", "cs2", "cs2", "Counter-Strike 2", false));
        assert!(front_is_game("Elden Ring", "steam_app_1245620", "steam_app_1245620", "ELDEN RING", false));
        assert!(front_is_game("Some Game", "x", "y", "z", true));
        assert!(!front_is_game("Counter-Strike 2", "discord", "discord", "#general", false));
        assert!(!front_is_game("Counter-Strike 2", "firefox", "firefox", "Counter-Strike 2 - YouTube", true));
    }
}
