//! The song on a person's page (lib_profile.rs, mod page): its player, and how loud songs are. The volume is one for every page and
//! stays after a restart, like the slider on the website.
use crate::mpv::Mpv;
use crate::{pagelook::length as time, Pg};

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

pub struct Player(Mpv);
impl Player {
    pub fn start(url: &str, volume: u32) -> Option<Player> {
        let m = Mpv::new("no", None).ok()?;
        m.set("vid", "no");
        // Echo's players stop on the last frame; here the end is the end, so over() sees it and the button plays again
        m.set("keep-open", "no");
        m.set("volume", &volume.to_string());
        m.command(&["loadfile", url]);
        Some(Player(m))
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
    fn the_kept_volume_is_a_whole_number_up_to_100() {
        use serde_json::json;
        assert_eq!((read(json!(null)), read(json!("loud")), read(json!(-3))), (60, 60, 60));
        assert_eq!((read(json!(0)), read(json!(30)), read(json!(900))), (0, 30, 100));
    }
}
