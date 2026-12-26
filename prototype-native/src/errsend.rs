//! Serious errors, told to echoclip.link by themselves (20 Dec 2026): Echo couldn't record, save a clip or start its
//! player, or it crashed. One short line each - the error text without folders and names, the version, the system, the
//! graphics card - so a PC where nothing works is seen before its owner writes to anyone. Never a log.
//! The same error once a day, five a day in all. Nothing with "Send anonymous performance numbers" off, from a build made
//! by hand, or with the server switch off:error_reports.
//! What isn't a fault of Echo's (a closed question, a full disk) is left out.
use echo_core::recorder::{log_line, Recorder};
use std::path::{Path, PathBuf};
use std::time::Duration;

const A_DAY: usize = 5;
/// the server takes this many characters
const MOST: usize = 400;
/// one that couldn't be sent goes once more after this long
const LATER: Duration = Duration::from_secs(600);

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

/// The clips folder, and a clip in it, where nothing quotes them: ffmpeg writes "Error opening output <folder>/Counter-Strike 2/...", and
/// only the words with a folder's sign in them go in `clean_line`. The rest of the game's name and the clip's time stayed.
fn no_clips(text: &str, clips: &str) -> String {
    const END: &str = ".saving.tmp"; // a clip on its way (save.rs)
    if clips.is_empty() {
        return text.into();
    }
    let mut parts = text.split(clips);
    let mut out = parts.next().unwrap_or("").to_string();
    for p in parts {
        let line = p.find('\n').unwrap_or(p.len());
        out.push_str("<name>");
        out.push_str(p[..line].find(END).map_or(p, |i| &p[i + END.len()..]));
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
    (s != "no error text").then(|| s.chars().take(MOST).collect())
}

/// Several short texts as they go out: all of them, in this order. `clean` keeps three lines and puts the ones that sound like an error first.
fn clean_parts(parts: &[String]) -> Option<String> {
    if parts.iter().any(|p| THEIRS.iter().any(|t| p.contains(t))) {
        return None;
    }
    let mut out: Vec<String> = vec![];
    for p in parts.iter().map(|p| echo_core::failtext::clean_line(&unquote(p))) {
        if !p.is_empty() && !out.contains(&p) {
            out.push(p);
        }
    }
    (!out.is_empty()).then(|| echo_core::failtext::fit(&out, MOST))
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
    send(kind, clean(text));
}

/// the same with several texts that belong together
pub fn tell_parts(kind: &'static str, parts: &[String]) {
    send(kind, clean_parts(parts));
}

/// neither the person nor the server switched the reports off
fn may() -> bool {
    crate::perf::enabled() && !crate::crashmark::off("error_reports")
}

/// Sends after each wait until it's through. Asked again before each one: a lot can be switched off in ten minutes.
fn tries(waits: [Duration; 2], may: impl Fn() -> bool, mut through: impl FnMut() -> bool) {
    for wait in waits {
        std::thread::sleep(wait);
        if !may() || through() {
            return;
        }
    }
}

fn send(kind: &'static str, err: Option<String>) {
    let ver = crate::lib_set::app_version();
    if ver == "0.1.0" || !may() {
        return;
    }
    let Some(err) = err else { return };
    // the watch loop comes through here after a start that failed: on a PC with no thread to spare a crash would end it, and with it
    // every later try to record
    let started = std::thread::Builder::new().spawn(move || {
        // one at a time: two errors at the same moment would both read the same file
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let f = sent_file();
        let Some(new) = due(&std::fs::read_to_string(&f).unwrap_or_default(), &today, &format!("{kind} {err}")) else { return };
        // written before it's sent: without internet it isn't tried again and again
        if std::fs::write(&f, new).is_err() {
            return;
        }
        drop(one);
        let (sys, gpu) = crate::specs::sys_gpu();
        let body = serde_json::json!({ "kind": kind, "err": err, "v": ver, "os": if cfg!(windows) { "windows" } else { "linux" }, "sys": sys, "gpu": gpu }).to_string();
        // with Start with your PC a start can fail before the internet is up, and that error was never heard of
        tries([Duration::ZERO, LATER], may, || {
            let r = crate::lib_net::request("POST", &format!("{}/app/error", crate::lib_net::ec_api()), vec![("content-type".into(), "application/json".into())], Some(body.clone()), 10);
            log_line(&format!("error report ({kind}): {}", match &r { Ok((c, _)) => format!("sent, {c}"), Err(e) => format!("not sent, {e}") }));
            r.is_ok()
        });
    });
    if let Err(e) = started {
        log_line(&format!("error report ({kind}): not sent, no thread for it ({e})"));
    }
}

/// The recorder didn't start: the error, then every way it tried with one reason each. Only the first way's lines arrived before, and
/// the advice about graphics drivers took the place of one (six Windows PCs, 21-23 December 2026).
pub fn start_failed(e: &str) {
    let mut parts = start_parts(e, Recorder::start_tries());
    parts.extend(crate::noscreen::monitor(e).map(String::from));
    tell_parts("record", &parts);
}

fn start_parts(e: &str, tries: Vec<String>) -> Vec<String> {
    const NONE: &str = "no video encoder worked"; // English for everybody
    let lead = if e.contains(NONE) { NONE } else { e };
    std::iter::once(lead.to_string()).chain(tries).collect()
}

/// A clip couldn't be saved. What is no fault of the save stays here: a buffer that is empty because the last start failed (start_failed
/// told that), a question on the desktop nobody answered yet, and the first seconds of a recording.
pub fn save_failed(r: &Recorder, e: &str) {
    if !no_fault(e, r.start_error().as_deref(), echo_core::gsrwatch::asking()) {
        tell("save", &no_clips(&save_text(e, &r.run_state(), || last_line("save: ffmpeg")), &r.settings().clips_dir));
    }
}

fn no_fault(e: &str, start_error: Option<&str>, asking: bool) -> bool {
    e.starts_with(r"Nothing to save yet") || start_error == Some(e) || (asking && empty(e))
}

fn empty(e: &str) -> bool {
    e.starts_with(r"Buffer is empty")
}

/// the recorder log's last line that starts with `what` ("" = none in its last 16 KB)
pub fn last_line(what: &str) -> String {
    let t = std::fs::read(echo_core::recorder::log_path()).unwrap_or_default();
    let t = String::from_utf8_lossy(&t[t.len().saturating_sub(16 * 1024)..]).to_string();
    t.lines().rev().find(|l| l.starts_with(what)).unwrap_or("").to_string()
}

/// A failed save's text, with ffmpeg's last words when ffmpeg was asked. With an empty buffer it never was: the line in
/// the log is from an earlier save, and "s302m frame has invalid header" looked like a new error (22 Dec 2026). What the recorder was
/// doing goes along there (`state`, emptybuf.rs): "isn't running" fits several faults.
fn save_text(e: &str, state: &str, ffmpeg: impl FnOnce() -> String) -> String {
    if empty(e) { format!("{}\n{state}", if e.contains(r"wrote nothing") { rough(e) } else { e.into() }) } else { format!("{e}\n{}", ffmpeg()) }
}

/// "137 KB in 95 s" -> "100 KB in 90 s": the same fault stays the same text, so it's told once a day and counted as one
fn rough(s: &str) -> String {
    let mut inside = false;
    s.chars().map(|c| {
        let first = !std::mem::replace(&mut inside, c.is_ascii_digit());
        if c.is_ascii_digit() && !first { '0' } else { c }
    }).collect()
}

// A crash is told at the next start: the panic hook only leaves its words.
fn crash_file() -> PathBuf {
    echo_core::recorder::app_dir_pub().join("crash-words")
}

/// Slint's words before every reason a window's drawing couldn't be put away. With them the reason didn't fit into a report's 140
/// characters, and the system's error number was the part cut off.
const PUT_AWAY: &str = "Fatal error encountered when freeing graphics resources while destroying Slint component: "; // English for everybody

/// The panic hook: "in edui.rs:120: index out of bounds…" (quietly - Echo is already going down). `window` = it's the window's thread,
/// and Echo ends with it; any other thread ends alone.
pub fn crashed(info: &std::panic::PanicHookInfo, window: bool) {
    let what = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
    let at = info.location().map(|l| place(l.file(), l.line())).unwrap_or_default();
    let _ = std::fs::write(crash_file(), crash_words(&at, window, &what));
}

/// a crash in a library, found at the next start (crashback.rs)
pub fn outside(words: &str) {
    let _ = std::fs::write(crash_file(), format!("crash outside of Echo's own code: {words}")); // English for everybody
}

fn crash_words(at: &str, window: bool, what: &str) -> String {
    let what = what.lines().next().unwrap_or("");
    let on = if window { "the window's thread" } else { "a worker" }; // English for everybody
    format!("crash on {on} at {at}: {}", what.strip_prefix(PUT_AWAY).unwrap_or(what)) // English for everybody
}

/// The window's loop ended with an error and takes Echo along: its words for the next start, and the log. Only the log on Linux: there
/// the desktop goes first when somebody signs out, the loop ends the same way, and nothing is wrong.
pub fn window_failed(e: &str) {
    log_line(&format!("window: its loop ended ({e})"));
    if cfg!(windows) {
        let _ = std::fs::write(crash_file(), format!("the window's loop ended: {e}")); // English for everybody
    }
}

/// The graphics driver gave Echo no OpenGL, so there is no window to say anything in. Only the driver's own answer counts, no other end
#[cfg_attr(not(windows), allow(dead_code))]
pub fn no_opengl(e: &str) -> bool {
    e.contains("Error creating OpenGL display")
}

/// Says so in a box of Windows' own when somebody opened Echo. A start with the PC stays quiet, the next click on Echo says it
pub fn window_help(e: &str, opened: bool) {
    #[cfg(windows)]
    if opened && no_opengl(e) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND};
        let wide = |s: String| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let title = wide(crate::i18n::tr("Echo can't open its window"));
        let text = wide(crate::i18n::tr("Echo draws its window with OpenGL, and this PC's graphics driver doesn't offer it. Install the newest driver from the maker of your graphics card (Intel, AMD or NVIDIA), restart the PC and open Echo again."));
        // SAFETY: both texts end in a zero and live until the box is closed; no window owns it.
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONWARNING | MB_SETFOREGROUND) };
    }
    #[cfg(not(windows))]
    let _ = (e, opened);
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
    fn only_a_driver_without_opengl_gets_the_box() {
        assert!(no_opengl("Error creating OpenGL display (Ok(DisplayHandle(Windows(WindowsDisplayHandle)))) with glutin: not found"));
        for e in ["os error at winit: the window station is shutting down", "FemtoVG: Error making context current", "event loop recreated", ""] {
            assert!(!no_opengl(e), "{e}");
        }
    }

    /// the save's own sentences (joinwhy.rs), and ffmpeg's line about a file it couldn't create
    #[test]
    fn a_failed_save_names_no_game_clip_or_folder() {
        const CLIP: &str = "Counter-Strike 2 2026-12-23 20-00-00 (Echo).saving.tmp";
        for (clips, sep) in [("D:/Anna Berg/My clips", '\\'), (r"D:\Anna Berg\My clips", '\\'), ("/home/anna/My clips", '/')] {
            let file = format!("{clips}{sep}Counter-Strike 2{sep}{CLIP}");
            for t in [
                format!("Echo couldn't give the finished clip its name (Access is denied. (os error 5)). It stays in your clips folder for an hour as \"Counter-Strike 2{sep}{CLIP}\" - give it the ending .mp4 to keep it"),
                "Echo couldn't make the folder \"Counter-Strike 2\" in your clips folder (Access is denied. (os error 5))".into(),
                format!("The clips folder {clips} isn't there - is its drive connected? (os error 3)"),
                format!("ffmpeg failed to join the clip\nsave: ffmpeg: [out#0/mp4 @ 000001d06bafc080] Error opening output {file}: Permission denied | Error opening output file {file}. | Error opening output files: Permission denied"),
            ] {
                let c = clean(&no_clips(&t, clips)).unwrap();
                for w in ["Counter", "Strike", "2026", "20-00", "Anna", "Berg", "My clips", "saving"] {
                    assert!(!c.contains(w), "{w} is in: {c}");
                }
                assert!(c.contains("<name>") && ["os error", "Permission denied"].iter().any(|w| c.contains(w)), "{c}");
            }
        }
        assert_eq!(no_clips("nothing of it", "/c"), "nothing of it");
        assert_eq!(no_clips("no folder is set", ""), "no folder is set");
    }

    #[test]
    fn a_report_isnt_sent_later_when_it_was_switched_off_meanwhile() {
        let (on, sent) = (std::cell::Cell::new(true), std::cell::Cell::new(0));
        let fails = || { sent.set(sent.get() + 1); on.set(false); false };
        tries([Duration::ZERO; 2], || on.get(), fails);
        assert_eq!(sent.get(), 1, "off after the first try");
        sent.set(0);
        tries([Duration::ZERO; 2], || true, || { sent.set(sent.get() + 1); false });
        assert_eq!(sent.get(), 2, "still on: once more");
        sent.set(0);
        tries([Duration::ZERO; 2], || true, || { sent.set(sent.get() + 1); true });
        assert_eq!(sent.get(), 1, "through at once");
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
        assert_eq!(save_text(e, "recorder: it's off", old), format!("{e}\nrecorder: it's off"));
        assert_eq!(save_text("ffmpeg failed to join the clip", "", old), "ffmpeg failed to join the clip\nsave: ffmpeg: [s302m] frame has invalid header");
    }

    #[test]
    fn an_empty_buffer_says_what_the_recorder_did_and_stays_one_report() {
        let sent = |kb: u32, s: u32| clean(&save_text(&format!("Buffer is empty - the recorder runs but wrote nothing that can be saved ({kb} KB in {s} s). Restart it"), "recorder: it runs, started under 2 min ago", String::new)).unwrap();
        assert_eq!(sent(137, 95), sent(181, 91));
        assert!(sent(137, 95).contains("(100 KB in 90 s)") && sent(0, 12).contains("(0 KB in 10 s)"), "{}", sent(137, 95));
        assert!(sent(0, 12).ends_with("recorder: it runs, started under 2 min ago"), "{}", sent(0, 12));
    }

    #[test]
    fn a_save_that_isnt_to_blame_isnt_reported() {
        let (no, off) = ("Recorder failed to start: no monitor found", "Buffer is empty - recording isn't running. Check the ffmpeg log.");
        assert!(no_fault(no, Some(no), false), "the start told it");
        assert!(!no_fault(off, None, false) && !no_fault(off, Some(no), false));
        assert!(no_fault(off, None, true), "the desktop still asks");
        assert!(!no_fault("ffmpeg failed to join the clip", None, true), "that one is a fault, whatever is asked");
        assert!(no_fault("Nothing to save yet - recording started a moment ago.", None, false));
    }

    #[test]
    fn every_way_the_start_tried_is_in_the_report() {
        let e = "Recorder failed to start: no video encoder worked on this PC - update your graphics drivers (NVIDIA / AMD / Intel) and restart the PC";
        let tries: Vec<String> = ["gpu: skipped, no picture earlier in this run", "cpu-nvenc: no picture after 13 s, ffmpeg never opened the pipe - this mode doesn't work here",
            "cpu: [h264_amf] DLL amfrt64.dll failed to open", "cpu-qsv: [h264_qsv] Error creating a MFX session: -9.", "cpu-x264: no picture after 13 s, the capture stood still - this mode doesn't work here"].map(String::from).to_vec();
        let t = clean_parts(&start_parts(e, tries)).unwrap();
        assert!(t.chars().count() <= MOST, "{t}");
        assert!(t.starts_with("no video encoder worked / gpu: skipped"), "{t}");
        for w in ["never opened the pipe", "amfrt64.dll failed", "MFX session: -9", "cpu-x264: no picture after 13 s, the capture stood still"] {
            assert!(t.contains(w), "{w} is missing: {t}");
        }
        // the rows of an RTX 4060 Ti and of Linux read as before
        let t = clean_parts(&start_parts(e, vec!["cpu-x264: no picture from the encoder after 13 s - this mode doesn't work here".into()])).unwrap();
        assert_eq!(t, "no video encoder worked / cpu-x264: no picture from the encoder after 13 s - this mode doesn't work here");
        let gsr = "Recorder failed to start: gpu-screen-recorder stopped (exit status: 51: no usable output found)";
        assert_eq!(clean_parts(&start_parts(gsr, vec![])).unwrap(), gsr);
        assert_eq!(clean_parts(&start_parts("Recorder failed to start: the question which screen to share was closed", vec!["gpu: x failed".into()])), None);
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

    #[test]
    fn a_crash_says_which_thread_and_keeps_the_systems_error() {
        let t = clean(&crash_words("item_tree.rs line 222", true, "Fatal error encountered when freeing graphics resources while destroying Slint component: FemtoVG: Error making context current: The handle is invalid. (os error 6)")).unwrap();
        assert_eq!(t, "crash on the window's thread at item_tree.rs line 222: FemtoVG: Error making context current: The handle is invalid. (os error 6)");
        assert_eq!(crash_words("functions.rs line 131", false, "failed to spawn thread\nmore"), "crash on a worker at functions.rs line 131: failed to spawn thread");
    }
}
