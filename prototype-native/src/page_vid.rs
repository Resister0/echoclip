//! The one moving picture of a person's page: its background, or else the profile picture. The file (at most 8 MB, the
//! server's limit) is fetched into the pictures folder while the page is open and deleted when it closes or Echo quits; ffmpeg plays it in
//! a loop the way the hover preview does. Nothing runs while the window is behind another one.
use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

static GEN: AtomicU64 = AtomicU64::new(0);
/// counts the pages that closed: a file that comes in for a page that's still open is kept, even when nothing plays right then
static CLOSED: AtomicU64 = AtomicU64::new(0);
static CHILD: Mutex<Option<Child>> = Mutex::new(None);
const FPS: u32 = 24;

/// what moves: the file, its size on screen in real pixels, how blurred, and where its frames go
#[derive(Clone, Debug, PartialEq)]
pub struct Moving {
    pub url: String,
    pub size: (u32, u32),
    pub blur: f32,
    pub slot: i32,
}

/// The background plays when there is one and it's in sight, else the picture. Never both: each one is a decoder.
pub fn pick(back: Option<Moving>, back_seen: bool, face: Option<Moving>, face_seen: bool) -> Option<Moving> {
    back.filter(|_| back_seen).or(face.filter(|_| face_seen))
}

const NAME: &str = "page-moving-";
/// the files that are here and where they came from, the background and the picture: scrolling from one to the other, or a
/// window that comes back into sight, doesn't fetch them again
static HAVE: Mutex<Vec<(String, PathBuf)>> = Mutex::new(Vec::new());
/// one at a time: back in sight while the file is still coming in waits for it
static FETCHING: Mutex<()> = Mutex::new(());

fn have() -> std::sync::MutexGuard<'static, Vec<(String, PathBuf)>> {
    HAVE.lock().unwrap_or_else(|e| e.into_inner())
}

