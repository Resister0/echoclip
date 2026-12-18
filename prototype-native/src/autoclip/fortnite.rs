//! Fortnite: the match replays it saves on this PC hold every elimination with the players' account ids.
//! Record Replays has to be on in the game. A replay's eliminations stay encrypted until the match is over.
use super::{Event, Hit, Src as ClipSrc, Stop};
use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyInit};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const EVENTS: &[Event] = &[
    ("auto_fortnite_kill", "Kill", true),
    ("auto_fortnite_death", "Death", false),
];

const SETTING_TAG: &[u8] = b"\x18\0\0\0bReplayRecordingEnabled\0\r\0\0\0BoolProperty\0";
const FILE_MAGIC: u32 = 0x1CA2_E27F;
const EVENT_CHUNK: u32 = 3;
const ELIMINATION_VERSION: i32 = 10;
const BLEED_OUT_MS: i64 = 65_000;
const LOGIN_NEEDLE: &str = "Successfully logged in user. UserId=[";

/// Record Replays is off: the newest ClientSettings.Sav has the setting at 0.
fn replay_disabled_bytes(bytes: &[u8]) -> bool {
    // 16 byte header, then zlib compressed properties (only non-default values are saved)
    if bytes.len() <= 16 {
        return false;
    }
    let mut data = Vec::new();
    if flate2::read::ZlibDecoder::new(&bytes[16..]).read_to_end(&mut data).is_err() {
        return false;
    }
    let Some(idx) = data.windows(SETTING_TAG.len()).position(|w| w == SETTING_TAG) else { return false };
    // Bool value (old tag layout) or tag flags (UE5, 0x10 = true), 0 means false in both
    let value = idx + SETTING_TAG.len() + 8;
    value < data.len() && data[value] == 0
}

fn newest_settings(dir: &Path) -> Option<PathBuf> {
    let mut best: Option<(PathBuf, SystemTime)> = None;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                stack.push(p);
            } else if p.file_name().and_then(|n| n.to_str()) == Some("ClientSettings.Sav") {
                let Some(t) = e.metadata().ok().and_then(|m| m.modified().ok()) else { continue };
                if best.as_ref().is_none_or(|b| t > b.1) {
                    best = Some((p, t));
                }
            }
        }
    }
    best.map(|b| b.0)
}

fn replays_disabled(saved: &Path) -> bool {
    let Some(path) = newest_settings(&saved.join("Cloud")) else { return false };
    std::fs::read(&path).is_ok_and(|b| replay_disabled_bytes(&b))
}

#[derive(Debug)]
enum RErr {
    Eof,
    Bad(String),
}

impl From<std::io::Error> for RErr {
    fn from(e: std::io::Error) -> Self {
        if e.kind() == std::io::ErrorKind::UnexpectedEof { RErr::Eof } else { RErr::Bad(e.to_string()) }
    }
}

fn rerr(e: RErr) -> String {
    match e {
        RErr::Eof => "replay ended early".into(),
        RErr::Bad(m) => m,
    }
}

trait Src {
    fn len(&self) -> u64;
    fn pos(&self) -> u64;
    fn read_bytes(&mut self, n: usize) -> Result<Vec<u8>, RErr>;
    fn seek_to(&mut self, p: u64) -> Result<(), RErr>;
    fn advance(&mut self, n: u64) -> Result<(), RErr> {
        let p = self.pos().checked_add(n).ok_or(RErr::Eof)?;
        self.seek_to(p)
    }
    fn seek_rel(&mut self, delta: i64) -> Result<(), RErr> {
        let target = self.pos() as i128 + delta as i128;
        if target < 0 {
            return Err(RErr::Bad("seek before start".into()));
        }
        self.seek_to(u64::try_from(target).map_err(|_| RErr::Eof)?)
    }
}

struct FileSrc {
    f: std::fs::File,
    pos: u64,
    len: u64,
}

impl FileSrc {
    fn new(f: std::fs::File) -> std::io::Result<Self> {
        let len = f.metadata()?.len();
        Ok(FileSrc { f, pos: 0, len })
    }
}

