//! The Download button of a clip on the Community page: the video goes into the Downloads folder under its own name, a file
//! that is there already stays.
use crate::notes::{prog_box, prog_done, prog_set, say, say_act, Kind};
use std::path::{Path, PathBuf};

/// a file name from a clip's title: no signs a system doesn't take, no dots or spaces at its ends, 80 letters at most (180 bytes: Linux
/// stops at 255, and an emoji is 4), and not one of the names Windows keeps for itself
fn name(title: &str) -> String {
    let s: String = title.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    let mut s: String = s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
    while s.len() > 180 {
        s.pop();
    }
    let s = s.trim_matches(['.', ' ']);
    let first = s.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let port = first.len() == 4 && (first.starts_with("COM") || first.starts_with("LPT")) && first.ends_with(|c: char| c.is_ascii_digit());
    if s.is_empty() {
        "Echo clip".into()
    } else if port || ["CON", "PRN", "AUX", "NUL"].contains(&first.as_str()) {
        format!("_{s}")
    } else {
        s.into()
    }
}

/// a free name and its .part file, made right away: two downloads that start together never get the same one
fn free(dir: &Path, stem: &str) -> Result<(PathBuf, PathBuf), String> {
    for n in 1..1000 {
        let file = if n == 1 { format!("{stem}.mp4") } else { format!("{stem} ({n}).mp4") };
        let (to, part) = (dir.join(&file), dir.join(format!("{file}.part")));
        if to.exists() {
            continue;
        }
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&part) {
            Ok(_) => return Ok((to, part)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists).to_string())
}

thread_local! {
    /// the clips on their way: a second press doesn't fetch one twice
    static NOW: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(vec![]) };
}

pub fn start(url: String, title: String) {
    if NOW.with(|n| n.borrow().contains(&url)) {
        return;
    }
    NOW.with(|n| n.borrow_mut().push(url.clone()));
    let of = url.clone();
    let pb = prog_box("Downloading the clip…");
    prog_set(pb, None, None, Some(-1.0));
    crate::lib_net::bg(
        move || -> Result<PathBuf, String> {
            let dir = echo_core::settings::downloads_dir();
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let (to, part) = free(&dir, &name(&title))?;
            let r = crate::lib_net::download(&url, &part).and_then(|_| std::fs::rename(&part, &to).map_err(|e| e.to_string()));
            if r.is_err() {
                let _ = std::fs::remove_file(&part);
            }
            r.map(|_| to)
        },
        move |r| {
            prog_done(pb, 300);
            NOW.with(|n| n.borrow_mut().retain(|u| *u != of));
            match r {
                Ok(f) => {
                    say_act(Kind::Done, "Clip downloaded", "Show in folder", move || crate::show_in_folder(&f));
                }
                Err(e) => {
                    crate::lib_net::log_line(&format!("clip download failed: {e}"));
                    say(Kind::Err, "Couldn't download this clip - try again in a moment");
                }
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_becomes_a_name_every_system_takes() {
        assert_eq!(name("Ace: \"last\" round / 1v5?"), "Ace last round 1v5");
        assert_eq!(name("..\\..\\x"), "x");
        assert_eq!(name(" ... "), "Echo clip");
        assert_eq!(name(&"é".repeat(200)).chars().count(), 80);
        assert_eq!(name(&"🔥".repeat(80)).len(), 180);
        assert_eq!((name("con"), name("Com1.x"), name("Console")), ("_con".into(), "_Com1.x".into(), "Console".into()));
    }

    #[test]
    fn a_file_that_is_there_stays() {
        let d = std::env::temp_dir().join(format!("echo-getclip-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("Ace.mp4"), "mine").unwrap();
        let to = |stem| free(&d, stem).unwrap().0;
        assert_eq!(to("Ace"), d.join("Ace (2).mp4"));
        assert_eq!(to("Ace"), d.join("Ace (3).mp4"), "the first one is still on its way");
        assert_eq!(to("v1.5 win"), d.join("v1.5 win.mp4"));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
