//! Copy for Discord (Echo's copySized / shrink_clip / copy_to_clipboard). Copy ▾ sizes: Full size (the file
//! itself) or Discord Free / Nitro Basic / Nitro / Custom (settings.json discord_<k>_mb): a clip bigger than the size
//! is re-encoded to fit (BT.709 TV range + tags = the "too dark in Discord" fix, only the first audio track), cached
//! in <clips>/.thumbs/discord/<MB>/ like Echo, then the FILE goes on the clipboard (Windows CF_HDROP through user32 /
//! kernel32 loaded at run time ⚠ untested; Linux wl-copy / xclip text/uri-list) - paste it into Discord.
use crate::{community, prog_box, prog_done, prog_set, toast, AppWindow};
use slint::ComponentHandle;
use std::path::{Path, PathBuf};
#[cfg(not(windows))]
use std::process::Stdio;

/// MB for a Copy size key ("full" / unknown = 0 = the original file); `key` "" = the Copy button's own size
/// (settings copy_default). one read of settings.json for both.
fn size_mb(key: &str) -> f64 {
    let st = crate::library::echo_settings().unwrap_or_default();
    let def = default_in(&st);
    mb_in(&st, if key.is_empty() { &def } else { key })
}

fn mb_in(st: &serde_json::Value, key: &str) -> f64 {
    if key == "full" || key.is_empty() {
        return 0.0;
    }
    let d = match key { "free" => 20.0, "basic" => 50.0, "nitro" => 1000.0, "custom" => 100.0, _ => 0.0 };
    st.get(format!("discord_{key}_mb")).and_then(|v| v.as_f64()).unwrap_or(d)
}

/// the Copy button's own size (settings copy_default)
fn default_in(st: &serde_json::Value) -> String {
    st.get("copy_default").and_then(|v| v.as_str()).unwrap_or("full").to_string()
}

/// Echo's fmtMb: a Copy size target, whole MB / GB ("20 MB", "1 GB")
fn fmt_mb(mb: f64) -> String {
    if mb >= 1000.0 { format!("{} GB", mb / 1000.0) } else { format!("{mb} MB") }
}

thread_local! {
    /// clips being copied right now (Echo's `sizing`: a 2nd start used to fight the 1st one). A rename waits for them (clip_work.rs)
    static SIZING: std::cell::RefCell<std::collections::HashMap<PathBuf, crate::clip_work::Work>> = Default::default();
}

fn sizing_end(p: &Path) {
    SIZING.with(|s| s.borrow_mut().remove(p));
}

/// what a Copy click turned out to need (decided on a worker: size, AV1 probe, clipboard)
enum Step {
    /// the clip fits: it's on the clipboard (or the error)
    Done(Result<String, String>),
    /// fits, but AV1: an H.264 copy first (Echo's shareable)
    Av1,
    /// too big: make it smaller
    Shrink,
}

/// Copy ▾ / the Copy button: `key` "" = the default size. Runs the shrink on a worker thread with a progress box.
/// the size check, the AV1 ffprobe and the clipboard run on a worker too.
pub fn copy_clip_ui(a: &AppWindow, path: PathBuf, thumbs: PathBuf, key: &str) {
    let place = crate::clip_work::Place::of(&path);
    if crate::clip_work::moving(&place.rel()) {
        let key = key.to_string();
        return crate::cloud::when_free(a, vec![place.rel()], "", move |a| copy_clip_ui(a, place.now().unwrap_or(path), thumbs, &key));
    }
    if SIZING.with(|s| s.borrow().contains_key(&path)) {
        toast(a, "This clip is already being copied - one moment");
        return;
    }
    let mb = size_mb(key);
    SIZING.with(|s| s.borrow_mut().insert(path.clone(), place.hold()));
    let av1_known = crate::lib_cards::av1_known(&path);
    let (w, p2) = (a.as_weak(), path.clone());
    crate::lib_net::bg(
        move || {
            let size = std::fs::metadata(&p2).map(|m| m.len()).unwrap_or(0);
            if mb > 0.0 && size as f64 > mb * 1e6 {
                return (Step::Shrink, None);
            }
            // audit (9 Nov): Echo's copy_clip copies rec.shareable(): an AV1 clip (shrunk old clips) becomes an H.264
            // copy first, so it plays in Discord - this copied the AV1 file as it was
            let probed = match av1_known {
                Some(_) => None,
                None if crate::rec_core::rec().is_some() => Some(echo_core::recorder::is_av1(&p2.to_string_lossy())),
                None => None,
            };
            if crate::rec_core::rec().is_some() && (av1_known.or(probed) == Some(true)) {
                return (Step::Av1, probed);
            }
            let r = clipboard_file(&p2).map(|_| if mb > 0.0 { format!(" ({})", crate::library::fmt_size(size)) } else { String::new() });
            (Step::Done(r), probed)
        },
        move |(step, probed)| {
            if let Some(is) = probed {
                crate::lib_cards::av1_note(&path, is);
            }
            let Some(a) = w.upgrade() else {
                sizing_end(&path);
                return;
            };
            match step {
                Step::Done(r) => {
                    sizing_end(&path);
                    match r {
                        Ok(sz) => toast(&a, format!("Copied{sz} - paste it into Discord or anywhere")),
                        Err(e) => toast(&a, e),
                    }
                }
                Step::Av1 => copy_av1(&a, path, mb),
                Step::Shrink => copy_shrunk(&a, path, thumbs, mb),
            }
        },
    );
}

/// the clip fits but is AV1: Echo's shareable() makes an H.264 copy, that goes on the clipboard. With a size (`mb`
/// > 0) an H.264 copy over it is shrunk to the size first (11 Nov 2026: a 7.8 MB AV1 clip came out as a 31.8 MB
/// H.264 copy for a 10 MB limit - Discord refuses it)
fn copy_av1(a: &AppWindow, path: PathBuf, mb: f64) {
    let Some(r) = crate::rec_core::rec() else {
        sizing_end(&path);
        return;
    };
    let pb = prog_box("Making it play in Discord…");
    prog_set(pb, None, None, Some(-1.0));
    let w = a.as_weak();
    let src = path.to_string_lossy().to_string();
    crate::lib_net::bg(
        move || {
            let prog = move |f: f64| {
                let _ = slint::invoke_from_event_loop(move || prog_set(pb, None, Some(&format!("{:.0}%", f * 100.0)), Some((f * 100.0) as f32)));
            };
            r.shareable_with(&src, &prog, &|| false)
                .and_then(|p| {
                    let big = std::fs::metadata(&p).map_or(0, |m| m.len()) as f64 > mb * 1e6;
                    if mb > 0.0 && big { r.shrink_clip(&p, mb, &prog) } else { Ok(p) }
                })
                .and_then(|p| {
                    let shapes = crate::sheets::ffmpeg().map(|ff| (shape(&ff, Path::new(&src)), shape(&ff, Path::new(&p)))).unwrap_or_default();
                    clipboard_file(Path::new(&p)).map(|_| (std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0), shapes))
                })
        },
        move |res| {
            sizing_end(&path);
            prog_done(pb, 300);
            let Some(a) = w.upgrade() else { return };
            match res {
                Ok((sz, (s, o))) => toast(&a, crate::copynote::copied_text(&crate::library::fmt_size(sz), mb, s, o)),
                Err(e) => toast(&a, e),
            }
        },
    );
}

/// (height, fps) of a clip's picture, for the "Copied" message (0 = can't tell)
fn shape(ff: &Path, p: &Path) -> (u32, u32) {
    (crate::edrender::probe(ff, p).1, crate::edrender::probe_fps(ff, p))
}

/// too big for the size: Echo's shrink_clip on a worker with a progress box
fn copy_shrunk(a: &AppWindow, path: PathBuf, thumbs: PathBuf, mb: f64) {
    let Some(ff) = crate::sheets::ffmpeg() else {
        sizing_end(&path);
        toast(a, "Making it smaller needs ffmpeg (Echo's copy wasn't found)");
        return;
    };
    let pb = prog_box(&format!("Shrinking to fit {}…", fmt_mb(mb)));
    prog_set(pb, None, None, Some(0.0));
    let w = a.as_weak();
    std::thread::spawn(move || {
        let prog = move |f: f64| {
            let _ = slint::invoke_from_event_loop(move || prog_set(pb, None, Some(&format!("{:.0}%", f * 100.0)), Some((f * 100.0) as f32)));
        };
        // 9 Nov: Echo's OWN shrink_clip - it adds the Echo watermark (Settings > Watermark) like the old app;
        // the copy below never did. Same cache folder (.thumbs/discord/<MB>), same sizes / encoders / 3 tries.
        let r = match crate::rec_core::rec() {
            Some(rec) => rec.shrink_clip(&path.to_string_lossy(), mb, &prog).map(PathBuf::from),
            None => shrink(&ff, &path, &thumbs, mb, &prog),
        }
        .and_then(|out| clipboard_file(&out).map(|_| (std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0), shape(&ff, &path), shape(&ff, &out))));
        let _ = slint::invoke_from_event_loop(move || {
            sizing_end(&path);
            prog_done(pb, 400);
            let Some(a) = w.upgrade() else { return };
            match r {
                Ok((sz, src, out)) => toast(&a, crate::copynote::copied_text(&crate::library::fmt_size(sz), mb, src, out)),
                Err(e) => toast(&a, e),
            }
        });
    });
}