impl Src for FileSrc {
    fn len(&self) -> u64 { self.len }
    fn pos(&self) -> u64 { self.pos }
    fn read_bytes(&mut self, n: usize) -> Result<Vec<u8>, RErr> {
        let Some(end) = self.pos.checked_add(n as u64) else { return Err(RErr::Eof) };
        if end > self.len {
            return Err(RErr::Eof);
        }
        let mut buf = vec![0u8; n];
        self.f.read_exact(&mut buf)?;
        self.pos = end;
        Ok(buf)
    }
    fn seek_to(&mut self, p: u64) -> Result<(), RErr> {
        use std::io::Seek;
        self.f.seek(std::io::SeekFrom::Start(p))?;
        self.pos = p;
        Ok(())
    }
}

struct MemSrc {
    d: Vec<u8>,
    pos: u64,
}

impl Src for MemSrc {
    fn len(&self) -> u64 { self.d.len() as u64 }
    fn pos(&self) -> u64 { self.pos }
    fn read_bytes(&mut self, n: usize) -> Result<Vec<u8>, RErr> {
        let Some(end) = self.pos.checked_add(n as u64) else { return Err(RErr::Eof) };
        if end > self.d.len() as u64 {
            return Err(RErr::Eof);
        }
        let a = self.pos as usize;
        let b = end as usize;
        self.pos = end;
        Ok(self.d[a..b].to_vec())
    }
    fn seek_to(&mut self, p: u64) -> Result<(), RErr> {
        self.pos = p;
        Ok(())
    }
}

fn r_u8<S: Src + ?Sized>(s: &mut S) -> Result<u8, RErr> {
    Ok(s.read_bytes(1)?[0])
}

fn r_u32<S: Src + ?Sized>(s: &mut S) -> Result<u32, RErr> {
    let b = s.read_bytes(4)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn r_i32<S: Src + ?Sized>(s: &mut S) -> Result<i32, RErr> {
    Ok(r_u32(s)? as i32)
}

fn r_i64<S: Src + ?Sized>(s: &mut S) -> Result<i64, RErr> {
    let b = s.read_bytes(8)?;
    Ok(i64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
}

fn read_fstring<S: Src + ?Sized>(s: &mut S) -> Result<String, RErr> {
    let len = r_i32(s)?;
    if len == 0 {
        return Ok(String::new());
    }
    if len < 0 {
        let n = u64::try_from(-(len as i64)).ok().and_then(|v| v.checked_mul(2)).and_then(|v| usize::try_from(v).ok()).ok_or(RErr::Eof)?;
        let bytes = s.read_bytes(n)?;
        let units = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]));
        let text: String = char::decode_utf16(units).map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER)).collect();
        Ok(text.trim_end_matches('\0').to_string())
    } else {
        let bytes = s.read_bytes(len as usize)?;
        // Encoding.ASCII: anything above 127 reads as '?'
        let text: String = bytes.iter().map(|b| if *b < 0x80 { *b as char } else { '?' }).collect();
        Ok(text.trim_end_matches('\0').to_string())
    }
}

fn read_player<S: Src + ?Sized>(s: &mut S) -> Result<String, RErr> {
    Ok(match r_u8(s)? {
        3 => String::new(),
        16 => read_fstring(s)?,
        17 => {
            let n = r_u8(s)? as usize;
            let b = s.read_bytes(n)?;
            let mut out = String::with_capacity(n * 2);
            for x in b {
                let _ = write!(out, "{x:02x}");
            }
            out
        }
        _ => String::new(),
    })
}

struct Header {
    is_live: bool,
    length_ms: u32,
    key: Vec<u8>,
}

fn read_header<S: Src + ?Sized>(s: &mut S) -> Result<Header, RErr> {
    if r_u32(s)? != FILE_MAGIC {
        return Err(RErr::Bad("Not an Unreal replay".into()));
    }
    r_u32(s)?; // file version
    let custom = r_i32(s)?;
    s.seek_rel(custom as i64 * 20)?;
    let length_ms = r_u32(s)?;
    r_u32(s)?; // network version
    r_u32(s)?; // changelist
    let _friendly = read_fstring(s)?;
    let is_live = r_u32(s)? != 0;
    let _timestamp = r_i64(s)?;
    r_u32(s)?; // compressed
    r_u32(s)?; // encrypted
    let key_len = r_i32(s)?;
    if key_len < 0 {
        return Err(RErr::Bad("bad key length".into()));
    }
    let key = s.read_bytes(key_len as usize)?;
    Ok(Header { is_live, length_ms, key })
}

