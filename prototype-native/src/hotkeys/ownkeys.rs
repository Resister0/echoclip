//! Windows: Echo's hotkeys (save keys, screenshot, bookmark, session, mic mute, Show / hide) while Echo's OWN
//! window has the keyboard. 13 Nov 2026 (2.0.9 test): pressed inside Echo, none of them did anything - the keyboard
//! hook (echo_core hotkey.rs) never fired while Echo was the foreground window, only outside it (the old Tauri Echo
//! had the same gap and sent such keys from its window: b54702b, hotkey::ui_press; the native port lost that path).
//! Now Echo's window sends every key press here too -> hotkey::ui_press, which finds the hotkey and runs it like the
//! hook does. If the hook sees the same press as well, ui_press's first_fire (0.4 s) keeps it to one.
use slint::winit_030::winit;

thread_local! {
    /// modifiers held now (winit's ModifiersChanged): ctrl, alt, shift, super
    static MODS: std::cell::Cell<(bool, bool, bool, bool)> = const { std::cell::Cell::new((false, false, false, false)) };
}

/// main.rs's winit hook: every window event (always lets it through)
pub fn winit_event(ev: &winit::event::WindowEvent) {
    use winit::event::{ElementState, WindowEvent};
    use winit::keyboard::PhysicalKey;
    match ev {
        WindowEvent::ModifiersChanged(m) => {
            let s = m.state();
            MODS.with(|x| x.set((s.control_key(), s.alt_key(), s.shift_key(), s.super_key())));
        }
        WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !event.repeat => {
            let PhysicalKey::Code(code) = event.physical_key else { return };
            let (ctrl, alt, shift, sup) = MODS.with(|x| x.get());
            // by the name Settings saves: on a German keyboard Alt+Y did nothing in Echo's window and Alt+Z saved the clip
            let key = placed(ev).map_or_else(|| format!("{code:?}"), |p| p.0);
            if let Some(keys) = combo(ctrl, alt, shift, sup, &key) {
                #[cfg(windows)]
                echo_core::hotkey::ui_press(&keys);
                #[cfg(not(windows))]
                let _ = keys;
            }
        }
        WindowEvent::Focused(false) => MODS.with(|x| x.set((false, false, false, false))),
        _ => {}
    }
}

/// the modifiers held now: ctrl, alt, shift, super
pub fn mods() -> (bool, bool, bool, bool) {
    MODS.with(|x| x.get())
}

/// Caps Lock pressed (not held down): the held modifiers (ctrl, alt, shift, super). 9 Dec 2026: Slint's winit
/// backend has no winit code for Caps Lock, so a FocusScope never gets it and Settings couldn't take it as a key (a
/// player's push-to-talk in a game is Caps Lock). lib_set::caps_to_settings hands it to the listening hotkey button.
pub fn caps_lock(ev: &winit::event::WindowEvent) -> Option<(bool, bool, bool, bool)> {
    use winit::event::{ElementState, WindowEvent};
    use winit::keyboard::{KeyCode, PhysicalKey};
    match ev {
        WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !event.repeat && event.physical_key == PhysicalKey::Code(KeyCode::CapsLock) => Some(MODS.with(|x| x.get())),
        _ => None,
    }
}

/// A numpad key pressed (not held down): its name ("NumpadMultiply", "Numpad7") and the held modifiers (ctrl, alt,
/// shift, super). 12 Dec 2026: Slint only passes on the character a key types, so Numpad * came to Settings as "*"
/// and was saved as Shift+8's key (Digit8) - the hotkey buttons get the numpad key from here instead
/// (lib_set::numpad_to_settings). Only the keys both hotkey backends know (hotkey.rs, hotkey_linux.rs).
pub fn numpad(ev: &winit::event::WindowEvent) -> Option<(String, (bool, bool, bool, bool))> {
    use winit::event::{ElementState, WindowEvent};
    use winit::keyboard::PhysicalKey;
    let WindowEvent::KeyboardInput { event, .. } = ev else { return None };
    let PhysicalKey::Code(code) = event.physical_key else { return None };
    if event.state != ElementState::Pressed || event.repeat {
        return None;
    }
    numpad_name(&format!("{code:?}")).map(|n| (n, MODS.with(|x| x.get())))
}

/// A key of the main block pressed (letters, digits, - = [ ] \\ ; ' ` , . /): the name Echo's key reader will match, and
/// the held modifiers. 16 Dec 2026 (bug hunt A3): Settings read the character a key types through a US table, so the
/// Danish Shift+8 "(" was saved as Shift+9 and AZERTY Alt+1 "&" as Alt+7. None = Settings' own text decides (as before).
pub fn placed(ev: &winit::event::WindowEvent) -> Option<(String, (bool, bool, bool, bool))> {
    use winit::event::{ElementState, WindowEvent};
    use winit::keyboard::PhysicalKey;
    let WindowEvent::KeyboardInput { event, .. } = ev else { return None };
    let PhysicalKey::Code(code) = event.physical_key else { return None };
    if event.state != ElementState::Pressed || event.repeat {
        return None;
    }
    #[cfg(windows)]
    let layout = {
        use winit::platform::scancode::PhysicalKeyExtScancode;
        event.physical_key.to_scancode().and_then(echo_core::hotkey::name_at)
    };
    #[cfg(not(windows))]
    let layout = None;
    #[cfg(windows)]
    let by_place = false;
    #[cfg(not(windows))]
    let by_place = echo_core::hotkey::by_place();
    pick(&format!("{code:?}"), layout, cfg!(windows), by_place).map(|n| (n, MODS.with(|x| x.get())))
}

