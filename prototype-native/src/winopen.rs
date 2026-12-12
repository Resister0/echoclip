//! 11 Dec 2026: Settings > App Settings > "Open maximized" (on by default). Echo's window fills the screen each time it
//! opens (rec_core::open_maximized); a player on Discord wanted it as a normal window on a big screen. Off = Echo opens
//! as a window of its own size and leaves maximizing to you. Kept per PC in native_ui.json ("open_maximized": false),
//! like the size and the animations - settings.json is rewritten by the recorder, which drops keys it doesn't know.
use std::sync::atomic::{AtomicBool, Ordering};

static OFF: AtomicBool = AtomicBool::new(false);
static OFF_READ: std::sync::Once = std::sync::Once::new();

/// open the window maximized (true unless switched off)
pub fn enabled() -> bool {
    OFF_READ.call_once(|| OFF.store(off(&crate::lib_fx::ui_get("open_maximized")), Ordering::Relaxed));
    !OFF.load(Ordering::Relaxed)
}

/// only a stored false switches it off (no key = the default, on)
fn off(v: &serde_json::Value) -> bool {
    v.as_bool() == Some(false)
}

/// S.set hook (main.rs): true = it was ours
pub fn set(key: &str, val: &str) -> bool {
    if key != "open_maximized" {
        return false;
    }
    let on = val == "true";
    enabled(); // read the file first, so a later first read can't undo this
    OFF.store(!on, Ordering::Relaxed);
    crate::lib_fx::ui_set("open_maximized", if on { serde_json::Value::Null } else { serde_json::json!(false) });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// no key or anything but false = maximized; other settings' keys aren't taken (and nothing is written for them)
    #[test]
    fn open_maximized_switch() {
        assert!(!off(&serde_json::Value::Null));
        assert!(!off(&serde_json::json!(true)));
        assert!(off(&serde_json::json!(false)));
        assert!(!set("send_perf", "false"));
        assert!(!set("motion", "off"));
    }
}
