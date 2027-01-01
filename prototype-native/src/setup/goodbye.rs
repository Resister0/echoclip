//! "Echo is being removed": the uninstaller on Windows starts Echo with --goodbye (src-tauri/windows/hooks.nsh), and this asks once why.
//! Only the window: no recorder, no tray, nothing of a running Echo is touched. Whoever picks nothing sends nothing. The removal waits for
//! this program, so every way out ends it: the button, X, two minutes without a click, no internet, no OpenGL.
//! What comes in: cloud/src/goodbye.js. "Only reinstalling" is nobody leaving and sends nothing either.
use slint::ComponentHandle;
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// (what the server counts, what the person reads)
const REASONS: [(&str, &str); 6] = [
    ("broken", "It didn't record or save"),
    ("quality", "Clips stutter or look bad"),
    ("slow", "My game ran worse"),
    ("hard", "Too hard to set up or use"),
    ("other", "I use something else"),
    ("again", "I'm only reinstalling it"),
];
/// closes by itself after this long without a click or a key
const QUIET: Duration = Duration::from_secs(120);
/// the end, whatever happens: the uninstaller has no limit of its own
const LONGEST: Duration = Duration::from_secs(900);
const SAID_MAX: usize = 500;

pub fn wanted() -> bool {
    std::env::args().nth(1).is_some_and(|a| a == "--goodbye")
}

pub fn run() {
    let _ = std::thread::Builder::new().spawn(|| {
        std::thread::sleep(LONGEST);
        std::process::exit(0);
    });
    #[cfg(windows)]
    // SAFETY: one flag of this process: when it breaks it ends at once instead of behind a box of Windows' that the uninstaller waits for.
    unsafe {
        windows_sys::Win32::System::Diagnostics::Debug::SetErrorMode(windows_sys::Win32::System::Diagnostics::Debug::SEM_NOGPFAULTERRORBOX)
    };
    crate::rec_core::early_env();
    // without the server nothing could be sent, and it can say that nobody is to be asked (switch off:goodbye)
    if !asks(crate::lib_net::request("GET", &format!("{}/goodbye", crate::lib_net::ec_api()), vec![], None, 3)) {
        return;
    }
    crate::popup::select_backend();
    crate::i18n::set_lang(&crate::i18n::saved_lang());
    let Some((reason, said, log)) = ask() else { return };
    let Some(mut body) = body(reason, &said, log, had(), crate::specs::sys_gpu()) else { return };
    if log {
        // the log goes the way "Send log" does and only its link is kept with the answer
        let text = serde_json::json!({ "text": log_text(), "version": crate::lib_set::app_version(), "os": if cfg!(windows) { "Windows" } else { "Linux" } });
        let link = send("/log", &text, 10).ok().and_then(|(_, t)| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v["url"].as_str().map(String::from));
        body["log"] = link.unwrap_or_default().into();
    }
    let _ = send("/goodbye", &body, 5);
}

/// without a sign-in: the answer belongs to nobody
fn send(path: &str, body: &serde_json::Value, seconds: u64) -> Result<(u16, String), String> {
    crate::lib_net::request("POST", &format!("{}{path}", crate::lib_net::ec_api()), vec![("content-type".into(), "application/json".into())], Some(body.to_string()), seconds)
}

fn asks(answer: Result<(u16, String), String>) -> bool {
    answer.ok().filter(|(code, _)| *code == 200).and_then(|(_, t)| serde_json::from_str::<serde_json::Value>(&t).ok()).is_some_and(|v| v["ask"] == true)
}

/// the window, until "Remove Echo" is clicked: (reason, text, with the log). None = closed another way, or no window possible here
fn ask() -> Option<(Option<usize>, String, bool)> {
    let w = crate::GoodbyeWin::new().ok()?;
    crate::i18n::hook_goodbye(&w);
    w.set_reasons(slint::ModelRc::new(slint::VecModel::from(REASONS.map(|(_, t)| slint::SharedString::from(t)).to_vec())));
    let last = Rc::new(Cell::new(Instant::now()));
    w.on_touched({
        let last = last.clone();
        move || last.set(Instant::now())
    });
    w.on_help(|| crate::open_url(crate::lib_net::DISCORD));
    // only this button sends: the X, or nobody there for two minutes, is no answer
    let said_so = Rc::new(Cell::new(false));
    w.on_remove({
        let said_so = said_so.clone();
        move || {
            said_so.set(true);
            let _ = slint::quit_event_loop();
        }
    });
    let t = slint::Timer::default();
    t.start(slint::TimerMode::Repeated, Duration::from_secs(5), move || {
        if last.get().elapsed() >= QUIET {
            let _ = slint::quit_event_loop();
        }
    });
    let _snap = snap_hook(&w);
    w.run().ok()?;
    let _ = w.hide();
    if !said_so.get() {
        return None;
    }
    Some((usize::try_from(w.get_picked()).ok(), w.get_said().to_string(), w.get_log()))
}

