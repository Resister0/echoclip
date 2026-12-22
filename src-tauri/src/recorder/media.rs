//! Media jobs on clips that are already saved: importing videos and sound files (from a folder or picked), a sound
//! file from a clip, combining clips, GIFs, the seek-bar filmstrip, screenshots, sound track levels and the in-game fps
//! statistics (PresentMon). A child module of recorder.rs: the same `impl Recorder`, and it sees the recorder's private
//! helpers.

use super::*;

/// What import_one needs to know about a file: first video stream's codec / pixel format / colour range, first
/// audio stream's codec, length in seconds. Empty strings / 0 when missing.
#[derive(Default, Debug, PartialEq)]
struct ImportProbe {
    vc: String,
    ac: String,
    pix_fmt: String,
    range: String,
    dur: f64,
}

/// One ffprobe for all of ImportProbe (each ffprobe start costs ~160 ms on Windows).
fn import_probe(src: &Path) -> ImportProbe {
    let out = hidden("ffprobe").args(["-v", "error", "-show_entries", "stream=codec_type,codec_name,pix_fmt,color_range:format=duration", "-of", "flat"])
        .arg(src).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    parse_import_probe(&out)
}

/// ffprobe "-of flat" lines: streams.stream.N.key="value" and format.duration="12.3"
fn parse_import_probe(flat: &str) -> ImportProbe {
    // per stream index: (type, codec, pix_fmt, range)
    let mut streams: std::collections::BTreeMap<usize, [String; 4]> = Default::default();
    let mut p = ImportProbe::default();
    for line in flat.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim().trim_matches('"').to_string();
        if k == "format.duration" {
            p.dur = v.parse().unwrap_or(0.0);
        } else if let Some((n, key)) = k.strip_prefix("streams.stream.").and_then(|r| r.split_once('.')) {
            let Ok(n) = n.parse::<usize>() else { continue };
            let s = streams.entry(n).or_default();
            match key { "codec_type" => s[0] = v, "codec_name" => s[1] = v, "pix_fmt" => s[2] = v, "color_range" => s[3] = v, _ => {} }
        }
    }
    if let Some(s) = streams.values().find(|s| s[0] == "video") {
        (p.vc, p.pix_fmt, p.range) = (s[1].clone(), s[2].clone(), s[3].clone());
    }
    if let Some(s) = streams.values().find(|s| s[0] == "audio") {
        p.ac = s[1].clone();
    }
    p
}

/// Share of pixels outside TV range (16-235) in a few small grey frames: full-range videos
/// (real blacks) have lots of them, correctly made TV-range videos almost none.
fn full_range_share(p: &Path) -> f64 {
    let o = ffmpeg()
        .args(["-hide_banner", "-v", "error", "-i"]).arg(p)
        .args(["-an", "-vf", "framestep=60,scale=320:-2:flags=neighbor,format=gray", "-frames:v", "10", "-f", "rawvideo", "-"])
        .stdout(Stdio::piped()).stderr(Stdio::null()).output();
    let px = o.map(|o| o.stdout).unwrap_or_default();
    if px.is_empty() {
        return 0.0;
    }
    px.iter().filter(|&&b| b < 10 || b > 245).count() as f64 / px.len() as f64
}

const AUDIO_EXTS: [&str; 8] = ["wav", "mp3", "ogg", "flac", "m4a", "aac", "opus", "wma"];

fn is_audio_file(p: &Path) -> bool {
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    AUDIO_EXTS.contains(&ext.as_str())
}

const VIDEO_EXTS: [&str; 12] = ["mp4", "mov", "m4v", "mkv", "webm", "avi", "ts", "flv", "wmv", "mpg", "mpeg", "3gp"];

fn is_video_file(p: &Path) -> bool {
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    VIDEO_EXTS.contains(&ext.as_str())
}

/// Medal keeps clips in <capture folder>\Clips next to Editor / Thumbnails: start there when it exists.
fn import_root(p: &Path) -> PathBuf {
    let c = p.join("Clips");
    if c.is_dir() { c } else { p.to_path_buf() }
}

fn collect_videos(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    if depth > 4 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let n = e.file_name().to_string_lossy().to_lowercase();
        if p.is_dir() {
            // "Shared Clips" (SteelSeries) are extra copies made for sharing - skip them
            if n.starts_with('.') || ["thumbnails", "thumbs", "editor", "cache", "temp", "tmp", "screenshots", "logs", "shared clips"].contains(&n.as_str()) {
                continue;
            }
            collect_videos(&p, depth + 1, out);
        } else if is_video_file(&p) && !n.contains(".tmp") && !n.contains(".part") {
            out.push(p);
        }
    }
}

/// PresentMon (Intel's frame-time tool) for the FPS test, downloaded once to %APPDATA%\\Clipper\\presentmon.
pub fn presentmon_exe() -> Result<PathBuf, String> {
    let dir = app_dir().join("presentmon");
    let exe = dir.join("PresentMon.exe");
    if exe.is_file() {
        return Ok(exe);
    }
    fs::create_dir_all(&dir).map_err(err)?;
    // pinned version + fingerprint
    let url = "https://github.com/GameTechDev/PresentMon/releases/download/v2.4.1/PresentMon-2.4.1-x64.exe";
    download_checked(url, &exe, "sha256:d74183e7ae630f72cd3690be0373ecbfdc6cbb86578148aab8fa2a7166068f34")?;
    log_line(&format!("fps: downloaded {url}"));
    Ok(exe)
}

