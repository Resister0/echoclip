//! Echo's own internet requests. These used to go through hidden curl.exe processes, which antivirus
//! programs treat as suspicious (a hidden downloader). Same TLS stack the auto-updater already uses.
use std::{path::Path, sync::{atomic::{AtomicBool, AtomicU64, Ordering}, Arc}, time::Duration};

/// "Echo/2.0.36" - the server counts requests that only older versions still make (old:<what>:<version>), so it
/// knows when their old code can go. A hand build says "Echo/0.1.0".
fn ua() -> String {
    format!("Echo/{}", option_env!("ECHO_VERSION").unwrap_or(env!("CARGO_PKG_VERSION")))
}

fn client(timeout: Option<Duration>) -> Result<reqwest::blocking::Client, String> {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    reqwest::blocking::Client::builder()
        .user_agent(ua())
        .connect_timeout(Duration::from_secs(15))
        .timeout(timeout)
        .build()
        .map_err(|e| format!("network setup failed: {e}"))
}

/// The blocking client must not run on an async thread (most Tauri commands are async), so every
/// request runs on a short-lived thread of its own.
fn off_thread<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    answer(std::thread::Builder::new().spawn(f))
}

/// A PC that is out of resources gives no thread (Windows error 1450, two PCs on 21-23 December 2026): the request fails, where Rust's plain
/// `thread::spawn` would crash the thread that asked.
fn answer<T>(t: std::io::Result<std::thread::JoinHandle<Result<T, String>>>) -> Result<T, String> {
    match t {
        Ok(t) => t.join().unwrap_or_else(|_| Err("network request crashed".into())),
        Err(e) => Err(format!("this PC is out of resources ({e})")),
    }
}

/// One request. Ok((status, body)) for any HTTP answer; Err(reason) when the server couldn't be reached.
pub fn request(method: &str, url: &str, headers: Vec<(String, String)>, body: Option<String>, timeout_s: u64) -> Result<(u16, String), String> {
    let (method, url) = (method.to_string(), url.to_string());
    // only the host goes in the log: some addresses carry a key
    let host = reqwest::Url::parse(&url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
    let r = off_thread(move || {
        let c = client(Some(Duration::from_secs(timeout_s)))?;
        let m = reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| e.to_string())?;
        let mut r = c.request(m, &url);
        for (k, v) in headers {
            r = r.header(k, v);
        }
        if let Some(b) = body {
            r = r.body(b);
        }
        let resp = r.send().map_err(describe)?;
        let code = resp.status().as_u16();
        let text = resp.text().map_err(describe)?;
        Ok((code, text))
    });
    // a server that can't be reached: the first time in the log, then counted (hiccups.rs)
    if let Err(e) = &r {
        crate::hiccups::note("net", 1, 0, crate::recorder::log_line, || format!("net: {host} couldn't be reached ({e})"));
    }
    r
}

/// GET a JSON document (GitHub release info).
pub fn get_json(url: &str) -> Result<serde_json::Value, String> {
    let (code, text) = request("GET", url, vec![("accept".into(), "application/json".into())], None, 30)?;
    if code >= 300 {
        return Err(format!("{url} answered {code}"));
    }
    serde_json::from_str(&text).map_err(|e| format!("bad JSON from {url}: {e}"))
}

/// Download a file (follows redirects, up to 3 tries). The blocking client's timeout applies to each
/// read, so a big download may take long, but a stalled one gives up after 60 s without data.
pub fn download(url: &str, to: &Path) -> Result<(), String> {
    let (url, to) = (url.to_string(), to.to_path_buf());
    off_thread(move || {
        let c = client(Some(Duration::from_secs(60)))?;
        let mut last = String::new();
        for attempt in 0..3 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_secs(2));
            }
            match fetch(&c, &url, &to) {
                Ok(()) => return Ok(()),
                Err(e) if e.contains(" answered 4") => return Err(e),   // 404 etc: retrying won't help
                Err(e) => last = e,
            }
        }
        Err(last)
    })
}

