//! The 60-picture "scrub sheet" of a clip (10 x 6 frames, Echo's <stem>.scrub.jpg): the seek-bar
//! preview in the player. The sheet in the clip's .thumbs is used when it's there and newer than the
//! clip; otherwise one is made with ffmpeg (same command as recorder.rs scrub_sheet) and kept THERE, Windows and Linux
//! alike (10 Nov 2026: it went to the temp folder before = /tmp on Linux, RAM, made again after every reboot).
//! An edited clip is newer than its sheet = made again; delete / rename take it along (lib_thumbs.rs). Cloud-only
//! clips (a stream) and folders Echo can't write to use a cache folder of their own. Sheets are decoded on a worker
//! thread and scaled to 320x180 per picture (3200x1080 = ~10 MB as pixels instead of ~41 MB at full size).
use slint::{Rgb8Pixel, SharedPixelBuffer};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender};
use std::time::SystemTime;

pub const TILE_W: u32 = 320;

pub struct Job {
    pub key: usize, // clip index
    pub clip: PathBuf,
    pub echo_sheet: PathBuf,
    pub dur: f64,
}

pub struct Done {
    pub key: usize,
    pub px: Option<SharedPixelBuffer<Rgb8Pixel>>,
    /// Linux: the same pictures as RGBA, made here on the worker. Slint's OpenGL renderer uploads RGB with 1-byte
    /// row alignment = Mesa converts all ~10 MB on the CPU, on the UI thread: a visible hitch every time the
    /// seek-bar pictures appeared (9 Nov 2026, Nobara RX 9070 XT). RGBA takes the driver's fast path.
    pub rgba: Option<SharedPixelBuffer<slint::Rgba8Pixel>>,
    pub tw: u32,
    pub th: u32,
    pub note: String,
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

fn fresh(sheet: &Path, clip: &Path) -> bool {
    match (mtime(sheet), mtime(clip)) {
        (Some(a), Some(b)) => a >= b,
        _ => false,
    }
}

/// ffmpeg: ECHO_FFMPEG, then the copy Echo downloaded (%APPDATA%\EchoClip\ffmpeg, was Clipper), then PATH
pub fn ffmpeg() -> Option<PathBuf> {
    // looked up ONCE: the PATH check runs 'ffmpeg -version' (~50 ms on Linux) and callers sit on the UI thread -
    // every clip open stuttered on Linux (9 Nov 2026, after the Windows-exe fix made Linux reach the PATH check)
    static FF: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    // only a FOUND ffmpeg is kept: on a first Windows run Echo may still be downloading it
    if let Some(f) = FF.get() {
        return f.clone();
    }
    // "not found" is kept for 30 s too - every caller (hover video, player, editor) ran the
    // search + 'ffmpeg -version' again
    static MISS: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    if MISS.lock().map_or(false, |m| m.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(30))) {
        return None;
    }
    let f = find_ffmpeg();
    if f.is_some() {
        let _ = FF.set(f.clone());
    } else if let Ok(mut m) = MISS.lock() {
        *m = Some(std::time::Instant::now());
    }
    f
}

fn find_ffmpeg() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("ECHO_FFMPEG") {
        return Some(PathBuf::from(p));
    }
    // Windows only: Echo's downloaded ffmpeg.exe. On Linux APPDATA = ~/.config, and a synced Clipper folder can hold
    // the Windows ffmpeg.exe -> 'Permission denied' on spawn = no seek pictures / editor renders (9 Nov 2026, Nobara)
    #[cfg(windows)]
    {
        fn find(d: &Path) -> Option<PathBuf> {
            for e in std::fs::read_dir(d).ok()?.flatten() {
                let p = e.path();
                if p.is_dir() {
                    if let Some(f) = find(&p) {
                        return Some(f);
                    }
                } else if p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("ffmpeg.exe")) {
                    return Some(p);
                }
            }
            None
        }
        if let Some(f) = find(&echo_core::settings::data_dir().join("ffmpeg")) {
            return Some(f);
        }
        // the copy the recorder picked, by its full path: Windows looks for a bare name in its own folders first
        if let Some(f) = echo_core::recorder::ffstart::own("ffmpeg").or_else(echo_core::recorder::ffstart::shipped) {
            return Some(f);
        }
    }
    // Linux: next to Echo, PATH, then the usual folders a menu start leaves out of PATH
    #[cfg(target_os = "linux")]
    let found = crate::linux::find_ffmpeg();
    #[cfg(not(target_os = "linux"))]
    let found = {
        let mut c = Command::new("ffmpeg");
        hide(&mut c);
        c.arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().ok().filter(|s| s.success()).map(|_| PathBuf::from("ffmpeg"))
    };
    found
}

