//! Settings, the pages about Echo itself: Appearance, Notifications, App Settings, Help. Which pages there are: `NAV` in settings_order.rs.
use super::order::{bx, dim, gone, Page};
use super::*;

impl Store {
    pub(super) fn appearance_page(&self) -> Page {
        // names in their own language, never translated; Change opens the same list as the setup
        let cur = crate::i18n::current();
        let name = crate::i18n::LANGS.iter().find(|(c, _)| *c == cur).map(|(_, n)| *n).unwrap_or("English");
        let lang = R { kind: "button", label: "Language".into(), vtext: name.into(), btn: "Change".into(), act: "langpick".into(), ..Default::default() };
        // Echo's size on top of the system's scale - uiscale.rs, native_ui.json
        let size = R {
            kind: "seg",
            key: "ui_scale".into(),
            label: "Size of Echo".into(),
            sub: crate::uiscale::hint(),
            value: crate::uiscale::pick(),
            opts: crate::uiscale::PICKS.iter().map(|(v, l)| opt(v, l)).collect(),
            col: true,
            ..Default::default()
        };
        // lib_fx.rs, kept per PC in native_ui.json
        let (fx, still) = crate::lib_fx::state();
        let effect = R {
            kind: "selectchk",
            key: "bgfx".into(),
            key2: "bgfx_still".into(),
            label: "Background effect".into(),
            sub: "Pauses while another window is in front. Not in the player and the editor.".into(),
            value: fx,
            on2: still,
            opts: vec![opt("", "Off"), opt("snow", "Snow"), opt("stars", "Stars"), opt("fireflies", "Fireflies"), opt("embers", "Embers"), opt("leaves", "Leaves"), opt("rain", "Rain"), opt("confetti", "Confetti")],
            ..Default::default()
        };
        let moves = R { kind: "seg", key: "motion".into(), label: "Animations".into(), sub: crate::motion::hint(), value: crate::motion::pick(), opts: crate::motion::PICKS.iter().map(|(v, l)| opt(v, l)).collect(), col: true, ..Default::default() };

        let mut theme = vec![R { kind: "themes", ..Default::default() }];
        if self.s("theme") == "custom" {
            theme.push(R {
                kind: "colors",
                label: "Your own colours".into(),
                sub: "Echo works the rest out from these. Dark backgrounds are easiest to read. Double-click the round preview in the picker and the colour goes through the rainbow.".into(),
                opts: ["theme_accent", "theme_bg", "theme_hi"].map(|k| opt(k, &self.s(k))).to_vec(),
                btn: "Reset".into(),
                act: "themereset".into(),
                ..Default::default()
            });
        }
        let cols = R { sub: crate::rowfit::hint(&self.s("lib_cols")), ..self.seg("lib_cols", "Clips per row", ["2", "3", "4", "5", "6"].map(|n| (n.into(), n.into(), String::new())).to_vec()) };
        let library = vec![
            cols,
            self.sw("hover_play", "Play clips under the mouse", "Without sound."),
            self.sw("on_this_day", "\"On this day\"", "A clip from the same date in an earlier year, above your library."),
        ];
        ("Appearance".into(), String::new(), vec![bx("", vec![lang, size, effect, moves]), bx("Theme", theme), bx("Library", library)], String::new())
    }