fn fetch(c: &reqwest::blocking::Client, url: &str, to: &Path) -> Result<(), String> {
    let resp = c.get(url).send().map_err(describe)?;
    if !resp.status().is_success() {
        return Err(format!("{url} answered {}", resp.status().as_u16()));
    }
    let mut f = std::fs::File::create(to).map_err(|e| e.to_string())?;
    let mut resp = resp;
    std::io::copy(&mut resp, &mut f).map_err(|e| format!("download of {url} broke off: {e}"))?;
    Ok(())
}

/// Settings > Cloud > "Upload speed": at most this many Mbit/s for all uploads together (0 = no limit)
static UP_LIMIT: AtomicU64 = AtomicU64::new(0);
pub fn set_up_limit(mbps: u32) { UP_LIMIT.store(mbps as u64, Ordering::Relaxed); }
pub fn up_limit() -> u32 { UP_LIMIT.load(Ordering::Relaxed) as u32 }

/// Holds an upload back so that all of them together stay under the limit: one shared budget that fills at the limit's
/// speed (at most a quarter second of it saved up), and every `n` bytes sent are taken from it first.
pub fn throttle(n: usize) {
    let mbps = UP_LIMIT.load(Ordering::Relaxed);
    if mbps == 0 || n == 0 { return; }
    let rate = mbps as f64 * 125_000.0;
    static BUDGET: std::sync::Mutex<Option<(std::time::Instant, f64)>> = std::sync::Mutex::new(None);
    let wait = {
        let mut b = BUDGET.lock().unwrap_or_else(|e| e.into_inner());
        let (t, have) = b.get_or_insert((std::time::Instant::now(), 0.0));
        let now = std::time::Instant::now();
        *have = (*have + now.duration_since(*t).as_secs_f64() * rate).min(rate / 4.0) - n as f64;
        *t = now;
        if *have < 0.0 { -*have / rate } else { 0.0 }
    };
    if wait > 0.0 { std::thread::sleep(Duration::from_secs_f64(wait)); }
}

/// Upload a file with a plain HTTP PUT (Echo Cloud: a presigned link for exactly this file and size).
/// `progress(sent, total)` is called while sending. No overall timeout: big clips on slow connections take long.
/// `stop`: asked while sending; true = abort (the half upload is thrown away by the server)
pub fn put_file(url: &str, path: &Path, progress: impl Fn(u64, u64) + Send + 'static, stop: impl Fn() -> bool + Send + 'static) -> Result<(), String> {
    let (url, path) = (url.to_string(), path.to_path_buf());
    off_thread(move || {
        let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
        let f = std::fs::File::open(&path).map_err(|e| e.to_string())?;
        struct Counting<R, F: Fn(u64, u64), S: Fn() -> bool> { inner: R, sent: u64, total: u64, last: u64, cb: F, stop: S }
        impl<R: std::io::Read, F: Fn(u64, u64), S: Fn() -> bool> std::io::Read for Counting<R, F, S> {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if (self.stop)() { return Err(std::io::Error::new(std::io::ErrorKind::Interrupted, "cancelled")); }
                let n = self.inner.read(buf)?;
                throttle(n);
                self.sent += n as u64;
                if self.sent - self.last >= 1 << 20 || self.sent == self.total {
                    self.last = self.sent;
                    (self.cb)(self.sent, self.total);
                }
                Ok(n)
            }
        }
        let body = reqwest::blocking::Body::sized(Counting { inner: std::io::BufReader::with_capacity(1 << 20, f), sent: 0, total: size, last: 0, cb: progress, stop }, size);
        let c = client(None)?;
        let resp = c.put(&url).header("content-length", size.to_string()).body(body).send().map_err(describe)?;
        let code = resp.status().as_u16();
        if code >= 300 {
            let t = resp.text().unwrap_or_default();
            return Err(format!("upload answered {code}: {}", t.chars().take(300).collect::<String>()));
        }
        Ok(())
    })
}

/// One connection for the parts of an upload (partup.rs; never used on an async thread).
pub struct PartClient(reqwest::blocking::Client);

