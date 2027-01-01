//! What an import does with one clip after the other (lib_import.rs starts it and shows the progress; no window parts here):
//! which game folder, which name, which sounds, and what comes along from the other app's own list.
//! A clip's name is the key to its star, tags, bookmarks and picture in every folder, so a new clip gets a name nobody has:
//! a second "Ace" in another folder would take over the first one's.
use crate::importmedal::{Known, List};
use echo_core::recorder::Bookmark;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

pub struct Run {
    pub ff: PathBuf,
    /// the other app's folder
    pub root: PathBuf,
    pub clips: PathBuf,
    /// settings.json game_folders and folder_alias
    pub game_folders: bool,
    pub alias: Vec<(String, String)>,
    pub list: List,
    pub taken: HashSet<String>,
}

/// a clip that came in with a star or tags; both are noted on the window's thread (`note_down`)
#[derive(PartialEq, Debug)]
pub struct Brought {
    pub name: String,
    pub favourite: bool,
    pub tags: Vec<String>,
}

/// Every name that is in use, in small letters: the clips of all folders, and the side files a deleted clip left for Undo
pub fn names(clips: &Path) -> HashSet<String> {
    fn walk(dir: &Path, depth: u32, out: &mut HashSet<String>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let (p, n) = (e.path(), e.file_name().to_string_lossy().to_lowercase());
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                if !n.starts_with('.') && depth < 6 {
                    walk(&p, depth + 1, out);
                }
            } else if let Some(s) = p.file_stem() {
                out.insert(s.to_string_lossy().to_lowercase());
            }
        }
    }
    let mut out = HashSet::new();
    walk(clips, 0, &mut out);
    for e in std::fs::read_dir(clips.join(".thumbs")).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        for end in [".jpg", ".thumbt", ".marks.json", ".project.json", ".words.json", ".came"] {
            if let Some(s) = n.strip_suffix(end) {
                out.insert(s.to_string());
            }
        }
    }
    out
}

/// Windows can't have a file called like one of its old devices, whatever stands behind the dot
fn reserved(name: &str) -> bool {
    let n = name.split('.').next().unwrap_or("").trim().to_lowercase();
    ["con", "prn", "aux", "nul"].contains(&n.as_str()) || (n.len() == 4 && (n.starts_with("com") || n.starts_with("lpt")) && n.ends_with(|c: char| c.is_ascii_digit()))
}

/// `want`, or "want (2)", "want (3)" ... The name counts as taken from now on
pub fn free_name(want: &str, taken: &mut HashSet<String>) -> String {
    let want = if want.is_empty() || reserved(want) { format!("Clip {want}").trim().to_string() } else { want.to_string() };
    let name = (1u32..).map(|n| if n == 1 { want.clone() } else { format!("{want} ({n})") }).find(|n| !taken.contains(&n.to_lowercase())).unwrap_or(want);
    taken.insert(name.to_lowercase());
    name
}

/// "Kill" -> a skull, "Bookmark" -> a plain mark. "ace" also stands in the middle of other words, so only a word of its own counts
pub fn bookmarks(known: &Known) -> Vec<Bookmark> {
    let one = |(t, name): &(f64, String)| {
        let low = name.to_lowercase();
        if low.is_empty() || low == "bookmark" || low == "manual bookmark" {
            return Bookmark::plain(*t);
        }
        let ace = low.split(|c: char| !c.is_alphanumeric()).any(|w| w == "ace");
        let kind = if low.contains("ace") && !ace { "star" } else { crate::autoclip::mark_kind("", name) };
        Bookmark::typed(*t, kind, name)
    };
    known.marks.iter().map(one).collect()
}

impl Run {
    /// first folder under the root = the game (Medal: Clips\<Game>\…, Moments: <Game>\…)
    pub fn folder(&self, f: &Path) -> String {
        const NOT_A_GAME: [&str; 9] = ["clips", "videos", "recordings", "captures", "moments", "exported clips", "exports", "exported", "highlights"];
        let rel = f.strip_prefix(&self.root).unwrap_or(f);
        let game = rel.components().rev().skip(1).last().map(|c| c.as_os_str().to_string_lossy().to_string()).filter(|g| !NOT_A_GAME.contains(&g.to_lowercase().as_str()));
        let mut folder = game.filter(|_| self.game_folders).map(|g| crate::library::clean_folder(&g)).unwrap_or_default();
        for _ in 0..8 {
            match self.alias.iter().find(|(k, _)| k.eq_ignore_ascii_case(&folder)) {
                // other capitals are another folder on Linux, so they count too
                Some((_, v)) if *v != folder && !folder.is_empty() => folder = v.clone(),
                _ => break,
            }
        }
        if crate::library::folder_reserved(&folder) { String::new() } else { folder }
    }