/// Echo's shrink_clip without the recorder: the same size fitting (echo-core's fit_to_size: aim at 95 %, measure,
/// redo when over or far under), no watermark
pub fn shrink(ff: &Path, src: &Path, thumbs: &Path, target_mb: f64, progress: &dyn Fn(f64)) -> Result<PathBuf, String> {
    use echo_core::recorder::{fit_to_size, probe_len, FIT_ENCS, FIT_REUSE};
    let limit = (target_mb * 1_000_000.0) as u64;
    let src_meta = std::fs::metadata(src).map_err(|e| e.to_string())?;
    let name = src.file_name().ok_or("bad clip path")?.to_owned();
    let dir = thumbs.join("discord").join(format!("{}", target_mb.round() as u64));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out = dir.join(&name);
    // 11 Nov 2026: cached by file name only - a clip with the same name in another folder got this one's copy;
    // reuse only a copy made from this exact file (echo-core shrink_clip's .sig)
    // the Copy menu's Resolution / Frame rate caps; a copy made with other caps is made again
    let fit = crate::library::echo_settings().map(|st| echo_core::recorder::fitshape::Fit::from_json(&st)).unwrap_or_default();
    let sig = echo_core::recorder::fitshape::sig_with(echo_core::recorder::shrink_sig(src, &src_meta), fit);
    let sig_file = PathBuf::from(format!("{}.sig", out.to_string_lossy()));
    // made earlier (newer than the clip, BT.709-tagged, not far under the size, from this file): reuse
    if let (Ok(m), Ok(sm)) = (std::fs::metadata(&out), src_meta.modified()) {
        let colours_ok = crate::edrender::hidden_cmd(&crate::edrender::ffprobe(ff)).args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=color_space", "-of", "csv=p=0"])
            .arg(&out).output().map_or(false, |o| String::from_utf8_lossy(&o.stdout).trim() == "bt709");
        let same_src = std::fs::read_to_string(&sig_file).map_or(false, |s| s.trim() == sig);
        if m.len() > 0 && m.len() <= limit && m.len() as f64 >= limit as f64 * FIT_REUSE && m.modified().map_or(false, |t| t >= sm) && colours_ok && same_src {
            return Ok(out);
        }
    }
    let _ = std::fs::remove_file(&sig_file);
    let dur = probe_len(src).or_else(|| crate::pl_media::duration(ff, src)).ok_or("could not read the clip length")?;
    let (_, h, audio, _) = crate::edrender::probe(ff, src);
    let mk = || crate::edrender::long_cmd(ff);
    fit_to_size(&mk, src, &echo_core::recorder::shrink_tmp(&out), &out, limit, dur, h.max(2), audio, &FIT_ENCS, &|_| None, fit, progress).map_err(|e| {
        let mut c = e.chars();
        c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
    })?;
    let _ = std::fs::write(&sig_file, &sig);
    Ok(out)
}

/// a chip click ("res" / "fps", the number) -> the settings key and its value; anything else is ignored
fn fit_key(k: &str, v: i32) -> Option<(&'static str, u32)> {
    let fit = echo_core::recorder::fitshape::Fit::new(v.max(0) as u32, v.max(0) as u32);
    match k {
        "res" if v == 0 || fit.res != 0 => Some(("fit_res", fit.res)),
        "fps" if v == 0 || fit.fps != 0 => Some(("fit_fps", fit.fps)),
        _ => None,
    }
}

/// canonicalize's long form back to the one Explorer pastes: \\?\C:\x -> C:\x, and a network share's
/// \\?\UNC\server\share -> \\server\share (cutting only \\?\ left "UNC\server\...", and paste did nothing while
/// Echo said "Copied" - 16 Dec 2026, bug hunt L10)
#[cfg_attr(not(windows), allow(dead_code))]
fn plain_path(s: &str) -> String {
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else {
        s.strip_prefix(r"\\?\").unwrap_or(s).to_string()
    }
}

/// the file itself on the clipboard (paste into Discord / Explorer)
pub fn clipboard_file(p: &Path) -> Result<(), String> {
    let abs = std::fs::canonicalize(p).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        let s = plain_path(&abs.to_string_lossy());
        // ECHO_CLIP_OUT=<file>: test hook - writes the path instead of using the clipboard (a test copy on Windows
        // put its files on the real clipboard, 11 Nov 2026)
        if let Ok(f) = std::env::var("ECHO_CLIP_OUT") {
            return std::fs::write(f, &s).map_err(|e| e.to_string());
        }
        if win::clipboard_files(&[&s]) { Ok(()) } else { Err("Couldn't copy - another app is holding the clipboard".into()) }
    }
    #[cfg(not(windows))]
    {
        let uri: String = abs.to_string_lossy().bytes().map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        }).collect();
        let data = format!("file://{uri}\r\n");
        // ECHO_CLIP_OUT=<file>: test hook - writes what would go on the clipboard
        if let Ok(f) = std::env::var("ECHO_CLIP_OUT") {
            return std::fs::write(f, data).map_err(|e| e.to_string());
        }
        let run = |prog: &str, args: &[&str]| -> bool {
            use std::io::Write;
            let Ok(mut c) = std::process::Command::new(prog).args(args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return false };
            if let Some(mut i) = c.stdin.take() {
                let _ = i.write_all(data.as_bytes());
            }
            c.wait().is_ok_and(|s| s.success())
        };
        if run("wl-copy", &["--type", "text/uri-list"]) || run("xclip", &["-selection", "clipboard", "-t", "text/uri-list"]) {
            Ok(())
        } else if echo_core::linuxutil::clip_files(std::slice::from_ref(&abs)).is_ok() {
            // 16 Dec 2026: the Flatpak on X11 has neither tool ("Copy failed - install wl-clipboard" on Copy for Discord)
            Ok(())
        } else {
            Err(format!("Copy failed - install wl-clipboard ({})", echo_core::linuxutil::install_cmd("wl-clipboard")))
        }
    }
}

#[cfg(windows)]
mod win {
    //! Echo's winutil::clipboard_files without the windows crate: user32 / kernel32 at run time. ⚠ untested
    use std::ffi::c_void;
    type Hwnd = isize;