/// test hook (snap.sh): ECHO_CARD_SNAP=<folder> = a picture of the window every 1.5 s, "click x y" in its move.txt first
fn snap_hook(w: &crate::GoodbyeWin) -> Option<slint::Timer> {
    use slint::platform::{PointerEventButton as B, WindowEvent as E};
    let (dir, w, t) = (std::path::PathBuf::from(std::env::var_os("ECHO_CARD_SNAP")?), w.as_weak(), slint::Timer::default());
    t.start(slint::TimerMode::Repeated, Duration::from_millis(1500), move || {
        let Some(w) = w.upgrade() else { return };
        let to = std::fs::read_to_string(dir.join("move.txt")).unwrap_or_default();
        let _ = std::fs::remove_file(dir.join("move.txt"));
        if let [x, y] = to.split_whitespace().filter_map(|v| v.parse().ok()).collect::<Vec<f32>>()[..] {
            let (position, button) = (slint::LogicalPosition::new(x, y), B::Left);
            for e in [E::PointerMoved { position }, E::PointerPressed { position, button }, E::PointerReleased { position, button }] {
                w.window().dispatch_event(e);
            }
        }
        if let Ok(b) = w.window().take_snapshot() {
            let _ = image::RgbaImage::from_raw(b.width(), b.height(), b.as_bytes().to_vec()).map(|im| im.save(dir.join("snap.png")));
        }
    });
    Some(t)
}

/// what goes out, None = nothing was said
fn body(reason: Option<usize>, said: &str, log: bool, had: &str, (sys, gpu): (String, String)) -> Option<serde_json::Value> {
    let key = reason.and_then(|i| REASONS.get(i)).map_or("", |r| r.0);
    let said: String = said.trim().chars().take(SAID_MAX).collect();
    if key == "again" || (key.is_empty() && said.is_empty() && !log) {
        return None;
    }
    Some(serde_json::json!({ "why": key, "said": said, "had": had, "v": crate::lib_set::app_version(), "sys": sys, "gpu": gpu }))
}

/// how long Echo was there, roughly: "day", "week", "month" or "more" ("" = not known). The file is made at the first look for updates
fn had() -> &'static str {
    let made = std::fs::metadata(echo_core::recorder::app_dir_pub().join("install-counted")).and_then(|m| m.modified()).ok();
    made.and_then(|t| t.elapsed().ok()).map_or("", about)
}

fn about(d: Duration) -> &'static str {
    match d.as_secs() / 86_400 {
        0 => "day",
        1..=6 => "week",
        7..=30 => "month",
        _ => "more",
    }
}

fn log_text() -> String {
    let all = std::fs::read_to_string(echo_core::recorder::log_path()).unwrap_or_default();
    let l: Vec<&str> = all.lines().collect();
    let text = format!(
        "Echo {} - sent while it was removed, {}\n\n--- this PC ---\n{}\n--- log ---\n{}\n\n--- native app log ---\n{}\n",
        crate::lib_set::app_version(),
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        crate::pcinfo::summary(),
        l[l.len().saturating_sub(400)..].join("\n"),
        crate::lib_net::log_tail(400, 120_000)
    );
    echo_core::logprivacy::hide_home(&crate::lib_net::redact_emails(&text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pc() -> (String, String) {
        ("Windows 11".into(), "RTX 3060".into())
    }

    #[test]
    fn nothing_said_sends_nothing() {
        assert_eq!(body(None, "  \n", false, "day", pc()), None);
        let again = REASONS.iter().position(|r| r.0 == "again").unwrap();
        assert_eq!(body(Some(again), "a word", true, "day", pc()), None, "a new install is nobody leaving");
        assert_eq!(body(Some(99), "", false, "day", pc()), None);
    }

    #[test]
    fn what_goes_out() {
        let b = body(Some(0), &format!(" {} ", "é".repeat(900)), false, "week", pc()).unwrap();
        assert_eq!((b["why"].as_str(), b["had"].as_str()), (Some("broken"), Some("week")));
        assert_eq!(b["said"].as_str().unwrap().chars().count(), SAID_MAX);
        assert_eq!(body(None, "no key worked", false, "", pc()).unwrap()["why"], "");
        assert_eq!(body(None, "", true, "", pc()).unwrap()["said"], "", "the log alone says something too");
    }

    #[test]
    fn how_long_it_was_there() {
        let days = |n: u64| about(Duration::from_secs(n * 86_400 + 60));
        assert_eq!([days(0), days(1), days(6), days(7), days(30), days(31)], ["day", "week", "week", "month", "month", "more"]);
    }

    #[test]
    fn only_a_clear_yes_from_the_server_asks() {
        assert!(asks(Ok((200, r#"{"ask":true}"#.into()))));
        for no in [Ok((200, r#"{"ask":false}"#.to_string())), Ok((404, "{}".into())), Ok((200, "<html>".into())), Ok((503, r#"{"ask":true}"#.into())), Err("no internet".into())] {
            assert!(!asks(no));
        }
    }
}
