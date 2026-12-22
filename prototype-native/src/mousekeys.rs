//! Mouse buttons as hotkeys, the Settings side (10 Dec 2026): the middle button and the two side buttons
//! are saved like keys - "Mouse3", "Mouse4" (back), "Mouse5" (forward), with modifiers ("Control+Mouse4"). The
//! recorder side listens for them in echo_core's hotkey.rs (Windows) / hotkey_linux.rs (evdev); the window's mouse
//! button reaches the listening key button in lib_set::mouse_to_settings.
use slint::winit_030::winit::event::MouseButton;

/// the saved name of a mouse button Echo can use (left / right never: they click)
pub fn button_name(b: MouseButton) -> Option<&'static str> {
    match b {
        MouseButton::Middle => Some("Mouse3"),
        MouseButton::Back => Some("Mouse4"),
        MouseButton::Forward => Some("Mouse5"),
        _ => None,
    }
}

/// settings::combo: the key text is a mouse button's name (lib_set::mouse_to_settings sent it)
pub fn name(text: &str) -> Option<String> {
    matches!(text, "Mouse3" | "Mouse4" | "Mouse5").then(|| text.to_string())
}

/// settings::key_parts: a mouse button shown as "Mouse 4" in the user's language
pub fn label(part: &str) -> Option<String> {
    let n = part.strip_prefix("Mouse")?;
    Some(format!("{} {n}", crate::i18n::tr("Mouse")))
}

/// the message after a key was picked: on Linux without the input group the desktop's shortcut service only binds
/// keyboard keys, so a mouse button is said to need that group
pub fn note(combo: &str, msg: Option<String>) -> Option<String> {
    #[cfg(target_os = "linux")]
    if combo.contains("Mouse") && echo_core::hotkey::kde_keys().is_some() && !echo_core::hotkey::mouse_read() {
        return Some(crate::i18n::tr("Mouse buttons need Echo to read your input devices: add yourself to the input group, then sign out and in again"));
    }
    let _ = combo;
    msg
}

/// this button, with the keys held now, is one of Echo's hotkeys
pub fn echos_own(b: MouseButton) -> bool {
    let (c, al, sh, su) = crate::ownkeys::mods();
    let (Some(k), Some(r)) = (button_name(b).and_then(|n| crate::settings::combo(n, c, al, sh, su, true)), crate::rec_core::rec()) else { return false };
    serde_json::to_value(r.settings()).is_ok_and(|v| is_hotkey(&v, &k))
}

/// the button is one of Echo's hotkeys: it saves a clip then, and doesn't go a page back too
pub fn is_hotkey(settings: &serde_json::Value, combo: &str) -> bool {
    match settings {
        serde_json::Value::String(s) => s == combo,
        serde_json::Value::Array(x) => x.iter().any(|v| is_hotkey(v, combo)),
        serde_json::Value::Object(o) => o.values().any(|v| is_hotkey(v, combo)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use crate::settings::{combo, key_parts};

    #[test]
    fn a_button_that_saves_clips_does_not_turn_pages() {
        let s = serde_json::json!({ "hotkeys": [{ "keys": "Control+Mouse4", "seconds": 30 }], "ptt": "Mouse5" });
        assert!(super::is_hotkey(&s, "Control+Mouse4") && super::is_hotkey(&s, "Mouse5"));
        assert!(!super::is_hotkey(&s, "Mouse4"));
    }

    // a mouse button pressed while a key button listens is saved like a key, with its modifiers
    #[test]
    fn mouse_buttons_are_keys() {
        assert_eq!(combo("Mouse4", true, false, false, false, false).as_deref(), Some("Control+Mouse4"));
        assert_eq!(combo("Mouse5", false, false, false, false, true).as_deref(), Some("Mouse5"));
        assert_eq!(key_parts("Alt+Mouse5"), vec!["Alt".to_string(), "Mouse 5".to_string()]);
        assert_eq!(super::button_name(slint::winit_030::winit::event::MouseButton::Left), None);
    }
}