    pub fn clipboard_files(paths: &[&str]) -> bool {
        // DROPFILES (20 bytes: list offset, pt, fNC, fWide = 1) + NUL-separated UTF-16 paths + an extra NUL
        let mut d: Vec<u8> = vec![];
        d.extend(20u32.to_le_bytes());
        d.extend(0i32.to_le_bytes());
        d.extend(0i32.to_le_bytes());
        d.extend(0u32.to_le_bytes());
        d.extend(1u32.to_le_bytes());
        for p in paths {
            for c in p.encode_utf16().chain(std::iter::once(0)) {
                d.extend(c.to_le_bytes());
            }
        }
        d.extend(0u16.to_le_bytes());
        // SAFETY: functions loaded from user32 / kernel32 with their documented signatures; the libraries stay loaded through every call, each global block is locked and unlocked once, and the clipboard is closed once.
        unsafe {
            let (Ok(u), Ok(k)) = (libloading::Library::new("user32.dll"), libloading::Library::new("kernel32.dll")) else { return false };
            let (Ok(open), Ok(empty), Ok(set), Ok(close), Ok(reg), Ok(galloc), Ok(glock), Ok(gunlock)) = (
                u.get::<unsafe extern "system" fn(Hwnd) -> i32>(b"OpenClipboard\0"),
                u.get::<unsafe extern "system" fn() -> i32>(b"EmptyClipboard\0"),
                u.get::<unsafe extern "system" fn(u32, *mut c_void) -> *mut c_void>(b"SetClipboardData\0"),
                u.get::<unsafe extern "system" fn() -> i32>(b"CloseClipboard\0"),
                u.get::<unsafe extern "system" fn(*const u16) -> u32>(b"RegisterClipboardFormatW\0"),
                k.get::<unsafe extern "system" fn(u32, usize) -> *mut c_void>(b"GlobalAlloc\0"),
                k.get::<unsafe extern "system" fn(*mut c_void) -> *mut c_void>(b"GlobalLock\0"),
                k.get::<unsafe extern "system" fn(*mut c_void) -> i32>(b"GlobalUnlock\0"),
            ) else { return false };
            let name: Vec<u16> = "Preferred DropEffect".encode_utf16().chain(std::iter::once(0)).collect();
            let effect = reg(name.as_ptr());
            let mut opened = false;
            for _ in 0..10 {
                if open(0) != 0 {
                    opened = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            if !opened {
                return false;
            }
            empty();
            let mut ok = true;
            for (fmt, data) in [(15u32, d), (effect, 1u32.to_le_bytes().to_vec())] {
                let h = galloc(0x0002, data.len()); // GMEM_MOVEABLE
                let p = if h.is_null() { std::ptr::null_mut() } else { glock(h) as *mut u8 };
                if p.is_null() {
                    ok = false;
                    continue;
                }
                std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
                gunlock(h);
                ok &= !set(fmt, h).is_null();
            }
            close();
            ok
        }
    }
}

/// the Copy menus' sizes ("20 MB", "1 GB") and the default badge from Echo's settings.
pub fn fill_menu(a: &AppWindow) {
    let c = a.global::<crate::CopyCfg>();
    let st = crate::library::echo_settings().unwrap_or_default(); // read once, not 9 times
    let size_mb = |k: &str| mb_in(&st, k);
    let f = |k: &str| {
        let mb = size_mb(k);
        if mb >= 1000.0 { format!("{} GB", (mb / 1000.0 * 10.0).round() / 10.0) } else { format!("{mb:.0} MB") }
    };
    c.set_def(default_in(&st).into());
    c.set_free(f("free").into());
    c.set_basic(f("basic").into());
    c.set_nitro(f("nitro").into());
    // the numbers too, for the "· fits" hints and the Custom box
    c.set_free_mb(size_mb("free") as f32);
    c.set_basic_mb(size_mb("basic") as f32);
    c.set_nitro_mb(size_mb("nitro") as f32);
    c.set_custom_mb(size_mb("custom") as f32);
    let fit = echo_core::recorder::fitshape::Fit::from_json(&st);
    c.set_fit_res(fit.res as i32);
    c.set_fit_fps(fit.fps as i32);
}
/// Right-click a size = the Copy button's default (Echo's copy_default), once at start.
pub fn wire(a: &AppWindow) {
    fill_menu(a);
    let w = a.as_weak();
    a.global::<crate::CopyCfg>().on_set_default(move |k| {
        let Some(a) = w.upgrade() else { return };
        let mut st = crate::settings::Store::load();
        match st.write(&[("copy_default", serde_json::Value::String(k.to_string()))]) {
            Ok(()) => {
                fill_menu(&a);
                let name = match k.as_str() { "free" => "Discord Free", "basic" => "Nitro Basic", "nitro" => "Nitro", "custom" => "Custom", _ => "Full size" };
                toast(&a, format!("Copy button now copies: {name}"));
            }
            Err(e) => toast(&a, e),
        }
    });
    // the clip's size from its "22.7 MB" / "1.20 GB" text (library::fmt_size), for the "· fits" hints
    a.global::<crate::CopyCfg>().on_mb_of(|t| {
        let mut it = t.split_whitespace();
        let n = it.next().and_then(|x| x.parse::<f32>().ok()).unwrap_or(-1.0);
        match it.next() {
            Some("GB") => n * 1000.0,
            Some("KB") => n / 1000.0,
            _ => n,
        }
    });
    // the Resolution / Frame rate chips (copyfit.slint): shown at once, saved to fit_res / fit_fps
    let w = a.as_weak();
    a.global::<crate::CopyCfg>().on_set_fit(move |k, v| {
        let Some(a) = w.upgrade() else { return };
        let Some((key, v)) = fit_key(&k, v) else { return };
        let c = a.global::<crate::CopyCfg>();
        if key == "fit_res" { c.set_fit_res(v as i32) } else { c.set_fit_fps(v as i32) }
        if let Err(e) = crate::settings::Store::load().write(&[(key, serde_json::json!(v))]) {
            toast(&a, e);
        }
    });
    // Echo's Custom box: a whole number of MB, at least 1, saved to discord_custom_mb (Enter = copy, done by the menu)
    let w = a.as_weak();
    a.global::<crate::CopyCfg>().on_set_custom(move |t| {
        let Some(a) = w.upgrade() else { return };
        // finite and under 100 GB (an "inf" here made settings.json unreadable for the recorder - bug hunt 2 F1)
        let v = t.trim().replace(',', ".").parse::<f64>().ok().filter(|n| n.is_finite()).unwrap_or(0.0).round().clamp(1.0, 100_000.0);
        if (v - size_mb("custom")).abs() < 0.5 {
            return;
        }
        let mut st = crate::settings::Store::load();
        match st.write(&[("discord_custom_mb", serde_json::json!(v))]) {
            Ok(()) => fill_menu(&a),
            Err(e) => toast(&a, e),
        }
    });
}

// ---------- before a share link (link_gate.rs decides) ----------
/// runs `go` when a link can be made now; otherwise a box first (or only the box). `clip` waits for the sign-in
pub fn link_gate(a: &AppWindow, clip: PathBuf, go: impl FnOnce(&AppWindow) + 'static) {
    let providers: Vec<String> = crate::rec_core::rec().map(|r| r.settings().cloud_accounts.into_iter().map(|x| x.provider).collect()).unwrap_or_default();
    match crate::link_gate::decide(&providers, !crate::lib_fx::ui_get("ownlink_ok").is_null()) {
        crate::link_gate::Gate::Go => go(a),
        crate::link_gate::Gate::NoCloud => crate::ask(a, "Sign in to make share links", "Share links need Echo Cloud or a cloud of your own, and you aren't signed in to either. Echo Cloud is free.", &[("Cancel", "", ""), ("Sign in", "in", "primary")], None, "in", move |a, v, _| {
            if v == "in" {
                crate::link_gate::remember(clip);
                crate::cloud::open_settings(a)
            }
        }),
        crate::link_gate::Gate::OwnFirst(p) => {
            let name = crate::cloud::provider_name(&p);
            let msg = format!("You aren't signed in to Echo Cloud, so this will be a {name} share link. It opens on {name}'s page instead of playing in Discord, and it has no view count. Echo Cloud links play right in Discord, and Echo Cloud is free.");
            crate::ask(a, &format!("Share with {name}?"), &msg, &[("Cancel", "", ""), ("Sign in to Echo Cloud", "in", ""), ("Make the link", "ok", "primary")], None, "ok", move |a, v, _| {
                if v == "ok" {
                    crate::lib_fx::ui_set("ownlink_ok", serde_json::json!(true));
                    go(a)
                } else if v == "in" {
                    crate::link_gate::remember(clip);
                    crate::cloud::open_settings(a)
                }
            });
        }
    }
}

// ---------- a share link's clip on the Community page (community.rs decides) ----------

/// the menu item, and the note's button
pub fn ask_public(a: &AppWindow, url: String) {
    if community::mode::shows("post") {
        return post::for_link(a, &url);
    }
    let Some(id) = community::id_of(&url).map(String::from) else { return };
    let was = community::name_of(&url).unwrap_or_default();
    let name = was.clone();
    crate::ask(a, "Post this clip to the Community page?",
        "Everyone can find it on echoclip.link/clips, with your profile name next to it. You can take it off again under My links on echoclip.link.",
        &[("Cancel", "", ""), ("Post", "ok", "primary")], Some("What happened? (optional)"), "", move |a, v, about| {
            let d = a.global::<crate::Dlg>();
            let title = d.get_text2().to_string();
            d.set_form(false);
            d.set_post(false);
            if v == "ok" {
                send_public(a, url, community::post_body(&id, &was, &title, &about), false);
            }
        });
    let d = a.global::<crate::Dlg>();
    d.set_form(true);
    d.set_post(true);
    d.set_text2(name.into());
}

fn public_post(path: &str, body: serde_json::Value) -> community::Answer {
    let head = vec![("content-type".to_string(), "application/json".to_string()), ("authorization".to_string(), format!("Bearer {}", crate::cloud::token()))];
    match crate::lib_net::request("POST", &format!("{}{path}", crate::lib_net::ec_api()), head, Some(body.to_string()), 30) {
        Ok((code, text)) => community::read(code, &text),
        Err(e) => {
            crate::lib_net::log_line(&format!("community: {path} unreachable: {e}"));
            community::Answer::No("Couldn't reach Echo Cloud. Check your internet.".into())
        }
    }
}

/// of_age = the person just said yes to "13 or older": that is kept first, then the clip goes on the page
fn send_public(a: &AppWindow, url: String, body: serde_json::Value, of_age: bool) {
    let w = a.as_weak();
    let again = body.clone();
    crate::lib_net::bg(
        move || {
            if of_age {
                public_post("/my/age", serde_json::json!({}));
            }
            public_post("/my/public", body)
        },
        move |r| {
            let Some(a) = w.upgrade() else { return };
            match r {
                community::Answer::Shown => {
                    post::went_up(&a, &url);
                    let w = a.as_weak();
                    crate::notes::say_act(crate::notes::Kind::Done, "Your clip is on the Community page", "Open", move || if let Some(a) = w.upgrade() { post::show(&a, &url) });
                }
                community::Answer::NeedsProfile => no_profile(&a),
                // once more after a yes means the server didn't keep it: say so instead of asking in a circle
                community::Answer::NeedsAge if of_age => crate::toast(&a, "That didn't work - try again in a moment"),
                community::Answer::NeedsAge => crate::ask(&a, "Are you 13 or older?", "The Community page is for people of 13 and up. Echo only keeps that you said yes.",
                    &[("No", "", ""), ("Yes, I am", "ok", "primary")], None, "ok", move |a, v, _| {
                        if v == "ok" {
                            send_public(a, url, again, true);
                        }
                    }),
                community::Answer::No(e) => post::failed(&a, e),
            }
        },
    );
}

fn no_profile(a: &AppWindow) {
    crate::ask(a, "Make your profile first", "Clips on the Community page have your name next to them, so it takes a profile. It's free and takes a minute.", &[("Cancel", "", ""), ("Make my profile", "ok", "primary")], None, "ok", |a, v, _| {
        if v == "ok" {
            crate::cloud::open_settings_at(a, "profile");
        }
    });
}

/// after a link was made: says once that clips can also be on the Community page
pub fn public_hint(a: &AppWindow, url: &str) {
    if community::id_of(url).is_none() {
        return;
    }
    let (keep, now) = community::hint_step(crate::lib_fx::ui_get("communityhint").as_u64().unwrap_or(0));
    crate::lib_fx::ui_set("communityhint", serde_json::json!(keep));
    if !now {
        return;
    }
    let (w, url) = (a.as_weak(), url.to_string());
    // after the "Link copied" note, not on top of it
    slint::Timer::single_shot(std::time::Duration::from_millis(4000), move || {
        crate::notes::say_act(crate::notes::Kind::Info, "Only people with the link can see this clip. Want everyone to find it on the Community page?", "Post it", move || {
            if let Some(a) = w.upgrade() {
                ask_public(&a, url.clone());
            }
        });
    });
}

// ---------- titles typed on the site (site_names.rs decides) ----------

thread_local! {
    /// renames that didn't work, per link: after three it's left for the next start of Echo
    static TRIES: std::cell::RefCell<std::collections::HashMap<String, u32>> = Default::default();
}

/// one clip after the other, so two clips that got the same title don't race for the name
pub fn site_names(mut names: Vec<echo_core::recorder::SiteName>) {
    use crate::site_names::{is_new, mark, step, Step};
    const KEPT: &str = "site_names";
    let Some(lib) = crate::LIB.with(|l| l.borrow().clone()) else { return };
    let Some(a) = crate::UI.with(|u| u.borrow().as_ref().and_then(|w| w.upgrade())) else { return };
    while let Some(n) = names.pop() {
        if !is_new(&crate::lib_fx::ui_get(KEPT), &n.id, n.at) || TRIES.with_borrow(|t| t.get(&n.id).is_some_and(|x| *x >= 3)) {
            continue;
        }
        let same = |r: &str| r.replace('\\', "/").eq_ignore_ascii_case(&n.rel.replace('\\', "/"));
        let Some(idx) = (0..lib.len()).find(|&i| !lib.clip(i).gone.get() && same(&crate::cloud::rel_of(&lib.clip(i)))) else { continue };
        let c = lib.clip(idx);
        let end = if c.name.ends_with(" (Echo)") { " (Echo)" } else { "" };
        let taken = |name: &str| {
            let full = format!("{name}{end}");
            let file = c.path.with_file_name(format!("{full}.{}", c.path.extension().unwrap_or_default().to_string_lossy()));
            crate::file_name::taken_by_another(&file, &c.path) || (0..lib.len()).any(|i| i != idx && !lib.clip(i).gone.get() && lib.clip(i).name.eq_ignore_ascii_case(&full))
        };
        let in_use = a.get_player_open() || crate::cloud::clip_busy(&crate::cloud::rel_of(&c));
        let name = match step(&n.title, &c.shown, c.cloud.is_none(), in_use, taken) {
            Step::Later => continue,
            Step::Done => {
                crate::lib_fx::ui_set(KEPT, mark(crate::lib_fx::ui_get(KEPT), &n.id, n.at));
                continue;
            }
            Step::Rename(name) => name,
        };
        let w = a.as_weak();
        return lib.rename_clip_bg(idx, &name, move |r| {
            let Some(a) = w.upgrade() else { return };
            match r {
                Ok(_) => {
                    crate::lib_fx::ui_set(KEPT, mark(crate::lib_fx::ui_get(KEPT), &n.id, n.at));
                    crate::lib_net::log_line("site name: a clip took the title typed on echoclip.link");
                    crate::toast(&a, "A clip got the name you gave it on echoclip.link");
                    crate::cloud::sync_ui(&a);
                }
                Err(e) => {
                    crate::lib_net::log_line(&format!("site name: not renamed: {e}"));
                    TRIES.with_borrow_mut(|t| *t.entry(n.id).or_insert(0) += 1);
                }
            }
            site_names(names);
        });
    }
}

#[cfg(test)]
mod path_tests {
    #[test]
    fn fit_chips_save_only_the_menus_values() {
        assert_eq!(super::fit_key("res", 720), Some(("fit_res", 720)));
        assert_eq!(super::fit_key("res", 0), Some(("fit_res", 0)));
        assert_eq!(super::fit_key("fps", 60), Some(("fit_fps", 60)));
        assert_eq!(super::fit_key("fps", 45), None);
        assert_eq!(super::fit_key("res", 30), None);
        assert_eq!(super::fit_key("size", 720), None);
    }

    #[test]
    fn unc_paths_are_copied_as_unc() {
        assert_eq!(super::plain_path(r"\\?\UNC\nas\clips\Echo\clip.mp4"), r"\\nas\clips\Echo\clip.mp4");
        assert_eq!(super::plain_path(r"\\?\D:\Clips\clip.mp4"), r"D:\Clips\clip.mp4");
        assert_eq!(super::plain_path(r"D:\Clips\clip.mp4"), r"D:\Clips\clip.mp4");
    }
}

// ---------- Community on Home ----------
/// The window side of Community: where a press goes, when the server is asked (at most once a minute, only while Home is on screen)
/// and handing the pages to the screens. What is shown is decided in community/. With Community off nothing here runs.
pub mod home {
    use crate::community::acts::{parse, Act};
    use crate::community::pages::{View, What};
    use crate::community::state::{with, FRONT, ME};
    use crate::community::hold::{self, Next};
    use crate::community::{draw, feed, mode, pics};
    use crate::{AppWindow, Co};
    use slint::{ComponentHandle, VecModel};
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    pub const SITE: &str = "https://echoclip.link";

    pub fn token() -> String {
        crate::rec_core::rec().map(|r| r.settings().ec_token).unwrap_or_default()
    }

    thread_local! {
        static TICK: slint::Timer = slint::Timer::default();
    }

    pub fn wire(a: &AppWindow) {
        crate::home_inbox::clip::wire(a);
        crate::lib_profile_look::card::wire(a);
        { crate::lib_profile_look::wall::wire(a); crate::lib_profile_look::team::wire(a); }
        super::post::wire(a);
        crate::pl_actions::gamepick::wire(a); crate::cloud_live::invites::wire(a);
        crate::home_inbox::choice::wire(a);
        let g = a.global::<Co>();
        g.set_pics(pics::places().into());
        let w = a.as_weak();
        g.on_want(move |i, on| {
            // after this frame: the page is being laid out right now
            let w = w.clone();
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(a) = w.upgrade() {
                    pics::scale(a.window().scale_factor());
                    pics::want(i, on);
                }
            });
        });
        draw::with(|d| {
            g.set_secs(d.secs.clone().into());
            g.set_rows(d.rows.clone().into());
            g.set_games(d.games.clone().into());
        });
        with(|s| s.mem = feed::Memory::read(&crate::lib_fx::ui_get("community")));
        g.set_folded(crate::lib_fx::ui_get("community_fold") == true);
        let w = a.as_weak();
        g.on_act(move |what, arg| {
            if let (Some(a), Some(x)) = (w.upgrade(), parse(&what, &arg)) {
                act(&a, x);
            }
        });
        let w = a.as_weak();
        TICK.with(|t| t.start(slint::TimerMode::Repeated, Duration::from_secs(1), move || {
            if let Some(a) = w.upgrade() {
                beat(&a);
            }
        }));
        changed(a);
        // test hook: ECHO_COMMUNITY=<row> opens that page 3 s after start ("week", "game:Minecraft", "find:ace", "clip:<id>")
        if let Ok(row) = std::env::var("ECHO_COMMUNITY") {
            let w = a.as_weak();
            slint::Timer::single_shot(Duration::from_secs(3), move || {
                let Some(a) = w.upgrade() else { return };
                let (row, tab) = row.rsplit_once('#').map_or((row.as_str(), None), |(r, t)| (r, t.parse().ok()));
                match row.split_once(':') {
                    Some(("find", q)) => act(&a, Act::Find(q.into())),
                    Some(("clip", id)) => act(&a, Act::Clip(id.into())),
                    _ => act(&a, Act::Open(row.into())),
                }
                if let Some(t) = tab {
                    act(&a, Act::Tab(t));
                }
            });
        }
    }

