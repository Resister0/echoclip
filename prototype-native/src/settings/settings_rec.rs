//! Settings, the pages about recording: Hotkeys, Audio, Games, Auto-clips (Quality is in settings.rs). What stands on which page, and in
//! which order: `NAV` in settings_order.rs. Every row is made here once; a row that belongs to two pages (push-to-talk) comes from one function.
use super::order::{bx, bxb, dim, gone, Page};
use super::*;

impl Store {
    pub(super) fn hotkeys_page(&self) -> Page {
        let mut clip = vec![];
        // Linux with KDE's shortcut portal: KDE has the last word on the keys
        if crate::hdr_home::kde_on() {
            clip.push(R { kind: "info", label: "Keys are set in KDE".into(), sub: format!("{}. Echo shows the keys KDE uses.", crate::hdr_home::KDE_TIP), ..Default::default() });
        }
        // with two or more clip keys the shortest is "Short clip", the longest "Long clip"
        let hks = self.hotkeys();
        let lens: Vec<u64> = hks.iter().map(|h| h["seconds"].as_u64().unwrap_or(30)).collect();
        let (lo, hi) = (lens.iter().min().copied().unwrap_or(0), lens.iter().max().copied().unwrap_or(0));
        for (i, h) in hks.iter().enumerate() {
            let secs = lens[i];
            let name = if lo == hi { "Clip" } else if secs == lo { "Short clip" } else if secs == hi { "Long clip" } else { "Clip" };
            let len = crate::library::fmt_len(secs);
            let sub = if secs == hi && secs == self.longest() { format!("Save the last {len}. That's also how much Echo keeps ready.") } else { format!("Save the last {len}.") };
            let mut r = self.hk(&format!("hk:{i}"), name, &sub, h["keys"].as_str().unwrap_or(""));
            // a length of one's own (1m 30s) shows in the list too, and "Custom…" asks for one (hk_len.rs)
            let mut all = LENGTHS.to_vec();
            if !all.contains(&secs) {
                all.push(secs);
                all.sort();
            }
            r.opts = all.iter().map(|s| opt(&s.to_string(), &crate::library::fmt_len(*s))).chain([opt("custom", "Custom…")]).collect();
            r.value = secs.to_string();
            r.key2 = format!("hk_secs:{i}");
            r.act = format!("hkdel:{i}");
            clip.push(r);
        }
        clip.push(self.pad_row(lens.first().copied().unwrap_or(30)));

        let mut play = vec![
            self.hk("long", "Record", "Press once to start recording, again to stop and save.", &self.s("session_key")),
            self.hk("mark", "Bookmark", "Mark this moment in the next clip or recording you save.", &self.s("bookmark_key")),
            self.hk("shot", "Screenshot", "Save a full-size PNG in Screenshots, in your clips folder.", &self.s("screenshot_key")),
            self.hk("mute", "Mute mic", "Only in clips. Your voice chat still hears you.", &self.s("mic_mute_key")),
        ];
        play.extend(self.ptt_rows());

        // on Linux it needs the keys Echo reads itself (echo-core keytrail.rs)
        let mut keys = self.sel("keys_look", "Show keys on clips", "Only W A S D, Space, Shift, Ctrl, Q, E, R, F, 1-5 and the mouse buttons, while a game is in front and its chat is closed. They stay on this PC, with the clip.", vec![opt("", "Keyboard and mouse"), opt("pressed", "Only what's pressed"), opt("lanes", "With a trail")]);
        (keys.key2, keys.on2) = ("keys_on_clips".into(), self.b("keys_on_clips"));
        let more = vec![
            self.hk("show", "Show / hide Echo", "Open Echo over your game, or put it back in the tray.", &self.s("show_key")),
            self.hk("privacy", "Privacy", "Pause recording and empty the replay buffer, for example before you type a password. Press it again to record again.", &self.s("privacy_key")),
            dim(keys, keys_unheard(), "Echo can't hear single keys on this desktop"),
        ];
        ("Hotkeys".into(), "Click a key to change it.".into(), vec![bxb("Save a clip", "+ Add clip key", "hkadd", clip), bx("Voice", self.voice_rows()), bx("While you play", play), bx("More", more)], String::new())
    }