/// the main block's keys, whose character depends on the keyboard layout
fn main_block(k: &str) -> bool {
    (k.len() == 4 && k.starts_with("Key"))
        || (k.len() == 6 && k.starts_with("Digit"))
        || matches!(k, "Minus" | "Equal" | "BracketLeft" | "BracketRight" | "Backslash" | "Semicolon" | "Quote" | "Backquote" | "Comma" | "Period" | "Slash")
}

/// `place` = the key's place (winit), `layout` = Windows' name for the key there in the layout in use. Windows' hook
/// matches the layout's key code; evdev matches the place; the KDE portal matches what the layout types, so there only
/// the digits are taken (by place: the US table got them wrong) and letters stay with Settings' text.
fn pick(place: &str, layout: Option<&str>, windows: bool, by_place: bool) -> Option<String> {
    if !main_block(place) {
        return None;
    }
    if windows {
        return layout.filter(|l| main_block(l)).map(String::from);
    }
    (by_place || place.starts_with("Digit")).then(|| place.to_string())
}

/// winit's key name -> the numpad key Echo saves, None for any other key
fn numpad_name(code: &str) -> Option<String> {
    let rest = code.strip_prefix("Numpad")?;
    let known = (rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit())
        || matches!(rest, "Multiply" | "Add" | "Subtract" | "Divide" | "Decimal" | "Enter");
    known.then(|| code.to_string())
}

/// "NumpadMultiply" -> "Num *", "Numpad7" -> "Num 7" (the key caps say which keyboard part)
pub fn numpad_label(k: &str) -> Option<String> {
    let rest = k.strip_prefix("Numpad")?;
    let sym = match rest {
        "Multiply" => "*",
        "Add" => "+",
        "Subtract" => "-",
        "Divide" => "/",
        "Decimal" => ".",
        "Enter" => "Enter",
        d if d.len() == 1 && d.as_bytes()[0].is_ascii_digit() => d,
        _ => return None,
    };
    Some(format!("Num {sym}"))
}

