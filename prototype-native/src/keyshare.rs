//! 11 Dec 2026: one key, several jobs (a wish on Discord and Reddit: save a clip and take a screenshot, or save a clip
//! and start recording, with the same key or mouse button). Settings > Capture Hotkeys used to swap a key that was
//! already set somewhere else; between a clip key and the Screenshot, Bookmark or Record key it is now shared, and a
//! press runs every job on it (echo-core hotkey.rs / hotkey_linux.rs). Two clip keys still swap (one press would save
//! two clips), and Mute mic, Show / hide and Privacy keep a key of their own.
//! The slots are the ones settings.rs `Store::key` uses: "shot", "mark", "long", "mute", "show", "hk:<n>".

/// may slot `a` share its key with slot `b`?
pub fn shares(a: &str, b: &str) -> bool {
    let job = |s: &str| matches!(s, "shot" | "mark" | "long") || s.starts_with("hk:");
    job(a) && job(b) && !(a.starts_with("hk:") && b.starts_with("hk:")) && a != b
}

/// what a press does, for the message ("saves a clip")
fn verb(slot: &str) -> &'static str {
    match slot {
        "shot" => "takes a screenshot",
        "mark" => "adds a bookmark",
        "long" => "starts or stops recording",
        _ => "saves a clip",
    }
}

/// the toast after sharing: "Mouse 4 now saves a clip and takes a screenshot" (the slots on that key, in their order)
pub fn note(combo: &str, slots: &[String]) -> String {
    let k: Vec<String> = combo.split('+').map(|p| crate::mousekeys::label(p).unwrap_or_else(|| p.to_string())).collect();
    let k = k.join(" + ");
    let v: Vec<&str> = slots.iter().map(|s| verb(s)).collect();
    match v.as_slice() {
        [a, b] => format!("{} now {} and {}", k, a, b),
        [a, b, c] => format!("{} now {}, {} and {}", k, a, b, c),
        _ => format!("{} now {}", k, v.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a clip key shares with Screenshot / Bookmark / Record, two clip keys don't, and Mute / Show / Privacy never do
    #[test]
    fn which_keys_share() {
        assert!(shares("hk:0", "shot") && shares("shot", "hk:1") && shares("long", "hk:0") && shares("mark", "shot"));
        assert!(!shares("hk:0", "hk:1"));
        assert!(!shares("hk:0", "mute") && !shares("show", "shot") && !shares("privacy", "hk:0"));
        assert_eq!(note("Mouse4", &["hk:0".into(), "shot".into()]), "Mouse 4 now saves a clip and takes a screenshot");
        assert_eq!(note("Alt+F10", &["hk:0".into(), "long".into(), "shot".into()]), "Alt + F10 now saves a clip, starts or stops recording and takes a screenshot");
    }
}
