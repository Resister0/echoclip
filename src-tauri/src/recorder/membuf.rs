//! The replay buffer in memory ("Keep the buffer in: Memory", Settings > Quality). ffmpeg sends each 2 s piece over a
//! connection on this PC instead of writing a file, and I keep the pieces here. Files only come when a clip is saved
//! (`files`), so the drive rests in between. The same way on Windows and Linux: /dev/shm would only exist on one.
//!
//! The pieces keep the names their files would have (`seg_0003.ts` in the buffer folder), so everything that lists the
//! buffer asks `list` and works the same for both places. When memory runs low, new pieces go to the drive and the ones
//! here stay until they're old: no restart, no lost buffer. Not when the drive is full, which is often why somebody picked memory: then
//! the pieces stay here as long as 1 GB of memory is free (24 Dec 2026; they were written into nothing before, and the clip had a hole).

use super::{log_later, log_line, modified, SEG};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

/// Server switch `off:ram_buffer` (rec_core.rs): the buffer goes to the drive whatever is set
pub static OFF: AtomicBool = AtomicBool::new(false);
/// ffmpeg couldn't reach me on this PC (a firewall that blocks programs from each other): the drive until Echo restarts
static BLOCKED: AtomicBool = AtomicBool::new(false);
/// what the pieces take now, in bytes (Echo's own memory numbers leave it out: it's the player's choice)
static HELD: AtomicU64 = AtomicU64::new(0);
/// buffer folder -> the pieces kept in memory for it
static BUFS: Mutex<Option<HashMap<PathBuf, Arc<Buf>>>> = Mutex::new(None);

const GB: u64 = 1024 * 1024 * 1024;
/// new pieces go to the drive below this much free memory, and back to memory above the second
const LOW: u64 = 2 * GB;
const FINE: u64 = 3 * GB;
/// ... unless the drive has less room than this and there is still this much memory
const ROOM: u64 = GB / 2;
const LAST: u64 = GB;
/// how long an answer about the drive's room counts
const LOOK: Duration = Duration::from_secs(60);
/// a piece waits this long at most for the ones that connected before it (`Turns`)
const TURN: Duration = Duration::from_millis(if cfg!(test) { 3000 } else { 500 }); // (a busy PC may hold up a test for longer)
/// the pieces' memory comes in blocks of this size, used again by the next piece
const BLOCK: usize = 256 * 1024;
/// the size of an MPEG-TS packet
const TS: usize = 188;
/// a stopped recorder's pieces stay this long (a save right after the game closed), then the memory is given back
const AFTER_STOP: Duration = Duration::from_secs(180);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the buffer needs, and whether this PC gets the choice: at most a quarter of its memory, with 4 GB left over
pub fn fits(need: u64, total: u64) -> bool {
    need <= total / 4 && total.saturating_sub(need) >= 4 * GB
}

/// Bytes the pieces take now
pub fn held() -> u64 {
    HELD.load(Ordering::Relaxed)
}

