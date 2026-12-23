//! Settings page: Echo's settings.json, read and written key by key.
//!
//! The file is Echo's own (%APPDATA%\EchoClip\settings.json, was Clipper). The prototype only ever changes the keys you touch:
//! it re-reads the file, replaces that one key, and swaps the file in atomically (tmp + rename) - every other
//! field, including the encrypted secrets ("enc:..."), stays byte-for-byte what Echo wrote.
//! Note: a RUNNING Echo keeps its own copy in memory and writes it back on its next save (it doesn't watch the
//! file), so test with Echo closed - or expect Echo to undo prototype changes.
//!
//! The page itself is one table (`section()`), mirroring ui/index.html's #page-settings: titles, texts, options and
//! hints are copied from there. Slint draws whatever rows the table returns, so search, dimmed rows and live
//! values all come from this one place.
use crate::{SBox, SNav, SOpt, SRow, ThemeCard};
use serde_json::{json, Map, Value};
use slint::{Color, ModelRc, SharedString, VecModel};
use std::path::PathBuf;
pub use crate::clipsdir::bad_clips_dir;



/// Echo's defaults (settings.rs Default) for every key the page shows
fn defaults() -> Value {
    json!({
        "hotkeys": [{"keys": "Alt+F10", "seconds": 30}, {"keys": "Alt+F11", "seconds": 180}],
        "resolution": "native", "fps": 60, "bitrate_mbps": 33,
        "desktop_audio": true, "desktop_volume": 1.0, "mic": true, "mic_volume": 1.0, "mic_device": "", "desktop_device": "", "voice_device": "",
        "app_tracks": true, "fullscreen_games": true,
        "clips_dir": echo_core::settings::videos_dir().join("EchoClips").to_string_lossy(),
        // the recorder's own numbers (bug hunt 2 F7: the QP / Quality boxes were empty while it used 20 / 75)
        "rec_fps": 0, "rec_kbps": 0, "rec_max_kbps": 0, "rec_qp": 20, "rec_cq": 75,
        "max_storage_gb": 0, "start_with_windows": false, "run_as_admin": false, "auto_elevate": false, "start_minimized": false, "close_to_tray": true,
        "discord_presence": true, "discord_game_only": false, "discord_details": true,
        "sound_on_save": true, "sound_on_fail": true, "sound_volume": 0.6,
        "name_by_game": true, "game_folders": true, "caption_model": "base", "voice_clip": false,
        "screenshot_key": if cfg!(target_os = "linux") { "Alt+F12" } else { "Shift+F10" },
        "bookmark_key": "Shift+F9", "show_overlay": true, "on_this_day": true, "idle_pause_min": 10,
        "copy_default": "full", "fit_res": 0, "fit_fps": 0, "discord_free_mb": 20.0, "discord_basic_mb": 50.0, "discord_nitro_mb": 1000.0, "discord_custom_mb": 100.0,
        "games": [], "only_while_game": false, "record_discord_calls": false, "sound_on_mark": true, "sound_on_shot": true, "sound_on_stop": true,
        "sound_files": {}, "session_key": "", "mic_mute_key": "", "show_key": "", "privacy_key": "", "clear_after_clip": false, "auto_record": false, "auto_record_wait": 0, "language": "", "push_to_talk": false, "ptt_key": "", "ptt_key2": "", "ptt_key3": "",
        "mic_denoise": true, "keys_on_clips": false, "cleanup_days": 0, "lib_view": "grid",
        "shrink_old": false, "shrink_days": 30, "shrink_av1": true, "smart_bitrate": true, "capture_cursor": true,
        "share_watermark": true, "cloud_1440": false, "smart_quality": 72, "pad_buttons": 0, "pad_seconds": 0, "watermark_style": "link", "watermark_size": 100,
        "theme": if cfg!(target_os = "linux") { "system" } else { "" }, "theme_accent": "", "theme_bg": "", "theme_hi": "",
        "monitor": "", "encoder_gpu": "", "mix_mode": "all", "vol_game": 1.0, "vol_discord": 1.0, "vol_browser": 1.0, "vol_music": 1.0,
        "mix_game": true, "mix_discord": true, "mix_browser": false, "mix_music": false, "mic_mono": false,
        "cloud_free_after": false, "link_days": 0, "up_limit": 0, "auto_copy_link": false, "cloud_upload": "favs", "cloud_download": false, "dl_v": 1,
        "capture": "screen", "codec": "h264", "buffer_in": "drive", "ec_email": "", "cloud_accounts": [], "cloud_target": "",
        // Quality > Recording: "" = the same as Clipping; the tab shown last. Without them here set() said "unknown setting".
        "quality_tab": "", "rec_resolution": "", "rec_rc": "", "rec_preset": "very_high",
        // the library grid: clips per row (fewer when the window is narrow), play a clip under the mouse
        "lib_cols": "4", "hover_play": true, "play_cpu": false,
        "auto_clips": false, "auto_do": "clip", "auto_before": 15, "auto_after": 5, "auto_max": 20,
        "auto_gap": 0, "auto_pause": 0, "auto_skip_own": true, "auto_tag": true, "auto_popup": "on", "auto_sound": "auto", "auto_volume": 0.5
    })
}

/// Echo's settings file: ECHO_SETTINGS (test hook), else exactly the file Echo's own settings.rs uses (echo-core:
/// %APPDATA%\EchoClip\settings.json, was Clipper; on Linux rec_core points APPDATA at ~/.config) - one file for both
pub fn path() -> PathBuf {
    if let Ok(p) = std::env::var("ECHO_SETTINGS") {
        return p.into();
    }
    echo_core::settings::Settings::path()
}

fn read_file(p: &PathBuf) -> Option<Map<String, Value>> {
    // a damaged file: the copy from the last save (16 Dec 2026, safesave.rs); 11 Nov 2026: without a UTF-8 byte-order mark
    let s = echo_core::safesave::read(p)?;
    match serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok()? {
        Value::Object(m) => Some(m),
        _ => None,
    }
}

pub struct Store {
    pub file: PathBuf,
    /// file + defaults for missing keys
    pub v: Map<String, Value>,
    /// the file had keys we can't parse / no file: still writable, but we say so
    pub found: bool,
    /// which button is waiting for keys: "hk:0", "shot", "mark", "long", "mute", "ptt"
    pub listening: String,
    pub sec: String,
    pub query: String,
    /// filled by main.rs: library folders (games list), sizes per folder, total size
    pub games: Vec<String>,
    pub usage: Vec<(String, u64)>,
    pub total: u64,
    pub monitors: Vec<(String, String)>,
    /// microphones (name, label) found at start (lib_setup), and the last mic test's result
    pub mics: Vec<(String, String)>,
    pub mic_test: String,
    /// the Echo Clip It test's state / last result (18 Dec 2026)
    pub voice_test: String,
    /// the device "Windows default" / "System default" is now (Echo's list_mics default)
    pub mic_default: String,
    /// output devices (name, label) + the default's name, for Audio > Sound devices (sound_devs.rs)
    pub outs: (Vec<(String, String)>, String),
}

impl Store {
    pub fn load() -> Store {
        let file = path();
        let raw = read_file(&file);
        let found = raw.is_some();
        let mut v = raw.unwrap_or_default();
        // echo-core's Settings::load does the same once (dl_v): "Get clips from my other PCs" was on by default and
        // downloaded every clip from another PC by itself - off once, a clip from another PC streams (12 Nov 2026).
        // Here too, so a Store read before echo-core's load can't save the old "on" back.
        if found && v.get("dl_v").and_then(|x| x.as_u64()).unwrap_or(0) < 1 {
            v.insert("cloud_download".into(), Value::Bool(false));
            v.insert("dl_v".into(), Value::from(1));
        }
        if let Value::Object(d) = defaults() {
            for (k, dv) in d {
                v.entry(k).or_insert(dv);
            }
        }
        // the games are off until they're picked, their events have their own starting value
        for s in &crate::autoclip::SOURCES {
            v.entry(s.key).or_insert(Value::Bool(false));
            v.entry(format!("{}_do", s.key)).or_insert(Value::String(crate::autoclip::first_do(s.key).into()));
            for e in s.events { v.entry(e.0).or_insert(Value::Bool(e.2)); }
        }
        Store { file, v, found, listening: String::new(), sec: "hotkeys".into(), query: String::new(), games: vec![], usage: vec![], total: 0, monitors: vec![], mics: vec![], mic_test: String::new(), voice_test: String::new(), mic_default: String::new(), outs: Default::default() }
    }

    /// settings.json changed behind our back (Echo's recorder saved the cloud sign-in): read it again
    pub fn reload(&mut self) {
        let fresh = Store::load();
        self.v = fresh.v;
        self.found = fresh.found;
    }