    /// the controller's combo with the length it saves; the setup shows it too, without the length
    pub(super) fn pad_row(&self, first: u64) -> R {
        let (set, busy) = (self.n("pad_buttons") as u64, crate::lib_set::pad_busy());
        let own = self.n("pad_seconds") as u64;
        R {
            kind: "hotkey",
            key: String::from("pad"),
            label: "Controller".into(),
            sub: if cfg!(windows) { "For Xbox-style (XInput) controllers. PlayStation ones work through Steam Input or DS4Windows." } else { "Hold two or more buttons together to save a clip." }.into(),
            keys: if set == 0 || busy { vec![] } else { pad_name(set).split(" + ").map(String::from).collect() },
            btn: if busy { "Press the combo…" } else { "Set combo" }.into(),
            listen: busy,
            key2: "pad_seconds".into(),
            value: own.to_string(),
            vtext: crate::library::fmt_len(if own == 0 { first } else { own }),
            opts: [(0, "Same as the first key"), (30, "30s"), (60, "1m"), (120, "2m"), (180, "3m"), (300, "5m"), (600, "10m")].iter().map(|(n, l)| opt(&n.to_string(), l)).collect(),
            act: if set == 0 { String::new() } else { "padoff".into() },
            ..Default::default()
        }
    }

    /// Push-to-talk: the first key with the switch, and up to two more (a game's voice chat + its radio), each once the one before is set.
    /// On Hotkeys, where all keys are, and on Audio next to the microphone.
    pub(super) fn ptt_rows(&self) -> Vec<R> {
        let off = !self.b("mic");
        let mut first = self.hk("ptt", "Push-to-talk", "Record your mic only while you hold this key. A single key or mouse button works best, like V or Mouse 4.", &self.s("ptt_key"));
        (first.col, first.key2, first.on2) = (true, "push_to_talk".into(), self.b("push_to_talk"));
        let mut rows = vec![dim(first, off, MIC_OFF)];
        for (id, prev) in [("ptt2", "ptt_key"), ("ptt3", "ptt_key2")] {
            let me = echo_core::settings::ptt_slot(id).unwrap_or_default();
            if self.b("push_to_talk") && !self.s(prev).is_empty() || !self.s(me).is_empty() {
                rows.push(dim(self.hk(id, "Another push-to-talk key", "For a second one, like a game's radio key.", &self.s(me)), off, MIC_OFF));
            }
        }
        rows
    }

