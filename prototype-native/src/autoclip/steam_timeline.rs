//! Steam timeline: markers games send to Steam's Game Recording (WARDOGS and Deadlock). Steam only hands the timeline
//! over a few seconds after the game closes. While it is collecting one it is listed in gamerecording.pb; a hard link
//! to the file Steam will write keeps the markers even when Steam deletes its own file.
use super::{Event, Hit, Src, Stop};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const EVENTS: &[Event] = &[
    ("auto_stl_kill", "Kills", true),
    ("auto_stl_assist", "Assists", false),
    ("auto_stl_death", "Deaths", false),
];

const KEPT_SUFFIX: &str = ".echo";
const WARDOGS: u64 = 1_867_240;
const DEADLOCK: u64 = 1_422_450;
const POLL_IDLE_MS: u64 = 750;
const POLL_TRACKING_MS: u64 = 250;
const BAD_GIVE_UP_SECS: f64 = 5.0;
const MISSING_GIVE_UP_SECS: f64 = 20.0;

#[derive(Clone, Debug, PartialEq)]
struct TimelineFile {
    folder: PathBuf,
    app_id: u64,
    id: String,
    started: i64,
    file: PathBuf,
}

struct Field<'a> {
    number: u64,
    value: u64,
    bytes: &'a [u8],
}

