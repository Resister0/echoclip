//! "Start with your PC": on for somebody new, unless they turn it off in the setup. Until 23 Dec 2026 it was off, and after a
//! restart the save key did nothing until Echo was opened by hand. Only new installs: whoever finished the setup before keeps
//! what they have. Nothing is written until the setup closes, so a setup that was left halfway adds nothing to the PC.
use serde_json::{Map, Value};

pub const KEY: &str = "start_with_windows";
/// the switch was pressed (the recorder's own save writes every setting, so KEY being there says nothing)
pub const PICKED: &str = "autostart_picked";

/// what the setup shows, on a settings file that was just read
pub fn offer(v: &mut Map<String, Value>) {
    let is = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    if !is("setup_done") && !is(PICKED) {
        v.insert(KEY.into(), Value::Bool(true));
    }
}

pub const MIN: &str = "start_minimized";
/// 1 = "Start minimized" decides alone (since 24 Dec 2026)
pub const MIN_V: &str = "min_v";
/// Close to tray used to hide a start with the PC as well, while "Start minimized" showed off and changed nothing. Whoever's Echo
/// stayed out of sight gets the switch on, once. Settings::load in echo-core does the same; here too, so a page read before it is right.
pub fn own_switch(v: &mut Map<String, Value>) {
    if v.get(MIN_V).and_then(Value::as_u64).unwrap_or(0) < 1 {
        let is = |k: &str, unset: bool| v.get(k).and_then(Value::as_bool).unwrap_or(unset);
        let on = is(MIN, false) || is("close_to_tray", true);
        v.insert(MIN.into(), Value::Bool(on));
        v.insert(MIN_V.into(), Value::from(1));
    }
}

/// what the setup says when it closes before its step was looked at
pub const SAID: &str = "Echo starts with your PC from now on. You can turn that off in Settings > App Settings.";
pub fn unseen(steps: &[String], reached: i32, on: bool) -> bool {
    on && steps.iter().position(|s| s == "Start with PC").is_some_and(|at| reached < at as i32)
}

/// Windows has a list of its own (Task Manager > Startup apps). Turned off there, the entry is kept but never run, and Echo's switch still
/// said on. Echo leaves that list alone: a "no" given there counts.
const SUB: &str = "Echo starts when you sign in and is ready to clip";
const BLOCKED: &str = "Windows has Echo turned off in its own list. Turn it on in Task Manager > Startup apps.";
pub fn sub(blocked: bool) -> &'static str {
    if blocked { BLOCKED } else { SUB }
}
/// Windows' note about one entry: the first byte is even for on (2, 6) and odd for off (3, 7), with the time after it
#[cfg(any(windows, test))]
fn says_off(note: &[u8]) -> bool {
    note.first().is_some_and(|b| b & 1 == 1)
}
#[cfg(not(windows))]
pub fn blocked() -> bool {
    false
}
#[cfg(windows)]
pub fn blocked() -> bool {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY};
    let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (key, name) = (w(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"), w("Echo"));
    let mut buf = [0u8; 64];
    let mut size = buf.len() as u32;
    // SAFETY: NUL-terminated key and value names; size tells Windows the buffer's length in bytes.
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_BINARY, std::ptr::null_mut(), buf.as_mut_ptr() as *mut _, &mut size) };
    r == 0 && says_off(&buf[..(size as usize).min(buf.len())])
}

/// Does this start stay out of sight? `wants` = Start minimized is on. On Linux also before the panel's tray
/// is there, and on desktops without one: Echo opened its whole window at every sign-in. Opening Echo again shows it.
pub fn hidden(tray: bool, forced: bool, signed_in: bool, wants: bool, linux: bool) -> bool {
    tray && (forced || signed_in && wants) || linux && signed_in && wants
}

#[cfg(test)]
mod tests {
    use super::*;
    fn after(json: Value) -> Option<bool> {
        let Value::Object(mut v) = json else { panic!() };
        offer(&mut v);
        v.get(KEY).and_then(Value::as_bool)
    }

    #[test]
    fn only_somebody_new_gets_it() {
        use serde_json::json;
        assert_eq!(after(json!({})), Some(true));
        assert_eq!(after(json!({"start_with_windows": false, "fps": 60})), Some(true), "the recorder saved its settings before the setup ended");
        assert_eq!(after(json!({"start_with_windows": false, "autostart_picked": true})), Some(false), "turned off in the setup");
        assert_eq!(after(json!({"start_with_windows": false, "setup_done": true})), Some(false), "had Echo before");
        assert_eq!(after(json!({"setup_done": true})), None);
        assert_eq!(after(json!({"start_with_windows": true, "setup_done": true})), Some(true));
    }

    #[test]
    fn start_minimized_decides_alone_and_nobodys_start_changes() {
        use serde_json::json;
        let after = |json: Value| {
            let Value::Object(mut v) = json else { panic!() };
            own_switch(&mut v);
            v[MIN].as_bool().unwrap()
        };
        // before: hidden when one of the two was on
        for (min, tray) in [(false, true), (true, false), (true, true), (false, false)] {
            assert_eq!(after(json!({"start_minimized": min, "close_to_tray": tray})), min || tray, "{min} {tray}");
        }
        assert!(after(json!({"fps": 60})), "an old file without the two: closing to the tray was on");
        assert!(!after(json!({"start_minimized": false, "close_to_tray": true, "min_v": 1})), "turned off since");
    }

    #[test]
    fn windows_own_list_is_read_right() {
        assert!(says_off(&[3, 0, 0, 0, 9]) && says_off(&[7]));
        assert!(!says_off(&[2, 0, 0, 0]) && !says_off(&[6]) && !says_off(&[]));
        assert_ne!(sub(true), sub(false));
    }

    #[test]
    fn skipping_the_setup_says_it() {
        let s = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let steps = s(&["Language", "Save key", "Start with PC", "Microphone"]);
        assert!(unseen(&steps, 0, true) && unseen(&steps, 1, true));
        assert!(!unseen(&steps, 2, true) && !unseen(&steps, 0, false) && !unseen(&s(&["Language"]), 0, true));
    }

    #[test]
    fn a_start_with_the_pc_stays_out_of_sight() {
        assert!(hidden(true, false, true, true, false) && hidden(true, true, false, false, false));
        assert!(hidden(false, false, true, true, true), "Linux, the panel isn't there yet or has no tray");
        assert!(!hidden(false, false, true, true, false), "Windows without a tray icon: nothing else could open it");
        assert!(!hidden(true, false, false, true, true), "opened by hand");
        assert!(!hidden(true, false, true, false, true), "wants the window");
        assert!(!hidden(false, true, false, true, true), "restarted for an update without a tray: the window");
    }
}