    pub(super) fn audio_page(&self) -> Page {
        let (desktop, mic, apps) = (self.b("desktop_audio"), self.b("mic"), self.b("app_tracks"));
        let mix_apps = apps && self.s("mix_mode") == "apps";
        // GitHub #6: the output devices desktop sound and voice chat are recorded from (sound_devs.rs, echo-core outdev.rs)
        let from = |key: &str, voice: bool| crate::sound_devs::opts(&self.outs.0, &self.outs.1, &self.s(key), voice);
        let sound = vec![
            self.pct_slider("desktop_volume", "Volume", &crate::sound_devs::desktop_sub(&self.outs.0, &self.s("desktop_device")), 2.0, Some("desktop_audio")),
            dim(self.sel("desktop_device", "Device", "With Wave Link, Sonar or VoiceMeeter, pick its game device.", from("desktop_device", false)), !desktop, "Desktop sound is off"),
        ];

        // "Windows default (<device>)", a saved mic that's unplugged = "<name> (not connected)"
        let sys = if cfg!(windows) { "Windows default" } else { "System default" };
        let sys = if self.mic_default.is_empty() { sys.to_string() } else { format!("{sys} ({})", self.mic_default) };
        let mut mics = vec![opt("", &sys)];
        let cur = self.s("mic_device");
        mics.extend(self.mics.iter().map(|(n, l)| opt(n, l)));
        if !cur.is_empty() && !self.mics.iter().any(|m| m.0 == cur) {
            mics.push(opt(&cur, &format!("{} (not connected)", echo_core::recorder::mic_label(&cur))));
        }
        let mut mic_rows = vec![
            self.pct_slider("mic_volume", "Volume", "Only in clips. Others hear you as before.", 2.0, Some("mic")),
            dim(self.sel("mic_device", "Device", "Pick your headset if the default is something else, like a controller.", mics), !mic, MIC_OFF),
        ];
        mic_rows.extend(self.ptt_rows());
        mic_rows.push(dim(self.sw("mic_denoise", "Remove background noise", "Filter out your keyboard, fans and hum. Uses a little of your processor."), !mic, MIC_OFF));
        mic_rows.push(dim(self.sw("mic_mono", "Mono", "For when your voice is only in one ear."), !mic, MIC_OFF));

        let app = |key: &str, sw: &str, label: &str, names: &str| {
            let mut r = self.pct_slider(key, label, names, 2.0, Some(sw));
            // the switch alone is dimmed when the mix has everything on the PC
            if apps && !mix_apps {
                r.kind = "slider-dimsw";
                if self.n(key) <= 0.0 {
                    r.sub = "Still in your clips, because others hear everything on the PC. Pick \"Only the apps below\" to leave it out.".into();
                }
            }
            dim(r, !apps, "Turn on One track per app to change this volume")
        };
        let mut mix = vec![
            self.sw("app_tracks", "One track per app", "Record the game, voice chat, browser and music separately, to mute or lower them later in the editor."),
            dim(self.sel("mix_mode", "What others hear in a clip", if mix_apps { "In Discord, in browsers and on phones, with the volumes below." } else { "In Discord, in browsers and on phones. The volumes below only change each app's own track." }, vec![opt("all", "Everything on the PC + mic"), opt("apps", "Only the apps below + mic")]), !apps, "Turn on One track per app to choose this"),
            app("vol_game", "mix_game", "Game", ""),
            app("vol_discord", "mix_discord", "Voice chat", "Discord, TeamSpeak, Mumble, Teams…"),
            app("vol_browser", "mix_browser", "Browsers", "Chrome, Brave, Edge, Firefox, Opera"),
            app("vol_music", "mix_music", "Music", "Spotify, Apple Music, TIDAL, Deezer, VLC…"),
        ];
        mix.extend(crate::add_app::added(&self.v).into_iter().map(|(name, on, act)| self.button(&name, on, "Remove", &act)));
        mix.push(dim(self.sel("voice_device", "Voice chat from", "With Wave Link, Sonar or VoiceMeeter, pick its chat device. Everything on it counts as voice chat.", from("voice_device", true)), !apps, "Needs One track per app"));
        (
            "Audio".into(),
            "What you hear in your clips. Volume changes apply right away.".into(),
            vec![bx("Desktop sound", sound), bx("Microphone", mic_rows), bxb("Separate tracks", "+ Add an app", "appadd", mix)],
            String::new(),
        )
    }

