//! Rows of the Settings page that have a file of their own: Echo with administrator rights (Windows), the replay buffer.
use super::*;

impl Store {
    /// Settings > App Settings: run as administrator, always or only once a game needs it (adminrun.rs)
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(super) fn admin_rows(&self) -> Vec<R> {
        let always = self.sw("run_as_admin", "Run as administrator", "Your Echo keys only work in a game that runs as administrator if Echo does too. Windows asks when Echo restarts for it, but not when it starts with Windows.");
        let mut needed = self.sw(
            "auto_elevate",
            "Restart as administrator when needed",
            "Echo can't hear your keys in a game that runs as administrator. When you play one, Echo restarts with admin rights and stays in the tray. Windows asks first. The minutes before the restart can't be saved.",
        );
        needed.dep = self.b("run_as_admin");
        needed.why = if needed.dep { "Run as administrator is on".into() } else { String::new() };
        vec![always, needed]
    }

    /// Settings > Quality: another monitor in its own file next to each clip and recording. Only with two of them, or once it's picked
    pub(super) fn second_monitor_row(&self) -> Option<R> {
        let list = crate::monlist::second(&self.monitors, &self.s("monitor"), &self.s("second_monitor"));
        (list.len() > 1 && echo_core::recorder::second::possible()).then(|| self.sel(
            "second_monitor",
            "Second monitor",
            "Each clip and recording gets a second file with this monitor, in 1080p and 30 fps at most. Uses more of your graphics card and storage. The second file is never uploaded by itself.",
            list.iter().map(|(id, name)| opt(id, name)).collect(),
        ))
    }

    /// Settings > Games "What Echo records" (the setup asks it too). With the buffer in memory nothing is written to the
    /// drive all the time, so those words go.
    pub(super) fn rec_when_opts(&self) -> Vec<(String, String, String)> {
        let memory = self.s("buffer_in") == "memory";
        let say = |drive: &'static str, mem: &'static str| if memory { mem } else { drive };
        let mut all = say(
            "Always ready to clip. Your desktop is recorded too, and Echo writes to your drive the whole time.",
            "Always ready to clip. Your desktop is recorded too.",
        ).to_string();
        // the other way, and what it costs: nobody should be surprised by Echo's memory after picking it
        let (_, size, room) = self.buffer_size();
        if room && !memory {
            all = crate::i18n::tr_all(&[all, " ".into(), format!("Memory instead of the drive is under Settings › Quality. Echo then uses about {size} more RAM.")]);
        }
        vec![
            opth("all", "Desktop + games", &all),
            opth("calls", "Games + voice calls", say(
                "Only while a game is open or you're in a voice call (Discord, TeamSpeak, Teams, WhatsApp…). The desktop alone isn't recorded, and less is written to your drive.",
                "Only while a game is open or you're in a voice call (Discord, TeamSpeak, Teams, WhatsApp…). The desktop alone isn't recorded.",
            )),
            opth("games", "Games only", say(
                "Only while a game is open, so less is written to your drive. Starts a few seconds after the game appears.",
                "Only while a game is open. Starts a few seconds after the game appears.",
            )),
        ]
    }

    /// The replay buffer for the longest clip key: its seconds, its size in words, and whether this PC has the memory for it.
    /// The size goes by the average on Windows (smart bitrate) and by the full bitrate on Linux, like the size of a clip; the
    /// memory has to be enough for the highest bitrate.
    fn buffer_size(&self) -> (u32, String, bool) {
        let secs = self.longest() as u32;
        let (mbps, tracks, codec) = (self.n("bitrate_mbps"), if self.b("app_tracks") { 7 } else { 3 }, self.s("codec"));
        let need = echo_core::diskcheck::buffer_need(secs, mbps as u32, tracks, &codec);
        let room = echo_core::recorder::membuf::ram().is_some_and(|(total, _)| echo_core::recorder::membuf::fits(need, total));
        let size = if room { echo_core::diskcheck::buffer_size(secs, mbps * self.smart_pct(), tracks, &codec) } else { need };
        (secs, format!("{:.1} GB", (size as f64 / 1e9).max(0.1)), room)
    }

    /// Settings > Quality "Keep the replay buffer in" (22 Dec 2026): the drive, or memory with the size it takes for the
    /// longest clip key. A PC without the room for it sees why it can't pick memory.
    pub(super) fn buffer_row(&self) -> R {
        let (secs, size, room) = self.buffer_size();
        let len = crate::library::fmt_len(secs as u64);
        let mut r = self.seg("buffer_in", "Keep the replay buffer in", vec![
            opth("drive", "Drive", "Echo writes to your drive while it records and deletes what's too old for a clip."),
            opth("memory", "Memory", "Writes to your drive only when you save a clip."),
        ]);
        if room {
            r.sub = crate::i18n::tr_all(&[r.sub.clone(), " ".into(), format!("With Memory, Echo uses about {size} more RAM while it records, at this quality and for your longest clip key ({len}).")]);
        } else {
            r.value = "drive".into();
            r.dep = true;
            r.why = format!("This PC doesn't have the {size} of memory it needs to spare");
        }
        r
    }