/// FPS of one app in a PresentMon CSV between two times (seconds since the capture started).
/// Returns (app, average FPS, 1% low FPS, frames).
pub fn fps_stats(csv: &Path, from: f64, to: f64) -> Option<(String, f64, f64, usize)> {
    let text = fs::read_to_string(csv).ok()?;
    // 11 Nov 2026: PresentMon 2.4.1 starts the file with a byte-order mark - "\u{feff}Application" never matched
    // "application", so every FPS test ended in "Not enough frames measured" (trim() keeps the mark)
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let mut lines = text.lines();
    let head: Vec<String> = lines.next()?.split(',').map(|h| h.trim().to_lowercase()).collect();
    let col = |names: &[&str]| head.iter().position(|h| names.contains(&h.as_str()));
    let (ca, cms) = (col(&["application"])?, col(&["msbetweenpresents"])?);
    let ct = col(&["timeinseconds", "cpustarttime"]);
    let skip = ["dwm.exe", "echo.exe", "echoclip.exe", "msedgewebview2.exe", "presentmon.exe", "<error>", "explorer.exe"];
    let mut per: std::collections::HashMap<String, Vec<(f64, f64)>> = Default::default();
    let mut clock: std::collections::HashMap<String, f64> = Default::default();
    for l in lines {
        let f: Vec<&str> = l.split(',').collect();
        let (Some(app), Some(ms)) = (f.get(ca), f.get(cms).and_then(|x| x.trim().parse::<f64>().ok())) else { continue };
        let app = app.trim().to_string();
        if skip.contains(&app.to_lowercase().as_str()) || ms <= 0.0 {
            continue;
        }
        // CPUStartTime (PresentMon 2) is in ms, TimeInSeconds (1.x / --v1_metrics) in s; else add up frame times
        let t = match ct.and_then(|c| f.get(c)).and_then(|x| x.trim().parse::<f64>().ok()) {
            Some(v) if head[ct.unwrap()] == "cpustarttime" => v / 1000.0,
            Some(v) => v,
            None => {
                let c = clock.entry(app.clone()).or_insert(0.0);
                *c += ms / 1000.0;
                *c
            }
        };
        per.entry(app).or_default().push((t, ms));
    }
    // the game = the app with the most frames
    let (app, frames) = per.into_iter().max_by_key(|(_, v)| v.len())?;
    let mut ms: Vec<f64> = frames.iter().filter(|(t, _)| *t >= from && *t < to).map(|(_, m)| *m).collect();
    if ms.len() < 30 {
        return None;
    }
    let total: f64 = ms.iter().sum();
    let avg = ms.len() as f64 * 1000.0 / total;
    ms.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    let worst = &ms[..(ms.len() / 100).max(1)];
    let low = 1000.0 / (worst.iter().sum::<f64>() / worst.len() as f64);
    Some((app, avg, low, ms.len()))
}

/// 16 Dec 2026: one import at a time - a second drop shared the one ffmpeg slot below, and the first could save the
/// second's half-written file as a finished clip. Cancel counts up: it stops every import started before it (the
/// running one and one waiting), and a new import no longer clears it.
static IMPORT_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static ONE_IMPORT: Mutex<()> = Mutex::new(());
thread_local! {
    static MY_GEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}
/// Cancel was pressed after this thread's import started
fn import_cancelled() -> bool {
    IMPORT_GEN.load(Ordering::SeqCst) != MY_GEN.with(|g| g.get())
}

/// import's ffmpeg, killable by "Cancel" (Recorder::import_cancel)
static IMPORT_CHILD: Mutex<Option<std::process::Child>> = Mutex::new(None);

/// Recorder::import_stage: 0 none, 1 checking, 2 converting, 3 copying
static IMPORT_STAGE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

const STAGE_CHECK: u8 = 1;

const STAGE_CONVERT: u8 = 2;

const STAGE_COPY: u8 = 3;

fn run_import_ffmpeg(c: &mut Command, on_time: &dyn Fn(f64)) -> bool {
    if import_cancelled() { return false; }
    let Ok(mut child) = c.stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { return false };
    // "-progress pipe:1" lines -> latest out_time_us (read on its own thread so the loop below can poll / cancel)
    let pos = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    if let Some(out) = child.stdout.take() {
        let pos = pos.clone();
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                if let Some(v) = line.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<u64>().ok()) { pos.store(v, Ordering::Relaxed); }
            }
        });
    }
    *IMPORT_CHILD.lock().unwrap_or_else(|e| e.into_inner()) = Some(child);
    loop {
        std::thread::sleep(Duration::from_millis(250));
        on_time(pos.load(Ordering::Relaxed) as f64 / 1e6);
        let mut g = IMPORT_CHILD.lock().unwrap_or_else(|e| e.into_inner());
        let Some(ch) = g.as_mut() else { return false };
        match ch.try_wait() {
            Ok(Some(st)) => { *g = None; return st.success() && !import_cancelled(); }
            Ok(None) => {}
            Err(_) => { *g = None; return false; }
        }
    }
}

