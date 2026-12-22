//! Share links without Echo Cloud (4 Dec 2026): what to do before a link is made. With only a cloud of your own
//! (Google Drive, ...) the first link says once what kind of link it is (that cloud's own share link, no video in
//! Discord, no view count); with no cloud at all there is no link, only a box that says why. The boxes are in copy.rs.

#[derive(Debug, PartialEq)]
pub enum Gate {
    /// make the link
    Go,
    /// not signed in to anything
    NoCloud,
    /// only your own cloud, and this is the first link: say which cloud makes it
    OwnFirst(String),
}

/// providers = the clouds signed in to ("echocloud", "gdrive", ...); warned = that box was answered before
pub fn decide(providers: &[String], warned: bool) -> Gate {
    if providers.is_empty() {
        return Gate::NoCloud;
    }
    if providers.iter().any(|p| p == "echocloud") || warned {
        return Gate::Go;
    }
    // Filen makes no links at all: copy_link says so itself
    match providers.iter().find(|p| *p != "filen") {
        Some(p) => Gate::OwnFirst(p.clone()),
        None => Gate::Go,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(x: &[&str]) -> Vec<String> {
        x.iter().map(|s| s.to_string()).collect()
    }
    #[test]
    fn what_comes_before_a_link() {
        assert_eq!(decide(&[], false), Gate::NoCloud);
        assert_eq!(decide(&v(&["echocloud", "gdrive"]), false), Gate::Go);
        assert_eq!(decide(&v(&["gdrive"]), false), Gate::OwnFirst("gdrive".into()));
        assert_eq!(decide(&v(&["gdrive"]), true), Gate::Go);
        assert_eq!(decide(&v(&["filen"]), false), Gate::Go);
    }
}
