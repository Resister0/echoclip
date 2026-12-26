//! Downloads from your cloud into the clips folder: through the streaming server when it runs (fast), else rclone,
//! always to a temp name first. A clip already on this PC is never written over (16 Dec 2026, bug hunt C2).

use super::*;

impl Recorder {
    /// Download a cloud clip into the clips folder (same sub-folder). Returns the local path.
    /// (bytes so far, total bytes) of the cloud download in progress for `rel`
    pub fn cloud_dl_progress(rel: &str) -> (u64, u64) {
        DL_PROGRESS.lock().unwrap().get(rel).copied().unwrap_or((0, 0))
    }

    pub fn cloud_download(&self, rel: &str) -> Result<String, String> {
        self.cloud_touch(rel);
        let out = self.clips_dir().join(rel);
        // never over a clip on this PC: downloads go to a temp name first, so a file here is whole - and maybe not the
        // cloud's (made smaller since, all its sound tracks; the cloud copy is 1080p with the mix only). 16 Dec 2026,
        // bug hunt C2: "Download" in the space manager wrote the cloud copy over it
        if keep_local(&out, DL_PROGRESS.lock().unwrap().contains_key(rel)) {
            log_line(&format!("cloud: {rel} is on this PC already - kept as it is"));
            return Ok(out.to_string_lossy().to_string());
        }
        if let Some(d) = out.parent() {
            fs::create_dir_all(d).map_err(err)?;
        }
        let t0 = Instant::now();
        // progress for the UI: watch the (partial) file grow next to the destination
        let total = self.cloud_state().files.iter().find(|f| f.rel == rel).map_or(0, |f| f.size);
        // the same clip already downloading (player + a button, or "get clips from my other PCs"): two rclone runs
        // into one file made the progress jump back to 0 - wait for that one instead
        let mut waited = false;
        loop {
            let mut p = DL_PROGRESS.lock().unwrap();
            if !p.contains_key(rel) { p.insert(rel.to_string(), (0, total)); break; }
            drop(p);
            waited = true;
            std::thread::sleep(Duration::from_millis(300));
        }
        if waited && out.exists() && (total == 0 || fs::metadata(&out).map_or(0, |m| m.len()) == total) {
            DL_PROGRESS.lock().unwrap().remove(rel);
            return Ok(out.to_string_lossy().to_string());
        }
        let done = Arc::new(AtomicBool::new(false));
        {
            let (done, out, rel) = (done.clone(), out.clone(), rel.to_string());
            std::thread::spawn(move || {
                let name = out.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                while !done.load(Ordering::Relaxed) {
                    // fs::metadata on the path: on Windows the folder listing's size of a file that's still being
                    // written is out of date (often 0)
                    let got: u64 = out.parent().and_then(|d| fs::read_dir(d).ok()).into_iter().flatten().flatten()
                        .filter(|e| e.file_name().to_string_lossy().starts_with(&name))
                        .filter_map(|e| fs::metadata(e.path()).ok()).map(|m| m.len()).max().unwrap_or(0);
                    if let Some(p) = DL_PROGRESS.lock().unwrap().get_mut(&rel) { p.0 = p.0.max(got); }
                    std::thread::sleep(Duration::from_millis(300));
                }
            });
        }
        // fast path: through the streaming server that's already running (its folder look-ups are cached) - a new
        // rclone process per download first searched the folders again: ~20 s at 0 % even for a 2 MB clip
        let fast = self.serve_download(rel, &out);
        if let Err(e) = &fast { log_line(&format!("cloud: quick download of {rel} didn't work ({e}) - using rclone")); }
        let r = if fast.is_ok() { Ok(String::new()) } else { rclone_out(&["copyto", &remote(&self.cpath(rel)), &out.to_string_lossy()]) };
        done.store(true, Ordering::Relaxed);
        DL_PROGRESS.lock().unwrap().remove(rel);
        r?;
        log_line(&format!("cloud: downloaded {rel} in {:.0}s{}", t0.elapsed().as_secs_f32(), if fast.is_ok() { " (streaming server)" } else { "" }));
        let held = super::statelock::hold();
        let mut st = self.cloud_state();
        st.keep_remote.remove(rel);
        st.own.came_down(rel);
        self.save_cloud_state(&st);
        drop(held);
        let out = out.to_string_lossy().to_string();
        let _ = self.thumb(&out);
        Ok(out)
    }

