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

/// an export runs (started in this editor or in an earlier one)
pub fn exporting() -> bool {
    EXPORTING.with(|x| x.get())
}

/// a clip was opened in the editor
pub fn opened() {
    SESSION.with(|x| x.set(x.get() + 1));
}

/// an export starts: the session it belongs to
pub fn export_starts() -> u64 {
    EXPORTING.with(|x| x.set(true));
    SESSION.with(|x| x.get())
}

pub fn export_ends() {
    EXPORTING.with(|x| x.set(false));
}

/// where pieces played backwards are kept between exports of the same edit (in the temp folder: RAM on Fedora / Nobara)
pub fn reverse_dir() -> std::path::PathBuf {
    std::env::temp_dir().join("echo-proto-reverse")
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