    /// the choice was made or changed, or the server switched it
    pub fn changed(a: &AppWindow) {
        let on = mode::on();
        if with(|s| std::mem::replace(&mut s.on, on)) == on {
            return;
        }
        a.global::<Co>().set_on(mode::shows("side"));
        a.global::<Co>().set_face(mode::shows("face"));
        a.global::<crate::S>().set_nav(crate::settings::nav());
        if on {
            side(a);
            beat(a);
        } else {
            close(a);
            with(|s| s.forget());
            draw::with(|d| {
                d.rows.set_vec(vec![]);
                d.games.set_vec(vec![]);
            });
            pics::drop_all();
        }
    }

    fn on_screen(a: &AppWindow) -> bool {
        a.get_view() == "home" && a.window().is_visible() && !a.window().is_minimized()
    }

    fn beat(a: &AppWindow) {
        changed(a);
        if a.window().is_visible() && !a.window().is_minimized() { pics::wake(); } // a person's page has faces without Community too
        crate::home_inbox::choice::beat(a); crate::cloud_live::invites::beat(a);
        if !with(|s| s.on) {
            return;
        }
        // signed in or out somewhere else in Echo: nothing of the account before stays
        if a.global::<Co>().get_signed() == token().is_empty() {
            with(|s| {
                s.mine = None;
                s.lapse();
            });
            super::privacy::forget();
            anew(a);
        }
        // Library and Settings are a different place: coming back to Home is the own Home again
        if a.get_view() != "home" {
            // my picture is in the top bar there too
            if with(|s| s.asked.is_none()) && a.window().is_visible() && !a.window().is_minimized() {
                ask(a);
            }
            return close(a);
        }
        crate::home_inbox::clip::beat(a);
        a.global::<Co>().set_live(!a.global::<Co>().get_page().is_empty() && crate::hover_vid::may_play(a) && a.global::<crate::T>().get_motion());
        if !on_screen(a) {
            return;
        }
        if with(|s| s.due()) {
            ask(a);
        }
    }

