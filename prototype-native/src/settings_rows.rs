//! Rows of the Settings page that have a file of their own: Echo with administrator rights (Windows), Echo Clip It.
use super::*;

impl Store {
    /// Settings > App: run as administrator, always or only once a game needs it (adminrun.rs)
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(super) fn admin_rows(&self) -> Vec<R> {
        let always = self.sw("run_as_admin", "Run as administrator", "For games that run as administrator: without it your keys don't reach them. Windows asks once; starting with Windows then needs no question.");
        let mut needed = self.sw(
            "auto_elevate",
            "Restart as administrator when needed",
            "A game that runs as administrator hides its keys from Echo. Echo then restarts itself with admin rights (Windows asks once) and stays in the tray. The minutes before the restart can't be saved.",
        );
        needed.dep = self.b("run_as_admin");
        needed.why = if needed.dep { "Run as administrator is on".into() } else { String::new() };
        vec![always, needed]
    }

    /// Settings > Capture Hotkeys > Voice: the switch and its test (voicetest.rs), which says here what Echo heard
    pub(super) fn voice_rows(&self) -> Vec<R> {
        let on = self.sw(
            "voice_clip",
            "Echo Clip It",
            "Say \"Echo clip it\" or \"Echo clip that\" in your mic and Echo saves a clip, like pressing your clip key. Works in the background (VR, or when every key is taken), even while your voice isn't recorded in clips (mic muted or off). The first time, Echo downloads a small speech model (~45 MB). It uses a little processor time while you talk.",
        );
        let mut test = self.button("Echo Clip It test", "Say \"Echo clip it\" or \"Echo clip that\" during the 5 seconds. Nothing is saved.", "Test voice", "voicetest");
        if !self.voice_test.is_empty() { test.sub = self.voice_test.clone(); }
        vec![on, test]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn echo_clip_it_is_off_and_the_test_says_what_it_heard() {
        let mut s = store();
        assert!(!s.voice_rows()[0].on);
        s.voice_test = "× Heard nothing".into();
        assert_eq!(s.voice_rows()[1].sub.as_str(), "× Heard nothing");
    }
}