    /// one clip: the video, its bookmarks and its picture. `prog` = how far, 0 to 1
    pub fn bring(&mut self, f: &Path, prog: &dyn Fn(f64), stop: &AtomicBool) -> Result<Option<Brought>, String> {
        let folder = self.folder(f);
        let dir = if folder.is_empty() { self.clips.clone() } else { self.clips.join(&folder) };
        let thumbs = self.clips.join(".thumbs");
        let _ = std::fs::create_dir_all(&thumbs);
        let known = self.list.of(f).cloned().unwrap_or_default();
        let own = f.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let want = known.title.as_deref().map(crate::file_name::clip_name).filter(|t| !t.is_empty()).unwrap_or(own);
        let name = free_name(&want, &mut self.taken);
        let done = crate::lib_import::import_one(&self.ff, f, &dir, &name, &known.sounds, prog, stop);
        let out = match done {
            Ok(o) => o,
            Err(e) => {
                self.taken.remove(&name.to_lowercase());
                return Err(e);
            }
        };
        let marks = bookmarks(&known);
        if !marks.is_empty() {
            let _ = std::fs::write(thumbs.join(format!("{name}.marks.json")), Bookmark::list_json(&marks));
        }
        crate::lib_thumbs::make(&self.ff, &out, &thumbs);
        Ok((known.favourite || !known.tags.is_empty()).then_some(Brought { name, favourite: known.favourite, tags: known.tags }))
    }
}

/// `meta.json` with the new clips' tags in it. None = the file is there and can't be read: writing it now would lose the others
fn with_tags(old: Option<&str>, new: &[Brought]) -> Option<String> {
    let mut v: serde_json::Map<String, serde_json::Value> = match old {
        Some(t) if !t.trim().is_empty() => serde_json::from_str(t).ok()?,
        _ => Default::default(),
    };
    for b in new.iter().filter(|b| !b.tags.is_empty()) {
        v.insert(b.name.clone(), serde_json::json!({ "tags": b.tags, "note": "" }));
    }
    serde_json::to_string(&v).ok()
}

