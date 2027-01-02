//! 23 Dec 2026: Ctrl and + / - change how big Echo looks, Ctrl and 0 goes back to Auto, as in a browser. It is the same setting as
//! Settings > Appearance > "How big Echo looks" (uiscale.rs), one step of its list at a time. The wheel stays what it was: it zooms into
//! a clip and the editor's timeline.
use crate::uiscale;
use slint::winit_030::winit;
use std::cell::Cell;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Key {
    Bigger,
    Smaller,
    Auto,
}

#[derive(PartialEq, Debug)]
enum Step {
    To(&'static str),
    /// the next size is in the list, but this window has no room for it (uiscale.rs `capped`)
    NoRoom,
    /// the end of the list
    End,
}

thread_local! {
    /// the notice with the size: the next step takes its place
    static NOTE: Cell<i32> = const { Cell::new(-1) };
}

/// what the character types with these modifiers (ctrl, alt, shift, super). "=" is the + key without Shift on many keyboards, and
/// AltGr is Ctrl + Alt on Windows, so with Alt it's a character somebody types
fn key_of(ch: &str, (ctrl, alt, _shift, sup): (bool, bool, bool, bool)) -> Option<Key> {
    if !ctrl || alt || sup {
        return None;
    }
    match ch {
        "+" | "=" => Some(Key::Bigger),
        "-" | "_" => Some(Key::Smaller),
        "0" => Some(Key::Auto),
        _ => None,
    }
}

/// the next size from what is on screen (`now`), as far as the window has `room`
fn step(now: f64, room: f64, bigger: bool) -> Step {
    let sizes = || uiscale::PICKS.iter().filter(|(k, _)| *k != "auto").map(|(k, _)| (*k, uiscale::factor(k, None, 1.0)));
    let next = if bigger { sizes().find(|(_, f)| *f > now + 0.005) } else { sizes().rfind(|(_, f)| *f < now - 0.005) };
    match next {
        None => Step::End,
        Some((_, f)) if bigger && f > room + 0.005 => Step::NoRoom,
        Some((k, _)) => Step::To(k),
    }
}

/// main.rs's winit hook: true = it was one of these keys, nothing else gets it. Not while a hotkey button waits for its keys (`waits`)
pub fn winit_event(ev: &winit::event::WindowEvent, waits: impl Fn() -> bool) -> bool {
    use winit::event::{ElementState, WindowEvent};
    let WindowEvent::KeyboardInput { event, is_synthetic: false, .. } = ev else { return false };
    if event.state != ElementState::Pressed {
        return false;
    }
    let winit::keyboard::Key::Character(ch) = &event.logical_key else { return false };
    let Some(key) = key_of(ch, crate::ownkeys::mods()) else { return false };
    if waits() {
        return false;
    }
    // held down: one step, not a run through the list. After this event: a new size isn't for inside winit's handler
    if !event.repeat {
        slint::Timer::single_shot(std::time::Duration::ZERO, move || press(key));
    }
    true
}

fn press(key: Key) {
    let step = match key {
        Key::Auto => Step::To("auto"),
        k => step(uiscale::extra(), uiscale::room(), k == Key::Bigger),
    };
    if let Step::To(pick) = step {
        uiscale::set("ui_scale", pick);
        crate::lib_set::refresh_page();
    }
    crate::notes::note_out(NOTE.with(|n| n.get()));
    let pct = (uiscale::wanted().min(uiscale::room()) * 100.0).round();
    let text = match step {
        Step::NoRoom => "This window is too small for a bigger Echo".to_string(),
        _ if uiscale::pick() == "auto" => format!("Echo's size: Auto, {pct:.0} %"),
        _ => format!("Echo's size: {pct:.0} %"),
    };
    NOTE.with(|n| n.set(crate::notes::say(crate::notes::Kind::Info, text)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plus_minus_and_zero_only_with_ctrl() {
        let ctrl = (true, false, false, false);
        for (ch, k) in [("+", Key::Bigger), ("=", Key::Bigger), ("-", Key::Smaller), ("0", Key::Auto)] {
            assert_eq!(key_of(ch, ctrl), Some(k));
            assert_eq!(key_of(ch, (true, false, true, false)), Some(k), "Shift is how many keyboards type +");
            assert_eq!(key_of(ch, (false, false, false, false)), None, "typed in a text box");
            assert_eq!(key_of(ch, (true, true, false, false)), None, "AltGr");
            assert_eq!(key_of(ch, (true, false, false, true)), None);
        }
        assert_eq!(key_of("f", ctrl), None);
    }

    #[test]
    fn one_step_of_the_list_at_a_time() {
        assert_eq!(step(1.0, 2.0, true), Step::To("115"));
        assert_eq!(step(1.15, 2.0, false), Step::To("100"));
        assert_eq!(step(0.9, 1.0, true), Step::To("100"));
        // Auto's own sizes lie between the list's
        assert_eq!(step(1.33, 2.0, true), Step::To("150"));
        assert_eq!(step(1.33, 2.0, false), Step::To("125"));
        assert_eq!(step(1.5, 2.0, true), Step::End);
        assert_eq!(step(2.0, 2.0, true), Step::End);
        assert_eq!(step(0.9, 2.0, false), Step::End);
    }

    /// the window only has room for 105 %, whatever is picked: + says so instead of naming a size nobody sees, - starts from what is seen
    #[test]
    fn a_small_window_has_no_bigger_size() {
        assert_eq!(step(1.05, 1.05, true), Step::NoRoom);
        assert_eq!(step(1.05, 1.05, false), Step::To("100"));
        assert_eq!(step(1.0, 1.0, true), Step::NoRoom);
        assert_eq!(step(1.15, 1.2, true), Step::NoRoom);
        assert_eq!(step(1.15, 1.25, true), Step::To("125"));
    }
}
