//! Serious errors, told to echoclip.link by themselves (20 Dec 2026): Echo couldn't record, save a clip or start its
//! player, or it crashed. One short line each - the error text without folders and names, the version, the system, the
//! graphics card - so a PC where nothing works is seen before its owner writes to anyone. Never a log.
//! The same error once a day, five a day in all. Nothing with "Send anonymous performance numbers" off, from a build made
//! by hand, or with the server switch off:error_reports.
//! What isn't a fault of Echo's (a closed question, a full disk) is left out.
use std::path::{Path, PathBuf};

const A_DAY: usize = 5;

/// What a person did or has to do; the message on screen says it already.
const THEIRS: [&str; 9] = [
    "was closed", "Cancelled", "cancelled", "isn't installed", "No space left", "not enough space", "disk is full",
    "Nothing to save", "Not recording",
];

/// Quoted names go ('Minecraft 2026-12-20', "My clip", and `My clip` as Rust's own crash texts write it): a quote that
/// starts a word and ends one. "couldn't" stays.
fn unquote(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let edge = |i: Option<&char>| i.is_none_or(|x| !x.is_alphanumeric());
    let (mut out, mut i) = (String::new(), 0);
    while i < c.len() {
        if matches!(c[i], '\'' | '"' | '`') && edge(i.checked_sub(1).and_then(|p| c.get(p))) {
            if let Some(end) = (i + 1..c.len()).find(|&e| c[e] == c[i] && edge(c.get(e + 1))) {
                out.push_str("<name>");
                i = end + 1;
                continue;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

/// the text as it goes out, None = nothing to tell
fn clean(text: &str) -> Option<String> {
    if THEIRS.iter().any(|t| text.contains(t)) {
        return None;
    }
    // names first: a path with spaces inside quotes goes as a whole
    let s = echo_core::failtext::boil(&unquote(text));
    (s != "no error text").then(|| s.chars().take(400).collect())
}

/// "day\nkey\nkey…" of what went out today -> the new text of that file, None = not this one
fn due(old: &str, today: &str, key: &str) -> Option<String> {
    let mut l = old.lines();
    let mut sent: Vec<&str> = if l.next() == Some(today) { l.collect() } else { vec![] };
    if sent.len() >= A_DAY || sent.contains(&key) {
        return None;
    }
    sent.push(key);
    Some(format!("{today}\n{}", sent.join("\n")))
}

fn sent_file() -> PathBuf {
    echo_core::recorder::app_dir_pub().join("errors-told")
}

/// kind = record, save, player or crash (errreports.js KINDS)
pub fn tell(kind: &'static str, text: &str) {
    let ver = crate::lib_set::app_version();
    if ver == "0.1.0" || !crate::perf::enabled() || crate::crashmark::off("error_reports") {
        return;
    }
    let Some(err) = clean(text) else { return };
    std::thread::spawn(move || {
        // one at a time: two errors at the same moment would both read the same file
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let f = sent_file();
        let Some(new) = due(&std::fs::read_to_string(&f).unwrap_or_default(), &today, &format!("{kind} {err}")) else { return };
        // written before it's sent: without internet it isn't tried again and again
        if std::fs::write(&f, new).is_err() {
            return;
        }
        let (sys, gpu) = crate::specs::sys_gpu();
        let body = serde_json::json!({ "kind": kind, "err": err, "v": ver, "os": if cfg!(windows) { "windows" } else { "linux" }, "sys": sys, "gpu": gpu });
        let r = crate::lib_net::request("POST", &format!("{}/app/error", crate::lib_net::ec_api()), vec![("content-type".into(), "application/json".into())], Some(body.to_string()), 10);
        echo_core::recorder::log_line(&format!("error report ({kind}): {}", match r { Ok((c, _)) => format!("sent, {c}"), Err(e) => format!("not sent, {e}") }));
    });
}

/// the recorder log's last line that starts with `what` ("" = none in its last 16 KB)
pub fn last_line(what: &str) -> String {
    let t = std::fs::read(echo_core::recorder::log_path()).unwrap_or_default();
    let t = String::from_utf8_lossy(&t[t.len().saturating_sub(16 * 1024)..]).to_string();
    t.lines().rev().find(|l| l.starts_with(what)).unwrap_or("").to_string()
}

/// A failed save's text, with ffmpeg's last words when ffmpeg was asked. With an empty buffer it never was: the line in
/// the log is from an earlier save, and "s302m frame has invalid header" looked like a new error (22 Dec 2026).
pub fn save_text(e: &str, ffmpeg: impl FnOnce() -> String) -> String {
    if e.to_lowercase().starts_with("buffer") { e.to_string() } else { format!("{e}\n{}", ffmpeg()) }
}

// A crash is told at the next start: the panic hook only leaves its words.
fn crash_file() -> PathBuf {
    echo_core::recorder::app_dir_pub().join("crash-words")
}

/// the panic hook: "in edui.rs:120: index out of bounds…" (quietly - Echo is already going down)
pub fn crashed(info: &std::panic::PanicHookInfo) {
    let what = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
    let at = info.location().map(|l| place(l.file(), l.line())).unwrap_or_default();
    let _ = std::fs::write(crash_file(), format!("crash at {at}: {}", what.lines().next().unwrap_or("")));
}

/// the file's name and line, not the folder it was built in
fn place(file: &str, line: u32) -> String {
    format!("{} line {line}", file.rsplit(['/', '\\']).next().unwrap_or(file))
}

/// at start, once the server's switches are known (a minute in)
pub fn tell_last_crash() {
    if let Some(t) = take(&crash_file()) {
        tell("crash", &t);
    }
}

fn take(f: &Path) -> Option<String> {
    let t = std::fs::read_to_string(f).ok()?;
    let _ = std::fs::remove_file(f);
    Some(t).filter(|t| !t.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_and_names_are_taken_out() {
        let c = clean("Couldn't write '/home/anna/My Videos/Secret plan.mp4': Permission denied").unwrap();
        assert!(!c.contains("anna") && !c.contains("Secret") && c.contains("Permission denied"), "{c}");
        let c = clean("save: ffmpeg: [in#0 @ 000001d06bafc080] Impossible to open 'C:\\Users\\Anna\\seg_0001.ts' | Error opening input").unwrap();
        assert!(!c.contains("Anna") && !c.contains("000001d06bafc080") && c.contains("Impossible to open <name>"), "{c}");
        let c = clean("crash at x.rs line 3: byte index 2 is not a char boundary; it is inside 'é' (bytes 1..3) of `Séance with Anna`").unwrap();
        assert!(!c.contains("Anna") && c.contains("not a char boundary"), "{c}");
        assert_eq!(unquote("it couldn't open \"a b\" and 'c', wasn't it"), "it couldn't open <name> and <name>, wasn't it");
    }

    #[test]
    fn what_the_person_did_isnt_told() {
        for t in ["Recorder failed to start: the question which screen to share was closed", "Recorder failed to start: gpu-screen-recorder isn't installed", "write failed: No space left on device"] {
            assert_eq!(clean(t), None, "{t}");
        }
        assert!(clean("Recorder failed to start: no video encoder worked on this PC").is_some());
    }

    #[test]
    fn an_empty_buffer_brings_no_old_ffmpeg_line() {
        let old = || "save: ffmpeg: [s302m] frame has invalid header".to_string();
        let e = "Buffer is empty - recording isn't running. Check the ffmpeg log.";
        assert_eq!(save_text(e, old), e);
        assert_eq!(save_text("ffmpeg failed to join the clip", old), "ffmpeg failed to join the clip\nsave: ffmpeg: [s302m] frame has invalid header");
    }

    #[test]
    fn the_same_error_once_a_day_and_five_in_all() {
        let one = due("", "2026-12-20", "record a").unwrap();
        assert_eq!(one, "2026-12-20\nrecord a");
        assert_eq!(due(&one, "2026-12-20", "record a"), None);
        assert_eq!(due(&one, "2026-12-21", "record a").unwrap(), "2026-12-21\nrecord a");
        let mut t = one;
        for k in ["b", "c", "d", "e"] {
            t = due(&t, "2026-12-20", k).unwrap();
        }
        assert_eq!(due(&t, "2026-12-20", "f"), None);
    }

    #[test]
    fn a_crash_says_where_without_the_build_folder() {
        assert_eq!(place("C:\\a\\Echo\\src\\edui.rs", 12), "edui.rs line 12");
        assert_eq!(place("src/edui.rs", 12), "edui.rs line 12");
        assert_eq!(clean("crash at edui.rs line 12: index out of bounds: the len is 3").unwrap(), "crash at edui.rs line 12: index out of bounds: the len is 3");
    }
}