    /// the window was hidden for a while (with the other pictures Echo lets go)
    pub fn rest() {
        pics::rest();
        crate::home_inbox::clip::rest();
    }

    fn ask(a: &AppWindow) {
        with(|s| s.asked = Some(Instant::now()));
        // the daily total of how many use it tells a page that is open from Home (cloud/src/comuse.js)
        let path = if a.global::<Co>().get_page().is_empty() { "/app/community" } else { "/app/community?open=1" };
        crate::lib_net::call_ui(a, "GET", path, String::new(), None, |a, r| {
            let f = r.ok().as_ref().and_then(feed::front);
            with(|s| {
                s.came(FRONT, f.is_some());
                s.front = f.or(s.front.take());
            });
            if with(|s| !s.failed(FRONT)) { pics::again() }
            refresh(a);
        });
        let t = token();
        if t.is_empty() {
            with(|s| s.mine = None);
            return;
        }
        crate::lib_net::call_ui(a, "GET", "/app/community/me", t.clone(), None, move |a, r| {
            // another account meanwhile: this is about the one before
            if t != token() {
                return;
            }
            with(|s| {
                s.came(ME, r.is_ok());
                s.mine = r.ok().as_ref().map(feed::mine).or(s.mine.take());
            });
            refresh(a);
        });
    }

    /// the open page's list: what's here is shown at once, and asked again when it's over a minute old
    fn load(a: &AppWindow, more: bool) {
        let Some((p, url, page)) = with(|s| s.wants(more)) else { return };
        crate::lib_net::call_ui(a, "GET", &url, String::new(), None, move |a, r| {
            with(|s| s.got(p, page, r.ok()));
            refresh(a);
        });
    }

    fn act(a: &AppWindow, x: Act) {
        if !with(|s| s.on) {
            // a name on a wall still opens that person's page
            if let Act::Person(h) = x {
                crate::lib_profile::page::open(a, &h);
            }
            return;
        }
        // from my picture in the top bar, over the Library or Settings: these pages are part of Home
        if a.get_view() != "home" && matches!(x, Act::Open(_) | Act::Person(_) | Act::Me | Act::Clip(_)) {
            close(a);
            with(|s| s.let_go());
            a.invoke_page("Home".into());
        }
        match x {
            Act::Open(row) => {
                if let Some(w) = What::of_row(&row) {
                    go(a, w, a.global::<Co>().get_page().is_empty());
                }
            }
            Act::Fold => {
                let g = a.global::<Co>();
                g.set_folded(!g.get_folded());
                crate::lib_fx::ui_set("community_fold", g.get_folded().into());
            }
            Act::Tab(t) => {
                with(|s| if let Some(o) = s.stack.last_mut() { o.tab = t.min(3) });
                load(a, false);
                hold(a, Next::Tab);
            }
            Act::Find(q) => {
                if with(|s| s.is_open(|w| *w == What::Games)) {
                    with(|s| s.find = q);
                    refresh(a);
                } else if q.chars().count() >= 2 {
                    // typing on changes the page that is open, it doesn't pile up pages
                    if with(|s| s.is_open(|w| matches!(w, What::Find(_)))) {
                        with(|s| s.stack.pop());
                    }
                    go(a, What::Find(q), false);
                } else if q.is_empty() && with(|s| s.is_open(|w| matches!(w, What::Find(_)))) {
                    act(a, Act::Back);
                }
            }
            Act::Clip(id) => go(a, What::Clip(id), a.global::<Co>().get_page().is_empty()),
            Act::Person(h) => go(a, What::Person(h), a.global::<Co>().get_page().is_empty()),
            Act::Me => match with(|s| s.mine.as_ref().and_then(|m| m.me.as_ref()).map(|m| m.h.clone())) {
                Some(h) => go(a, What::Person(h), a.global::<Co>().get_page().is_empty()),
                // my things aren't here yet: Try again is on Activity
                None if !token().is_empty() && with(|s| s.mine.is_none()) => go(a, What::News, a.global::<Co>().get_page().is_empty()),
                // no profile yet: it's made in Settings
                None => sign_in(a),
            },
            Act::Warm => {
                if let Some(h) = with(|s| s.mine.as_ref().and_then(|m| m.me.as_ref()).map(|m| m.h.clone())) {
                    crate::lib_profile::page::warm(a, &h, false);
                }
            }
            Act::Links => crate::web_hand::open("/links"),
            Act::Invite => crate::web_hand::open("/invite"),
            Act::Account => crate::cloud::open_settings_at(a, "cloud"),
            Act::SignOut => a.global::<crate::S>().invoke_act("ecsignout".into()),
            Act::Follow(h) => follow(a, h),
            Act::Back => {
                let y = with(|s| {
                    s.leave(a.global::<Co>().get_at());
                    s.stack.pop();
                    s.stack.last().map(|o| o.y)
                });
                match y {
                    Some(y) => show(a, y),
                    None => close(a),
                }
            }
            Act::Close => close(a),
            Act::Retry => {
                with(|s| s.asked = None);
                if with(|s| s.is_open(|w| matches!(w, What::Clip(_)))) {
                    crate::home_inbox::clip::load(a);
                }
                beat(a);
                load(a, false);
                refresh(a);
            }
            Act::More => load(a, true),
            Act::Post => super::post::open(a),
            Act::SignIn => sign_in(a),
        }
    }