thread_local!(static ASKED: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) });
/// Is this the first time these pictures are asked for? A second ask while they're being made read the finished file once more.
pub fn first_ask(clip: usize) -> bool {
    ASKED.replace(Some(clip)) != Some(clip)
}
/// an answer came, good or bad
pub fn answered() {
    ASKED.set(None);
}
/// they're on the disk already
pub fn ready(sheet: &Path, clip: &Path) -> bool {
    fresh(sheet, clip)
}

/// behind a game and behind the window: nobody waits for these pictures
fn quiet(c: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000 | 0x0000_4000); // CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS
    }
    #[cfg(target_os = "linux")]
    echo_core::linuxutil::background(c);
}

/// ffmpeg for something nobody waits for
pub fn quiet_cmd(ff: &Path) -> Command {
    let mut c = Command::new(ff);
    quiet(&mut c);
    c
}

/// A folder for big files that live as long as an edit does: on the drive on Linux, where the temp folder is often memory. What a crash left
/// in it goes the first time it's asked for.
pub fn big_temp(name: &'static str) -> PathBuf {
    static CLEARED: std::sync::Mutex<Vec<&str>> = std::sync::Mutex::new(Vec::new());
    let own = own_dir();
    let d = if own.ends_with("echo/sheets") { own.with_file_name(name) } else { std::env::temp_dir().join(format!("echo-proto-{name}")) };
    let mut c = CLEARED.lock().unwrap_or_else(|e| e.into_inner());
    if !c.contains(&name) {
        c.push(name);
        let _ = std::fs::remove_dir_all(&d);
    }
    d
}

fn hide(_c: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        _c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
}

/// a cloud-only clip comes in as its streaming address (cloud::play_path)
fn remote(clip: &Path) -> bool {
    clip.to_string_lossy().starts_with("http")
}

/// a stream's length from ffmpeg's "Duration: 00:00:31.53" line (cloud clips whose length isn't known yet)
pub(crate) fn probe_dur(clip: &Path) -> f64 {
    let Some(ff) = ffmpeg() else { return 0.0 };
    let mut c = Command::new(ff);
    hide(&mut c);
    let Ok(o) = c.args(["-hide_banner", "-i"]).arg(clip).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).output() else { return 0.0 };
    let err = String::from_utf8_lossy(&o.stderr);
    let Some(t) = err.split("Duration: ").nth(1).and_then(|s| s.split(',').next()) else { return 0.0 };
    t.trim().split(':').filter_map(|x| x.parse::<f64>().ok()).fold(0.0, |acc, x| acc * 60.0 + x)
}

/// the cache folder for sheets that can't go into .thumbs: Windows %TEMP% (kept), Linux ~/.cache (not /tmp = RAM)
fn own_dir() -> PathBuf {
    #[cfg(not(windows))]
    {
        let base = std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")));
        if let Some(b) = base {
            return b.join("echo").join("sheets");
        }
    }
    std::env::temp_dir().join("echo-proto-sheets")
}

fn own_cache(clip: &Path) -> PathBuf {
    own_cache_in(&own_dir(), clip)
}

fn own_cache_in(dir: &Path, clip: &Path) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    // a stream: the clip's part of the address only (the streaming server's port changes between runs)
    let s = clip.to_string_lossy();
    if remote(clip) {
        s.splitn(4, '/').nth(3).unwrap_or(&s).hash(&mut h);
    } else {
        clip.hash(&mut h);
    }
    let _ = std::fs::create_dir_all(dir);
    dir.join(format!("{:016x}.jpg", h.finish()))
}