    pub(super) fn games_page(&self) -> Page {
        // one choice instead of two switches that hung together
        let value = match (self.b("only_while_game"), self.b("record_discord_calls")) {
            (false, _) => "all",
            (true, true) => "calls",
            (true, false) => "games",
        };
        let opts = self.rec_when_opts();
        let sub = opts.iter().find(|o| o.0 == value).map(|o| o.2.clone()).unwrap_or_default();
        let mut when = vec![R { kind: "seg", key: "rec_when".into(), label: "What Echo records".into(), sub, value: value.into(), opts, col: true, ..Default::default() }];
        // right under what it belongs to; on the Quality page it looked like a second answer to the same question
        if cfg!(windows) {
            let only = match value {
                "all" => "Only the game window, without overlays on top. Each time a game opens or closes, Echo needs a few seconds to switch and the replay buffer is emptied.",
                "games" => "Only the game's own window, without overlays or your desktop. While the game is minimised, clips show its last picture.",
                _ => "Only the game's own window, without overlays. While the game is minimised, clips show its last picture.",
            };
            when.push(self.seg(
                "capture",
                "While a game is open",
                vec![
                    opth("screen", "Whole monitor", "Everything on the monitor, also Discord and other windows on top. If you switch away from the game, your desktop is in the clip too."),
                    opth("game", "Only the game window", &crate::specs::window_hint(only)),
                ],
            ));
        }
        when.push(self.sel(
            "idle_pause_min",
            "Pause when idle",
            "Never during a game or a voice call. Recording goes on when you press a key or move the mouse.",
            days_opts(&[(0, "Never"), (5, "After 5 min"), (10, "After 10 min"), (20, "After 20 min"), (30, "After 30 min")]),
        ));
        when.push(self.sw("clear_after_clip", "Start fresh after each clip", "Empty the replay buffer when you save a clip. The next one never shows the same moment, but can be shorter."));

        let rules = self.v.get("games").and_then(|x| x.as_array()).cloned().unwrap_or_default();
        let rule = |n: &str| {
            let r = rules.iter().find(|r| r["name"].as_str().is_some_and(|x| x.eq_ignore_ascii_case(n)));
            r.map_or((true, true), |r| (r["record"].as_bool().unwrap_or(true), r["folder"].as_bool().unwrap_or(true)))
        };
        let mut names: Vec<String> = self.games.clone();
        let mine = self.v.get("my_games").and_then(|x| x.as_array()).cloned().unwrap_or_default();
        for n in rules.iter().chain(mine.iter()).filter_map(|r| r["name"].as_str()) {
            if !names.iter().any(|x| x.eq_ignore_ascii_case(n)) {
                names.push(n.into());
            }
        }
        let not: Vec<String> = self.v.get("not_games").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_lowercase())).collect()).unwrap_or_default();
        names.retain(|n| !not.contains(&n.to_lowercase()));
        let mut list: Vec<R> = names
            .iter()
            .map(|n| {
                let (on, on2) = rule(n);
                let mut r = R { kind: "game", key: n.clone(), label: n.clone(), value: n.chars().next().unwrap_or('?').to_uppercase().to_string(), on, on2, act: format!("gameremove:{n}"), icon: game_icon_file(n), ..Default::default() };
                // GTA V clips that are FiveM's
                if n == "GTA V" && !crate::lib_set::gta_clips().is_empty() {
                    (r.btn, r.act2) = ("Move to FiveM".into(), "fivem".into());
                }
                r
            })
            .collect();
        let none = list.is_empty();
        if none {
            list.push(R { kind: "info", sub: "No games yet. Play one while Echo is running and it shows up here.".into(), ..Default::default() });
        }
        list.push(self.sw("fullscreen_games", "Full-screen apps count as games", "When off, only games Echo knows and the ones you add."));
        (
            "Games".into(),
            "When Echo records, and what it does with each game.".into(),
            // "Add a game" is for one Echo doesn't notice by itself (in a window, not on its list) - add_game.rs
            vec![bx("When to record", when), bxb("Your games", "+ Add a game", "gameadd", list)],
            if none { String::new() } else { "Games show up here once you have played them. Turn one off and Echo pauses while you play it.".into() },
        )
    }

    pub(super) fn auto_page(&self) -> Page {
        let on = self.b("auto_clips");
        const OFF: &str = "Auto-clips are off";
        let mut games = vec![];
        let mut own = vec![];
        let mut saves = self.s("auto_do") != "mark";
        for s in crate::autoclip::SOURCES.iter().filter(|s| crate::autoclip::shown(s)) {
            let here = on && self.b(s.key);
            games.push(dim(R { icon: game_icon_file(s.name), ..self.sw(s.key, s.name, &rows::source_sub(s, here)) }, !on, OFF));
            if here {
                let mut rows: Vec<R> = if s.events.len() > 1 { s.events.iter().map(|e| self.sw(e.0, e.1, "")).collect() } else { vec![] };
                let mode = format!("{}_do", s.key);
                // one game that saves is enough for the lengths to count
                saves |= self.s(&mode) == "clip";
                rows.push(self.sel(&mode, "In this game", "", vec![opt("", "As set above"), opt("clip", "Save a clip"), opt("mark", "Only mark it")]));
                own.push(bx(s.name, rows));
            }
        }
        // what does nothing right now isn't on the page; the search still finds it
        let (no, why) = (!on || !saves, if on { "Moments are only marked" } else { OFF });
        let mut len = self.sel("auto_before", "Length", "Before and after the moment. Never longer than your longest clip key.", days_opts(&[(5, "5 s before"), (10, "10 s before"), (15, "15 s before"), (30, "30 s before"), (60, "1 min before")]));
        let after = self.sel("auto_after", "", "", days_opts(&[(2, "2 s after"), (5, "5 s after"), (10, "10 s after"), (20, "20 s after")]));
        (len.key2, len.value2, len.opts2) = (after.key, after.value, after.opts);
        let clip = vec![
            gone(
                self.seg(
                    "auto_do",
                    "When something happens",
                    vec![
                        opth("clip", "Save a clip", "Each moment becomes a clip in your library."),
                        opth("mark", "Only mark it", "A small icon at that moment in the next clip or recording you save yourself."),
                    ],
                ),
                !on,
                OFF,
            ),
            gone(len, no, why),
            gone(self.sw("auto_tag", "Tag with what happened", "Find them later by \"Ace\", \"Goal\" or \"Achievement\"."), no, why),
        ];
        let many = vec![
            gone(self.sel("auto_gap", "Moments close together", "Everything within this time ends up in one clip, and Echo waits that long before it saves. Kills in one round are always one clip.", days_opts(&[(0, "Own clips"), (10, "Within 10 s"), (20, "Within 20 s"), (40, "Within 40 s")])), no, why),
            gone(self.sel("auto_pause", "Pause between clips", "", days_opts(&[(0, "None"), (30, "30 seconds"), (60, "1 min"), (180, "3 min"), (600, "10 min")])), no, why),
            gone(self.sel("auto_max", "Most clips per game", "The count starts over after half an hour with nothing to clip.", days_opts(&[(5, "5"), (10, "10"), (20, "20"), (50, "50"), (100, "100"), (0, "No limit")])), no, why),
            gone(self.sw("auto_skip_own", "Skip moments you already clipped", ""), no, why),
        ];
        let mut boxes = vec![bx("", vec![self.sw("auto_clips", "Auto-clips", "")]), bx("Games", games), bx("The clip", clip), bx("How many", many)];
        boxes.extend(own);
        ("Auto-clips".into(), "Echo saves kills, goals and achievements by itself.".into(), boxes, String::new())
    }
}

