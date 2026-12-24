//! "Show me around": a frame around one thing after the other, with a line about it. Once after the setup, and again from Settings > App.
//! Every step names the thing it points at (`at`), ui/app.slint knows where that is. The list is put together when the guide starts:
//! nobody is shown a clip card without clips, or Community's pages and picture while Community is off.
//! A button that's new, moved or gone in the top bar, the sidebar, Home, the Library or Settings: look here too (STANDARDS EC16).
//! Which steps there are; setup.rs shows them. Test hook: ECHO_TOUR=1 starts it, a higher number at that step.

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Step {
    /// the thing in the frame
    pub at: &'static str,
    pub title: &'static str,
    pub text: &'static str,
    pub page: Page,
    when: When,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Library,
    Home,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum When {
    Always,
    /// there is a clip to point at
    Clips,
    /// the top bar has room for the save key, or it hasn't
    KeyFits,
    KeyDoesnt,
    /// this place of Community is there (community::mode)
    Community(&'static str),
}

const fn step(at: &'static str, page: Page, when: When, title: &'static str, text: &'static str) -> Step {
    Step { at, title, text, page, when }
}

const ALL: [Step; 10] = [
    step("card", Page::Library, When::Clips, "Your clips", "All your clips are here. Hover over one to see its buttons. Hold Ctrl to show them on every clip."),
    step("keys", Page::Library, When::KeyFits, "Your save key", "Press it in a game and the last minutes become a clip. Click a key to change it."),
    step("save", Page::Library, When::Always, "Save without a key", "Saves a clip right now, like the key does."),
    step("record", Page::Library, When::Always, "Microphone and Record", "Click the microphone to mute your voice in clips. Record runs until you press it again. The small arrows have more choices."),
    step("find", Page::Library, When::Always, "Find clips fast", "Filter by game, cloud or type, or search for a clip."),
    step("pages", Page::Home, When::Community("side"), "Clips from others", "Watch what other players post. The people you follow have a list of their own, and so does every game."),
    step("face", Page::Home, When::Community("face"), "You", "Your profile, your activity and signing in are behind this picture."),
    step("hotkeys", Page::Settings, When::KeyDoesnt, "Your save key", "Press it in a game and the last minutes become a clip. This is where you change it."),
    step("cloud", Page::Settings, When::Always, "Share links", "With a free Echo Cloud account you get links that play in Discord."),
    step("storage", Page::Settings, When::Always, "Watermark & storage", "Choose where clips go and how big they get. You can also turn off the small Echo logo on shares here."),
];

/// The steps for this window: `clips` = there is one, `keys` = the top bar has room for the save key (else it's shown where it is in
/// Settings), `shows` = is this place of Community there
pub fn steps(clips: bool, keys: bool, shows: impl Fn(&str) -> bool) -> Vec<Step> {
    let there = |s: &Step| match s.when {
        When::Always => true,
        When::Clips => clips,
        When::KeyFits => keys,
        When::KeyDoesnt => !keys,
        When::Community(place) => shows(place),
    };
    ALL.into_iter().filter(there).collect()
}

/// The step that comes now. The list is made again for each one, since a window can be made narrower or wider while the guide runs:
/// `seen` = the things shown so far. Returns the step, its place and how many there are; None = that was the last one
pub fn next(list: Vec<Step>, seen: &[&str]) -> Option<(Step, usize, usize)> {
    // the save key is shown once, in the bar or in Settings
    let key = |s: &Step| matches!(s.when, When::KeyFits | When::KeyDoesnt);
    let had = ALL.iter().any(|s| key(s) && seen.contains(&s.at));
    let left: Vec<Step> = list.into_iter().filter(|s| !seen.contains(&s.at) && !(had && key(s))).collect();
    Some((*left.first()?, seen.len(), seen.len() + left.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(clips: bool, keys: bool, community: bool) -> Vec<&'static str> {
        steps(clips, keys, |_| community).iter().map(|s| s.at).collect()
    }

    #[test]
    fn it_only_points_at_what_is_there() {
        assert_eq!(at(true, true, false), ["card", "keys", "save", "record", "find", "cloud", "storage"]);
        assert_eq!(at(true, true, true), ["card", "keys", "save", "record", "find", "pages", "face", "cloud", "storage"]);
        assert_eq!(at(false, true, false)[0], "keys", "no clip yet, no card");
        // Echo on half the screen: the keys don't fit in the bar
        assert_eq!(at(false, false, false), ["save", "record", "find", "hotkeys", "cloud", "storage"]);
    }

    #[test]
    fn a_window_that_changes_its_width_shows_nothing_twice() {
        let list = |keys: bool| steps(false, keys, |_| false);
        let (first, i, n) = next(list(true), &[]).unwrap();
        assert_eq!((first.at, i, n), ("keys", 0, 6));
        // made narrower after the key was shown: Settings doesn't show it again
        let mut seen = vec!["keys"];
        while let Some((s, i, n)) = next(list(false), &seen) {
            assert!(s.at != "hotkeys" && i < n && n == 6, "{} {i} {n}", s.at);
            seen.push(s.at);
        }
        assert_eq!(seen.last(), Some(&"storage"));
        // made wider after the first step: the key in the bar still comes
        assert_eq!(next(list(true), &["save"]).unwrap().0.at, "keys");
    }

    /// the window knows where each thing is, and no page is opened twice
    #[test]
    fn every_step_has_its_place_in_the_window() {
        let ui = include_str!("../ui/app.slint");
        for s in ALL {
            assert!(ui.contains(&format!("Tour.at == \"{}\"", s.at)), "{} has no frame in app.slint", s.at);
        }
        let mut pages: Vec<_> = ALL.iter().map(|s| s.page).collect();
        pages.dedup();
        assert_eq!(pages, [Page::Library, Page::Home, Page::Settings]);
    }
}
