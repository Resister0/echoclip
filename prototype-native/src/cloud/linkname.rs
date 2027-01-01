//! The name line in the share menu (Echo Premium, 31 Dec 2026): "echoclip.link/s/trailer" instead of letters and numbers. This is what
//! it knows: which clip's menu is open, what was typed, which name the button saves. Whether a name is free and what a link is
//! called is always the server's answer, because names change on the website and on other PCs too. The window's part is
//! `cloud_live.rs` `linkline`.

use echo_core::recorder::{linkname::LinkName, Recorder};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Mutex;

/// the longest name the server takes
const LONGEST: usize = 40;

#[derive(Default)]
struct Line {
    /// the clip's link, "" = not made yet
    url: String,
    /// the name the link has
    was: String,
    typed: String,
    touched: bool,
    /// the button was pressed: the next copy saves what was typed
    go: bool,
    /// answers to older questions are dropped
    asked: u64,
}

thread_local! {
    static LINE: RefCell<Line> = RefCell::default();
}
/// what each link was called when the server was last asked, so the line isn't empty for a moment. Only for the look
static KNOWN: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
/// why the last name wasn't given
static REFUSED: Mutex<Option<String>> = Mutex::new(None);

/// What was typed the way it stands in the address: small letters, a dash for a space
pub fn clean(typed: &str) -> String {
    typed.to_lowercase().chars().map(|c| if c.is_whitespace() || c == '_' { '-' } else { c }).take(LONGEST).collect()
}

fn known(url: &str) -> String {
    KNOWN.lock().ok().and_then(|k| k.as_ref()?.get(url).cloned()).unwrap_or_default()
}
fn learn(url: &str, name: &str) {
    if let (false, Ok(mut k)) = (url.is_empty(), KNOWN.lock()) {
        k.get_or_insert_default().insert(url.into(), name.into());
    }
}

/// a menu opens for the clip with this link: the name to show until the server answered
pub fn start(url: &str) -> String {
    let was = known(url);
    LINE.with(|l| {
        let mut l = l.borrow_mut();
        *l = Line { url: url.into(), was: was.clone(), typed: was.clone(), asked: l.asked + 1, ..Default::default() };
    });
    was
}

/// something was typed; back comes how it stands in the line
pub fn typed(text: &str) -> String {
    let t = clean(text);
    LINE.with(|l| {
        let mut l = l.borrow_mut();
        (l.typed, l.touched, l.asked) = (t.clone(), true, l.asked + 1);
    });
    t
}

/// what to ask the server now: the question's number, the link, the name to look up ("" = only what it's called)
pub fn question() -> (u64, String, String) {
    LINE.with(|l| {
        let l = l.borrow();
        let want = if l.touched && l.typed != l.was { l.typed.trim_matches('-').to_string() } else { String::new() };
        (l.asked, l.url.clone(), want)
    })
}

/// how the line looks after an answer
#[derive(Debug, PartialEq)]
pub struct Look {
    pub on: bool,
    pub name: String,
    pub was: String,
    /// 0 = nothing to say, 1 = free, 2 = taken, 3 = can't be a name (`why`)
    pub state: i32,
    pub why: String,
}

/// None = the menu was closed or something else was typed since
pub fn answer(asked: u64, n: LinkName) -> Option<Look> {
    LINE.with(|l| {
        let mut l = l.borrow_mut();
        if l.asked != asked {
            return None;
        }
        learn(&l.url, &n.name);
        l.was = n.name;
        if !l.touched {
            l.typed = l.was.clone();
        }
        let same = !l.touched || l.typed == l.was || l.typed.is_empty();
        let (state, why) = match n.no {
            _ if same => (0, String::new()),
            Some(no) if no.is_empty() => (1, no),
            Some(_) if n.taken => (2, String::new()),
            Some(no) => (3, no),
            None => (0, String::new()),
        };
        Some(Look { on: n.premium, name: l.typed.clone(), was: l.was.clone(), state, why })
    })
}