/// (all, free) memory of this PC in bytes; free counts what the system can give back at once (file cache)
pub fn ram() -> Option<(u64, u64)> {
    #[cfg(windows)]
    {
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        // SAFETY: m is a whole status struct with its length set, alive for the call.
        unsafe { GlobalMemoryStatusEx(&mut m) }.ok()?;
        Some((m.ullTotalPhys, m.ullAvailPhys))
    }
    #[cfg(not(windows))]
    meminfo(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

#[cfg(any(not(windows), test))]
fn meminfo(text: &str) -> Option<(u64, u64)> {
    let kb = |name: &str| text.lines().find(|l| l.starts_with(name))?.split_whitespace().nth(1)?.parse::<u64>().ok();
    Some((kb("MemTotal:")? * 1024, kb("MemAvailable:")? * 1024))
}

/// to the drive now? `was` = the piece before went there (two limits, so it doesn't switch back and forth)
fn to_drive(free: Option<u64>, was: bool) -> bool {
    free.is_some_and(|f| f < if was { FINE } else { LOW })
}

/// blocks no piece uses now, for the next one
#[derive(Default)]
struct Spare(Mutex<Vec<Box<[u8]>>>);

impl Drop for Spare {
    fn drop(&mut self) {
        HELD.fetch_sub((lock(&self.0).len() * BLOCK) as u64, Ordering::Relaxed);
    }
}

/// one piece's bytes in blocks; the blocks go back to `spare` when nobody reads them any more
struct Bytes {
    blocks: Vec<Box<[u8]>>,
    len: usize,
    spare: Arc<Spare>,
}

impl Bytes {
    fn add(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            let at = self.len % BLOCK;
            if at == 0 && self.len / BLOCK == self.blocks.len() {
                let used_before = lock(&self.spare.0).pop();
                self.blocks.push(used_before.unwrap_or_else(|| {
                    HELD.fetch_add(BLOCK as u64, Ordering::Relaxed);
                    vec![0; BLOCK].into_boxed_slice()
                }));
            }
            let n = data.len().min(BLOCK - at);
            if let Some(b) = self.blocks.last_mut() {
                b[at..at + n].copy_from_slice(&data[..n]);
            }
            self.len += n;
            data = &data[n..];
        }
    }

    fn write_to(&self, w: &mut impl Write) -> std::io::Result<()> {
        let mut left = self.len;
        for b in &self.blocks {
            let n = left.min(BLOCK);
            w.write_all(&b[..n])?;
            left -= n;
        }
        Ok(())
    }
}

impl Drop for Bytes {
    fn drop(&mut self) {
        let mut spare = lock(&self.spare.0);
        for b in self.blocks.drain(..) {
            if spare.len() < 64 {
                spare.push(b);
            } else {
                HELD.fetch_sub(BLOCK as u64, Ordering::Relaxed);
            }
        }
    }
}

enum Kept {
    Memory(Mutex<Bytes>),
    File,
}

struct Piece {
    path: PathBuf,
    wrote: Mutex<SystemTime>,
    data: Kept,
    /// the drive didn't take it. It keeps its place all the same: ffmpeg's names go round, and one place less took the file of a piece
    /// that was just finished for the oldest one, and deleted it (24 Dec 2026, before it went out)
    lost: AtomicBool,
}

/// The connections that haven't said yet what they are, in the order they came. Each is read on a thread of its own, and on a busy PC the
/// thread of a later piece can be the first to run: the two pieces then had each other's name and place (28 Dec 2026)
#[derive(Default)]
struct Turns(Mutex<BTreeSet<u64>>, Condvar);

impl Turns {
    /// Waits until everything that came before `me` is a piece or no piece. A program that connects and says nothing costs this once
    fn wait(&self, me: u64) {
        let before = |s: &mut BTreeSet<u64>| s.first().is_some_and(|f| *f < me);
        let (mut open, _) = self.1.wait_timeout_while(lock(&self.0), TURN, before).unwrap_or_else(|e| e.into_inner());
        open.retain(|k| *k >= me);
    }
    fn done(&self, me: u64) {
        lock(&self.0).remove(&me);
        self.1.notify_all();
    }
}

struct Buf {
    dir: PathBuf,
    port: u16,
    /// pieces kept, and how many numbers there are before the names start over (ffmpeg's -segment_wrap)
    wrap: usize,
    pieces: Mutex<VecDeque<Arc<Piece>>>,
    spare: Arc<Spare>,
    n: AtomicUsize,
    turns: Turns,
    on_drive: AtomicBool,
    /// memory is low, and the drive has no room for the pieces either
    stuck: AtomicBool,
    /// the last look at the drive's room: when, and whether it was full
    full: Mutex<Option<(Instant, bool)>>,
    stop: AtomicBool,
    free: fn() -> Option<u64>,
    room: fn(&Path) -> Option<u64>,
}

impl Buf {
    /// asked only when memory is low
    fn drive_full(&self) -> bool {
        let mut f = lock(&self.full);
        if let Some((_, full)) = f.filter(|(t, _)| t.elapsed() < LOOK) {
            return full;
        }
        let full = (self.room)(&self.dir).is_some_and(|r| r < ROOM);
        *f = Some((Instant::now(), full));
        full
    }

    /// The drive didn't take a piece: what came of it is no use, and the next ones stay in memory where they can
    fn refused(&self, p: &Arc<Piece>, e: &std::io::Error) {
        *lock(&self.full) = Some((Instant::now(), true));
        p.lost.store(true, Ordering::Relaxed);
        let _ = std::fs::remove_file(&p.path);
        crate::hiccups::note("buffer-drive", 2000, 1, log_later, || format!("buffer: the drive didn't take a piece ({e}) - 2 seconds are missing"));
    }

    /// room for one more piece; the oldest goes (a save that still reads it keeps its own hold on it)
    fn begin(&self) -> Arc<Piece> {
        let n = self.n.fetch_add(1, Ordering::Relaxed);
        let path = self.dir.join(format!("seg_{:04}.ts", n % self.wrap));
        let was = self.on_drive.load(Ordering::Relaxed);
        let free = (self.free)();
        let low = to_drive(free, was);
        let stuck = low && free.is_some_and(|f| f >= LAST) && self.drive_full();
        if stuck != self.stuck.swap(stuck, Ordering::Relaxed) && stuck {
            log_later("buffer: this PC is low on memory and the drive is full - new pieces stay in memory");
        }
        let drive = low && !stuck;
        if drive != was {
            self.on_drive.store(drive, Ordering::Relaxed);
            if !stuck {
                log_later(if drive { "buffer: this PC is low on memory - new pieces go to the drive" } else { "buffer: enough memory again - new pieces stay in memory" });
            }
        }
        let data = if drive {
            Kept::File
        } else {
            Kept::Memory(Mutex::new(Bytes { blocks: Vec::new(), len: 0, spare: self.spare.clone() }))
        };
        let p = Arc::new(Piece { path, wrote: Mutex::new(SystemTime::now()), data, lost: AtomicBool::new(false) });
        let mut all = lock(&self.pieces);
        while all.len() >= self.wrap {
            if let Some(old) = all.pop_front() {
                if matches!(old.data, Kept::File) {
                    let _ = std::fs::remove_file(&old.path);
                }
            }
        }
        all.push_back(p.clone());
        p
    }

    /// one connection = one piece, until ffmpeg closes it. `me` = the how manieth connection it is
    fn take(&self, mut c: TcpStream, me: u64) {
        let mut chunk = vec![0u8; 64 * 1024];
        let mut first = 0;
        while first < 2 * TS {
            match more(&mut c, &mut chunk[first..]) {
                0 => break,
                n => first += n,
            }
        }
        if !is_piece(&chunk[..first]) {
            self.turns.done(me);
            return; // not ffmpeg: another program looking at open ports
        }
        self.turns.wait(me);
        let p = self.begin();
        self.turns.done(me);
        let mut file = match p.data {
            Kept::File => std::fs::File::create(&p.path).map_err(|e| self.refused(&p, &e)).ok(),
            Kept::Memory(_) => None,
        };
        let mut n = first;
        loop {
            match &p.data {
                Kept::Memory(b) => lock(b).add(&chunk[..n]),
                Kept::File => {
                    // (after a failed write ffmpeg's bytes are still read: it would end when nobody takes them)
                    if let Some(Err(e)) = file.as_mut().map(|f| f.write_all(&chunk[..n])) {
                        file = None;
                        self.refused(&p, &e);
                    }
                }
            }
            *lock(&p.wrote) = SystemTime::now();
            n = more(&mut c, &mut chunk);
            if n == 0 {
                return; // (also when ffmpeg was ended in the middle of a piece: what came stays, like a cut file)
            }
        }
    }
}

/// The next bytes, 0 = that was all. An interrupted read is asked again: going around the loop instead put the bytes before it into the piece a
/// second time (28 Dec 2026, found by reading)
fn more(c: &mut impl Read, to: &mut [u8]) -> usize {
    loop {
        match c.read(to) {
            Ok(n) => return n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return 0,
        }
    }
}

/// MPEG-TS has a sync byte at the start of every packet, Matroska (AV1) its header. One sync byte isn't enough: it is a
/// "G", and a web page asking for this port sends "GET".
fn is_piece(first: &[u8]) -> bool {
    (first.first() == Some(&0x47) && first.get(TS) == Some(&0x47)) || first.starts_with(&[0x1A, 0x45, 0xDF, 0xA3])
}

fn of(dir: &Path) -> Option<Arc<Buf>> {
    lock(&BUFS).as_ref()?.get(dir).cloned()
}

/// Bytes in the other buffers: those stay when `dir` starts again (the second monitor has one of its own)
fn others(dir: &Path) -> u64 {
    let all: Vec<Arc<Buf>> = lock(&BUFS).iter().flatten().filter(|b| b.0 != dir).map(|b| b.1.clone()).collect();
    let blocks = |b: &Buf| lock(&b.pieces).iter().map(|p| if let Kept::Memory(m) = &p.data { lock(m).blocks.len() } else { 0 }).sum::<usize>() + lock(&b.spare.0).len();
    all.iter().map(|b| (blocks(b) * BLOCK) as u64).sum()
}

/// is so much memory free right now, and enough left for the rest of the PC?
pub(super) fn room_for(need: u64) -> bool {
    ram().is_some_and(|(_, free)| free >= need + LOW)
}

/// Opens a buffer in memory for `dir` that holds `secs` seconds and takes about `need` bytes. Nothing is opened (= the
/// drive) when the PC has no room for it.
pub(super) fn open(dir: &Path, secs: u32, need: u64) {
    if OFF.load(Ordering::Relaxed) || BLOCKED.load(Ordering::Relaxed) {
        return;
    }
    let Some((total, free)) = ram() else { return };
    // (the pieces from before a restart make room for the new ones, oldruns.rs)
    if !fits(need, total) || free + held().saturating_sub(others(dir)) < need + LOW {
        log_line(&format!("buffer: in memory it needs {:.1} GB, {:.1} of {:.1} GB are free - it goes to the drive", need as f64 / 1e9, free as f64 / 1e9, total as f64 / 1e9));
        return;
    }
    match open_with(dir, wrap_for(secs), || ram().map(|r| r.1)) {
        Ok(()) => log_line(&format!("buffer: in memory, about {:.1} GB", need as f64 / 1e9)),
        Err(e) => log_line(&format!("buffer: no connection to ffmpeg on this PC ({e}) - it goes to the drive")),
    }
}

fn open_with(dir: &Path, wrap: usize, free: fn() -> Option<u64>) -> std::io::Result<()> {
    open_in(dir, wrap, free, super::free_space)
}

fn open_in(dir: &Path, wrap: usize, free: fn() -> Option<u64>, room: fn(&Path) -> Option<u64>) -> std::io::Result<()> {
    close(dir);
    let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let port = l.local_addr()?.port();
    let buf = Arc::new(Buf {
        dir: dir.to_path_buf(), port, wrap: wrap.max(2), pieces: Mutex::default(), spare: Arc::default(), n: AtomicUsize::new(0),
        turns: Turns::default(), on_drive: AtomicBool::new(false), stuck: AtomicBool::new(false), full: Mutex::new(None), stop: AtomicBool::new(false), free, room,
    });
    lock(&BUFS).get_or_insert_with(HashMap::new).insert(dir.to_path_buf(), buf.clone());
    std::thread::spawn(move || {
        for (me, c) in (0u64..).zip(l.incoming()) {
            if buf.stop.load(Ordering::Relaxed) {
                break;
            }
            let Ok(c) = c else { continue };
            // each on its own thread: a stranger that connects and says nothing must not hold up the next piece
            let b = buf.clone();
            lock(&buf.turns.0).insert(me);
            if std::thread::Builder::new().stack_size(128 * 1024).spawn(move || b.take(c, me)).is_err() {
                buf.turns.done(me);
            }
        }
        drop(l);
        std::thread::sleep(AFTER_STOP);
        let mut all = lock(&BUFS);
        if all.as_ref().and_then(|m| m.get(&buf.dir)).is_some_and(|b| Arc::ptr_eq(b, &buf)) {
            if let Some(m) = all.as_mut() {
                m.remove(&buf.dir);
            }
        }
    });
    Ok(())
}

/// the buffer open for `dir` right now. None = the pieces are files, also when memory was picked and there was no room for it
fn running(dir: &Path) -> Option<Arc<Buf>> {
    of(dir).filter(|b| !b.stop.load(Ordering::Relaxed))
}
pub(super) fn in_memory(dir: &Path) -> bool {
    running(dir).is_some()
}

/// Does this buffer need room on its drive now? None = it isn't kept in memory at all (or was let go of)
pub fn wants_drive(dir: &Path) -> Option<bool> {
    of(dir).map(|b| b.on_drive.load(Ordering::Relaxed) || b.stuck.load(Ordering::Relaxed))
}

/// Where ffmpeg writes the pieces: the open buffer in memory, else files in `dir`
pub(super) fn target(dir: &Path) -> String {
    match running(dir) {
        Some(b) => format!("tcp://127.0.0.1:{}?n=%04d", b.port),
        None => dir.join("seg_%04d.ts").to_string_lossy().into_owned(),
    }
}

/// The recorder stopped: no more pieces. The ones here stay for a save, for a while (`AFTER_STOP`).
pub(super) fn stopped(dir: &Path) {
    if let Some(b) = of(dir) {
        if !b.stop.swap(true, Ordering::Relaxed) {
            let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, b.port)); // wakes the thread that waits for a connection
        }
    }
}

