//! Echo Cloud uploads in parts: the smaller copy goes up while ffmpeg is still making it, so a link takes about as
//! long as the slower of the two instead of both together. A child module of recorder.rs.
//!
//! How it can work: ffmpeg gets `-moov_size` (room for the MP4's index at the front) instead of `+faststart`. The file
//! then only grows; just the first part changes at the end, when the index is written into that room. So parts
//! 2, 3, ... go up as soon as they are complete, and the first one last. Until the server puts them together
//! (/upload/done) there is nothing at the clip's place, and if anything fails the finished copy goes up the old way.

use super::*;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, AtomicU64};

const MIB: u64 = 1024 * 1024;
pub(super) const PART: u64 = 8 * MIB;
/// the server takes parts up to 64 MiB
const PART_MAX: u64 = 64 * MIB;
/// parts sent at the same time - 3 Dec 2026: 3 lanes of 8 MB moved about 140 Mbit/s on a 1 Gbit/s line (each part
/// pays its own start-up time); 6 lanes keep the line full
const LANES: usize = 6;
/// a complete file goes in bigger parts (fewer start-ups); the copy that is still being made keeps PART
pub(super) const FILE_PART: u64 = 16 * MIB;
/// how often one part is tried (2, 4, 6, 8 s apart: a dropped Wi-Fi or a router restart is over by then)
const TRIES: u32 = 5;

/// the server's last /upload/check said it takes uploads in parts
pub(super) static PARTS_OK: AtomicBool = AtomicBool::new(false);

/// Room for the index at the front: what it needs per video frame (40 B at most: uneven times, B-frames) and per
/// sound packet, read from the clip's own index. 0 = unknown.
pub(super) fn index_room(src: &Path) -> u64 {
    let o = hidden("ffprobe").args(["-v", "error", "-show_entries", "stream=codec_type,nb_frames", "-of", "csv=p=0"]).arg(src)
        .output().ok().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    let (mut video, mut audio) = (0u64, 0u64);
    for l in o.lines() {
        let mut it = l.trim().split(',');
        let (kind, n) = (it.next().unwrap_or(""), it.next().and_then(|n| n.parse().ok()).unwrap_or(0u64));
        match kind {
            "video" if video == 0 => video = n,
            "audio" if audio == 0 => audio = n,
            _ => {}
        }
    }
    if video == 0 { 0 } else { 65_536 + video * 40 + audio * 28 }
}

/// Everything an upload in parts needs to start; None where it can't be used.
pub(super) struct PartPlan {
    api: String,
    token: String,
    /// the body of POST /upload (path, hash, share_only, fmt)
    req: serde_json::Value,
    pub room: u64,
    part: u64,
    /// the copy must stay under this, else it saves too little and the clip itself goes up
    limit: u64,
    /// the server's id when the upload was asked for already (share first, the Discord copy)
    id: String,
}

impl PartPlan {
    pub fn new(api: String, token: String, req: serde_json::Value, src: &Path, limit: u64) -> Option<PartPlan> {
        if !PARTS_OK.load(Ordering::Relaxed) { return None; }
        let room = index_room(src);
        let part = PART.max((room + MIB).div_ceil(MIB) * MIB);
        if room == 0 || part > PART_MAX { return None; }
        Some(PartPlan { api, token, req, room, part, limit, id: String::new() })
    }

    /// A file that is already complete (the clip itself, when its smaller copy saved too little): plain 8 MB parts.
    pub fn for_file(api: String, token: String, req: serde_json::Value) -> Option<PartPlan> {
        if !PARTS_OK.load(Ordering::Relaxed) { return None; }
        Some(PartPlan { api, token, req, room: 0, part: FILE_PART, limit: u64::MAX, id: String::new() })
    }

    /// An upload in parts the server already gave out (its answer had an "id" instead of a link).
    pub fn started(api: String, token: String, id: String, part: u64) -> PartPlan {
        PartPlan { api, token, req: serde_json::Value::Null, room: 0, part, limit: u64::MAX, id }
    }
}

