//! Opening a link in the browser. Windows: ShellExecute's "open", not `cmd /C start` - cmd split a link at `&` (a
//! Dropbox link's "&dl=0" ran as a command) and a hostile link could run a hidden command (16 Dec 2026, bug hunt A17).
//! Only web and mail links go out that way.

/// a link to open in the browser / mail app (nothing that runs a program)
pub fn web_link(u: &str) -> bool {
    let l = u.trim().to_ascii_lowercase();
    (l.starts_with("https://") || l.starts_with("http://") || l.starts_with("mailto:")) && !u.contains(['\r', '\n', '\0'])
}

pub fn open(u: &str) {
    if !web_link(u) {
        echo_core::recorder::log_line("open link: not a web link - not opened");
        return;
    }
    #[cfg(windows)]
    let _ = echo_core::winutil::open_url(u);
    #[cfg(not(windows))]
    let _ = crate::bgwork::spawn_reaped(std::process::Command::new("xdg-open").arg(u)); // reaped
}

#[cfg(test)]
mod tests {
    use super::web_link;

    #[test]
    fn open_url_does_not_use_cmd() {
        assert!(web_link("https://www.dropbox.com/s/abc/clip.mp4?dl=0&raw=1"), "an & stays part of the link");
        assert!(web_link("mailto:support@echoclip.link"));
        assert!(!web_link("C:\\Windows\\System32\\calc.exe"));
        assert!(!web_link("file:///C:/x.bat"));
        assert!(!web_link("https://x.example/\r\nevil"));
    }
}