fn read_varint(data: &[u8], pos: &mut usize) -> Result<u64, ()> {
    let mut value: u64 = 0;
    for shift in (0..64).step_by(7) {
        if *pos >= data.len() {
            return Err(());
        }
        let part = data[*pos];
        *pos += 1;
        value |= ((part & 0x7F) as u64) << shift;
        if part & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(())
}

fn read_fields(data: &[u8]) -> Result<Vec<Field<'_>>, ()> {
    let mut fields = vec![];
    let mut pos = 0usize;
    while pos < data.len() {
        let key = read_varint(data, &mut pos)?;
        let number = key >> 3;
        match key & 7 {
            0 => fields.push(Field { number, value: read_varint(data, &mut pos)?, bytes: &[] }),
            1 => pos = pos.checked_add(8).filter(|p| *p <= data.len()).ok_or(())?,
            2 => {
                let len = usize::try_from(read_varint(data, &mut pos)?).map_err(|_| ())?;
                let end = pos.checked_add(len).filter(|p| *p <= data.len()).ok_or(())?;
                fields.push(Field { number, value: 0, bytes: &data[pos..end] });
                pos = end;
            }
            5 => pos = pos.checked_add(4).filter(|p| *p <= data.len()).ok_or(())?,
            _ => return Err(()),
        }
    }
    Ok(fields)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && !id.chars().any(|c| c < '\u{20}' || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
}

/// The timelines listed in a folder's gamerecording.pb. Only its field 1 holds them; the tags in field 4 also name
/// timelines that ended long ago.
fn parse_index(bytes: &[u8], folder: &Path) -> Result<Vec<TimelineFile>, ()> {
    let mut out = vec![];
    for f in read_fields(bytes)? {
        if f.number != 1 || f.bytes.is_empty() {
            continue;
        }
        let meta = read_fields(f.bytes)?;
        let id_bytes = meta.iter().find(|m| m.number == 1).map(|m| m.bytes).unwrap_or(&[]);
        let id = String::from_utf8_lossy(id_bytes);
        if !valid_id(&id) {
            continue;
        }
        let app_id = meta.iter().find(|m| m.number == 2).map(|m| m.value).unwrap_or(0);
        let started = meta.iter().find(|m| m.number == 3).map(|m| m.value as i64).unwrap_or(0);
        let file = folder.join("timelines").join(format!("{id}.json"));
        out.push(TimelineFile {
            folder: folder.to_path_buf(),
            app_id,
            id: id.into_owned(),
            started,
            file,
        });
    }
    Ok(out)
}

fn read_index(folder: &Path) -> Option<Vec<TimelineFile>> {
    let bytes = std::fs::read(folder.join("gamerecording.pb")).ok()?;
    parse_index(&bytes, folder).ok()
}

fn norm_key(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}

#[derive(Default)]
struct FolderCache {
    custom: HashMap<PathBuf, (SystemTime, Option<PathBuf>)>,
}

fn unescape_quoted(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// The recording folder Steam was told to use instead, from a user's localconfig.vdf.
fn background_record_path(text: &str) -> Option<PathBuf> {
    const KEY: &str = "\"BackgroundRecordPath\"";
    let i = text.find(KEY)?;
    let rest = &text[i + KEY.len()..];
    let trimmed = rest.trim_start_matches([' ', '\t', '\r', '\n']);
    if trimmed.len() == rest.len() {
        return None;
    }
    let after = trimmed.strip_prefix('"')?;
    let mut raw = String::new();
    let mut chars = after.chars();
    let mut closed = false;
    while let Some(c) = chars.next() {
        if c == '\\' {
            raw.push('\\');
            raw.push(chars.next()?);
        } else if c == '"' {
            closed = true;
            break;
        } else {
            raw.push(c);
        }
    }
    if !closed {
        return None;
    }
    let path = unescape_quoted(&raw);
    (!path.is_empty() && Path::new(&path).is_absolute()).then(|| PathBuf::from(path))
}

fn custom_folder(local: &Path, cache: &mut HashMap<PathBuf, (SystemTime, Option<PathBuf>)>) -> Option<PathBuf> {
    let Ok(written) = std::fs::metadata(local).and_then(|m| m.modified()) else {
        cache.remove(local);
        return None;
    };
    if let Some((t, folder)) = cache.get(local) {
        if *t == written {
            return folder.clone();
        }
    }
    let folder = std::fs::read(local).ok().and_then(|b| background_record_path(&String::from_utf8_lossy(&b)));
    cache.insert(local.to_path_buf(), (written, folder.clone()));
    folder
}

/// Each user's userdata/<id>/gamerecordings, and the folder Steam was told to record to instead.
fn recording_folders(cache: &mut FolderCache) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = vec![];
    let mut seen: HashSet<String> = HashSet::new();
    fn add(p: PathBuf, folders: &mut Vec<PathBuf>, seen: &mut HashSet<String>) {
        if seen.insert(norm_key(&p)) {
            folders.push(p);
        }
    }
    for root in super::steam_roots() {
        let userdata = root.join("userdata");
        let Ok(rd) = std::fs::read_dir(&userdata) else { continue };
        let mut users: Vec<PathBuf> = rd.flatten().filter(|e| e.path().is_dir()).map(|e| e.path()).collect();
        users.sort();
        for user in users {
            add(user.join("gamerecordings"), &mut folders, &mut seen);
            if let Some(f) = custom_folder(&user.join("config").join("localconfig.vdf"), &mut cache.custom) {
                add(f, &mut folders, &mut seen);
            }
        }
    }
    folders
}

#[derive(Clone, Debug, PartialEq)]
struct TimelineEvent {
    time_ms: i64,
    title: String,
    icon: String,
    priority: i32,
    duration_ms: i64,
}

#[derive(Clone, Debug, PartialEq)]
struct Timeline {
    start_ms: f64,
    end_ms: f64,
    events: Vec<TimelineEvent>,
}

/// Steam writes times as strings and the rest as numbers.
fn read_number(v: &Value, key: &str) -> Option<i64> {
    match v.get(key)? {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.parse::<i64>().ok(),
        _ => None,
    }
}

fn parse_timeline(json: &[u8], mtime_ms: i64) -> Option<Timeline> {
    let root: Value = serde_json::from_slice(json).ok()?;
    if !root.is_object() {
        return None;
    }
    let end = read_number(&root, "endtime")?;
    let mut start_ms = mtime_ms as f64 - end as f64;
    // "daterecorded" is the start in whole seconds, used when the file time is off
    if let Some(recorded) = read_number(&root, "daterecorded") {
        let recorded_ms = recorded as f64 * 1000.0;
        if start_ms < recorded_ms - 2000.0 || start_ms > recorded_ms + 3000.0 {
            start_ms = recorded_ms + 500.0;
        }
    }
    let mut events = vec![];
    if let Some(entries) = root.get("entries").and_then(|e| e.as_array()) {
        for entry in entries {
            if !entry.is_object() || entry.get("type").and_then(|x| x.as_str()) != Some("event") {
                continue;
            }
            let Some(time_ms) = read_number(entry, "time") else { continue };
            events.push(TimelineEvent {
                time_ms,
                title: entry.get("title").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                icon: entry.get("icon").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                priority: read_number(entry, "priority").unwrap_or(0) as i32,
                duration_ms: read_number(entry, "duration").unwrap_or(0),
            });
        }
    }
    Some(Timeline { start_ms, end_ms: start_ms + end as f64, events })
}

fn kept_path(file: &Path) -> PathBuf {
    let mut s = file.as_os_str().to_os_string();
    s.push(KEPT_SUFFIX);
    PathBuf::from(s)
}

/// Makes Steam write the timeline into a file that stays after Steam deletes its own.
fn keep(file: &Path) -> bool {
    let kept = kept_path(file);
    if let Some(parent) = kept.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return false;
        }
    }
    if !kept.exists() && std::fs::File::create(&kept).is_err() {
        return false;
    }
    // Already there when Echo was restarted during the game, or when Steam keeps the file for its own recording
    file.exists() || std::fs::hard_link(&kept, file).is_ok()
}

fn is_empty_file(p: &Path) -> bool {
    std::fs::metadata(p).map(|m| m.is_file() && m.len() == 0).unwrap_or(false)
}