    /// Download one cloud clip over the local streaming server (rclone serve http) into `out`, keeping the clip's
    /// date (Last-Modified). Writes "<name>.echodl" first (the progress watcher sees it grow), renamed when complete.
    fn serve_download(&self, rel: &str, out: &Path) -> Result<(), String> {
        use std::io::{BufRead, BufReader, Write};
        let base = self.cloud_stream_base()?;
        let rest = base.strip_prefix("http://").ok_or("bad address")?;
        let (host, tok) = rest.split_once('/').ok_or("bad address")?;
        let enc = |seg: &str| seg.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
        let path = format!("/{tok}/{}", self.cpath(rel).trim_start_matches('/').split('/').map(enc).collect::<Vec<_>>().join("/"));
        // the server process may still be starting (it answers only once it has connected to the cloud):
        // "connection refused" -> try again for up to 20 s
        let t0 = Instant::now();
        let mut sock = loop {
            match std::net::TcpStream::connect(host) {
                Ok(c) => break c,
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused && t0.elapsed() < Duration::from_secs(20) => {
                    std::thread::sleep(Duration::from_millis(250));
                }
                Err(e) => return Err(err(e)),
            }
        };
        if t0.elapsed() > Duration::from_secs(1) { log_line(&format!("cloud: streaming server answered after {:.1} s", t0.elapsed().as_secs_f32())); }
        let _ = sock.set_read_timeout(Some(Duration::from_secs(60)));
        // HTTP/1.0: a plain body, no chunked encoding
        write!(sock, "GET {path} HTTP/1.0\r\nHost: {host}\r\nConnection: close\r\n\r\n").map_err(err)?;
        let mut r = BufReader::with_capacity(1 << 20, sock);
        let mut line = String::new();
        r.read_line(&mut line).map_err(err)?;
        if line.split_whitespace().nth(1) != Some("200") { return Err(format!("server answered {}", line.trim())); }
        let (mut len, mut modified): (Option<u64>, Option<SystemTime>) = (None, None);
        loop {
            let mut h = String::new();
            if r.read_line(&mut h).map_err(err)? == 0 || h.trim().is_empty() { break; }
            let (k, v) = match h.split_once(':') { Some((k, v)) => (k.trim().to_ascii_lowercase(), v.trim().to_string()), None => continue };
            if k == "content-length" { len = v.parse().ok(); }
            if k == "last-modified" {
                modified = chrono::DateTime::parse_from_rfc2822(&v).ok()
                    .and_then(|d| u64::try_from(d.timestamp()).ok()).map(|t| SystemTime::UNIX_EPOCH + Duration::from_secs(t));
            }
        }
        let tmp = PathBuf::from(format!("{}.echodl", out.to_string_lossy()));
        let mut f = fs::File::create(&tmp).map_err(err)?;
        // copy in pieces and report every piece: the player's download bar moves with the bytes (the file-size
        // watcher in cloud_download only looks every 300 ms - the bar went in steps)
        let copy = |r: &mut BufReader<std::net::TcpStream>, f: &mut fs::File| -> std::io::Result<u64> {
            use std::io::Read;
            let (mut buf, mut n) = (vec![0u8; 64 << 10], 0u64);
            loop {
                let k = match r.read(&mut buf) { Ok(0) => return Ok(n), Ok(k) => k, Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue, Err(e) => return Err(e) };
                f.write_all(&buf[..k])?;
                n += k as u64;
                if let Some(p) = DL_PROGRESS.lock().unwrap().get_mut(rel) { p.0 = p.0.max(n); }
            }
        };
        let n = match copy(&mut r, &mut f) { Ok(n) => n, Err(e) => { drop(f); let _ = fs::remove_file(&tmp); return Err(err(e)); } };
        if let Some(t) = modified { let _ = f.set_modified(t); }
        drop(f);
        if n == 0 || len.map_or(false, |l| l != n) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("got {n} of {} bytes", len.map_or("?".into(), |l| l.to_string())));
        }
        fs::rename(&tmp, out).map_err(err)
    }
}

/// a clip at `out` stays as it is: whole (downloads go to a temp name), and not one this download is still making
fn keep_local(out: &Path, downloading: bool) -> bool {
    !downloading && fs::metadata(out).is_ok_and(|m| m.is_file() && m.len() > 0)
}

#[cfg(test)]
mod tests {
    use super::keep_local;

    #[test]
    fn a_cloud_download_never_overwrites_a_local_clip() {
        let d = std::env::temp_dir().join(format!("echo-dlkeep-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let clip = d.join("Ace.mp4");
        assert!(!keep_local(&clip, false), "not here: downloaded");
        std::fs::write(&clip, b"made smaller, all tracks").unwrap();
        assert!(keep_local(&clip, false), "here: kept");
        assert!(!keep_local(&clip, true), "the same clip is downloading: that one waits for it");
        std::fs::write(&clip, b"").unwrap();
        assert!(!keep_local(&clip, false), "an empty file isn't a clip");
        let _ = std::fs::remove_dir_all(&d);
    }
}