fn read_event<S: Src + ?Sized>(s: &mut S, key: &[u8], replay: &mut Replay) -> Result<(), RErr> {
    let _id = read_fstring(s)?;
    let group = read_fstring(s)?;
    let _metadata = read_fstring(s)?;
    let start_time = r_u32(s)?;
    let _end_time = r_u32(s)?;
    let data_len = r_i32(s)?;
    if data_len < 0 {
        return Err(RErr::Bad("negative event data".into()));
    }
    let mut buf = s.read_bytes(data_len as usize)?;
    if group != "playerElim" {
        return Ok(());
    }
    let cipher = aes::Aes256::new_from_slice(key).map_err(|_| RErr::Bad(format!("bad AES key length {}", key.len())))?;
    let plain_len = cipher.decrypt_padded_mut::<Pkcs7>(&mut buf).map_err(|_| RErr::Bad("replay event did not decrypt".into()))?.len();
    buf.truncate(plain_len);
    let mut elim = MemSrc { d: buf, pos: 0 };
    let version = r_i32(&mut elim)?;
    if version != ELIMINATION_VERSION {
        return Err(RErr::Bad(format!("Unsupported playerElim version {version}")));
    }
    elim.advance(161)?; // unknown byte, then the victim's and eliminator's transforms
    let eliminated = read_player(&mut elim)?;
    let eliminator = read_player(&mut elim)?;
    let _gun = r_u8(&mut elim)?;
    let knocked = r_u32(&mut elim)? != 0;
    let _extra = r_u32(&mut elim)?;
    if elim.pos() != elim.len() {
        return Err(RErr::Bad("Unknown playerElim layout".into()));
    }
    replay.eliminations.push(Elimination { time_ms: start_time, eliminated, eliminator, knocked });
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
struct Elimination {
    time_ms: u32,
    eliminated: String,
    eliminator: String,
    knocked: bool,
}

#[derive(Debug, Default)]
struct Replay {
    is_live: bool,
    length_ms: u32,
    eliminations: Vec<Elimination>,
}

fn read_replay(path: &Path) -> Result<Replay, String> {
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut src = FileSrc::new(f).map_err(|e| e.to_string())?;
    let header = match read_header(&mut src) {
        Ok(h) => h,
        // The header lands on disk a few seconds after the file is created
        Err(RErr::Eof) => return Ok(Replay { is_live: true, ..Default::default() }),
        Err(RErr::Bad(m)) => return Err(m),
    };
    if header.is_live {
        return Ok(Replay { is_live: true, length_ms: header.length_ms, eliminations: vec![] });
    }
    let mut replay = Replay { is_live: false, length_ms: header.length_ms, eliminations: vec![] };
    while src.len().saturating_sub(src.pos()) >= 8 {
        let typ = r_u32(&mut src).map_err(rerr)?;
        let size = r_i32(&mut src).map_err(rerr)?;
        let next = src.pos() as i64 + size as i64;
        if size <= 0 || next < 0 || next as u64 > src.len() {
            break;
        }
        if typ == EVENT_CHUNK {
            read_event(&mut src, &header.key, &mut replay).map_err(rerr)?;
        }
        src.seek_to(next as u64).map_err(rerr)?;
    }
    Ok(replay)
}

fn event_epoch(mtime_secs: f64, length_ms: u32, time_ms: u32) -> f64 {
    mtime_secs - length_ms as f64 / 1000.0 + time_ms as f64 / 1000.0
}

fn elimination_hits(replay: &Replay, mtime_secs: f64, me: &str) -> Vec<Hit> {
    let mut out = vec![];
    let mut last_knocks: HashMap<String, u32> = HashMap::new();
    for e in &replay.eliminations {
        if e.knocked {
            last_knocks.insert(e.eliminated.clone(), e.time_ms);
        } else if let Some(knock_time) = last_knocks.remove(&e.eliminated) {
            if (e.time_ms as i64 - knock_time as i64) < BLEED_OUT_MS {
                continue;
            }
        }
        let at = event_epoch(mtime_secs, replay.length_ms, e.time_ms);
        if e.eliminated == me {
            out.push(Hit { key: "auto_fortnite_death", label: "Death".into(), rank: 1, from: at, at, wait: 8.0 });
        } else if e.eliminator == me {
            out.push(Hit { key: "auto_fortnite_kill", label: "Kill".into(), rank: 3, from: at, at, wait: 8.0 });
        }
    }
    out
}

fn account_id_in_line(line: &str) -> Option<String> {
    let mut from = 0usize;
    while let Some(i) = line[from..].find(LOGIN_NEEDLE) {
        let start = from + i + LOGIN_NEEDLE.len();
        let rest = &line[start..];
        let b = rest.as_bytes();
        if b.len() >= 33 && b[..32].iter().all(|c| c.is_ascii_hexdigit()) && b[32] == b']' {
            return Some(rest[..32].to_ascii_lowercase());
        }
        from += i + 1;
    }
    None
}

fn read_account_id(log: &Path) -> Option<String> {
    let f = std::fs::File::open(log).ok()?;
    let mut rd = BufReader::new(f);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match rd.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => return None,
            Ok(_) => {}
        }
        let line = String::from_utf8_lossy(&buf);
        if let Some(id) = account_id_in_line(&line) {
            return Some(id);
        }
    }
}