const MIC_OFF: &str = "The microphone is off";

#[cfg(test)]
mod tests {
    use super::super::order::tests::store;
    use super::*;

    #[test]
    fn another_push_to_talk_key_comes_after_the_first() {
        let mut s = store("ptt");
        s.v.extend([("mic".to_string(), Value::Bool(true)), ("push_to_talk".into(), Value::Bool(true)), ("ptt_key".into(), "".into())]);
        assert_eq!(s.ptt_rows().len(), 1);
        s.v.insert("ptt_key".into(), "V".into());
        assert_eq!(s.ptt_rows().len(), 2);
        s.v.insert("mic".into(), Value::Bool(false));
        assert!(s.ptt_rows().iter().all(|r| r.dep && r.why == MIC_OFF));
    }

    #[test]
    fn a_game_shows_its_own_choice_and_a_removed_one_is_gone() {
        let mut s = store("rule");
        s.v.insert("games".into(), serde_json::json!([{"name": "minecraft", "record": false, "folder": true}, {"name": "Rust"}]));
        let games = |s: &Store| s.games_page().2.into_iter().flat_map(|b| b.rows).filter(|r| r.kind == "game").map(|r| (r.key, r.on, r.on2)).collect::<Vec<_>>();
        assert_eq!(games(&s), [("Minecraft".to_string(), false, true), ("Rust".into(), true, true)]);
        s.v.insert("not_games".into(), serde_json::json!(["rust"]));
        assert_eq!(games(&s).len(), 1);
    }
}