fn release(file: &Path) {
    let kept = kept_path(file);
    // Steam never wrote the timeline, its file is still the empty link
    if is_empty_file(&kept) && is_empty_file(file) {
        let _ = std::fs::remove_file(file);
    }
    let _ = std::fs::remove_file(&kept);
}

/// Removes the files of timelines that ended while Echo was not running.
fn remove_leftovers(folders: &[PathBuf], kept_set: &HashSet<String>) {
    let running: HashSet<String> = folders.iter().filter_map(|f| read_index(f)).flatten().map(|t| norm_key(&t.file)).collect();
    for folder in folders {
        let timelines = folder.join("timelines");
        let Ok(rd) = std::fs::read_dir(&timelines) else { continue };
        for e in rd.flatten() {
            let kept = e.path();
            let Some(name) = kept.file_name().and_then(|n| n.to_str()) else { continue };
            let Some(stem) = name.strip_suffix(KEPT_SUFFIX) else { continue };
            if stem.is_empty() {
                continue;
            }
            let original = timelines.join(stem);
            if kept_set.contains(&norm_key(&original)) || running.contains(&norm_key(&original)) {
                continue;
            }
            release(&original);
        }
    }
}

#[derive(Debug, PartialEq)]
enum ReadState {
    NotReady,
    Bad,
    Ready(Timeline),
}

