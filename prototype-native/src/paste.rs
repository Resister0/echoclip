//! Ctrl+V in the editor: a picture on the clipboard (a screenshot, "Copy image" in a browser) becomes a sticker;
//! copied files (pictures, videos, sounds) go onto the timeline the same way as dropped ones.
use std::path::PathBuf;

pub enum Got {
    /// the picture's bytes and the file ending they need
    Picture(Vec<u8>, &'static str),
    Files(Vec<PathBuf>),
    Nothing,
    /// Linux without wl-paste and xclip
    #[cfg_attr(windows, allow(dead_code))]
    NoTool,
}

/// reads the clipboard; run it on a worker (wl-paste / xclip can take a moment)
pub fn read() -> Got {
    // ECHO_PASTE_FROM=<file>: test hook - that file stands in for a copied picture (never touches the real clipboard)
    if let Ok(f) = std::env::var("ECHO_PASTE_FROM") {
        return match std::fs::read(&f) {
            Ok(b) => Got::Picture(b, if f.to_lowercase().ends_with(".jpg") { "jpg" } else { "png" }),
            Err(_) => Got::Nothing,
        };
    }
    imp::read()
}

/// the picture saved next to the other stickers, named after its contents (pasting the same one twice = one file)
pub fn save(bytes: &[u8], ext: &str) -> Result<PathBuf, String> {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h = (h ^ *b as u64).wrapping_mul(0x100000001b3);
    }
    let dir = crate::pl_sticker::stickers_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let p = dir.join(format!("paste_{h:016x}.{ext}"));
    std::fs::write(&p, bytes).map_err(|e| e.to_string())?;
    Ok(p)
}