    pub fn b(&self, k: &str) -> bool {
        self.v.get(k).and_then(|x| x.as_bool()).unwrap_or(false)
    }
    pub fn n(&self, k: &str) -> f64 {
        self.v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0)
    }
    pub fn s(&self, k: &str) -> String {
        match self.v.get(k) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.as_f64().map(|f| if f.fract() == 0.0 { format!("{}", f as i64) } else { f.to_string() }).unwrap_or_default(),
            Some(Value::Bool(b)) => b.to_string(),
            _ => String::new(),
        }
    }

    /// Write these keys: re-read the file, replace only them, atomic swap. Err = message for a toast.
    pub fn write(&mut self, keys: &[(&str, Value)]) -> Result<(), String> {
        for (k, val) in keys {
            self.v.insert(k.to_string(), val.clone());
        }
        // there but unreadable right now (a sync app holds it, damaged with no copy): not saved - writing only these keys
        // over it wiped every other setting (16 Dec 2026, bug hunt A4)
        if echo_core::safesave::unreadable(&self.file) {
            return Err("Nothing was saved because Echo couldn't read settings.json. Try again in a moment.".into());
        }
        let mut disk = read_file(&self.file).unwrap_or_default();
        for (k, val) in keys {
            disk.insert(k.to_string(), val.clone());
        }
        if let Some(d) = self.file.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let tmp = self.file.with_extension("json.proto-tmp");
        echo_core::safesave::write(&self.file, &tmp, &serde_json::to_string_pretty(&Value::Object(disk)).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        // Windows: rename over a file Echo has open can fail for a moment - retry a few times
        let mut last = String::new();
        for _ in 0..5 {
            match std::fs::rename(&tmp, &self.file) {
                Ok(()) => {
                    self.found = true;
                    return Ok(());
                }
                Err(e) => last = e.to_string(),
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        let _ = std::fs::remove_file(&tmp);
        Err(format!("couldn't save settings.json: {last}"))
    }

    /// One value from the page (all values arrive as text). Returns a toast message, if any.
    pub fn set(&mut self, key: &str, val: &str) -> Option<String> {
        // only finite numbers: "inf" / "1e999" parse as f64, were saved as null, and the recorder then read every setting
        // as its default (17 Dec 2026, bug hunt 2 F1)
        let num = |s: &str| s.trim().parse::<f64>().ok().filter(|n| n.is_finite());
        let r = match key {
            // the slider shows the AVERAGE; the file keeps the encoder's maximum (Echo: avg / smart pct)
            "bitrate_avg" => {
                let avg = num(val)?;
                let max = (avg / self.smart_pct()).round().clamp(4.0, 80.0);
                self.write(&[("bitrate_mbps", json!(max as u64))])
            }
            "rec_when" => self.write(&[("only_while_game", json!(val != "all")), ("record_discord_calls", json!(val == "calls"))]),
            // switching smart bitrate keeps the average where it was
            "smart_bitrate" => {
                let on = val == "true";
                let pct = Self::pct_of(self.n("smart_quality"));
                let br = self.n("bitrate_mbps");
                let nb = (if on { br / pct } else { br * pct }).round().clamp(4.0, 80.0);
                self.write(&[("smart_bitrate", json!(on)), ("bitrate_mbps", json!(nb as u64))])
            }
            "preset" => {
                let p = PRESETS.iter().find(|p| p.0 == val)?;
                let smart = self.smart_on();
                let max = if smart { (p.4 as f64 / 0.6).round() as u64 } else { p.4 as u64 };
                let mut k = vec![("resolution", json!(p.2)), ("fps", json!(p.3)), ("bitrate_mbps", json!(max))];
                if smart {
                    k.push(("smart_quality", json!(72)));
                }
                self.write(&k)
            }
            // Settings > Quality > Recording: typed values are kept in range (for_recording() clamps the same way)
            "rec_fps" => {
                let v = num(val)?.round().clamp(10.0, 360.0);
                self.write(&[("rec_fps", json!(v as u64))])
            }
            // the slider moves in Mbps, the file keeps kbps; typed values stay in range
            "rec_kbps_mbps" => {
                let v = (num(val)?.round() * 1000.0).clamp(1000.0, 500_000.0);
                self.write(&[("rec_kbps", json!(v as u64))])
            }
            "rec_kbps" | "rec_max_kbps" => {
                let v = num(&val.replace([',', '.', ' '], ""))?.round().clamp(1000.0, 800_000.0);
                self.write(&[(key, json!(v as u64))])
            }
            "rec_qp" => {
                let v = num(val)?.round().clamp(0.0, 51.0);
                self.write(&[("rec_qp", json!(v as u64))])
            }
            "rec_cq" => {
                let v = num(val)?.round().clamp(1.0, 100.0);
                self.write(&[("rec_cq", json!(v as u64))])
            }
            "hk_add" => {
                // 9 Dec 2026: a key and a length no other hotkey has (it was always Alt+F9 + 1 min, even when Alt+F9
                // was taken); main.rs then has the new row wait for your own key
                let mut hk = self.hotkeys();
                let used: Vec<String> = self.v.values().filter_map(|x| x.as_str().map(String::from)).collect();
                let taken = |k: &str| used.iter().any(|u| u == k) || hk.iter().any(|h| h["keys"].as_str() == Some(k));
                let keys = ["Alt+F9", "Alt+F8", "Alt+F7", "Alt+F6", "Alt+F5"].into_iter().find(|k| !taken(k)).unwrap_or("Alt+F9");
                let secs = [60, 120, 300, 15].into_iter().find(|s| !hk.iter().any(|h| h["seconds"].as_u64() == Some(*s))).unwrap_or(60);
                hk.push(json!({"keys": keys, "seconds": secs}));
                self.listening = format!("hk:{}", hk.len() - 1); // the new row waits for your key
                self.write(&[("hotkeys", Value::Array(hk))])
            }
            _ if key.starts_with("hk_secs:") => {
                let i: usize = key[8..].parse().ok()?;
                let mut hk = self.hotkeys();
                hk.get_mut(i)?["seconds"] = json!(num(val)? as u64);
                self.write(&[("hotkeys", Value::Array(hk))])
            }
            _ if key.starts_with("hk_del:") => {
                let i: usize = key[7..].parse().ok()?;
                let mut hk = self.hotkeys();
                if hk.len() <= 1 {
                    return Some("Keep at least one hotkey".into());
                }
                if i < hk.len() {
                    hk.remove(i);
                }
                self.write(&[("hotkeys", Value::Array(hk))])
            }
            _ if key.starts_with("game_record:") || key.starts_with("game_folder:") => {
                let (field, name) = key.split_once(':')?;
                let field = if field == "game_record" { "record" } else { "folder" };
                let mut g = self.v.get("games").and_then(|x| x.as_array()).cloned().unwrap_or_default();
                let pos = g.iter().position(|r| r.get("name").and_then(|n| n.as_str()).is_some_and(|n| n.eq_ignore_ascii_case(name)));
                let i = match pos {
                    Some(i) => i,
                    None => {
                        g.push(json!({"name": name, "record": true, "folder": true}));
                        g.len() - 1
                    }
                };
                g[i][field] = json!(val == "true");
                self.write(&[("games", Value::Array(g))])
            }
            // never a whole drive, the home folder itself or a system folder
            "clips_dir" => {
                let p = val.trim().trim_matches('"').trim_end_matches(['\\', '/']).to_string();
                if let Some(e) = bad_clips_dir(&p) {
                    return Some(e);
                }
                // 11 Nov 2026: a typed folder that doesn't exist yet is made now - the library only opens a clips
                // folder that exists (library.rs find_clips_dir), so after the restart it showed Videos\EchoClips
                // while new clips went to the typed folder
                if std::fs::create_dir_all(&p).is_err() {
                    return Some("Couldn't make that folder. Check the drive and the name.".into());
                }
                self.write(&[("clips_dir", json!(p))])
            }
            // Settings > Games: "remove" = this isn't a game (Echo's not_games), its rule goes too
            "not_game" => {
                let mut not = self.v.get("not_games").and_then(|x| x.as_array()).cloned().unwrap_or_default();
                if !not.iter().any(|x| x.as_str().is_some_and(|x| x.eq_ignore_ascii_case(val))) {
                    not.push(json!(val));
                }
                let mut g = self.v.get("games").and_then(|x| x.as_array()).cloned().unwrap_or_default();
                g.retain(|r| !r.get("name").and_then(|n| n.as_str()).is_some_and(|n| n.eq_ignore_ascii_case(val)));
                self.games.retain(|n| !n.eq_ignore_ascii_case(val));
                self.write(&[("not_games", Value::Array(not)), ("games", Value::Array(g))])
            }
            "theme" => {
                let mut k = vec![("theme", json!(val))];
                // custom without colours yet: start from the current look
                if val == "custom" && self.s("theme_accent").is_empty() {
                    let p = theme_vars(&self.s("theme"), "", "", "");
                    k.push(("theme_accent", json!(p.accent_hex)));
                    k.push(("theme_bg", json!(p.bg_hex)));
                }
                self.write(&k)
            }
            "theme_accent" | "theme_bg" | "theme_hi" => {
                let h = val.trim();
                let h = if h.starts_with('#') { h.to_string() } else { format!("#{h}") };
                if parse_hex(&h).is_none() {
                    return Some("Use a colour like #7c5cff".into());
                }
                self.write(&[(key, json!(h.to_lowercase()))])
            }
            // no default on purpose: a missing one means "never asked" (community::mode::chosen)
            k if k == "community" || crate::community::mode::is_want(k) => self.write(&[(key, json!(val == "true"))]),
            _ => {
                // plain keys: the type comes from Echo's default, or from load()'s value (the auto-clip games and their
                // events aren't in defaults(): their switches said "unknown setting" from 1 Dec 2026)
                let d = defaults();
                let v = match d.get(key).or_else(|| self.v.get(key)) {
                    Some(Value::Bool(_)) => json!(val == "true"),
                    Some(Value::Number(n)) if n.is_f64() => json!((num(val)? * 1000.0).round() / 1000.0),
                    Some(Value::Number(_)) => json!(num(val)?.round().max(0.0) as u64),
                    Some(Value::String(_)) => json!(val),
                    _ => return Some(format!("{key}: unknown setting")),
                };
                self.write(&[(key, v)])
            }
        };
        match r {
            // applied at once + "Settings saved" (theme changes quietly)
            Ok(()) => {
                crate::lib_set::changed(key.starts_with("theme") || key == "quality_tab"); // (switching the Quality tab: no "Settings saved")
                None
            }
            Err(e) => Some(e),
        }
    }

    fn hotkeys(&self) -> Vec<Value> {
        self.v.get("hotkeys").and_then(|x| x.as_array()).cloned().unwrap_or_default()
    }

    /// a key combo arrived for the button that's listening (Echo's rules: one combo = one action, swap on clash - except
    /// a clip key with Screenshot / Bookmark / Record, which share it since 11 Dec 2026: keyshare.rs)
    pub fn key(&mut self, combo: &str) -> Option<String> {
        let me = std::mem::take(&mut self.listening);
        if me.is_empty() {
            return None;
        }
        let ptt = |i: &str| echo_core::settings::ptt_slot(i).is_some();
        let slot = |i: &str| match i {
            p if ptt(p) => echo_core::settings::ptt_slot(p),
            "shot" => Some("screenshot_key"),
            "mark" => Some("bookmark_key"),
            "long" => Some("session_key"),
            "mute" => Some("mic_mute_key"),
            "show" => Some("show_key"),
            "privacy" => Some("privacy_key"),
            _ => None,
        };
        let names = |i: &str| match i {
            "shot" => "Screenshot",
            "mark" => "Bookmark",
            "long" => "Record",
            "mute" => "Mute mic",
            "show" => "Show / hide Echo",
            "privacy" => "Privacy",
            p if ptt(p) => "Push-to-talk",
            _ => "another save key",
        };
        let mut hk = self.hotkeys();
        let get = |s: &Store, hk: &Vec<Value>, i: &str| -> String {
            match slot(i) {
                Some(k) => s.s(k),
                None => i.strip_prefix("hk:").and_then(|n| n.parse::<usize>().ok()).and_then(|n| hk.get(n)).and_then(|h| h["keys"].as_str()).unwrap_or("").to_string(),
            }
        };
        // 16 Dec 2026: Privacy and push-to-talk joined the list - a clip key on the Privacy key saved and wiped the buffer
        // in one press, one on a push-to-talk key saved a clip at every talk (only while push-to-talk is on)
        let mut all: Vec<String> = ["shot", "mark", "long", "mute", "show", "privacy"].iter().map(|s| s.to_string()).collect();
        all.extend((0..hk.len()).map(|i| format!("hk:{i}")));
        if self.b("push_to_talk") || ptt(&me) {
            all.extend(["ptt", "ptt2", "ptt3"].map(String::from));
        }
        let old = get(self, &hk, &me);
        // the push-to-talk keys are one job: they may be the same key
        let on_key: Vec<String> = all.iter().filter(|i| **i != me && !(ptt(i) && ptt(&me)) && get(self, &hk, i) == combo).cloned().collect();
        let share = !on_key.is_empty() && on_key.iter().all(|o| crate::keyshare::shares(&me, o));
        // 17 Dec 2026 (bug hunt 2, F2): the slot that CAN'T share is the one that moves - the first on the key was often
        // Screenshot (it shares), so it moved and both clip keys stayed on one key
        let clash: Vec<String> = on_key.iter().filter(|o| !crate::keyshare::shares(&me, o)).cloned().collect();
        let other = if share { None } else { clash.first().cloned() };
        let mut writes: Vec<(String, Value)> = vec![];
        let mut put = |i: &str, v: &str, hk: &mut Vec<Value>| match slot(i) {
            Some(k) => writes.push((k.to_string(), json!(v))),
            None => {
                if let Some(h) = i.strip_prefix("hk:").and_then(|n| n.parse::<usize>().ok()).and_then(|n| hk.get_mut(n)) {
                    h["keys"] = json!(v);
                }
            }
        };
        put(&me, combo, &mut hk);
        let mut msg = share.then(|| crate::keyshare::note(combo, &[on_key.clone(), vec![me.clone()]].concat()));
        if let Some(o) = &other {
            put(o, &old, &mut hk);
            // the other talk keys on that key move with it (else the clash stays)
            for t in on_key.iter().filter(|t| ptt(o) && ptt(t) && *t != o) {
                put(t, &old, &mut hk);
            }
            msg = Some(format!("{} was used by {}. The two keys were swapped.", combo.replace('+', " + "), names(o)));
            // more that can't share it (rare): they lose the key
            let rest: Vec<&String> = clash.iter().skip(1).filter(|t| !(ptt(o) && ptt(t))).collect();
            for t in &rest {
                put(t, "", &mut hk);
            }
            if !rest.is_empty() {
                msg = Some(format!("{} was used by {}. The keys were swapped and {} now has no key.", combo.replace('+', " + "), names(o),
                    rest.iter().map(|t| names(t)).collect::<Vec<_>>().join(", ")));
            }
        }
        let mut w: Vec<(&str, Value)> = writes.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        w.push(("hotkeys", Value::Array(hk)));
        if let Err(e) = self.write(&w) {
            return Some(e);
        }
        // the new key works right away (not on the recorder's next 3 s look at the file)
        crate::lib_set::changed(false);
        msg
    }

    fn pct_of(q: f64) -> f64 {
        if q <= 72.0 {
            0.6
        } else if q <= 82.0 {
            0.75
        } else {
            0.9
        }
    }
    /// Linux records a constant bitrate (gpu-screen-recorder): no "average" there
    fn smart_on(&self) -> bool {
        self.b("smart_bitrate") && !cfg!(target_os = "linux")
    }
    fn smart_pct(&self) -> f64 {
        if self.smart_on() {
            Self::pct_of(self.n("smart_quality"))
        } else {
            1.0
        }
    }

    /// quality hero: big line, GPU line, per minute, per clip, clip label
    pub fn hero(&self) -> (String, String, String, String, String) {
        // the Recording tab shows what Record records with, per hour (29 Nov 2026)
        let rec = self.s("quality_tab") == "rec";
        let pick = |own: &str, clip: &str| if rec && self.n(own) > 0.0 || rec && matches!(self.v.get(own), Some(Value::String(x)) if !x.is_empty()) { self.s(own) } else { self.s(clip) };
        let res = match pick("rec_resolution", "resolution").as_str() {
            "native" => "Native".to_string(),
            r => format!("{r}p"),
        };
        let fps = pick("rec_fps", "fps");
        let br: f64 = if rec && self.n("rec_kbps") > 0.0 { self.n("rec_kbps") / 1000.0 } else { self.n("bitrate_mbps") };
        let big = if self.smart_on() {
            format!("{res}  ·  {fps} fps  ·  avg {} Mbps", (br * self.smart_pct()).round())
        } else {
            format!("{res}  ·  {fps} fps  ·  {br} Mbps")
        };
        let codec = match self.s("codec").as_str() {
            "hevc" => "HEVC",
            "av1" => "AV1",
            _ => "H.264",
        };
        let sub = format!("Recorded with your graphics card ({codec})");
        let mb_min = br * 60.0 / 8.0 * self.smart_pct() + 2.0;
        // 21 Dec 2026: smart bitrate records at constant quality under a ceiling, so a calm screen (a web page, the
        // desktop) takes a fraction of the average - 10 min of browser came out at 24 MB a minute against "≈ 94 MB".
        // The number is what a busy game comes to: "up to" says so.
        let about = |bytes: f64, up: bool| if up { format!("up to ≈ {}", crate::library::fmt_size(bytes as u64)) } else { format!("≈ {}", crate::library::fmt_size(bytes as u64)) };
        if rec {
            // the Recording tab's own rate control
            let rc = self.s("rec_rc");
            let kb = (br * 1000.0).round() as u64;
            let kbs = if kb >= 1000 { format!("{},{:03} kbps", kb / 1000, kb % 1000) } else { format!("{kb} kbps") };
            let step = match self.s("rec_preset").as_str() { "medium" => "Medium", "high" => "High", "ultra" => "Ultra", _ => "Very high" };
            let tail = match rc.as_str() {
                "cbr" => format!("CBR {kbs}"),
                "vbr" if cfg!(windows) => format!("VBR {kbs}"),
                "vbr" => format!("VBR {step}"),
                "cqp" if cfg!(windows) => format!("CQP {}", self.s("rec_qp")),
                "cqp" => format!("CQP {step}"),
                "cq" => format!("Quality {}", self.s("rec_cq")),
                _ => String::new(),
            };
            if !tail.is_empty() {
                let big = format!("{res}  ·  {fps} fps  ·  {tail}");
                if matches!(rc.as_str(), "cbr") || (rc == "vbr" && cfg!(windows)) {
                    let mb_min = br * 60.0 / 8.0 + 2.0;
                    let up = rc == "vbr";
                    return (big, sub, about(mb_min * 1e6, up), about(mb_min * 60e6, up), "per hour".into());
                }
                // constant quality: the size follows the picture
                return (big, sub, "size varies".into(), String::new(), String::new());
            }
            return (big, sub, about(mb_min * 1e6, self.smart_on()), about(mb_min * 60e6, self.smart_on()), "per hour".into());
        }
        let secs = self.hotkeys().first().and_then(|h| h["seconds"].as_f64()).unwrap_or(60.0);
        (
            big,
            sub,
            about(mb_min * 1e6, self.smart_on()),
            about(mb_min * 1e6 * secs / 60.0, self.smart_on()),
            format!("per {} clip", crate::library::fmt_len(secs as u64)),
        )
    }
}

/// Linux desktops where Echo can't read single keys itself (hotkey_linux by_place); Windows always can
fn keys_unheard() -> bool {
    #[cfg(target_os = "linux")]
    return !echo_core::hotkey::by_place();
    #[cfg(not(target_os = "linux"))]
    false
}

const PRESETS: [(&str, &str, &str, u32, u32, &str); 4] = [
    ("low", "Low", "720", 30, 6, "720p · 30 FPS · 6 Mbps"),
    ("std", "Standard", "1080", 60, 12, "1080p · 60 FPS · 12 Mbps"),
    ("high", "High", "native", 60, 20, "Native · 60 FPS · 20 Mbps"),
    ("ultra", "Ultra", "native", 60, 40, "Native · 60 FPS · 40 Mbps"),
];
const LENGTHS: [u64; 9] = [15, 30, 60, 120, 180, 300, 600, 900, 1200];

use crate::bitratehint::rec_mbps; // the Quality page's suggested bitrate (moved there 8 Dec 2026)

const SECOND_KEY: &str = "Saves a clip of another length, such as a short one for quick moments or a long one for whole rounds.";

pub const NAV: [(&str, &str, &str, &str); 11] = [
    ("hotkeys", "Capture Hotkeys", "RECORDING", "M4 6h16a2 2 0 0 1 2 2v8a2 2 0 0 1 -2 2h-16a2 2 0 0 1 -2 -2v-8a2 2 0 0 1 2 -2z M6 10h.1M10 10h.1M14 10h.1M18 10h.1M7 14h10"),
    ("quality", "Quality", "", "M4 6h10M18 6h2M4 12h4M12 12h8M4 18h12M20 18h0 M14 6a2 2 0 1 0 4 0a2 2 0 1 0 -4 0z M8 12a2 2 0 1 0 4 0a2 2 0 1 0 -4 0z M16 18a2 2 0 1 0 4 0a2 2 0 1 0 -4 0z"),
    ("audio", "Audio", "", "M4 9v6h4l5 4V5L8 9z M16 9a4 4 0 0 1 0 6M19 6a8 8 0 0 1 0 12"),
    ("games", "Games", "", "M7 7h10a5 5 0 0 1 5 5v1a5 5 0 0 1 -5 5h-10a5 5 0 0 1 -5 -5v-1a5 5 0 0 1 5 -5z M7 11v3M5.5 12.5h3 M15.2 11.5a0.8 0.8 0 1 0 1.6 0a0.8 0.8 0 1 0 -1.6 0z M17.2 13.5a0.8 0.8 0 1 0 1.6 0a0.8 0.8 0 1 0 -1.6 0z"),
    ("auto", "Auto-clips", "", "M13 3L5 13.5h6L10 21l8-10.5h-6z"),
    ("storage", "Clips & Storage", "STORAGE", "M5 4h14a2 2 0 0 1 2 2v3a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-3a2 2 0 0 1 2 -2z M5 13h14a2 2 0 0 1 2 2v3a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-3a2 2 0 0 1 2 -2z M7 7.5h.1M7 16.5h.1"),
    ("cloud", "Cloud", "", "M7 19a5 5 0 0 1-.7-9.95A6 6 0 0 1 18 9a4.5 4.5 0 0 1 0 10z"),
    ("profile", "Echo Profile", "APP", "M8 8a4 4 0 1 0 8 0a4 4 0 1 0 -8 0z M4 21a8 8 0 0 1 16 0"),
    ("community", "Community", "", "M9 11a3 3 0 1 0 0-6 3 3 0 0 0 0 6z M3.5 19a5.5 5.5 0 0 1 11 0 M16 5.3a3 3 0 0 1 0 5.5 M17.3 13.8a5.5 5.5 0 0 1 3.2 5.2"),
    ("appearance", "Appearance", "", "M12 3a9 9 0 1 0 0 18c1.1 0 1.6-.8 1.6-1.6 0-.5-.2-.8-.4-1.1-.3-.3-.4-.7-.4-1.1 0-.9.7-1.6 1.6-1.6H16a5 5 0 0 0 5-5C21 6.6 17 3 12 3z M6.5 11a1 1 0 1 0 2 0a1 1 0 1 0 -2 0z M9 7a1 1 0 1 0 2 0a1 1 0 1 0 -2 0z M13.5 7a1 1 0 1 0 2 0a1 1 0 1 0 -2 0z"),
    ("app", "App Settings", "", "M9 12a3 3 0 1 0 6 0a3 3 0 1 0 -6 0z M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1L7 17M17 7l2.1-2.1"),
];

/// English here; ui/settings.slint shows them through Tr.t, so a language switch changes them at once
pub fn nav() -> ModelRc<SNav> {
    let mut list = NAV.to_vec();
    // with Community on, my profile opens from my picture in the top bar; the page is still there, from "Edit profile" and the search
    if let Some(i) = list.iter().position(|n| n.0 == "profile").filter(|_| crate::community::mode::shows("prof")) {
        list[i + 1].2 = list[i].2;
        list.remove(i);
    }
    let v: Vec<SNav> = list.iter().enumerate().map(|(i, (id, label, head, icon))| SNav { rows: 1 + list[i + 1..].iter().take_while(|n| n.2.is_empty()).count() as i32, id: (*id).into(), label: (*label).into(), head: (*head).into(), icon: (*icon).into() }).collect();
    ModelRc::new(VecModel::from(v))
}

// ---------- rows ----------

/// one row while building (turned into Slint's SRow at the end)
#[derive(Default, Clone)]
struct R {
    kind: &'static str,
    tint: String,
    key: String,
    key2: String,
    label: String,
    sub: String,
    on: bool,
    on2: bool,
    value: String,
    num: f32,
    min: f32,
    max: f32,
    step: f32,
    vtext: String,
    opts: Vec<(String, String, String)>,
    keys: Vec<String>,
    btn: String,
    act: String,
    btn2: String,
    act2: String,
    dep: bool,
    why: String,
    listen: bool,
    col: bool,
    /// a picture file shown in the row (a game's icon)
    icon: String,
}

struct B {
    title: String,
    btn: String,
    act: String,
    rows: Vec<R>,
}

fn opt(v: &str, l: &str) -> (String, String, String) {
    (v.into(), l.into(), String::new())
}
fn opth(v: &str, l: &str, h: &str) -> (String, String, String) {
    (v.into(), l.into(), h.into())
}
fn days_opts(v: &[(u32, &str)]) -> Vec<(String, String, String)> {
    v.iter().map(|(n, l)| opt(&n.to_string(), l)).collect()
}


/// the self-test's button + result lines (lib_set keeps the state). Settings = Echo's #stres (every
/// check + a summary); setup = Echo's #sutest (only the problems in red, or one green line). opts: (kind, name, detail)
fn self_test_row(r: &mut R, setup: bool) {
    let (running, res) = crate::lib_set::self_test_state();
    if running {
        // 11 Nov 2026: counts down the 6 s of recording (lib_set ticks once a second), then the checks
        let s = crate::lib_set::self_test_secs();
        let recording = s < 6;
        r.btn = if recording { format!("Testing… ({} s)", 6 - s) } else { "Checking…".into() };
        let line = if recording {
            "Recording a short test clip. Play some sound and say something now."
        } else {
            "Checking the video, picture and audio tracks of the test clip…"
        };
        r.opts = vec![opth("wait", "", line)];
        return;
    }
    r.opts = match res {
        None => vec![],
        Some(Err(e)) => vec![opth(if setup { "badline" } else { "bad" }, "", &e)],
        Some(Ok(rows)) if setup => {
            let bad: Vec<_> = rows.iter().filter(|x| !x.1).map(|(n, _, d)| opth("badline", "", &format!("× {n}: {d}"))).collect();
            if bad.is_empty() {
                vec![opth("okline", "", "✓ Everything works. You're ready to clip.")]
            } else {
                bad
            }
        }
        Some(Ok(rows)) => {
            let bad = rows.iter().filter(|x| !x.1).count();
            let mut v: Vec<_> = rows.iter().map(|(n, ok, d)| opth(if *ok { "ok" } else { "bad" }, n, d)).collect();
            v.push(opth("", "", &if bad > 0 { format!("{bad} problem{} found. The details are also in the log.", if bad == 1 { "" } else { "s" }) } else { "Everything works.".into() }));
            v
        }
    };
}

/// Echo's game icon file (<Echo's data folder>/icons/<safe name>.png, recorder.rs safe_name), "" = none
fn game_icon_file(name: &str) -> String {
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' }).collect();
    let p = echo_core::recorder::app_dir_pub().join("icons").join(format!("{safe}.png"));
    if p.is_file() {
        p.to_string_lossy().into_owned()
    } else {
        // 29 Nov 2026: FiveM showed a plain "F" though the library has its icon (from a game whose clips go there,
        // or the account's icon of it)
        crate::library::LibModel::game_icon_path(name).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
    }
}

thread_local! {
    /// game icons already loaded: file -> (modified, picture)
    static ICONS: std::cell::RefCell<std::collections::HashMap<String, (Option<std::time::SystemTime>, slint::Image)>> = Default::default();
}
fn icon_image(file: &str) -> slint::Image {
    if file.is_empty() {
        return slint::Image::default();
    }
    let t = std::fs::metadata(file).and_then(|m| m.modified()).ok();
    ICONS.with(|c| {
        let mut c = c.borrow_mut();
        if let Some((t0, img)) = c.get(file) {
            if *t0 == t {
                return img.clone();
            }
        }
        let img = slint::Image::load_from_path(std::path::Path::new(file)).unwrap_or_default();
        c.insert(file.to_string(), (t, img.clone()));
        img
    })
}

pub fn key_parts(keys: &str) -> Vec<String> {
    if keys.is_empty() {
        return vec![];
    }
    keys.split('+').map(|k| crate::mousekeys::label(k).or_else(|| crate::ownkeys::numpad_label(k)).unwrap_or_else(|| k.trim_start_matches("Key").trim_start_matches("Digit").replace("Control", "Ctrl"))).collect()
}

fn pad_name(bits: u64) -> String {
    let n = [
        (0x20, "Back"), (0x10, "Start"), (0x100, "LB"), (0x200, "RB"), (0x400, "LT"), (0x800, "RT"), (0x1000, "A"), (0x2000, "B"), (0x4000, "X"), (0x8000, "Y"),
        (0x40, "L-stick"), (0x80, "R-stick"), (0x1, "Up"), (0x2, "Down"), (0x4, "Left"), (0x8, "Right"),
    ];
    let v: Vec<&str> = n.iter().filter(|(b, _)| bits & b != 0).map(|(_, s)| *s).collect();
    if v.is_empty() {
        "Off".into()
    } else {
        v.join(" + ")
    }
}

impl Store {
    fn sw(&self, key: &str, label: &str, sub: &str) -> R {
        R { kind: "switch", key: key.into(), label: label.into(), sub: sub.into(), on: self.b(key), ..Default::default() }
    }
    fn sel(&self, key: &str, label: &str, sub: &str, opts: Vec<(String, String, String)>) -> R {
        R { kind: "select", key: key.into(), label: label.into(), sub: sub.into(), value: self.s(key), opts, ..Default::default() }
    }
    /// segmented buttons, hint of the picked option under the label (Echo's select.segsrc)
    fn seg(&self, key: &str, label: &str, opts: Vec<(String, String, String)>) -> R {
        let value = self.s(key);
        let hint = opts.iter().find(|o| o.0 == value).map(|o| o.2.clone()).unwrap_or_default();
        R { kind: "seg", key: key.into(), label: label.into(), sub: hint, value, opts, col: true, ..Default::default() }
    }
    fn pct_slider(&self, key: &str, label: &str, sub: &str, max: f32, sw: Option<&str>) -> R {
        let n = self.n(key) as f32;
        R {
            kind: "slider",
            key: key.into(),
            key2: sw.unwrap_or("").into(),
            on2: sw.map(|k| self.b(k)).unwrap_or(false),
            label: label.into(),
            sub: sub.into(),
            num: n,
            min: 0.0,
            max,
            step: 0.05,
            vtext: format!("{}%", (n * 100.0).round()),
            ..Default::default()
        }
    }
    /// Settings > Quality > Recording (29 Nov 2026): what the Record button records with ("" / 0 = Clipping's)
    fn rec_rows(&self) -> Vec<R> {
        let own = |k: &str| if self.n(k) > 0.0 || matches!(self.v.get(k), Some(Value::String(x)) if !x.is_empty()) { self.s(k) } else { String::new() };
        let res = Some(own("rec_resolution")).filter(|x| !x.is_empty()).unwrap_or_else(|| self.s("resolution"));
        let fps = Some(own("rec_fps")).filter(|x| !x.is_empty()).unwrap_or_else(|| self.s("fps"));
        let kbps = if self.n("rec_kbps") > 0.0 { self.n("rec_kbps") } else { self.n("bitrate_mbps") * 1000.0 };
        let rc = self.s("rec_rc");
        let same = own("rec_resolution").is_empty() && own("rec_fps").is_empty() && own("rec_kbps").is_empty() && rc.is_empty();
        let smart = self.smart_on();
        let fpsn: f64 = fps.parse().unwrap_or(60.0);
        let at60 = match res.as_str() { "720" => 8.0, "1080" => 12.0, _ => 20.0 };
        let plenty = rec_mbps(at60, fpsn, 500.0);
        let what = if res == "native" { "native resolution".to_string() } else { format!("{res}p") };
        let k = |n: f64| { let n = n.round() as u64; if n >= 1000 { format!("{},{:03}", n / 1000, n % 1000) } else { n.to_string() } };
        let mut rows = vec![
            R {
                kind: "info",
                sub: "Used by the Record button. If these settings differ from the Clipping settings, the recorder restarts when you press Record or Stop. That takes about a second. Your clip keys keep working while it records, but the replay buffer is empty after Stop.".into(),
                ..Default::default()
            },
            self.sw("auto_record", "Record whole games", "Record starts by itself when a game opens and saves when the game closes."),
            {
                let mut r = self.sel("auto_record_wait", "Wait before recording", "Games you close before then aren't recorded.", days_opts(&[(0, "No wait"), (30, "30 seconds"), (60, "1 min"), (120, "2 min"), (300, "5 min")]));
                r.dep = !self.b("auto_record");
                r.why = if r.dep { "Needs Record whole games".into() } else { String::new() };
                r
            },
            {
                let mut r = self.seg("rec_resolution", "Resolution", vec![opt("native", "Native"), opt("1440", "1440p"), opt("1080", "1080p"), opt("720", "720p")]);
                r.value = res.clone();
                r.sub = "Echo never enlarges the picture".into();
                r
            },
            {
                let mut r = self.seg("rec_fps", "Frame rate", vec![opt("30", "30"), opt("60", "60"), opt("120", "120"), opt("144", "144"), opt("165", "165"), opt("240", "240")]);
                r.value = fps.clone();
                r.sub = String::new();
                r
            },
            R {
                kind: "numbers",
                label: "Custom frame rate".into(),
                sub: "Any frame rate from 10 to 360. Your monitor and graphics card have to keep up.".into(),
                opts: vec![opt("rec_fps", &fps)],
                ..Default::default()
            },
        ];
        // rate control (29 Nov 2026: CBR / VBR / CQP, each with its own number). Windows: the graphics card's own
        // modes (a driver can refuse one - then Echo uses the usual one and says so in the log). Linux: CBR takes a
        // number, VBR / CQP only quality steps (gpu-screen-recorder).
        let mut modes = vec![
            opth("", "Like Clipping", if cfg!(windows) { "Uses the same Smart bitrate or fixed bitrate as your clips." } else { "Uses a fixed bitrate like your clips." }),
            opth("cbr", "CBR", "Constant bitrate. Always uses the same amount of data, so file sizes are predictable. Best for streaming and uploads."),
            opth("vbr", "VBR", if cfg!(windows) { "Variable bitrate. Aims for an average and goes up to a maximum in busy moments." } else { "Variable bitrate. It changes with the picture, and you pick a quality step." }),
            opth("cqp", "CQP", if cfg!(windows) { "Constant quantizer. The quality stays the same and the file size changes with the picture. Lower = sharper and bigger." } else { "Constant quality. The file size changes with the picture, and you pick a quality step." }),
        ];
        if cfg!(windows) {
            modes.push(opth("cq", "Quality", "Constant quality from 1 to 100. The graphics card picks the bitrate. Higher = sharper and bigger."));
        }
        let mut m = self.seg("rec_rc", "Rate control", modes);
        m.value = rc.clone();
        rows.push(m);
        let bitrate_rows = |rows: &mut Vec<R>, label: &str| {
            rows.push(R {
                kind: "slider",
                key: "rec_kbps_mbps".into(),
                label: label.into(),
                sub: if smart && rc.is_empty() {
                    format!("The most Echo uses in busy moments, because Smart bitrate is on. About {plenty} Mbps is plenty for {what} at {fps} fps.")
                } else {
                    format!("About {plenty} Mbps is plenty for {what} at {fps} fps.")
                },
                num: (kbps / 1000.0) as f32,
                min: 2.0,
                max: 200.0,
                step: 1.0,
                vtext: format!("{} kbps", k(kbps)),
                ..Default::default()
            });
            rows.push(R {
                kind: "numbers",
                label: "Bitrate (kbps)".into(),
                sub: "Any bitrate from 1,000 to 500,000 kbps (1,000 kbps = 1 Mbps). Higher = sharper and bigger files.".into(),
                opts: vec![opt("rec_kbps", &(kbps.round() as u64).to_string())],
                ..Default::default()
            });
        };
        let preset = || {
            let mut r = self.seg(
                "rec_preset",
                "Quality step",
                vec![opt("medium", "Medium"), opt("high", "High"), opt("very_high", "Very high"), opt("ultra", "Ultra")],
            );
            r.sub = "On Linux, VBR and CQP use these steps instead of numbers.".into();
            if r.value.is_empty() {
                r.value = "very_high".into();
            }
            r
        };
        match rc.as_str() {
            "" | "cbr" => bitrate_rows(&mut rows, "Bitrate"),
            "vbr" if cfg!(windows) => {
                bitrate_rows(&mut rows, "Average bitrate");
                let max = if self.n("rec_max_kbps") > 0.0 { self.n("rec_max_kbps").max(kbps) } else { kbps * 1.5 };
                rows.push(R {
                    kind: "numbers",
                    label: "Max bitrate (kbps)".into(),
                    sub: "The most Echo uses in busy moments. Starts at 1.5x the average and can't go below the average.".into(),
                    opts: vec![opt("rec_max_kbps", &(max.round() as u64).to_string())],
                    ..Default::default()
                });
            }
            "cqp" if cfg!(windows) => rows.push(R {
                kind: "numbers",
                label: "QP (0-51)".into(),
                sub: "Lower = sharper and bigger files. Most people use 18-23. 0 is lossless and makes huge files.".into(),
                opts: vec![opt("rec_qp", &self.s("rec_qp"))],
                ..Default::default()
            }),
            "cq" => rows.push(R {
                kind: "numbers",
                label: "Quality (1-100)".into(),
                sub: "Higher = sharper and bigger files. About 70-85 looks great for most games.".into(),
                opts: vec![opt("rec_cq", &self.s("rec_cq"))],
                ..Default::default()
            }),
            _ => rows.push(preset()),
        }
        if !same {
            rows.push(self.button("Same as Clipping", "Record with the Clipping settings again. Pressing Record then doesn't restart the recorder.", "Use Clipping settings", "recsame"));
        }
        rows
    }
    fn button(&self, label: &str, sub: &str, btn: &str, act: &str) -> R {
        R { kind: "button", label: label.into(), sub: sub.into(), btn: btn.into(), act: act.into(), ..Default::default() }
    }
    fn hk(&self, id: &str, label: &str, sub: &str, keys: &str) -> R {
        // 10 Nov: Linux with KDE's portal - the key KDE really uses (Echo's keyShow; not for Mute mic / PTT)
        let kde = if id == "mute" || echo_core::settings::ptt_slot(id).is_some() { None } else { crate::hdr_home::kde_show(keys) };
        R {
            kind: "hotkey",
            key: id.into(),
            label: label.into(),
            sub: sub.into(),
            btn: if kde.as_ref().is_some_and(|k| k.is_empty()) { "No key in KDE".into() } else { String::new() },
            keys: kde.unwrap_or_else(|| key_parts(keys)),
            listen: self.listening == id,
            act: format!("hkoff:{id}"),
            ..Default::default()
        }
    }

    /// the Quality presets row (Low / Standard / High / Ultra), the current one picked. Also the setup's Quality step,
    /// whichever Quality tab was open last.
    fn presets_row(&self) -> R {
        let smart = self.smart_on();
        let br = self.n("bitrate_mbps");
        let cur = PRESETS
            .iter()
            .find(|p| {
                let max = if smart { (p.4 as f64 / 0.6).round() } else { p.4 as f64 };
                self.s("resolution") == p.2 && self.n("fps") as u32 == p.3 && br == max && (!smart || self.n("smart_quality") as u32 == 72)
            })
            .map(|p| p.0)
            .unwrap_or("");
        R { kind: "presets", key: "preset".into(), value: cur.into(), opts: PRESETS.iter().map(|p| opth(p.0, p.1, p.5)).collect(), ..Default::default() }
    }

    /// title, intro text, boxes, footnote
    fn section(&self, sec: &str) -> (String, String, Vec<B>, String) {
        let bx = |title: &str, rows: Vec<R>| B { title: title.into(), btn: String::new(), act: String::new(), rows };
        match sec {
            "setup" => {
                let find = |sec: &str, f: &dyn Fn(&R) -> bool| -> Option<R> { self.section(sec).2.into_iter().flat_map(|b| b.rows).find(|r| f(r)) };
                // 29 Nov 2026: one step at a time (ui/setup.slint); the box titles are the step names.
                // Language is drawn by the setup itself (its own list), so its box has no rows.
                let mut out = vec![bx("Language", vec![])];
                if let Some(mut hk) = find("hotkeys", &|r| r.kind == "hotkey") {
                    hk.label = "Save key".into();
                    hk.act.clear();
                    hk.sub = "Press it in a game to save what just happened. Click it to pick another key. You can add more keys and lengths in Settings › Capture Hotkeys.".into();
                    let mut keys = vec![hk];
                    // a second key for another length
                    if let Some(mut k2) = find("hotkeys", &|r| r.key == "hk:1") {
                        k2.label = "Second save key".into();
                        k2.sub = SECOND_KEY.into();
                        keys.push(k2);
                    } else {
                        keys.push(self.button("Second save key", SECOND_KEY, "Add key", "hkadd"));
                    }
                    out.push(bx("Save key", keys));
                }
                let mut mic = vec![];
                // the switch on its own row, then the mic to use (greyed out while the switch is off)
                mic.push(self.sw("mic", "Record my mic", "When off, your voice isn't in clips."));
                if let Some(mut m) = find("audio", &|r| r.key == "mic_device") {
                    m.label = "Microphone".into();
                    m.sub = "Pick your headset if the default is something else.".into();
                    m.key2.clear();
                    m.why.clear();
                    m.dep = !self.b("mic");
                    mic.push(m);
                }
                let mut t = self.button("Mic test", "Say something during the 3 seconds.", "Test mic", "mictest");
                if !self.mic_test.is_empty() {
                    t.sub = self.mic_test.clone();
                }
                mic.push(t);
                out.push(bx("Microphone", mic));
                // the setup's own list (ui/setup.slint QualityRow): one row per preset - what it suits, what it records,
                // about how big a 30 s clip gets (Mbps x 30 / 8; with Smart bitrate that's the average, busy moments more)
                let cur = self.presets_row().value;
                // Above it, whether the desktop is recorded too (22 Dec 2026, it was only in Settings > Games): first, or a small window hides it
                let mut q: Vec<R> = find("games", &|r| r.key == "rec_when").into_iter().collect();
                q.extend(PRESETS
                    .iter()
                    .map(|p| R {
                        kind: "qopt",
                        key: "preset".into(),
                        key2: p.0.into(),
                        on: cur == p.0,
                        label: p.1.into(),
                        sub: match p.0 {
                            "low" => "For older PCs and laptops.",
                            "std" => "Smooth and sharp on most PCs.",
                            "high" => "Your screen's full sharpness. Needs a good graphics card.",
                            _ => "The most detail. Needs a strong graphics card.",
                        }
                        .into(),
                        vtext: if p.2 == "native" { format!("Your screen's resolution · {} FPS", p.3) } else { format!("{}p · {} FPS", p.2, p.3) },
                        value: format!("{} MB", p.4 * 30 / 8),
                        // translated here, then in capitals (the text list skips words written in capitals)
                        why: if p.0 == "std" { crate::i18n::tr("Recommended").to_uppercase() } else { String::new() },
                        ..Default::default()
                    }));
                let note = if cur.is_empty() {
                    "You have your own quality settings. Picking one here replaces them. You can change the bitrate, FPS and video format in Settings › Quality."
                } else {
                    "You can change the bitrate, FPS and video format in Settings › Quality."
                };
                q.push(R { kind: "qnote", sub: note.into(), ..Default::default() });
                // 10 Dec 2026: Record whole games is offered here too (also Settings > Quality > Recording and the Record button's menu)
                q.push(self.sw("auto_record", "Record whole games", "Records each game as one long video from when it opens until it closes. Your save key keeps working."));
                out.push(bx("Quality", q));
                // 10 Dec 2026: starting with the PC is asked, never switched on for you (stays off unless turned on here or in App Settings)
                // Start minimized (stays in the tray) as in Settings > App Settings, greyed out while starting with the PC is off
                let mut tray = self.sw("start_minimized", "Start minimized", "Echo stays in the tray when it starts with your PC. Opening it yourself always shows the window.");
                tray.dep = !self.b("start_with_windows");
                tray.why = if tray.dep { "Needs Start with your PC".into() } else { String::new() };
                out.push(bx("Start with PC", vec![self.sw("start_with_windows", if cfg!(windows) { "Start with Windows" } else { "Start with your PC" }, "Echo starts when you sign in."), tray]));
                if let Some(p) = find("hotkeys", &|r| r.act == "padset") {
                    out.push(bx("Controller", vec![p]));
                }
                // the same rows as Settings > Clips & Storage: shrink (when + switch), AV1 when the card can, limit, auto-delete
                let disk: Vec<R> = ["shrink_days", "shrink_av1", "max_storage_gb", "cleanup_days"]
                    .iter()
                    .filter_map(|k| find("storage", &|r| r.key == *k))
                    .map(|mut r| {
                        r.btn.clear();
                        r.act.clear();
                        r
                    })
                    .collect();
                out.push(bx("Disk space", disk));
                // Echo's step "6 · Test it" (setupTest): only the problems in red, or one green line
                let mut test = self.button("", "Play some sound and say something while it runs.", "Run self-test", "selftest");
                self_test_row(&mut test, true);
                // the Flatpak records only once the setup is done (one question of the desktop at a time): the test said "Not recording"
                #[cfg(target_os = "linux")]
                let waits = echo_core::linuxutil::in_flatpak() && !echo_core::linuxutil::flatpak_may_record();
                #[cfg(not(target_os = "linux"))]
                let waits = false;
                if !waits {
                    out.push(bx("Test it", vec![test]));
                }
                // Echo's drawSetupImport: the text, the apps found, then "Somewhere else?" / "Nothing found
                // automatically." + [Choose folder…] [Remind me later]
                let mut imp: Vec<R> = vec![R {
                    kind: "info",
                    sub: "Did you use Medal, SteelSeries Moments, Outplayed or another app? Echo can copy your old clips with their dates and game folders. The old app keeps its files.".into(),
                    ..Default::default()
                }];
                imp.extend(
                    crate::import::lines(std::path::Path::new(&self.s("clips_dir")))
                        .into_iter()
                        .enumerate()
                        .map(|(k, (label, sub, btn))| self.button(&label, &sub, &btn, &format!("import:{k}"))),
                );
                let mut more = self.button("", if imp.len() > 1 { "Somewhere else?" } else { "Nothing found automatically." }, "Choose folder…", "import");
                more.btn2 = if crate::lib_set::import_reminder_set() { "Will remind you".into() } else { "Remind me later".into() };
                more.act2 = "impremind".into();
                imp.push(more);
                // bringing old clips along matters to most people moving over, so it comes right after the basics
                let at = out.iter().position(|b| b.title == "Quality").map_or(out.len(), |i| i + 1);
                out.insert(at, bx("Old clips", imp));
                if crate::community::mode::offered() || crate::community::mode::on() {
                    let note = R { kind: "qnote", sub: "You can switch it on or off any time in Settings › Community.".into(), ..Default::default() };
                    out.insert(at + 1, bx("Community", vec![R { kind: "copair", ..self.sw("community", "", "") }, note]));
                }
                ("Welcome to Echo".into(), String::new(), out, String::new())
            }
            "hotkeys" => {
                let mut rows = vec![];
                // 10 Nov: Linux with KDE's shortcut portal (Echo's renderHotkeys)
                if crate::hdr_home::kde_on() {
                    rows.push(R {
                        kind: "info",
                        label: "Keys are set in KDE".into(),
                        sub: format!("{}. Echo shows the keys KDE uses.", crate::hdr_home::KDE_TIP),
                        ..Default::default()
                    });
                }
                // 29 Nov 2026: with two or more clip keys the shortest is "Short clip", the longest "Long clip"
                let hks = self.hotkeys();
                let lens: Vec<u64> = hks.iter().map(|h| h["seconds"].as_u64().unwrap_or(30)).collect();
                let (lo, hi) = (lens.iter().min().copied().unwrap_or(0), lens.iter().max().copied().unwrap_or(0));
                for (i, h) in hks.iter().enumerate() {
                    let name = if lo == hi { "Clip" } else if lens[i] == lo { "Short clip" } else if lens[i] == hi { "Long clip" } else { "Clip" };
                    let mut r = self.hk(&format!("hk:{i}"), name, "Saves what you just played", h["keys"].as_str().unwrap_or(""));
                    // 29 Nov 2026: a custom length (1m 30s) shows in the list too, and "Custom…" asks for one (hk_len.rs)
                    let secs = h["seconds"].as_u64().unwrap_or(30);
                    let mut lens = LENGTHS.to_vec();
                    if !lens.contains(&secs) {
                        lens.push(secs);
                        lens.sort();
                    }
                    r.opts = lens.iter().map(|s| opt(&s.to_string(), &crate::library::fmt_len(*s))).chain([opt("custom", "Custom…")]).collect();
                    r.value = secs.to_string();
                    r.key2 = format!("hk_secs:{i}");
                    r.act = format!("hkdel:{i}");
                    rows.push(r);
                }
                rows.push(self.hk("shot", "Screenshot", "Saves a full-resolution PNG to your clips folder › Screenshots", &self.s("screenshot_key")));
                rows.push(self.hk("mark", "Bookmark", "Puts a yellow marker at this moment in the next clip or recording you save", &self.s("bookmark_key")));
                rows.push(self.hk("long", "Record", "Starts / stops a recording like the Record button. It's saved as a clip when you stop.", &self.s("session_key")));
                let mut mic = vec![];
                mic.push(self.hk("mute", "Mute mic", "Turns your mic off / on in recordings. A popup shows if it's on or off.", &self.s("mic_mute_key")));
                let mut own = vec![];
                own.push(self.hk("show", "Show / hide Echo", "Shows Echo over your game or hides it in the tray", &self.s("show_key")));
                own.push(self.hk("privacy", "Privacy", "Pauses recording and empties the replay buffer. Use it before you type a password, for example. Press it again to resume recording.", &self.s("privacy_key")));
                let ptt_sub = format!(
                    "{}. Use a single key or mouse button (e.g. V, Caps Lock, Mouse 4)",
                    if self.b("push_to_talk") { "Hold it to record your mic" } else { "Turn on Push-to-talk under Audio to use it" }
                );
                mic.push(self.hk("ptt", "Push-to-talk key", &ptt_sub, &self.s("ptt_key")));
                // 8 Dec 2026: up to three (a game's voice chat + its radio); the next row shows once the one before is set
                for (id, prev) in [("ptt2", "ptt_key"), ("ptt3", "ptt_key2")] {
                    let me = echo_core::settings::ptt_slot(id).unwrap_or_default();
                    if !self.s(prev).is_empty() || !self.s(me).is_empty() {
                        mic.push(self.hk(id, "Another push-to-talk key", "Another key that records your mic while you hold it, such as a game's radio key", &self.s(me)));
                    }
                }
                let mut hkbox = bx("Hotkeys", rows);
                // 9 Dec 2026: it adds a save key (another length), so it says so - "Add hotkey" read as "pick any action"
                hkbox.btn = "+ Add clip key".into();
                hkbox.act = "hkadd".into();
                let pad = R {
                    kind: "button",
                    label: "Save with a controller".into(),
                    sub: if cfg!(windows) {
                        "A button combo on an Xbox-style (XInput) controller saves a clip. PlayStation pads work through Steam Input or DS4Windows."
                    } else {
                        "A button combo on a controller saves a clip."
                    }
                    .into(),
                    vtext: pad_name(self.n("pad_buttons") as u64),
                    // whole words ("Set…" read as cut off); "Turn off" only once a combo is set (the text already
                    // says Off when none is)
                    btn: if crate::lib_set::pad_busy() {
                        "Press the combo…".into()
                    } else if self.n("pad_buttons") as u64 == 0 {
                        "Set combo".into()
                    } else {
                        "Change combo".into()
                    },
                    act: "padset".into(),
                    btn2: if self.n("pad_buttons") as u64 == 0 { String::new() } else { "Turn off".into() },
                    act2: "padoff".into(),
                    ..Default::default()
                };
                let padlen = self.sel(
                    "pad_seconds",
                    "Controller clip length",
                    "",
                    days_opts(&[(0, "Same as the first hotkey"), (30, "30 seconds"), (60, "1 min"), (120, "2 min"), (180, "3 min"), (300, "5 min"), (600, "10 min")]),
                );
                // 21 Dec 2026: keys on clips (echo-core keytrail.rs); on Linux it needs the keys Echo reads itself
                let mut keys = self.sw("keys_on_clips", "Show keys on clips", "Shows the keys you pressed on your clips. Echo only notes W A S D, Space, Shift, Ctrl, Q, E, R, F, 1-5 and the mouse buttons while a game is in front and its chat is closed. They're kept with the clip on this PC.");
                (keys.dep, keys.why) = if keys_unheard() { (true, "Echo can't hear single keys on this desktop".into()) } else { (false, String::new()) };
                let look = self.sel("keys_look", "How the keys look", "", vec![opt("", "Keyboard and mouse"), opt("pressed", "Only what's pressed"), opt("lanes", "With a trail")]);
                let buf = self.hotkeys().iter().filter_map(|h| h["seconds"].as_u64()).max().unwrap_or(30);
                (
                    "Capture Hotkeys".into(),
                    "Each clip key saves a different length of what you just played. Click a key to change it.".into(),
                    vec![hkbox, bx("Microphone", mic), bx("Voice", self.voice_rows()), bx("Echo's window and privacy", own), bx("Controller", vec![pad, padlen]), bx("Keys on clips", vec![keys, look])],
                    format!("Echo keeps the last {} in the replay buffer (your longest hotkey).", crate::library::fmt_len(buf)),
                )
            }
            "quality" => {
                let smart = self.smart_on();
                let pct = self.smart_pct();
                let br = self.n("bitrate_mbps");
                let presets = self.presets_row();
                let res = self.s("resolution");
                let top = (80.0 * pct).floor();
                let fps = self.n("fps");
                let avg = (br * pct).round() as f32;
                // what looks clean for this size / fps, a warning when well below (bitratehint.rs, 8 Dec 2026)
                let have = if smart { avg as f64 } else { br };
                let rec_txt = crate::bitratehint::line(&res, crate::bitratehint::native_height(&self.s("monitor")), fps, top, have, smart);
                let bitrate = R {
                    kind: "slider",
                    key: "bitrate_avg".into(),
                    label: "Bitrate".into(),
                    sub: if smart { format!("Average. Busy moments can use up to {br} Mbps. {rec_txt}") } else { rec_txt },
                    num: avg,
                    min: 4.0,
                    max: top as f32,
                    step: 1.0,
                    vtext: format!("{avg} Mbps"),
                    ..Default::default()
                };
                let mut q = vec![
                    presets,
                    self.seg("resolution", "Resolution", vec![opt("native", "Native"), opt("1440", "1440p"), opt("1080", "1080p"), opt("720", "720p")]),
                    self.seg("fps", "Frame rate", vec![opt("30", "30"), opt("60", "60"), opt("120", "120"), opt("144", "144")]),
                    bitrate,
                ];
                // Resolution's own hint (Echo shows it in the label line)
                q[1].sub = "Echo never enlarges the picture".into();
                if crate::specs::slow_graphics() && (fps > 30.0 || self.s("codec") != "h264") {
                    q.insert(1, self.button(
                        "Built-in graphics",
                        "This PC records with the graphics built into its processor. 30 FPS and H.264 leave the most performance for your game.",
                        "Use 30 FPS + H.264",
                        "light_quality",
                    ));
                }
                if cfg!(windows) {
                    q.push(self.sw(
                        "smart_bitrate",
                        "Smart bitrate",
                        "Uses more than the bitrate in busy moments and much less in calm ones. Action looks sharper and clips stay about the same size.",
                    ));
                    if smart {
                        q.push(self.seg(
                            "smart_quality",
                            "Smart bitrate quality",
                            vec![
                                opth("72", "Balanced", "Busy moments get up to 1.7x the bitrate. The presets use this."),
                                opth("82", "High", "Same maximum as Balanced with a higher average. Clips are about 25% bigger and a little sharper."),
                                opth("90", "Very high", "Same maximum with the highest average. Clips are the biggest because Echo stays close to the maximum."),
                            ],
                        ));
                    }
                }
                let mut mons = vec![opt("", "Main monitor")];
                for (id, name) in &self.monitors {
                    mons.push(opt(id, name));
                }
                let curmon = self.s("monitor");
                if !curmon.is_empty() && !mons.iter().any(|m| m.0 == curmon) {
                    mons.push(opt(&curmon, &format!("{curmon} (not connected)")));
                }
                let mut cap = vec![self.sel("monitor", "Monitor", "HDR monitors are converted to normal colours automatically.", mons)];
                let gpus: Vec<_> = echo_core::encgpu::options(&echo_core::encgpu::cards()).into_iter().map(|(k, l)| opt(&k, &l)).collect();
                if gpus.len() > 2 { cap.push(self.sel("encoder_gpu", "Recording GPU", "Which graphics card encodes your clips. Auto is the fastest. Another card can help in games that need all of the first one.", gpus)); }
                cap.push(self.sw("capture_cursor", "Mouse pointer", "Shows the mouse pointer in clips, such as in menus and inventories. It isn't shown while the game hides it."));
                cap.push(self.seg(
                    "codec",
                    "Video format",
                    vec![
                        opth("h264", "H.264", "Plays in Discord, in browsers and on phones."),
                        opth("hevc", "HEVC", "About 30-40% smaller at the same quality. May not play in Discord."),
                        opth("av1", "AV1", "The smallest files at the same quality. Needs a Radeon RX 7000 / GeForce RTX 40 or newer."),
                    ],
                ));
                cap.push(self.buffer_row());
                cap.push(R { kind: "info", sub: "Editor exports and Discord-size copies are always H.264.".into(), ..Default::default() });
                // 29 Nov 2026: split like OBS - Clipping (hotkeys + replay buffer) and Recording (Record button)
                let rec_tab = self.s("quality_tab") == "rec";
                let mut tab = self.seg(
                    "quality_tab",
                    if rec_tab { "Recording" } else { "Clipping" },
                    vec![
                        opth("clip", "Clipping", "For your clip hotkeys and the replay buffer."),
                        opth("rec", "Recording", "For the Record button. Longer recordings can use a higher frame rate and bitrate."),
                    ],
                );
                tab.value = if rec_tab { "rec" } else { "clip" }.into();
                tab.sub = if rec_tab { "For the Record button. Longer recordings can use a higher frame rate and bitrate." } else { "For your clip hotkeys and the replay buffer." }.into();
                let boxes = if rec_tab {
                    cap.insert(0, R { kind: "info", sub: "Monitor, mouse pointer and video format are the same for Clipping and Recording.".into(), ..Default::default() });
                    vec![bx("Settings for", vec![tab]), bx("Recording", self.rec_rows()), bx("Capture", cap)]
                } else {
                    vec![bx("Settings for", vec![tab]), bx("Preset", q), bx("Capture", cap)]
                };
                ("Quality".into(), "Set how sharp and smooth your clips are and how much space they take.".into(), boxes, String::new())
            }
            "audio" => {
                let mic_off = !self.b("mic");
                let apps = self.b("app_tracks");
                let mix_apps = apps && self.s("mix_mode") == "apps";
                let dim = |mut r: R, off: bool, why: &str| {
                    r.dep = off;
                    r.why = if off { why.into() } else { String::new() };
                    r
                };
                let mic_why = "The microphone is off";
                // Echo's loadMics: "Windows default (<device>)", a saved mic that's unplugged = "<name> (not connected)"
                let sys = if cfg!(windows) { "Windows default" } else { "System default" };
                let sys = if self.mic_default.is_empty() { sys.to_string() } else { format!("{sys} ({})", self.mic_default) };
                let mut mics = vec![opt("", &sys)];
                let curmic = self.s("mic_device");
                for (n, l) in &self.mics {
                    mics.push(opt(n, l));
                }
                if !curmic.is_empty() && !self.mics.iter().any(|m| m.0 == curmic) {
                    mics.push(opt(&curmic, &format!("{} (not connected)", echo_core::recorder::mic_label(&curmic))));
                }
                let src = vec![
                    self.pct_slider("desktop_volume", "Desktop audio", &crate::sound_devs::desktop_sub(&self.outs.0, &self.s("desktop_device")), 2.0, Some("desktop_audio")),
                    self.pct_slider("mic_volume", "Microphone", "How loud your voice is in clips", 2.0, Some("mic")),
                ];
                // GitHub #6: the output devices desktop sound and voice chat are recorded from (sound_devs.rs, echo-core outdev.rs)
                let devs = vec![dim(self.sel("desktop_device", "Game and desktop sound from", "Echo records what plays on this device. If you use Wave Link, Sonar or VoiceMeeter, pick its game device.", crate::sound_devs::opts(&self.outs.0, &self.outs.1, &self.s("desktop_device"), false)), !self.b("desktop_audio"), "Desktop audio is off"),
                    dim(self.sel("voice_device", "Voice chat from", "By app finds Discord, TeamSpeak and similar apps by itself. If you use a mixer, pick its chat device to record everything on it as voice chat.", crate::sound_devs::opts(&self.outs.0, &self.outs.1, &self.s("voice_device"), true)), !apps, "Needs Per-app tracks")];
                let micbox = vec![
                    dim(self.sel("mic_device", "Microphone device", if cfg!(windows) { "Pick your headset mic if Windows' default is another device, such as a controller" } else { "Pick your headset mic if the default is another device, such as a controller" }, mics), mic_off, mic_why),
                    dim(self.sw("mic_denoise", "Remove mic background noise", "Filters keyboard clicks, fan noise and hum out of your mic. The AI noise filter uses little CPU."), mic_off, mic_why),
                    dim(self.sw("mic_mono", "Mono microphone", "Turn on if your voice is only in one ear in clips"), mic_off, mic_why),
                    dim(self.sw("push_to_talk", "Push-to-talk", "Records your mic only while you hold the push-to-talk key. Set the key under Hotkeys."), mic_off, mic_why),
                ];
                let app_lbl = |orig: &str, own: &str| -> String {
                    if apps && !mix_apps {
                        own.into()
                    } else {
                        orig.into()
                    }
                };
                let mixrow = |key: &str, sw: &str, label: &str, orig: &str, own: &str| {
                    let mut r = self.pct_slider(key, label, &app_lbl(orig, own), 2.0, Some(sw));
                    r.dep = !apps;
                    r.why = if !apps { "Turn on Per-app tracks to change this volume".into() } else { String::new() };
                    // the switch alone is dimmed when the mix has everything on the PC
                    r.step = 0.05;
                    if apps && !mix_apps {
                        r.kind = "slider-dimsw";
                        if self.n(key) <= 0.0 { r.sub = "You still hear this in clips because the mix has everything on the PC. Pick \"Only the apps below\" to leave it out.".into(); }
                    }
                    r
                };
                let mut mix = vec![
                    self.sw(
                        "app_tracks",
                        "Per-app tracks",
                        "Also records the game, voice chat (Discord, TeamSpeak…), your browser (YouTube, Twitch…) and music apps (Spotify…) on separate tracks. You can mute or lower each one in the editor.",
                    ),
                    dim(
                        self.sel(
                            "mix_mode",
                            "Mix contains",
                            "\"Only the apps below\" leaves out everything else on the PC (notifications, other apps…). Needs Per-app tracks.",
                            vec![opt("all", "Everything on the PC + mic"), opt("apps", "Only the apps below + mic")],
                        ),
                        !apps,
                        "Turn on Per-app tracks to choose which apps are in the mix",
                    ),
                    mixrow("vol_game", "mix_game", "Game", "Volume in the mix with \"Only the apps below\"", "Volume of its own track (the mix has everything on the PC)"),
                    mixrow("vol_discord", "mix_discord", "Voice chat", "Volume in the mix (Discord, TeamSpeak, Mumble, Teams…)", "Volume of its own track (Discord, TeamSpeak, Mumble, Teams…)"),
                    mixrow("vol_browser", "mix_browser", "Browsers", "Volume in the mix (Chrome, Brave, Edge, Firefox, Opera)", "Volume of its own track (Chrome, Brave, Edge, Firefox, Opera)"),
                    mixrow("vol_music", "mix_music", "Music apps", "Volume in the mix (Spotify, Apple Music, TIDAL, Deezer, VLC…)", "Volume of its own track (Spotify, Apple Music, TIDAL, Deezer, VLC…)"),
                ];
                for (name, on, act) in crate::add_app::added(&self.v) { mix.push(self.button(&name, on, "Remove", &act)); }
                mix.push(dim(self.button("Add an app", "Put an app Echo doesn't know on the Music, Voice chat or Browsers track", "Add", "appadd"), !apps, "Needs Per-app tracks"));
                (
                    "Audio".into(),
                    "What gets recorded into your clips. Volume changes apply instantly.".into(),
                    vec![bx("Sources", src), bx("Sound devices", devs), bx("Microphone", micbox), bx("Mix (what players hear)", mix)],
                    "Clips also keep your mic and each app on separate tracks. Press U in the editor to split them. Any microphone works.".into(),
                )
            }
            "games" => {
                let mut when = vec![
                    {
                        // one choice instead of two switches that hung together
                        let value = match (self.b("only_while_game"), self.b("record_discord_calls")) {
                            (false, _) => "all",
                            (true, true) => "calls",
                            (true, false) => "games",
                        };
                        let opts = self.rec_when_opts();
                        let sub = opts.iter().find(|o| o.0 == value).map(|o| o.2.clone()).unwrap_or_default();
                        R { kind: "seg", key: "rec_when".into(), label: "What Echo records".into(), sub, value: value.into(), opts, col: true, ..Default::default() }
                    },
                    self.sel(
                        "idle_pause_min",
                        "Pause when idle",
                        "Pauses recording while you're away from the PC. It never pauses during a game or voice call. Recording starts again when you press a key or move the mouse.",
                        days_opts(&[(0, "Never"), (5, "After 5 min"), (10, "After 10 min"), (20, "After 20 min"), (30, "After 30 min")]),
                    ),
                    self.sw(
                        "clear_after_clip",
                        "Start fresh after each clip",
                        "Empties the replay buffer after each clip. The next clip never repeats the same moments.",
                    ),
                    self.sw(
                        "fullscreen_games",
                        "Full-screen apps count as games",
                        "When off, Echo only counts games it knows and games you add below.",
                    ),
                ];
                // right under what it belongs to; on the Quality page it looked like a second answer to the same question
                if cfg!(windows) {
                    let only = match (self.b("only_while_game"), self.b("record_discord_calls")) {
                        (false, _) => "Records only the game window while a game is open. Overlays on top stay out of the clip. Switching takes a few seconds and empties the replay buffer.",
                        (true, false) => "Records only the game's own window. Overlays and your desktop stay out of the clip. While the game is minimised, clips show its last picture.",
                        (true, true) => "Records only the game's own window. Overlays stay out of the clip. While the game is minimised, clips show its last picture.",
                    };
                    when.insert(1, self.seg(
                        "capture",
                        "While a game is open",
                        vec![
                            opth("screen", "Whole monitor", "Records everything on the monitor, including Discord and other windows on top. If you switch away from the game, your desktop is in the clip too."),
                            opth("game", "Only the game window", &crate::specs::window_hint(only)),
                        ],
                    ));
                }
                let rules = self.v.get("games").and_then(|x| x.as_array()).cloned().unwrap_or_default();
                let rule = |n: &str| {
                    rules
                        .iter()
                        .find(|r| r["name"].as_str().is_some_and(|x| x.eq_ignore_ascii_case(n)))
                        .map(|r| (r["record"].as_bool().unwrap_or(true), r["folder"].as_bool().unwrap_or(true)))
                        .unwrap_or((true, true))
                };
                let mut names: Vec<String> = self.games.clone();
                let mine = self.v.get("my_games").and_then(|x| x.as_array()).cloned().unwrap_or_default();
                for r in rules.iter().chain(mine.iter()) {
                    if let Some(n) = r["name"].as_str() {
                        if !names.iter().any(|x| x.eq_ignore_ascii_case(n)) {
                            names.push(n.into());
                        }
                    }
                }
                let not: Vec<String> = self.v.get("not_games").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_lowercase())).collect()).unwrap_or_default();
                names.retain(|n| !not.contains(&n.to_lowercase()));
                let mut list: Vec<R> = names
                    .iter()
                    .map(|n| {
                        let (rec, fol) = rule(n);
                        let mut r = R { kind: "game", key: n.clone(), label: n.clone(), value: n.chars().next().unwrap_or('?').to_uppercase().to_string(), on: rec, on2: fol, act: format!("gameremove:{n}"), ..Default::default() };
                        // Echo's game icon (g.icon) and, for GTA V clips, [Move to FiveM]
                        r.icon = game_icon_file(n);
                        if n == "GTA V" && !crate::lib_set::gta_clips().is_empty() {
                            r.btn = "Move to FiveM".into();
                            r.act2 = "fivem".into();
                        }
                        r
                    })
                    .collect();
                if list.is_empty() {
                    list.push(R { kind: "info", sub: "No games yet. Play something while Echo is running.".into(), ..Default::default() });
                }
                // 8 Dec 2026: a game Echo doesn't notice by itself (in a window, not on its list) - add_game.rs
                list.push(self.button("Add a game", "For a game Echo doesn't notice by itself, e.g. one you play in a window", "Add", "gameadd"));
                (
                    "Games".into(),
                    "Choose which games Echo records and which get their own folder. A game shows up here after you've played it with Echo running.".into(),
                    vec![bx("When to record", when), bx("Your games", list)],
                    String::new(),
                )
            }
            "auto" => {
                let dim = |mut r: R, off: bool, why: &str| {
                    r.dep = off;
                    r.why = if off { why.into() } else { String::new() };
                    r
                };
                let on = self.b("auto_clips");
                let why = "Auto-clips are off";
                let mut main = vec![self.sw("auto_clips", "Auto-clips", "Echo saves a clip by itself when something happens in a game. Each game below says how Echo finds out.")];
                main.push(dim(
                    self.seg(
                        "auto_do",
                        "When something happens",
                        vec![
                            opth("clip", "Save a clip", "Saved like any other clip. Your own clip keys can still save the whole replay buffer."),
                            opth("mark", "Only mark it", "Shows as a small icon on the next clip or recording you save. Nothing is saved by itself."),
                        ],
                    ),
                    !on,
                    why,
                ));
                let clip = on && self.s("auto_do") != "mark";
                let why2 = if on { "Nothing is saved by itself" } else { why };
                main.push(dim(self.sel("auto_before", "Before the moment", "How much of the game before the moment is in the clip", days_opts(&[(5, "5 s"), (10, "10 s"), (15, "15 s"), (30, "30 seconds"), (60, "1 min")])), !clip, why2));
                main.push(dim(self.sel("auto_after", "After the moment", "How long the clip goes on after the moment", days_opts(&[(2, "2 s"), (5, "5 s"), (10, "10 s"), (20, "20 s")])), !clip, why2));
                let mut limits = vec![];
                limits.push(dim(self.sel("auto_gap", "Moments close together", "Moments this close together become one clip. It ends this long after the last one. Kills in one round are always one clip.", days_opts(&[(0, "Own clips"), (10, "Within 10 s"), (20, "Within 20 s"), (40, "Within 40 s")])), !clip, why2));
                limits.push(dim(self.sel("auto_pause", "Pause between clips", "After an auto-clip, wait this long before the next one", days_opts(&[(0, "None"), (30, "30 seconds"), (60, "1 min"), (180, "3 min"), (600, "10 min")])), !clip, why2));
                limits.push(dim(self.sel("auto_max", "Most clips per game", "Echo stops saving auto-clips in a game after this many. The count starts over after half an hour without one.", days_opts(&[(5, "5"), (10, "10"), (20, "20"), (50, "50"), (100, "100"), (0, "No limit")])), !clip, why2));
                limits.push(dim(self.sw("auto_skip_own", "Skip moments you already clipped", "No second clip when you already saved the moment with your own key"), !clip, why2));
                limits.push(dim(self.sw("auto_tag", "Tag with what happened", "Tags clips with \"Ace\", \"Goal\" or \"Achievement\", for example. You can find them by tag in the library."), !clip, why2));
                let mut tell = vec![];
                let mut snd = self.sel("auto_sound", "Sound", "Played when a moment is saved or marked", vec![opt("auto", "Its own sound"), opt("saved", "Same as my clips"), opt("off", "No sound")]);
                if self.s("auto_sound") != "off" {
                    snd.btn = "Preview".into();
                    snd.act = "sound:auto".into();
                }
                tell.push(dim(snd, !on, why));
                tell.push(dim(self.pct_slider("auto_volume", "Volume", "Separate from the volume of Echo's other sounds", 1.0, None), !on || self.s("auto_sound") == "off", if on { "The sound is off" } else { why }));
                let own = self.v.get("sound_files").and_then(|f| f.get("auto")).and_then(|f| f.as_str()).unwrap_or("").to_string();
                tell.push(dim(R {
                    kind: "soundfiles",
                    label: "Your own sound".into(),
                    sub: "Plays your own .wav file instead. The volume slider doesn't change it.".into(),
                    opts: vec![opth("auto", "Auto-clip", own.rsplit(['\\', '/']).next().unwrap_or(""))],
                    ..Default::default()
                }, !on || self.s("auto_sound") != "auto", if on { "Pick \"Its own sound\" first" } else { why }));
                tell.push(dim(self.sel("auto_popup", "Notice in the corner", "The small popup over the game", vec![opt("on", "Every time"), opt("limit", "Only when it stops saving"), opt("off", "Never")]), !on || !self.b("show_overlay"), if on { "In-game popup is off (Settings > App)" } else { why }));
                let mut games = vec![];
                let mut boxes = vec![];
                for s in crate::autoclip::SOURCES.iter().filter(|s| crate::autoclip::shown(s)) {
                    let here = on && self.b(s.key);
                    let st = if here { crate::autoclip::status(s.src) } else { String::new() };
                    let sub = if st.is_empty() { crate::i18n::tr(s.sub) } else { format!("{} · {}", crate::i18n::tr(&st), crate::i18n::tr(s.sub)) };
                    games.push(dim(R { icon: game_icon_file(s.name), ..self.sw(s.key, s.name, &sub) }, !on, why));
                    if here {
                        let mut rows: Vec<R> = if s.events.len() > 1 { s.events.iter().map(|e| self.sw(e.0, e.1, "")).collect() } else { vec![] };
                        rows.push(self.sel(&format!("{}_do", s.key), "In this game", "", vec![opt("", "As set above"), opt("clip", "Save a clip"), opt("mark", "Only mark it")]));
                        boxes.push(bx(s.name, rows));
                    }
                }
                boxes.insert(0, bx("What to save", main));
                boxes.insert(1, bx("How many", limits));
                boxes.insert(2, bx("Sound and notice", tell));
                boxes.insert(3, bx("Games", games));
                (
                    "Auto-clips".into(),
                    "Echo saves kills, goals and achievements by itself. It's off until you turn it on.".into(),
                    boxes,
                    "A clip is never longer than your replay buffer (your longest hotkey).".into(),
                )
            }
            "storage" => {
                let mut acc = 0.0;
                let starts: Vec<String> = self
                    .usage
                    .iter()
                    .map(|(_, b)| {
                        let s = format!("{acc:.4}");
                        acc += if self.total > 0 { *b as f64 / self.total as f64 } else { 0.0 };
                        s
                    })
                    .collect();
                let usage = R {
                    kind: "usage",
                    keys: starts,
                    opts: self
                        .usage
                        .iter()
                        .map(|(n, b)| (format!("{:.4}", if self.total > 0 { *b as f64 / self.total as f64 } else { 0.0 }), n.clone(), crate::library::fmt_size(*b)))
                        .collect(),
                    ..Default::default()
                };
                let mut path = R { kind: "path", key: "clips_dir".into(), label: "Clips folder".into(), value: self.s("clips_dir"), btn: "Open".into(), act: "openclips".into(), ..Default::default() };
                path.sub = "Type a folder and press Enter, or click Choose… to pick one. New clips are saved there. Echo then asks to restart, so it can show the clips in that folder.".into();
                path.btn2 = "Choose…".into();
                path.act2 = "pickclips".into();
                let mut shrink = self.sel(
                    "shrink_days",
                    "Shrink old clips",
                    "Makes clips older than this smaller while the PC is idle and no game is running. Calm clips shrink the most. Clips that wouldn't get at least 15% smaller are left alone. Each clip is done once, and favourites are never changed.",
                    days_opts(&[(7, "After 7 days"), (14, "After 14 days"), (30, "After 30 days"), (60, "After 60 days"), (90, "After 90 days")]),
                );
                shrink.key2 = "shrink_old".into();
                shrink.on2 = self.b("shrink_old");
                let mut cleanup = self.sel(
                    "cleanup_days",
                    "Auto-delete old clips",
                    if cfg!(windows) { "Clips older than this go to the Recycle Bin. Echo checks when it starts and every few hours. Favourites are always kept." } else { "Clips older than this go to the Trash. Echo checks when it starts and every few hours. Favourites are always kept." },
                    days_opts(&[(0, "Never"), (7, "After 7 days"), (14, "After 14 days"), (30, "After 30 days"), (60, "After 60 days"), (90, "After 90 days"), (180, "After 6 months")]),
                );
                cleanup.btn = "Clean up now".into();
                cleanup.act = "cleannow".into();
                let limits = R {
                    kind: "numbers",
                    label: "Discord limits (MB)".into(),
                    sub: "Free / Nitro Basic / Nitro / Custom. Change them if Discord changes its limits.".into(),
                    opts: ["discord_free_mb", "discord_basic_mb", "discord_nitro_mb", "discord_custom_mb"].iter().map(|k| opt(k, &self.s(k))).collect(),
                    ..Default::default()
                };
                let mut st = vec![
                    path,
                    self.sel(
                        "max_storage_gb",
                        "Storage limit",
                        if cfg!(windows) { "When full, the oldest clips go to the Recycle Bin. Favourites are kept." } else { "When full, the oldest clips go to the Trash. Favourites are kept." },
                        vec![opt("0", "Unlimited"), opt("25", "25 GB"), opt("50", "50 GB"), opt("100", "100 GB"), opt("250", "250 GB"), opt("500", "500 GB"), opt("1000", "1000 GB")],
                    ),
                    cleanup,
                    shrink,
                ];
                // Echo's #av1row, only when the graphics card makes AV1 (av1_ready, probed 15 s after start)
                if crate::lib_set::av1_ok() {
                    st.push(self.sw(
                        "shrink_av1",
                        "Shrink with AV1",
                        "Your graphics card can make AV1 files that look the same at about half the size. Copies, share links and Echo Cloud uploads are still H.264. Your own clouds get the AV1 file.",
                    ));
                }
                let names = vec![
                    self.sw("name_by_game", "Name clips after the game", "Names clips \"Valorant 2026-10-31 …\" instead of \"Clip 2026-10-31 …\". Echo uses the game in front when you press the hotkey."),
                    self.sw("game_folders", "Game folders", "Saves each game's clips in a folder of its own. Clips made outside a game stay in the main folder."),
                    self.button(
                        "Sort older clips into game folders",
                        "Moves clips with a game in their name (\"FiveM 2026-…\", \"fivem_chase.mp4\", \"GTA V - Moments\") from the main folder and \"Exported Clips\" into that game's folder. Imported clips are sorted automatically.",
                        "Sort clips",
                        "sortclips",
                    ),
                ];
                let mut copying = vec![
                    self.sel(
                        "copy_default",
                        "Copy button copies",
                        "Clips over this size are copied as a smaller version, and the original stays as it is. To pick a size each time, use the small arrow next to Copy or Ctrl+click.",
                        vec![opt("full", "Full size"), opt("free", "Discord Free"), opt("basic", "Nitro Basic"), opt("nitro", "Nitro"), opt("custom", "Custom")],
                    ),
                    limits,
                    {
                        // a saved "kimbo" (the old "By Kimbo" style, gone since 30 Nov 2026) is drawn as echoclip.link
                        let mut w = self.sel(
                        "watermark_style",
                        "Watermark",
                        "An animated Echo logo in the bottom-right corner of editor exports, Discord-size copies, montages, GIFs and share link pages. Recorded clips and full-size copies don't get it.",
                        vec![opt("link", "Echo · echoclip.link"), opt("echo", "Echo"), opt("off", "Off")],
                    );
                        if w.value == "kimbo" {
                            w.value = "link".into();
                        }
                        w
                    },
                ];
                if self.s("watermark_style") != "off" {
                    let sizes = echo_core::recorder::wmark::SIZES.map(|n| opt(&n.to_string(), &format!("{n}%")));
                    copying.push(self.sel("watermark_size", "Watermark size", "On small copies it never gets too small to read.", sizes.to_vec()));
                }
                let used = R { kind: "button", label: "Currently used".into(), vtext: crate::library::fmt_size(self.total), ..Default::default() };
                // other apps' clip folders, read again each time (counts must follow clips deleted there)
                let mut imp: Vec<R> = crate::import::lines(std::path::Path::new(&self.s("clips_dir")))
                    .into_iter()
                    .enumerate()
                    .map(|(k, (label, sub, btn))| self.button(&label, &sub, &btn, &format!("import:{k}")))
                    .collect();
                imp.push(self.button(
                    "Import old clips",
                    "Copies clips from Medal, SteelSeries Moments, Outplayed or any folder. They keep their game folders and dates. Your old app's files stay as they are. If you import again, only new clips are added.",
                    "Choose folder…",
                    "import",
                ));
                (
                    "Clips & Storage".into(),
                    "Where clips are saved and how much space they may use.".into(),
                    vec![
                        bx("What's using space", vec![usage, used]),
                        bx("Storage", st),
                        bx("Names and folders", names),
                        bx("Copying clips", copying),
                        bx("Bring in clips from other apps", imp),
                    ],
                    String::new(),
                )
            }
            "cloud" => {
                // real (cloud.rs + Echo's cloud code). Space per account comes from cloud::load_info.
                let accs: Vec<Value> = self.v.get("cloud_accounts").and_then(|x| x.as_array()).cloned().unwrap_or_default();
                let ec = accs.iter().find(|a| a["provider"] == "echocloud");
                let size = |b: u64| crate::library::fmt_size(b);
                let plan_cards = (!crate::cloud::plans::state().is_empty()).then(|| R { kind: "ecplans", ..Default::default() });
                let ec_rows: Vec<R> = match ec {
                    // Discord's blue button first (it needs no typing), email next to it - both skip passwords
                    None => {
                        let sign_in = self.button("Sign in to Echo Cloud", "5 GB free. No password needed.", "Continue with Discord", "ecdiscord");
                        // the plans can be looked at first, signing in comes with picking one
                        let see = if plan_cards.is_some() { "Hide plans" } else { "See plans" };
                        let more = self.button("Echo Premium", "More room: 250 GB, 500 GB or 1 TB.", see, "ecplans");
                        [R { btn2: "Sign in with email".into(), act2: "ecsignin".into(), ..sign_in }, more].into_iter().chain(plan_cards).collect()
                    }
                    // Echo's drawEc: "Signed in · email", "X of Y used" + .ecbar, Upgrade / Manage plan (paid),
                    // Manage space, Sign out, Delete account… - one row; plan cards (#ecplans) right under it
                    Some(a) => {
                        let email = a["label"].as_str().map(|s| s.to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| self.s("ec_email"));
                        let info = crate::cloud::space_of(a["id"].as_u64().unwrap_or(0) as u32);
                        let (sub, num, err) = match &info {
                            Some((_, _, e)) if !e.is_empty() => (e.clone(), -1.0, true),
                            Some((u, t, _)) if *t > 0 => {
                                let p = *u as f32 / *t as f32;
                                (format!("{} of {} used{}", size(*u), size(*t), if p > 0.9 { " - almost full" } else { "" }), p, false)
                            }
                            Some(_) => ("Clips you upload go here".into(), -1.0, false),
                            None => ("Checking space…".into(), -1.0, false),
                        };
                        // a plan given by hand has nothing to manage: Upgrade opens the cards to buy one
                        let paid = matches!(info, Some((_, t, _)) if crate::ec_plan::to_manage(t));
                        let mut rows = vec![R {
                            kind: "ecacct",
                            label: format!("Signed in · {email}"),
                            sub,
                            num,
                            vtext: if err { "err".into() } else { String::new() },
                            opts: {
                                let mut o = vec![
                                    if paid { opt("ecmanage", "Manage plan") } else { opt("ecplans", "Upgrade") },
                                    opt("ecspace", "Manage space"),
                                    opt("ecsignout", "Sign out"),
                                    opth("ecdelete", "Delete account…", "sm"),
                                ];
                                // 10 Nov: paid users see the plans too ("Plans" next to Manage plan)
                                if paid {
                                    o.insert(1, opt("ecplans", "Plans"));
                                }
                                o
                            },
                            ..Default::default()
                        }];
                        rows.extend(plan_cards);
                        // a plan that ends or is over: the clips that are only in the cloud, with one button to keep them
                        if let Some((t, sub)) = crate::cloud::plan_end_note() {
                            rows.push(self.button(&t, &sub, "Download all", "ecdlall"));
                        }
                        if crate::cloud_live::has_invites() {
                            let row = self.button("Invite a friend", "Once your friend really uses Echo, you both get 1 GB more in Echo Cloud, up to 10 GB each", "Get your link", "ecinvite");
                            rows.push(R { key: "invites".into(), ..row });
                        }
                        if crate::cloud_live::can_be_invited() {
                            rows.push(self.button("Did a friend invite you?", "Adds their invite to your account, so you both get the extra space", "Add the invite", "ecinvite"));
                        }
                        rows
                    }
                };
                let names = |p: &str| match p {
                    "filen" => "Filen",
                    "gdrive" => "Google Drive",
                    "mega" => "MEGA",
                    "pcloud" => "pCloud",
                    "webdav" => "WebDAV server",
                    "sftp" => "SFTP server",
                    "s3" => "S3 storage",
                    "folder" => "Folder / NAS",
                    _ => "Cloud",
                };
                let own_accs: Vec<&Value> = accs.iter().filter(|a| a["provider"] != "echocloud").collect();
                // Echo (compared side by side, night 9 Nov): a "Connected to …" line with the total + Sign out of all,
                // then one line per account: service name, its label below, "X of Y" on the right, Remove
                let mut own: Vec<R> = vec![];
                if !own_accs.is_empty() {
                    let mut svc: Vec<&str> = own_accs.iter().map(|a| names(a["provider"].as_str().unwrap_or(""))).collect();
                    svc.dedup();
                    let (mut u, mut t) = (0u64, 0u64);
                    // some servers don't say how full they are: then there's nothing to wait for
                    let checked = own_accs.iter().all(|a| crate::cloud::space_of(a["id"].as_u64().unwrap_or(0) as u32).is_some());
                    for a in &own_accs {
                        if let Some((au, at, _)) = crate::cloud::space_of(a["id"].as_u64().unwrap_or(0) as u32) {
                            u += au;
                            t += at;
                        }
                    }
                    own.push(self.button(
                        &format!("Connected to {}", svc.join(", ")),
                        &if t > 0 { format!("{} of {} used in total", size(u), size(t)) } else if checked { String::new() } else { "Checking space…".into() },
                        "Sign out of all",
                        "cloudoff",
                    ));
                }
                own.extend(own_accs.iter().map(|a| {
                    let label = a["label"].as_str().unwrap_or("");
                    let mut r = self.button(names(a["provider"].as_str().unwrap_or("")), label, "Remove", &format!("cloudrm:{}", a["id"].as_u64().unwrap_or(0)));
                    r.vtext = match crate::cloud::space_of(a["id"].as_u64().unwrap_or(0) as u32) {
                        Some((_, _, e)) if !e.is_empty() => format!("Couldn't check: {e}"),
                        Some((u, t, _)) if t > 0 => format!("{} of {}", size(u), size(t)),
                        Some((u, _, _)) if u > 0 => format!("{} used", size(u)),
                        _ => String::new(),
                    };
                    r
                }));
                if own.is_empty() {
                    own.push(self.button(
                        "Not connected",
                        "Add one or more clouds. New clips go to the one with the most free space. Filen has 10 GB free, MEGA 20 GB and Google Drive 15 GB (or your Google One space). You can also use your own server or NAS.",
                        "",
                        "",
                    ));
                }
                own.push(R {
                    kind: "buttons",
                    label: "Add a cloud".into(),
                    sub: "You can add several accounts, even two from the same service".into(),
                    opts: vec![opt("cloud:filen", "Filen"), opt("cloud:gdrive", "Google Drive"), opt("cloud:mega", "MEGA"), opt("cloud:pcloud", "pCloud"), opt("cloud:own", "Own server…")],
                    ..Default::default()
                });
                // Echo's #megarow - the login fields of the cloud being added (cloud.rs open_form)
                if let Some((t, h)) = crate::cloud::login_info() {
                    own.push(R { kind: "login", label: t, sub: h, ..Default::default() });
                }
                // Echo's drawCloudLock (the health line points here) - above the cloud list
                if echo_core::recorder::CLOUD_LOCKED.load(std::sync::atomic::Ordering::Relaxed) {
                    let mut lock = self.button(
                        "Echo can't unlock your cloud logins",
                        "The password that protects them on this PC is gone. This can happen when the Flatpak version of Echo signs in to a cloud too. Uploads, downloads and the cloud list don't work until you connect again. Your clips stay in the clouds and on this PC.",
                        "Sign out and start over",
                        "cloudlock",
                    );
                    lock.key = "red".into();
                    own.insert(0, lock);
                }
                let mut sync = vec![self.sel(
                    "cloud_upload",
                    "Upload automatically",
                    "You can upload other clips with the cloud button on a clip or in the player",
                    vec![opt("off", "Nothing"), opt("favs", "Favourites"), opt("game", "Every new clip when the game closes"), opt("all", "Every new clip right away")],
                )];
                // Echo's #ctrow (fillCloudTargets): only with 2+ clouds; the options are the connected clouds
                if accs.len() > 1 {
                    let mut o = vec![opt("", if own_accs.len() > 1 { "Your own clouds (the one with the most free space)" } else { "Your own cloud (Echo Cloud only for share links)" })];
                    for a in &accs {
                        if a["provider"] == "echocloud" {
                            o.push(opt("echocloud", "Echo Cloud first (then the others when it's full)"));
                        } else {
                            let label = a["label"].as_str().unwrap_or("");
                            o.push(opt(&a["id"].as_u64().unwrap_or(0).to_string(), &format!("{}{}", names(a["provider"].as_str().unwrap_or("")), if label.is_empty() { String::new() } else { format!(" · {label}") })));
                        }
                    }
                    sync.push(self.sel("cloud_target", "Upload new clips to", "Which cloud new clips are saved in. If you pick Echo Cloud and it's full, they go to your other clouds.", o));
                }
                let mut free = self.sw("cloud_free_after", "Free up space after uploading", "Removes clips from this PC after they've been uploaded automatically. They stay in your library and play from the cloud. Echo Cloud keeps a smaller copy.");
                free.dep = matches!(self.s("cloud_upload").as_str(), "" | "off");
                free.why = if free.dep { "Nothing is uploaded automatically".into() } else { String::new() };
                sync.push(free);
                let mut p1440 = self.sw("cloud_1440", "1440p in Echo Cloud", "Clips recorded in 1440p or more stay 1440p in Echo Cloud and in their share links instead of 1080p. They take more of your space. Only new uploads change.");
                p1440.dep = echo_core::recorder::ec_premium() != Some(true);
                p1440.why = if p1440.dep { "Part of Echo Premium".into() } else { String::new() };
                let mut links = vec![
                    // the "Original quality in Echo Cloud" switch was removed (10 Nov 2026): Echo Cloud always
                    // gets the smaller copy
                    self.sel(
                        "link_days",
                        "Share links expire",
                        "How long a new share link works. Anyone with the link can open the clip.",
                        days_opts(&[(0, "Never"), (1, "After 1 day"), (7, "After 7 days"), (14, "After 14 days"), (30, "After 30 days")]),
                    ),
                    self.sw(
                        "share_watermark",
                        "Watermark on share links",
                        "Shows the Echo logo over the video on the share page and on the preview picture in Discord. Pick its style under Clips & Storage.",
                    ),
                    self.sw("auto_copy_link", "Copy the link after uploading", "Copies the share link when you upload a clip yourself"),
                    self.sel(
                        "up_limit",
                        "Upload speed",
                        "Uploads and share links never use more than this. A lower limit helps if games or calls lag while a clip uploads.",
                        days_opts(&[(0, "Unlimited"), (100, "100 Mbit/s"), (50, "50 Mbit/s"), (25, "25 Mbit/s"), (10, "10 Mbit/s"), (5, "5 Mbit/s")]),
                    ),
                ];
                if accs.iter().any(|a| a["provider"] == "echocloud") { links.insert(1, p1440); }
                // kept with the profile on the server, like the rows in Settings > Community (community/privacy.rs)
                if let Some(value) = crate::community::privacy::card(&crate::community::privacy::got()) {
                    let (c, (vtext, act2, key2, icon)) = (crate::community::privacy::card_parts().unwrap_or_default(), crate::library::newest_card(self.n("fps") as u32));
                    let (sub, num, max) = (crate::community::privacy::said(&value).into(), crate::community::pics::at(&c.strip, 680, 0.0) as f32, crate::community::pics::at(&c.face, 80, 0.0) as f32); // the pictures' places, -1 = none
                    links.insert(1, R { kind: "cardparts", key: "co_card".into(), label: "How your links look in Discord".into(), sub, value, opts: c.parts, act: c.name, tint: c.tint, on: c.under, num, max, vtext, act2, key2, icon, ..Default::default() });
                }
                let others = vec![
                    self.sw("cloud_download", "Get clips from my other PCs", "Downloads new clips that Echo uploads from your other PCs (Windows / Linux). When off, they stay in the cloud and play from there."),
                    self.button("Sync now", "Syncs every 5 minutes and right after you save a clip", "Sync now", "syncnow"),
                ];
                (
                    "Cloud".into(),
                    "Save clips in the cloud and watch them from anywhere. Echo can also free up space on this PC and get clips from your other PCs (Windows / Linux).".into(),
                    vec![bx("Echo Cloud", ec_rows), bx("Uploading", sync), bx("Share links", links), bx("Your other PCs", others), bx("Use your own storage instead", own)],
                    "\"Free up space on this PC\" in a clip's cloud menu keeps the clip only in the cloud. It stays in your library with a cloud badge and plays from the cloud. Echo downloads it again when you edit it.".into(),
                )
            }
            "profile" => {
                // Echo moves its whole Echo Cloud box here (h3 "Sign in"): email-code sign-in,
                // usage bar, Upgrade / Manage plan, Manage space, Sign out, Delete account…, plan cards. Same rows as
                // Settings > Cloud (taken from there, so both stay one box). The section keeps the name the developer picked,
                // "Echo Profile".
                let mut rows: Vec<R> = self.section("cloud").2.into_iter().next().map(|b| b.rows).unwrap_or_default();
                // Delete account sits at the bottom of this page, next to Delete profile (lib_profile.slint)
                for r in rows.iter_mut().filter(|r| r.kind == "ecacct") {
                    r.opts.retain(|o| o.0 != "ecdelete");
                }
                (
                    "Echo Profile".into(),
                    "Your free Echo account. It's the same one as in Settings > Cloud.".into(),
                    vec![bx("Sign in", rows)], // the profile itself: lib_profile.slint (ProfilePanel) under it
                    String::new(),
                )
            }
            "community" => {
                let sub = if crate::community::mode::stopped() { "Community is off for everybody right now." } else { "Shows clips from other players in the sidebar while Home is open. If you turn it off, your profile, posted clips, likes and follows stay." };
                let mut boxes = vec![bx("", vec![self.sw("community", "Show Community on Home", sub)])];
                if crate::community::mode::on() {
                    use crate::community::privacy as pv;
                    let (mine, blocked) = crate::copy::privacy::rows();
                    use crate::community::mode as md;
                    boxes.push(bx("What you see", md::WANTS.iter().map(|(k, l, s)| R { on: md::wants(k), ..self.sw(k, l, s) }).collect()));
                    for (t, rows) in [("Privacy", mine), ("Blocked people", blocked)].into_iter().filter(|b| !b.1.is_empty()) {
                        let who = || pv::WHO.iter().map(|(v, l)| opt(v, l)).collect();
                        boxes.push(bx(t, rows.into_iter().map(|r| R { kind: r.kind, opts: if r.kind == "seg" { who() } else { vec![] }, col: r.kind == "seg", key: r.key, label: r.label, sub: r.sub, on: r.on, value: r.value, btn: r.btn, act: r.act, ..Default::default() }).collect()));
                    }
                }
                ("Community".into(), String::new(), boxes, String::new())
            }
            "appearance" => {
                // 29 Nov 2026: the app's language (src/i18n.rs); names in their own language, never translated.
                // 30 Nov 2026: Change opens the same list as the setup (search, the PC's own language marked) - a
                // dropdown of 19 languages was too long.
                let cur = crate::i18n::current();
                let cur_name = crate::i18n::LANGS.iter().find(|(c, _)| *c == cur).map(|(_, n)| *n).unwrap_or("English");
                let lang = R { kind: "button", label: "Language".into(), vtext: cur_name.into(), btn: "Change".into(), act: "langpick".into(), ..Default::default() };
                let mut rows = vec![R { kind: "themes", ..Default::default() }];
                if self.s("theme") == "custom" {
                    rows.push(R {
                        kind: "colors",
                        label: "Your own colours".into(),
                        sub: "Pick an accent and a background colour and Echo works out the rest. Dark backgrounds are easiest to read. Click a colour to change it. For RGB, double-click the round preview in the picker. The colour then cycles through the rainbow.".into(),
                        opts: vec![
                            opt("theme_accent", &self.s("theme_accent")),
                            opt("theme_bg", &self.s("theme_bg")),
                            opt("theme_hi", &self.s("theme_hi")),
                        ],
                        // Echo's themeReset (theme + the three colours cleared)
                        btn: "Reset".into(),
                        act: "themereset".into(),
                        ..Default::default()
                    });
                }
                // real (lib_fx.rs) - Echo's select + "Still" checkbox, kept per PC in native_ui.json
                let (fx, still) = crate::lib_fx::state();
                rows.push(R {
                    kind: "selectchk",
                    key: "bgfx".into(),
                    key2: "bgfx_still".into(),
                    label: "Background effect".into(),
                    sub: "A light animation behind Echo. It pauses while another window is in front and doesn't show in the player and editor.".into(),
                    value: fx,
                    on2: still,
                    opts: vec![opt("", "Off"), opt("snow", "Snow"), opt("stars", "Stars"), opt("fireflies", "Fireflies"), opt("embers", "Embers"), opt("leaves", "Leaves"), opt("rain", "Rain")],
                    ..Default::default()
                });
                let (label, sub, value, opts) = ("Animations".into(), crate::motion::hint(), crate::motion::pick(), crate::motion::PICKS.iter().map(|(v, l)| opt(v, l)).collect());
                rows.push(R { kind: "seg", key: "motion".into(), label, sub, value, opts, col: true, ..Default::default() }); // motion.rs, native_ui.json
                // 11 Nov 2026 (1080p vs 1440p): Echo's size on top of the system's scale - uiscale.rs, native_ui.json
                let size = R {
                    kind: "seg",
                    key: "ui_scale".into(),
                    label: "How big Echo looks".into(),
                    sub: crate::uiscale::hint(),
                    value: crate::uiscale::pick(),
                    opts: crate::uiscale::PICKS.iter().map(|(v, l)| opt(v, l)).collect(),
                    col: true,
                    ..Default::default()
                };
                let cols = self.seg(
                    "lib_cols",
                    "Clips per row",
                    ["2", "3", "4", "5", "6"]
                        .iter()
                        .map(|n| {
                            let hint = if *n == "4" { "The default. Fewer fit when the window is narrow.".to_string() } else { format!("Up to {n} clips across. Fewer fit when the window is narrow.") };
                            (n.to_string(), n.to_string(), hint)
                        })
                        .collect(),
                );
                let otd = self.sw("on_this_day", "\"On this day\"", "Shows a clip from the same date in an earlier year above your library");
                let hover = self.sw("hover_play", "Play clips under the mouse", "Rest the mouse on a clip in the library to play it without sound.");
                let cpu = self.sw("play_cpu", "Play clips without the graphics card", "Turn this on if clips show coloured noise or stripes in Echo's player. Playing clips then uses more of your processor.");
                (
                    "Appearance".into(),
                    "Choose Echo's language, theme and size. Each card shows a small preview of the theme. Seasonal themes are at the end.".into(),
                    vec![bx("Language", vec![lang]), bx("Theme", rows), bx("Size", vec![size]), bx("Library", vec![cols, hover, otd, cpu])],
                    String::new(),
                )
            }
            _ => {
                // Echo's #updstate under the version ("Checking…", "You have the newest version.", …)
                let (upd_sub, upd_btn) = crate::setup::upd_state();
                // update channels (17 Nov 2026): the version line says which channel, the row below changes it
                // from the file, not this page's copy: the update check may have moved a Dev tester back to Stable
                let (ch, _) = crate::setup::channel();
                let ch = ch.as_str();
                let ver = if ch == "stable" { format!("Echo {}", crate::lib_set::app_version()) } else { format!("Echo {} · {}", crate::lib_set::app_version(), crate::setup::channel_label(ch)) };
                // share links and profiles are content others see: their rules + how to report, from the app (Store policy 11.12, 9 Dec 2026)
                let mut rules = self.button("Rules for shared clips", "What may be shared with Echo's links and profiles. Every shared clip, profile and comment has a Report link on its page.", "Guidelines", "guidelines");
                (rules.btn2, rules.act2) = ("Terms".into(), "terms".into());
                let mut about = vec![
                    self.button(&ver, &upd_sub, &upd_btn, "updates"),
                    self.button(
                        "Update channel",
                        match ch {
                            "beta" => "Beta gets new versions a little earlier than everyone else.",
                            "dev" => "Dev gets test builds for testers. They can be less stable.",
                            _ => "Stable is the normal Echo everyone gets.",
                        },
                        crate::setup::channel_label(ch),
                        "channel",
                    ),
                    // lives in native_ui.json (perf.rs), not settings.json
                    R {
                        kind: "switch",
                        key: "send_perf".into(),
                        label: "Send anonymous performance numbers".into(),
                        sub: "Sent with the update check: Echo's CPU and memory use, your PC's model names (processor, graphics card, RAM, system), your recording settings and a random install number. If something serious fails, a short error message without file names is added. Nothing about you is sent.".into(),
                        on: crate::perf::enabled(),
                        ..Default::default()
                    },
                    R {
                        kind: "button",
                        label: "Echo community".into(),
                        sub: "Get help, share clips and ideas and read about new versions on Discord. The changelog has every change since the first version.".into(),
                        btn: "Changelog".into(),
                        act: "changelog".into(),
                        btn2: "Join the Discord".into(),
                        act2: "discord".into(),
                        ..Default::default()
                    },
                    rules,
                ];
                // only where Echo can replace itself; lives in native_ui.json (autoupd.rs)
                if crate::setup::can_self_update() {
                    about.insert(2, R {
                        kind: "switch",
                        key: "auto_update".into(),
                        label: "Update by itself".into(),
                        sub: "Installs a new version a few hours after it's out. Echo waits until it's in the tray and no game, voice call or recording is running. It then restarts in the tray.".into(),
                        on: crate::autoupd::enabled(),
                        ..Default::default()
                    });
                }
                let mut min = self.sw("start_minimized", "Start minimized", "Echo stays in the tray when it starts with your PC. Opening it yourself always shows the window.");
                min.dep = !self.b("start_with_windows");
                let start = vec![
                    self.sw("start_with_windows", if cfg!(windows) { "Start with Windows" } else { "Start with your PC" }, "Echo starts when you sign in and is ready to clip"),
                    min,
                    self.sw("close_to_tray", "Close to tray", "The X button hides Echo and recording goes on. To quit, use the tray icon."),
                    R { kind: "switch", key: "open_maximized".into(), label: "Open maximized".into(), sub: "Echo fills the screen each time it opens. When off, it opens as a window you can resize.".into(), on: crate::winopen::enabled(), ..Default::default() }, // winopen.rs, native_ui.json
                ];
                #[cfg(windows)]
                let start = [start, self.admin_rows()].concat();
                let mut dg = self.sw("discord_game_only", "Only while playing", "Show the Discord status only while Echo sees a game running.");
                dg.dep = !self.b("discord_presence");
                dg.why = if dg.dep { "Show in Discord is off".into() } else { String::new() };
                let mut dd = self.sw("discord_details", "Show server and game mode", "Your status shows the FiveM server you're on and the mode you play in Counter-Strike 2. The mode only shows with Counter-Strike 2 auto-clips on.");
                (dd.dep, dd.why) = (dg.dep, dg.why.clone());
                let play = vec![
                    self.sw("show_overlay", "In-game popup", "Shows a small \"Clip saved\" notice while you play. Works in borderless and windowed games."),
                    self.sw("discord_presence", "Show in Discord", "Your Discord status shows \"Playing Echo\" and the game you're clipping, with a Get Echo button."),
                    dg,
                    dd,
                ];
                // 7 Dec 2026: each sound's own .wav is picked on its row (a second button) - was one tall "Your own sounds"
                // row with six buttons, which lit up as one big block under the mouse
                let files = self.v.get("sound_files").and_then(|x| x.as_object()).cloned().unwrap_or_default();
                let snd = |k: &str, label: &str, sub: &str, ev: &str| {
                    let own = files.get(ev).and_then(|f| f.as_str()).filter(|f| !f.is_empty()).map(|f| f.rsplit(['\\', '/']).next().unwrap_or(f).to_string());
                    let mut r = self.sw(k, label, sub);
                    r.btn = "Preview".into();
                    r.act = format!("sound:{ev}");
                    match own {
                        Some(f) => {
                            r.sub = format!("{} · {f}", crate::i18n::tr(sub));
                            r.btn2 = "Reset".into();
                            r.act2 = format!("soundreset:{ev}");
                        }
                        None => {
                            r.btn2 = "Choose .wav".into();
                            r.act2 = format!("soundpick:{ev}");
                        }
                    }
                    r
                };
                let sounds = vec![
                    self.pct_slider("sound_volume", "Volume", "Your own .wav sounds play at their own volume", 1.0, None),
                    snd("sound_on_save", "Clip saved", "Short chime that also plays in full-screen games", "saved"),
                    snd("sound_on_fail", "Saving failed", "Low buzz if a clip couldn't be saved", "failed"),
                    snd("sound_on_mark", "Bookmark", "Tick when you add a bookmark or start / stop recording", "mark"),
                    snd("sound_on_shot", "Screenshot", "Camera-style double chime", "shot"),
                    snd("sound_on_stop", "Recorder stopped", "Falling tones if recording stops by itself. Echo then tries to restart it.", "stopped"),
                ];
                let caps = vec![self.sel(
                    "caption_model",
                    "Speech model",
                    "Runs offline on your PC. Downloaded the first time you use Captions in the editor.",
                    vec![opt("base", "Fast (~150 MB)"), opt("small", "Accurate (~470 MB)")],
                )];
                // Echo's #stres - the results under the row instead of a dialog
                let mut test = self.button("Self-test", "Records about 6 seconds and checks the video and every audio track. Play some sound and say something while it runs.", "Run self-test", "selftest");
                self_test_row(&mut test, false);
                let help = vec![
                    self.button("New to Echo?", "A quick tour of the most useful buttons.", "Show me around", "tour"),
                    self.button("Report a problem or share an idea", "Your message goes straight to the person who makes Echo. Attaching Echo's log makes problems easier to find.", "Send feedback", "feedback"),
                    self.button("Home tips", "Shows the \"Get started\" line on Home and the Echo Profile box in the sidebar again if you hid them.", "Show again", "hometips"),
                    self.button("Welcome setup", "The quick setup shown on the first start", "Show again", "welcome"),
                ];
                let mut tr = vec![
                    self.button("Restart recorder", "", "Restart", "restartrec"),
                    test,
                    self.button(
                        "Send log",
                        "Uploads Echo's log and settings without passwords, keys and email addresses and copies a private link. Paste it into Discord for the person helping you. The link stops working after 14 days.",
                        "Send log",
                        "sendlog",
                    ),
                ];
                if cfg!(windows) {
                    // Echo's #fpsbtn / #fpsres: "Running…" + the progress line, then "✓ result" / "✗ error" under the text
                    let (running, line) = crate::lib_set::fps_state();
                    let desc = "Measures how many FPS recording costs in your game. Open the game, click Start and allow the Windows prompt. Then switch to the game within 15 s and play normally for about a minute.";
                    tr.push(self.button(
                        "FPS test",
                        &if line.is_empty() { desc.to_string() } else { format!("{desc}\n{line}") },
                        if running { "Running…" } else { "Start" },
                        "fpstest",
                    ));
                }
                (
                    "App Settings".into(),
                    {
                        // one part only: a text with an empty part has no translation
                        let file = format!("{}{}", self.file.display(), if self.found { String::new() } else { crate::i18n::tr(" (made when you first change a setting)") });
                        format!("How Echo behaves on your PC. File: {file}")
                    },
                    vec![
                        bx("Starting and closing", start),
                        bx("While you play", play),
                        bx("Sounds", sounds),
                        bx("Auto captions", caps),
                        bx("Help", help),
                        bx("Troubleshooting", tr),
                        bx("About", about),
                    ],
                    String::new(),
                )
            }
        }
    }

    /// what the page shows now: (title, intro, boxes, note). With a search: matching rows of every section.
    /// one section's boxes ready for Slint (the setup dialog draws section "setup" with these)
    pub fn boxes_of(&self, sec: &str) -> Vec<PBox> {
        to_boxes(self.section(sec).2)
    }
    /// the boxes' titles as written in the code (boxes_of gives them translated and in capitals)
    pub fn titles_of(&self, sec: &str) -> Vec<String> {
        self.section(sec).2.into_iter().map(|b| b.title).collect()
    }

    pub fn page(&self) -> (String, String, Vec<PBox>, String) {
        let q = self.query.trim().to_lowercase();
        if q.is_empty() {
            let (t, i, b, n) = self.section(&self.sec);
            return (t, i, to_boxes(b), n);
        }
        let mut out = vec![];
        for (id, label, _, _) in NAV {
            let (_, _, boxes, _) = self.section(id);
            for b in boxes {
                let hit = |x: &str| crate::i18n::finds(x, &q);
                let box_hit = hit(&b.title) || hit(label);
                let rows: Vec<R> = b
                    .rows
                    .into_iter()
                    .filter(|r| {
                        box_hit
                            || hit(&r.label)
                            || hit(&r.sub)
                            || r.opts.iter().any(|o| hit(&o.1))
                    })
                    .collect();
                if !rows.is_empty() {
                    // the path line in the picked language too ("AUTO-CLIPS · GAMES" stayed English)
                    let title = if b.title.is_empty() { crate::i18n::tr(label) } else { format!("{} · {}", crate::i18n::tr(label), crate::i18n::tr(&b.title)) };
                    out.push(B { title, btn: b.btn, act: b.act, rows });
                }
            }
        }
        let n = out.iter().map(|b| b.rows.len()).sum::<usize>();
        let intro = if n == 0 { format!("Nothing found for \"{}\".", self.query.trim()) } else { format!("{n} setting{} found", if n == 1 { "" } else { "s" }) };
        ("Search".into(), intro, to_boxes(out), String::new())
    }
}