/// Sends a complete file in parts, three at a time, each part tried again on its own. 3 Dec 2026: a 465 MB clip went up
/// as one request and a dropped connection at 66 % lost all of it. Ok(None) = too small for parts (send it as one file).
/// "Cancel" for one upload (it knows its own clip: recorder::up_cancelled)
pub type Cancel = Arc<dyn Fn() -> bool + Send + Sync>;

pub(super) fn send_file(plan: PartPlan, path: &Path, cancel: Cancel, progress: &dyn Fn(u64, u64)) -> Result<Option<(u64, f64)>, String> {
    let size = fs::metadata(path).map_err(err)?.len();
    if size < 2 * plan.part && plan.id.is_empty() { return Ok(None); }
    let t0 = Instant::now();
    let up = PartUp::start(Arc::new(plan), path, cancel).ok_or("couldn't open the clip")?;
    up.made(1.0);
    up.complete(size);
    let r = up.finish(progress);
    // the line's real speed, so a slow upload can be told from a slow conversion in a sent log
    if let Ok(Some((bytes, _))) = &r {
        let s = t0.elapsed().as_secs_f64().max(0.001);
        log_line(&format!("echo cloud: {:.0} MB sent in parts in {s:.1}s ({:.0} Mbit/s, {LANES} at a time)", *bytes as f64 / 1e6, *bytes as f64 * 8.0 / s / 1e6));
    }
    r
}

#[derive(Default)]
struct St {
    /// the server's id of this upload ("" = not asked for yet)
    id: String,
    /// asking the server for the id right now
    starting: bool,
    /// the next part to send, from 2; part 1 is last
    next: u64,
    first_taken: bool,
    etags: BTreeMap<u64, String>,
    err: String,
}

struct Shared {
    plan: Arc<PartPlan>,
    file: fs::File,
    st: Mutex<St>,
    /// bytes of the copy that are up or on their way
    sent: Arc<AtomicU64>,
    /// how far ffmpeg is (0..1, f32 bits)
    made: AtomicU32,
    /// the copy's size once ffmpeg is done (0 = not yet)
    size: AtomicU64,
    stop: AtomicBool,
    cancel: Cancel,
    /// lanes busy now, since when, and how long at least one was busy: the line's speed
    busy: Mutex<(u32, Instant, f64)>,
}

/// One upload in parts, running next to one ffmpeg.
pub(super) struct PartUp {
    sh: Arc<Shared>,
    lanes: Vec<std::thread::JoinHandle<()>>,
}

impl PartUp {
    /// Starts sending `tmp` (which ffmpeg just began to write).
    pub fn start(plan: Arc<PartPlan>, tmp: &Path, cancel: Cancel) -> Option<PartUp> {
        let file = fs::File::open(tmp).ok()?;
        let sh = Arc::new(Shared {
            st: Mutex::new(St { next: 2, id: plan.id.clone(), ..Default::default() }), plan, file, sent: Default::default(), made: AtomicU32::new(0),
            size: AtomicU64::new(0), stop: AtomicBool::new(false), cancel, busy: Mutex::new((0, Instant::now(), 0.0)),
        });
        let lanes = (0..LANES).map(|_| { let sh = sh.clone(); std::thread::spawn(move || lane(&sh)) }).collect();
        Some(PartUp { sh, lanes })
    }

    /// ffmpeg's progress (0..1): nothing is sent while the copy looks like saving too little.
    pub fn made(&self, f: f64) { self.sh.made.store((f as f32).to_bits(), Ordering::Relaxed); }

    /// The copy is complete (`size` bytes): the rest may go.
    pub fn complete(&self, size: u64) { self.sh.size.store(size, Ordering::Relaxed); }

    /// Bytes on the way or up.
    pub fn sent(&self) -> u64 { self.sh.sent.load(Ordering::Relaxed) }

