//! The song on a person's page (lib_profile.rs, mod page): its player, and how loud songs are. The volume is one for every page and
//! stays after a restart, like the slider on the website.
use crate::mpv::Mpv;
use crate::{pagelook::length as time, Pg};
use std::{cell::Cell, time::Instant};

/// what the website starts with
const FIRST: u32 = 60;
const KEY: &str = "song_vol";

/// the kept volume, 0 to 100
pub fn level() -> u32 {
    read(crate::lib_fx::ui_get(KEY))
}
fn read(v: serde_json::Value) -> u32 {
    v.as_u64().map_or(FIRST, |v| v.min(100) as u32)
}
/// kept when the mouse lets go of the slider, not on every step of the way
pub fn keep(v: u32) {
    crate::lib_fx::ui_set(KEY, serde_json::json!(v.min(100)));
}

/// Where the bar stands, in seconds, and whether it keeps waiting. After a jump the player still says the old place for a moment
/// (and the page asks only twice a second): the bar went back there and then forward again. So it stays at the place that was
/// pressed until the player is there. `aim` = that place and how many seconds ago it was pressed.
fn place(aim: Option<(f64, f64)>, at: f64, seeking: bool) -> (f64, bool) {
    match aim {
        // a song that loads slowly may take a while; a player that ends up somewhere else is believed after 1.5 s
        Some((to, ago)) if ago < if seeking { 15.0 } else { 1.5 } && (seeking || (at - to).abs() > 0.75 + ago) => (to, true),
        _ => (at, false),
    }
}

/// its player, and the place it was last sent to (0 to 1)
pub struct Player(Mpv, Cell<Option<(f32, Instant)>>);
impl Player {
    /// `from` = where it starts, 0 to 1
    pub fn start(url: &str, volume: u32, from: Option<f32>) -> Option<Player> {
        let m = Mpv::new("no", None).ok()?;
        m.set("vid", "no");
        // Echo's players stop on the last frame; here the end is the end, so over() sees it and the button plays again
        m.set("keep-open", "no");
        m.set("volume", &volume.to_string());
        if let Some(to) = from {
            m.set("start", &format!("{:.3}%", to.clamp(0.0, 1.0) * 100.0));
        }
        m.command(&["loadfile", url]);
        Some(Player(m, Cell::new(from.map(|to| (to, Instant::now())))))
    }
    /// play or pause; true = it plays now
    pub fn press(&self) -> bool {
        let pause = self.0.get("pause").as_deref() != Some("yes");
        self.0.set("pause", if pause { "yes" } else { "no" });
        !pause
    }
    pub fn volume(&self, v: u32) {
        self.0.set("volume", &v.min(100).to_string());
    }
    /// to a place in the song, 0 to 1
    pub fn seek(&self, to: f32) {
        self.1.set(Some((to, Instant::now())));
        self.0.command(&["seek", &format!("{:.3}", to.clamp(0.0, 1.0) * 100.0), "absolute-percent"]);
    }
    /// how far it is, on the page; true = it's over
    pub fn tick(&self, g: &Pg) -> bool {
        self.0.drain_events();
        if self.0.get("idle-active").as_deref() == Some("yes") {
            g.set_song_at("0:00".into());
            g.set_song_part(0.0);
            return true;
        }
        let secs = |k: &str| self.0.get(k).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite() && *v >= 0.0);
        if let (Some(at), Some(len)) = (secs("time-pos"), secs("duration").filter(|l| *l > 0.0)) {
            let aim = self.1.get().map(|(to, when)| (to as f64 * len, when.elapsed().as_secs_f64()));
            let (at, wait) = place(aim, at, self.0.get("seeking").as_deref() == Some("yes"));
            if !wait { self.1.set(None); }
            g.set_song_at(if at < 0.5 { "0:00".to_string() } else { time(at) }.into());
            g.set_song_len(time(len).into());
            g.set_song_part((at / len).min(1.0) as f32);
        }
        false
    }
}

/// a page's song: its name, and what stands next to it. `file` = it plays here; one on another site opens there
pub fn show(g: &Pg, song: &serde_json::Value, file: &str, link: &str) {
    let site = match song["site"].as_str().unwrap_or("") {
        "spotify" => "Spotify",
        "soundcloud" => "SoundCloud",
        "youtube" => "YouTube",
        _ => "",
    };
    let title: String = song["title"].as_str().unwrap_or("").chars().take(60).collect();
    g.set_song(if file.is_empty() && link.is_empty() { String::new() } else if title.is_empty() { crate::i18n::tr("Song") } else { title }.into());
    g.set_song_own(!file.is_empty());
    g.set_song_sub(if file.is_empty() { crate::i18n::tr("Opens {}").replace("{}", site) } else { String::new() }.into());
    g.set_song_vol(level() as i32);
    if !g.get_song_on() {
        g.set_song_at("0:00".into());
        g.set_song_len("0:00".into());
        g.set_song_part(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_bar_waits_where_it_was_pressed() {
        // from 0:10 to 1:30: the player still says 0:10, jumps, and is there
        assert_eq!(place(Some((90.0, 0.1)), 10.0, false), (90.0, true));
        assert_eq!(place(Some((90.0, 0.5)), 10.4, true), (90.0, true));
        assert_eq!(place(Some((90.0, 0.6)), 90.2, false), (90.2, false));
        // half a second later it has played on
        assert_eq!(place(Some((90.0, 1.0)), 91.0, false), (91.0, false));
        // it landed somewhere else, or never came: the player is right
        assert_eq!(place(Some((90.0, 1.6)), 84.0, false), (84.0, false));
        assert_eq!(place(Some((90.0, 16.0)), 10.0, true), (10.0, false));
        assert_eq!(place(None, 10.0, true), (10.0, false));
    }
    #[test]
    fn the_kept_volume_is_a_whole_number_up_to_100() {
        use serde_json::json;
        assert_eq!((read(json!(null)), read(json!("loud")), read(json!(-3))), (60, 60, 60));
        assert_eq!((read(json!(0)), read(json!(30)), read(json!(900))), (0, 30, 100));
    }
}
