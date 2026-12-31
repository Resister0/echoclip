//! The editor's export and its sessions (15 Dec 2026, bug hunt E1). An export finishing closed whatever editor was
//! open - another clip opened meanwhile, with its unsaved edits - and opening a clip cleared the busy flag, so a
//! second export could start and write the same temp file. Now one export at a time across sessions, and its end
//! closes the editor only when it's still the same session with the same project.

use std::cell::Cell;
use std::path::Path;

thread_local! {
    static EXPORTING: Cell<bool> = const { Cell::new(false) };
    static SESSION: Cell<u64> = const { Cell::new(0) };
}

thread_local! {
    /// the Editor page knows already what the next clip opens as: true = its project (Continue editing), false = the video itself
    /// (the first of several). None = "Edit the project?" is asked
    pub static STRAIGHT: Cell<Option<bool>> = const { Cell::new(None) };
}

/// an export runs (started in this editor or in an earlier one)
pub fn exporting() -> bool {
    EXPORTING.with(|x| x.get())
}

/// a clip was opened in the editor
pub fn opened() {
    SESSION.with(|x| x.set(x.get() + 1));
}

/// The files this edit needs: the recorder leaves them alone ("Free up space after uploading", the storage limit)
pub fn holds(e: &crate::editor::Editor) {
    thread_local! { static WAS: std::cell::RefCell<((std::path::PathBuf, [usize; 3]), Vec<String>)> = std::cell::RefCell::default(); }
    let now = (e.clip.clone(), [e.p.segs.len(), e.p.audio.len(), e.p.over.len()]);
    WAS.with(|w| {
        let (was, files) = &mut *w.borrow_mut();
        if *was != now {
            if was.0 != now.0 {
                files.clear();
            }
            // a file whose piece was taken out stays on the list: Undo brings the piece back
            files.extend(e.other_files().into_iter().chain([e.clip.to_string_lossy().into()]));
            files.sort();
            files.dedup();
            echo_core::recorder::editing(files.clone());
            *was = now;
        }
    });
}
/// the editor closed
pub fn lets_go(e: Option<crate::editor::Editor>) {
    if let Some(mut e) = e {
        (e.clip, e.p.segs, e.p.audio, e.p.over) = Default::default();
        holds(&e);
        echo_core::recorder::editing(vec![]);
    }
}

/// an export starts: the session it belongs to
pub fn export_starts() -> u64 {
    EXPORTING.with(|x| x.set(true));
    SESSION.with(|x| x.get())
}

pub fn export_ends() {
    EXPORTING.with(|x| x.set(false));
}

/// where pieces played backwards are kept between exports of the same edit
pub fn reverse_dir() -> std::path::PathBuf {
    crate::sheets::big_temp("reverse")
}

/// the editor closed or an export ended: the reversed pieces go once no editor is open and no export runs - they
/// stayed until a restart before, in RAM (16 Dec 2026, bug hunt E8)
pub fn drop_reversed(dir: &Path, editor_open: bool) {
    if !editor_open && !exporting() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// at an export's end, with an editor open: keep it open (another session, or this project changed after the export
/// started - closing would lose those edits). Something that changes by itself only keeps it open: the safe side.
pub fn stays_open(session: u64, now: &str, at_start: &str) -> bool {
    SESSION.with(|x| x.get()) != session || now != at_start
}

/// Export may take the clip's own place: an MP4 (what an export is), and nothing else in the edit. With other files in it the result isn't
/// "this clip, edited" any more.
pub fn may_replace(clip: &Path, other_files: &[String]) -> bool {
    other_files.is_empty() && clip.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp4"))
}

/// What an export is named after: the export whose project was opened ("Jennings" gives "Jennings (edit)"), else the clip itself. It took the
/// recording's name every time, and an export renamed by hand looked like it had never been made again (31 Dec 2026)
pub fn export_stem(clip: &Path, opened: Option<&str>) -> String {
    opened.map(base).filter(|n| !n.is_empty()).map_or_else(|| clip.file_stem().unwrap_or_default().to_string_lossy().into_owned(), String::from)
}

/// "x (edit)" and "x (edit 2)" are one more export of x: a single ending comes off
pub fn base(stem: &str) -> &str {
    let end = stem.strip_suffix(')').and_then(|s| s.rsplit_once(" (edit"));
    end.filter(|(_, n)| n.is_empty() || n.strip_prefix(' ').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))).map_or(stem, |(x, _)| x)
}

/// the export is done but the editor stays: the note that says where it went (Discord: put on the clipboard now)
pub fn kept_open_note(out: &Path, dc: bool) -> String {
    let name = out.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    if !dc {
        return format!("Exported as \"{name}\"");
    }
    match crate::copy::clipboard_file(out) {
        Ok(()) => "Copied - paste it into Discord or anywhere".into(),
        Err(x) => format!("Exported as \"{name}\", but {x}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_export_is_named_after_the_one_that_was_opened() {
        let clip = Path::new("/c/FiveM 2026-12-30.mp4");
        assert_eq!(export_stem(clip, None), "FiveM 2026-12-30", "the clip itself was opened");
        assert_eq!(export_stem(clip, Some("Jennings")), "Jennings", "an export with a name of its own");
        assert_eq!(export_stem(clip, Some("FiveM 2026-12-30 (edit 12)")), "FiveM 2026-12-30", "as before: the next number, no second ending");
        assert_eq!(["a (edit)", "a (edit) (edit)", "a (edit 2b)", "a (edited)", "a (trim)", "(edit)"].map(base), ["a", "a (edit)", "a (edit 2b)", "a (edited)", "a (trim)", "(edit)"]);
        let mut e = crate::editor::Editor::new(clip.into(), "x".into(), 10.0, 64, 64);
        e.opened_as = Some("Jennings".into());
        assert_eq!(e.with_proj(e.p.clone()).opened_as, e.opened_as, "the highlighted part has the same name");
    }

    #[test]
    fn only_an_edit_of_one_mp4_may_take_its_place() {
        assert!(may_replace(Path::new("/c/a.MP4"), &[]));
        assert!(!may_replace(Path::new("/c/a.mp4"), &["music.mp3".into()]), "music was added");
        assert!(!may_replace(Path::new("/c/b.mkv"), &[]), "an export is an MP4");
    }

    #[test]
    fn an_export_end_does_not_close_another_session() {
        opened();
        let s = export_starts();
        assert!(exporting());
        assert!(!stays_open(s, "p", "p"), "same session, same project: closes and plays the export, as before");
        assert!(stays_open(s, "p2", "p"), "edited after the export started: stays");
        opened(); // another clip opened meanwhile
        assert!(stays_open(s, "p", "p"));
        export_ends();
        assert!(!exporting());
    }

    #[test]
    fn reverse_cache_is_cleared_on_close() {
        let d = std::env::temp_dir().join(format!("echo-revtest-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.mp4"), "x").unwrap();
        export_starts();
        drop_reversed(&d, false);
        assert!(d.exists(), "an export still uses them");
        export_ends();
        drop_reversed(&d, true);
        assert!(d.exists(), "an editor is open");
        drop_reversed(&d, false);
        assert!(!d.exists());
    }
}