/// the menu's button (or a lifetime) was pressed
pub fn go() {
    LINE.with(|l| l.borrow_mut().go = true);
}

/// The name to give the link being copied, once. None = leave it as it is: the L key, another clip's link, nothing typed
pub fn take() -> Option<String> {
    LINE.with(|l| {
        let mut l = l.borrow_mut();
        let (go, changed) = (std::mem::take(&mut l.go), l.touched && l.typed != l.was);
        l.touched = false;
        (go && changed).then(|| l.typed.trim_matches('-').to_string())
    })
}

/// Copies a link: with the name typed in the menu, else with the one it has now. On a worker thread
pub fn copy(r: &Recorder, url: &str, name: Option<String>) -> Result<(), String> {
    let (address, no) = match &name {
        Some(n) => r.name_link(url, n),
        None => (r.link_address(url), None),
    };
    if let (Some(n), None) = (&name, &no) {
        learn(url, n);
    }
    if let Ok(mut x) = REFUSED.lock() {
        *x = no;
    }
    crate::lib_net::copy_text(&address)
}

/// why the link was copied without the name, once
pub fn refused() -> Option<String> {
    REFUSED.lock().ok()?.take()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn says(name: &str, no: Option<&str>, taken: bool) -> LinkName {
        LinkName { premium: true, name: name.into(), no: no.map(String::from), taken }
    }

    #[test]
    fn a_name_is_typed_as_it_stands_in_the_address() {
        assert_eq!(clean("My Best_Clip"), "my-best-clip");
        assert_eq!(clean(&"a".repeat(60)).len(), 40);
        start("");
        typed("My Clip ");
        assert_eq!(question().2, "my-clip", "a space at the end is still being typed, the server isn't asked with it");
    }

    #[test]
    fn a_name_given_somewhere_else_shows_and_is_not_saved_again() {
        let url = "https://echoclip.link/s/aa11bb22";
        assert_eq!(start(url), "");
        let l = answer(question().0, says("trailer", None, false)).unwrap();
        assert_eq!((l.on, l.name.as_str(), l.state), (true, "trailer", 0));
        go();
        assert_eq!(take(), None, "nothing was typed");
        assert_eq!(start(url), "trailer", "the next time it's there at once");
        // it was changed again on the website
        assert_eq!(answer(question().0, says("other", None, false)).unwrap().name, "other");
    }

    #[test]
    fn free_taken_and_not_possible() {
        start("");
        let old = question().0;
        typed("trailer");
        assert_eq!(answer(old, says("", None, false)), None, "the answer to an older question");
        let look = |no, taken| { let l = answer(question().0, says("", Some(no), taken)).unwrap(); (l.state, l.why) };
        assert_eq!(look("", false), (1, String::new()));
        assert_eq!(look("That name is taken. Pick another", true), (2, String::new()));
        assert_eq!(look("That name is reserved. Pick another", false), (3, "That name is reserved. Pick another".into()));
        typed("");
        assert_eq!(look("x", false).0, 0, "an empty line says nothing");
    }

    #[test]
    fn only_the_menus_button_saves_a_name_and_only_once() {
        start("https://echoclip.link/s/cc11bb22");
        typed("my-clip");
        assert_eq!(take(), None, "the menu was closed, then the L key");
        typed("my-clip");
        go();
        assert_eq!(take().as_deref(), Some("my-clip"));
        assert_eq!(take(), None);
        // emptied: the name comes off
        answer(question().0, says("my-clip", None, false));
        typed("");
        go();
        assert_eq!(take().as_deref(), Some(""));
    }

    #[test]
    fn without_premium_there_is_no_line() {
        start("https://echoclip.link/s/dd11bb22");
        assert!(!answer(question().0, LinkName { name: "old-name".into(), ..Default::default() }).unwrap().on);
    }
}