    fn go(a: &AppWindow, what: What, fresh: bool) {
        let g = a.global::<Co>();
        if with(|s| s.is_open(|w| *w == what)) {
            g.set_go_to(0.0);
            g.set_jump(g.get_jump() + 1);
            return;
        }
        let y = hold::depth(g.get_at());
        let mem = with(|s| {
            s.push(what, y, fresh);
            s.mem.save()
        });
        crate::lib_fx::ui_set("community", mem);
        show(a, 0.0);
    }

    /// the page on top of the stack, from its beginning or from where it was left
    pub fn show(a: &AppWindow, y: f32) {
        load(a, false);
        hold(a, Next::Page(y));
    }
    /// opens it as soon as its clips are here (hold.rs), at once when they already are
    fn hold(a: &AppWindow, next: Next) {
        let (nth, w) = (hold::begin(next), a.as_weak());
        if with(|s| s.waits()) { a.global::<Co>().set_row(with(|s| s.row()).into()) } else { return come(a) }
        slint::Timer::single_shot(hold::AT_MOST, move || if let Some(a) = w.upgrade().filter(|_| hold::is(nth)) { come(&a) });
    }
    fn come(a: &AppWindow) {
        let Some(Next::Page(y)) = hold::end() else { return refresh(a) };
        pics::turn();
        draw::with(|d| d.view = None);
        let row = with(|s| s.stack.last().map(|o| (s.row(), format!("{:?}", o.what))));
        let Some((row, page)) = row else { return close(a) };
        let g = a.global::<Co>();
        g.set_row(row.into());
        g.set_page(page.into());
        g.set_go_to(y);
        let what = with(|s| s.stack.last().map(|o| o.what.clone()));
        if !matches!(what, Some(What::Clip(_))) {
            crate::home_inbox::clip::stop(a);
        }
        if !matches!(what, Some(What::Person(_))) {
            crate::lib_profile::page::close(a);
        }
        match what {
            Some(What::Clip(id)) => crate::home_inbox::clip::open(a, &id),
            Some(What::Person(h)) => crate::lib_profile::page::over(a, &h),
            _ => {}
        }
        refresh(a);
        g.set_jump(g.get_jump() + 1);
        crate::focus::back(a);
    }

    /// Echo's sign-in is on Settings > Echo Profile
    pub fn sign_in(a: &AppWindow) {
        crate::cloud::open_settings_at(a, "profile");
    }

    /// back to the own Home, or away from it (then `State::come_back` has the page for the next time)
    pub fn close(a: &AppWindow) {
        let g = a.global::<Co>();
        if g.get_page().is_empty() && with(|s| s.stack.is_empty()) {
            return;
        }
        if with(|s| s.is_open(|w| matches!(w, What::Person(_)))) {
            crate::lib_profile::page::close(a);
        }
        let y = hold::depth(g.get_at());
        hold::end();
        let mem = with(|s| {
            s.shut(y, a.get_view() != "home" && mode::wants("co_stay"));
            s.mem.save()
        });
        crate::lib_fx::ui_set("community", mem);
        draw::with(|d| d.clear());
        if with(|s| s.on) { side(a) } // the games opened most climb now, with nothing under the mouse
        crate::home_inbox::clip::stop(a);
        pics::turn();
        g.set_page("".into());
        g.set_live(false);
        g.set_turns(false);
        g.set_row("".into());
        crate::focus::back(a);
    }

    fn follow(a: &AppWindow, h: String) {
        let t = token();
        if t.is_empty() {
            return sign_in(a);
        }
        let on = !with(|s| s.follows(&h));
        crate::home_inbox::people::follow(a, t, &h, on, std::rc::Rc::new(|_, _| {}));
    }

    /// the next clip takes the place of the one that ended, so the way back still leads to the list
    pub fn swap(a: &AppWindow, id: String) {
        with(|s| if let Some(o) = s.stack.last_mut() { o.what = What::Clip(id) });
        show(a, 0.0);
    }
    pub fn back(a: &AppWindow) {
        act(a, Act::Back);
    }
    /// the mouse's back and forward buttons: a page that was open before, where it was left
    pub fn again(a: &AppWindow, page: &str) {
        let g = a.global::<Co>();
        // pressed so soon after leaving for Settings that the page wasn't closed yet: it's emptied already, so it's shown anew
        if a.get_view() != "home" {
            close(a);
            with(|s| s.let_go());
        }
        let open = g.get_page();
        a.set_view("home".into());
        if open == page {
            return crate::focus::back(a);
        }
        if with(|s| s.stack.iter().rev().nth(1).is_some_and(|o| format!("{:?}", o.what) == page)) {
            return act(a, Act::Back);
        }
        if let Some((what, y)) = with(|s| s.was(page)) {
            let at = g.get_at();
            with(|s| s.push(what, at, open.is_empty()));
            show(a, y);
        }
    }
    pub fn person(a: &AppWindow, h: &str) {
        act(a, Act::Person(h.into()));
    }
    pub fn clip(a: &AppWindow, id: String) {
        act(a, Act::Clip(id));
    }
    /// something of mine is different on the server: the lists and an open clip are asked for again
    pub fn changed_there(a: &AppWindow) {
        with(|s| s.lapse());
        anew(a);
    }
    /// the open page is asked for again
    fn anew(a: &AppWindow) {
        match with(|s| s.stack.last().map(|o| o.what.clone())) {
            Some(What::Clip(_)) => crate::home_inbox::clip::load(a),
            Some(What::Person(h)) => crate::lib_profile::page::warm(a, &h, true),
            _ => load(a, false),
        }
        refresh(a);
    }

    pub fn refresh(a: &AppWindow) {
        if !with(|s| s.on) {
            return;
        }
        side(a);
        if !hold::on() { page(a) } else if !with(|s| s.waits()) { come(a) }
    }
    fn side(a: &AppWindow) {
        let bell = with(|s| draw::with(|d| draw::side(s, d)));
        let g = a.global::<Co>();
        g.set_bell(bell);
        g.set_signed(!token().is_empty());
        with(|s| s.mine.as_ref().map(|m| m.team.clone())).into_iter().for_each(|(l, n)| crate::lib_profile_look::team::role(a, &l, n));
        crate::cloud_live::invites::show(a); g.set_me(with(|s| s.mine.as_ref().and_then(|m| m.me.as_ref()).map(draw::by)).unwrap_or_default());
    }

    fn page(a: &AppWindow) {
        let g = a.global::<Co>();
        let signed = !token().is_empty();
        let own = crate::LIB.with(|l| l.borrow().clone()).map(|l| l.game_names()).unwrap_or_default();
        let Some((v, state)) = with(|s| s.view(signed, &own)) else { return };
        g.set_state(state.into());
        with(|s| g.set_busy(s.busy.is_some()));
        g.set_more(v.more);
        if state == "clip" {
            crate::home_inbox::clip::draw(a);
        }
        if draw::with(|d| d.view.as_ref() == Some(&v)) {
            return;
        }
        head(&g, &v, state == "clip" || state == "loading");
        with(|s| draw::with(|d| draw::body(s, d, &v)));
        draw::with(|d| d.view = Some(v));
    }

    fn head(g: &Co, v: &View, clip: bool) {
        g.set_title(v.title.clone().into());
        g.set_sub(v.sub.clone().into());
        g.set_up(v.up.clone().into());
        g.set_up_do(v.up_do.clone().into());
        g.set_tabs(Rc::new(VecModel::from(v.tabs.iter().map(|t| t.into()).collect::<Vec<slint::SharedString>>())).into());
        g.set_tab(v.tab as i32);
        g.set_games_only(v.games_only);
        let b = v.game.clone().unwrap_or_default();
        g.set_back_pic(if v.game.is_some() { pics::sheet(&b.icon, true) } else { pics::back(&v.back, if clip { 900 } else { 560 }) });
        g.set_banner(v.game.is_some());
        g.set_game(draw::tile(&b, 960));
        g.set_game_sub(v.game_sub.clone().into());
    }
}