fn make(job: &Job, out: &Path) -> Result<(), String> {
    // 11 Nov 2026: local clips too - a clip opened before its card picture (+ .dur) was made has no length yet;
    // "clip length unknown" then blanked its seek strip for the whole session (main.rs keeps failed sheets)
    let d = if job.dur <= 0.0 { probe_dur(&job.clip) } else { job.dur };
    if d <= 0.0 {
        return Err("clip length unknown".into());
    }
    let ff = ffmpeg().ok_or("ffmpeg not found")?;
    let n = 60;
    let mut c = Command::new(ff);
    quiet(&mut c);
    // half the processor: on a PC with 4 threads each clip took all of it for 2.5 to 20 s (a sent log, 24 Dec 2026)
    let half = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 4).to_string();
    c.args(["-hide_banner", "-loglevel", "error", "-y", "-threads", &half]);
    if d > 90.0 {
        c.args(["-discard", "nokey", "-skip_frame", "nokey"]);
    }
    // The last picture stands in up to the end. Of a long clip only whole pictures are read, and an imported one can have its last up to half a
    // minute before the end: the last places on the seek bar were black
    let tail = if d > 90.0 { 30 } else { 5 };
    let vf = format!("tpad=stop_mode=clone:stop_duration={tail},fps={n}/{d:.3}:start_time=0,scale=320:180:force_original_aspect_ratio=decrease:flags=bilinear,pad=320:180:-1:-1,setsar=1,tile=10x6");
    let o = c
        .args(["-an", "-sn", "-dn", "-i"])
        .arg(&job.clip)
        .args(["-map", "0:v:0", "-vf", &vf, "-frames:v", "1", "-q:v", "3"])
        .arg(out)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .and_then(|ch| {
            let _job = echo_core::recorder::jobname::started(ch.id(), "seek pictures");
            ch.wait_with_output()
        })
        .map_err(|e| e.to_string())?;
    if !o.status.success() || !out.exists() {
        let _ = std::fs::remove_file(out);
        return Err(String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("ffmpeg failed").to_string());
    }
    Ok(())
}

/// a local clip without a fresh sheet: make it (or take the one an older Echo left in the temp folder) and keep it in
/// .thumbs as <stem>.scrub.jpg. None = .thumbs can't be written (read-only folder): the caller uses its own cache.
/// Ok((path, how)): how = "made" (ffmpeg ran) / "moved" (the temp-folder copy).
fn into_thumbs(job: &Job) -> Option<Result<(PathBuf, &'static str), String>> {
    let out = &job.echo_sheet;
    std::fs::create_dir_all(out.parent()?).ok()?;
    // written under another name first: a half-written sheet must never look fresh
    let tmp = out.with_extension("part.jpg");
    std::fs::File::create(&tmp).ok()?;
    let old = own_cache_in(&std::env::temp_dir().join("echo-proto-sheets"), &job.clip);
    let moved = fresh(&old, &job.clip) && std::fs::copy(&old, &tmp).is_ok();
    let made = if moved { Ok(()) } else { make(job, &tmp) };
    let r = made.and_then(|_| std::fs::rename(&tmp, out).map_err(|e| e.to_string()));
    let _ = std::fs::remove_file(&tmp);
    if r.is_ok() {
        let _ = std::fs::remove_file(&old); // the temp-folder copy isn't needed any more
        // a clip dated in the future (clock / synced folder): give the sheet the clip's date, or it's never "fresh"
        // and made again on every open
        if !fresh(out, &job.clip) {
            if let (Some(t), Ok(f)) = (mtime(&job.clip), std::fs::File::options().write(true).open(out)) {
                let _ = f.set_modified(t);
            }
        }
    }
    Some(r.map(|_| (out.clone(), if moved { "moved" } else { "made" })))
}