    /// Waits for the last part and has the server put the file together. Ok(None) = it was small enough that nothing
    /// was sent in parts; Ok(Some((bytes, secs))) = it's up, and how fast the line was.
    pub fn finish(mut self, progress: &dyn Fn(u64, u64)) -> Result<Option<(u64, f64)>, String> {
        let size = self.sh.size.load(Ordering::Relaxed);
        while self.lanes.iter().any(|l| !l.is_finished()) {
            progress(self.sent().min(size), size);
            std::thread::sleep(Duration::from_millis(100));
        }
        for l in self.lanes.drain(..) { let _ = l.join(); }
        let (id, parts, e) = {
            let st = self.sh.st.lock().unwrap();
            (st.id.clone(), st.etags.iter().map(|(n, e)| serde_json::json!({ "n": n, "etag": e })).collect::<Vec<_>>(), st.err.clone())
        };
        if id.is_empty() && e.is_empty() && !(self.sh.cancel)() { return Ok(None); }
        let p = &self.sh.plan;
        let r = if !e.is_empty() { Err(e) } else if (self.sh.cancel)() { Err("Upload cancelled".to_string()) } else {
            let req = serde_json::json!({ "id": id, "parts": parts });
            ask_again(&|| ec_call(&p.api, "POST", "/upload/done", &p.token, Some(req.clone())), &|d| nap(d, &*self.sh.cancel)).and_then(|j| {
                if j["size"].as_u64() == Some(size) { Ok(()) } else { Err(format!("{size} bytes sent, Echo Cloud has {}", j["size"])) }
            })
        };
        match r {
            Ok(()) => Ok(Some((size, self.sh.busy.lock().unwrap().2))),
            Err(e) => { abort(p, &id); Err(e) }
        }
    }
}