/// Lets go of the pieces for `dir` (a new start empties the buffer)
pub(super) fn close(dir: &Path) {
    stopped(dir);
    let old = lock(&BUFS).as_mut().and_then(|m| m.remove(dir));
    // the thread that listens holds on to the buffer for a while: every restart left a whole one in memory for three minutes
    // more. A save that still reads a piece has its own hold on it (23 Dec 2026).
    if let Some(b) = old {
        let gone = std::mem::take(&mut *lock(&b.pieces));
        drop(gone);
        HELD.fetch_sub((std::mem::take(&mut *lock(&b.spare.0)).len() * BLOCK) as u64, Ordering::Relaxed);
    }
}

/// One piece that outlives its buffer (oldruns.rs)
pub(super) struct Held(Arc<Piece>);
impl Held {
    pub(super) fn write_to(&self, to: &Path, wrote: SystemTime) -> std::io::Result<()> {
        let Kept::Memory(b) = &self.0.data else { return Err(std::io::ErrorKind::NotFound.into()) };
        let mut f = std::fs::File::create(to)?;
        lock(b).write_to(&mut f)?;
        f.set_modified(wrote) // the names on the sound tracks go by it
    }
}

/// All pieces of a stopped recorder, oldest first, taken out of the buffer: the ones in memory in hand, the others as files where they are
pub(super) fn take(dir: &Path) -> Vec<(SystemTime, PathBuf, Option<Held>)> {
    if of(dir).is_none() {
        return list(dir).unwrap_or_default().into_iter().map(|(t, p)| (t, p, None)).collect();
    }
    stopped(dir);
    let Some(b) = lock(&BUFS).as_mut().and_then(|m| m.remove(dir)) else { return vec![] };
    let all = std::mem::take(&mut *lock(&b.pieces));
    let one = |p: Arc<Piece>| {
        let t = *lock(&p.wrote);
        (t, p.path.clone(), matches!(p.data, Kept::Memory(_)).then(|| Held(p.clone())))
    };
    all.into_iter().filter(|p| !p.lost.load(Ordering::Relaxed)).map(one).collect()
}

