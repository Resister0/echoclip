//! The window that posts a clip: what it asks for first, what its fields may hold and what is sent. The same window changes a
//! clip that is on the page already. Plain choices with no window; copy.rs (mod post) shows it.
use serde_json::{json, Value};

/// as many letters as the server keeps
pub const TITLE: usize = 120;
pub const ABOUT: usize = 500;
pub const GAME: usize = 60;
/// clips shown at first, and with each "Show more"
pub const STEP: usize = 30;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Words {
    pub title: String,
    pub about: String,
    pub game: String,
    pub talk: bool,
}
impl Words {
    pub fn fits(&self) -> bool {
        let n = |s: &str| s.trim().chars().count();
        (1..=TITLE).contains(&n(&self.title)) && n(&self.about) <= ABOUT && n(&self.game) <= GAME
    }
}

#[derive(Debug, PartialEq)]
pub enum Gate {
    /// links that play on the page need Echo Cloud
    SignIn,
    /// the name next to the clip
    Profile,
    Go,
}
/// asked before a clip is picked, so nobody fills in the window or uploads something for nothing. me = is there a profile,
/// None while the server hasn't answered: then it says so itself when the clip is sent
pub fn gate(cloud: bool, me: Option<bool>) -> Gate {
    match (cloud, me) {
        (false, _) => Gate::SignIn,
        (_, Some(false)) => Gate::Profile,
        _ => Gate::Go,
    }
}

/// what goes to the server. New on the page: only words that were changed go along, so a title typed on the website stays.
/// Already there: only what changed, an emptied description too. None = nothing to do
pub fn body(id: &str, was: &Words, now: &Words, on_page: bool) -> Option<Value> {
    let mut b = json!({ "id": id });
    let mut put = |k: &str, was: &str, now: &str| {
        let now = now.trim();
        if now != was.trim() && (on_page || !now.is_empty()) {
            b[k] = now.into();
        }
    };
    put("title", &was.title, &now.title);
    put("about", &was.about, &now.about);
    put("game", &was.game, &now.game);
    if was.talk != now.talk {
        b["talk"] = now.talk.into();
    }
    if !on_page {
        b["public"] = true.into();
    }
    (b.as_object().map_or(0, |o| o.len()) > 1).then_some(b)
}

/// a link that ends takes the clip off the page with it: said in the window
pub fn ends(days: u32) -> String {
    match days {
        0 => String::new(),
        1 => "Its link ends in 24 hours. The clip leaves the page then.".into(),
        d => format!("Its link ends in {d} days. The clip leaves the page then."),
    }
}

#[derive(Debug, PartialEq)]
pub enum Do {
    Pick(usize),
    More,
    Back,
    Close,
    Send,
}
pub fn parse(what: &str, n: i32) -> Option<Do> {
    Some(match what {
        "pick" => Do::Pick(usize::try_from(n).ok()?),
        "more" => Do::More,
        "back" => Do::Back,
        "close" => Do::Close,
        "send" => Do::Send,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(title: &str, about: &str, game: &str, talk: bool) -> Words {
        Words { title: title.into(), about: about.into(), game: game.into(), talk }
    }

    #[test]
    fn a_new_clip_sends_only_the_words_that_were_changed() {
        let was = w("Ace", "", "Dota 2", true);
        assert_eq!(body("ab12cd34", &was, &was, false), Some(json!({ "id": "ab12cd34", "public": true })));
        assert_eq!(body("ab12cd34", &was, &w(" The hold ", "Yes", "", false), false), Some(json!({ "id": "ab12cd34", "public": true, "title": "The hold", "about": "Yes", "talk": false })), "an emptied game stays what it was");
    }

    #[test]
    fn a_clip_on_the_page_changes_and_can_lose_its_description() {
        let was = w("Ace", "Old", "Dota 2", true);
        assert_eq!(body("ab12cd34", &was, &was, true), None);
        assert_eq!(body("ab12cd34", &was, &w("Ace", " ", "Rust", true), true), Some(json!({ "id": "ab12cd34", "about": "", "game": "Rust" })));
    }

    #[test]
    fn asks_for_the_account_before_the_profile_and_waits_for_no_answer() {
        assert_eq!(gate(false, None), Gate::SignIn);
        assert_eq!(gate(false, Some(true)), Gate::SignIn);
        assert_eq!(gate(true, Some(false)), Gate::Profile);
        assert_eq!(gate(true, None), Gate::Go);
        assert_eq!(gate(true, Some(true)), Gate::Go);
    }

    #[test]
    fn fields_hold_what_the_server_keeps() {
        assert!(w(&"é".repeat(TITLE), &"x".repeat(ABOUT), "", true).fits());
        for bad in [w(" ", "", "", true), w(&"x".repeat(TITLE + 1), "", "", true), w("a", &"x".repeat(ABOUT + 1), "", true), w("a", "", &"x".repeat(GAME + 1), true)] {
            assert!(!bad.fits());
        }
    }

    #[test]
    fn a_link_that_never_ends_says_nothing() {
        assert_eq!(ends(0), "");
        assert!(ends(7).contains("7 days") && ends(1).contains("24 hours"));
        assert_eq!(parse("pick", 3), Some(Do::Pick(3)));
        assert!(parse("pick", -1).is_none() && parse("x", 0).is_none());
    }
}