impl Recorder {
    /// Import videos dropped onto the window: copy (or convert) them into the clips folder as .mp4.
    /// "Cancel" on the import box: stops the running conversion and skips the files still waiting
    pub fn import_cancel(&self) {
        IMPORT_GEN.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut g) = IMPORT_CHILD.lock() { if let Some(c) = g.as_mut() { let _ = c.kill(); } }
        log_line("import: cancelled");
    }

    /// What the running import does right now, for the progress box (10 Nov 2026: it sat on a silent "0%" while
    /// the video was checked): "Checking the video…", "Converting…", "Copying…", or "" (between files).
    pub fn import_stage(&self) -> &'static str {
        ["", "Checking the video…", "Converting…", "Copying…"][IMPORT_STAGE.load(Ordering::Relaxed).min(3) as usize]
    }

    /// `folder`: library folder the videos go into ("" = the main library; dropping onto a sidebar folder).
    /// `progress(fraction 0..1 of all files, file index, total, name)`, several times a second while a file is
    /// converted (imports can take minutes - big videos are re-encoded when needed).
    pub fn import_clips(&self, paths: &[String], folder: &str, progress: &dyn Fn(f64, usize, usize, &str)) -> (Vec<String>, Vec<String>) {
        let (mut ok, mut bad) = (Vec::new(), Vec::new());
        let safe = folder.split('/').filter(|x| !x.is_empty() && *x != "." && *x != "..").collect::<Vec<_>>().join("/");
        let dir = if safe.is_empty() { self.clips_dir() } else { self.clips_dir().join(&safe) };
        let _ = fs::create_dir_all(&dir);
        let total = paths.len();
        MY_GEN.with(|g| g.set(IMPORT_GEN.load(Ordering::SeqCst)));
        let _one = ONE_IMPORT.lock().unwrap_or_else(|e| e.into_inner()); // a second drop waits here (a worker thread)
        for (i, p) in paths.iter().enumerate() {
            if import_cancelled() { bad.push("cancelled".into()); break; }
            let name0 = Path::new(p).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            IMPORT_STAGE.store(STAGE_CHECK, Ordering::Relaxed);
            progress(i as f64 / total.max(1) as f64, i, total, &name0);
            let src = PathBuf::from(p);
            // a dropped folder (e.g. Medal's clips folder): import everything in it, game subfolders kept
            if src.is_dir() {
                let (o, _, b) = self.import_folder(p, |_, _, _| {});
                ok.extend(o);
                bad.extend(b);
                continue;
            }
            let name = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            // sound files (.wav, .mp3…) become playable/editable clips in the "Sounds" folder
            if is_audio_file(&src) {
                IMPORT_STAGE.store(STAGE_CONVERT, Ordering::Relaxed);
                match self.import_audio(&src) {
                    Ok(out) => ok.push(out.to_string_lossy().to_string()),
                    Err(e) => bad.push(format!("{name}: {e}")),
                }
                continue;
            }
            if !is_video_file(&src) {
                bad.push(format!("{name}: not a video"));
                continue;
            }
            if self.is_clip(&src) {
                continue;
            }
            let each = |f: f64| progress((i as f64 + f.clamp(0.0, 1.0)) / total.max(1) as f64, i, total, &name0);
            match self.import_one(&src, &dir, &each) {
                Ok(out) => ok.push(out.to_string_lossy().to_string()),
                Err(e) => bad.push(format!("{name}: {e}")),
            }
        }
        IMPORT_STAGE.store(0, Ordering::Relaxed);
        progress(1.0, total, total, "");
        (ok, bad)
    }

    /// A sound file as a clip: its waveform as the picture (so the player, trim and editor all work on it),
    /// saved in <clips>/Sounds. Keyframe every 0.5 s so quick trims are precise enough for short sound effects.
    fn import_audio(&self, src: &Path) -> Result<PathBuf, String> {
        let dir = self.clips_dir().join("Sounds");
        fs::create_dir_all(&dir).map_err(err)?;
        let stem = src.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let out = (1..).map(|n| dir.join(if n == 1 { format!("{stem}.mp4") } else { format!("{stem} ({n}).mp4") }))
            .find(|p| !p.exists()).unwrap();
        let pic = std::env::temp_dir().join("echo_wave.png");
        let tmp = dir.join(format!("{stem}.importing.tmp"));
        let ok = ffmpeg().args(["-hide_banner", "-loglevel", "error", "-y", "-i"]).arg(src)
            .args(["-filter_complex", "[0:a]aformat=channel_layouts=mono,showwavespic=s=1600x420:colors=0xa78bfa:scale=sqrt[w];color=c=0x15121f:s=1920x1080[bg];[bg][w]overlay=(W-w)/2:(H-h)/2",
                   "-frames:v", "1"]).arg(&pic)
            .stdout(Stdio::null()).stderr(Stdio::null()).status().map_or(false, |s| s.success());
        if !ok {
            return Err("not a sound file Echo can read".into());
        }
        let ok = ffmpeg().args(["-hide_banner", "-loglevel", "error", "-y", "-loop", "1", "-framerate", "30", "-i"]).arg(&pic)
            .arg("-i").arg(src)
            .args(["-map", "0:v", "-map", "1:a:0", "-c:v", "libx264", "-preset", "ultrafast", "-tune", "stillimage", "-g", "15",
                   "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "256k", "-ar", "48000", "-ac", "2", "-shortest",
                   "-movflags", "+faststart", "-f", "mp4"]).arg(&tmp)
            .stdout(Stdio::null()).stderr(Stdio::null()).status().map_or(false, |s| s.success())
            && fs::metadata(&tmp).map_or(false, |m| m.len() > 0);
        let _ = fs::remove_file(&pic);
        if !ok || fs::rename(&tmp, &out).is_err() {
            let _ = fs::remove_file(&tmp);
            return Err("could not convert this sound".into());
        }
        log_line(&format!("import: sound {} -> {}", src.display(), out.display()));
        Ok(out)
    }

    /// Converts / copies one video into `dir` as .mp4 and keeps its original date (the library sorts by it).
    fn import_one(&self, src: &Path, dir: &Path, prog: &dyn Fn(f64)) -> Result<PathBuf, String> {
        let _ = fs::create_dir_all(dir);
        let p = src.to_string_lossy().to_string();
        let stem = src.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let mut n = 1;
        let out = loop {
            let f = if n == 1 { format!("{stem}.mp4") } else { format!("{stem} ({n}).mp4") };
            let q = dir.join(f);
            if !q.exists() { break q; }
            n += 1;
        };
        // unique per import: the same file dropped twice at once overwrote one shared .tmp
        static IMPORT_N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let tmp = dir.join(format!("{stem}.{}.importing.tmp", IMPORT_N.fetch_add(1, Ordering::Relaxed)));
        // codecs WebView2 can play without converting, pixel format / range, length - one ffprobe (was four, 10 Nov 2026)
        let ImportProbe { vc, ac, pix_fmt, range, dur } = import_probe(src);
        // length for the progress bar (ffmpeg reports out_time_us while converting)
        let dur = dur.max(0.1);
        let tick = |t: f64| prog(t / dur);
        if vc.is_empty() {
            return Err("no video stream".into());
        }
        // full-range video (Medal, phones, some OBS setups): labelled "pc" or simply out of TV range.
        // Players (Linux WebKitGTK, Discord) show those too dark, so convert them to real TV range.
        let tagged_full = range == "pc" || pix_fmt.starts_with("yuvj");
        let full = tagged_full || full_range_share(src) > 0.005;
        let copy_ok = vc == "h264" && !full && pix_fmt.starts_with("yuv420p") && (ac.is_empty() || ac == "aac" || ac == "mp3");
        let vf = if full { "scale=in_range=pc:out_range=tv:out_color_matrix=bt709,format=yuv420p".to_string() } else { TV_YUV.to_string() };
        let run = |args: &[&str]| -> bool {
            if skip_enc(args) { return false; }
            let reenc = !args.contains(&"copy");
            IMPORT_STAGE.store(if reenc { STAGE_CONVERT } else { STAGE_COPY }, Ordering::Relaxed);
            let vaapi = args.contains(&"h264_vaapi");
            let mut c = ffmpeg();
            c.args(["-hide_banner", "-loglevel", "error", "-y"]);
            if vaapi {
                let Some(d) = vaapi_device() else { return false };
                c.args(["-vaapi_device", &d]);
            }
            c.arg("-i").arg(src).args(["-map", "0:v:0", "-map", "0:a?"]).args(args);
            if reenc {
                // Linux VA-API: same colour conversion on the CPU, then the frames go up to the GPU
                let f = if vaapi { format!("{vf},format=nv12,hwupload") } else { vf.clone() };
                c.args(["-vf", &f]).args(TV_TAGS);
            }
            c.args(["-progress", "pipe:1", "-nostats", "-movflags", "+faststart", "-f", "mp4"]).arg(&tmp);
            run_import_ffmpeg(&mut c, &tick) && fs::metadata(&tmp).map_or(false, |m| m.len() > 0)
        };
        let aenc = ["-c:a", "aac", "-b:a", "192k", "-ac", "2"];
        // Linux, all on the GPU: VA-API decode + scale_vaapi colour conversion + h264_vaapi - the CPU path
        // above used ~3 cores just decoding/converting. Only when the range is known from the file's own tags: a clip
        // that is full range WITHOUT saying so (found by full_range_share) keeps the CPU conversion, the GPU would
        // treat it as TV range and the picture would come out washed out.
        let gpu_ok = cfg!(target_os = "linux") && (tagged_full || !full);
        let run_gpu = || -> bool {
            let Some(d) = vaapi_device() else { return false };
            IMPORT_STAGE.store(STAGE_CONVERT, Ordering::Relaxed);
            let mut c = ffmpeg();
            c.args(["-hide_banner", "-loglevel", "error", "-y", "-hwaccel", "vaapi", "-hwaccel_device", &d, "-hwaccel_output_format", "vaapi", "-i"])
                .arg(src).args(["-map", "0:v:0", "-map", "0:a?", "-vf", "scale_vaapi=format=nv12:out_range=tv:out_color_matrix=bt709",
                    "-c:v", "h264_vaapi", "-rc_mode", "CQP", "-qp", "22"]).args(aenc).args(TV_TAGS)
                .args(["-progress", "pipe:1", "-nostats", "-movflags", "+faststart", "-f", "mp4"]).arg(&tmp);
            let ok = run_import_ffmpeg(&mut c, &tick) && fs::metadata(&tmp).map_or(false, |m| m.len() > 0);
            if ok { log_line("import: converted fully on the GPU (VA-API decode + colour + encode)"); }
            ok
        };
        let done = (copy_ok && run(&["-c", "copy"]))
            || (gpu_ok && run_gpu())
            // "balanced", not "quality" (10 Nov 2026): the encoder was the bottleneck - a 30 s 1440p clip
            // took 16.0 s, now 9.4 s, picture 0.13 dB PSNR lower (not visible), file 1.6 % bigger. An all-GPU path
            // (AMF decode + vpp_amf colour) was slower (18.7 s) and came out darker, so the colour stays on the CPU.
            || run(&[&["-c:v", "h264_amf", "-frame_skipping", "0", "-quality", "balanced", "-rc", "qvbr", "-qvbr_quality_level", "22"][..], &aenc[..]].concat())
            || run(&[&["-c:v", "h264_nvenc", "-preset", "p5", "-cq", "22"][..], &aenc[..]].concat())
            || run(&[&["-c:v", "h264_qsv", "-global_quality", "22"][..], &aenc[..]].concat())
            // Linux: the GPU through VA-API (AMD/Intel) before the much slower CPU encoder
            || (cfg!(target_os = "linux") && run(&[&["-c:v", "h264_vaapi", "-rc_mode", "CQP", "-qp", "22"][..], &aenc[..]].concat()))
            || run(&[&["-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p"][..], &aenc[..]].concat());
        if done && fs::rename(&tmp, &out).is_ok() {
            // keep the date the clip was recorded, not the import time
            if let (Ok(t), Ok(f)) = (fs::metadata(src).and_then(|m| m.modified()), fs::File::options().write(true).open(&out)) {
                let _ = f.set_modified(t);
            }
            log_line(&format!("import: {} -> {} ({vc}/{ac}{}{})", p, out.display(), if copy_ok { ", copied" } else { "" }, if full { ", full range -> tv" } else { "" }));
            Ok(out)
        } else {
            let _ = fs::remove_file(&tmp);
            log_line(&format!("import: failed {p} ({vc}/{ac})"));
            Err("could not convert".into())
        }
    }

    /// Imports every video under `root` (copies; the originals stay). Clips in a subfolder go into the Echo folder
    /// with that name (Medal / Moments keep one folder per game). Already imported files are skipped.
    /// Returns (imported clips, skipped count, failures).
    pub fn import_folder(&self, root: &str, progress: impl Fn(usize, usize, &str)) -> (Vec<String>, usize, Vec<String>) {
        let root = import_root(Path::new(root));
        let own = self.clips_dir();
        let mut files = Vec::new();
        collect_videos(&root, 0, &mut files);
        files.retain(|f| !f.starts_with(&own));
        // oldest first, so a half-finished import still has a sensible order
        files.sort_by_key(|f| modified(f));
        let list = self.thumbs_dir().join("imported.json");
        let mut seen: std::collections::HashSet<String> = fs::read_to_string(&list).ok()
            .and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let cfg = self.settings();
        let (mut ok, mut skipped, mut bad) = (Vec::new(), 0usize, Vec::new());
        let total = files.len();
        // don't fill the disk: everything still to copy + 5 GB spare must fit
        #[cfg(windows)]
        {
            let need: u64 = files.iter().filter_map(|f| fs::metadata(f).ok().map(|m| (f, m.len())))
                .filter(|(f, n)| !seen.contains(&format!("{}|{}", f.to_string_lossy().to_lowercase(), n))).map(|(_, n)| n).sum();
            let free = crate::winutil::disk_free(&own.to_string_lossy());
            if free > 0 && need + 5_000_000_000 > free {
                let gb = |b: u64| b as f64 / 1e9;
                log_line(&format!("import: not enough space ({:.1} GB needed, {:.1} GB free)", gb(need), gb(free)));
                bad.push(format!("Not enough space: these clips need {:.0} GB but only {:.0} GB is free on the clips drive. Free up space or pick a clips folder on a bigger drive (Settings > Clips & Storage).", gb(need), gb(free)));
                return (ok, skipped, bad);
            }
        }
        for (i, f) in files.iter().enumerate() {
            let name = f.file_name().unwrap_or_default().to_string_lossy().to_string();
            progress(i, total, &name);
            let key = format!("{}|{}", f.to_string_lossy().to_lowercase(), fs::metadata(f).map(|m| m.len()).unwrap_or(0));
            if seen.contains(&key) {
                skipped += 1;
                continue;
            }
            // first folder under the root = the game (Medal: Clips\<Game>\…, Moments: <Game>\…)
            let rel = f.strip_prefix(&root).unwrap_or(f);
            let game = rel.components().rev().skip(1).last()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .filter(|g| !["clips", "videos", "recordings", "captures", "moments", "exported clips", "exports", "exported", "highlights"].contains(&g.to_lowercase().as_str()))
                .unwrap_or_default();
            // settings re-read per clip: a folder renamed / merged during the import is followed
            let c = self.settings();
            let game = if game.is_empty() { game } else { self.guess_game(&game).unwrap_or(game) };
            let folder = if game.is_empty() || !c.game_folders { String::new() } else { c.game_folder(&game) };
            let dir = if folder.is_empty() { own.clone() } else { own.join(&folder) };
            match self.import_one(f, &dir, &|_| {}) {
                Ok(out) => {
                    ok.push(out.to_string_lossy().to_string());
                    seen.insert(key);
                    if ok.len() % 10 == 0 {
                        let _ = fs::write(&list, serde_json::to_string(&seen).unwrap_or_default());
                    }
                }
                Err(e) => bad.push(format!("{name}: {e}")),
            }
        }
        let _ = fs::create_dir_all(self.thumbs_dir());
        let _ = fs::write(&list, serde_json::to_string(&seen).unwrap_or_default());
        // clips that came without a game folder: sort them by the game in their name
        if cfg.game_folders && !ok.is_empty() {
            self.sort_into_folders();
        }
        progress(total, total, "");
        log_line(&format!("import: {} from {} ({} new, {skipped} already there, {} failed)", total, root.display(), ok.len(), bad.len()));
        (ok, skipped, bad)
    }

    /// The clip's sound (mix track) as <clips>/Audio/<name>.mp3 or .wav (16-bit 48 kHz, for sound effects).
    pub fn audio_file(&self, path: &str, wav: bool) -> Result<String, String> {
        let src = PathBuf::from(path);
        let stem = src.file_stem().ok_or("bad clip path")?.to_string_lossy().to_string();
        let dir = self.clips_dir().join("Audio");
        fs::create_dir_all(&dir).map_err(err)?;
        let out = dir.join(format!("{stem}.{}", if wav { "wav" } else { "mp3" }));
        let enc: &[&str] = if wav { &["-c:a", "pcm_s16le", "-ar", "48000"] } else { &["-c:a", "libmp3lame", "-b:a", "192k"] };
        let ok = ffmpeg()
            .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(&src).args(["-map", "0:a:0", "-vn"]).args(enc).arg(&out)
            .stdout(Stdio::null()).stderr(Stdio::null()).status().map_err(err)?.success();
        if ok && out.exists() { Ok(out.to_string_lossy().to_string()) } else { Err("could not export the audio".into()) }
    }

    /// Join several clips (in the given order) into "Montage <date>.mp4". Re-encodes so mixed sizes work.
    pub fn combine_clips(&self, paths: &[String]) -> Result<String, String> {
        if paths.len() < 2 {
            return Err("select at least 2 clips".into());
        }
        let probe = hidden("ffprobe")
            .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height,avg_frame_rate", "-of", "csv=p=0"])
            .arg(&paths[0]).output().map_err(err)?;
        let s = String::from_utf8_lossy(&probe.stdout).trim().to_string();
        let f: Vec<&str> = s.split(',').collect();
        let w: u32 = f.first().and_then(|x| x.parse().ok()).unwrap_or(1920);
        let h: u32 = f.get(1).and_then(|x| x.parse().ok()).unwrap_or(1080);
        let fps = f.get(2).and_then(|x| {
            let mut p = x.split('/');
            let a: f64 = p.next()?.parse().ok()?;
            let b: f64 = p.next().unwrap_or("1").parse().ok()?;
            if b > 0.0 { Some((a / b).round()) } else { None }
        }).filter(|v| *v >= 10.0 && *v <= 240.0).unwrap_or(60.0);
        let (w, h) = (w / 2 * 2, h / 2 * 2);
        let mut fc = String::new();
        for (i, p) in paths.iter().enumerate() {
            fc += &format!("[{i}:v:0]scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps={fps},format=yuv420p[v{i}];");
            // 17 Dec 2026 (bug hunt 2, M4): an imported video without sound broke the whole montage ([i:a:0] matches no
            // stream) - it gets silence as long as its picture
            let silent = self.audio_tracks(p) == 0;
            let len = if silent { self.thumb(p).map(|t| t.duration).unwrap_or(0.0) } else { 0.0 };
            fc += &montage_audio(i, silent, len);
        }
        for i in 0..paths.len() {
            fc += &format!("[v{i}][a{i}]");
        }
        fc += &format!("concat=n={}:v=1:a=1[v0][a]", paths.len());
        // 11 Nov 2026: an editor export ("... (edit)") or a montage already carries the watermark - a 2nd one
        // was drawn on top of it
        let marked = paths.iter().any(|p| {
            let n = Path::new(p).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            n.contains("(edit") || n.starts_with("montage ")
        });
        match (!marked).then(|| self.watermark_graph("v0", "v", h)).flatten() {
            Some(w) => fc += &format!(";{w}"),
            None => fc += ";[v0]null[v]",
        }
        let dir = self.clips_dir();
        let out = dir.join(format!("Montage {}", chrono::Local::now().format("%Y-%m-%d %H-%M-%S.mp4")));
        let tmp = dir.join("montage.tmp");
        let kb = ((w as u64 * h as u64 * fps as u64) / 6000).clamp(6000, 60000);
        let b = format!("{kb}k");
        let mut last = String::new();
        let encs: [&[&str]; 4] = [
            &["-c:v", "h264_amf", "-frame_skipping", "0", "-quality", "quality", "-b:v", b.as_str(), "-maxrate", b.as_str()],
            &["-c:v", "h264_nvenc", "-preset", "p5", "-b:v", b.as_str(), "-maxrate", b.as_str()],
            &["-c:v", "h264_qsv", "-b:v", b.as_str(), "-maxrate", b.as_str()],
            &["-c:v", "libx264", "-preset", "veryfast", "-crf", "20"],
        ];
        for enc in encs {
            let mut c = ffmpeg();
            c.args(["-hide_banner", "-loglevel", "error", "-y"]);
            for p in paths {
                c.arg("-i").arg(p);
            }
            let o = c.args(["-filter_complex", &fc, "-map", "[v]", "-map", "[a]"]).args(enc)
                .args(["-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", "-f", "mp4"]).arg(&tmp)
                .stdout(Stdio::null()).stderr(Stdio::piped()).output().map_err(err)?;
            if o.status.success() && fs::metadata(&tmp).map_or(false, |m| m.len() > 0) {
                fs::rename(&tmp, &out).map_err(err)?;
                log_line(&format!("montage: {} clips -> {}", paths.len(), out.display()));
                return Ok(out.to_string_lossy().to_string());
            }
            last = String::from_utf8_lossy(&o.stderr).trim().to_string();
        }
        let _ = fs::remove_file(&tmp);
        log_line(&format!("montage: failed: {last}"));
        Err("could not combine these clips".into())
    }

    /// Make a GIF of [start, end] into <clips>/GIFs/. Shrinks until it is under ~10 MB.
    pub fn make_gif(&self, path: &str, start: f64, end: f64) -> Result<String, String> {
        let src = PathBuf::from(path);
        let len = (end - start).min(30.0);
        if !(start >= 0.0 && len >= 0.3) {
            return Err("selection is too short".into());
        }
        let stem = src.file_stem().ok_or("bad clip path")?.to_string_lossy().to_string();
        let dir = self.clips_dir().join("GIFs");
        fs::create_dir_all(&dir).map_err(err)?;
        let mut n = 1;
        let out = loop {
            let name = if n == 1 { format!("{stem}.gif") } else { format!("{stem} ({n}).gif") };
            let p = dir.join(name);
            if !p.exists() { break p; }
            n += 1;
        };
        let tmp = dir.join(format!("{stem}.giftmp"));
        let mut last = String::new();
        for (w, fps) in [(640, 20), (480, 15), (360, 12), (270, 10)] {
            let head = match self.watermark_graph("g0", "g1", w * 9 / 16) {
                Some(x) => format!("[0:v]fps={fps},scale={w}:-2:flags=lanczos[g0];{x};[g1]"),
                None => format!("[0:v]fps={fps},scale={w}:-2:flags=lanczos,"),
            };
            let vf = format!("{head}split[a][b];[a]palettegen=max_colors=192:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle");
            let o = ffmpeg()
                .args(["-hide_banner", "-loglevel", "error", "-y", "-ss", &format!("{start:.3}"), "-t", &format!("{len:.3}"), "-i"])
                .arg(&src)
                .args(["-filter_complex", &vf, "-loop", "0", "-f", "gif"])
                .arg(&tmp)
                .stdout(Stdio::null()).stderr(Stdio::piped()).output().map_err(err)?;
            let size = fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
            log_line(&format!("gif: {w}px {fps}fps {len:.1}s -> {} KB", size / 1024));
            if !o.status.success() || size == 0 {
                last = String::from_utf8_lossy(&o.stderr).trim().to_string();
                continue;
            }
            if size <= 10 * 1024 * 1024 || w == 270 {
                fs::rename(&tmp, &out).map_err(err)?;
                return Ok(out.to_string_lossy().to_string());
            }
        }
        let _ = fs::remove_file(&tmp);
        log_line(&format!("gif: failed: {last}"));
        Err("could not make a GIF of this clip".into())
    }

    /// A horizontal strip of N frames for the editor timeline.
    pub fn filmstrip(&self, clip: &str) -> Result<String, String> {
        const N: u32 = 40;
        let t = self.thumb(clip)?;
        let stem = PathBuf::from(clip).file_stem().ok_or("bad clip path")?.to_string_lossy().to_string();
        // ".strip2": older strips of short clips ended in black (see below) - made again once
        let img = self.thumbs_dir().join(format!("{stem}.strip3.jpg"));
        // one at a time: hover, open and the after-save build can ask for the same strip at once
        static STRIP_LOCK: Mutex<()> = Mutex::new(());
        let _one = STRIP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if !img.exists() {
            let _ = fs::remove_file(self.thumbs_dir().join(format!("{stem}.strip.jpg")));
            let _ = fs::remove_file(self.thumbs_dir().join(format!("{stem}.strip2.jpg")));
            let fps = N as f64 / t.duration.max(1.0);
            // keyframes only is exact enough for Echo's recordings (a keyframe every 2 s), but edited / imported
            // clips can have one every 4-10 s (a 10 s black gap from the editor showed up seconds late in the
            // seek-bar preview): those decode every frame (packet flags are read without decoding)
            let gap = max_key_gap(clip);
            let keys_only = gap <= 2.5 || t.duration > 600.0;
            let t0 = Instant::now();
            // decode keyframes only (one every ~2 s) - 10+ minute clips took ages otherwise.
            // tpad repeats the last keyframe to the end: without it the tiles after the last keyframe stayed
            // black (a 6 s clip lost its last third). Below-normal priority: often made in the background
            // right after a save, while a game runs
            let mut cmd = ffmpeg();
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000 | 0x0000_4000); // CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS
            }
            #[cfg(target_os = "linux")]
            crate::linuxutil::background(&mut cmd);
            // -discard nokey drops non-key packets already in the demuxer (with -skip_frame alone some clips were
            // still decoded frame by frame: 48 s for a 3 min clip); -an/-sn: the 6 audio tracks aren't read
            // into the decoder at all; 2 threads keep it light next to a game
            let child = cmd
                .args(["-hide_banner", "-loglevel", "error", "-y", "-threads", if keys_only { "2" } else { "4" }])
                .args(if keys_only { &["-discard", "nokey", "-skip_frame", "nokey"][..] } else { &[][..] })
                .args(["-an", "-sn", "-dn", "-i"])
                .arg(clip)
                .args(["-map", "0:v:0", "-vf", &format!("tpad=stop_mode=clone:stop_duration={:.2},fps={fps:.5},scale=-2:72:flags=fast_bilinear,tile={N}x1", t.duration.max(1.0) + 1.0),
                    "-frames:v", "1", "-q:v", "5"])
                .arg(&img)
                .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(err)?;
            *STRIP_RUN.lock().unwrap_or_else(|e| e.into_inner()) = Some((PathBuf::from(clip), child));
            let ok = loop {
                let st = {
                    let mut g = STRIP_RUN.lock().unwrap_or_else(|e| e.into_inner());
                    match g.as_mut() {
                        Some((_, ch)) => ch.try_wait().map(|o| o.map(|x| x.success())),
                        None => Ok(Some(false)),
                    }
                };
                match st {
                    Ok(Some(done)) => break done,
                    Ok(None) => std::thread::sleep(Duration::from_millis(40)),
                    Err(_) => break false,
                }
            };
            *STRIP_RUN.lock().unwrap_or_else(|e| e.into_inner()) = None;
            if !ok {
                let _ = fs::remove_file(&img);
                log_line(&format!("filmstrip: {stem} failed (ffmpeg could not read the clip, {:.0} s long)", t.duration));
                return Err("could not build filmstrip".into());
            }
            log_line(&format!("filmstrip: {stem} ({:.0} s clip) in {} ms", t.duration, t0.elapsed().as_millis()));
        }
        Ok(img.to_string_lossy().into())
    }

    /// Full-resolution PNG of the screen right now -> <clips>/Screenshots/<Game> <date>.png
    pub fn screenshot(&self) -> Result<String, String> {
        let cfg = self.settings();
        let dir = self.clips_dir().join("Screenshots");
        fs::create_dir_all(&dir).map_err(err)?;
        let prefix = if cfg.name_by_game { detect_game() } else { None }.unwrap_or_else(|| "Screenshot".into());
        // a free name: two presses in one second wrote the same file, the first one lost (17 Dec 2026, bug hunt 2 M5)
        let out = free_shot_name(&dir, &format!("{prefix} {}", chrono::Local::now().format("%Y-%m-%d %H-%M-%S")));
        // Linux: the ffmpeg screen grabbers below are Windows-only (screenshots never worked on Linux).
        // 1) the desktop's Screenshot portal (full resolution, works in the Flatpak; KDE may ask once),
        // 2) the Flatpak on X11 (it records the screen with ffmpeg there, linuxutil::x11_grab): the monitor straight
        //    from the X server, full size - a desktop without the portal (Xfce on Void Linux) has no 1),
        // 3) the newest picture in the replay buffer (recording resolution)
        #[cfg(target_os = "linux")]
        {
            if crate::linuxutil::portal_screenshot(&out) {
                log_line(&format!("screenshot: {} (portal)", out.display()));
                return Ok(out.to_string_lossy().into());
            }
            if crate::linuxutil::x11_grab() {
                let display = std::env::var("DISPLAY").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| ":0".into());
                let mut c = ffmpeg();
                c.args(["-hide_banner", "-loglevel", "error", "-y", "-f", "x11grab", "-draw_mouse", "0"]);
                match crate::linuxmon::x11_rect(&cfg.monitor) {
                    Some((x, y, w, h)) => c.args(["-video_size".to_string(), format!("{w}x{h}"), "-i".into(), format!("{display}+{x},{y}")]),
                    None => c.args(["-i", &display]),
                };
                let ok = c.args(["-frames:v", "1"]).arg(&out).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
                if ok && fs::metadata(&out).is_ok_and(|m| m.len() > 0) {
                    log_line(&format!("screenshot: {} (X11)", out.display()));
                    return Ok(out.to_string_lossy().into());
                }
            }
            let mut segs: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(&self.buf_dir).map(|rd| rd.flatten()
                .filter(|e| e.path().extension().map_or(false, |x| x == "ts"))
                .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect()).unwrap_or_default();
            segs.sort();
            // the newest segment is still being written: take the last frame of the one before it if needed
            for (_, seg) in segs.iter().rev().take(2) {
                let ok = ffmpeg().args(["-hide_banner", "-loglevel", "error", "-y", "-sseof", "-0.5", "-i"]).arg(seg)
                    .args(["-update", "1", "-frames:v", "30"]).arg(&out)
                    .stdout(Stdio::null()).stderr(Stdio::null()).status().map_or(false, |s| s.success());
                if ok && fs::metadata(&out).map_or(false, |m| m.len() > 0) {
                    log_line(&format!("screenshot: {} (from the replay buffer)", out.display()));
                    return Ok(out.to_string_lossy().into());
                }
            }
            log_line("screenshot: failed (no portal answer, no recording to take it from)");
            return Err("screenshot failed - is Echo recording?".into());
        }
        // an HDR monitor: the recorder's own frame, already turned into SDR like the clips (hdrshot.rs; the plain
        // grab below came out washed out there, 19 Dec 2026)
        #[cfg(windows)]
        if let Some((w, h, px)) = crate::hdrshot::ask(std::time::Duration::from_millis(1500)) {
            let child = ffmpeg()
                .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "bgra", "-s", &format!("{w}x{h}"), "-i", "-", "-frames:v", "1"])
                .arg(&out).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
            if let Ok(mut c) = child {
                let wrote = c.stdin.take().is_some_and(|mut i| std::io::Write::write_all(&mut i, &px).is_ok());
                if wrote && c.wait().is_ok_and(|st| st.success()) && fs::metadata(&out).is_ok_and(|m| m.len() > 0) {
                    log_line(&format!("screenshot: {} (HDR, from the recorder)", out.display()));
                    return Ok(out.to_string_lossy().into());
                }
                let _ = c.kill();
            }
            log_line("screenshot: HDR frame couldn't be saved - the plain grab is used");
        }
        // desktop duplication (works for borderless/fullscreen games), GDI capture as a fallback. The monitor picked in
        // Settings, as the recorder takes it (17 Dec 2026, bug hunt 2 M2: always output 0 - the other monitor)
        #[allow(unreachable_code)]
        let dda = format!("ddagrab=output_idx={}:draw_mouse=0,hwdownload,format=bgra", dda_output(&cfg.monitor));
        #[allow(unreachable_code)]
        let tries: [Vec<&str>; 2] = [
            vec!["-filter_complex", &dda],
            vec!["-f", "gdigrab", "-draw_mouse", "0", "-i", "desktop"],
        ];
        for args in tries.iter() {
            let ok = ffmpeg()
                .args(["-hide_banner", "-loglevel", "error", "-y"]).args(args)
                .args(["-frames:v", "1"]).arg(&out)
                .stdout(Stdio::null()).stderr(Stdio::null()).status().map_err(err)?.success();
            if ok && fs::metadata(&out).map_or(false, |m| m.len() > 0) {
                log_line(&format!("screenshot: {}", out.display()));
                return Ok(out.to_string_lossy().into());
            }
        }
        Err("screenshot failed".into())
    }

    /// Number of audio tracks in a clip (3 = mix, desktop, mic; 6 adds game, Discord, browsers; 7 also music apps).
    pub fn audio_tracks(&self, clip: &str) -> u32 {
        let out = hidden("ffprobe")
            .args(["-v", "error", "-select_streams", "a", "-show_entries", "stream=index", "-of", "csv=p=0"])
            .arg(clip)
            .output();
        out.map(|o| String::from_utf8_lossy(&o.stdout).lines().filter(|l| !l.trim().is_empty()).count() as u32).unwrap_or(0)
    }

    /// Loudest peak (dB) of each audio track, so the editor can skip silent ones (-99 = silent). Cached.
    pub fn track_levels(&self, clip: &str) -> Vec<f64> {
        let n = self.audio_tracks(clip);
        let stem = PathBuf::from(clip).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let cache = self.thumbs_dir().join(format!("{stem}.levels.json"));
        if let Ok(v) = fs::read_to_string(&cache).map(|s| serde_json::from_str::<Vec<f64>>(&s)) {
            if let Ok(v) = v {
                if v.len() == n as usize && modified(&cache) >= modified(Path::new(clip)) {
                    return v;
                }
            }
        }
        let hs: Vec<_> = (0..n).map(|t| {
            let clip = clip.to_string();
            std::thread::spawn(move || {
                let o = hidden("ffmpeg")
                    .args(["-hide_banner", "-nostats", "-i"]).arg(&clip)
                    .args(["-map", &format!("0:a:{t}"), "-af", "volumedetect", "-vn", "-f", "null", "-"])
                    .output();
                o.ok().and_then(|o| {
                    let e = String::from_utf8_lossy(&o.stderr).to_string();
                    e.lines().find_map(|l| l.split("max_volume:").nth(1).and_then(|x| x.trim().trim_end_matches("dB").trim().parse::<f64>().ok()))
                }).unwrap_or(-99.0)
            })
        }).collect();
        let v: Vec<f64> = hs.into_iter().map(|h| h.join().unwrap_or(-99.0)).collect();
        let _ = fs::create_dir_all(self.thumbs_dir());
        let _ = fs::write(&cache, serde_json::to_string(&v).unwrap_or_default());
        v
    }
}