/// Everything is up and only the last answer is missing: asks again when it got lost (no connection, the server stumbled). The
/// whole clip was sent a second time for it, though it was already there (23 Dec 2026). An answer that says no is the answer.
fn ask_again(ask: &dyn Fn() -> Result<serde_json::Value, String>, wait: &dyn Fn(Duration) -> bool) -> Result<serde_json::Value, String> {
    // the last one is the server's own sentence for an error of its own (cloud/src/trouble.js)
    let lost = |e: &String| [r"Couldn't reach Echo Cloud", r"Echo Cloud answered 5", r"Echo Cloud had a problem"].iter().any(|w| e.starts_with(w));
    let mut r = ask();
    for t in 1..TRIES {
        if !r.as_ref().is_err_and(lost) || !wait(Duration::from_secs(2 * t as u64)) { break; }
        r = ask();
    }
    r
}
/// false = the upload was cancelled meanwhile
fn nap(d: Duration, cancel: &dyn Fn() -> bool) -> bool {
    let t = std::time::Instant::now();
    while t.elapsed() < d {
        if cancel() { return false; }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

/// Not finished = not wanted after all (cancelled, the encoder failed, the copy saves too little).
impl Drop for PartUp {
    fn drop(&mut self) {
        if self.lanes.is_empty() { return; }
        self.sh.stop.store(true, Ordering::Relaxed);
        for l in self.lanes.drain(..) { let _ = l.join(); }
        let id = self.sh.st.lock().unwrap().id.clone();
        abort(&self.sh.plan, &id);
    }
}

fn abort(p: &PartPlan, id: &str) {
    if !id.is_empty() { let _ = ec_call(&p.api, "POST", "/upload/abort", &p.token, Some(serde_json::json!({ "id": id }))); }
}

/// What to do next.
enum Job { Send(u64, u64), Wait, Done }

/// `len` = the file's size now, `size` = the finished copy's size (0 = ffmpeg is still at it).
fn pick(st: &mut St, part: u64, limit: u64, len: u64, size: u64, made: f32) -> Job {
    if size == 0 {
        // a part is only sure to be whole when ffmpeg is past it; and nothing goes before the copy's size is roughly
        // known, or a copy that saves too little would have been sent for nothing
        let fits = made > 0.04 && len as f64 / made as f64 <= limit as f64;
        if fits && len >= st.next * part + MIB {
            st.next += 1;
            return Job::Send(st.next - 1, part);
        }
        return Job::Wait;
    }
    // a small one goes up as one file, the old way
    if st.id.is_empty() && !st.starting && size < 2 * part { return Job::Done; }
    if (st.next - 1) * part < size {
        st.next += 1;
        let n = st.next - 1;
        return Job::Send(n, part.min(size - (n - 1) * part));
    }
    if !st.first_taken {
        st.first_taken = true;
        return Job::Send(1, part.min(size));
    }
    Job::Done
}

fn lane(sh: &Shared) {
    let p = &sh.plan;
    let gone = || sh.stop.load(Ordering::Relaxed) || (sh.cancel)();
    // one connection for all parts of this lane
    let Ok(client) = crate::net::part_client() else { return };
    loop {
        if gone() { return; }
        // the handle's own size: Windows updates the folder's only now and then while a file is being written
        let len = sh.file.metadata().map(|m| m.len()).unwrap_or(0);
        let size = sh.size.load(Ordering::Relaxed);
        let made = f32::from_bits(sh.made.load(Ordering::Relaxed));
        let job = {
            let mut st = sh.st.lock().unwrap();
            if !st.err.is_empty() { return; }
            if st.starting { Job::Wait } else {
                let j = pick(&mut st, p.part, p.limit, len, size, made);
                if matches!(j, Job::Send(..)) && st.id.is_empty() { st.starting = true; }
                j
            }
        };
        let (n, bytes) = match job {
            Job::Done => return,
            Job::Wait => { std::thread::sleep(Duration::from_millis(150)); continue; }
            Job::Send(n, b) => (n, b),
        };
        // the first part that is ready asks for the upload
        let id = { let st = sh.st.lock().unwrap(); st.id.clone() };
        let id = if id.is_empty() {
            let mut req = p.req.clone();
            req["parts"] = serde_json::json!(true);
            req["part"] = serde_json::json!(p.part);
            req["size"] = serde_json::json!(if size > 0 { size } else { p.limit });
            let r = ec_call(&p.api, "POST", "/upload", &p.token, Some(req));
            let mut st = sh.st.lock().unwrap();
            st.starting = false;
            match r.map(|j| j["id"].as_str().unwrap_or("").to_string()) {
                Ok(id) if !id.is_empty() => { st.id = id.clone(); id }
                Ok(_) => { st.err = "no upload id".into(); return; }
                Err(e) => { st.err = e; return; }
            }
        } else { id };
        { let mut b = sh.busy.lock().unwrap(); if b.0 == 0 { b.1 = Instant::now(); } b.0 += 1; }
        let url = format!("{}/upload/part?id={id}&n={n}", p.api);
        let mut r = Err(String::new());
        for t in 0..TRIES {
            if t > 0 { std::thread::sleep(Duration::from_secs(2 * t as u64)); }
            if gone() { break; }
            let counted = Arc::new(AtomicU64::new(0));
            r = send_part(sh, &client, &url, n, bytes, &counted);
            if r.is_ok() { break; }
            sh.sent.fetch_sub(counted.load(Ordering::Relaxed), Ordering::Relaxed);
        }
        { let mut b = sh.busy.lock().unwrap(); b.0 -= 1; if b.0 == 0 { b.2 += b.1.elapsed().as_secs_f64(); } }
        let mut st = sh.st.lock().unwrap();
        match r {
            Ok(etag) => { st.etags.insert(n, etag); }
            Err(e) => { if st.err.is_empty() { st.err = if e.is_empty() { "Upload cancelled".into() } else { e }; } return; }
        }
    }
}

fn send_part(sh: &Shared, client: &crate::net::PartClient, url: &str, n: u64, bytes: u64, counted: &Arc<AtomicU64>) -> Result<String, String> {
    // read whole first (8 MB): a retry sends the same bytes, and the file can be renamed meanwhile
    let mut buf = vec![0u8; bytes as usize];
    read_at(&sh.file, &mut buf, (n - 1) * sh.plan.part)?;
    let stop = || sh.stop.load(Ordering::Relaxed) || (sh.cancel)();
    let r = client.put(url, &sh.plan.token, buf, [sh.sent.clone(), counted.clone()], stop);
    let j: serde_json::Value = serde_json::from_str(&r?).unwrap_or(serde_json::Value::Null);
    j["etag"].as_str().map(String::from).ok_or_else(|| j["error"].as_str().unwrap_or("no answer for a part").to_string())
}

fn read_at(f: &fs::File, buf: &mut [u8], at: u64) -> Result<(), String> {
    let mut got = 0;
    while got < buf.len() {
        #[cfg(unix)]
        let n = std::os::unix::fs::FileExt::read_at(f, &mut buf[got..], at + got as u64).map_err(err)?;
        #[cfg(windows)]
        let n = std::os::windows::fs::FileExt::seek_read(f, &mut buf[got..], at + got as u64).map_err(err)?;
        if n == 0 { return Err("the copy is shorter than expected".into()); }
        got += n;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lost_answer_is_asked_for_again_and_a_no_isnt() {
        let ask = |answers: &[&str]| {
            let (n, waited) = (std::cell::Cell::new(0usize), std::cell::Cell::new(0u64));
            let r = ask_again(&|| {
                n.set(n.get() + 1);
                match answers[(n.get() - 1).min(answers.len() - 1)] { "" => Ok(serde_json::json!({ "size": 5 })), e => Err(e.to_string()) }
            }, &|d| { waited.set(waited.get() + d.as_secs()); waited.get() < 100 });
            (r.is_ok(), n.get(), waited.get())
        };
        assert_eq!(ask(&["Couldn't reach Echo Cloud. Check your internet.", "Echo Cloud answered 502", ""]), (true, 3, 6));
        assert_eq!(ask(&["Echo Cloud had a problem - try again", ""]), (true, 2, 2), "the server's own error");
        assert!(!nap(Duration::from_secs(9), &|| true), "cancelled");
        assert_eq!(ask(&["That upload is gone"]), (false, 1, 0), "a no stays a no");
        assert_eq!(ask(&["Couldn't reach Echo Cloud. Check your internet."]), (false, TRIES as usize, 20));
    }

    fn run(part: u64, limit: u64, steps: &[(u64, u64, f32)]) -> Vec<(u64, u64)> {
        let mut st = St { next: 2, ..Default::default() };
        let mut out = Vec::new();
        for &(len, size, made) in steps {
            loop {
                match pick(&mut st, part, limit, len, size, made) {
                    Job::Send(n, b) => { st.id = "x".into(); out.push((n, b)); }
                    _ => break,
                }
            }
        }
        out
    }

    #[test]
    fn parts_go_up_while_the_copy_grows_and_the_first_is_last() {
        // 30 MiB copy, parts of 8: nothing at 10 MiB, part 2 past 16 + 1, part 3 past 24 + 1, then 4 (the rest) and 1
        let steps = [(10 * MIB, 0, 0.3f32), (17 * MIB, 0, 0.5), (26 * MIB, 0, 0.8), (30 * MIB, 30 * MIB, 1.0)];
        assert_eq!(run(PART, 100 * MIB, &steps[..1]), vec![]);
        assert_eq!(run(PART, 100 * MIB, &steps[..2]), vec![(2, PART)]);
        assert_eq!(run(PART, 100 * MIB, &steps), vec![(2, PART), (3, PART), (4, 6 * MIB), (1, PART)]);
        // exactly three parts
        assert_eq!(run(PART, 100 * MIB, &[(24 * MIB, 24 * MIB, 1.0)]), vec![(2, PART), (3, PART), (1, PART)]);
        // a copy that looks like saving too little isn't sent; a small one goes the old way
        assert_eq!(run(PART, 30 * MIB, &[(26 * MIB, 0, 0.5)]), vec![]);
        assert_eq!(run(PART, 100 * MIB, &[(15 * MIB, 15 * MIB, 1.0)]), vec![]);
        // 7 % smaller than its clip (100 MiB): halfway through, four of its parts are on their way
        assert_eq!(run(PART, 98 * MIB, &[(93 * MIB / 2, 0, 0.5)]).len(), 4);
    }
}
