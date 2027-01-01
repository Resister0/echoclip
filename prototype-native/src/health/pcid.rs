//! The random install number (10 Dec 2026): made once per install from the OS's random source, kept in the settings
//! folder ("install-number") and sent with the update check as the header x-echo-pc, so echoclip.link counts each copy
//! once a day even when its internet address changes (it told copies apart by IP before, and a new IP looked like a new
//! PC). It says nothing about the person or the PC. Only sent while "Send anonymous performance numbers" is on
//! (Settings > App Settings > App Settings); with it off the server counts by IP as before. The server keeps it only scrambled
//! together with the day (cloud/src/index.js pcKey).

use std::path::Path;

/// 32 lowercase hex characters, or None when it can't be read or made (then the check simply goes without it)
fn read_or_make(dir: &Path) -> Option<String> {
    let f = dir.join("install-number");
    if let Ok(s) = std::fs::read_to_string(&f) {
        let s = s.trim().to_string();
        if valid(&s) {
            return Some(s);
        }
    }
    let mut b = [0u8; 16];
    getrandom::getrandom(&mut b).ok()?;
    let s: String = b.iter().map(|x| format!("{x:02x}")).collect();
    std::fs::write(&f, &s).ok()?;
    Some(s)
}

fn valid(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// the header for an update check: [("x-echo-pc", number)] while the anonymous numbers are on, else nothing
pub fn header() -> Vec<(String, String)> {
    if !crate::perf::enabled() {
        return vec![];
    }
    read_or_make(&echo_core::recorder::app_dir_pub())
        .map(|n| vec![("x-echo-pc".to_string(), n)])
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn made_once_then_kept() {
        let d = std::env::temp_dir().join(format!("echo-pcid-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let a = read_or_make(&d).unwrap();
        assert!(valid(&a));
        assert_eq!(read_or_make(&d).unwrap(), a, "the same install keeps its number");
        // a broken file is replaced, never sent
        std::fs::write(d.join("install-number"), "not a number").unwrap();
        let b = read_or_make(&d).unwrap();
        assert!(valid(&b) && b != a);
        let _ = std::fs::remove_dir_all(&d);
    }
}