    pub(super) fn notify_page(&self) -> Page {
        let (popup, auto) = (self.b("show_overlay"), self.b("auto_clips"));
        let show = vec![
            self.sw("show_overlay", "In-game popup", if cfg!(windows) { "Show a small \"Clip saved\" over borderless and windowed games. In full screen you only hear the sound." } else { "Show a small \"Clip saved\" over borderless and windowed games." }),
            gone(dim(self.sel("auto_popup", "Popup for auto-clips", "", vec![opt("on", "Every time"), opt("limit", "Only when it stops saving"), opt("off", "Never")]), !popup, "In-game popup is off"), !auto, "Auto-clips are off"),
        ];
        let files = self.v.get("sound_files").and_then(|x| x.as_object()).cloned().unwrap_or_default();
        // a sound: which one it is (the built-in one, or a .wav of your own), hear it, on or off
        let snd = |key: &str, label: &str, sub: &str, ev: &str| {
            let own = files.get(ev).and_then(|f| f.as_str()).filter(|f| !f.is_empty()).map(|f| f.rsplit(['\\', '/']).next().unwrap_or(f).to_string());
            let mut opts = vec![opt("", if ev == "auto" { "Its own sound" } else { "Built-in" })];
            if ev == "auto" {
                opts.push(opt("saved", "Same as my clips"));
            }
            opts.extend(own.iter().map(|f| opt("own", f)));
            opts.push(opt("pick", "Choose a .wav…"));
            let same = ev == "auto" && self.s("auto_sound") == "saved";
            R {
                kind: "sound",
                key: key.into(),
                key2: format!("snd:{ev}"),
                label: label.into(),
                sub: sub.into(),
                on: if ev == "auto" { self.s("auto_sound") != "off" } else { self.b(key) },
                value: if same { "saved" } else if own.is_some() { "own" } else { "" }.into(),
                opts,
                act: format!("sound:{ev}"),
                ..Default::default()
            }
        };
        const OFF: &str = "Auto-clips are off";
        let sounds = vec![
            self.pct_slider("sound_volume", "Volume", "Doesn't change your own .wav files.", 1.0, None),
            snd("sound_on_save", "Clip saved", "", "saved"),
            gone(snd("auto_sound_on", "Auto-clip saved", "Also when a moment is only marked.", "auto"), !auto, OFF),
            gone(self.pct_slider("auto_volume", "Volume for auto-clips", "", 1.0, None), !auto || self.s("auto_sound") == "off", if auto { "The sound is off" } else { OFF }),
            snd("sound_on_shot", "Screenshot", "", "shot"),
            snd("sound_on_mark", "Bookmark", "Also when a recording starts or stops.", "mark"),
            snd("sound_on_fail", "Saving failed", "", "failed"),
            snd("sound_on_stop", "Recorder stopped", "Only when it stops by itself. Echo then tries to start it again.", "stopped"),
        ];
        ("Notifications".into(), "What you see and hear when Echo saves something.".into(), vec![bx("Popup", show), bx("Sounds", sounds)], String::new())
    }

    /// what a pick in a sound's list does: the button's action it stands for ("" = nothing more)
    pub fn sound_pick(&mut self, key: &str, val: &str) -> Option<String> {
        let ev = key.strip_prefix("snd:")?;
        if ev == "auto" {
            let _ = self.set("auto_sound", if val == "saved" { "saved" } else { "auto" });
        }
        Some(match val {
            "pick" => format!("soundpick:{ev}"),
            "" => format!("soundreset:{ev}"),
            _ => String::new(),
        })
    }

    pub(super) fn app_page(&self) -> Page {
        let mut min = self.sw("start_minimized", "Start minimized", "Stay in the tray when Echo starts with your PC. Opening it yourself always shows the window.");
        min = dim(min, !self.b("start_with_windows"), if cfg!(windows) { "Start with Windows is off" } else { "Start with your PC is off" });
        let start = vec![
            self.sw("start_with_windows", if cfg!(windows) { "Start with Windows" } else { "Start with your PC" }, crate::pcstart::sub(self.b("start_with_windows") && !self.b("run_as_admin") && crate::pcstart::blocked())),
            min,
            self.sw("close_to_tray", "Close to tray", "X hides Echo and recording goes on. To quit, use the tray icon."),
            R { kind: "switch", key: "open_maximized".into(), label: "Open maximized".into(), on: crate::winopen::enabled(), ..Default::default() }, // winopen.rs, native_ui.json
        ];
        #[cfg(windows)]
        let start = [start, self.admin_rows()].concat();

        // the version line says which channel, the row below changes it: from the file, not this page's copy, because the update
        // check may have moved a Dev tester back to Stable
        let (state, btn) = crate::setup::upd_state();
        let (ch, _) = crate::setup::channel();
        let ch = ch.as_str();
        let ver = if ch == "stable" { format!("Echo {}", crate::lib_set::app_version()) } else { format!("Echo {} · {}", crate::lib_set::app_version(), crate::setup::channel_label(ch)) };
        let mut upd = vec![self.button(&ver, &state, &btn, "updates")];
        // only where Echo can replace itself; lives in native_ui.json (autoupd.rs)
        if crate::setup::can_self_update() {
            upd.push(R {
                kind: "switch",
                key: "auto_update".into(),
                label: "Update by itself".into(),
                sub: "Install a new version a few hours after it's out, while Echo is in the tray and no game, call or recording is running. Echo restarts for it.".into(),
                on: crate::autoupd::enabled(),
                ..Default::default()
            });
        }
        upd.push(self.button(
            "Update channel",
            match ch {
                "beta" => "Beta gets new versions a little earlier than everyone else.",
                "dev" => "Dev gets test builds for testers. They can be less stable.",
                _ => "Stable is the normal Echo everyone gets.",
            },
            crate::setup::channel_label(ch),
            "channel",
        ));

        let model = self.sel("caption_model", "Speech model", "Runs on your PC. Echo downloads it the first time you use Captions.", vec![opt("base", "Fast (~150 MB)"), opt("small", "Accurate (~470 MB)")]);
        // lives in native_ui.json (perf.rs); the privacy page has the whole list
        let perf = R {
            kind: "switch",
            key: "send_perf".into(),
            label: "Send anonymous performance numbers".into(),
            sub: "CPU and memory use, PC model names, recording settings, how many clips were saved, whether Community and Start with your PC are on, and a random install number. If something serious fails, a short error without file names.".into(),
            on: crate::perf::enabled(),
            btn: "Privacy page".into(),
            act: "privacypage".into(),
            ..Default::default()
        };
        (
            "App Settings".into(),
            String::new(),
            vec![bx("Starting and closing", start), bx("Updates", upd), bx("Captions in the editor", vec![model, self.caption_lang()]), bx("Privacy", vec![perf])],
            String::new(),
        )
    }

