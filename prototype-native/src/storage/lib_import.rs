//! Brings every video under another app's folder into the clips folder (Settings > Storage; the originals are never changed).
//! `import_one` is one clip: a second name for the same video where nothing has to be done to it (sharedfile.rs), else a copy with its
//! separate sounds on Echo's seven tracks (importsounds.rs), or a conversion of what Echo can't play (not H.264 / full-range colours)
//! with NVENC -> AMF -> QSV -> libx264. Which name, folder, star and bookmarks it gets: importrun.rs.
//! The dates stay (the library sorts by them), what Echo has already (.thumbs/imported.json) and files that went in the meantime are
//! skipped. Runs on a worker thread with a progress box; Cancel stops after the current file.
use crate::AppWindow;
use slint::ComponentHandle;
use std::collections::HashSet;
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Echo's TV_YUV + TV_TAGS: BT.709 TV range (Discord / players show full range too dark)
const TV_YUV: &str = "scale=out_range=tv:out_color_matrix=bt709,format=yuv420p";
const TV_TAGS: [&str; 8] = ["-color_range", "tv", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709"];

thread_local! {
    static RUNNING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn hidden(p: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(p);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c.stdin(Stdio::null());
    c
}

/// free bytes on the drive of `dir` (0 = unknown)
pub(crate) fn disk_free(dir: &Path) -> u64 {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let w: Vec<u16> = dir.as_os_str().to_string_lossy().encode_utf16().chain([0]).collect();
        let mut free: u64 = 0;
        // SAFETY: the path is NUL-terminated and lives through the call.
        let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
        if ok != 0 {
            return free;
        }
        0
    }
    #[cfg(not(windows))]
    {
        Command::new("df")
            .args(["-B1", "--output=avail"])
            .arg(dir)
            .output()
            .ok()
            .and_then(|o| String::from_utf8_lossy(&o.stdout).lines().nth(1).and_then(|l| l.trim().parse().ok()))
            .unwrap_or(0)
    }
}

fn probe(ff: &Path, src: &Path, args: &[&str]) -> String {
    hidden(&crate::edrender::ffprobe(ff)).args(["-v", "error"]).args(args).arg(src).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default()
}

/// one ffmpeg run, `-progress pipe:1`: tick(seconds done). False = failed or cancelled.
fn run_ff(mut c: Command, tick: &dyn Fn(f64), stop: &AtomicBool) -> bool {
    c.stdout(Stdio::piped()).stderr(Stdio::null());
    let Ok(mut ch) = c.spawn() else { return false };
    if let Some(out) = ch.stdout.take() {
        for l in std::io::BufReader::new(out).lines().map_while(Result::ok) {
            if let Some(us) = l.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<f64>().ok()) {
                tick(us / 1e6);
            }
            if stop.load(Ordering::Relaxed) {
                let _ = ch.kill();
                break;
            }
        }
    }
    ch.wait().is_ok_and(|s| s.success()) && !stop.load(Ordering::Relaxed)
}

