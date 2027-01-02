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

/// the question before a Cloud limit that deletes something is set; `back` = a deleted clip can come back for 14 days (cloud_bin.rs)
pub fn limit(gb: u32, w: &echo_core::recorder::cloudlimit::Would, back: bool) -> String {
    let size = crate::library::fmt_size;
    if w.stays >= gb as u64 * 1_000_000_000 {
        return limit_full(gb, w.stays);
    }
    let mut t = if w.clips == 0 && w.total > gb as u64 * 1_000_000_000 {
        format!("This PC's clips use {} in the cloud. Nothing is deleted now, because favourites, clips with a link and clips from the last 24 hours stay. After that, Echo deletes the oldest ones from the cloud without asking until the rest fits in {gb} GB.", size(w.total))
    } else if w.clips == 0 {
        format!("This PC's clips use {} in the cloud, so nothing is deleted now. When they use more than {gb} GB, Echo deletes the oldest ones from the cloud without asking.", size(w.total))
    } else if w.clips == 1 {
        format!("This PC's clips use {} in the cloud. The oldest one ({}) is deleted from the cloud now to fit {gb} GB.", size(w.total), size(w.bytes))
    } else {
        format!("This PC's clips use {} in the cloud. The {} oldest ({}) are deleted from the cloud now to fit {gb} GB.", size(w.total), w.clips, size(w.bytes))
    };
    if w.only > 0 {
        t += "\n\n";
        t += &match (w.only, back) {
            (1, true) => "1 of them isn't on this PC. You can restore it for up to 14 days: Settings > Cloud > Deleted clips.".to_string(),
            (1, false) => "1 of them isn't on this PC and will be gone for good.".to_string(),
            (n, true) => format!("{n} of them aren't on this PC. You can restore them for up to 14 days: Settings > Cloud > Deleted clips."),
            (n, false) => format!("{n} of them aren't on this PC and will be gone for good."),
        };
    }
    if w.clips > 0 {
        t += "\n\nFrom then on, Echo deletes the oldest ones without asking whenever the limit is reached.";
    }
    if w.only == 0 {
        t += "\n\n";
        t += if back { "Clips that Echo removed from this PC after uploading can then be restored for up to 14 days." } else { "Clips that Echo removed from this PC after uploading are then gone for good." };
    }
    t
}
/// what stays is over the limit by itself: said when it's picked, and once later
pub fn limit_full(gb: u32, stays: u64) -> String {
    format!("Your favourites and clips with a link use {} in the cloud, more than the {gb} GB Cloud limit. Echo keeps them, so it deletes nothing.", crate::library::fmt_size(stays))
}
/// the note after it deleted some by itself
pub fn limit_went(n: usize) -> String {
    if n == 1 { "The oldest clip was deleted from the cloud because it reached your Cloud limit".into() } else { format!("The {n} oldest clips were deleted from the cloud because it reached your Cloud limit") }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_cloud_limit_says_what_is_gone_for_good() {
        let w = |clips, only| echo_core::recorder::cloudlimit::Would { clips, only, bytes: 32_000_000_000, total: 82_000_000_000, stays: 0 };
        assert!(super::limit(50, &w(140, 90), false).contains("90 of them aren't on this PC and will be gone for good"));
        assert!(!super::limit(50, &w(140, 90), true).contains("for good"));
        assert!(super::limit(50, &w(3, 0), false).ends_with("are then gone for good."));
        assert!(super::limit(100, &w(0, 0), true).contains("nothing is deleted now") && !super::limit(100, &w(0, 0), true).contains("gone"));
        assert!(super::limit(50, &w(0, 0), true).contains("After that, Echo deletes the oldest ones"), "over it, and all of them are from today");
        assert!(super::limit(50, &echo_core::recorder::cloudlimit::Would { stays: 50_000_000_000, ..w(0, 0) }, true).ends_with("so it deletes nothing."));
        assert!(super::limit_went(1).starts_with("The oldest clip was"));
    }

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