    pub(super) fn help_page(&self) -> Page {
        // the results come under the row, no dialog
        let mut test = self.button("Self-test", "Echo records 6 seconds and checks the picture and every sound track. Play some sound and say something meanwhile.", "Run self-test", "selftest");
        self_test_row(&mut test, false);
        let mut wrong = vec![
            test,
            self.button("Echo's log", "Get a private link for the person helping you, gone after 14 days. It has Echo's log, its settings, your PC's parts and the names of clips and folders, but no passwords, keys or email addresses.", "Send log", "sendlog"),
            self.button("Recorder", "", "Restart", "restartrec"),
        ];
        if cfg!(windows) {
            // "Running…" + the progress line, then "✓ result" / "✗ error" under the text
            let (running, line) = crate::lib_set::fps_state();
            let desc = "What recording costs in your game. Open the game, click Start and allow the Windows prompt. Then switch to the game within 15 s and play normally for about a minute.";
            wrong.push(self.button("FPS test", &if line.is_empty() { desc.to_string() } else { format!("{desc}\n{line}") }, if running { "Running…" } else { "Start" }, "fpstest"));
        }
        wrong.push(self.sw("play_cpu", "Play clips without the graphics card", "For coloured noise or stripes in the player. Uses more of your processor."));

        let first = vec![
            self.button("Tour", "The most useful buttons, one by one.", "Show me around", "tour"),
            self.button("Setup", "The questions from the first start.", "Show again", "welcome"),
        ];
        // share links and profiles are content others see: their rules + how to report, from the app (Store policy 11.12)
        let mut rules = self.button("Rules for shared clips", "Every shared clip, profile and comment has a Report link on its page.", "Guidelines", "guidelines");
        (rules.btn2, rules.act2) = ("Terms".into(), "terms".into());
        let talk = vec![
            self.button("Problem or idea?", "Your message goes straight to the person who makes Echo.", "Send feedback", "feedback"),
            self.button("Discord", "Help, clips and news about Echo.", "Join the Discord", "discord"),
            self.button("Changelog", "Every change since the first version.", "Open", "changelog"),
            rules,
        ];
        let file = format!("{}{}", self.file.display(), if self.found { String::new() } else { crate::i18n::tr(" (made when you first change a setting)") });
        (
            "Help".into(),
            String::new(),
            vec![bx("Something wrong?", wrong), bx("Getting started", first), bx("Contact and rules", talk)],
            // one part only: a text with an empty part has no translation
            format!("Settings file: {file}"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::order::tests::store;
    use super::*;

    #[test]
    fn a_sound_of_ones_own_stands_in_its_list_by_name() {
        let mut s = store("wav");
        let row = |s: &Store, k: &str| s.notify_page().2.into_iter().flat_map(|b| b.rows).find(|r| r.key == k).unwrap_or_default();
        assert_eq!(row(&s, "sound_on_save").value, "");
        s.v.insert("sound_files".into(), serde_json::json!({"saved": "C:\\Sounds\\ding.wav"}));
        let r = row(&s, "sound_on_save");
        assert!(r.value == "own" && r.opts.iter().any(|o| o.0 == "own" && o.1 == "ding.wav"));
    }

    #[test]
    fn what_belongs_to_auto_clips_is_there_only_with_them() {
        let mut s = store("auto");
        let gone = |s: &Store| s.notify_page().2.into_iter().flat_map(|b| b.rows).filter(|r| r.gone).count();
        s.v.insert("auto_clips".into(), Value::Bool(false));
        assert_eq!(gone(&s), 3);
        s.v.insert("auto_clips".into(), Value::Bool(true));
        assert_eq!(gone(&s), 0);
        s.v.insert("auto_sound".into(), "off".into());
        assert_eq!(gone(&s), 1); // its volume
    }
}
