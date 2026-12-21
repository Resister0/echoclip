//! Which clips folders Settings refuses (a whole drive, the home folder itself, system folders) - and, since 17 Dec
//! 2026, which it allows: a folder on a second drive under /run/media/<user>/<drive> and a folder picked in the
//! Flatpak (/run/user/<uid>/doc/<id>/...), both refused as "a system folder" before.

/// Echo's clips-folder rule - refuse a drive root, the home folder itself and system folders
pub fn bad_clips_dir(p: &str) -> Option<String> {
    if p.is_empty() {
        return Some("Pick a folder for your clips".into());
    }
    let path = std::path::Path::new(p);
    if !path.is_absolute() {
        return Some("Use a full path, e.g. D:\\Clips".into());
    }
    let low = p.replace('\\', "/").trim_end_matches('/').to_lowercase();
    // "C:" / "/" / "/mnt/d": a whole drive
    if path.parent().is_none() || low.len() <= 2 || (low.starts_with("/mnt/") && low.matches('/').count() == 2) {
        return Some("Pick a folder, not a whole drive - e.g. D:\\Clips".into());
    }
    // 17 Dec 2026: second drives mount at /run/media/<user>/<drive> (Fedora, Arch, openSUSE, the Steam Deck's SD card) and
    // a folder picked in the Flatpak comes back as /run/user/<uid>/doc/<id>/<name> - both were "a system folder"
    let segs: Vec<&str> = low.split('/').collect();
    if cfg!(not(windows)) && low.starts_with("/run/media/") {
        return match segs.len() {
            0..=4 => Some("That's a system folder - pick a folder of your own, e.g. Videos/EchoClips".into()),
            5 => Some("Pick a folder, not a whole drive - e.g. a Clips folder on it".into()),
            _ => None,
        };
    }
    if cfg!(not(windows)) && low.starts_with("/run/user/") && segs.get(4) == Some(&"doc") && segs.len() >= 7 {
        return None;
    }
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_default().replace('\\', "/").trim_end_matches('/').to_lowercase();
    if !home.is_empty() && low == home {
        return Some("Pick a folder inside your home folder (e.g. Videos/EchoClips), not the home folder itself".into());
    }
    let env = |k: &str| std::env::var(k).unwrap_or_default().replace('\\', "/").trim_end_matches('/').to_lowercase();
    let mut sys: Vec<String> = vec![env("SystemRoot"), env("ProgramFiles"), env("ProgramFiles(x86)"), env("ProgramData"), env("APPDATA"), env("LOCALAPPDATA")];
    sys.extend(["c:/windows", "c:/program files", "c:/program files (x86)", "c:/programdata"].map(String::from));
    if cfg!(not(windows)) {
        sys.extend(["/usr", "/etc", "/bin", "/sbin", "/lib", "/lib64", "/boot", "/dev", "/proc", "/sys", "/var", "/opt", "/root", "/run", "/tmp", "/home", "/media", "/mnt"].map(String::from));
    }
    if sys.iter().filter(|s| !s.is_empty()).any(|s| low == *s || (low.starts_with(&format!("{s}/")) && !s.ends_with("/tmp") && s != "/home" && s != "/media" && s != "/mnt" && s != "/root" && s != "/var" && s != "/opt")) {
        return Some("That's a system folder - pick a folder of your own, e.g. Videos/EchoClips".into());
    }
    None
}

#[cfg(all(test, target_os = "linux"))]
mod clips_dir_tests {
    #[test]
    fn second_drives_and_flatpak_folders_are_allowed() {
        use super::bad_clips_dir as bad;
        assert_eq!(bad("/run/media/ana/Games/Clips"), None, "a folder on a second drive");
        assert!(bad("/run/media/ana/Games").is_some(), "the whole drive");
        assert!(bad("/run/media/ana").is_some() && bad("/run/media").is_some());
        assert_eq!(bad("/run/user/1000/doc/ab12cd/Clips"), None, "a folder picked in the Flatpak");
        assert!(bad("/run/user/1000").is_some() && bad("/run/lock").is_some() && bad("/run").is_some());
    }
}
