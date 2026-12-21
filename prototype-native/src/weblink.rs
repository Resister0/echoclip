//! Opening a link in the browser. Windows: ShellExecute's "open", not `cmd /C start` - cmd split a link at `&` (a
//! Dropbox link's "&dl=0" ran as a command) and a hostile link could run a hidden command (16 Dec 2026, bug hunt A17).
//! Only web and mail links go out that way.

/// a link to open in the browser / mail app (nothing that runs a program)
pub fn web_link(u: &str) -> bool {
    let l = u.trim().to_ascii_lowercase();
    (l.starts_with("https://") || l.starts_with("http://") || l.starts_with("mailto:")) && !u.contains(['\r', '\n', '\0'])
}

/// What the browser gets to come to the front: Wayland programs read XDG_ACTIVATION_TOKEN, X11 ones (through
/// XWayland) DESKTOP_STARTUP_ID; nothing without a token, so an X11 session opens links as before.
#[cfg(not(windows))]
fn token_env(token: Option<&str>) -> Vec<(&'static str, String)> {
    token.filter(|t| !t.is_empty()).map(|t| vec![("XDG_ACTIVATION_TOKEN", t.to_string()), ("DESKTOP_STARTUP_ID", t.to_string())]).unwrap_or_default()
}

/// `token`: Linux Wayland, a token from Echo's window so the browser comes to the front (showkey.rs token_for_other)
pub fn open_with(u: &str, token: Option<String>) {
    if !web_link(u) {
        echo_core::recorder::log_line("open link: not a web link - not opened");
        return;
    }
    #[cfg(windows)]
    let _ = (echo_core::winutil::open_url(u), token);
    // 16 Dec 2026: the browser didn't open and nothing said so (the Flatpak on a desktop without xdg-desktop-portal:
    // the update card's Download did nothing). When xdg-open fails, the link goes on the clipboard and Echo says it.
    // xdg-open can wait until the browser closes: on a thread of its own.
    #[cfg(not(windows))]
    {
        let u = u.to_string();
        std::thread::spawn(move || {
            use std::process::Stdio;
            let mut c = std::process::Command::new("xdg-open");
            c.arg(&u).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            // 21 Dec 2026: the browser opened behind Echo (KWin keeps a window without a token back); the token is
            // passed the two ways programs read it (Wayland, and X11 programs through XWayland)
            c.envs(token_env(token.as_deref()));
            let ok = c.status().is_ok_and(|s| s.success());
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

    // 21 Dec 2026: a link from a click carries Echo's token, so the browser opens in front instead of behind
    #[cfg(not(windows))]
    #[test]
    fn the_browser_gets_the_token() {
        use super::token_env;
        assert_eq!(token_env(Some("abc")), vec![("XDG_ACTIVATION_TOKEN", "abc".to_string()), ("DESKTOP_STARTUP_ID", "abc".to_string())]);
        assert!(token_env(None).is_empty());
        assert!(token_env(Some("")).is_empty());
    }

    #[test]
    fn open_url_does_not_use_cmd() {
        assert!(web_link("https://www.dropbox.com/s/abc/clip.mp4?dl=0&raw=1"), "an & stays part of the link");
        assert!(web_link("mailto:support@echoclip.link"));
        assert!(!web_link("C:\\Windows\\System32\\calc.exe"));
        assert!(!web_link("file:///C:/x.bat"));
        assert!(!web_link("https://x.example/\r\nevil"));
    }
}