/// ffmpeg quit: was it because it couldn't send me its pieces? `from` = where its words since this start begin in the
/// log. Then the same way is tried again with the drive, and the drive is used until Echo restarts.
pub(super) fn refused(dir: &Path, from: u64) -> bool {
    let none_came = of(dir).is_some_and(|b| b.n.load(Ordering::Relaxed) == 0);
    let log = if none_came { std::fs::read(super::log_path()).unwrap_or_default() } else { Vec::new() };
    let no = none_came && names_the_connection(&String::from_utf8_lossy(&log[log.len().min(from as usize)..]));
    if no {
        BLOCKED.store(true, Ordering::Relaxed);
        log_line("buffer: ffmpeg can't reach Echo on this PC (a firewall?) - the buffer goes to the drive");
    }
    no
}

/// ffmpeg names the address it couldn't open; an encoder that doesn't work says other things
fn names_the_connection(said: &str) -> bool {
    said.contains("tcp://127.0.0.1:") || said.contains("Connection to tcp")
}

/// When ffmpeg last sent something, also when the drive didn't take it: the recorder runs, and a restart would throw away the good
/// minutes that are still in memory
pub(super) fn newest(dir: &Path) -> Option<SystemTime> {
    match of(dir) {
        Some(b) => lock(&b.pieces).back().map(|p| *lock(&p.wrote)),
        None => Some(list(dir).ok()?.last()?.0),
    }
}

/// All pieces of the buffer, oldest first, with the time each was last written: from memory or from the folder
pub(super) fn list(dir: &Path) -> std::io::Result<Vec<(SystemTime, PathBuf)>> {
    let mut v: Vec<(SystemTime, PathBuf)> = match of(dir) {
        // in the order they came: on a busy PC the last bytes of one can be read after the first ones of the next
        Some(b) => return Ok(lock(&b.pieces).iter().filter(|p| !p.lost.load(Ordering::Relaxed)).map(|p| (*lock(&p.wrote), p.path.clone())).collect()),
        None => std::fs::read_dir(dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "ts"))
            .filter_map(|p| modified(&p).map(|t| (t, p)))
            .collect(),
    };
    v.sort();
    newest_last(&mut v);
    Ok(v)
}

/// When the names start over, ffmpeg closes the last piece and empties `seg_0000.ts` in the same instant, so both files
/// have one time (2000 of 2000 tries) and the name put the new, still empty one first. It was taken for the finished
/// piece: the end of 20 minutes of a Record (23 Dec 2026). Pieces that follow each other normally keep their order.
fn newest_last(v: &mut [(SystemTime, PathBuf)]) {
    let number = |p: &PathBuf| p.file_stem()?.to_str()?.rsplit('_').next()?.parse::<usize>().ok();
    if let [.., a, b] = v {
        if a.0 == b.0 && number(&a.1) == Some(0) && number(&b.1).is_some_and(|n| n > 1) {
            std::mem::swap(a, b);
        }
    }
}

/// Deletes the pieces (the privacy key). Returns how many went.
pub(super) fn wipe(dir: &Path) -> usize {
    let Some(b) = of(dir) else {
        let (all, end) = (list(dir).unwrap_or_default(), super::oldruns::patience());
        // the newest one may still be written, and is refused as long as that lasts
        return all.iter().enumerate().filter(|(i, (_, p))| {
            let end = if i + 1 < all.len() { end } else { std::time::Instant::now() };
            super::oldruns::patient(end, || std::fs::remove_file(p)).is_ok()
        }).count();
    };
    let gone: Vec<Arc<Piece>> = lock(&b.pieces).drain(..).collect();
    for p in gone.iter().filter(|p| matches!(p.data, Kept::File)) {
        let _ = std::fs::remove_file(&p.path);
    }
    gone.len()
}

/// The files written for a save; the folder goes when the save is done
#[derive(Default)]
pub(super) struct Written(Option<PathBuf>);
impl Written {
    pub(super) fn at(dir: PathBuf) -> Written {
        Written(Some(dir))
    }
}