/// winit key + held modifiers -> the combo text Settings saves ("Alt+F12", "Control+Shift+KeyC"; settings.rs
/// combo). None for a modifier on its own.
fn combo(ctrl: bool, alt: bool, shift: bool, sup: bool, code: &str) -> Option<String> {
    if code.starts_with("Control") || code.starts_with("Alt") || code.starts_with("Shift") || code.starts_with("Super") || code.starts_with("Meta") {
        return None;
    }
    let mut parts: Vec<&str> = vec![];
    if ctrl {
        parts.push("Control");
    }
    if alt {
        parts.push("Alt");
    }
    if shift {
        parts.push("Shift");
    }
    if sup {
        parts.push("Super");
    }
    parts.push(code);
    Some(parts.join("+"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numpad_keys_keep_their_own_name() {
        assert_eq!(numpad_name("NumpadMultiply").as_deref(), Some("NumpadMultiply"));
        assert_eq!(numpad_name("Numpad7").as_deref(), Some("Numpad7"));
        assert_eq!(numpad_name("NumpadEnter").as_deref(), Some("NumpadEnter"));
        // a numpad key the hotkeys can't bind, and the main keyboard's 8
        assert_eq!(numpad_name("NumpadEqual"), None);
        assert_eq!(numpad_name("Digit8"), None);
    }

    #[test]
    fn shift_8_on_a_danish_layout_is_digit8() {
        // Linux, evdev and the portal: the place; Windows: the layout's key code there (VK_8)
        assert_eq!(pick("Digit8", None, false, true).as_deref(), Some("Digit8"));
        assert_eq!(pick("Digit8", None, false, false).as_deref(), Some("Digit8"));
        assert_eq!(pick("Digit8", Some("Digit8"), true, false).as_deref(), Some("Digit8"));
        // and Settings takes the name as it is
        assert_eq!(crate::settings::combo("Digit8", false, false, true, false, false).as_deref(), Some("Shift+Digit8"));
        // AZERTY: the key labelled A sits where QWERTY has Q
        assert_eq!(pick("KeyQ", Some("KeyA"), true, false).as_deref(), Some("KeyA"), "Windows: VK_A");
        assert_eq!(pick("KeyQ", None, false, true).as_deref(), Some("KeyQ"), "evdev: the place");
        assert_eq!(pick("KeyQ", None, false, false), None, "the portal: what it types, Settings' text");
        // pressed in Echo's window on a German keyboard: the key labelled Z, as Settings saved it
        assert_eq!(pick("KeyY", Some("KeyZ"), true, false).and_then(|k| combo(false, true, false, false, &k)).as_deref(), Some("Alt+KeyZ"));
        // not the main block, or a key Windows has no name for here (the ISO key next to Shift)
        assert_eq!(pick("F5", Some("F5"), true, false), None);
        assert_eq!(pick("IntlBackslash", None, false, true), None);
        assert_eq!(pick("Slash", None, true, false), None);
    }

    use winit::keyboard::KeyCode;

    #[test]
    fn same_text_as_settings() {
        // winit's key names are the ones Settings saves (KeyboardEvent.code)
        let n = |c: KeyCode| format!("{c:?}");
        assert_eq!(combo(false, true, false, false, &n(KeyCode::F12)).as_deref(), Some("Alt+F12"));
        assert_eq!(combo(false, true, false, false, &n(KeyCode::F10)).as_deref(), Some("Alt+F10"));
        assert_eq!(combo(false, false, true, false, &n(KeyCode::F11)).as_deref(), Some("Shift+F11"));
        assert_eq!(combo(true, false, true, false, &n(KeyCode::KeyC)).as_deref(), Some("Control+Shift+KeyC"));
        assert_eq!(combo(false, false, false, false, &n(KeyCode::Digit1)).as_deref(), Some("Digit1"));
        // and Settings' own text for the same keys (Slint key event -> combo)
        let f12: slint::SharedString = slint::platform::Key::F12.into();
        assert_eq!(crate::settings::combo(&f12, false, true, false, false, false), combo(false, true, false, false, &n(KeyCode::F12)));
        assert_eq!(crate::settings::combo("c", true, false, true, false, false), combo(true, false, true, false, &n(KeyCode::KeyC)));
    }

    #[test]
    fn caps_lock_is_a_key() {
        // main.rs sends Caps Lock to Settings as Slint's own key (Slint never does): it must name the same key the
        // keyboard hook knows ("CapsLock", hotkey.rs 0x14), alone for push-to-talk and in a combo
        let caps: slint::SharedString = slint::platform::Key::CapsLock.into();
        assert_eq!(crate::settings::combo(&caps, false, false, false, false, true).as_deref(), Some("CapsLock"));
        assert_eq!(crate::settings::combo(&caps, false, true, false, false, false).as_deref(), Some("Alt+CapsLock"));
        assert_eq!(format!("{:?}", KeyCode::CapsLock), "CapsLock");
    }

    #[test]
    fn modifier_alone_is_no_key() {
        for c in [KeyCode::AltLeft, KeyCode::ControlRight, KeyCode::ShiftLeft, KeyCode::SuperLeft] {
            assert_eq!(combo(true, true, true, true, &format!("{c:?}")), None);
        }
    }

    #[cfg(windows)]
    #[test]
    fn hotkey_finds_it() {
        // the keys as saved in Settings; a press in Echo's window must find each one (Show / hide included)
        let show = crate::showkey::SHOW;
        assert!(echo_core::hotkey::set(&[("Alt+F12".into(), show), ("Alt+F10".into(), 30), ("Shift+F11".into(), 60), ("Control+Shift+KeyC".into(), 90)]).is_empty());
        let f = |c, a, s, k| echo_core::hotkey::find(&combo(c, a, s, false, k).unwrap());
        assert_eq!(f(false, true, false, "F12"), Some(show));
        assert_eq!(f(false, true, false, "F10"), Some(30));
        assert_eq!(f(false, false, true, "F11"), Some(60));
        assert_eq!(f(true, false, true, "KeyC"), Some(90));
        // other modifiers / keys: nothing
        assert_eq!(f(false, false, false, "F12"), None);
        assert_eq!(f(true, true, false, "F12"), None);
        assert_eq!(f(false, true, false, "F9"), None);
        echo_core::hotkey::set(&[]);
    }
}

#[cfg(test)]
mod numpad_key_tests {
    use crate::settings::{combo, key_parts};

    // 12 Dec 2026: Numpad * was saved as the main keyboard's 8 (a typed "*" is Shift+8 on a US layout)
    #[test]
    fn a_numpad_key_is_saved_and_shown_as_itself() {
        assert_eq!(combo("NumpadMultiply", false, false, false, false, false).as_deref(), Some("NumpadMultiply"));
        assert_eq!(combo("NumpadMultiply", false, true, false, false, false).as_deref(), Some("Alt+NumpadMultiply"));
        assert_eq!(combo("Numpad7", false, false, false, false, true).as_deref(), Some("Numpad7"));
        assert_eq!(key_parts("Alt+NumpadMultiply"), ["Alt", "Num *"]);
        assert_eq!(key_parts("Numpad7"), ["Num 7"]);
        // the main keyboard's * stays Shift+8's key
        assert_eq!(combo("*", false, false, true, false, false).as_deref(), Some("Shift+Digit8"));
    }
}