#[cfg(test)]
mod fps_stats_tests {
    use super::*;

    #[test]
    fn reads_presentmon_csv_with_a_byte_order_mark() {
        // PresentMon 2.4.1 --v1_metrics: BOM + header, then one line per frame (60 fps game, dwm skipped)
        let mut csv = String::from("\u{feff}Application,ProcessID,TimeInSeconds,msBetweenPresents\n");
        for i in 0..1200 {
            csv.push_str(&format!("Game.exe,1,{:.4},16.667\n", i as f64 / 60.0));
            csv.push_str(&format!("dwm.exe,2,{:.4},8.333\n", i as f64 / 60.0));
        }
        let p = std::env::temp_dir().join(format!("echo_fps_test_{}.csv", std::process::id()));
        fs::write(&p, csv).unwrap();
        let r = fps_stats(&p, 2.0, 12.0);
        let _ = fs::remove_file(&p);
        let (app, avg, low, n) = r.expect("the BOM must not hide the Application column");
        assert_eq!(app, "Game.exe");
        assert!((avg - 60.0).abs() < 0.5 && (low - 60.0).abs() < 0.5, "avg {avg} low {low}");
        assert_eq!(n, 600);
    }
}

#[cfg(test)]
mod import_probe_tests {
    use super::*;

    #[test]
    fn one_probe_reads_video_audio_range_and_length() {
        // a Discord clip (9 audio tracks) as ffprobe -of flat prints it; codec_type may come after codec_name
        let flat = "streams.stream.0.codec_name=\"h264\"\nstreams.stream.0.codec_type=\"video\"\nstreams.stream.0.pix_fmt=\"yuv420p\"\n\
                    streams.stream.0.color_range=\"tv\"\nstreams.stream.1.codec_name=\"aac\"\nstreams.stream.1.codec_type=\"audio\"\n\
                    streams.stream.2.codec_name=\"opus\"\nstreams.stream.2.codec_type=\"audio\"\nformat.duration=\"29.880667\"\n";
        let p = parse_import_probe(flat);
        assert_eq!(p, ImportProbe { vc: "h264".into(), ac: "aac".into(), pix_fmt: "yuv420p".into(), range: "tv".into(), dur: 29.880667 });
        // audio first, full range, no length
        let flat = "streams.stream.0.codec_type=\"audio\"\nstreams.stream.0.codec_name=\"mp3\"\nstreams.stream.1.codec_type=\"video\"\n\
                    streams.stream.1.codec_name=\"hevc\"\nstreams.stream.1.pix_fmt=\"yuvj420p\"\nstreams.stream.1.color_range=\"pc\"\nformat.duration=\"N/A\"\n";
        let p = parse_import_probe(flat);
        assert_eq!((p.vc.as_str(), p.ac.as_str(), p.pix_fmt.as_str(), p.range.as_str(), p.dur), ("hevc", "mp3", "yuvj420p", "pc", 0.0));
        // no video: vc empty (import_one says "no video stream")
        assert_eq!(parse_import_probe("streams.stream.0.codec_type=\"audio\"\nstreams.stream.0.codec_name=\"aac\"\n").vc, "");
        assert_eq!(parse_import_probe(""), ImportProbe::default());
    }
}

