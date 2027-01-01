//! What Medal knows about its clips, for "Bring in clips from other apps": title, favourite, tags, bookmarks and the names of
//! the separate sounds. It comes from Medal's own list (SQLite, `medal-<account>.db`) or the older `store/clips.json`.
//! Medal's files are only read, and the list as a copy: Medal may be writing to it. Every field can be missing, and a list
//! that can't be read means a clip comes in as it did before, under its file name.
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// what another app says about one clip
#[derive(Default, Clone, PartialEq, Debug)]
pub struct Known {
    /// only one that a person or Medal's kill counter gave it, None for "Valorant 24.12.2026 02:00:00"
    pub title: Option<String>,
    pub favourite: bool,
    pub tags: Vec<String>,
    /// (seconds, name): "Kill", "Ace", "Bookmark"
    pub marks: Vec<(f64, String)>,
    /// the separate sounds in their order: "All Audio", "VALORANT-Win64-Shipping", "Discord.exe", "Microphone"
    pub sounds: Vec<String>,
}

/// clips by their path, written the same way however Medal wrote it
#[derive(Default)]
pub struct List(HashMap<String, Known>);

fn key(p: &str) -> String {
    p.replace('/', "\\").to_lowercase()
}

impl List {
    pub fn of(&self, clip: &Path) -> Option<&Known> {
        self.0.get(&key(&clip.to_string_lossy()))
    }
    #[cfg(test)]
    pub fn one(clip: &Path, k: Known) -> List {
        List(HashMap::from([(key(&clip.to_string_lossy()), k)]))
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    fn add(&mut self, path: &str, k: Known) {
        self.0.entry(key(path)).or_insert(k);
    }
}

fn text(v: &serde_json::Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").trim().to_string()
}

/// pictures in a title ("♠️Ace", "👊3K"): Medal puts them there itself, and a file name is better off without
fn is_picture(c: char) -> bool {
    matches!(c as u32, 0x2600..=0x27BF | 0x1F000..=0x1FAFF | 0x2B00..=0x2BFF | 0xFE0E | 0xFE0F | 0x200D | 0x20E3)
}

/// the title a person would miss, or None. Medal's own one is the game with the date, a number or "clip" behind it, in
/// whatever way the PC writes dates
fn title(raw: &str, game: &str) -> Option<String> {
    let mut t: String = raw.chars().filter(|c| !is_picture(*c) && !c.is_control()).collect::<String>().trim().to_string();
    for e in [".mp4", ".mov", ".mkv"] {
        // cut at a letter border: a title can end in letters of more than one byte
        if t.len() > e.len() && t.is_char_boundary(t.len() - e.len()) && t[t.len() - e.len()..].eq_ignore_ascii_case(e) {
            t.truncate(t.len() - e.len());
        }
    }
    let low = t.to_lowercase();
    let rest = low.strip_prefix(&game.to_lowercase()).unwrap_or(&low);
    let words = rest.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && !w.chars().all(|c| c.is_ascii_digit()));
    if words.into_iter().all(|w| ["am", "pm", "clip", "untitled", "copy"].contains(&w)) && (!game.is_empty() || low.starts_with("untitled") || !low.chars().any(|c| c.is_alphabetic())) {
        return None;
    }
    Some(t.trim().chars().take(100).collect::<String>().trim().to_string()).filter(|t| !t.is_empty())
}

