//! Where somebody has been in Echo, for the mouse's back and forward buttons: like a browser's history, over Home, the
//! Community pages, the library's lists, Screenshots, the Editor and the pages of Settings. Plain data; focus.rs opens the place.

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Place {
    #[default]
    Home,
    /// a page of Community, by the name copy.rs gave it
    Page(String),
    /// a list in the library: "all", a folder, a tag
    Clips(String),
    Shots,
    Editor,
    Settings(String),
}

impl Place {
    /// `view` = the window's page, `arg` = the Community page, the list or the Settings page that is open on it
    pub fn of(view: &str, arg: &str) -> Place {
        match view {
            "home" if arg.is_empty() => Place::Home,
            "home" => Place::Page(arg.into()),
            "settings" => Place::Settings(arg.into()),
            "shots" => Place::Shots,
            "editor" => Place::Editor,
            _ => Place::Clips(arg.into()),
        }
    }

    /// and back: what `of` makes this place from
    pub fn parts(&self) -> (&'static str, &str) {
        match self {
            Place::Home => ("home", ""),
            Place::Page(p) => ("home", p),
            Place::Clips(f) => ("library", f),
            Place::Shots => ("shots", "shots"),
            Place::Editor => ("editor", ""),
            Place::Settings(s) => ("settings", s),
        }
    }
}

#[derive(Default)]
pub struct Trail {
    past: Vec<Place>,
    now: Place,
    ahead: Vec<Place>,
    /// the clip that "back" closed: "forward" opens it again
    pub clip: Option<usize>,
}

impl Trail {
    pub fn here(&self) -> Place {
        self.now.clone()
    }

    /// another place is open now, by a click or by Echo itself
    pub fn moved(&mut self, to: Place) {
        if self.now == to {
            return; // where `step` just went
        }
        self.past.push(std::mem::replace(&mut self.now, to));
        self.ahead.clear();
        self.clip = None;
        if self.past.len() > 60 {
            self.past.remove(0);
        }
    }

    /// one step back or forward: the place to open. `there` = it can still be opened (a folder may be gone since)
    pub fn step(&mut self, back: bool, there: impl Fn(&Place) -> bool) -> Option<Place> {
        let (from, to) = if back { (&mut self.past, &mut self.ahead) } else { (&mut self.ahead, &mut self.past) };
        while let Some(p) = from.pop() {
            if p != self.now && there(&p) {
                to.push(std::mem::replace(&mut self.now, p.clone()));
                self.clip = None;
                return Some(p);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(f: &str) -> Place {
        Place::Clips(f.into())
    }

    #[test]
    fn back_and_forward_walk_the_same_places() {
        let mut t = Trail::default();
        for p in [Place::Page("Week".into()), folder("all"), Place::Settings("audio".into())] {
            t.moved(p);
        }
        assert_eq!(t.step(true, |_| true), Some(folder("all")));
        t.moved(folder("all")); // the window tells where it is now: no new step
        assert_eq!(t.step(true, |_| true), Some(Place::Page("Week".into())));
        assert_eq!(t.step(true, |_| true), Some(Place::Home));
        assert_eq!(t.step(true, |_| true), None, "that was the first page");
        assert_eq!(t.step(false, |_| true), Some(Place::Page("Week".into())));
        assert_eq!(t.step(false, |_| true), Some(folder("all")));
        assert_eq!(t.step(false, |_| true), Some(Place::Settings("audio".into())));
        assert_eq!(t.step(false, |_| true), None);
    }

    #[test]
    fn a_click_after_back_ends_the_way_forward() {
        let mut t = Trail::default();
        t.moved(folder("all"));
        t.step(true, |_| true);
        t.clip = Some(3);
        t.moved(Place::Shots);
        assert_eq!((t.step(false, |_| true), t.clip), (None, None));
        assert_eq!(t.step(true, |_| true), Some(Place::Home));
    }

    #[test]
    fn a_folder_that_is_gone_is_passed_over() {
        let mut t = Trail::default();
        for f in ["all", "Minecraft", "Dota 2"] {
            t.moved(folder(f));
        }
        let left = |p: &Place| *p != folder("Minecraft");
        assert_eq!(t.step(true, left), Some(folder("all")));
        assert_eq!(t.step(false, left), Some(folder("Dota 2")));
    }

    #[test]
    fn places_come_from_the_window() {
        assert_eq!(Place::of("home", ""), Place::Home);
        assert_eq!(Place::of("home", "Clip(\"a\")"), Place::Page("Clip(\"a\")".into()));
        assert_eq!(Place::of("library", "fav"), folder("fav"));
        assert_eq!(Place::of("shots", "shots"), Place::Shots);
        assert_eq!(Place::of("settings", "audio"), Place::Settings("audio".into()));
        for p in [Place::Home, Place::Page("Clip(\"a\")".into()), folder("fav"), Place::Shots, Place::Editor, Place::Settings("audio".into())] {
            let (view, arg) = p.parts();
            assert_eq!(Place::of(view, arg), p);
        }
    }
}