#[cfg(test)]
mod import_cancel_tests {
    use super::{import_cancelled, IMPORT_GEN, MY_GEN};
    use std::sync::atomic::Ordering;

    /// 16 Dec 2026: Cancel stops the imports started before it (running and waiting); a later import isn't cancelled,
    /// and starting one no longer clears a Cancel meant for another
    #[test]
    fn a_second_import_waits() {
        MY_GEN.with(|g| g.set(IMPORT_GEN.load(Ordering::SeqCst)));
        assert!(!import_cancelled());
        let waiting = std::thread::spawn(|| {
            MY_GEN.with(|g| g.set(IMPORT_GEN.load(Ordering::SeqCst)));
            std::thread::sleep(std::time::Duration::from_millis(100));
            import_cancelled()
        });
        std::thread::sleep(std::time::Duration::from_millis(30));
        IMPORT_GEN.fetch_add(1, Ordering::SeqCst); // Cancel
        assert!(import_cancelled(), "the running one stops");
        assert!(waiting.join().unwrap(), "the waiting one too");
        let later = std::thread::spawn(|| {
            MY_GEN.with(|g| g.set(IMPORT_GEN.load(Ordering::SeqCst)));
            import_cancelled()
        });
        assert!(!later.join().unwrap(), "an import started after the Cancel runs");
    }
}

