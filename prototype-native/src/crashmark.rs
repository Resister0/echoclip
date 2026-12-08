//! After a crash, Echo's next update check says so once ("cr=1", no ID), so echoclip.link can count how many PCs each
//! version crashed on and warn when a new version is worse (the crash-free rate per version). The panic hook leaves
//! a small file; the update check takes it away. Nothing is sent when the anonymous numbers are off in Settings > About.
//! Also here: `off()` - a feature the server switched off (its update answer's "flags" list, see autoclip::set_flags).
use std::path::{Path, PathBuf};

fn mark_file() -> PathBuf {
    echo_core::recorder::app_dir_pub().join("crashed")
}

/// the panic hook: leave the mark (quietly - Echo is already going down)
pub fn mark() {
    let _ = std::fs::write(mark_file(), b"1");
}

/// for the update check: true once after a crash when the numbers may be sent; the mark goes either way
pub fn take(numbers_on: bool) -> bool {
    take_from(&mark_file(), numbers_on)
}

fn take_from(f: &Path, numbers_on: bool) -> bool {
    std::fs::remove_file(f).is_ok() && numbers_on
}

/// the flag name that switches a feature off on the server: "off:<feature>" (any version) - the server also knows
/// "off:<feature>@<version>" and sends it as the plain name to that version only
fn off_name(feature: &str) -> String {
    format!("off:{feature}")
}

/// has the server switched this feature off? A new risky feature checks this where it starts, so a bad one can be
/// stopped from the admin page within minutes, without a new version.
pub fn off(feature: &str) -> bool {
    crate::autoclip::allowed(&off_name(feature))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_is_told_once_and_only_with_numbers_on() {
        let d = std::env::temp_dir().join(format!("echo_crashmark_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("crashed");
        assert!(!take_from(&f, true));
        std::fs::write(&f, b"1").unwrap();
        assert!(take_from(&f, true));
        assert!(!take_from(&f, true));
        std::fs::write(&f, b"1").unwrap();
        assert!(!take_from(&f, false));
        assert!(!f.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn off_switch_names() {
        assert_eq!(off_name("smart_bitrate"), "off:smart_bitrate");
    }
}
