//! Texts and form values of the Clouds page that need no window: the login form's values and what Delete everywhere
//! says when it's done.

/// the login form's fields, trimmed - except the password: one that starts or ends with a space is still the password
/// (17 Dec 2026, bug hunt 2 C8: such a MEGA / WebDAV / SFTP password never connected)
pub fn form_values<I: IntoIterator<Item = (String, String)>, C: FromIterator<(String, String)>>(vals: I) -> C {
    vals.into_iter().map(|(k, v)| { let v = if k == "pass" { v } else { v.trim().to_string() }; (k, v) }).collect()
}

/// Delete everywhere's toast: `total` deleted from both places, `kept` whose PC copy couldn't go (their cloud copy
/// stays too), `note` = why a share link still works
pub fn deleted(total: usize, kept: usize, note: &str) -> String {
    if !note.is_empty() {
        format!("Deleted - its share link still works: {note}")
    } else if kept > 0 {
        format!("Deleted {total} from this PC and the cloud - {kept} stayed (couldn't delete the copy on this PC)")
    } else if total <= 1 {
        "Deleted from this PC and the cloud".to_string()
    } else {
        format!("Deleted {total} clips from this PC and the cloud")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn passwords_keep_their_spaces() {
        let v: std::collections::HashMap<String, String> =
            super::form_values([("pass".to_string(), " pw ".to_string()), ("user".to_string(), " a@b ".to_string())]);
        assert_eq!(v["pass"], " pw ");
        assert_eq!(v["user"], "a@b");
    }

    #[test]
    fn a_kept_clip_is_said() {
        assert_eq!(super::deleted(1, 1, ""), "Deleted 1 from this PC and the cloud - 1 stayed (couldn't delete the copy on this PC)");
        assert_eq!(super::deleted(3, 0, ""), "Deleted 3 clips from this PC and the cloud");
    }
}