/// "<base>.png", else "<base> (2).png", "<base> (3).png"...
fn free_shot_name(dir: &Path, base: &str) -> PathBuf {
    let mut p = dir.join(format!("{base}.png"));
    let mut n = 2;
    while p.exists() && n < 1000 {
        p = dir.join(format!("{base} ({n}).png"));
        n += 1;
    }
    p
}

/// ddagrab's output_idx for the monitor picked in Settings (Windows)
#[cfg(windows)]
fn dda_output(monitor: &str) -> u32 {
    crate::gpucap::output_index(monitor)
}
#[cfg(not(windows))]
fn dda_output(_monitor: &str) -> u32 {
    0
}

#[cfg(test)]
mod shot_name_tests {
    #[test]
    fn two_screenshots_in_one_second_both_stay() {
        let d = std::env::temp_dir().join(format!("echo-shotname-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let a = super::free_shot_name(&d, "CS2 2026-12-17 01-00-00");
        assert!(a.ends_with("CS2 2026-12-17 01-00-00.png"));
        std::fs::write(&a, b"x").unwrap();
        assert!(super::free_shot_name(&d, "CS2 2026-12-17 01-00-00").ends_with("CS2 2026-12-17 01-00-00 (2).png"));
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// a montage input's sound for the concat: its first track, or silence of its length when it has none
fn montage_audio(i: usize, silent: bool, len: f64) -> String {
    if silent {
        format!("anullsrc=r=48000:cl=stereo,atrim=duration={:.3}[a{i}];", len.max(0.1))
    } else {
        format!("[{i}:a:0]aresample=48000,aformat=channel_layouts=stereo[a{i}];")
    }
}

#[cfg(test)]
mod montage_tests {
    #[test]
    fn combine_takes_a_silent_clip() {
        assert_eq!(super::montage_audio(1, true, 12.5), "anullsrc=r=48000:cl=stereo,atrim=duration=12.500[a1];");
        assert!(super::montage_audio(0, false, 0.0).starts_with("[0:a:0]"));
    }
}