fn tick(saved: &Path, disabled: bool, started: SystemTime, processed: &mut HashSet<PathBuf>, final_tick: bool) {
    let replay_folder = saved.join("Demos");
    if !disabled {
        super::set_status(ClipSrc::Fortnite, if replay_folder.is_dir() { "Ready" } else { "Waiting for the game" });
    }
    let Ok(rd) = std::fs::read_dir(&replay_folder) else { return };
    let mut files: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("replay")))
        .collect();
    files.sort();
    for file in files {
        if processed.contains(&file) {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&file) else { continue };
        let Ok(mtime) = meta.modified() else { continue };
        if mtime < started {
            processed.insert(file);
            continue;
        }
        if !final_tick && SystemTime::now().duration_since(mtime).map_or(true, |d| d < Duration::from_secs(3)) {
            continue;
        }
        let replay = match read_replay(&file) {
            Ok(r) => r,
            Err(_) => {
                processed.insert(file);
                continue;
            }
        };
        // The events stay encrypted until the match is over
        if replay.is_live {
            continue;
        }
        processed.insert(file.clone());
        let Some(me) = read_account_id(&saved.join("Logs").join("FortniteGame.log")) else { continue };
        let mtime_secs = mtime.duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
        for h in elimination_hits(&replay, mtime_secs, &me) {
            if super::recent(h.at) {
                super::hit(ClipSrc::Fortnite, h);
            }
        }
    }
}

