//! Which clips folders Settings refuses (a whole drive, the home folder itself, system folders) - and, since 17 Dec
//! 2026, which it allows: a folder on a second drive under /run/media/<user>/<drive> and a folder picked in the
//! Flatpak (/run/user/<uid>/doc/<id>/...), both refused as "a system folder" before. A folder Echo may not write into is refused too:
//! it was taken without a word, and every clip after it couldn't be saved.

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

/// The same for the replay buffer. A whole drive is fine there: Echo makes a folder of its own in it (bufplace.rs)
pub fn bad_buffer_dir(p: &str, clips: &str) -> Option<String> {
    let (dir, clips) = (std::path::Path::new(p), std::path::Path::new(clips));
    if dir.starts_with(clips) && !clips.as_os_str().is_empty() {
        return Some("Pick a folder outside your clips folder.".into()); // the library would look at it every two seconds
    }
    let drive = bad_clips_dir(p).is_some_and(|w| w.contains("not a whole drive")) && dir != std::path::Path::new("/");
    if !dir.is_dir() || echo_core::bufplace::wrong_place(dir) || !(drive || bad_clips_dir(p).is_none()) {
        return Some("The replay buffer can't go there. Pick a folder on a drive in this PC.".into());
    }
    no_writing(p)
}

/// The folder is there: may Echo write into it? A drive that belongs to another account or is mounted read-only opens fine and refuses every clip
/// (29 Dec 2026, an error report from Bazzite), and Windows' ransomware protection does the same to Videos. Only the system's own no counts,
/// a full drive isn't one
pub fn no_writing(p: &str) -> Option<String> {
    let dir = std::path::Path::new(p);
    let e = echo_core::recorder::sidewrite::echo_can(dir).err()?;
    let no = e.kind() == std::io::ErrorKind::ReadOnlyFilesystem || echo_core::recorder::keptclips::refused(&e, dir);
    no.then(|| CLOSED.into())
}

pub const CLOSED: &str = "Echo can't write into that folder. Pick another one.";

#[cfg(all(test, target_os = "linux"))]
mod clips_dir_tests {
    #[test]
    fn a_folder_echo_may_not_write_into_is_refused() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("echo-nowrite-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.to_string_lossy().into_owned();
        assert_eq!(super::no_writing(&p), None);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "nothing stays behind");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let said = super::no_writing(&p);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(said.is_some());
        assert_eq!(super::no_writing("/nowhere/at/all"), None, "a folder that isn't there has its own message");
        assert!(include_str!("settings.rs").contains("clipsdir::no_writing(&p)"));
    }
    #[test]
    fn the_buffer_goes_anywhere_on_a_drive_but_not_into_the_clips() {
        use super::bad_buffer_dir as bad;
        // the tests' own folder: /tmp is memory, and that is no place either
        let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join(format!("echo-bufdir-{}", std::process::id()));
        std::fs::create_dir_all(d.join("clips/sub")).unwrap();
        let p = |s: &str| d.join(s).to_string_lossy().into_owned();
        assert_eq!(bad(&p(""), &p("clips")), None);
        assert!(bad(&p("clips"), &p("clips")).unwrap().contains("outside") && bad(&p("clips/sub"), &p("clips")).is_some());
        assert!(bad(&p("nowhere"), "").is_some() && bad("/", "").is_some() && bad("/usr/share", "").is_some() && bad("/dev/shm", "").is_some());
        std::fs::remove_dir_all(&d).unwrap();
    }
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
