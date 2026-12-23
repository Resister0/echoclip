//! What a press on a Community page asks for: the screens send a word and maybe a value, everything else is dropped here.

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// a sidebar row, or a page by its row's name
    Open(String),
    /// the arrow at Games
    Fold,
    Tab(usize),
    Find(String),
    Clip(String),
    Person(String),
    Follow(String),
    Back,
    Close,
    Retry,
    More,
    Post,
    SignIn,
    /// my own page
    Me,
    /// my picture's menu is open: my page is asked for already
    Warm,
    Links,
    Invite,
    Account,
    SignOut,
}

/// a clip's id or a person's @name goes into an address
fn word(s: &str) -> Option<String> {
    (!s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')).then(|| s.to_string())
}

pub fn parse(what: &str, arg: &str) -> Option<Act> {
    Some(match what {
        "open" => Act::Open(arg.into()),
        "fold" => Act::Fold,
        "tab" => Act::Tab(arg.parse().ok()?),
        "find" => Act::Find(arg.trim().chars().take(60).collect()),
        "clip" => Act::Clip(word(arg)?),
        "person" => Act::Person(word(arg)?),
        "follow" => Act::Follow(word(arg)?),
        "back" => Act::Back,
        "close" => Act::Close,
        "retry" => Act::Retry,
        "more" => Act::More,
        "post" => Act::Post,
        "signin" => Act::SignIn,
        "me" => Act::Me,
        "warm" => Act::Warm,
        "links" => Act::Links,
        "invite" => Act::Invite,
        "account" => Act::Account,
        "signout" => Act::SignOut,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_known_words_and_clean_names() {
        assert_eq!(parse("open", "week"), Some(Act::Open("week".into())));
        assert_eq!(parse("tab", "1"), Some(Act::Tab(1)));
        assert_eq!(parse("find", "  ace "), Some(Act::Find("ace".into())));
        assert_eq!(parse("clip", "ab12cd34"), Some(Act::Clip("ab12cd34".into())));
        for (w, x) in [("me", Act::Me), ("warm", Act::Warm), ("links", Act::Links), ("invite", Act::Invite), ("account", Act::Account), ("signout", Act::SignOut)] {
            assert_eq!(parse(w, ""), Some(x));
        }
        for (w, a) in [("clip", ""), ("clip", "../x"), ("person", "a/b"), ("follow", "a b"), ("tab", "x"), ("nope", "")] {
            assert_eq!(parse(w, a), None, "{w} {a}");
        }
    }
}
