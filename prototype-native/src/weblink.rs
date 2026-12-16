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
    // 16 Dec 2026: the browser didn't open and nothing said so (the Flatpak on a desktop without xdg-desktop-portal:
    // the update card's Download did nothing). When xdg-open fails, the link goes on the clipboard and Echo says it.
    // xdg-open can wait until the browser closes: on a thread of its own.
    #[cfg(not(windows))]
    {
        let u = u.to_string();
        std::thread::spawn(move || {
            use std::process::Stdio;
            let ok = std::process::Command::new("xdg-open").arg(&u).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
                .status().is_ok_and(|s| s.success());
            if !ok {
                let copied = crate::lib_net::copy_text(&u).is_ok();
                echo_core::recorder::log_line(&format!("open link: the browser didn't open (xdg-open failed) - {}", if copied { "link copied" } else { "couldn't copy it either" }));
                if copied {
                    crate::rec_core::push(crate::rec_core::Ev::Toast(format!("Link copied - {u}")));
                }
            }
        });
    }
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