    /// Under it: which drive. Not with Memory
    pub(super) fn buffer_drive_row(&self) -> Option<R> {
        if self.s("buffer_in") == "memory" && self.buffer_size().2 {
            return None;
        }
        let dir = self.s("buffer_dir");
        let sub = if dir.is_empty() {
            crate::i18n::tr("On your system drive. Choose a folder on another drive to spare it the writing.")
        } else if echo_core::bufplace::missed().is_some() {
            crate::i18n::tr_all(&[dir.clone(), " · ".into(), "Can't be used right now, so the buffer is in its usual folder.".into()])
        } else {
            dir.clone()
        };
        let mut r = self.button("Drive for the replay buffer", &sub, "Choose…", "pickbuffer");
        if !dir.is_empty() {
            (r.btn2, r.act2) = ("Reset".into(), "bufferreset".into());
        }
        Some(r)
    }

    /// The setup's Auto-clips step: a switch per game (autopick.rs)
    pub(super) fn auto_pick_rows(&self) -> Vec<R> {
        let all = self.b("auto_clips");
        let mut rows: Vec<R> = crate::autopick::offered()
            .map(|s| {
                let on = all && self.b(s.key);
                R { key: format!("{}{}", crate::autopick::PRE, s.key), icon: game_icon_file(s.name), on, ..self.sw(s.key, s.name, &source_sub(s, on)) }
            })
            .collect();
        rows.push(R { kind: "qnote", sub: "You can choose which moments are saved, and how long the clips are, in Settings › Auto-clips.".into(), ..Default::default() });
        rows
    }

    /// The setup's Microphone step: game sound and mic together, only the problems in red, or one green line. The Flatpak records only
    /// once the setup is done (one question of the desktop at a time), there the test would say "Not recording".
    pub(super) fn sound_test_row(&self) -> Option<R> {
        #[cfg(target_os = "linux")]
        if echo_core::linuxutil::in_flatpak() && !echo_core::linuxutil::flatpak_may_record() {
            return None;
        }
        let mut test = self.button("Self-test", "A short check that game sound and your mic get recorded.", "Run self-test", "selftest");
        self_test_row(&mut test, true);
        Some(test)
    }
}

/// what stands under a game of the auto-clips: how Echo finds out, and before it what is missing or going on once it's switched on
pub(super) fn source_sub(s: &crate::autoclip::Source, on: bool) -> String {
    let st = if on { crate::autoclip::status(s.src) } else { String::new() };
    if st.is_empty() { crate::i18n::tr(s.sub) } else { format!("{} · {}", crate::i18n::tr(&st), crate::i18n::tr(s.sub)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// memory costs RAM: the size stands at the choice itself, and next to "writes to your drive" (the setup and Settings > Games)
    #[test]
    fn the_buffer_in_memory_says_how_much_ram_it_takes() {
        let mut s = store();
        let (_, size, room) = s.buffer_size();
        assert!(size.ends_with(" GB") && size != "0.0 GB", "{size}");
        let said = format!("about {size} more RAM");
        let all = |s: &Store| s.rec_when_opts()[0].2.clone();
        assert_eq!((s.buffer_row().sub.contains(&said), all(&s).contains(&said)), (room, room));
        s.v.insert("buffer_in".into(), Value::String("memory".into()));
        assert_eq!((s.buffer_row().sub.contains(&said), all(&s).contains("drive")), (room, false));
    }

    #[test]
    fn the_drive_stands_under_the_choice_and_only_for_a_drive() {
        let mut s = store();
        let r = s.buffer_drive_row().unwrap();
        assert!(r.sub.starts_with("On your system drive") && r.btn2.is_empty());
        s.v.insert("buffer_dir".into(), Value::String("/mnt/games".into()));
        let r = s.buffer_drive_row().unwrap();
        assert_eq!((r.sub.as_str(), r.act2.as_str()), ("/mnt/games", "bufferreset"));
        s.v.insert("buffer_in".into(), Value::String("memory".into()));
        assert_eq!(s.buffer_drive_row().is_none(), s.buffer_size().2);
    }

    fn store() -> Store {
        let file = std::env::temp_dir().join(format!("echo-rows-test-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let Value::Object(v) = defaults() else { panic!() };
        Store { file, v, found: false, listening: String::new(), sec: "app".into(), query: String::new(), games: vec![], usage: vec![], total: 0, monitors: vec![], mics: vec![], mic_test: String::new(), voice_test: String::new(), mic_default: String::new(), outs: Default::default() }
    }

    #[test]
    fn restart_when_needed_is_off_and_gives_way_to_always() {
        let mut s = store();
        let r = s.admin_rows();
        assert_eq!((r[1].key.as_str(), r[1].on, r[1].dep), ("auto_elevate", false, false));
        s.v.insert("run_as_admin".into(), Value::Bool(true));
        let r = s.admin_rows();
        assert!(r[0].on && r[1].dep && !r[1].why.is_empty(), "nothing to restart for when Echo always has the rights");
    }
}