/// the file for `url`, fetched if it isn't here. None = not there, or the page closed meanwhile (then nothing is left behind)
fn fetch(url: &str, page: u64, dir: &std::path::Path, get: impl Fn(&str, &std::path::Path) -> bool) -> Option<PathBuf> {
    static N: AtomicU64 = AtomicU64::new(0);
    let _one = FETCHING.lock().unwrap_or_else(|e| e.into_inner());
    if CLOSED.load(Ordering::SeqCst) != page {
        return None;
    }
    if let Some((_, f)) = have().iter().find(|(u, f)| u == url && f.is_file()) {
        return Some(f.clone());
    }
    std::fs::create_dir_all(dir).ok()?;
    let f = dir.join(format!("{NAME}{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let here = get(url, &f);
    let mut h = have();
    // end() counts CLOSED up before it takes HAVE: either it's seen here, or end() finds the file and deletes it
    if !here || CLOSED.load(Ordering::SeqCst) != page {
        let _ = std::fs::remove_file(&f);
        return None;
    }
    h.push((url.into(), f.clone()));
    Some(f)
}

/// files a crash left behind, a day old or more (a second Echo may be playing a newer one)
fn sweep(dir: &std::path::Path) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let old = || e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 86_400);
        if e.file_name().to_string_lossy().starts_with(NAME) && old() {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// a frame on its way to the window's thread; taken there, so the next one is only sent once this one was used
pub struct Frame(u64, Arc<AtomicBool>, slint::SharedPixelBuffer<slint::Rgb8Pixel>);
impl Frame {
    /// None = it stopped meanwhile
    pub fn take(self) -> Option<slint::Image> {
        self.1.store(false, Ordering::SeqCst);
        (GEN.load(Ordering::SeqCst) == self.0).then(|| slint::Image::from_rgb8(self.2))
    }
}

/// Play it; `send` gets every frame, on this module's thread. Not there, broken or no ffmpeg: the still picture stays.
pub fn start(m: Moving, send: impl Fn(Frame) + Send + 'static) {
    stop();
    let gen = GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let page = CLOSED.load(Ordering::SeqCst);
    let Some(ff) = crate::sheets::ffmpeg() else { return };
    let work = move || {
        let dir = crate::library::find_clips_dir().join(".thumbs");
        sweep(&dir);
        let f = fetch(&m.url, page, &dir, |u, f| crate::lib_net::download(u, f).is_ok())?;
        let mut c = crate::hover_vid::decoder(&ff, &f, m.size, FPS, m.blur);
        let mut child = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let mut out = child.stdout.take()?;
        let _job = echo_core::recorder::jobname::plays(child.id(), "a page's moving picture");
        {
            // closed while the file came in: this one never starts
            let mut slot = CHILD.lock().unwrap_or_else(|e| e.into_inner());
            if GEN.load(Ordering::SeqCst) != gen {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            *slot = Some(child);
        }
        let mut buf = vec![0u8; (m.size.0 * m.size.1 * 3) as usize];
        let busy = Arc::new(AtomicBool::new(false));
        let (t0, mut n) = (std::time::Instant::now(), 0u32);
        while GEN.load(Ordering::SeqCst) == gen && out.read_exact(&mut buf).is_ok() {
            let due = t0 + std::time::Duration::from_secs_f64(n as f64 / FPS as f64);
            n += 1;
            if let Some(wait) = due.checked_duration_since(std::time::Instant::now()) {
                std::thread::sleep(wait);
            }
            // the window hasn't drawn the last one yet: skip this one
            if busy.swap(true, Ordering::SeqCst) {
                continue;
            }
            let px = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::clone_from_slice(&buf, m.size.0, m.size.1);
            send(Frame(gen, busy.clone(), px));
        }
        Some(())
    };
    std::thread::Builder::new().name("page-video".into()).spawn(work).ok();
}

/// stop playing; the last picture stays on the page
pub fn stop() {
    over(vec![]);
}

/// the page closed: its files go too
pub fn end() {
    let _ = ended();
}

/// the same, and waits until they're gone (Echo quits)
pub fn end_now() {
    if let Some(t) = ended() {
        let _ = t.join();
    }
    // a crash of this Echo can't be behind them: whatever this one made and lost sight of
    let mine = format!("{NAME}{}-", std::process::id());
    for e in std::fs::read_dir(crate::library::find_clips_dir().join(".thumbs")).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with(&mine) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn ended() -> Option<std::thread::JoinHandle<()>> {
    GEN.fetch_add(1, Ordering::SeqCst);
    CLOSED.fetch_add(1, Ordering::SeqCst);
    let f = std::mem::take(&mut *have()).into_iter().map(|(_, f)| f).collect();
    over(f)
}

/// ends ffmpeg, then deletes the files: Windows doesn't delete one that's still being read
fn over(files: Vec<PathBuf>) -> Option<std::thread::JoinHandle<()>> {
    GEN.fetch_add(1, Ordering::SeqCst);
    let c = CHILD.lock().unwrap_or_else(|e| e.into_inner()).take();
    if c.is_none() && files.is_empty() {
        return None;
    }
    std::thread::Builder::new().name("page-over".into()).spawn(move || {
        if let Some(mut c) = c {
            let _ = c.kill();
            let _ = c.wait();
        }
        for f in files {
            let _ = std::fs::remove_file(f);
        }
    }).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_file_is_fetched_once_and_never_left_behind() {
        let dir = std::env::temp_dir().join(format!("echo-page-vid-{}", std::process::id()));
        let n = std::cell::Cell::new(0);
        let get = |_: &str, f: &std::path::Path| { n.set(n.get() + 1); std::fs::write(f, [1u8]).is_ok() };
        let page = CLOSED.load(Ordering::SeqCst);
        let f = fetch("a", page, &dir, get).unwrap();
        // the window went behind another one and came back, and the page's other picture was here in between
        stop();
        let g = fetch("b", page, &dir, get).unwrap();
        assert_eq!((fetch("a", page, &dir, get), fetch("b", page, &dir, get)), (Some(f.clone()), Some(g.clone())));
        assert_eq!(n.get(), 2);
        // it broke off half way: nothing stays
        assert_eq!(fetch("c", page, &dir, |_, f| { let _ = std::fs::write(f, [1u8]); false }), None);
        if let Some(t) = ended() { t.join().unwrap(); }
        assert!(!f.exists() && !g.exists());
        // the page closed before, and while, the file came in
        assert_eq!(fetch("d", page, &dir, get), None);
        let page = CLOSED.load(Ordering::SeqCst);
        assert_eq!(fetch("d", page, &dir, |_, f| { let _ = std::fs::write(f, [1u8]); end(); true }), None);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let _ = std::fs::remove_dir(&dir);
    }
    #[test]
    fn only_one_thing_moves() {
        let m = |slot| Some(Moving { url: "x".into(), size: (64, 64), blur: 0.0, slot });
        let which = |a, b, c, d| pick(a, b, c, d).map(|x| x.slot);
        assert_eq!(which(m(1), true, m(2), true), Some(1));
        assert_eq!(which(m(1), false, m(2), true), Some(2));
        assert_eq!(which(None, true, m(2), true), Some(2));
        assert_eq!(which(m(1), false, m(2), false), None);
    }
}
