//! What Echo says before a clip goes from the cloud. Echo Cloud keeps a deleted clip for up to 14 days (cloud/src/bin.js) and the
//! account page on the website brings it back; with a cloud of your own it's gone, or in that cloud's own trash.

/// deleted here = it can come back: Echo Cloud is the only cloud, and there is room for deleted clips
pub fn comes_back() -> bool {
    let c = crate::cloud::cfg();
    c.cloud_accounts.len() == 1 && c.cloud_accounts[0].provider == "echocloud" && has_room()
}

/// An account over its space keeps no deleted clips (a plan that ended): nothing may promise them back then
fn has_room() -> bool {
    crate::cloud::ME.with(|m| m.borrow().as_ref().is_none_or(fits))
}
fn fits(me: &serde_json::Value) -> bool {
    let n = |k: &str| me[k].as_i64().unwrap_or(0);
    n("delete_at") <= 0 && (n("quota") <= 0 || n("used") < n("quota"))
}

/// the bin holds this much per account at most (BIN_MAX in cloud/src/bin.js)
pub const HOLDS: u64 = 25_000_000_000;

/// the question for clips that are only in the cloud
pub fn only_there(n: usize, shown: &str) -> String {
    text(n, shown, comes_back())
}
fn text(n: usize, shown: &str, back: bool) -> String {
    match (n, back) {
        (1, true) => format!("\"{shown}\" is only in the cloud. You can restore it for up to 14 days: Settings > Cloud > Deleted clips."),
        (1, false) => format!("\"{shown}\" is only in the cloud - it will be gone for good."),
        (_, true) => format!("These {n} clips are only in the cloud. You can restore them for up to 14 days: Settings > Cloud > Deleted clips."),
        (_, false) => format!("These {n} clips are only in the cloud - they will be gone for good."),
    }
}

/// Manage space shows Echo Cloud's own files, so these can come back. `bytes` = of all of them
pub fn in_space(k: usize, bytes: u64) -> String {
    space_text(k, bytes, has_room())
}
fn space_text(k: usize, bytes: u64, room: bool) -> String {
    if !room {
        if k == 1 { "1 clip is only in the cloud and will be gone for good.".into() } else { format!("{k} clips are only in the cloud and will be gone for good.") }
    } else if bytes > HOLDS {
        format!("{k} clips are only in the cloud. About 25 GB of them can be restored for up to 14 days: Settings > Cloud > Deleted clips.")
    } else if k == 1 {
        "1 clip is only in the cloud. You can restore it for up to 14 days: Settings > Cloud > Deleted clips.".into()
    } else {
        format!("{k} clips are only in the cloud. You can restore them for up to 14 days: Settings > Cloud > Deleted clips.")
    }
}

/// Settings > Cloud > Deleted clips
pub fn open() {
    crate::web_hand::open("/settings?show=deleted");
}

#[cfg(test)]
mod tests {
    #[test]
    fn it_only_promises_what_echo_cloud_does() {
        assert!(super::text(1, "ace", true).contains("14 days") && super::text(3, "", true).contains("14 days"));
        assert!(super::text(1, "ace", false).contains("gone for good") && super::text(3, "", false).contains("These 3 clips"));
    }

    #[test]
    fn an_account_over_its_space_gets_no_promise() {
        let me = |used: u64, at: u64| serde_json::json!({ "used": used, "quota": 5_000_000_000u64, "delete_at": at });
        assert!(super::fits(&me(1, 0)) && !super::fits(&me(5_000_000_001, 0)) && !super::fits(&me(1, 1_800_000_000)));
        assert!(super::space_text(1, 1, false).contains("gone for good"));
        assert!(super::space_text(9, 30_000_000_000, true).contains("About 25 GB") && super::space_text(2, 5, true).contains("restore them"));
    }
}
