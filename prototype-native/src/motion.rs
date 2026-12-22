//! Settings > Appearance > Animations (8 Dec 2026): Echo's own switch for its fades, slides and buttons that grow under
//! the mouse - not Windows' "Animation effects": some players turn those off for Windows and still want Echo's. Auto =
//! on, except on a PC that draws without a graphics driver (llvmpipe, Microsoft Basic Render Driver): there every fade
//! is drawn by the processor, frame by frame. Off sets `T.motion` false; every `animate` in ui/*.slint carries
//! `enabled: T.motion`, so things change at once. Progress bars and the seek bar still glide (they'd hop otherwise).
//! Kept per PC in native_ui.json ("motion": "auto" / "on" / "off"), like the size.
use std::cell::{Cell, RefCell};

pub const PICKS: [(&str, &str); 3] = [("auto", "Auto"), ("on", "On"), ("off", "Off")];

/// a closure that turns Echo's animations on or off
type Apply = RefCell<Option<Box<dyn Fn(bool)>>>;

thread_local! {
    /// the window's side (lib_color.rs::motion): sets T.motion
    static APPLY: Apply = const { RefCell::new(None) };
    /// the window's OpenGL draws on the processor (read when it starts)
    static SOFT: Cell<bool> = const { Cell::new(false) };
}

pub fn pick() -> String {
    let v = crate::lib_fx::ui_get("motion");
    let s = v.as_str().unwrap_or("auto");
    if PICKS.iter().any(|(k, _)| *k == s) { s.to_string() } else { "auto".into() }
}

/// animations on for this pick on a PC that does (`soft`) or doesn't draw on the processor
fn on_for(pick: &str, soft: bool) -> bool {
    match pick {
        "on" => true,
        "off" => false,
        _ => !soft,
    }
}

/// the line under the row
pub fn hint() -> String {
    let soft = SOFT.with(|s| s.get());
    match pick().as_str() {
        "on" => "Fades, slides and buttons that grow under the mouse, also on a PC without a graphics driver.",
        "off" => "Pages, menus and messages appear at once. Progress bars still move.",
        _ if soft => "Off on this PC: it draws without a graphics driver, so every fade would cost the processor.",
        _ => "On. Echo turns them off by itself on a PC that draws without a graphics driver. Separate from the system's own animation setting.",
    }
    .into()
}

/// whether Echo's animations are on now (the in-game popup is its own window with its own T.motion: popup.rs)
pub fn on() -> bool {
    on_for(&pick(), SOFT.with(|s| s.get()))
}

fn apply() {
    let on = on();
    APPLY.with(|a| {
        if let Some(f) = a.borrow().as_ref() {
            f(on);
        }
    });
}

/// lib_color.rs, before the window is shown: `f` sets T.motion, now and on every change
pub fn install(f: Box<dyn Fn(bool)>) {
    APPLY.with(|a| *a.borrow_mut() = Some(f));
    apply();
}

/// main.rs, when the window's OpenGL starts: `renderer` = its driver name
pub fn renderer(renderer: &str) {
    SOFT.with(|s| s.set(crate::blur_gpu::soft_renderer(renderer)));
    apply();
}

/// S.set hook (main.rs): true = it was ours
pub fn set(key: &str, val: &str) -> bool {
    if key != "motion" {
        return false;
    }
    let val = if PICKS.iter().any(|(k, _)| *k == val) { val } else { "auto" };
    crate::lib_fx::ui_set("motion", serde_json::json!(val));
    apply();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_turns_animations_off_only_without_a_graphics_driver() {
        assert!(on_for("auto", false));
        assert!(!on_for("auto", true));
        assert!(on_for("on", true), "On wins, also on a slow PC");
        assert!(!on_for("off", false));
    }
}
