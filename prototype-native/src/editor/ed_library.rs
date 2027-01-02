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
    let mut v = all_for(all, open, q);
    v.truncate(MAX_ROWS);
    v
}

/// the same, however many there are
pub fn all_for(all: Vec<Rc<Clip>>, open: Option<&Path>, q: &str) -> Vec<Rc<Clip>> {
    let words: Vec<String> = q.split_whitespace().map(|w| w.to_lowercase()).collect();
    let mut v: Vec<Rc<Clip>> = all.into_iter().filter(|c| {
        let hay = format!("{} {} {}", c.shown, c.name, c.game).to_lowercase();
        c.cloud.is_none() && !c.gone.get() && !c.sound && Some(c.path.as_path()) != open && words.iter().all(|w| hay.contains(w))
    }).collect();
    v.sort_by(|a, b| b.mtime.cmp(&a.mtime));
    v
}

/// Clips under their dividers ("Today", "November 2026"): per divider its name, how many belong there and how many of those are
/// among the first `shown`. `names` = the divider of every clip, in the order of the list.
pub fn dividers(names: impl Iterator<Item = String>, shown: usize) -> Vec<(String, usize, usize)> {
    let mut out: Vec<(String, usize, usize)> = vec![];
    for (i, name) in names.enumerate() {
        if out.last().is_none_or(|g| g.0 != name) {
            out.push((name, 0, 0));
        }
        if let Some(g) = out.last_mut() {
            g.1 += 1;
            g.2 += usize::from(i < shown);
        }
    }
    out.retain(|g| g.2 > 0);
    out
}

/// The pieces of a saved edit as shares of its length, (start, length), for the small strip on its card. Empty = it isn't cut
pub fn cuts(project: &serde_json::Value) -> Vec<(f32, f32)> {
    let num = |s: &serde_json::Value, k: &str, or: f64| s.get(k).and_then(|v| v.as_f64()).unwrap_or(or);
    let segs = project.pointer("/state/segs").and_then(|s| s.as_array());
    let mut v: Vec<(f64, f64)> = segs
        .into_iter()
        .flatten()
        .map(|s| (num(s, "at", 0.0), (num(s, "end", 0.0) - num(s, "start", 0.0)) / num(s, "speed", 1.0).max(0.05)))
        .filter(|p| p.1 > 0.0)
        .collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let all = v.iter().map(|p| p.0 + p.1).fold(0.0, f64::max);
    // more pieces than that are a grey blur at this size
    if v.len() < 2 || v.len() > 60 || all <= 0.0 {
        return vec![];
    }
    v.into_iter().map(|(at, len)| ((at / all) as f32, (len / all) as f32)).collect()
}

/// "38 Mbps", "6.5 Mbps"
pub fn mbps_text(m: f64) -> String {
    if m >= 9.95 { format!("{m:.0} Mbps") } else { format!("{m:.1} Mbps") }
}

/// a click on a clip of the Editor page: it goes to the end of the new edit, or out of it (the later ones move up)
pub fn toggle(picks: &mut Vec<PathBuf>, clip: &Path) {
    match picks.iter().position(|p| p == clip) {
        Some(i) => drop(picks.remove(i)),
        None => picks.push(clip.into()),
    }
}

/// the number on its card, 0 = not picked
pub fn place_of(picks: &[PathBuf], clip: &Path) -> i32 {
    picks.iter().position(|p| p == clip).map_or(0, |i| i as i32 + 1)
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
    /// to the cloud, one after another (recorder/upasked.rs)
    Upload,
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
            "upload" => SelAct::Upload,
            _ => return None,
        })
    }
}

/// the game under a card's name: none when the name already starts with it (Echo's own names: "Minecraft 2026-11-30
/// 13-03-00"), so the name gets both lines
pub fn game_line(name: &str, game: &str) -> String {
    if game.is_empty() || name.to_lowercase().starts_with(&game.to_lowercase()) { String::new() } else { game.to_string() }
}

/// a card picture made small, `w` wide at most. 240 for the side panel's cards (they show it at about 138 x 78, sharp up to
/// 175 % screen scale; 300 of them are about 40 MB, dropped when the editor closes)
pub fn small_pic(jpg: &Path, w: u32) -> Option<SharedPixelBuffer<Rgb8Pixel>> {
    let img = image::open(jpg).ok()?.thumbnail(w, w * 9 / 16).to_rgb8();
    Some(SharedPixelBuffer::clone_from_slice(img.as_raw(), img.width(), img.height()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    #[test]
    fn clips_play_in_the_order_they_were_clicked() {
        let (a, b, c) = (PathBuf::from("a"), PathBuf::from("b"), PathBuf::from("c"));
        let mut v = Vec::new();
        for p in [&c, &a, &b] {
            toggle(&mut v, p);
        }
        assert_eq!([&a, &b, &c].map(|p| place_of(&v, p)), [2, 3, 1]);
        // a second click takes it out, the ones after it move up
        toggle(&mut v, &c);
        assert_eq!([&a, &b, &c].map(|p| place_of(&v, p)), [1, 2, 0]);
    }

    #[test]
    fn a_divider_counts_its_clips_also_the_ones_the_page_leaves_out() {
        let names = ["Today", "Today", "This week", "October 2026", "October 2026", "May 2026"].map(String::from);
        let got = dividers(names.into_iter(), 4);
        assert_eq!(got, [("Today".into(), 2, 2), ("This week".into(), 1, 1), ("October 2026".into(), 2, 1)]);
        assert!(dividers(std::iter::empty(), 60).is_empty());
    }

    #[test]
    fn an_edits_strip_follows_its_pieces() {
        let edit = |segs: serde_json::Value| cuts(&serde_json::json!({ "state": { "segs": segs } }));
        // the first one listed plays last and twice as fast: 3 of the 6 seconds
        assert_eq!(edit(serde_json::json!([{ "start": 10.0, "end": 16.0, "speed": 2.0, "at": 3.0 }, { "start": 0.0, "end": 3.0, "at": 0.0 }])), [(0.0, 0.5), (0.5, 0.5)]);
        assert!(edit(serde_json::json!([{ "start": 0.0, "end": 3.0, "at": 0.0 }])).is_empty(), "one piece isn't cut");
        assert!(cuts(&serde_json::json!({ "v": 1 })).is_empty(), "an edit without pieces");
    }

    #[test]
    fn a_low_bitrate_keeps_its_decimal() {
        assert_eq!([mbps_text(6.53), mbps_text(9.97), mbps_text(37.6)], ["6.5 Mbps", "10 Mbps", "38 Mbps"]);
    }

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
        for (k, a) in [("combine", SelAct::Combine), ("delete", SelAct::Delete), ("fav", SelAct::Fav), ("clear", SelAct::Clear), ("av1", SelAct::Av1), ("together", SelAct::Together), ("montage", SelAct::Montage), ("upload", SelAct::Upload)] {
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