pub fn run(stop: Stop) {
    let Some(saved) = super::local_app_data().map(|d| d.join("FortniteGame").join("Saved")) else {
        super::set_status(ClipSrc::Fortnite, "Waiting for the game");
        while !stop.nap(5000) {}
        return;
    };
    let disabled = replays_disabled(&saved);
    let started = SystemTime::now();
    let ready = saved.join("Demos").is_dir();
    super::set_status(ClipSrc::Fortnite, if disabled {
        "Record Replays is off in Fortnite"
    } else if ready {
        "Ready"
    } else {
        "Waiting for the game"
    });
    let mut processed: HashSet<PathBuf> = HashSet::new();
    loop {
        tick(&saved, disabled, started, &mut processed, false);
        if stop.nap(5000) {
            // Leaving the match right before closing the game finalizes the replay as the recording stops
            tick(&saved, disabled, started, &mut processed, true);
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes::cipher::BlockEncryptMut;

    fn temp(name: &str, bytes: &[u8]) -> PathBuf {
        let p = std::env::temp_dir().join(format!("echo-fortnite-{}-{name}.replay", std::process::id()));
        std::fs::write(&p, bytes).unwrap();
        p
    }

    fn put_u32(v: &mut Vec<u8>, x: u32) { v.extend_from_slice(&x.to_le_bytes()); }
    fn put_i32(v: &mut Vec<u8>, x: i32) { v.extend_from_slice(&x.to_le_bytes()); }
    fn put_i64(v: &mut Vec<u8>, x: i64) { v.extend_from_slice(&x.to_le_bytes()); }
    fn put_fstring(v: &mut Vec<u8>, s: &str) {
        put_i32(v, s.len() as i32);
        v.extend_from_slice(s.as_bytes());
    }

    fn header(live: bool, length_ms: u32, key: &[u8]) -> Vec<u8> {
        let mut v = vec![];
        put_u32(&mut v, FILE_MAGIC);
        put_u32(&mut v, 1);
        put_i32(&mut v, 0);
        put_u32(&mut v, length_ms);
        put_u32(&mut v, 2);
        put_u32(&mut v, 3);
        put_fstring(&mut v, "++Fortnite+Release-33.00");
        put_u32(&mut v, live as u32);
        put_i64(&mut v, 123);
        put_u32(&mut v, 0);
        put_u32(&mut v, 1);
        put_i32(&mut v, key.len() as i32);
        v.extend_from_slice(key);
        v
    }

    fn named(name: &str) -> Vec<u8> {
        let mut v = vec![16];
        put_fstring(&mut v, name);
        v
    }

    fn player_hex(id: &[u8; 8]) -> Vec<u8> {
        let mut v = vec![17, 8];
        v.extend_from_slice(id);
        v
    }

    fn elim(victim: &[u8], eliminator: &[u8], knocked: bool) -> Vec<u8> {
        let mut p = vec![];
        put_i32(&mut p, ELIMINATION_VERSION);
        p.extend(std::iter::repeat(0u8).take(161));
        p.extend_from_slice(victim);
        p.extend_from_slice(eliminator);
        p.push(7);
        put_u32(&mut p, knocked as u32);
        put_u32(&mut p, 0);
        p
    }

    fn encrypt(key: &[u8], plain: &[u8]) -> Vec<u8> {
        let cipher = aes::Aes256::new_from_slice(key).unwrap();
        let mut buf = plain.to_vec();
        let n = buf.len();
        buf.resize(n + 16, 0);
        cipher.encrypt_padded_mut::<Pkcs7>(&mut buf, n).unwrap().to_vec()
    }

    fn event(group: &str, start_ms: u32, data: &[u8]) -> Vec<u8> {
        let mut p = vec![];
        put_fstring(&mut p, "event-1");
        put_fstring(&mut p, group);
        put_fstring(&mut p, "meta");
        put_u32(&mut p, start_ms);
        put_u32(&mut p, start_ms + 1);
        put_i32(&mut p, data.len() as i32);
        p.extend_from_slice(data);
        let mut v = vec![];
        put_u32(&mut v, EVENT_CHUNK);
        put_i32(&mut v, p.len() as i32);
        v.extend_from_slice(&p);
        v
    }

    #[test]
    fn header_live_truncated_and_bad_magic() {
        let key = [7u8; 32];
        let bytes = header(true, 12_000, &key);
        let mut src = MemSrc { d: bytes.clone(), pos: 0 };
        let h = read_header(&mut src).unwrap();
        assert!(h.is_live);
        assert_eq!((h.length_ms, h.key.as_slice()), (12_000, &key[..]));
        // a file that just appeared: live, not an error
        let p = temp("empty", &[]);
        assert!(read_replay(&p).unwrap().is_live);
        let _ = std::fs::remove_file(&p);
        let p = temp("truncated", &bytes[..bytes.len() - 4]);
        assert!(read_replay(&p).unwrap().is_live);
        let _ = std::fs::remove_file(&p);
        let p = temp("bad", b"not a replay at all");
        assert_eq!(read_replay(&p).unwrap_err(), "Not an Unreal replay");
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn replay_reads_encrypted_eliminations() {
        let key = [9u8; 32];
        let me = [1u8; 8];
        let mut bytes = header(false, 600_000, &key);
        let mut skip = vec![];
        put_u32(&mut skip, 1);
        put_i32(&mut skip, 4);
        skip.extend_from_slice(b"data");
        bytes.extend_from_slice(&skip);
        // knocked an enemy (kill); finished them 50 s later (within bleed out: nothing)
        bytes.extend(event("playerElim", 100_000, &encrypt(&key, &elim(&player_hex(&[2; 8]), &player_hex(&me), true))));
        bytes.extend(event("playerElim", 150_000, &encrypt(&key, &elim(&player_hex(&[2; 8]), &player_hex(&me), false))));
        // somebody else's elimination
        bytes.extend(event("playerElim", 200_000, &encrypt(&key, &elim(&player_hex(&[3; 8]), &player_hex(&[4; 8]), false))));
        // got knocked by a bot (death)
        bytes.extend(event("playerElim", 300_000, &encrypt(&key, &elim(&player_hex(&me), &named("Bot"), true))));
        // another event group is skipped, not decrypted
        bytes.extend(event("other", 100, b"garbage"));
        let p = temp("full", &bytes);
        let r = read_replay(&p).unwrap();
        let _ = std::fs::remove_file(&p);
        assert!(!r.is_live);
        assert_eq!(r.length_ms, 600_000);
        assert_eq!(r.eliminations.len(), 4);
        assert_eq!(r.eliminations[0], Elimination { time_ms: 100_000, eliminated: "0202020202020202".into(), eliminator: "0101010101010101".into(), knocked: true });
        assert_eq!(r.eliminations[3], Elimination { time_ms: 300_000, eliminated: "0101010101010101".into(), eliminator: "Bot".into(), knocked: true });
        let hits = elimination_hits(&r, 1_700_000_000.0, "0101010101010101");
        assert_eq!(hits.len(), 2);
        assert_eq!((hits[0].key, hits[0].label.as_str(), hits[0].rank), ("auto_fortnite_kill", "Kill", 3));
        assert_eq!(hits[0].at, event_epoch(1_700_000_000.0, 600_000, 100_000));
        assert_eq!((hits[1].key, hits[1].label.as_str(), hits[1].rank), ("auto_fortnite_death", "Death", 1));
        assert_eq!(hits[1].at, event_epoch(1_700_000_000.0, 600_000, 300_000));
    }

    #[test]
    fn elimination_rules() {
        let me = "aa";
        let e = |time_ms, eliminated: &str, eliminator: &str, knocked| Elimination { time_ms, eliminated: eliminated.into(), eliminator: eliminator.into(), knocked };
        let r = |elims: Vec<Elimination>| Replay { is_live: false, length_ms: 60_000, eliminations: elims };

        // a knock on someone else is a kill; finishing them within the bleed out time adds nothing
        let hits = elimination_hits(&r(vec![e(10_000, "bb", me, true), e(74_999, "bb", me, false)]), 1000.0, me);
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].key, hits[0].rank), ("auto_fortnite_kill", 3));
        assert_eq!(hits[0].at, 1000.0 - 60.0 + 10.0);

        // a finish after 65 s is a new elimination and counts
        let hits = elimination_hits(&r(vec![e(10_000, "bb", me, true), e(75_000, "bb", me, false)]), 1000.0, me);
        assert_eq!(hits.iter().map(|h| h.key).collect::<Vec<_>>(), ["auto_fortnite_kill", "auto_fortnite_kill"]);

        // a finish by somebody else within the bleed out time adds nothing; outside it counts for them only
        assert!(elimination_hits(&r(vec![e(10_000, "bb", "cc", true), e(20_000, "bb", me, false)]), 1000.0, me).is_empty());
        let hits = elimination_hits(&r(vec![e(10_000, "bb", "cc", true), e(80_000, "bb", me, false)]), 1000.0, me);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].key, "auto_fortnite_kill");

        // getting knocked is a death, and the victim wins over the eliminator
        let hits = elimination_hits(&r(vec![e(10_000, me, "bb", true), e(20_000, me, me, false)]), 1000.0, me);
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].key, hits[0].label.as_str(), hits[0].rank), ("auto_fortnite_death", "Death", 1));

        // deaths without a knock count
        let hits = elimination_hits(&r(vec![e(5_000, me, "cc", false), e(30_000, me, "bb", false)]), 1000.0, me);
        assert_eq!(hits.len(), 2);
        assert!(hits.iter().all(|h| h.key == "auto_fortnite_death"));

        // eliminations of others are not ours
        assert!(elimination_hits(&r(vec![e(5_000, "bb", "cc", false)]), 1000.0, me).is_empty());
    }

    #[test]
    fn record_replays_setting() {
        fn settings(payload: &[u8]) -> Vec<u8> {
            let mut v = vec![0u8; 16];
            let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            z.write_all(payload).unwrap();
            v.extend_from_slice(&z.finish().unwrap());
            v
        }
        let payload = |value: u8| {
            let mut p = SETTING_TAG.to_vec();
            p.extend_from_slice(&[0u8; 8]);
            p.push(value);
            p
        };
        assert!(replay_disabled_bytes(&settings(&payload(0))));
        assert!(!replay_disabled_bytes(&settings(&payload(0x10))));
        assert!(!replay_disabled_bytes(&settings(b"no tag here")));
        assert!(!replay_disabled_bytes(&[0u8; 16]));
        let mut bad = vec![0u8; 16];
        bad.extend_from_slice(b"not zlib");
        assert!(!replay_disabled_bytes(&bad));
    }

    #[test]
    fn strings_and_players() {
        let mut m = MemSrc { d: vec![3], pos: 0 };
        assert_eq!(read_player(&mut m).unwrap(), "");
        let mut m = MemSrc { d: named("Bot_1"), pos: 0 };
        assert_eq!(read_player(&mut m).unwrap(), "Bot_1");
        let mut m = MemSrc { d: vec![17, 2, 0xAB, 0x0F], pos: 0 };
        assert_eq!(read_player(&mut m).unwrap(), "ab0f");
        let mut m = MemSrc { d: vec![99], pos: 0 };
        assert_eq!(read_player(&mut m).unwrap(), "");

        // positive length: ASCII only, bytes above 127 read as '?', trailing NULs trimmed
        let mut m = MemSrc { d: vec![5, 0, 0, 0, b'H', b'i', 0xE9, 0, 0], pos: 0 };
        assert_eq!(read_fstring(&mut m).unwrap(), "Hi?");
        // negative length: UTF-16LE code units
        let mut d = (-3i32).to_le_bytes().to_vec();
        for u in [0x41u16, 0x42, 0] { d.extend_from_slice(&u.to_le_bytes()); }
        let mut m = MemSrc { d, pos: 0 };
        assert_eq!(read_fstring(&mut m).unwrap(), "AB");
        // surrogate pair
        let mut d = (-2i32).to_le_bytes().to_vec();
        for u in "🎮".encode_utf16() { d.extend_from_slice(&u.to_le_bytes()); }
        let mut m = MemSrc { d, pos: 0 };
        assert_eq!(read_fstring(&mut m).unwrap(), "🎮");
        let mut m = MemSrc { d: vec![0, 0, 0, 0], pos: 0 };
        assert_eq!(read_fstring(&mut m).unwrap(), "");
        // truncated: Eof
        let mut m = MemSrc { d: vec![5, 1, 2], pos: 0 };
        assert!(matches!(read_fstring(&mut m), Err(RErr::Eof)));
    }

    #[test]
    fn login_line_account_id() {
        let id = "0123456789ABCDEF0123456789abcdef";
        let line = format!("[12:00] LogOnline: Successfully logged in user. UserId=[{id}] Name=Me");
        assert_eq!(account_id_in_line(&line).as_deref(), Some("0123456789abcdef0123456789abcdef"));
        assert_eq!(account_id_in_line("Successfully logged in user. UserId=[0123456789abcdef0123456789abcde]"), None);
        assert_eq!(account_id_in_line("Successfully logged in user. UserId=[zzzz456789abcdef0123456789abcdef]"), None);
        let other = "Successfully logged in user. UserId=[zzzz] then Successfully logged in user. UserId=[ABCDEF0123456789ABCDEF0123456789]";
        assert_eq!(account_id_in_line(other).as_deref(), Some("abcdef0123456789abcdef0123456789"));

        // read_account_id scans a log file line by line
        let dir = std::env::temp_dir().join(format!("echo-fortnite-log-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let log = dir.join("FortniteGame.log");
        std::fs::write(&log, format!("boot\nSomething\n{line}\n")).unwrap();
        assert_eq!(read_account_id(&log).as_deref(), Some("0123456789abcdef0123456789abcdef"));
        std::fs::write(&log, "no login\n").unwrap();
        assert_eq!(read_account_id(&log), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn event_epoch_counts_back_from_the_header_length() {
        assert_eq!(event_epoch(1_700_000_000.0, 600_000, 500_000), 1_699_999_900.0);
        assert_eq!(event_epoch(1_700_000_000.5, 1_000, 0), 1_700_000_000.5 - 1.0);
    }
}