// ---------- posting a clip ----------
/// The window side of "Post a clip" (community/post.rs decides): the clips to pick from, their words, the link, and sending it.
pub mod post {
    use crate::community::clip::Full;
    use crate::community::post::{body, ends, gate, parse, Do, Gate, Words, STEP};
    use crate::community::state::with;
    use crate::community::{self, clip, feed, mode, pics};
    use crate::{AppWindow, Po, PoClip};
    use slint::{ComponentHandle, Image, Model, VecModel};
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    #[derive(Clone, Default)]
    struct Now {
        /// the clip in the library, None = one from the server
        idx: Option<usize>,
        id: Option<String>,
        url: String,
        was: Words,
        on_page: bool,
    }

    thread_local! {
        static NOW: RefCell<Now> = RefCell::default();
        static LIST: RefCell<Vec<usize>> = const { RefCell::new(vec![]) };
        static ROWS: Rc<VecModel<PoClip>> = Rc::default();
        /// one more with every opening: pictures of the one before are dropped
        static GEN: Cell<u64> = const { Cell::new(0) };
        /// what was typed for the clip that is on its way, for when it doesn't get there
        static LAST: RefCell<Option<(usize, Words)>> = const { RefCell::new(None) };
    }

    pub fn wire(a: &AppWindow) {
        let g = a.global::<Po>();
        g.set_clips(ROWS.with(|r| r.clone()).into());
        let w = a.as_weak();
        g.on_act(move |what, n| {
            if let (Some(a), Some(x)) = (w.upgrade(), parse(&what, n)) {
                press(&a, x);
            }
        });
    }

    fn cloud() -> bool {
        crate::cloud::has_ec() && !crate::cloud::token().is_empty()
    }
    /// false = something is missing and a box says what
    fn may(a: &AppWindow) -> bool {
        match gate(cloud(), with(|s| s.mine.as_ref().map(|m| m.me.is_some()))) {
            Gate::Go => return true,
            Gate::SignIn => crate::ask(a, "Sign in to post a clip", "A clip on the Community page plays from Echo Cloud, so it takes an account there. It's free.", &[("Cancel", "", ""), ("Sign in", "in", "primary")], None, "in", |a, v, _| {
                if v == "in" {
                    crate::cloud::open_settings(a)
                }
            }),
            Gate::Profile => super::no_profile(a),
        }
        false
    }

    pub fn open(a: &AppWindow) {
        if !may(a) {
            return;
        }
        let Some(l) = crate::LIB.with(|l| l.borrow().clone()) else { return };
        let mut v: Vec<usize> = (0..l.len()).filter(|&i| !l.clip(i).gone.get()).collect();
        v.sort_by_key(|&i| std::cmp::Reverse(l.clip(i).mtime));
        LIST.with(|x| *x.borrow_mut() = v);
        GEN.with(|g| g.set(g.get() + 1));
        ROWS.with(|r| r.set_vec(vec![]));
        more(a);
        a.global::<Po>().set_step(1);
    }

    /// the next clips; their pictures are read from the library's own small ones, off the window's thread
    fn more(a: &AppWindow) {
        let Some(l) = crate::LIB.with(|l| l.borrow().clone()) else { return };
        let have = ROWS.with(|r| r.row_count());
        let next: Vec<usize> = LIST.with(|x| x.borrow().iter().skip(have).take(STEP).copied().collect());
        let posted = with(|s| s.mine.as_ref().map(|m| m.posted.clone()).unwrap_or_default());
        let mut files = vec![];
        for (n, &i) in next.iter().enumerate() {
            let c = l.clip(i);
            let on = community::link_of(&crate::cloud::rel_of(&c)).as_deref().and_then(community::id_of).is_some_and(|id| posted.iter().any(|p| p == id));
            ROWS.with(|r| r.push(PoClip { pic: Image::default(), title: c.shown.clone().into(), sub: c.game.clone().into(), len: c.dur.map(clip::clock).unwrap_or_default().into(), on }));
            files.push((have + n, c.thumb()));
        }
        a.global::<Po>().set_more(LIST.with(|x| x.borrow().len()) > have + next.len());
        let most = (280.0 * a.window().scale_factor().clamp(1.0, 2.0)) as u32;
        let gen = GEN.with(|g| g.get());
        std::thread::spawn(move || {
            for (row, p) in files {
                let Some(px) = std::fs::read(p).ok().and_then(|b| crate::page_acts::decode(&b, most, 0.0)) else { continue };
                let _ = slint::invoke_from_event_loop(move || {
                    if GEN.with(|g| g.get()) == gen {
                        ROWS.with(|r| {
                            if let Some(mut c) = r.row_data(row) {
                                c.pic = px.image();
                                r.set_row_data(row, c);
                            }
                        });
                    }
                });
            }
        });
    }

    fn fill(a: &AppWindow, n: Now, len: String, days: u32) {
        let g = a.global::<Po>();
        g.set_title(n.was.title.clone().into());
        g.set_about(n.was.about.clone().into());
        g.set_game(n.was.game.clone().into());
        g.set_talk(n.was.talk);
        g.set_only_words(n.on_page);
        g.set_len(len.into());
        g.set_note(ends(days).into());
        g.set_loading(false);
        // the clip behind the window doesn't make way for the next one meanwhile
        a.global::<crate::Cc>().set_held(true);
        NOW.with(|x| *x.borrow_mut() = n);
        g.set_step(2);
    }

    /// a clip in the library was picked, or its own menu asked for this
    pub fn pick(a: &AppWindow, idx: usize) {
        let Some(l) = crate::LIB.with(|l| l.borrow().clone()) else { return };
        let c = l.clip(idx);
        let rel = crate::cloud::rel_of(&c);
        let url = community::link_of(&rel).unwrap_or_default();
        let id = community::id_of(&url).map(String::from);
        let on_page = id.as_ref().is_some_and(|id| with(|s| s.mine.as_ref().is_some_and(|m| m.posted.contains(id))));
        let days = if url.is_empty() { crate::cloud::cfg().link_days } else { crate::cloud::links::of(&rel).map_or(0, |l| l.days) };
        let g = a.global::<Po>();
        g.set_at(-1);
        g.set_pic(l.thumb_img(idx).unwrap_or_else(|| Image::load_from_path(&c.thumb()).unwrap_or_default()));
        fill(a, Now { idx: Some(idx), id: id.clone(), url, was: Words { title: c.shown.clone(), about: String::new(), game: c.game.clone(), talk: true }, on_page }, c.dur.map(clip::clock).unwrap_or_default(), days);
        // on the page already: its words are the ones on the server
        let (Some(id), true) = (id, on_page) else { return };
        g.set_loading(true);
        let gen = GEN.with(|g| g.replace(g.get() + 1) + 1);
        crate::lib_net::call_ui(a, "GET", &format!("/app/clip?id={id}"), crate::cloud::token(), None, move |a, r| {
            let g = a.global::<Po>();
            if GEN.with(|x| x.get()) != gen || g.get_step() != 2 {
                return;
            }
            match r.ok().and_then(|v| clip::full(&v).map(|(f, _)| (f, v["clip"]["talk"] != false))) {
                Some((f, talk)) => {
                    let n = Now { was: words(&f, talk), ..NOW.with(|x| x.borrow().clone()) };
                    fill(a, n, g.get_len().into(), days);
                }
                None => {
                    close(a);
                    crate::toast(a, "Couldn't reach Echo Cloud. Check your internet.");
                }
            }
        });
    }

    fn words(f: &Full, talk: bool) -> Words {
        Words { title: f.card.title.clone(), about: f.about.clone(), game: f.card.game.clone(), talk }
    }
    /// "Edit" on my own clip's page
    pub fn edit(a: &AppWindow, f: &Full, talk: bool) {
        a.global::<Po>().set_at(pics::at(&f.card.pic, 640, 0.0));
        fill(a, Now { idx: None, id: Some(f.card.id.clone()), url: clip::link(f), was: words(f, talk), on_page: true }, clip::clock(f.card.dur), 0);
    }
    /// "Post to the Community page" in a clip's cloud menu, and in the note after a share link
    pub fn for_link(a: &AppWindow, url: &str) {
        let Some(l) = crate::LIB.with(|l| l.borrow().clone()) else { return };
        let Some(rel) = community::rel_by(url) else { return };
        let Some(idx) = (0..l.len()).find(|&i| !l.clip(i).gone.get() && crate::cloud::rel_of(&l.clip(i)).replace('\\', "/").eq_ignore_ascii_case(&rel)) else { return };
        one(a, idx);
    }
    /// this clip, without the list: "Post" on Home
    pub fn one(a: &AppWindow, idx: usize) {
        if may(a) {
            GEN.with(|g| g.set(g.get() + 1));
            ROWS.with(|r| r.set_vec(vec![]));
            pick(a, idx);
        }
    }