fn read_timeline(file: &Path) -> ReadState {
    let mut saw_bad = false;
    for path in [kept_path(file), file.to_path_buf()] {
        let Ok(meta) = std::fs::metadata(&path) else { continue };
        if meta.len() == 0 {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let Ok(mtime) = meta.modified() else { continue };
        let Ok(since) = mtime.duration_since(UNIX_EPOCH) else { continue };
        if bytes.is_empty() {
            continue;
        }
        match parse_timeline(&bytes, since.as_millis() as i64) {
            Some(t) => return ReadState::Ready(t),
            None => saw_bad = true,
        }
    }
    if saw_bad { ReadState::Bad } else { ReadState::NotReady }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Kill,
    Assist,
    Death,
}

/// Maps a timeline marker to what it stands for: its kind and how many kills a streak marker covers.
fn resolve(app_id: u64, e: &TimelineEvent) -> Option<(Kind, usize)> {
    match app_id {
        WARDOGS => {
            if e.icon == "wd-kill" {
                // All tiers share the wd-kill icon, so outside English only the priority tells them apart:
                // 200 for a kill, 250 for a double, 300 for three or more.
                let title = e.title.to_lowercase();
                let count = if title == "double kill" {
                    2
                } else if title == "triple kill" {
                    3
                } else if title == "quad kill" {
                    4
                } else if title == "multi-kill" {
                    5
                } else if e.priority >= 300 {
                    3
                } else if e.priority >= 250 {
                    2
                } else {
                    1
                };
                Some((Kind::Kill, count))
            } else if e.icon == "wd-assist" {
                Some((Kind::Assist, 1))
            } else if e.icon == "wd-killed" {
                Some((Kind::Death, 1))
            } else {
                None
            }
        }
        DEADLOCK => {
            if e.icon.ends_with("_sm") && e.priority == 100 {
                Some((Kind::Kill, 1))
            } else if e.icon == "death" {
                Some((Kind::Death, 1))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn key_label_rank(kind: Kind, count: usize) -> (&'static str, &'static str, u32) {
    match kind {
        Kind::Death => ("auto_stl_death", "Death", 1),
        Kind::Assist => ("auto_stl_assist", "Assist", 1),
        Kind::Kill => match count {
            1 => ("auto_stl_kill", "Kill", 1),
            2 => ("auto_stl_kill", "Double", 2),
            3 => ("auto_stl_kill", "Triple", 3),
            4 => ("auto_stl_kill", "Quad", 5),
            _ => ("auto_stl_kill", "Multi-kill", 7),
        },
    }
}

fn timeline_hits(app_id: u64, tl: &Timeline) -> Vec<Hit> {
    let mut out = vec![];
    for e in &tl.events {
        let Some((kind, count)) = resolve(app_id, e) else { continue };
        let count = count.max(1);
        let (key, label, rank) = key_label_rank(kind, count);
        let wait = 5.0 + e.duration_ms.max(0) as f64 / 1000.0;
        for i in 0..count {
            // A streak marker covers its kills over its duration
            let off = if e.duration_ms > 0 && count > 1 {
                e.duration_ms as f64 * i as f64 / (count - 1) as f64
            } else {
                500.0 * i as f64
            };
            let at = tl.start_ms / 1000.0 + (e.time_ms as f64 + off) / 1000.0;
            out.push(Hit { key, label: label.into(), rank, from: at, at, wait });
        }
    }
    out
}

struct Tracked {
    folder: PathBuf,
    file: PathBuf,
    app_id: u64,
    missing_since: Option<f64>,
    bad_since: Option<f64>,
}

#[derive(Default)]
struct Watch {
    cache: FolderCache,
    kept: HashSet<String>,
    done: HashSet<String>,
    tracked: HashMap<String, Tracked>,
}

impl Watch {
    fn tick(&mut self, now: f64) -> Vec<(u64, Timeline)> {
        let folders = recording_folders(&mut self.cache);
        self.tick_folders(&folders, now)
    }

    fn tick_folders(&mut self, folders: &[PathBuf], now: f64) -> Vec<(u64, Timeline)> {
        let mut present: HashSet<String> = HashSet::new();
        let mut new_entries: Vec<TimelineFile> = vec![];
        let mut unreadable: HashSet<String> = HashSet::new();
        for folder in folders {
            match read_index(folder) {
                None => {
                    unreadable.insert(norm_key(folder));
                }
                Some(list) => {
                    for t in list {
                        let k = norm_key(&t.file);
                        present.insert(k.clone());
                        let known = t.app_id == WARDOGS || t.app_id == DEADLOCK;
                        if known && !self.tracked.contains_key(&k) && !self.done.contains(&k) {
                            new_entries.push(t);
                        }
                    }
                }
            }
        }
        new_entries.sort_by(|a, b| (a.started, a.id.as_str()).cmp(&(b.started, b.id.as_str())));
        for t in new_entries {
            let k = norm_key(&t.file);
            if keep(&t.file) {
                self.kept.insert(k.clone());
            }
            self.tracked.insert(k, Tracked { folder: t.folder, file: t.file, app_id: t.app_id, missing_since: None, bad_since: None });
        }

        let mut finished: Vec<(String, Option<(u64, Timeline)>)> = vec![];
        let mut keys: Vec<String> = self.tracked.keys().cloned().collect();
        keys.sort();
        for k in keys {
            let Some(entry) = self.tracked.get_mut(&k) else { continue };
            let mut gone = false;
            if present.contains(&k) {
                entry.missing_since = None;
            } else if !unreadable.contains(&norm_key(&entry.folder)) {
                let since = *entry.missing_since.get_or_insert(now);
                gone = now - since >= MISSING_GIVE_UP_SECS;
            }
            let app_id = entry.app_id;
            match read_timeline(&entry.file) {
                ReadState::Ready(t) => finished.push((k, Some((app_id, t)))),
                ReadState::Bad => {
                    let since = *entry.bad_since.get_or_insert(now);
                    if gone || now - since >= BAD_GIVE_UP_SECS {
                        finished.push((k, None));
                    }
                }
                ReadState::NotReady => {
                    if gone {
                        finished.push((k, None));
                    }
                }
            }
        }
        let mut ready = vec![];
        for (k, res) in finished {
            if let Some(entry) = self.tracked.remove(&k) {
                release(&entry.file);
                self.kept.remove(&k);
                self.done.insert(k);
            }
            if let Some(r) = res {
                ready.push(r);
            }
        }
        ready
    }

    fn release_all(&mut self) {
        let keys: Vec<String> = self.tracked.keys().cloned().collect();
        for k in keys {
            if let Some(entry) = self.tracked.remove(&k) {
                release(&entry.file);
            }
        }
        self.kept.clear();
    }
}

pub fn run(stop: Stop) {
    if super::steam_roots().is_empty() {
        super::set_status(Src::SteamTimeline, "Steam isn't installed on this PC");
        return;
    }
    super::set_status(Src::SteamTimeline, "Ready");
    let mut watch = Watch::default();
    {
        let folders = recording_folders(&mut watch.cache);
        remove_leftovers(&folders, &watch.kept);
    }
    loop {
        let ready = watch.tick(super::now_secs());
        for (app_id, timeline) in ready {
            for h in timeline_hits(app_id, &timeline) {
                if super::recent(h.at) {
                    super::hit(Src::SteamTimeline, h);
                }
            }
        }
        let wait = if watch.tracked.is_empty() { POLL_IDLE_MS } else { POLL_TRACKING_MS };
        if stop.nap(wait) {
            break;
        }
    }
    watch.release_all();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn varint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let b = (v & 0x7F) as u8;
            v >>= 7;
            if v == 0 {
                out.push(b);
                break;
            }
            out.push(b | 0x80);
        }
    }

    fn pb_varint(number: u64, value: u64, out: &mut Vec<u8>) {
        varint((number << 3) | 0, out);
        varint(value, out);
    }

    fn pb_bytes(number: u64, bytes: &[u8], out: &mut Vec<u8>) {
        varint((number << 3) | 2, out);
        varint(bytes.len() as u64, out);
        out.extend_from_slice(bytes);
    }

    fn meta(id: &str, app: u64, date: u64) -> Vec<u8> {
        let mut m = vec![];
        pb_bytes(1, id.as_bytes(), &mut m);
        pb_varint(2, app, &mut m);
        pb_varint(3, date, &mut m);
        m
    }

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("echo-stl-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn protobuf_fields() {
        let mut msg = vec![];
        pb_varint(2, WARDOGS, &mut msg);
        pb_bytes(1, b"abc", &mut msg);
        let f = read_fields(&msg).unwrap();
        assert_eq!(f.len(), 2);
        assert_eq!((f[0].number, f[0].value), (2, WARDOGS));
        assert_eq!((f[1].number, f[1].bytes), (1, &b"abc"[..]));
        // fixed64 and fixed32 fields are skipped
        let mut m = vec![(5u64 << 3 | 1) as u8];
        m.extend_from_slice(&[0u8; 8]);
        m.push((6u64 << 3 | 5) as u8);
        m.extend_from_slice(&[0u8; 4]);
        assert!(read_fields(&m).unwrap().is_empty());
        // unknown wire type, unfinished varint, field running past the end
        assert!(read_fields(&[0x0B]).is_err());
        assert!(read_fields(&[0x80]).is_err());
        assert!(read_fields(&[0x0A, 0x05, 1, 2]).is_err());
        // a ten byte varint is read completely
        let mut big = vec![];
        pb_varint(1, u64::MAX, &mut big);
        assert_eq!(read_fields(&big).unwrap()[0].value, u64::MAX);
    }

    #[test]
    fn index_lists_only_valid_ids() {
        let mut root = vec![];
        pb_bytes(1, &meta("tl-1", WARDOGS, 1_700_000_000), &mut root);
        pb_bytes(1, &meta("bad/id", DEADLOCK, 1), &mut root);
        pb_bytes(1, &meta("bad<id", DEADLOCK, 1), &mut root);
        pb_bytes(1, &meta("bad\nid", WARDOGS, 1), &mut root);
        pb_bytes(1, &meta("", WARDOGS, 1), &mut root);
        pb_bytes(4, b"old-tag", &mut root);
        let folder = Path::new("C:/rec");
        let list = parse_index(&root, folder).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(
            list[0],
            TimelineFile {
                folder: folder.to_path_buf(),
                app_id: 1867240,
                id: "tl-1".into(),
                started: 1_700_000_000,
                file: folder.join("timelines").join("tl-1.json"),
            }
        );
        assert!(parse_index(&[0x0A, 0x05, 1], folder).is_err());
        for bad in ["", "a/b", "a\\b", "a:b", "a*b", "a?b", "a\"b", "a|b", "a<b", "a>b", "a\x1Fb", "a\nb"] {
            assert!(!valid_id(bad), "{bad:?}");
        }
        for good in ["tl-1", "abc.def", "2026-12-18_12-00-00"] {
            assert!(valid_id(good), "{good:?}");
        }
    }

    #[test]
    fn localconfig_background_record_path() {
        assert_eq!(unescape_quoted(r"D:\\Steam Clips"), r"D:\Steam Clips");
        assert_eq!(unescape_quoted("a\\\"b"), "a\"b");
        let abs = std::env::temp_dir();
        let escaped = abs.to_string_lossy().replace('\\', "\\\\");
        let vdf = format!("\"UserLocalConfigStore\"\n{{\n\t\"Steam\"\n\t{{\n\t\t\"BackgroundRecordPath\"\t\t\"{escaped}\"\n\t}}\n}}\n");
        assert_eq!(background_record_path(&vdf), Some(abs));
        assert_eq!(background_record_path("\"BackgroundRecordPath\"\t\t\"relative\\\\clips\""), None);
        assert_eq!(background_record_path("\"BackgroundRecordPath\"\t\t\"\""), None);
        assert_eq!(background_record_path("\"Other\"\t\t\"somewhere\""), None);
        assert_eq!(background_record_path("\"BackgroundRecordPath\"\t\t\"unterminated"), None);
        #[cfg(windows)]
        {
            let vdf = "\"BackgroundRecordPath\"\t\t\"D:\\\\SteamRecord\\\\Clips\"\n";
            assert_eq!(background_record_path(vdf), Some(PathBuf::from(r"D:\SteamRecord\Clips")));
            let vdf = "\"BackgroundRecordPath\"   \"E:\\\\My Clips\"";
            assert_eq!(background_record_path(vdf), Some(PathBuf::from(r"E:\My Clips")));
        }
    }

    #[test]
    fn timeline_json_numbers_and_dates() {
        let json = br#"{"endtime":"10000","daterecorded":1700000000,"entries":[
            {"type":"event","time":250,"icon":"wd-kill","title":"Double Kill","priority":250,"duration":4000},
            {"type":"event","time":"500","title":"No icon"},
            {"type":"other","time":10,"icon":"wd-kill"},
            {"type":"event","time":5.5,"icon":"wd-kill"},
            "junk"
        ]}"#;
        let tl = parse_timeline(json, 1_700_000_010_000).unwrap();
        assert_eq!(tl.start_ms, 1_700_000_000_000.0);
        assert_eq!(tl.end_ms, 1_700_000_010_000.0);
        assert_eq!(tl.events.len(), 2);
        assert_eq!(
            tl.events[0],
            TimelineEvent { time_ms: 250, title: "Double Kill".into(), icon: "wd-kill".into(), priority: 250, duration_ms: 4000 }
        );
        assert_eq!(
            tl.events[1],
            TimelineEvent { time_ms: 500, title: "No icon".into(), icon: "".into(), priority: 0, duration_ms: 0 }
        );

        // a file time that is off more than a few seconds from the recorded start is corrected
        let tl = parse_timeline(br#"{"endtime":0,"daterecorded":1700000060}"#, 1_700_000_000_000).unwrap();
        assert_eq!(tl.start_ms, 1_700_000_060_500.0);
        // within 2 s before / 3 s after, the file time is kept
        let tl = parse_timeline(br#"{"endtime":0,"daterecorded":1700000002}"#, 1_700_000_000_000).unwrap();
        assert_eq!(tl.start_ms, 1_700_000_000_000.0);
        let tl = parse_timeline(br#"{"endtime":0,"daterecorded":1699999997}"#, 1_700_000_000_000).unwrap();
        assert_eq!(tl.start_ms, 1_700_000_000_000.0);
        let tl = parse_timeline(br#"{"endtime":0,"daterecorded":1699999996}"#, 1_700_000_000_000).unwrap();
        assert_eq!(tl.start_ms, 1_699_999_996_500.0);

        assert!(parse_timeline(b"not json", 1).is_none());
        assert!(parse_timeline(br#"{"entries":[]}"#, 1).is_none());
        assert!(parse_timeline(br#"[]"#, 1).is_none());
    }

    #[test]
    fn timeline_rules_become_hits() {
        let tl = Timeline {
            start_ms: 1_700_000_000_000.0,
            end_ms: 1_700_000_100_000.0,
            events: vec![
                TimelineEvent { time_ms: 10_000, title: "Double Kill".into(), icon: "wd-kill".into(), priority: 250, duration_ms: 0 },
                TimelineEvent { time_ms: 20_000, title: "Triple Kill".into(), icon: "wd-kill".into(), priority: 300, duration_ms: 2_000 },
                TimelineEvent { time_ms: 30_000, title: "Quad Kill".into(), icon: "wd-kill".into(), priority: 300, duration_ms: 0 },
                TimelineEvent { time_ms: 40_000, title: "Multi-Kill".into(), icon: "wd-kill".into(), priority: 300, duration_ms: 4_000 },
                TimelineEvent { time_ms: 50_000, title: "Doppelkill".into(), icon: "wd-kill".into(), priority: 250, duration_ms: 0 },
                TimelineEvent { time_ms: 52_000, title: "Dreifach".into(), icon: "wd-kill".into(), priority: 300, duration_ms: 0 },
                TimelineEvent { time_ms: 54_000, title: "Kill".into(), icon: "wd-kill".into(), priority: 200, duration_ms: 0 },
                TimelineEvent { time_ms: 60_000, title: "".into(), icon: "wd-assist".into(), priority: 0, duration_ms: 0 },
                TimelineEvent { time_ms: 70_000, title: "".into(), icon: "wd-killed".into(), priority: 0, duration_ms: 0 },
                TimelineEvent { time_ms: 80_000, title: "Other".into(), icon: "wd-other".into(), priority: 0, duration_ms: 0 },
            ],
        };
        let hits = timeline_hits(WARDOGS, &tl);
        let at = |t: f64| hits.iter().filter(|h| (h.at - t).abs() < 1e-6).collect::<Vec<_>>();
        // Double: 2 kills half a second apart
        let d = at(1_700_000_010.0);
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].key, d[0].label.as_str(), d[0].rank, d[0].wait), ("auto_stl_kill", "Double", 2, 5.0));
        assert!(at(1_700_000_010.5).iter().any(|h| h.label == "Double"));
        // Triple over 2 s waits for the span and spreads its three kills over it
        for t in [1_700_000_020.0, 1_700_000_021.0, 1_700_000_022.0] {
            assert!(at(t).iter().any(|h| h.label == "Triple" && h.rank == 3 && h.key == "auto_stl_kill" && h.wait == 7.0), "{t}");
        }
        // Quad: 4 kills 0.5 s apart
        assert_eq!((0..4).filter(|i| at(1_700_000_030.0 + 0.5 * *i as f64).iter().any(|h| h.label == "Quad" && h.rank == 5)).count(), 4);
        // Multi-kill: 5 kills over its 4 s
        for i in 0..5 {
            assert!(at(1_700_000_040.0 + i as f64).iter().any(|h| h.label == "Multi-kill" && h.rank == 7 && h.wait == 9.0), "{i}");
        }
        // non-English titles fall back to the priority
        assert!(at(1_700_000_050.0).iter().any(|h| h.label == "Double" && h.rank == 2));
        assert_eq!(at(1_700_000_050.5).len(), 1);
        assert!(at(1_700_000_052.0).iter().any(|h| h.label == "Triple" && h.rank == 3));
        assert!(at(1_700_000_053.0).iter().any(|h| h.label == "Triple"));
        assert!(at(1_700_000_054.0).iter().any(|h| h.label == "Kill" && h.rank == 1));
        assert!(hits.iter().any(|h| h.key == "auto_stl_assist" && h.label == "Assist" && h.rank == 1 && (h.at - 1_700_000_060.0).abs() < 1e-6));
        assert!(hits.iter().any(|h| h.key == "auto_stl_death" && h.label == "Death" && h.rank == 1 && (h.at - 1_700_000_070.0).abs() < 1e-6));
        assert!(!hits.iter().any(|h| (h.at - 1_700_000_080.0).abs() < 1.0));
        assert_eq!(hits.len(), 22);
        assert!(timeline_hits(123, &tl).is_empty());

        // Deadlock: the final blow's icon is the victim's hero portrait with _sm, priority 100
        let dl = Timeline {
            start_ms: 0.0,
            end_ms: 60_000.0,
            events: vec![
                TimelineEvent { time_ms: 1_000, title: "Kill".into(), icon: "hero_inferno_sm".into(), priority: 100, duration_ms: 0 },
                TimelineEvent { time_ms: 2_000, title: "Objective".into(), icon: "objective_t1_sm".into(), priority: 101, duration_ms: 0 },
                TimelineEvent { time_ms: 3_000, title: "Death".into(), icon: "death".into(), priority: 0, duration_ms: 0 },
            ],
        };
        let hits = timeline_hits(DEADLOCK, &dl);
        assert_eq!(hits.len(), 2);
        assert_eq!((hits[0].key, hits[0].label.as_str(), hits[0].rank, hits[0].at), ("auto_stl_kill", "Kill", 1, 1.0));
        assert_eq!((hits[1].key, hits[1].label.as_str(), hits[1].rank, hits[1].at), ("auto_stl_death", "Death", 1, 3.0));
    }

    #[test]
    fn keeping_and_releasing_files() {
        let dir = temp_dir("keep");
        let timelines = dir.join("timelines");
        let file = timelines.join("t1.json");
        // before Steam writes anything: both names point at the same empty file
        assert!(keep(&file));
        let kept = kept_path(&file);
        assert!(kept.is_file() && file.is_file());
        assert!(is_empty_file(&file) && is_empty_file(&kept));
        assert_eq!(read_timeline(&file), ReadState::NotReady);
        // Steam writes the timeline through its name
        let json = r#"{"endtime":2000,"entries":[{"type":"event","time":500,"icon":"wd-kill","title":"Double Kill"}]}"#;
        std::fs::write(&file, json).unwrap();
        assert_eq!(std::fs::read(&kept).unwrap(), json.as_bytes());
        let written = std::fs::metadata(&file).unwrap().modified().unwrap().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64;
        match read_timeline(&file) {
            ReadState::Ready(tl) => {
                assert_eq!(tl.start_ms, written as f64 - 2000.0);
                assert_eq!(tl.events.len(), 1);
            }
            other => panic!("{other:?}"),
        }
        // releasing deletes only the kept link, the written timeline stays
        release(&file);
        assert!(!kept.exists());
        assert!(file.is_file());

        // both empty: releasing removes both, the original too
        let file2 = timelines.join("t2.json");
        assert!(keep(&file2));
        release(&file2);
        assert!(!file2.exists() && !kept_path(&file2).exists());

        // a timeline Steam already left on disk is not touched; the empty kept marker is made
        let file3 = timelines.join("t3.json");
        std::fs::write(&file3, "data").unwrap();
        assert!(keep(&file3));
        assert!(is_empty_file(&kept_path(&file3)));
        release(&file3);
        assert!(!kept_path(&file3).exists());
        assert_eq!(std::fs::read_to_string(&file3).unwrap(), "data");

        // garbage is Bad
        let file4 = timelines.join("t4.json");
        std::fs::write(&file4, "not json").unwrap();
        assert_eq!(read_timeline(&file4), ReadState::Bad);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn leftovers_are_cleaned_but_running_timelines_kept() {
        let dir = temp_dir("leftovers");
        let timelines = dir.join("timelines");
        std::fs::create_dir_all(&timelines).unwrap();
        // an old kept file, original long gone
        std::fs::write(timelines.join("old.json.echo"), "old data").unwrap();
        // an old kept file whose original is still there and empty
        std::fs::File::create(timelines.join("empty.json")).unwrap();
        std::fs::File::create(timelines.join("empty.json.echo")).unwrap();
        // a running timeline listed in the index
        let mut root = vec![];
        pb_bytes(1, &meta("live", WARDOGS, 1), &mut root);
        std::fs::write(dir.join("gamerecording.pb"), &root).unwrap();
        std::fs::write(timelines.join("live.json.echo"), "").unwrap();
        std::fs::write(timelines.join("notes.txt"), "keep me").unwrap();

        remove_leftovers(&[dir.clone()], &HashSet::new());
        assert!(!timelines.join("old.json.echo").exists());
        assert!(!timelines.join("old.json").exists());
        assert!(!timelines.join("empty.json").exists());
        assert!(!timelines.join("empty.json.echo").exists());
        assert!(timelines.join("live.json.echo").exists());
        assert!(timelines.join("notes.txt").exists());
        // a file currently kept by this run is not treated as a leftover
        std::fs::write(timelines.join("busy.json.echo"), "busy").unwrap();
        let mut kept = HashSet::new();
        kept.insert(norm_key(&timelines.join("busy.json")));
        remove_leftovers(&[dir.clone()], &kept);
        assert!(timelines.join("busy.json.echo").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn watching_keeps_reads_and_gives_up() {
        let dir = temp_dir("watch");
        let timelines = dir.join("timelines");
        let index = |ids: &[(&str, u64)]| {
            let mut root = vec![];
            for (i, (id, app)) in ids.iter().enumerate() {
                pb_bytes(1, &meta(id, *app, 1_700_000_000 + i as u64), &mut root);
            }
            std::fs::write(dir.join("gamerecording.pb"), &root).unwrap();
        };

        // unknown games are not tracked
        index(&[("other", 123)]);
        let mut w = Watch::default();
        assert!(w.tick_folders(&[dir.clone()], 100.0).is_empty());
        assert!(w.tracked.is_empty());

        // the game's running timeline is kept while it is listed
        index(&[("t1", WARDOGS)]);
        assert!(w.tick_folders(&[dir.clone()], 100.0).is_empty());
        let f1 = timelines.join("t1.json");
        assert!(f1.exists() && kept_path(&f1).exists());
        assert!(w.tracked.contains_key(&norm_key(&f1)));

        // Steam writes the timeline: it is read once, released and not tracked again
        std::fs::write(&f1, r#"{"endtime":3000,"entries":[{"type":"event","time":1000,"icon":"wd-kill","title":"Kill","priority":200}]}"#).unwrap();
        let ready = w.tick_folders(&[dir.clone()], 101.0);
        assert_eq!(ready.len(), 1);
        assert_eq!(ready[0].0, WARDOGS);
        assert_eq!(ready[0].1.events.len(), 1);
        assert!(!kept_path(&f1).exists());
        assert!(f1.exists());
        assert!(w.tracked.is_empty());
        assert!(w.done.contains(&norm_key(&f1)));
        assert!(w.tick_folders(&[dir.clone()], 102.0).is_empty());
        assert!(w.tracked.is_empty());

        // a timeline that disappears from the index is given up after 20 s if Steam never writes it
        index(&[("t2", DEADLOCK)]);
        assert!(w.tick_folders(&[dir.clone()], 200.0).is_empty());
        let f2 = timelines.join("t2.json");
        assert!(w.tracked.contains_key(&norm_key(&f2)));
        index(&[]);
        assert!(w.tick_folders(&[dir.clone()], 201.0).is_empty());
        assert!(w.tick_folders(&[dir.clone()], 220.0).is_empty());
        assert!(w.tracked.contains_key(&norm_key(&f2)));
        assert!(w.tick_folders(&[dir.clone()], 221.5).is_empty());
        assert!(!f2.exists());
        assert!(!kept_path(&f2).exists());
        assert!(w.tracked.is_empty());
        assert!(w.done.contains(&norm_key(&f2)));

        // garbage is given up after a few seconds
        index(&[("t3", WARDOGS)]);
        assert!(w.tick_folders(&[dir.clone()], 300.0).is_empty());
        let f3 = timelines.join("t3.json");
        std::fs::write(&f3, "not json").unwrap();
        assert!(w.tick_folders(&[dir.clone()], 301.0).is_empty());
        assert!(w.tick_folders(&[dir.clone()], 305.0).is_empty());
        assert!(w.tracked.contains_key(&norm_key(&f3)));
        assert!(w.tick_folders(&[dir.clone()], 306.5).is_empty());
        assert!(w.tracked.is_empty());

        // on stop, kept files are released
        index(&[("t4", WARDOGS)]);
        assert!(w.tick_folders(&[dir.clone()], 400.0).is_empty());
        let f4 = timelines.join("t4.json");
        assert!(kept_path(&f4).exists());
        w.release_all();
        assert!(!kept_path(&f4).exists());
        assert!(!f4.exists());
        assert!(w.kept.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
