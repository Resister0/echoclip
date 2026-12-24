//! After an update Echo is where it was: the same page, the window at the same place and size, minimised or in the tray. The old
//! Echo writes that down right before it ends (native_ui.json "update_back"), the new one reads it once, within 15 minutes.
//! On Wayland no program may place its own window; page and size come back there too. autoupd.rs `back` is the window's side.

use crate::navstep::Place;
use serde_json::{json, Value};
use std::sync::atomic::AtomicBool;

pub const KEY: &str = "update_back";
/// Echo was minimised: its window is made without taking the focus from what the person does (popup.rs `select_backend`)
pub static SMALL: AtomicBool = AtomicBool::new(false);
const FRESH_MS: u64 = 15 * 60 * 1000;

#[derive(Clone, Debug, PartialEq)]
pub struct Back {
    /// when the old Echo went, in ms
    pub at: u64,
    pub page: Place,
    /// None = it was in the tray (autoupd.rs `quiet_start`), or has no size to use: it opens as with every start
    pub window: Option<Win>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Win {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    /// minimised: this is how it was before
    pub max: bool,
    pub min: bool,
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub fn write(b: &Back) -> Value {
    let (view, arg) = b.page.parts();
    let win = b.window.map(|w| json!([w.x, w.y, w.w, w.h, w.max, w.min]));
    json!({ "at": b.at, "view": view, "arg": arg, "win": win })
}

/// None = nothing there, too old, or not readable
pub fn read(v: &Value, now: u64) -> Option<Back> {
    let at = v["at"].as_u64().filter(|t| now.saturating_sub(*t) < FRESH_MS)?;
    let w = &v["win"];
    let px = |i: usize| w[i].as_i64().and_then(|n| i32::try_from(n).ok());
    // minimised it may have none
    let size = |i: usize| px(i).and_then(|n| u32::try_from(n).ok()).filter(|n| *n >= 200 || w[5] == true);
    let win = || Some(Win { x: px(0)?, y: px(1)?, w: size(2)?, h: size(3)?, max: w[4].as_bool()?, min: w[5].as_bool()? });
    Some(Back { at, page: Place::of(v["view"].as_str()?, v["arg"].as_str()?), window: win() })
}

/// a Community page's name (`What` as Debug text, copy.rs) as what a click on it does; None = stays on Home
pub fn community(page: &str) -> Option<(&'static str, String)> {
    let Some((kind, arg)) = page.split_once('(') else { return Some(("open", page.to_lowercase())) };
    let arg: String = serde_json::from_str(arg.strip_suffix(')')?).ok()?;
    match kind.to_lowercase().as_str() {
        "clip" => Some(("clip", arg)),
        "person" => Some(("person", arg)),
        "game" => Some(("open", format!("game:{arg}"))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_and_window_come_back_once() {
        let win = Win { x: -1920, y: 40, w: 1300, h: 820, max: false, min: false };
        for page in [Place::Settings("audio".into()), Place::Page("Clip(\"ab\")".into()), Place::Clips("Minecraft".into()), Place::Home] {
            let small = Win { x: 0, y: 0, w: 0, h: 0, max: true, min: true };
            for window in [Some(win), Some(Win { max: true, ..win }), Some(Win { min: true, ..win }), Some(small), None] {
                let b = Back { at: 5_000_000, page: page.clone(), window };
                assert_eq!(read(&write(&b), 5_003_000), Some(b.clone()));
                assert_eq!(read(&write(&b), 5_000_000 + FRESH_MS), None, "a start much later opens as always");
            }
        }
        assert_eq!(read(&Value::Null, 1), None);
        assert_eq!(read(&json!({"at": 5_000_000, "view": "home", "arg": "", "win": [1, 2]}), 5_000_000).unwrap().window, None);
        assert_eq!(read(&json!({"at": 5_000_000, "view": "home", "arg": "", "win": [1, 2, 0, 0, false, false]}), 5_000_000).unwrap().window, None, "a window without a size");
        // Windows' own words for a minimised window, without the word "minimised"
        let odd = read(&json!({"at": 5_000_000, "view": "home", "arg": "", "win": [-32000, -32000, 160, 28, false, false]}), 5_000_000).unwrap();
        assert_eq!(odd.window, None, "no size to use: as with every start");
    }

    #[test]
    fn community_pages_open_by_what_a_click_does() {
        assert_eq!(community("Week"), Some(("open", "week".into())));
        assert_eq!(community("Game(\"Counter-Strike 2\")"), Some(("open", "game:Counter-Strike 2".into())));
        assert_eq!(community("Clip(\"a1-b\")"), Some(("clip", "a1-b".into())));
        assert_eq!(community("Person(\"ann\")"), Some(("person", "ann".into())));
        assert_eq!(community("Find(\"x\")"), None);
    }
}