impl Drop for Written {
    fn drop(&mut self) {
        if let Some(d) = self.0.take() {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

/// `segs` as files ffmpeg can read. Pieces that are files already stay as they are; the ones in memory are written into a
/// folder of their own next to them, deleted when `Written` goes.
pub(super) fn files(dir: &Path, segs: Vec<(SystemTime, PathBuf)>) -> Result<(Vec<(SystemTime, PathBuf)>, Written), String> {
    files_at(dir, segs, dir)
}

/// ... in a folder inside `place`
pub(super) fn files_at(dir: &Path, segs: Vec<(SystemTime, PathBuf)>, place: &Path) -> Result<(Vec<(SystemTime, PathBuf)>, Written), String> {
    static N: AtomicUsize = AtomicUsize::new(0);
    let Some(b) = of(dir) else { return Ok((segs, Written::default())) };
    let held: HashMap<PathBuf, Arc<Piece>> = lock(&b.pieces).iter().map(|p| (p.path.clone(), p.clone())).collect();
    let to = place.join(format!("save_{}_{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let bad = |e: std::io::Error| format!("The clip's pieces couldn't be written to the drive ({e})");
    std::fs::create_dir_all(&to).map_err(bad)?;
    let written = Written(Some(to.clone()));
    // the join looks for the pieces' lengths next to the first one
    let _ = std::fs::copy(dir.join(super::save::PIECE_LIST), to.join(super::save::PIECE_LIST));
    let mut out = Vec::with_capacity(segs.len());
    for (t, path) in segs {
        let Some(p) = held.get(&path) else { continue }; // overwritten since: too old for this clip
        let name = path.file_name().unwrap_or_default();
        let at = to.join(name);
        match &p.data {
            Kept::Memory(bytes) => {
                let mut f = std::fs::File::create(&at).map_err(bad)?;
                lock(bytes).write_to(&mut f).map_err(bad)?;
                let _ = f.set_modified(t); // the apps' names on the sound tracks go by when a piece was recorded, not by now
            }
            // moved next to the others, so all of them have one list
            Kept::File => {
                if std::fs::hard_link(&path, &at).is_err() {
                    match std::fs::copy(&path, &at) {
                        // gone since: 2 seconds are missing, the rest of the clip is there
                        Err(_) if !path.exists() => continue,
                        r => r.map_err(bad)?,
                    };
                }
            }
        }
        out.push((t, at));
    }
    Ok((out, written))
}

/// The piece list has ffmpeg's own names in it: `127.0.0.1:4711?n=0003` is `seg_0003.ts`
pub(super) fn listed_name(name: &str) -> String {
    match name.rsplit_once("?n=") {
        Some((_, n)) => format!("seg_{n}.ts"),
        None => name.to_string(),
    }
}

/// Pieces for `secs` seconds and the spare ones a long save needs
pub(crate) fn wrap_for(secs: u32) -> usize {
    (secs / SEG + 20) as usize
}

/// a test's pieces ended when it says
#[cfg(test)]
pub(super) fn set_times(dir: &Path, at: impl Fn(usize) -> SystemTime) {
    for (i, p) in lock(&of(dir).unwrap().pieces).iter().enumerate() {
        *lock(&p.wrote) = at(i);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Stdio;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("echo_membuf_{}_{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn send(dir: &Path, bytes: &[u8]) {
        let at = target(dir);
        let port: u16 = at.trim_start_matches("tcp://127.0.0.1:").split('?').next().unwrap().parse().unwrap();
        TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap().write_all(bytes).unwrap();
    }
    fn wait_for(what: impl Fn() -> bool) {
        let t = std::time::Instant::now();
        while !what() {
            assert!(t.elapsed() < Duration::from_secs(10), "waited too long");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn piece(n: u8, len: usize) -> Vec<u8> {
        let mut v = vec![n; len];
        v[0] = 0x47;
        v[TS] = 0x47;
        v
    }
    fn lots() -> Option<u64> {
        Some(16 * GB)
    }

    #[test]
    fn the_piece_that_starts_the_names_over_is_the_newest() {
        let d = dir("wrap");
        let t = SystemTime::now();
        let put = |n: &str, body: &[u8], ago: u64| {
            std::fs::write(d.join(n), body).unwrap();
            std::fs::File::options().write(true).open(d.join(n)).unwrap().set_modified(t - Duration::from_secs(ago)).unwrap();
        };
        let names = || list(&d).unwrap().into_iter().map(|(_, p)| p.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>();
        put("seg_0318.ts", b"x", 2);
        put("seg_0319.ts", b"x", 0);
        put("seg_0000.ts", b"", 0);
        assert_eq!(names(), ["seg_0318.ts", "seg_0319.ts", "seg_0000.ts"]);
        put("seg_0001.ts", b"", 0);
        for old in ["seg_0318.ts", "seg_0319.ts"] {
            std::fs::remove_file(d.join(old)).unwrap();
        }
        assert_eq!(names(), ["seg_0000.ts", "seg_0001.ts"], "the start: one after the other as always");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn who_gets_the_choice() {
        let mb = 1024 * 1024;
        assert!(fits(700 * mb, 16 * GB));
        assert!(!fits(5 * GB, 16 * GB), "more than a quarter");
        assert!(!fits(700 * mb, 4 * GB), "4 GB wouldn't be left");
        assert!(fits(GB, 8 * GB));
        assert_eq!(meminfo("MemTotal:  100 kB\nMemFree: 1 kB\nMemAvailable:  40 kB\n"), Some((102400, 40960)));
        assert_eq!(meminfo("nothing"), None);
    }

    #[test]
    fn low_memory_switches_once_and_back_later() {
        assert!(!to_drive(Some(5 * GB / 2), false));
        assert!(to_drive(Some(GB), false));
        assert!(to_drive(Some(5 * GB / 2), true), "stays on the drive until there's clearly room again");
        assert!(!to_drive(Some(4 * GB), true));
        assert!(!to_drive(None, false));
    }

    #[test]
    fn pieces_are_listed_written_and_dropped() {
        let d = dir("ring");
        open_with(&d, 3, lots).unwrap();
        for n in 1..=5u8 {
            send(&d, &piece(n, BLOCK + 1000 * n as usize));
            wait_for(|| list(&d).unwrap().len() == (n as usize).min(3) && {
                let b = of(&d).unwrap();
                let p = lock(&b.pieces).back().unwrap().clone();
                let done = matches!(&p.data, Kept::Memory(m) if lock(m).len == BLOCK + 1000 * n as usize);
                done
            });
        }
        // names start over after 3, as ffmpeg's do; nothing is on the drive
        let l = list(&d).unwrap();
        let names: Vec<_> = l.iter().map(|(_, p)| p.file_name().unwrap().to_str().unwrap().to_string()).collect();
        assert_eq!(names, ["seg_0002.ts", "seg_0000.ts", "seg_0001.ts"]);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        let (f, w) = files(&d, l).unwrap();
        assert_eq!(std::fs::read(&f[0].1).unwrap(), piece(3, BLOCK + 3000));
        assert_eq!(std::fs::read(&f[2].1).unwrap(), piece(5, BLOCK + 5000));
        drop(w);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0, "a save cleans up after itself");
        assert_eq!(wipe(&d), 3);
        assert!(list(&d).unwrap().is_empty());
        close(&d);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_restart_gives_the_old_buffer_s_memory_back() {
        let d = dir("restart");
        open_with(&d, 3, lots).unwrap();
        send(&d, &piece(1, 3 * BLOCK));
        let old = of(&d).unwrap();
        let full = |b: &Buf| lock(&b.pieces).front().is_some_and(|p| matches!(&p.data, Kept::Memory(m) if lock(m).len == 3 * BLOCK));
        wait_for(|| full(&old));
        stopped(&d);
        assert_eq!(list(&d).unwrap().len(), 1, "stopped: a clip can still be saved from it");
        let reading = lock(&old.pieces)[0].clone();
        open_with(&d, 3, lots).unwrap();
        assert!(lock(&old.pieces).is_empty() && list(&d).unwrap().is_empty());
        assert!(matches!(&reading.data, Kept::Memory(m) if lock(m).len == 3 * BLOCK), "a save that reads it keeps it");
        close(&d);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn pieces_keep_their_order_and_their_time() {
        let d = dir("order");
        open_with(&d, 9, lots).unwrap();
        for n in 1..=3u8 {
            send(&d, &piece(n, 4000));
            wait_for(|| list(&d).unwrap().len() == n as usize);
        }
        std::thread::sleep(Duration::from_millis(60));
        // the first one's last bytes were read after the second one's first ones
        let t = SystemTime::now() - Duration::from_secs(100);
        for (p, ago) in lock(&of(&d).unwrap().pieces).iter().zip([1u64, 2, 0]) {
            *lock(&p.wrote) = t - Duration::from_secs(ago);
        }
        let l = list(&d).unwrap();
        assert_eq!(l.iter().map(|(_, p)| p.to_string_lossy().ends_with("0.ts")).collect::<Vec<_>>(), [true, false, false]);
        let place = dir("order_place");
        let (f, w) = files_at(&d, l, &place).unwrap();
        assert!(f.iter().all(|(_, p)| p.starts_with(&place)));
        let when = std::fs::metadata(&f[2].1).unwrap().modified().unwrap();
        assert!(when.duration_since(t).unwrap_or_default() < Duration::from_secs(2), "when it was recorded, not now");
        drop(w);
        close(&d);
        let _ = (std::fs::remove_dir_all(&d), std::fs::remove_dir_all(&place));
    }

    #[test]
    fn an_interrupted_read_is_not_the_end_and_brings_nothing_twice() {
        struct Now(Vec<std::io::Result<&'static [u8]>>);
        impl Read for Now {
            fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
                let b = if self.0.is_empty() { &[][..] } else { self.0.remove(0)? };
                to[..b.len()].copy_from_slice(b);
                Ok(b.len())
            }
        }
        let stop = |k: std::io::ErrorKind| Err(std::io::Error::from(k));
        let mut c = Now(vec![Ok(b"one"), stop(std::io::ErrorKind::Interrupted), Ok(b"two"), stop(std::io::ErrorKind::ConnectionReset), Ok(b"no")]);
        let (mut all, mut b) = (vec![], [0u8; 8]);
        loop {
            match more(&mut c, &mut b) {
                0 => break,
                n => all.extend_from_slice(&b[..n]),
            }
        }
        assert_eq!(all, b"onetwo");
    }

    #[test]
    fn a_piece_that_is_read_late_keeps_its_place() {
        let d = dir("late");
        open_with(&d, 9, lots).unwrap();
        let port = of(&d).unwrap().port;
        let connect = || TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        // the first one's thread gets its bytes after the second one's
        let mut first = connect();
        send(&d, &piece(2, 700));
        std::thread::sleep(Duration::from_millis(100));
        first.write_all(&piece(1, 600)).unwrap();
        drop(first);
        wait_for(|| list(&d).unwrap().len() == 2);
        let sizes = |d: &Path| lock(&of(d).unwrap().pieces).iter().map(|p| match &p.data { Kept::Memory(b) => lock(b).len, Kept::File => 0 }).collect::<Vec<_>>();
        wait_for(|| sizes(&d).iter().sum::<usize>() == 1300);
        assert_eq!(sizes(&d), [600, 700]);
        assert!(list(&d).unwrap()[0].1.ends_with("seg_0000.ts"));
        // a program that connects and says nothing holds up the next piece for a moment, the ones after it not at all
        let silent = connect();
        send(&d, &piece(3, 800));
        wait_for(|| list(&d).unwrap().len() == 3);
        assert!(lock(&of(&d).unwrap().turns.0).is_empty(), "the silent one is still waited for");
        send(&d, &piece(4, 900));
        wait_for(|| list(&d).unwrap().len() == 4);
        drop(silent);
        close(&d);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_stranger_on_the_port_is_no_piece() {
        let d = dir("stranger");
        open_with(&d, 3, lots).unwrap();
        send(&d, b"GET / HTTP/1.1\r\n\r\n");
        let silent = TcpStream::connect(target(&d).trim_start_matches("tcp://").split('?').next().unwrap()).unwrap();
        send(&d, &piece(7, 500));
        wait_for(|| list(&d).unwrap().len() == 1);
        assert!(list(&d).unwrap()[0].1.ends_with("seg_0000.ts"));
        drop(silent);
        close(&d);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn low_memory_puts_new_pieces_on_the_drive_in_one_buffer() {
        static FREE: AtomicU64 = AtomicU64::new(16 * GB);
        let d = dir("low");
        open_in(&d, 4, || Some(FREE.load(Ordering::Relaxed)), |_| Some(100 * GB)).unwrap();
        let sent = |n: u8, count: usize| {
            send(&d, &piece(n, 4000));
            wait_for(|| list(&d).unwrap().len() == count);
            std::thread::sleep(Duration::from_millis(60));
        };
        sent(1, 1);
        FREE.store(GB, Ordering::Relaxed);
        sent(2, 2);
        sent(3, 3);
        assert!(!d.join("seg_0000.ts").exists() && d.join("seg_0001.ts").exists());
        let (f, w) = files(&d, list(&d).unwrap()).unwrap();
        let got: Vec<u8> = f.iter().map(|(_, p)| std::fs::read(p).unwrap()[1]).collect();
        assert_eq!(got, [1, 2, 3]);
        drop(w);
        assert!(d.join("seg_0001.ts").exists(), "a piece on the drive outlives the save");
        FREE.store(16 * GB, Ordering::Relaxed);
        for n in 4..=6 {
            sent(n, 4);
        }
        assert!(!d.join("seg_0001.ts").exists(), "an old piece on the drive goes when its turn is over");
        close(&d);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_full_drive_keeps_the_pieces_in_memory_while_there_is_some() {
        static FREE: AtomicU64 = AtomicU64::new(3 * GB / 2);
        static ROOM_LEFT: AtomicU64 = AtomicU64::new(1000);
        let d = dir("full");
        open_in(&d, 9, || Some(FREE.load(Ordering::Relaxed)), |_| Some(ROOM_LEFT.load(Ordering::Relaxed))).unwrap();
        let sent = |n: u8, count: usize| {
            send(&d, &piece(n, 4000));
            wait_for(|| of(&d).unwrap().n.load(Ordering::Relaxed) == n as usize);
            std::thread::sleep(Duration::from_millis(60));
            assert_eq!(list(&d).unwrap().len(), count);
        };
        let on_drive = || std::fs::read_dir(&d).unwrap().count();
        sent(1, 1);
        assert_eq!((on_drive(), wants_drive(&d)), (0, Some(true)), "in memory, and the warning about the drive comes");
        // there is room again: to the drive, as always when memory is low
        ROOM_LEFT.store(100 * GB, Ordering::Relaxed);
        *lock(&of(&d).unwrap().full) = None;
        sent(2, 2);
        assert_eq!(on_drive(), 1);
        // the drive says no all the same (a folder is in the piece's place): the piece is dropped, the ones after it stay here
        std::fs::create_dir(d.join("seg_0002.ts")).unwrap();
        sent(3, 2);
        sent(4, 3);
        assert_eq!(on_drive(), 2);
        // hardly any memory left: the drive, whatever it says
        FREE.store(GB / 2, Ordering::Relaxed);
        sent(5, 4);
        assert!(d.join("seg_0004.ts").exists());
        // a piece on the drive that went away costs 2 seconds, not the clip
        std::fs::remove_file(d.join("seg_0001.ts")).unwrap();
        let (f, _w) = files(&d, list(&d).unwrap()).unwrap();
        assert_eq!(f.iter().map(|(_, p)| std::fs::read(p).unwrap()[1]).collect::<Vec<_>>(), [1, 4, 5]);
        FREE.store(16 * GB, Ordering::Relaxed);
        sent(6, 5);
        assert_eq!(wants_drive(&d), Some(false));
        close(&d);
        assert_eq!(wants_drive(&d), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_piece_the_drive_refused_costs_no_other_one() {
        let d = dir("refused");
        open_in(&d, 4, || Some(GB / 2), |_| Some(100 * GB)).unwrap();
        let sent = |n: u8| {
            send(&d, &piece(n, 4000));
            wait_for(|| of(&d).unwrap().n.load(Ordering::Relaxed) == n as usize);
            std::thread::sleep(Duration::from_millis(60));
        };
        let kept = || list(&d).unwrap().iter().map(|(_, p)| std::fs::read(p).unwrap_or_default().get(1).copied().unwrap_or(0)).collect::<Vec<_>>();
        (1..=6).for_each(sent);
        assert_eq!(kept(), [3, 4, 5, 6]);
        // the name of the next one can't be written (a folder has it): that piece is missing, and none of the ones after it
        std::fs::remove_file(d.join("seg_0002.ts")).unwrap();
        std::fs::create_dir(d.join("seg_0002.ts")).unwrap();
        let before = newest(&d).unwrap();
        sent(7);
        assert!(newest(&d).unwrap() > before, "the recorder runs: no restart, the pieces before it stay");
        assert_eq!(kept(), [4, 5, 6]);
        std::fs::remove_dir(d.join("seg_0002.ts")).unwrap();
        for (n, want) in [(8, vec![5, 6, 8]), (9, vec![6, 8, 9]), (10, vec![8, 9, 10]), (11, vec![8, 9, 10, 11]), (12, vec![9, 10, 11, 12])] {
            sent(n);
            assert_eq!(kept(), want);
        }
        close(&d);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_a_refused_connection_blames_the_connection() {
        assert!(names_the_connection("[out#0/segment] Error opening output tcp://127.0.0.1:4711?n=0000: Permission denied"));
        assert!(!names_the_connection("Error while opening encoder - maybe incorrect parameters"));
        assert_eq!(listed_name("127.0.0.1:4711?n=0012"), "seg_0012.ts");
        assert_eq!(listed_name("seg_0012.ts"), "seg_0012.ts");
    }

    /// Real ffmpeg (skipped without one): the same recording into files and into memory gives the same pieces
    #[test]
    fn ffmpeg_writes_the_same_pieces_into_memory() {
        if !super::super::ffmpeg().arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()) {
            return;
        }
        for (acodec, container) in [("s302m", "mpegts"), ("pcm_s16le", "matroska")] {
            let (d, f) = (dir(container), dir(&format!("{container}_files")));
            open_with(&d, 9, lots).unwrap();
            for (to, at) in [(target(&d), &d), (target(&f), &f)] {
                let st = super::super::ffmpeg()
                    .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=7", "-f", "lavfi", "-i", "sine=r=48000:d=7", "-map", "0:v", "-map", "1:a",
                        "-c:v", "libx264", "-preset", "ultrafast", "-g", "60", "-c:a", acodec, "-strict", "-2", "-ac", "2", "-fflags", "+bitexact", "-flags", "+bitexact",
                        "-f", "segment", "-segment_time", "2", "-segment_wrap", "9", "-reset_timestamps", "1", "-segment_format", container,
                        "-segment_list_type", "csv", "-segment_list"])
                    .arg(at.join(super::super::save::PIECE_LIST)).arg(&to).stdin(Stdio::null()).output().unwrap();
                assert!(st.status.success(), "{container} {to}: {}", String::from_utf8_lossy(&st.stderr));
            }
            wait_for(|| list(&d).unwrap().len() == 4);
            std::thread::sleep(Duration::from_millis(200));
            let (got, _w) = files(&d, list(&d).unwrap()).unwrap();
            let want = list(&f).unwrap();
            assert_eq!(got.len(), want.len());
            let packets = |p: &Path| {
                let o = super::super::hidden("ffprobe").args(["-v", "error", "-show_entries", "packet=stream_index,pts,size,flags", "-of", "csv=p=0"]).arg(p).output().unwrap();
                String::from_utf8_lossy(&o.stdout).into_owned()
            };
            for ((_, a), (_, b)) in got.iter().zip(&want) {
                assert_eq!(a.file_name(), b.file_name());
                assert_eq!(packets(a), packets(b), "{container} {}", b.display());
            }
            // the lengths a save joins by are found for the pieces from memory too
            let len = |p: &Path| super::super::save::listed_lengths(p.parent().unwrap());
            assert_eq!(len(&got[0].1), len(&want[0].1));
            assert_eq!(len(&got[0].1).len(), 4);
            close(&d);
            let _ = std::fs::remove_dir_all(&d);
            let _ = std::fs::remove_dir_all(&f);
        }
    }

    /// A clip saved out of memory is the same clip a buffer on the drive gives: H.264 in MPEG-TS and AV1's Matroska. In a
    /// process of its own, with every folder a Recorder writes in a scratch folder.
    #[test]
    fn a_clip_out_of_memory_is_the_same_clip() {
        let root = dir("save");
        for d in ["home", "tmp"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--ignored", "--nocapture", "recorder::membuf::tests::save_inside_scratch"])
            .env("ECHO_MEMSAVE_ROOT", &root).env("HOME", root.join("home")).env("APPDATA", root.join("home"))
            .env("TMPDIR", root.join("tmp")).env("TEMP", root.join("tmp")).env("TMP", root.join("tmp"))
            .env("XDG_CONFIG_HOME", root.join("home/.config")).env("XDG_CACHE_HOME", root.join("home/.cache")).env("XDG_DATA_HOME", root.join("home/.local"))
            .env_remove("DBUS_SESSION_BUS_ADDRESS").env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY")
            .output().unwrap();
        let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success() && said.contains("1 passed"), "{said}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    #[ignore]
    fn save_inside_scratch() {
        let Ok(root) = std::env::var("ECHO_MEMSAVE_ROOT").map(PathBuf::from) else { return };
        for k in ["HOME", "APPDATA", "TMPDIR", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME"] {
            let v = std::env::var(k).unwrap_or_default();
            assert!(!root.as_os_str().is_empty() && Path::new(&v).starts_with(&root), "{k} is outside the scratch folder");
        }
        for (vcodec, acodec, container) in [("libx264", "s302m", "mpegts"), ("libsvtav1", "pcm_s16le", "matroska")] {
            // encoded once: two runs of SVT-AV1 differed by a byte on another PC
            let src = root.join(format!("{container}.mkv"));
            let made = std::process::Command::new("ffmpeg")
                .args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=14", "-c:v", vcodec, "-g", "60", "-pix_fmt", "yuv420p"])
                .args(if vcodec == "libx264" { ["-preset", "ultrafast"].as_slice() } else { &["-preset", "10", "-svtav1-params", "lp=2"] })
                .arg(&src).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
            let mut saved = Vec::new();
            for memory in [false, true] {
                let buf = root.join(format!("{container}_{memory}"));
                std::fs::create_dir_all(&buf).unwrap();
                if memory {
                    open_with(&buf, 30, lots).unwrap();
                }
                let made = made && std::process::Command::new("ffmpeg")
                    .args(["-nostdin", "-v", "error", "-y", "-i"]).arg(&src)
                    .args(["-f", "lavfi", "-i", "sine=f=440:r=48000:d=14", "-map", "0:v", "-map", "1:a", "-map", "1:a", "-map", "1:a", "-c:v", "copy"])
                    .args(["-c:a", acodec, "-strict", "-2", "-ac", "2", "-f", "segment", "-segment_time", "2", "-segment_wrap", "30", "-reset_timestamps", "1",
                        "-segment_format", container, "-segment_list_type", "csv", "-segment_list"])
                    .arg(buf.join(super::super::save::PIECE_LIST)).arg(target(&buf)).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
                if !made {
                    println!("no ffmpeg with {vcodec} here - skipped");
                    continue;
                }
                // a piece ends every 2 s, as in a real buffer
                let at = |i: usize| SystemTime::now() - Duration::from_secs(60) + Duration::from_secs(2 * i as u64);
                if memory {
                    wait_for(|| list(&buf).unwrap().len() == 7);
                    std::thread::sleep(Duration::from_millis(200));
                    for (i, p) in lock(&of(&buf).unwrap().pieces).iter().enumerate() {
                        *lock(&p.wrote) = at(i);
                    }
                } else {
                    let mut names: Vec<_> = list(&buf).unwrap().into_iter().map(|x| x.1).collect();
                    names.sort();
                    assert_eq!(names.len(), 7);
                    for (i, p) in names.iter().enumerate() {
                        std::fs::File::options().write(true).open(p).unwrap().set_modified(at(i)).unwrap();
                    }
                }
                let cfg = crate::settings::Settings {
                    clips_dir: root.join("clips").to_string_lossy().into(), app_tracks: false,
                    codec: if vcodec == "libx264" { "h264" } else { "av1" }.into(), ..Default::default()
                };
                let mut rec = super::super::Recorder::new(cfg);
                rec.buf = crate::bufplace::Place::new(buf.clone());
                let clip = root.join(format!("{container}_{memory}.mp4"));
                rec.save_to(Some(8), Some(clip.clone())).unwrap();
                let o = std::process::Command::new("ffprobe")
                    .args(["-v", "error", "-show_entries", "packet=stream_index,pts,dts,size", "-of", "csv=p=0"]).arg(&clip).output().unwrap();
                saved.push(String::from_utf8_lossy(&o.stdout).into_owned());
                if memory {
                    let left: Vec<_> = std::fs::read_dir(&buf).unwrap().flatten().map(|e| e.file_name()).collect();
                    assert_eq!(left, [super::super::save::PIECE_LIST], "files of the save are left");
                    close(&buf);
                }
            }
            if let [drive, memory] = &saved[..] {
                assert!(drive.lines().filter(|l| l.starts_with("0,")).count() >= 240, "{container}: too short");
                assert_eq!(drive, memory, "{container}");
            }
        }
        println!("1 passed");
    }
}
