//! Opening folders: "Show in folder" on a clip (the file manager with the clip selected) and every "Open folder"
//! button. Linux tries the file manager over D-Bus, the Flatpak's portal and xdg-open, and copies the path with a toast
//! when nothing opens it (17 Dec 2026: the Flatpak on a desktop without a portal did nothing).

pub fn show_in_folder(p: &std::path::Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", p.display())).spawn();
    }
    #[cfg(not(windows))]
    {
        // the file manager opens WITH the clip selected (org.freedesktop.FileManager1.ShowItems - Dolphin, Nautilus,
        // Nemo, Thunar), then the Flatpak's OpenURI portal: echo-core's linuxutil::show_in_folder. 17 Dec 2026: this was a
        // second copy (dbus-send, then xdg-open) that never tried the portal's folder opener, and when nothing answered
        // the button did nothing. Then xdg-open on the folder; if that fails too the folder's path is copied and Echo says so.
        let p = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        std::thread::spawn(move || {
            if echo_core::linuxutil::show_in_folder(&p) {
                return;
            }
            if let Some(d) = p.parent() {
                open_dir_fallback(d);
            }
        });
    }
}

/// Every "Open folder" button (the library's, Settings > Open clips folder, a sidebar folder's, Screenshots'): Windows
/// = Explorer; Linux = the Flatpak's portal, xdg-open, else the path is copied with a toast. 17 Dec 2026: four of them
/// ran a bare xdg-open and did nothing where it fails (the Flatpak on a desktop without a portal).
pub fn open_folder(d: &std::path::Path) {
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(d).spawn();
    #[cfg(not(windows))]
    {
        let d = d.to_path_buf();
        std::thread::spawn(move || {
            if echo_core::linuxutil::in_flatpak() && echo_core::linuxutil::show_in_folder(&d) {
                return;
            }
            open_dir_fallback(&d);
        });
    }
}

/// xdg-open on a folder (waits for it: run on a worker), else its path on the clipboard and a toast
#[cfg(not(windows))]
fn open_dir_fallback(d: &std::path::Path) {
    let opened = std::process::Command::new("xdg-open").arg(d).stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
    if !opened {
        let dir = d.to_string_lossy().to_string();
        echo_core::recorder::log_line("folder: no file manager, portal or xdg-open answered - path copied");
        if crate::lib_net::copy_text(&dir).is_ok() {
            crate::rec_core::push(crate::rec_core::Ev::Toast(format!("Couldn't open the folder - its path is copied: {dir}")));
        }
    }
}

#[cfg(test)]
mod tests {
    /// every folder / link opener goes through this file or weblink.rs, so none can skip the fallback again
    #[test]
    fn no_bare_xdg_open_outside_the_helpers() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let (mut bad, mut seen, mut dirs) = (Vec::new(), 0, vec![src]);
        while let Some(d) = dirs.pop() {
            for f in std::fs::read_dir(d).unwrap().flatten().map(|e| e.path()) {
                let n = f.file_name().unwrap().to_string_lossy().into_owned();
                if f.is_dir() {
                    dirs.push(f);
                } else if n.ends_with(".rs") && n != "folders.rs" && n != "weblink.rs" {
                    seen += 1;
                    let t = std::fs::read_to_string(&f).unwrap();
                    if t.lines().any(|l| l.contains("Command::new(\"xdg-open\")") && !l.trim_start().starts_with("//")) {
                        bad.push(n);
                    }
                }
            }
        }
        assert!(seen > 200, "only {seen} files read");
        assert!(bad.is_empty(), "bare xdg-open in {bad:?}");
    }
}