/// a box ready for Slint: title, button, action, rows
pub type PBox = (SharedString, SharedString, SharedString, Vec<SRow>);

fn to_boxes(b: Vec<B>) -> Vec<PBox> {
    b.into_iter()
        .map(|b| {
            (
                crate::i18n::tr(&b.title).to_uppercase().into(),
                crate::i18n::tr(&b.btn).into(),
                b.act.into(),
                b.rows
                    .into_iter()
                    .map(|mut r| {
                        // selects show the picked option's text
                        if (r.kind == "select" || r.kind == "selectchk" || r.kind == "hotkey") && r.vtext.is_empty() {
                            r.vtext = r.opts.iter().find(|o| o.0 == r.value).map(|o| o.1.clone()).unwrap_or_else(|| r.value.clone());
                        }
                        r
                    })
                    .map(|r| SRow {
                        kind: r.kind.into(),
                        key: r.key.into(),
                        key2: r.key2.into(),
                        // 29 Nov 2026: the texts in the picked language (src/i18n.rs); game rows keep their names
                        label: if r.kind == "game" { r.label.into() } else { crate::i18n::tr(&r.label).into() },
                        sub: crate::i18n::tr(&r.sub).into(),
                        on: r.on,
                        on2: r.on2,
                        value: r.value.into(),
                        num: r.num,
                        min: r.min,
                        max: r.max,
                        step: r.step,
                        vtext: if r.kind == "cardparts" { r.vtext.into() } else { crate::i18n::tr(&r.vtext).into() },
                        opts: ModelRc::new(VecModel::from(r.opts.into_iter().map(|(v, l, s)| SOpt { value: v.into(), label: crate::i18n::tr(&l).into(), sub: crate::i18n::tr(&s).into() }).collect::<Vec<_>>())),
                        keys: ModelRc::new(VecModel::from(r.keys.into_iter().map(SharedString::from).collect::<Vec<_>>())),
                        btn: crate::i18n::tr(&r.btn).into(),
                        act: r.act.into(),
                        btn2: crate::i18n::tr(&r.btn2).into(),
                        act2: r.act2.into(),
                        dep: r.dep,
                        why: crate::i18n::tr(&r.why).into(),
                        listen: r.listen,
                        col: r.col,
                        icon: icon_image(&r.icon),
                        tint: crate::lib_profile::hex(&r.tint),
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .collect()
}

/// Put a page into Slint's model. Same shape as before (same boxes, same row counts) = rows are updated IN PLACE,
/// so a slider being dragged or an open menu isn't rebuilt under the mouse.
pub fn apply(model: &VecModel<SBox>, inner: &mut Vec<std::rc::Rc<VecModel<SRow>>>, page: Vec<PBox>) {
    use slint::Model;
    let same = model.row_count() == page.len()
        && inner.len() == page.len()
        && page.iter().enumerate().all(|(i, p)| model.row_data(i).is_some_and(|b| b.title == p.0) && inner[i].row_count() == p.3.len());
    if same {
        for (i, p) in page.into_iter().enumerate() {
            if let Some(mut b) = model.row_data(i) {
                if b.btn != p.1 || b.act != p.2 {
                    b.btn = p.1;
                    b.act = p.2;
                    model.set_row_data(i, b);
                }
            }
            for (j, r) in p.3.into_iter().enumerate() {
                if inner[i].row_data(j).as_ref() != Some(&r) {
                    inner[i].set_row_data(j, r);
                }
            }
        }
        return;
    }
    inner.clear();
    let boxes: Vec<SBox> = page
        .into_iter()
        .map(|(title, btn, act, rows)| {
            let m = std::rc::Rc::new(VecModel::from(rows));
            inner.push(m.clone());
            SBox { title, btn, act, rows: ModelRc::from(m) }
        })
        .collect();
    model.set_vec(boxes);
}

// ---------- themes (Echo's THEMES + themeVars) ----------

pub struct Palette {
    pub bg: Color,
    pub rail: Color,
    pub panel: Color,
    pub panel2: Color,
    pub line: Color,
    pub hover: Color,
    pub text: Color,
    pub muted: Color,
    pub dim: Color,
    pub accent: Color,
    pub accent2: Color,
    pub hi: Color,
    pub grad: [Color; 3],
    /// 11 Nov 2026: text / icons drawn ON the accent or its gradient (Save clip, Done, switches, chips): near-black
    /// on a light accent, white on a dark one
    pub on_accent: Color,
    /// the same for things filled with the highlight colour
    pub on_hi: Color,
    /// the highlight used AS text / icon on the panels (selected chips, active buttons): the highlight itself when it
    /// reads well there, else moved toward the text colour until it has 3:1 (#613849 on #1a1a1e was only 1.8:1)
    pub hi_text: Color,
    /// 29 Nov 2026: the accent used AS text / icon on the panels (open menu item, outline button on hover): accent2,
    /// moved toward the text colour until it has 3:1 there - a dark custom accent (#301060) was near invisible
    pub accent_text: Color,
    pub accent_hex: String,
    pub bg_hex: String,
}

/// WCAG relative luminance of a #rrggbb colour (0 = black, 1 = white)
fn rel_lum(h: &str) -> f32 {
    let (r, g, b) = parse_hex(h).unwrap_or((0.0, 0.0, 0.0));
    let lin = |c: f32| {
        let c = c / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

/// the text colour for something filled with `fill`: white, unless white on it is below 2.3:1 (WCAG contrast) - then
/// near-black. Plain WCAG ("whichever is higher") would turn Ocean / Ember / Rose... dark too, which read fine in
/// white; this only switches the really light colours (Lime, Winter, Gold, Frost, a white or yellow custom accent).
/// `c` made readable as text on `on`: mixed toward `toward` in 10 % steps until the WCAG contrast is at least 3:1
fn readable(c: &str, on: &str, toward: &str) -> String {
    let contrast = |a: &str, b: &str| {
        let (x, y) = (rel_lum(a), rel_lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    };
    let mut out = c.to_string();
    for i in 1..=10 {
        if contrast(&out, on) >= 3.0 {
            break;
        }
        out = mix(c, toward, i as f32 * 0.1);
    }
    out
}

pub fn on_colour(fill: &str) -> &'static str {
    let white_contrast = 1.05 / (rel_lum(fill) + 0.05);
    if white_contrast < 2.3 {
        "#0d0d10"
    } else {
        "#ffffff"
    }
}

const THEMES: [(&str, &str, &str, &str, [&str; 3], &str); 23] = [
    ("", "Violet", "#7c5cff", "#9d85ff", ["#8b6cff", "#6a4cf5", "#4f7bff"], "#0d0d10"),
    ("ocean", "Ocean", "#2fa8e0", "#7cc9f0", ["#4cc3f0", "#2f8fe0", "#3b5cf0"], "#0b0e12"),
    ("ember", "Ember", "#f07a1a", "#ffa154", ["#ffa154", "#f07a1a", "#e0484a"], "#100d0b"),
    ("emerald", "Emerald", "#2fbf86", "#6fd9ab", ["#6fd9ab", "#2fbf86", "#1d9a9a"], "#0b100e"),
    // 9 Nov: Crimson = his Custom look (accent #e03232 on #0d0d10; the rest derived like Custom does)
    ("crimson", "Crimson", "#e03232", "#e97070", ["#e55151", "#e03232", "#a82626"], "#0d0d10"),
    ("rose", "Rosé", "#e0609e", "#f29ac4", ["#f29ac4", "#e0609e", "#9b5be0"], "#100c0f"),
    ("slate", "Slate", "#8a96a8", "#c3ccd8", ["#c3ccd8", "#8a96a8", "#5d6a7c"], "#0c0d0f"),
    ("frost", "Frost", "#4fb8f0", "#9ad8f8", ["#bfe8ff", "#4fb8f0", "#5a7cf0"], "#0a0e12"),
    ("lime", "Lime", "#8fcf3c", "#b8e57e", ["#c5ef8a", "#8fcf3c", "#2fae6f"], "#0c0f0a"),
    ("gold", "Gold", "#e0a93a", "#f0cb7a", ["#f5d68a", "#e0a93a", "#c06a2a"], "#100e0a"),
    ("midnight", "Midnight", "#6a6ff0", "#a3a6fa", ["#a3a6fa", "#6a6ff0", "#3a3fb8"], "#08080f"),
    // 13 Nov 2026: four more everyday themes = the same 24 cards as Aimdot. Coral = Aimdot's own look (its exact values,
    // Aimdot settings/src/theme.rs). Text on the accent (on_colour): Coral white (3.1:1, like Aimdot), Plum white
    // (4.2:1), Mono near-black on the light grey (15:1, all greys - only the yellow highlight stays), Sand near-black (9.8:1)
    ("coral", "Coral", "#ef6a4c", "#f49782", ["#ff8f6b", "#ef6a4c", "#e0485e"], "#0d0d10"),
    ("plum", "Plum", "#c13fd6", "#dc8ae9", ["#d77ae6", "#c13fd6", "#7f2fc0"], "#140d16"),
    ("mono", "Mono", "#e4e4e7", "#f4f4f5", ["#ffffff", "#e4e4e7", "#a1a1aa"], "#0b0b0c"),
    ("sand", "Sand", "#d2b48c", "#e6d2b4", ["#ecdcc0", "#d2b48c", "#a0805a"], "#14120e"),
    ("christmas", "Christmas", "#e0484a", "#f08a8a", ["#f08a8a", "#e0484a", "#2f9e5a"], "#0a100c"),
    ("autumn", "Autumn", "#e07a2a", "#f0a868", ["#f5c27a", "#e07a2a", "#a8402a"], "#110d09"),
    ("halloween", "Halloween", "#f08a1a", "#ffb15a", ["#ffb15a", "#f08a1a", "#8a3ae0"], "#0e0a12"),
    ("winter", "Winter", "#7cc4ec", "#b8e2f8", ["#e2f4ff", "#7cc4ec", "#5a86d8"], "#0a0d12"),
    ("rain", "Rain", "#6f9bd1", "#a3c2e8", ["#c4d8f0", "#6f9bd1", "#4a6a9a"], "#0d1015"),
    ("light", "Light", "#6a4cf5", "#7c5cff", ["#9d85ff", "#6a4cf5", "#4f7bff"], "#f4f4f7"),
    ("paper", "Paper", "#c0602a", "#d9844a", ["#e8a06a", "#c0602a", "#9a3f2a"], "#f6f2ea"),
    ("system", "Match system", "", "", ["", "", ""], ""),
];

fn parse_hex(h: &str) -> Option<(f32, f32, f32)> {
    let h = h.trim().trim_start_matches('#');
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    Some((((n >> 16) & 255) as f32, ((n >> 8) & 255) as f32, (n & 255) as f32))
}
fn hex((r, g, b): (f32, f32, f32)) -> String {
    format!("#{:02x}{:02x}{:02x}", r.round().clamp(0.0, 255.0) as u8, g.round().clamp(0.0, 255.0) as u8, b.round().clamp(0.0, 255.0) as u8)
}
fn mix(a: &str, b: &str, t: f32) -> String {
    let (x, y) = (parse_hex(a).unwrap_or((0.0, 0.0, 0.0)), parse_hex(b).unwrap_or((0.0, 0.0, 0.0)));
    hex((x.0 + (y.0 - x.0) * t, x.1 + (y.1 - x.1) * t, x.2 + (y.2 - x.2) * t))
}
fn lum(h: &str) -> f32 {
    let (r, g, b) = parse_hex(h).unwrap_or((0.0, 0.0, 0.0));
    (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0
}
fn col(h: &str) -> Color {
    let (r, g, b) = parse_hex(h).unwrap_or((0.0, 0.0, 0.0));
    Color::from_rgb_u8(r as u8, g as u8, b as u8)
}

/// does the desktop use a light theme? (Windows: AppsUseLightTheme; Linux: GNOME color-scheme / KDE
/// colour scheme name). Asked once per minute at most.
pub fn system_light() -> bool {
    use std::sync::Mutex;
    static C: Mutex<Option<(std::time::Instant, bool)>> = Mutex::new(None);
    let mut g = C.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, v)) = *g {
        if t.elapsed().as_secs() < 60 {
            return v;
        }
        //on Linux the check runs gsettings / kreadconfig (processes): after the first answer
        // it runs on a worker - the UI keeps the last answer and the theme follows when the desktop changed
        if cfg!(not(windows)) {
            *g = Some((std::time::Instant::now(), v));
            drop(g);
            std::thread::spawn(move || {
                let nv = ask_light();
                *C.lock().unwrap_or_else(|e| e.into_inner()) = Some((std::time::Instant::now(), nv));
                if nv != v {
                    let _ = slint::invoke_from_event_loop(|| {
                        if let Some(a) = crate::UI.with(|u| u.borrow().as_ref().and_then(|w| w.upgrade())) {
                            crate::apply_theme(&a, &Store::load());
                        }
                    });
                }
            });
            return v;
        }
    }
    // the first answer (start-up, before the window shows) and Windows (one registry read) ask right here
    let v = ask_light();
    *g = Some((std::time::Instant::now(), v));
    v
}
#[cfg(windows)]
fn ask_light() -> bool {
    // RegGetValueW(HKCU, ...\Themes\Personalize, AppsUseLightTheme, RRF_RT_REG_DWORD) ⚠ untested
    unsafe { // SAFETY: RegGetValueW loaded from advapi32 with its documented signature; NUL-terminated names and out values that outlive the call.
        let Ok(adv) = libloading::Library::new("advapi32.dll") else { return false };
        type F = unsafe extern "system" fn(isize, *const u16, *const u16, u32, *mut u32, *mut u32, *mut u32) -> i32;
        let Ok(f) = adv.get::<F>(b"RegGetValueW\0") else { return false };
        let w = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let (k, n) = (w(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w("AppsUseLightTheme"));
        let (mut v, mut sz) = (0u32, 4u32);
        f(0x8000_0001u32 as i32 as isize, k.as_ptr(), n.as_ptr(), 0x10, std::ptr::null_mut(), &mut v, &mut sz) == 0 && v == 1
    }
}
#[cfg(not(windows))]
fn ask_light() -> bool {
    let out = |c: &str, a: &[&str]| std::process::Command::new(c).args(a).stderr(std::process::Stdio::null()).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase()).unwrap_or_default();
    // 10 Nov 2026: the desktop portal first - the standard light/dark answer on KDE, GNOME and others, and the only
    // one that works inside the Flatpak (no gsettings / kreadconfig there). color-scheme: 1 = dark, 2 = light,
    // 0 = no preference (-> the checks below). ReadOne is newer; older portals only have Read (same answer).
    for m in ["ReadOne", "Read"] {
        let p = out("dbus-send", &["--session", "--print-reply=literal", "--reply-timeout=1500", "--dest=org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop", &format!("org.freedesktop.portal.Settings.{m}"), "string:org.freedesktop.appearance", "string:color-scheme"]);
        match p.split_whitespace().last() {
            Some("1") => return false,
            Some("2") => return true,
            Some("0") => break,
            _ => {}
        }
    }
    let g = out("gsettings", &["get", "org.gnome.desktop.interface", "color-scheme"]);
    if g.contains("dark") {
        return false;
    }
    if g.contains("light") {
        return true;
    }
    let k = out("kreadconfig6", &["--group", "General", "--key", "ColorScheme"]);
    let k = if k.trim().is_empty() { out("kreadconfig5", &["--group", "General", "--key", "ColorScheme"]) } else { k };
    !k.trim().is_empty() && !k.contains("dark")
}

/// Echo's themeVars(): the whole palette from a theme id (+ custom colours)
pub fn theme_vars(id: &str, accent: &str, bg: &str, hi_c: &str) -> Palette {
    // "Match system": the desktop's light / dark setting -> Light / Violet, like Echo
    let id = if id == "system" { if system_light() { "light" } else { "" } } else { id };
    let t = THEMES.iter().find(|t| t.0 == id && id != "system");
    let (a, a2, g, b) = match t {
        Some(t) if id != "custom" => (t.2.to_string(), t.3.to_string(), [t.4[0].to_string(), t.4[1].to_string(), t.4[2].to_string()], t.5.to_string()),
        _ => {
            let a = if parse_hex(accent).is_some() { accent.to_string() } else { "#7c5cff".into() };
            let mut b = if parse_hex(bg).is_some() { bg.to_string() } else { "#0d0d10".into() };
            for _ in 0..12 {
                if lum(&b) <= 0.16 {
                    break;
                }
                b = mix(&b, "#000000", 0.2);
            }
            (a.clone(), mix(&a, "#ffffff", 0.3), [mix(&a, "#ffffff", 0.15), a.clone(), mix(&a, "#000000", 0.25)], b)
        }
    };
    // the highlight: a slightly darker accent (the old fixed yellow looked off next to most accents); a highlight
    // someone picked for their custom theme stays
    let hi = if id == "custom" && parse_hex(hi_c).is_some() { hi_c.to_string() } else { mix(&a, "#000000", 0.15) };
    let light = lum(&b) > 0.5;
    let (rail, panel, panel2, line, hover, text, muted, dim) = if light {
        (mix(&b, "#000000", 0.035), "#ffffff".into(), mix(&b, "#000000", 0.045), mix(&b, "#000000", 0.11), mix(&b, "#000000", 0.18), "#16161c", "#55555f", "#86868f")
    } else {
        (mix(&b, "#000000", 0.22), mix(&b, "#ffffff", 0.05), mix(&b, "#ffffff", 0.085), mix(&b, "#ffffff", 0.13), mix(&b, "#ffffff", 0.2), "#f5f5f7", "#a0a0ab", "#6b6b76")
    };
    Palette {
        bg: col(&b),
        rail: col(&rail),
        panel: col(&panel),
        panel2: col(&panel2),
        line: col(&line),
        hover: col(&hover),
        text: col(text),
        muted: col(muted),
        dim: col(dim),
        accent: col(&a),
        accent2: col(&a2),
        hi: col(&hi),
        grad: [col(&g[0]), col(&g[1]), col(&g[2])],
        on_accent: col(on_colour(&a)),
        on_hi: col(on_colour(&hi)),
        hi_text: col(&readable(&hi, &panel, text)),
        accent_text: col(&readable(&a2, &panel, text)),
        accent_hex: a,
        bg_hex: b,
    }
}

/// the theme cards (Echo's .themegrid); settings.slint lays them out as many per row as fit (13 Nov 2026)
pub fn theme_cards(cur: &str, accent: &str, bg: &str, hi: &str) -> ModelRc<ThemeCard> {
    let mut all: Vec<(&str, &str)> = THEMES.iter().map(|t| (t.0, t.1)).collect();
    all.push(("custom", "Custom"));
    let cards: Vec<ThemeCard> = all
        .iter()
        .map(|(id, name)| {
            let p = theme_vars(id, accent, bg, hi);
            ThemeCard { id: (*id).into(), name: (*name).into(), on: *id == cur, bg: p.bg, rail: p.rail, panel: p.panel, accent: p.accent, text: p.text }
        })
        .collect();
    ModelRc::new(VecModel::from(cards))
}

// ---------- keys ----------

/// Slint key event -> Echo's combo ("Alt+F10", "Shift+KeyC"). None = only a modifier so far (wait for the real key).
pub fn combo(text: &str, ctrl: bool, alt: bool, shift: bool, meta: bool, single: bool) -> Option<String> {
    use slint::platform::Key;
    let k = |key: Key| -> SharedString { key.into() };
    let named: [(Key, &str); 34] = [
        (Key::F1, "F1"), (Key::F2, "F2"), (Key::F3, "F3"), (Key::F4, "F4"), (Key::F5, "F5"), (Key::F6, "F6"), (Key::F7, "F7"), (Key::F8, "F8"),
        (Key::F9, "F9"), (Key::F10, "F10"), (Key::F11, "F11"), (Key::F12, "F12"), (Key::F13, "F13"), (Key::F14, "F14"), (Key::F15, "F15"),
        (Key::Space, "Space"), (Key::Tab, "Tab"), (Key::Return, "Enter"), (Key::Backspace, "Backspace"), (Key::Delete, "Delete"), (Key::Insert, "Insert"),
        (Key::Home, "Home"), (Key::End, "End"), (Key::PageUp, "PageUp"), (Key::PageDown, "PageDown"), (Key::UpArrow, "ArrowUp"), (Key::DownArrow, "ArrowDown"),
        (Key::LeftArrow, "ArrowLeft"), (Key::RightArrow, "ArrowRight"), (Key::CapsLock, "CapsLock"), (Key::Pause, "Pause"), (Key::ScrollLock, "ScrollLock"),
        (Key::SysReq, "PrintScreen"), (Key::Menu, "ContextMenu"),
    ];
    let mods: [(Key, &str); 7] = [
        (Key::Shift, "ShiftLeft"), (Key::ShiftR, "ShiftRight"), (Key::Control, "ControlLeft"), (Key::ControlR, "ControlRight"), (Key::Alt, "AltLeft"), (Key::AltGr, "AltRight"), (Key::Meta, "MetaLeft"),
    ];
    if let Some((_, code)) = mods.iter().find(|(key, _)| k(*key) == text) {
        // push-to-talk takes a modifier alone (Left Alt); other keys wait for the real key
        return if single { Some(code.to_string()) } else { None };
    }
    let code = if let Some(m) = crate::mousekeys::name(text) {
        m
    } else if text.len() > 1 && echo_core::hotkey_names::CAPTURABLE.contains(&text) {
        text.to_string() // lib_set::numpad_to_settings: a key by its own name (a typed "*" or "(" can't say which key)
    } else if let Some((_, c)) = named.iter().find(|(key, _)| k(*key) == text) {
        c.to_string()
    } else {
        let ch = text.chars().next()?;
        // shifted symbols on a US layout -> their key
        let base = match ch {
            '!' => '1', '@' => '2', '#' => '3', '$' => '4', '%' => '5', '^' => '6', '&' => '7', '*' => '8', '(' => '9', ')' => '0',
            '_' => '-', '+' => '=', '{' => '[', '}' => ']', ':' => ';', '"' => '\'', '~' => '`', '|' => '\\', '<' => ',', '>' => '.', '?' => '/',
            c => c,
        };
        match base {
            c if c.is_ascii_alphabetic() => format!("Key{}", c.to_ascii_uppercase()),
            c if c.is_ascii_digit() => format!("Digit{c}"),
            '-' => "Minus".into(),
            '=' => "Equal".into(),
            '[' => "BracketLeft".into(),
            ']' => "BracketRight".into(),
            ';' => "Semicolon".into(),
            '\'' => "Quote".into(),
            '`' => "Backquote".into(),
            '\\' => "Backslash".into(),
            ',' => "Comma".into(),
            '.' => "Period".into(),
            '/' => "Slash".into(),
            _ => return None,
        }
    };
    if single {
        return Some(code);
    }
    let mut parts = vec![];
    if ctrl {
        parts.push("Control".to_string());
    }
    if alt {
        parts.push("Alt".to_string());
    }
    if shift {
        parts.push("Shift".to_string());
    }
    if meta {
        parts.push("Super".to_string());
    }
    parts.push(code);
    Some(parts.join("+"))
}

/// Windows: the monitors (device name, label) - Echo's own list_monitors (gpucap, the list the recorder picks
/// from): "Monitor 1 · 2560×1440 · main · HDR"
#[cfg(windows)]
pub fn monitors() -> Vec<(String, String)> {
    echo_core::gpucap::list_monitors()
        .into_iter()
        .enumerate()
        .map(|(i, m)| (m.name, format!("Monitor {} · {}×{}{}{}", i + 1, m.width, m.height, if m.primary { " · main" } else { "" }, if m.hdr { " · HDR" } else { "" })))
        .collect()
}
/// Linux: gpu-screen-recorder's monitors (linuxmon.rs), labelled the same way; the Flatpak has none (the portal asks)
#[cfg(target_os = "linux")]
pub fn monitors() -> Vec<(String, String)> {
    echo_core::linuxmon::list()
        .into_iter()
        .enumerate()
        .map(|(i, m)| (m.name, format!("Monitor {} · {}×{}{}", i + 1, m.w, m.h, if m.main { " · main" } else { "" })))
        .collect()
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn monitors() -> Vec<(String, String)> {
    vec![]
}

#[path = "settings_rows.rs"]
mod rows; // more rows of the page (admin games, voice command)
#[cfg(test)]
#[path = "settings_auto_tests.rs"]
mod auto_tests;
#[cfg(test)]
#[path = "settings_share_tests.rs"]
mod share_tests;
#[cfg(test)]
#[path = "settings_defaults_tests.rs"]
mod defaults_tests;
#[cfg(test)]
#[path = "settings_size_tests.rs"]
mod size_tests;

#[cfg(test)]
mod show_key_tests {
    use super::*;

    fn store(name: &str) -> Store {
        let file = std::env::temp_dir().join(format!("echo-showkey-test-{}-{name}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let Value::Object(v) = defaults() else { panic!() };
        Store { file, v, found: false, listening: String::new(), sec: "hotkeys".into(), query: String::new(), games: vec![], usage: vec![], total: 0, monitors: vec![], mics: vec![], mic_test: String::new(), voice_test: String::new(), mic_default: String::new(), outs: Default::default() }
    }

    #[test]
    fn show_key_off_by_default() {
        assert_eq!(defaults()["show_key"], json!(""));
        assert_eq!(echo_core::settings::Settings::default().show_key, "");
    }

    #[test]
    fn show_key_set_and_swapped() {
        let mut s = store("swap");
        s.listening = "show".into();
        assert_eq!(s.key("Alt+F9"), None);
        assert_eq!(s.s("show_key"), "Alt+F9");
        // a key another action uses: they swap (the save key gets the old Show / hide key)
        s.listening = "show".into();
        let msg = s.key("Alt+F10").unwrap_or_default();
        assert!(msg.contains("swapped"), "{msg}");
        assert_eq!(s.s("show_key"), "Alt+F10");
        assert_eq!(s.hotkeys()[0]["keys"], json!("Alt+F9"));
        // and the other way: the screenshot key takes the Show / hide key
        s.listening = "shot".into();
        let msg = s.key("Alt+F10").unwrap_or_default();
        assert!(msg.contains("Show / hide Echo"), "{msg}");
        let _ = std::fs::remove_file(&s.file);
    }
}