/// A part is 8 MB or a little more: one that takes 20 minutes is stuck.
pub fn part_client() -> Result<PartClient, String> {
    client(Some(Duration::from_secs(1200))).map(PartClient)
}

impl PartClient {
    /// Sends `data` and gives back the answer. Every counter in `sent` grows with what went into the line; `stop` true =
    /// break off.
    pub fn put(&self, url: &str, token: &str, data: Vec<u8>, sent: [Arc<AtomicU64>; 2], stop: impl Fn() -> bool) -> Result<String, String> {
        // the body has to own what it reads, so stopping goes over a flag
        struct Body { data: std::io::Cursor<Vec<u8>>, sent: [Arc<AtomicU64>; 2], halt: Arc<AtomicBool> }
        impl std::io::Read for Body {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if self.halt.load(Ordering::Relaxed) { return Err(std::io::Error::other("cancelled")); }
                let n = std::io::Read::read(&mut self.data, buf)?;
                throttle(n);
                for c in &self.sent { c.fetch_add(n as u64, Ordering::Relaxed); }
                Ok(n)
            }
        }
        let (len, halt) = (data.len() as u64, Arc::new(AtomicBool::new(false)));
        let body = reqwest::blocking::Body::sized(Body { data: std::io::Cursor::new(data), sent, halt: halt.clone() }, len);
        let req = self.0.put(url).header("authorization", format!("Bearer {token}")).header("content-type", "application/octet-stream")
            .header("content-length", len.to_string()).body(body);
        let t = std::thread::spawn(move || {
            let r = req.send().map_err(describe)?;
            let code = r.status().as_u16();
            let text = r.text().unwrap_or_default();
            if code >= 300 { return Err(format!("part answered {code}: {}", text.chars().take(200).collect::<String>())); }
            Ok(text)
        });
        let mut halted: Option<std::time::Instant> = None;
        while !t.is_finished() {
            if stop() {
                halt.store(true, Ordering::Relaxed);
                // a stalled line never asks the body for more, so the flag isn't seen and Cancel hung up to the 20
                // minute limit: stop waiting; the request ends by itself (16 Dec 2026, bug hunt C6)
                if halted.get_or_insert_with(std::time::Instant::now).elapsed() > Duration::from_secs(3) {
                    return Err("cancelled".into());
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        t.join().unwrap_or_else(|_| Err("network request crashed".into()))
    }
}

/// Short reason for the log (DNS, TLS, timeout…).
fn describe(e: reqwest::Error) -> String {
    use std::error::Error;
    // never the address: an upload link carries its signature, and the error ends up on screen and in sent logs
    let e = e.without_url();
    let mut s = e.to_string();
    let mut src = e.source();
    while let Some(x) = src {
        s.push_str(": ");
        s.push_str(&x.to_string());
        src = x.source();
    }
    s
}

#[cfg(test)]
mod thread_tests {
    #[test]
    fn a_refused_thread_is_a_failed_request() {
        assert_eq!(super::off_thread(|| Ok(7)), Ok(7));
        assert_eq!(super::answer::<u8>(Err(std::io::Error::from_raw_os_error(11))).unwrap_err().split(" (").next(), Some("this PC is out of resources"));
    }
}

#[cfg(test)]
mod stall_tests {
    /// 16 Dec 2026: Cancel on a part whose line stalled lets go within seconds (it waited up to 20 minutes)
    #[test]
    fn a_stalled_part_lets_cancel_go() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (_s, _) = l.accept().unwrap(); // takes the connection and never reads: the line stalls
            std::thread::sleep(std::time::Duration::from_secs(30));
        });
        let c = super::part_client().unwrap();
        let t0 = std::time::Instant::now();
        let stop = move || t0.elapsed() > std::time::Duration::from_secs(1);
        let sent = [std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)), std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0))];
        let r = c.put(&format!("http://127.0.0.1:{port}/upload/part"), "t", vec![0u8; 64 << 20], sent, stop);
        assert!(r.is_err());
        assert!(t0.elapsed() < std::time::Duration::from_secs(10), "took {:?}", t0.elapsed());
    }
}
