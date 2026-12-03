//! A clip's new name as a file name: what Windows can't have in one goes, except straight quotes, which become curly
//! ones (“Plant bomb”) so a quoted name stays quoted.

/// `"a" b` -> `“a” b`: quotes alternate opening and closing; \ / : * ? < > | are dropped
pub fn clean(name: &str) -> String {
    let mut open = true;
    name.trim()
        .chars()
        .filter_map(|c| match c {
            '"' => {
                let q = if open { '\u{201C}' } else { '\u{201D}' };
                open = !open;
                Some(q)
            }
            c if r#"\/:*?<>|"#.contains(c) => None,
            c => Some(c),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::clean;
    #[test]
    fn quotes_stay_and_the_rest_goes() {
        assert_eq!(clean(r#""Plant bomb""#), "\u{201C}Plant bomb\u{201D}");
        assert_eq!(clean(r#"He said "go" and "stop""#), "He said \u{201C}go\u{201D} and \u{201C}stop\u{201D}");
        assert_eq!(clean("a/b:c?d"), "abcd");
    }
}