/// On the window's thread, once the import is over: stars and tags in one go, not a file written per clip. `stars` = false when
/// favourites go to a cloud by themselves: a whole library would go up without anybody having asked for it
pub fn note_down(l: &crate::library::LibModel, new: &[Brought], stars: bool) {
    let favs: Vec<String> = new.iter().filter(|b| b.favourite && stars).map(|b| b.name.clone()).collect();
    if !favs.is_empty() {
        if let Err(e) = l.set_favs(&favs, true) {
            eprintln!("import: {} favourites couldn't be noted: {e}", favs.len());
        }
    }
    if new.iter().any(|b| !b.tags.is_empty()) {
        let f = l.thumbs_dir.join("meta.json");
        let old = match std::fs::read_to_string(&f) {
            Ok(t) => Some(t),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return eprintln!("import: the tags can't be read now: {e}"),
        };
        match with_tags(old.as_deref(), new).map(|t| crate::library::write_atomic(&f, &t)) {
            Some(Ok(())) => l.load_favs_meta(),
            Some(Err(e)) => eprintln!("import: the tags couldn't be noted: {e}"),
            None => eprintln!("import: the list of tags is damaged, nothing is added to it"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_clips_never_share_a_name() {
        let mut t = HashSet::from(["ace".to_string()]);
        assert_eq!(free_name("Ace", &mut t), "Ace (2)");
        assert_eq!(free_name("ACE", &mut t), "ACE (3)");
        assert_eq!(free_name("Clutch", &mut t), "Clutch");
        assert_eq!(free_name("CON", &mut t), "Clip CON");
        assert_eq!(free_name("com1.old", &mut t), "Clip com1.old");
        assert_eq!(free_name("Comet", &mut t), "Comet");
        assert_eq!(free_name("", &mut t), "Clip");
    }

    #[test]
    fn medal_s_bookmarks_get_echo_s_kinds() {
        let k = Known { marks: [(1.0, "Kill"), (2.0, "Ace"), (3.0, "Bookmark"), (4.0, "First place"), (5.0, "Death")].map(|(t, n)| (t, n.to_string())).to_vec(), ..Default::default() };
        let b = bookmarks(&k);
        assert_eq!(b.iter().map(|b| b.k.as_str()).collect::<Vec<_>>(), ["kill", "ace", "", "star", "death"]);
        assert_eq!(b[3].l, "First place");
    }

    #[test]
    fn tags_are_added_and_a_damaged_list_is_left_alone() {
        let new = [Brought { name: "Ace".into(), favourite: true, tags: vec!["ranked".into()] }, Brought { name: "Star only".into(), favourite: true, tags: vec![] }];
        let t = with_tags(Some(r#"{"Old":{"tags":["x"],"note":"hi"}}"#), &new).unwrap();
        let v: serde_json::Value = serde_json::from_str(&t).unwrap();
        assert_eq!((v["Old"]["note"].as_str(), v["Ace"]["tags"][0].as_str(), v.get("Star only")), (Some("hi"), Some("ranked"), None));
        assert!(with_tags(None, &new).is_some());
        assert_eq!(with_tags(Some("{\"Old\":{\"ta"), &new), None);
    }

    /// two and a half seconds with `sounds` separate tones, each its own pitch
    fn clip(ff: &Path, to: &Path, sounds: usize) {
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        let mut c = std::process::Command::new(ff);
        c.args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=2.5"]);
        for i in 0..sounds {
            c.args(["-f", "lavfi", "-i", &format!("sine=f={}:d=2.5", 300 + 200 * i)]);
        }
        c.args(["-map", "0:v"]);
        for i in 0..sounds {
            c.args(["-map", &format!("{}:a", i + 1)]);
        }
        c.args(["-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-color_range", "tv", "-c:a", "aac"]).arg(to);
        assert!(c.status().unwrap().success());
    }

    /// loudness of one tone in one track, in dB. The filter three times: once lets the tone 200 Hz beside it through at -45 dB
    fn tone(ff: &Path, f: &Path, track: usize, hz: usize) -> f64 {
        let o = std::process::Command::new(ff)
            .args(["-hide_banner", "-i"])
            .arg(f)
            .args(["-map", &format!("0:a:{track}"), "-af", &format!("{0},{0},{0},volumedetect", format_args!("bandpass=f={hz}:width_type=h:w=30")), "-f", "null", "-"])
            .output()
            .unwrap();
        let t = String::from_utf8_lossy(&o.stderr).to_string();
        t.split("mean_volume: ").nth(1).and_then(|s| s.split(' ').next()?.parse().ok()).unwrap_or(-200.0)
    }

    #[test]
    fn a_medal_clip_comes_in_with_everything_and_medal_s_file_stays_as_it_is() {
        let Some(ff) = crate::sheets::ffmpeg() else { return };
        let d = std::env::temp_dir().join(format!("echo-importrun-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (root, clips) = (d.join("Medal").join("Clips"), d.join("Echo"));
        let src = root.join("Valorant").join("MedalTVValorant2026.mp4");
        clip(&ff, &src, 4);
        let day = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000);
        std::fs::File::options().write(true).open(&src).unwrap().set_modified(day).unwrap();
        let before = std::fs::read(&src).unwrap();
        // the name is taken in another folder already
        std::fs::create_dir_all(clips.join("CS2")).unwrap();
        std::fs::write(clips.join("CS2").join("ace.mp4"), b"x").unwrap();
        let known = Known {
            title: Some("Ace".into()),
            favourite: true,
            tags: vec!["ranked".into()],
            marks: vec![(1.2, "Kill".into())],
            sounds: ["All Audio", "VALORANT-Win64-Shipping", "Discord.exe", "Microphone"].map(String::from).to_vec(),
        };
        let mut r = Run { ff: ff.clone(), root, clips: clips.clone(), game_folders: true, alias: vec![("Valorant".into(), "VALORANT".into())], list: List::one(&src, known), taken: names(&clips) };
        let b = r.bring(&src, &|_| {}, &AtomicBool::new(false)).unwrap().unwrap();
        assert_eq!(b, Brought { name: "Ace (2)".into(), favourite: true, tags: vec!["ranked".into()] });
        let out = clips.join("VALORANT").join("Ace (2).mp4");
        assert!(std::fs::read(&src).unwrap() == before, "the other app's file was changed");
        assert_eq!(std::fs::metadata(&out).unwrap().modified().unwrap(), day);
        assert_eq!(std::fs::read_to_string(clips.join(".thumbs").join("Ace (2).marks.json")).unwrap(), r#"[{"k":"kill","l":"Kill","t":1.2}]"#);
        assert!(clips.join(".thumbs").join("Ace (2).jpg").exists());
        // 300 Hz = all, 500 = the game, 700 = Discord, 900 = the microphone
        for (track, hz) in [(0, 300), (1, 500), (1, 700), (2, 900), (3, 500), (4, 700)] {
            assert!(tone(&ff, &out, track, hz) > -40.0, "{hz} Hz is missing on track {track}");
        }
        for (track, hz) in [(1, 900), (2, 500), (3, 700), (4, 500), (5, 300), (6, 300)] {
            assert!(tone(&ff, &out, track, hz) < -55.0, "{hz} Hz is on track {track}");
        }
        // one sound: nothing to do to it, so it's one file with Medal's. A damaged list or none at all: the file's own name
        let one = src.with_file_name("Zoe wins.mp4");
        clip(&ff, &one, 1);
        assert_eq!(r.bring(&one, &|_| {}, &AtomicBool::new(false)), Ok(None));
        let linked = clips.join("VALORANT").join("Zoe wins.mp4");
        assert!(echo_core::recorder::sharedfile::takes_no_room(&linked) && !echo_core::recorder::sharedfile::takes_no_room(&out));
        let _ = std::fs::remove_dir_all(&d);
    }
}