fn load(job: &Job) -> Done {
    let t0 = std::time::Instant::now();
    let fail = |note: String| Done { key: job.key, px: None, rgba: None, tw: 0, th: 0, note };
    // a stream has no file date: a sheet made before (Echo's, from when the clip was on this PC, or ours) is used as is
    let far = remote(&job.clip);
    let mut how = "reused";
    let path = if fresh(&job.echo_sheet, &job.clip) || (far && job.echo_sheet.exists()) {
        job.echo_sheet.clone()
    } else if let Some(r) = (!far).then(|| into_thumbs(job)).flatten() {
        match r {
            Ok((p, h)) => {
                how = h;
                p
            }
            Err(e) => return fail(format!("no seek pictures: {e}")),
        }
    } else {
        let own = own_cache(&job.clip);
        if !(fresh(&own, &job.clip) || (far && own.exists())) {
            if let Err(e) = make(job, &own) {
                return fail(format!("no seek pictures: {e}"));
            }
            how = "made";
        }
        own
    };
    let Ok(img) = image::open(&path) else { return fail("seek pictures unreadable".into()) };
    let (w, h) = (img.width(), img.height());
    let tw0 = w / 10;
    let th0 = h / 6;
    if tw0 == 0 || th0 == 0 {
        return fail("seek pictures: bad size".into());
    }
    let tw = TILE_W.min(tw0);
    let th = (th0 * tw / tw0).max(1);
    // (made at 640 px a picture until 24 Dec 2026)
    let small = if tw == tw0 { image::imageops::crop_imm(&img.into_rgb8(), 0, 0, tw * 10, th * 6).to_image() } else { image::imageops::resize(&img.into_rgb8(), tw * 10, th * 6, image::imageops::FilterType::Triangle) };
    let px = SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(small.as_raw(), small.width(), small.height());
    let rgba = if cfg!(windows) {
        None
    } else {
        let mut b = SharedPixelBuffer::<slint::Rgba8Pixel>::new(small.width(), small.height());
        for (d, s) in b.make_mut_bytes().chunks_exact_mut(4).zip(small.as_raw().chunks_exact(3)) {
            d[..3].copy_from_slice(s);
            d[3] = 255;
        }
        Some(b)
    };
    Done { key: job.key, px: Some(px), rgba, tw, th, note: format!("{how} {} in {} ms", path.file_name().unwrap_or_default().to_string_lossy(), t0.elapsed().as_millis()) }
}

/// where the sheet of any video goes (the editor's pieces from another file): the clips folder's .thumbs when the file
/// is inside one (the same <stem>.scrub.jpg the library makes, so a clip's sheet is reused), else the own cache - a
/// video from Downloads never gets a .thumbs folder put next to it
pub(crate) fn any_sheet_path(clip: &Path) -> PathBuf {
    let stem = clip.file_stem().unwrap_or_default().to_string_lossy().to_string();
    match clip.ancestors().skip(1).map(|d| d.join(".thumbs")).find(|d| d.is_dir()) {
        Some(t) => t.join(format!("{stem}.scrub.jpg")),
        None => own_cache(clip),
    }
}

/// the sheet of any video, made (and kept) like a clip's when there's none yet; on the caller's thread
pub(crate) fn load_any(clip: &Path, dur: f64) -> Done {
    load(&Job { key: 0, clip: clip.to_path_buf(), echo_sheet: any_sheet_path(clip), dur })
}

/// one worker: newest request first (older hover requests are dropped)
pub fn spawn(on_done: impl Fn(Done) + Send + 'static) -> Sender<Job> {
    let (tx, rx): (Sender<Job>, Receiver<Job>) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(mut job) = rx.recv() {
            // skip to the newest waiting request
            while let Ok(j) = rx.try_recv() {
                job = j;
            }
            on_done(load(&job));
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An imported video whose last whole picture comes long before its end.
    #[test]
    fn the_last_seek_pictures_are_never_black() {
        let Some(ff) = ffmpeg() else { return };
        let dir = std::env::temp_dir().join(format!("echo-sheet-tail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (clip, out) = (dir.join("a.mp4"), dir.join("a.jpg"));
        let ok = Command::new(ff).args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=white:s=160x90:r=10:d=119", "-c:v", "mpeg4", "-g", "250", "-sc_threshold", "1000000000"])
            .arg(&clip).status().unwrap().success();
        if ok {
            make(&Job { key: 0, clip, echo_sheet: out.clone(), dur: 119.0 }, &out).unwrap();
            let img = image::open(&out).unwrap().to_luma8();
            let last = img.get_pixel(img.width() - img.width() / 20, img.height() - img.height() / 12).0[0];
            assert!(last > 200, "{last}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
