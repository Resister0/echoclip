//! Files Echo writes are whole or not there: its small lists (cloud.json, links.json, meta.json, ...) go to a new
//! file that is then put in place, and a download that broke off is deleted instead of kept (16 Dec 2026, bug hunt C5
//! and C7 - a half-written list read as empty and the next save wiped it; a cut-off vc_redist stayed for good).

use super::*;

/// Downloads like download(), then checks the file's fingerprint ("sha256:<hex>" or "sha1:<hex>") before it's used -
/// a hacked or broken download is deleted instead of being run. "" = no check possible.
pub(super) fn download_checked(url: &str, to: &Path, want: &str) -> Result<(), String> {
    download(url, to)?;
    if want.is_empty() { return Ok(()); }
    let (alg, hex) = want.split_once(':').ok_or("bad checksum")?;
    let algo = match alg { "sha256" => &ring::digest::SHA256, "sha1" => &ring::digest::SHA1_FOR_LEGACY_USE_ONLY, _ => return Err("bad checksum".into()) };
    let mut ctx = ring::digest::Context::new(algo);
    let mut f = fs::File::open(to).map_err(err)?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = std::io::Read::read(&mut f, &mut buf).map_err(err)?;
        if n == 0 { break; }
        ctx.update(&buf[..n]);
    }
    let got: String = ctx.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect();
    if !got.eq_ignore_ascii_case(hex) {
        let _ = fs::remove_file(to);
        log_line(&format!("download: fingerprint mismatch for {url} (got {got}) - file deleted"));
        return Err(format!("the download of {} didn't match its fingerprint", url.rsplit('/').next().unwrap_or(url)));
    }
    Ok(())
}

pub(super) fn download(url: &str, to: &Path) -> Result<(), String> {
    let tmp = to.with_extension("part");
    // a download that broke off is not kept: it went into place and was never fetched again (16 Dec 2026, bug hunt C7:
    // a cut-off vc_redist stayed broken for good)
    if let Err(e) = crate::net::download(url, &tmp) {
        log_line(&format!("download failed: {e}"));
        let _ = fs::remove_file(&tmp);
        return Err(format!("download failed: {url}"));
    }
    if fs::metadata(&tmp).map_or(true, |m| m.len() < 1000) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("download failed: {url}"));
    }
    fs::rename(&tmp, to).map_err(err)
}

/// fs::write for Echo's small json files (favourites, titles/tags, links…): if Windows says the file is in use
/// (a sync app / antivirus reading it), wait a moment and try again instead of showing "os error 32"
pub(super) fn write_patient(p: &Path, data: &str) -> Result<(), String> {
    // a whole new file first, then put in place: a cut-off write (crash, full disk) left a half file that read as
    // empty, and the next save wiped the list (16 Dec 2026, bug hunt C5). Where the rename isn't allowed (a sync app
    // holds the file), it's written in place as before
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tmp = p.with_file_name(format!("{}.{}-{}.new", p.file_name().unwrap_or_default().to_string_lossy(), std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)));
    match fs::write(&tmp, data) {
        Ok(()) if rename_patient_file(&tmp, p) => return Ok(()),
        // no room: writing in place empties the good list first, and then the drive is full there too (23 Dec 2026)
        Err(e) if no_room(&e) => {
            let _ = fs::remove_file(&tmp);
            log_line(&format!("write {}: {e} - the old one stays", p.display()));
            return Err(e.to_string());
        }
        _ => drop(fs::remove_file(&tmp)),
    }
    let mut tries = 0;
    loop {
        match fs::write(p, data) {
            Ok(()) => return Ok(()),
            Err(e) if tries < 12 && matches!(e.raw_os_error(), Some(32) | Some(33) | Some(5)) => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(150));
            }
            Err(e) => {
                log_line(&format!("write {}: {e}", p.display()));
                return Err(if e.raw_os_error() == Some(32) {
                    format!("{} is open in another program (a sync app?) - try again in a moment", p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())
                } else { e.to_string() });
            }
        }
    }
}

fn no_room(e: &std::io::Error) -> bool {
    matches!(e.kind(), std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded)
}

/// write_patient's put-in-place: tries again while another program has the file open (Windows)
fn rename_patient_file(from: &Path, to: &Path) -> bool {
    for _ in 0..12 {
        match fs::rename(from, to) {
            Ok(()) => return true,
            Err(e) if matches!(e.raw_os_error(), Some(32) | Some(33) | Some(5)) => std::thread::sleep(Duration::from_millis(150)),
            Err(_) => return false,
        }
    }
    false
}

#[cfg(test)]
mod download_tests {
    use std::io::{Read, Write};

    /// 23 Dec 2026: a full drive emptied the favourites: the way around a held file writes in place
    #[test]
    #[cfg(target_os = "linux")]
    fn a_full_drive_is_told_apart_from_a_held_file() {
        let e = |n| super::no_room(&std::io::Error::from_raw_os_error(n));
        assert!(e(28) && e(122), "no space, over the quota");
        assert!(!e(13) && !e(30) && !e(16), "no permission, read-only, in use: written in place as before");
        assert!(std::fs::write("/dev/full", "x").is_err_and(|e| super::no_room(&e)));
    }

    /// 16 Dec 2026: a download that breaks off leaves nothing behind (a cut-off file was put in place and kept)
    #[test]
    fn a_failed_download_leaves_no_file() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in l.incoming().take(3).flatten() {
                let mut s = s;
                let _ = s.read(&mut [0u8; 2048]);
                // promises 100 kB, sends 5 kB and closes
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100000\r\nConnection: close\r\n\r\n");
                let _ = s.write_all(&[7u8; 5000]);
            }
        });
        let dir = std::env::temp_dir().join(format!("echo-dl-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let to = dir.join("vc_redist.x64.exe");
        assert!(super::download(&format!("http://127.0.0.1:{port}/vc_redist.x64.exe"), &to).is_err());
        assert!(!to.exists(), "the cut-off file isn't put in place");
        assert!(!to.with_extension("part").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// 16 Dec 2026: cloud.json and the other lists are written whole to a new file and then put in place
    #[test]
    fn a_saved_list_is_whole_and_leaves_nothing_behind() {
        let dir = std::env::temp_dir().join(format!("echo-wp-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join("cloud.json");
        super::write_patient(&f, "{\"files\":[1,2,3]}").unwrap();
        super::write_patient(&f, "{\"files\":[4]}").unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "{\"files\":[4]}");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no .new file left");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