/// Echo's import_one: copy (H.264 + AAC/MP3, TV range) or convert into `dir` as `name`, keep the date. `sounds` = what the other
/// app calls the file's separate sounds: they go into Echo's seven tracks (importsounds.rs)
pub fn import_one(ff: &Path, src: &Path, dir: &Path, name: &str, sounds: &[String], prog: &dyn Fn(f64), stop: &AtomicBool) -> Result<PathBuf, String> {
    // 21 Dec 2026: the reason is shown in the result box, so it's one of our own texts (the packs translate it); the
    // system's words go to the log
    std::fs::create_dir_all(dir).map_err(|e| {
        eprintln!("import: couldn't make {}: {e}", dir.display());
        "couldn't make its folder".to_string()
    })?;
    // the caller picked a name nobody has (importrun.rs)
    let out = dir.join(format!("{name}.mp4"));
    let tmp = dir.join(format!("{name}.{}.importing.tmp", std::process::id()));
    let first = |s: String| s.lines().next().unwrap_or("").trim().to_string();
    let vc = first(probe(ff, src, &["-select_streams", "v:0", "-show_entries", "stream=codec_name", "-of", "csv=p=0"]));
    let all = probe(ff, src, &["-select_streams", "a", "-show_entries", "stream=codec_name", "-of", "csv=p=0"]);
    let tracks = all.lines().filter(|l| !l.trim().is_empty()).count();
    let ac = first(all);
    let seven = crate::importsounds::plan(sounds, tracks);
    if vc.is_empty() {
        return Err("no video stream".into());
    }
    let dur = probe(ff, src, &["-show_entries", "format=duration", "-of", "csv=p=0"]).trim().parse::<f64>().unwrap_or(0.0).max(0.1);
    let vinfo = probe(ff, src, &["-select_streams", "v:0", "-show_entries", "stream=pix_fmt,color_range", "-of", "csv=p=0"]);
    // full range (Medal, phones, some OBS setups) -> real TV range. (Echo also samples the picture for untagged full
    // range - the prototype trusts the tags.)
    let full = vinfo.contains("pc") || vinfo.contains("yuvj");
    let copy_ok = vc == "h264" && !full && vinfo.trim().starts_with("yuv420p") && (seven.is_some() || ac.is_empty() || ac == "aac" || ac == "mp3");
    // on the same drive a clip that needs nothing done to it is a second name of the same file: at once, and no room taken
    if copy_ok && seven.is_none() && !stop.load(Ordering::Relaxed) && src.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp4")) {
        match echo_core::recorder::sharedfile::link(src, &out) {
            Ok(()) => {
                eprintln!("import: {} -> {} ({vc}/{ac} x{tracks}, linked)", src.display(), out.display());
                return Ok(out);
            }
            Err(e) => eprintln!("import: no link for {}, copied: {e}", src.display()),
        }
    }
    let (size, free) = (std::fs::metadata(src).map_or(0, |m| m.len()), disk_free(dir));
    if free > 0 && size + SPARE > free {
        return Err(NO_ROOM.into());
    }
    let vf = if full { "scale=in_range=pc:out_range=tv:out_color_matrix=bt709,format=yuv420p" } else { TV_YUV };
    let tick = |t: f64| prog(t / dur);
    // `video` = how the picture goes in, `seven` = Echo's seven tracks made from the file's sounds
    let run = |video: &[&str], seven: Option<&crate::importsounds::Plan>| -> bool {
        if stop.load(Ordering::Relaxed) || crate::edrender::skip_enc(video) {
            return false;
        }
        let mut c = hidden(ff);
        c.args(["-hide_banner", "-loglevel", "error", "-y", "-i"]).arg(src);
        let copy = video.contains(&"copy");
        match seven {
            Some(p) => c.args(crate::importsounds::args(p)),
            None if copy => c.args(["-map", "0:v:0", "-map", "0:a?", "-c:a", "copy"]),
            None => c.args(["-map", "0:v:0", "-map", "0:a?", "-c:a", "aac", "-b:a", "192k", "-ac", "2"]),
        };
        c.args(video);
        if !copy {
            c.args(["-vf", vf]).args(TV_TAGS);
        }
        c.args(["-progress", "pipe:1", "-nostats", "-movflags", "+faststart", "-f", "mp4"]).arg(&tmp);
        run_ff(c, &tick, stop) && std::fs::metadata(&tmp).is_ok_and(|m| m.len() > 0)
    };
    let tries: [&[&str]; 5] = [
        if copy_ok { &["-c:v", "copy"] } else { &[] },
        &["-c:v", "h264_nvenc", "-preset", "p5", "-rc", "vbr", "-cq", "22", "-b:v", "0"],
        &["-c:v", "h264_amf", "-frame_skipping", "0", "-quality", "quality", "-rc", "qvbr", "-qvbr_quality_level", "22"],
        &["-c:v", "h264_qsv", "-global_quality", "22"],
        &["-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p"],
    ];
    let mut done = false;
    // the separate sounds are worth one try in each way; if they are the trouble, the clip still comes in with its sounds as they are
    for plan in [seven.as_ref(), None].into_iter().take(if seven.is_some() { 2 } else { 1 }) {
        for t in tries.iter().filter(|t| !t.is_empty()) {
            if done || stop.load(Ordering::Relaxed) {
                break;
            }
            done = run(t, plan);
        }
    }
    if done && std::fs::rename(&tmp, &out).is_ok() {
        // the date it was recorded, not the import time
        if let (Ok(t), Ok(f)) = (std::fs::metadata(src).and_then(|m| m.modified()), std::fs::File::options().write(true).open(&out)) {
            let _ = f.set_modified(t);
        }
        eprintln!("import: {} -> {} ({vc}/{ac} x{tracks}{}{}{})", src.display(), out.display(), if seven.is_some() { ", seven tracks" } else { "" }, if copy_ok { ", copied" } else { "" }, if full { ", full range -> tv" } else { "" });
        Ok(out)
    } else {
        let _ = std::fs::remove_file(&tmp);
        Err(if stop.load(Ordering::Relaxed) { "cancelled".into() } else { "could not convert".into() })
    }
}

