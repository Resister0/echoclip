//! Library clips into one video, the logic (16 Dec 2026):
//! - "Edit together" (the library's selection menu): the editor opens on the oldest picked clip and the others go onto
//!   the video track after it, in time order.
//! - Media in the editor: a panel with your clips (pictures, search) and "From a file…" (the old file dialog).
//! The panel and the menu are lib_cards.rs (the EdClips global). Files are probed one after another on one worker and
//! added in order (each dropped file had its own thread: their order could swap).
use crate::library::Clip;
use slint::{Rgb8Pixel, SharedPixelBuffer};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// rows in the Media panel (newest first)
const MAX_ROWS: usize = 300;

thread_local! {
    /// Edit together: the clips still to add once the editor is open
    static QUEUE: RefCell<Option<(Vec<PathBuf>, Instant)>> = const { RefCell::new(None) };
}

/// a probed file: (path, picture width - 0 = no video, has sound, length)
pub type Probed = (PathBuf, u32, bool, Option<f64>);

/// the picked clips in the order they go on the timeline: oldest first (like Combine), only clips on this PC
pub fn together_order(mut clips: Vec<Rc<Clip>>) -> Vec<Rc<Clip>> {
    clips.retain(|c| c.cloud.is_none() && !c.gone.get());
    clips.sort_by_key(|c| c.mtime);
    clips
}

/// Edit together: these go on once the editor is open
pub fn queue(rest: Vec<PathBuf>) {
    QUEUE.with(|q| *q.borrow_mut() = (!rest.is_empty()).then(|| (rest, Instant::now())));
}

/// the editor is open: what's left of an "Edit together" (asked within two minutes - an answer to "Edit the project?"
/// may come in between), once
pub fn take_queue() -> Vec<PathBuf> {
    QUEUE.with(|q| q.borrow_mut().take()).filter(|(_, at)| at.elapsed() < Duration::from_secs(120)).map(|(f, _)| f).unwrap_or_default()
}

/// the editor closed: nothing waits any more
pub fn forget() {
    QUEUE.with(|q| *q.borrow_mut() = None);
}

/// every file, in order, on the caller's thread (a worker)
pub fn probe_all(ff: &Path, files: Vec<PathBuf>) -> Vec<Probed> {
    files.into_iter().map(|p| {
        let (vw, _, au, _) = crate::edrender::probe(ff, &p);
        let dur = crate::pl_media::duration(ff, &p);
        (p, vw, au, dur)
    }).collect()
}

