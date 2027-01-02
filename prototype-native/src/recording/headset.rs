//! Tells the owner of a Bluetooth headset once why their game sounds worse: Echo records its microphone (echo-core's handsfree.rs
//! decides when that is sure). Which headsets were told about stays in a file, so nobody reads it twice.

use echo_core::{recorder::handsfree, settings::data_dir};
use std::path::Path;

/// true = this one wasn't told about yet; it is from now on
fn first_time(file: &Path, name: &str) -> bool {
    let old = std::fs::read_to_string(file).unwrap_or_default();
    if old.lines().any(|l| l == name) {
        return false;
    }
    // it can't be kept: rather say nothing than say it at every start
    std::fs::write(file, format!("{old}{name}\n")).is_ok()
}

/// every look of the watch loop
pub fn look() {
    let Some(name) = handsfree::take() else { return };
    if first_time(&data_dir().join("headsets-told.txt"), &name) {
        crate::rec_core::toast("Your headset is in call quality", "Bluetooth headsets sound worse while their microphone is recorded. Settings > Audio lets you pick another microphone", false);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn each_headset_is_told_about_once() {
        let f = std::env::temp_dir().join(format!("echo-headsets-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&f);
        assert!(super::first_time(&f, "WH-1000XM4") && !super::first_time(&f, "WH-1000XM4"));
        assert!(super::first_time(&f, "Buds") && !super::first_time(&f, "WH-1000XM4") && !super::first_time(&f, "Buds"));
        let _ = std::fs::remove_file(&f);
        assert!(!super::first_time(std::path::Path::new("/nowhere/at/all.txt"), "Buds"), "it can't be kept");
    }
}