/// stays free on the clips drive, for the recorder
const SPARE: u64 = 5_000_000_000;
const NO_ROOM: &str = "not enough space on the clips drive";

enum Msg {
    Prog(f32, String),
    /// (imported, skipped, (file name, reason) of each file that failed, stars and tags that came along)
    Done(usize, usize, Vec<(String, String)>, Vec<crate::importrun::Brought>),
    /// not enough room on the clips drive: the whole text to show
    NoRoom(String),
}

/// the result box: (title, text). 21 Dec 2026: each one is a whole sentence the packs have, with only numbers, file
/// names and our own reasons filled in - "name: reason" matched no pack text and stayed English.
fn result_text(ok: usize, skipped: usize, bad: &[(String, String)], cancelled: bool) -> (String, String) {
    let title = if cancelled {
        if ok > 0 { format!("Import cancelled. {ok} added.") } else { "Import cancelled".to_string() }
    } else if ok == 1 {
        "Imported 1 clip".to_string()
    } else if ok > 0 {
        format!("Imported {ok} clips")
    } else if !bad.is_empty() {
        "Nothing imported".to_string()
    } else if skipped > 0 {
        "Nothing new to import".to_string()
    } else {
        "No videos in that folder".to_string()
    };
    // the reason before the name when there are several: a file name can hold any text, so it goes last
    let text = match bad {
        [] if skipped > 0 && ok > 0 => {
            if skipped == 1 {
                "1 clip was already in Echo".to_string()
            } else {
                format!("{skipped} were already in Echo")
            }
        }
        [] => String::new(),
        [(name, why)] => format!("{name} couldn't be imported ({why})"),
        [(name, why), ..] => format!("{} files couldn't be imported - {why}: {name}", bad.len()),
    };
    (title, text)
}

/// "Upload automatically" is on and there is a cloud to upload to
fn favourites_go_up() -> bool {
    crate::rec_core::rec().is_some_and(|r| {
        let c = r.settings();
        c.cloud_upload != "off" && !c.cloud_accounts.is_empty()
    })
}