/// "0:31", "1:05:09"
pub fn dur_text(d: f64) -> String {
    let s = d.max(0.0).round() as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// the panel's clips: on this PC, videos, not the open one, matching every word of the search (name or game), newest first
pub fn rows_for(all: Vec<Rc<Clip>>, open: Option<&Path>, q: &str) -> Vec<Rc<Clip>> {
    let words: Vec<String> = q.split_whitespace().map(|w| w.to_lowercase()).collect();
    let mut v: Vec<Rc<Clip>> = all.into_iter().filter(|c| {
        let hay = format!("{} {} {}", c.shown, c.name, c.game).to_lowercase();
        c.cloud.is_none() && !c.gone.get() && !c.sound && Some(c.path.as_path()) != open && words.iter().all(|w| hay.contains(w))
    }).collect();
    v.sort_by(|a, b| b.mtime.cmp(&a.mtime));
    v.truncate(MAX_ROWS);
    v
}

/// what the library's selection (the floating bar, the right-click menu for several clips) does: `Lib.sel-act(...)`
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SelAct {
    Combine,
    Delete,
    Fav,
    Clear,
    Av1,
    /// the picked clips in the editor, one after another
    Together,
    /// the editor with a few seconds of each (ed_montage.rs)
    Montage,
}

impl SelAct {
    pub fn parse(s: &str) -> Option<SelAct> {
        Some(match s {
            "combine" => SelAct::Combine,
            "delete" => SelAct::Delete,
            "fav" => SelAct::Fav,
            "clear" => SelAct::Clear,
            "av1" => SelAct::Av1,
            "together" => SelAct::Together,
            "montage" => SelAct::Montage,
            _ => return None,
        })
    }
}

/// the game under a card's name: none when the name already starts with it (Echo's own names: "Minecraft 2026-11-30
/// 13-03-00"), so the name gets both lines
pub fn game_line(name: &str, game: &str) -> String {
    if game.is_empty() || name.to_lowercase().starts_with(&game.to_lowercase()) { String::new() } else { game.to_string() }
}

/// a card picture made small for the side panel's cards (240 x 135 at most: they show it at about 138 x 78, sharp up to
/// 175 % screen scale; 300 of them are about 40 MB, dropped when the editor closes)
pub fn small_pic(jpg: &Path) -> Option<SharedPixelBuffer<Rgb8Pixel>> {
    let img = image::open(jpg).ok()?.thumbnail(240, 135).to_rgb8();
    Some(SharedPixelBuffer::clone_from_slice(img.as_raw(), img.width(), img.height()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    fn bare(name: &str, game: &str, secs: u64) -> Clip {
        Clip {
            path: PathBuf::from(format!("/clips/{name}.mp4")),
            name: name.into(),
            folder: String::new(),
            game: game.into(),
            shown: name.into(),
            mtime: SystemTime::UNIX_EPOCH + Duration::from_secs(secs),
            secs: secs as i64,
            size: 1,
            dur: Some(30.0),
            thumbs: PathBuf::from("/clips/.thumbs"),
            own_thumb: None,
            edited: false,
            rec: false,
            sound: false,
            gone: Default::default(),
            cloud: None,
        }
    }

    fn clip(name: &str, game: &str, secs: u64) -> Rc<Clip> {
        Rc::new(bare(name, game, secs))
    }

    /// Edit together: oldest first, like Combine; a cloud-only clip (no file here) is left out
    #[test]
    fn edit_together_puts_the_oldest_first() {
        let mut far = bare("C", "CS2", 5);
        far.cloud = Some("CS2/C.mp4".into());
        let v = together_order(vec![clip("B", "CS2", 20), Rc::new(far), clip("A", "CS2", 10)]);
        let names: Vec<&str> = v.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["A", "B"]);
    }

    /// the rest of an Edit together is taken once
    #[test]
    fn the_queue_is_taken_once() {
        queue(vec![PathBuf::from("/clips/B.mp4")]);
        assert_eq!(take_queue(), [PathBuf::from("/clips/B.mp4")]);
        assert!(take_queue().is_empty());
        queue(vec![PathBuf::from("/clips/B.mp4")]);
        forget();
        assert!(take_queue().is_empty());
    }

    /// Media's list: newest first, not the open clip, every search word in the name or the game, no sounds
    #[test]
    fn your_clips_list_searches_and_leaves_out_the_open_clip() {
        let mut snd = bare("Beep", "Sounds", 50);
        snd.sound = true;
        let all = vec![clip("Ace", "Valorant", 10), clip("Clutch", "CS2", 30), clip("Open one", "CS2", 40), clip("Win", "CS2", 20), Rc::new(snd)];
        let open = PathBuf::from("/clips/Open one.mp4");
        let names = |v: Vec<Rc<Clip>>| v.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(rows_for(all.clone(), Some(&open), "")), ["Clutch", "Win", "Ace"]);
        assert_eq!(names(rows_for(all.clone(), Some(&open), "cs2")), ["Clutch", "Win"]);
        assert_eq!(names(rows_for(all, Some(&open), "CS2 cl")), ["Clutch"]);
    }

    #[test]
    fn selection_actions_are_read_by_name() {
        for (k, a) in [("combine", SelAct::Combine), ("delete", SelAct::Delete), ("fav", SelAct::Fav), ("clear", SelAct::Clear), ("av1", SelAct::Av1), ("together", SelAct::Together), ("montage", SelAct::Montage)] {
            assert_eq!(SelAct::parse(k), Some(a));
        }
        assert_eq!(SelAct::parse("Together"), None);
        assert_eq!(SelAct::parse(""), None);
    }

    #[test]
    fn the_game_line_is_left_out_when_the_name_says_it() {
        assert_eq!(game_line("Minecraft 2026-11-30 13-03-00", "Minecraft"), "");
        assert_eq!(game_line("minecraft clutch", "Minecraft"), "");
        assert_eq!(game_line("Ace clutch", "Counter-Strike 2"), "Counter-Strike 2");
        assert_eq!(game_line("zz-voice", ""), "");
    }

    #[test]
    fn lengths_read_as_minutes_and_seconds() {
        assert_eq!(dur_text(31.4), "0:31");
        assert_eq!(dur_text(65.0), "1:05");
        assert_eq!(dur_text(3909.0), "1:05:09");
    }
}