    pub fn close(a: &AppWindow) {
        let g = a.global::<Po>();
        g.set_step(0);
        g.set_pic(Image::default());
        GEN.with(|g| g.set(g.get() + 1));
        ROWS.with(|r| r.set_vec(vec![]));
        crate::focus::back(a);
    }

    fn press(a: &AppWindow, x: Do) {
        let g = a.global::<Po>();
        match x {
            Do::Pick(row) => {
                if let Some(idx) = LIST.with(|x| x.borrow().get(row).copied()) {
                    pick(a, idx);
                }
            }
            Do::More => more(a),
            // opened on one clip from its menu: there is no list to go back to
            Do::Back if ROWS.with(|r| r.row_count()) == 0 => open(a),
            Do::Back => g.set_step(1),
            Do::Close => close(a),
            Do::Send => {
                let n = NOW.with(|x| x.borrow().clone());
                let now = Words { title: g.get_title().into(), about: g.get_about().into(), game: g.get_game().into(), talk: g.get_talk() };
                if !now.fits() || g.get_loading() {
                    return;
                }
                LAST.with(|x| *x.borrow_mut() = n.idx.filter(|_| !n.on_page).map(|i| (i, now.clone())));
                match (n.id.clone(), n.idx) {
                    (Some(id), _) if n.on_page => save(a, body(&id, &n.was, &now, true)),
                    (Some(id), _) => {
                        close(a);
                        if let Some(b) = body(&id, &n.was, &now, false) {
                            super::send_public(a, n.url, b, false);
                        }
                    }
                    (None, Some(idx)) => {
                        close(a);
                        upload(a, idx, n.was, now);
                    }
                    _ => {}
                }
            }
        }
    }

    /// new words for a clip that's on the page; the window stays open when the server says no
    fn save(a: &AppWindow, b: Option<serde_json::Value>) {
        let Some(b) = b else { return close(a) };
        a.global::<Po>().set_loading(true);
        let gen = GEN.with(|g| g.get());
        crate::lib_net::call_ui(a, "POST", "/my/public", crate::cloud::token(), Some(b), move |a, r| {
            // closed meanwhile, maybe open again for another clip: that window is left alone
            let mine = GEN.with(|g| g.get()) == gen;
            if mine { a.global::<Po>().set_loading(false) }
            match r {
                Ok(_) => {
                    if mine { close(a) }
                    crate::notes::say(crate::notes::Kind::Done, "Saved");
                    super::home::changed_there(a);
                }
                Err(e) => crate::toast(a, e),
            }
        });
    }

    /// no link yet: made first, like "Copy share link" but without touching the clipboard
    fn upload(a: &AppWindow, idx: usize, was: Words, now: Words) {
        let (Some(l), Some(r)) = (crate::LIB.with(|l| l.borrow().clone()), crate::rec_core::rec()) else { return };
        let c = l.clip(idx);
        let (rel, path) = (crate::cloud::rel_of(&c), c.path.to_string_lossy().to_string());
        let here = c.cloud.is_none() && !l.in_cloud(idx);
        let days = crate::cloud::cfg().link_days;
        let hist = (l.thumbs_dir.clone(), rel.clone());
        // this box shows it: no second one for the same upload
        let (key, own) = (rel.to_lowercase(), rel.clone());
        crate::cloud::LINKING.with(|s| s.borrow_mut().insert(key.clone()));
        let id = crate::cloud::job(a, "Posting your clip…", Some(rel.to_lowercase()), move |p| if here { r.upload_and_link(&path, None, p) } else { r.cloud_link(&rel, None, p) }, move |a, res| {
            crate::cloud::LINKING.with(|s| s.borrow_mut().remove(&key));
            match res {
                Ok(url) => {
                    crate::cleanup::link_made(&hist.0, &hist.1, &url, days, here);
                    match community::id_of(&url).and_then(|id| body(id, &was, &now, false)) {
                        Some(b) => super::send_public(a, url, b, false),
                        None => crate::toast(a, "Echo Cloud didn't take this clip, so it can't be posted"),
                    }
                }
                Err(e) => failed(a, e),
            }
            crate::cloud::links_changed(a);
        });
        if here {
            crate::cloud::cancel_upload_btn(id, own);
        }
    }

    /// it didn't work: the window opens again with what was typed
    pub fn failed(a: &AppWindow, why: String) {
        let Some((idx, now)) = LAST.with(|x| x.borrow_mut().take()) else { return crate::toast(a, why) };
        let w = a.as_weak();
        crate::notes::say_act(crate::notes::Kind::Err, why, "Try again", move || {
            let Some(a) = w.upgrade() else { return };
            pick(&a, idx);
            let g = a.global::<Po>();
            g.set_title(now.title.clone().into());
            g.set_about(now.about.clone().into());
            g.set_game(now.game.clone().into());
            g.set_talk(now.talk);
        });
    }

    /// the clip went up: its page in Echo, or in the browser with Community off
    pub fn show(a: &AppWindow, url: &str) {
        match community::id_of(url) {
            Some(id) if mode::shows("done") => super::home::clip(a, id.into()),
            _ => crate::open_url(url),
        }
    }
    /// it is on the page now, before the server is asked again
    pub fn went_up(a: &AppWindow, url: &str) {
        LAST.with(|x| x.borrow_mut().take());
        if let Some(id) = community::id_of(url) {
            with(|s| s.mine.get_or_insert_with(feed::Mine::default).posted.push(id.into()));
        }
        super::home::changed_there(a);
    }
}

// ---------- Settings > Community ----------
/// Asks for and sends the choices of community/privacy.rs; the settings page draws them.
pub mod privacy {
    use crate::community::privacy::{self, body, keep, put, read, Got};
    use crate::community::state::with;
    use crate::AppWindow;

    thread_local! {
        static ASKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    pub fn forget() {
        keep(Got::Nothing);
    }
    /// the page's rows; nothing here yet = it's asked for (the page can open from a search, too)
    pub fn rows() -> (Vec<privacy::Row>, Vec<privacy::Row>) {
        let (signed, got) = (!crate::cloud::token().is_empty(), privacy::got());
        if signed && got == Got::Nothing && !ASKING.with(|x| x.get()) {
            slint::Timer::single_shot(std::time::Duration::ZERO, || {
                crate::UI.with(|u| u.borrow().as_ref().and_then(|w| w.upgrade()).iter().for_each(load));
            });
        }
        privacy::rows(signed, &got)
    }
    /// the page was opened: what's there stays on screen until the answer comes
    pub fn load(a: &AppWindow) {
        let t = crate::cloud::token();
        if t.is_empty() {
            return forget(); // (Community off still loads: Settings > Cloud shows the card's row)
        }
        ASKING.with(|x| x.set(true));
        crate::lib_net::call_ui(a, "GET", "/my/settings", t.clone(), None, move |_, r| {
            ASKING.with(|x| x.set(false));
            if t != crate::cloud::token() {
                return; // another account meanwhile
            }
            match r {
                Ok(v) => keep(read(&v)),
                Err(_) if privacy::got() == Got::Nothing => keep(Got::Failed),
                Err(_) => {}
            }
            crate::cloud::redraw();
        });
    }

    /// a switch or a choice; false = not one of these rows
    pub fn set(a: &AppWindow, key: &str, v: &str) -> bool {
        let Some(b) = body(key, v) else { return false };
        if let Got::Mine(mut m) = privacy::got() {
            put(&mut m, &b);
            keep(Got::Mine(m));
        }
        crate::cloud::redraw();
        crate::lib_net::call_ui(a, "POST", "/my/settings", crate::cloud::token(), Some(b), |a, r| if let Err(e) = r {
            crate::toast(a, e);
            load(a); // back to what the server has
        });
        true
    }

    pub fn act(a: &AppWindow, what: &str) -> bool {
        match what {
            "co_signin" => crate::cloud::open_settings_at(a, "cloud"),
            "co_profile" => crate::cloud::open_settings_at(a, "profile"),
            "co_load" => {
                keep(Got::Nothing);
                crate::cloud::redraw();
                load(a);
            }
            _ => {
                let Some(h) = what.strip_prefix("co_unblock:").map(String::from) else { return false };
                crate::lib_net::call_ui(a, "POST", "/block", crate::cloud::token(), Some(serde_json::json!({ "handle": h, "on": false })), |a, r| match r {
                    Ok(_) => {
                        with(|s| s.lapse());
                        load(a);
                    }
                    Err(e) => crate::toast(a, e),
                });
            }
        }
        true
    }
}