/// start importing everything under `root` (Settings > "Import" on an app line, or "Choose folder…")
pub fn start(a: &AppWindow, root: PathBuf, only: crate::importplaces::Only, clips: PathBuf) {
    if RUNNING.with(|r| r.get()) {
        crate::toast(a, "An import is already running");
        return;
    }
    let Some(ff) = crate::sheets::ffmpeg() else {
        crate::toast(a, "Importing needs ffmpeg. Start Echo once to download it.");
        return;
    };
    let root = crate::import::import_root(&root);
    if !root.is_dir() {
        crate::toast(a, "That folder isn't there");
        return;
    }
    if !crate::import::allowed(&root, only, &clips) {
        crate::toast(a, "That's your clips folder, or a folder that contains it. Pick the other app's folder.");
        return;
    }
    RUNNING.with(|r| r.set(true));
    let id = crate::prog_box("Importing clips…");
    let stop = Arc::new(AtomicBool::new(false));
    {
        let stop = stop.clone();
        crate::prog_btn(id, "Cancel", move || stop.store(true, Ordering::Relaxed));
    }
    // game folders: settings.json game_folders (default on) + folder_alias (Echo's game_folder)
    let s = crate::library::echo_settings();
    let game_folders = s.as_ref().and_then(|v| v.get("game_folders")).and_then(|v| v.as_bool()).unwrap_or(true);
    let alias: Vec<(String, String)> = s
        .as_ref()
        .and_then(|v| v.get("folder_alias"))
        .and_then(|v| v.as_object())
        .map(|m| m.iter().filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string()))).collect())
        .unwrap_or_default();
    let (tx, rx) = std::sync::mpsc::channel::<Msg>();
    let cancelled = stop.clone(); // the result box says when Cancel ended it
    std::thread::spawn(move || {
        let thumbs = clips.join(".thumbs");
        let mut files: Vec<PathBuf> = crate::import::videos(&root, only, &clips).into_iter().map(|(f, _)| f).collect();
        files.sort_by_key(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok());
        let list = thumbs.join("imported.json");
        let mut seen: HashSet<String> = std::fs::read_to_string(&list).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let key = |f: &Path| format!("{}|{}", f.to_string_lossy().to_lowercase(), std::fs::metadata(f).map(|m| m.len()).unwrap_or(0));
        let (mut ok, mut skipped, mut bad) = (0usize, 0usize, Vec::<(String, String)>::new());
        let need: u64 = files.iter().filter(|f| !seen.contains(&key(f))).filter_map(|f| std::fs::metadata(f).ok()).map(|m| m.len()).sum();
        let free = disk_free(&clips);
        // on the same drive most clips are linked and need no room; the ones that are converted ask for theirs one by one (import_one)
        let _ = std::fs::create_dir_all(&thumbs);
        let links = files.iter().find(|f| f.is_file()).is_some_and(|f| {
            let (to, _) = (thumbs.join("import-link.tmp"), std::fs::remove_file(thumbs.join("import-link.tmp")));
            std::fs::hard_link(f, &to).is_ok() && std::fs::remove_file(&to).is_ok()
        });
        if !links && free > 0 && need + SPARE > free {
            let gb = |b: u64| b as f64 / 1e9;
            let _ = tx.send(Msg::NoRoom(format!("Not enough space. These clips need {:.0} GB but only {:.0} GB is free on the clips drive. Free up space or pick a clips folder on a bigger drive (Settings > Storage).", gb(need), gb(free))));
            return;
        }
        let total = files.len();
        let appdata = std::env::var("APPDATA").map(PathBuf::from).unwrap_or_default();
        let known = crate::importmedal::read(&appdata, &root, &std::env::temp_dir());
        if known.len() > 0 {
            eprintln!("import: Medal's list knows {} clips", known.len());
        }
        let taken = crate::importrun::names(&clips);
        let mut brought = vec![];
        let mut run = crate::importrun::Run { ff, root: root.clone(), clips: clips.clone(), game_folders, alias, list: known, taken };
        for (i, f) in files.iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let name = f.file_name().unwrap_or_default().to_string_lossy().to_string();
            // deleted in the other app since the list was made: skipped, not an error
            if !f.is_file() {
                skipped += 1;
                continue;
            }
            let k = key(f);
            if seen.contains(&k) {
                skipped += 1;
                continue;
            }
            let txp = tx.clone();
            let label = format!("{} of {total} · {name}", i + 1);
            let each = move |frac: f64| {
                let _ = txp.send(Msg::Prog(((i as f64 + frac.clamp(0.0, 1.0)) / total.max(1) as f64) as f32, label.clone()));
            };
            each(0.0);
            match run.bring(f, &each, &stop) {
                Ok(b) => {
                    brought.extend(b);
                    ok += 1;
                    seen.insert(k);
                    if ok % 10 == 0 {
                        let _ = std::fs::create_dir_all(&thumbs);
                        let _ = std::fs::write(&list, serde_json::to_string(&seen).unwrap_or_default());
                    }
                }
                Err(e) if e == "cancelled" => break,
                Err(e) if e == NO_ROOM => {
                    bad.push((name, e));
                    break; // the next one won't fit either
                }
                Err(e) => bad.push((name, e)),
            }
        }
        let _ = std::fs::create_dir_all(&thumbs);
        let _ = std::fs::write(&list, serde_json::to_string(&seen).unwrap_or_default());
        eprintln!("import: {total} from {} ({ok} new, {skipped} already there or gone, {} failed)", root.display(), bad.len());
        let _ = tx.send(Msg::Done(ok, skipped, bad, brought));
    });
    // progress back on the UI thread
    let w = a.as_weak();
    let t = Rc::new(slint::Timer::default());
    let t2 = t.clone();
    t.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(120), move || {
        let _keep = &t2;
        while let Ok(m) = rx.try_recv() {
            let (ok, title, text, failed) = match m {
                Msg::Prog(p, text) => {
                    crate::prog_set(id, None, Some(&text), Some(p * 100.0)); // the box wants 0-100
                    continue;
                }
                Msg::NoRoom(text) => (0, "Nothing imported".to_string(), text, true),
                Msg::Done(ok, skipped, bad, brought) => {
                    let (title, mut text) = result_text(ok, skipped, &bad, cancelled.load(Ordering::Relaxed));
                    let stars = !favourites_go_up();
                    if let Some(l) = crate::LIB.with(|l| l.borrow().clone()) {
                        crate::importrun::note_down(&l, &brought, stars);
                    }
                    if !stars && text.is_empty() && brought.iter().any(|b| b.favourite) {
                        text = "Favourites from Medal weren't marked, because Echo uploads your favourites by itself.".to_string();
                    }
                    (ok, title, text, !bad.is_empty())
                }
            };
            RUNNING.with(|r| r.set(false));
            crate::prog_set(id, Some(&title), Some(&text), Some(if ok > 0 { 100.0 } else { -1.0 }));
            let kind = if failed { crate::notes::Kind::Err } else if ok > 0 { crate::notes::Kind::Done } else { crate::notes::Kind::Info };
            crate::prog_end(id, if failed { 9000 } else { 4000 }, kind);
            if let Some(a) = w.upgrade() {
                // the library picks the new files up (sync_disk); the Settings lines re-count
                let _ = &a;
                crate::UI_SYNC.with(|f| {
                    if let Some(f) = f.borrow().as_ref() {
                        f(true)
                    }
                });
            }
            t2.stop();
            return;
        }
    });
}

use std::rc::Rc;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_texts_are_whole_pack_sentences() {
        let bad = |n: usize| (0..n).map(|i| (format!("Clip ({i}).mp4"), "could not convert".to_string())).collect::<Vec<_>>();
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(result_text(3, 1, &[], false), pair("Imported 3 clips", "1 clip was already in Echo"));
        assert_eq!(result_text(1, 2, &[], false), pair("Imported 1 clip", "2 were already in Echo"));
        assert_eq!(result_text(0, 0, &bad(1), false), pair("Nothing imported", "Clip (0).mp4 couldn't be imported (could not convert)"));
        assert_eq!(result_text(2, 0, &bad(3), false), pair("Imported 2 clips", "3 files couldn't be imported - could not convert: Clip (0).mp4"));
        assert_eq!(result_text(0, 4, &[], false), pair("Nothing new to import", ""));
        assert_eq!(result_text(0, 0, &[], false), pair("No videos in that folder", ""));
        // Cancel used to end on "No videos in that folder"
        assert_eq!(result_text(0, 0, &[], true).0, "Import cancelled");
        assert_eq!(result_text(2, 0, &[], true).0, "Import cancelled. 2 added.");
    }
}