/// file:///tmp/a%20b/x.png lines -> paths (comments and other schemes are skipped)
#[cfg_attr(windows, allow(dead_code))]
fn uri_list(s: &str) -> Vec<PathBuf> {
    s.lines().filter_map(|l| l.trim().strip_prefix("file://")).map(|p| {
        let b = p.as_bytes();
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'%' && i + 2 < b.len() {
                if let Ok(v) = u8::from_str_radix(&p[i + 1..i + 3], 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
            out.push(b[i]);
            i += 1;
        }
        PathBuf::from(String::from_utf8_lossy(&out).to_string())
    }).filter(|p| p.is_file()).collect()
}

#[cfg(not(windows))]
mod imp {
    use super::{uri_list, Got};
    use std::process::{Command, Stdio};

    fn out(prog: &str, args: &[&str]) -> Option<Vec<u8>> {
        let o = Command::new(prog).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
        o.status.success().then_some(o.stdout)
    }

    pub fn read() -> Got {
        // Wayland first (wl-clipboard), then X11 (xclip)
        let (types, get): (Vec<u8>, Box<dyn Fn(&str) -> Option<Vec<u8>>>) = if let Some(t) = out("wl-paste", &["--list-types"]) {
            (t, Box::new(|ty| out("wl-paste", &["--no-newline", "--type", ty])))
        } else if let Some(t) = out("xclip", &["-selection", "clipboard", "-t", "TARGETS", "-o"]) {
            (t, Box::new(|ty| out("xclip", &["-selection", "clipboard", "-t", ty, "-o"])))
        } else {
            // 16 Dec 2026: the Flatpak on X11 has neither (wl-paste fails there): copied FILES come straight from the
            // clipboard (linuxutil::clip_read_files); a copied picture still needs a tool
            #[cfg(target_os = "linux")]
            if let Ok(f) = echo_core::linuxutil::clip_read_files() {
                if !f.is_empty() {
                    return Got::Files(f);
                }
            }
            let have = |p: &str| Command::new(p).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
            return if have("wl-paste") || have("xclip") { Got::Nothing } else { Got::NoTool };
        };
        let types = String::from_utf8_lossy(&types).to_string();
        let has = |t: &str| types.lines().any(|l| l.trim() == t);
        // copied files win: a file manager offers the file itself, not only a preview of it
        if has("text/uri-list") {
            let files = get("text/uri-list").map(|b| uri_list(&String::from_utf8_lossy(&b))).unwrap_or_default();
            if !files.is_empty() {
                return Got::Files(files);
            }
        }
        for (ty, ext) in [("image/png", "png"), ("image/jpeg", "jpg"), ("image/gif", "gif"), ("image/webp", "webp")] {
            if has(ty) {
                if let Some(b) = get(ty).filter(|b| !b.is_empty()) {
                    return Got::Picture(b, ext);
                }
            }
        }
        Got::Nothing
    }
}

#[cfg(windows)]
mod imp {
    //! user32 / kernel32 / shell32 at run time, like copy.rs. ⚠ type-checked only, not tried on Windows yet
    use super::Got;
    use std::ffi::c_void;
    use std::path::PathBuf;

    const CF_DIB: u32 = 8;
    const CF_HDROP: u32 = 15;

    pub fn read() -> Got {
        // SAFETY: functions loaded from user32 / kernel32 with their documented signatures; the libraries stay loaded through every call, each global block is locked and unlocked once, and the clipboard is closed once.
        unsafe {
            let (Ok(u), Ok(k), Ok(sh)) = (libloading::Library::new("user32.dll"), libloading::Library::new("kernel32.dll"), libloading::Library::new("shell32.dll")) else { return Got::Nothing };
            let (Ok(open), Ok(close), Ok(avail), Ok(get), Ok(reg), Ok(glock), Ok(gunlock), Ok(gsize), Ok(query)) = (
                u.get::<unsafe extern "system" fn(isize) -> i32>(b"OpenClipboard\0"),
                u.get::<unsafe extern "system" fn() -> i32>(b"CloseClipboard\0"),
                u.get::<unsafe extern "system" fn(u32) -> i32>(b"IsClipboardFormatAvailable\0"),
                u.get::<unsafe extern "system" fn(u32) -> *mut c_void>(b"GetClipboardData\0"),
                u.get::<unsafe extern "system" fn(*const u16) -> u32>(b"RegisterClipboardFormatW\0"),
                k.get::<unsafe extern "system" fn(*mut c_void) -> *mut c_void>(b"GlobalLock\0"),
                k.get::<unsafe extern "system" fn(*mut c_void) -> i32>(b"GlobalUnlock\0"),
                k.get::<unsafe extern "system" fn(*mut c_void) -> usize>(b"GlobalSize\0"),
                sh.get::<unsafe extern "system" fn(*mut c_void, u32, *mut u16, u32) -> u32>(b"DragQueryFileW\0"),
            ) else { return Got::Nothing };
            let mut opened = false;
            for _ in 0..10 {
                if open(0) != 0 {
                    opened = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            if !opened {
                return Got::Nothing;
            }
            // the bytes of one clipboard format (a copy, so the clipboard can be closed right after)
            let bytes = |f: u32| -> Option<Vec<u8>> {
                let h = get(f);
                if h.is_null() {
                    return None;
                }
                let n = gsize(h);
                let p = glock(h) as *const u8;
                if p.is_null() || n == 0 {
                    return None;
                }
                let v = std::slice::from_raw_parts(p, n).to_vec();
                gunlock(h);
                Some(v)
            };
            let png_name: Vec<u16> = "PNG".encode_utf16().chain(std::iter::once(0)).collect();
            let png = reg(png_name.as_ptr());
            let got = if avail(CF_HDROP) != 0 {
                let h = get(CF_HDROP);
                let n = if h.is_null() { 0 } else { query(h, u32::MAX, std::ptr::null_mut(), 0) };
                let files: Vec<PathBuf> = (0..n).filter_map(|i| {
                    let len = query(h, i, std::ptr::null_mut(), 0) as usize;
                    let mut buf = vec![0u16; len + 1];
                    let got = query(h, i, buf.as_mut_ptr(), buf.len() as u32) as usize;
                    (got > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..got])))
                }).filter(|p| p.is_file()).collect();
                if files.is_empty() { Got::Nothing } else { Got::Files(files) }
            } else if png != 0 && avail(png) != 0 {
                bytes(png).map_or(Got::Nothing, |b| Got::Picture(b, "png"))
            } else if avail(CF_DIB) != 0 {
                bytes(CF_DIB).and_then(|b| dib_to_png(&b)).map_or(Got::Nothing, |b| Got::Picture(b, "png"))
            } else {
                Got::Nothing
            };
            close();
            got
        }
    }

    /// a DIB (BITMAPINFOHEADER + pixels, 24 or 32 bits a pixel) as a PNG file
    fn dib_to_png(d: &[u8]) -> Option<Vec<u8>> {
        let u32_at = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let head = u32_at(0)? as usize;
        let w = u32_at(4)? as i32;
        let h = u32_at(8)? as i32;
        let bits = u16::from_le_bytes([*d.get(14)?, *d.get(15)?]);
        let comp = u32_at(16)?;
        if w <= 0 || h == 0 || !(bits == 24 || bits == 32) || !(comp == 0 || comp == 3) {
            return None;
        }
        // BI_BITFIELDS with the short header: three colour masks follow it
        let start = head + if comp == 3 && head == 40 { 12 } else { 0 };
        let (w, rows) = (w as usize, h.unsigned_abs() as usize);
        let px = (bits / 8) as usize;
        let stride = (w * px + 3) & !3;
        if d.len() < start + stride * rows {
            return None;
        }
        let mut rgba = vec![0u8; w * rows * 4];
        let mut any_alpha = false;
        for y in 0..rows {
            // a positive height = the bottom row comes first
            let src = start + stride * if h > 0 { rows - 1 - y } else { y };
            for x in 0..w {
                let s = src + x * px;
                let o = (y * w + x) * 4;
                rgba[o] = d[s + 2];
                rgba[o + 1] = d[s + 1];
                rgba[o + 2] = d[s];
                rgba[o + 3] = if px == 4 { d[s + 3] } else { 255 };
                any_alpha |= px == 4 && d[s + 3] != 0;
            }
        }
        // many programs leave the 4th byte at 0: then the picture is opaque, not invisible
        if px == 4 && !any_alpha {
            for a in rgba.iter_mut().skip(3).step_by(4) {
                *a = 255;
            }
        }
        let img = image::RgbaImage::from_raw(w as u32, rows as u32, rgba)?;
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).ok()?;
        Some(out.into_inner())
    }
}