fn marks(v: Option<&serde_json::Value>) -> Vec<(f64, String)> {
    let list = v.and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or_default();
    let mut out: Vec<(f64, String)> = list
        .iter()
        .filter_map(|b| {
            let t = b.get("time")?.as_f64().filter(|t| t.is_finite() && *t >= 0.0)?;
            // the achievement's own name says more than "Steam Achievement"
            let own = b.get("data").map(|d| text(d, "achievementName")).unwrap_or_default();
            let name = if own.is_empty() { text(b, "name") } else { format!("Achievement: {own}") };
            Some((t, name.chars().take(80).collect()))
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.truncate(500);
    out
}

/// one row's `metadata`; `game` = the folder the clip lies in
fn known(m: &serde_json::Value, game: &str) -> Known {
    let mut tags: Vec<String> = vec![];
    let names = |k: &str| m.get(k).and_then(|x| x.as_array()).cloned().unwrap_or_default();
    for t in names("tags").into_iter().chain(names("collections")) {
        let t = t.as_str().map(|s| s.trim().to_string()).unwrap_or_else(|| text(&t, "name"));
        if !t.is_empty() && !tags.contains(&t) && tags.len() < 20 {
            tags.push(t.chars().take(40).collect());
        }
    }
    Known {
        title: title(&text(m, "title"), game),
        favourite: m.get("isFavorited").and_then(|x| x.as_bool()).unwrap_or(false),
        tags,
        marks: marks(m.get("bookmarks")),
        sounds: names("audioStreams").iter().map(|a| text(a, "title")).collect(),
    }
}

/// the folder a Windows path lies in: "D:\Medal\Clips\Valorant\x.mp4" -> "Valorant"
fn folder(path: &str) -> &str {
    path.rsplit(['\\', '/']).nth(1).unwrap_or("")
}

/// Medal's list, from a copy. Rows whose `metadata` SQLite can't read are left out, the others still count
fn from_db(db: &Path, out: &mut List) -> rusqlite::Result<()> {
    let c = rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    // 9 = text as JSON, or SQLite's own packed form of it, which Medal writes since 2026
    let mut q = c.prepare("SELECT video_path, CASE WHEN json_valid(metadata, 9) THEN json(metadata) END FROM contents WHERE video_path IS NOT NULL")?;
    let mut rows = q.query([])?;
    while let Some(r) = rows.next()? {
        let (Ok(path), Ok(Some(meta))) = (r.get::<_, String>(0), r.get::<_, Option<String>>(1)) else { continue };
        if let Ok(m) = serde_json::from_str::<serde_json::Value>(&meta) {
            out.add(&path, known(&m, folder(&path)));
        }
    }
    Ok(())
}

/// the older list: one JSON file, the names of its fields are other ones
fn from_json(s: &str, out: &mut List) {
    let Ok(serde_json::Value::Object(all)) = serde_json::from_str::<serde_json::Value>(s) else { return };
    for v in all.values() {
        let path = text(v, "FilePath");
        let Some(c) = v.get("Content").filter(|_| !path.is_empty()) else { continue };
        let mut k = known(c, folder(&path));
        k.title = title(&text(c, "contentTitle"), folder(&path));
        out.add(&path, k);
    }
}

/// a copy of the list with what Medal hasn't merged into it yet (`-wal`), in a folder of its own that goes away again
fn read_copy(db: &Path, tmp: &Path, out: &mut List) -> Result<(), String> {
    std::fs::create_dir_all(tmp).map_err(|e| e.to_string())?;
    let to = tmp.join("list.db");
    let r = std::fs::copy(db, &to).map_err(|e| e.to_string()).and_then(|_| {
        let wal = PathBuf::from(format!("{}-wal", db.display()));
        if wal.is_file() {
            std::fs::copy(&wal, tmp.join("list.db-wal")).map_err(|e| e.to_string())?;
        }
        from_db(&to, out).map_err(|e| e.to_string())
    });
    for f in ["list.db", "list.db-wal", "list.db-shm"] {
        let _ = std::fs::remove_file(tmp.join(f));
    }
    let _ = std::fs::remove_dir(tmp);
    r
}

/// every list Medal has on this PC; `root` = the folder the clips come from (…\Medal\Clips), `tmp` = where a copy may lie.
/// The list of somebody who never signed in ("guest") counts last
pub fn read(appdata: &Path, root: &Path, tmp: &Path) -> List {
    let own = appdata.join("Medal");
    let mut dbs: Vec<PathBuf> = vec![];
    for d in [own.clone(), root.join("Databases"), root.parent().unwrap_or(root).join("Databases")] {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if n.starts_with("medal-") && n.ends_with(".db") && !dbs.contains(&e.path()) {
                dbs.push(e.path());
            }
        }
    }
    dbs.sort_by_key(|p| (p.to_string_lossy().to_lowercase().ends_with("medal-guest.db"), p.clone()));
    let mut out = List::default();
    for (i, db) in dbs.iter().enumerate() {
        // the name of the file can hold the account's name: not in the log
        if let Err(e) = read_copy(db, &tmp.join(format!("echo-medal-{}-{i}", std::process::id())), &mut out) {
            eprintln!("import: one of Medal's lists couldn't be read: {e}");
        }
    }
    if let Ok(s) = std::fs::read_to_string(own.join("store").join("clips.json")) {
        from_json(&s, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);
    impl Dir {
        fn new(n: &str) -> Dir {
            let d = std::env::temp_dir().join(format!("echo-importmedal-{n}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(d.join("app").join("Medal")).unwrap();
            Dir(d)
        }
        fn db(&self, name: &str, packed: bool, rows: &[(&str, &str)]) -> rusqlite::Connection {
            let c = rusqlite::Connection::open(self.0.join("app").join("Medal").join(name)).unwrap();
            c.execute_batch("CREATE TABLE contents (created_at INTEGER NOT NULL, category_id TEXT, video_path TEXT, metadata BLOB NOT NULL, local_content_id TEXT)").unwrap();
            for (p, m) in rows {
                let q = if packed { "INSERT INTO contents VALUES (1, 'c', ?1, jsonb(?2), 'i')" } else { "INSERT INTO contents VALUES (1, 'c', ?1, ?2, 'i')" };
                c.execute(q, [p, m]).unwrap();
            }
            c
        }
        fn read(&self) -> List {
            read(&self.0.join("app"), &self.0.join("Clips"), &self.0)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const ACE: &str = r#"{"title":"♠️Ace","isFavorited":true,"tags":["ranked"," ranked "],"collections":[{"name":"Best Plays"}],
        "bookmarks":[{"time":12.5,"name":"Ace"},{"time":5.1,"name":"Kill"},{"time":-1,"name":"Kill"},{"name":"no time"},{"time":20,"name":"Steam Achievement","data":{"achievementName":"Clutch"}}],
        "audioStreams":[{"index":1,"title":"All Audio"},{"index":2,"title":"VALORANT-Win64-Shipping"},{"index":3,"title":"Discord.exe"},{"index":4,"title":"Microphone"}]}"#;

    #[test]
    fn both_forms_of_the_list_say_the_same() {
        for packed in [true, false] {
            let d = Dir::new(if packed { "packed" } else { "text" });
            drop(d.db("medal-someone.db", packed, &[(r"D:\Medal\Clips\Valorant\MedalTVValorant20261224.mp4", ACE), (r"D:\Medal\Clips\CS2\a.mp4", "{}")]));
            let l = d.read();
            assert_eq!(l.len(), 2);
            let k = l.of(Path::new(r"d:\medal\clips\valorant\medaltvvalorant20261224.MP4")).unwrap();
            assert_eq!(k.title.as_deref(), Some("Ace"));
            assert!(k.favourite);
            assert_eq!(k.tags, ["ranked", "Best Plays"]);
            assert_eq!(k.marks, [(5.1, "Kill".to_string()), (12.5, "Ace".to_string()), (20.0, "Achievement: Clutch".to_string())]);
            assert_eq!(k.sounds, ["All Audio", "VALORANT-Win64-Shipping", "Discord.exe", "Microphone"]);
            assert_eq!(l.of(Path::new(r"D:\Medal\Clips\CS2\a.mp4")), Some(&Known::default()));
        }
    }

    #[test]
    fn a_broken_row_or_list_takes_nothing_else_along() {
        let d = Dir::new("broken");
        drop(d.db("medal-a.db", false, &[(r"D:\x\one.mp4", "{not json"), (r"D:\x\two.mp4", r#"{"title":"Two in one"}"#)]));
        std::fs::write(d.0.join("app/Medal/medal-b.db"), b"this is no list at all").unwrap();
        std::fs::write(d.0.join("app/Medal/medal-c.db"), b"").unwrap();
        let other = rusqlite::Connection::open(d.0.join("app/Medal/medal-d.db")).unwrap();
        other.execute_batch("CREATE TABLE contents (id TEXT)").unwrap();
        let l = d.read();
        assert_eq!(l.len(), 1);
        assert_eq!(l.of(Path::new(r"D:\x\two.mp4")).unwrap().title.as_deref(), Some("Two in one"));
        // and no copy is left lying around
        assert!(std::fs::read_dir(&d.0).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with("echo-medal-")));
    }

    #[test]
    fn what_medal_has_not_merged_yet_counts_and_medal_s_files_stay_as_they_are() {
        let d = Dir::new("wal");
        let c = d.db("medal-me.db", true, &[(r"D:\x\old.mp4", r#"{"title":"Old one"}"#)]);
        c.pragma_update(None, "journal_mode", "WAL").unwrap();
        c.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
        c.execute(r#"INSERT INTO contents VALUES (1, 'c', 'D:\x\new.mp4', jsonb('{"title":"New one"}'), 'i')"#, []).unwrap();
        let of = |n: &str| std::fs::read(d.0.join("app/Medal").join(n)).unwrap();
        let before = (of("medal-me.db"), of("medal-me.db-wal"));
        assert!(!before.1.is_empty());
        let l = d.read();
        assert_eq!(l.of(Path::new(r"D:\x\new.mp4")).unwrap().title.as_deref(), Some("New one"));
        assert_eq!(l.of(Path::new(r"D:\x\old.mp4")).unwrap().title.as_deref(), Some("Old one"));
        assert!((of("medal-me.db"), of("medal-me.db-wal")) == before);
    }

    #[test]
    fn the_signed_in_list_wins_over_the_guest_s_and_over_the_old_file() {
        let d = Dir::new("order");
        drop(d.db("medal-guest.db", true, &[(r"D:\x\a.mp4", r#"{"title":"As a guest"}"#)]));
        drop(d.db("medal-zed.db", true, &[(r"D:\x\a.mp4", r#"{"title":"Signed in"}"#)]));
        std::fs::create_dir_all(d.0.join("app/Medal/store")).unwrap();
        std::fs::write(
            d.0.join("app/Medal/store/clips.json"),
            r#"{"1":{"FilePath":"D:\\x\\a.mp4","Content":{"contentTitle":"Old file"}},"2":{"FilePath":"D:\\Medal\\Clips\\Rocket League\\goal.mp4","Content":{"contentTitle":"Zero Second Goal","bookmarks":[{"time":10.5,"name":"Goal"}]}},"3":5}"#,
        )
        .unwrap();
        let l = d.read();
        assert_eq!(l.of(Path::new(r"D:\x\a.mp4")).unwrap().title.as_deref(), Some("Signed in"));
        let goal = l.of(Path::new(r"D:\Medal\Clips\Rocket League\goal.mp4")).unwrap();
        assert_eq!((goal.title.as_deref(), goal.marks.len()), (Some("Zero Second Goal"), 1));
    }

    #[test]
    fn medal_s_own_titles_are_no_titles() {
        for t in ["Valorant 24.12.2026 02:00:00", "Valorant 12/24/2026 2:00:00 AM", "Valorant clip", "VALORANT", "Untitled", "Untitled - Copy", "24.12.2026 02:00", "", "♠️"] {
            assert_eq!(title(t, "Valorant"), None, "{t}");
        }
        assert_eq!(title("Fast doublekill.mp4", "Valorant").as_deref(), Some("Fast doublekill"));
        assert_eq!(title("Valorant ace on Haven", "Valorant").as_deref(), Some("Valorant ace on Haven"));
        assert_eq!(title("👊3K", "CS2").as_deref(), Some("3K"));
        // no folder to compare with: a real name stays
        assert_eq!(title("Clip", "").as_deref(), Some("Clip"));
        // letters of more than one byte, cut at the right place
        assert_eq!(title("ありがとう", "").as_deref(), Some("ありがとう"));
        assert_eq!(title(&"é".repeat(300), "").unwrap().chars().count(), 100);
    }
}
