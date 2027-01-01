//! Where an update is loaded from (28 Dec 2026): our own storage first, GitHub when that doesn't work. GitHub's server near somebody often
//! has to fetch a new release from America first, and the first people after a release waited minutes. GitHub stays behind it for the
//! networks that slow Cloudflare down or block it (Russia, Spain during football), and for the day our copy is missing.
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

use crate::netget::{self, End, Start};
use crate::setup::Update;

/// our storage gets half a minute to bring the first MB. A blocked network lets 16 KB through and then nothing
const START: Start = Start { within: Duration::from_secs(30), bytes: 1 << 20 };
/// it didn't work once: this run stays with GitHub, or every new try would wait for it again
static LEFT: AtomicBool = AtomicBool::new(false);

/// the server's answer -> what is on offer. A server or a build without our copy says no "own"
pub fn offer(v: &serde_json::Value) -> Update {
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    Update { version: s("version"), url: s("url"), own: s("own"), signature: s("signature") }
}

/// Is our address tried at all? An Echo that keeps ending in its first minute (`looping`) has no half minute for that
fn first(own: &str, looping: bool) -> Option<&str> {
    Some(own).filter(|o| !o.is_empty() && !looping)
}

/// Loads the update to `f` and checks it (`good` = its signature). Blocking
pub fn load(u: &Update, f: &Path, good: &dyn Fn(&Path) -> Result<(), String>, on: &mut dyn FnMut(u64, u64)) -> Result<(), String> {
    from(first(&u.own, crate::crashmark::crash_loop()), &u.url, f, (START, netget::QUIET, Duration::from_secs(2)), &LEFT, good, on)
}

/// `times`: what our address has to bring, how long without a byte is a dead connection, the pause between two tries
fn from(own: Option<&str>, url: &str, f: &Path, times: (Start, Duration, Duration), left: &AtomicBool, good: &dyn Fn(&Path) -> Result<(), String>, on: &mut dyn FnMut(u64, u64)) -> Result<(), String> {
    let log = |t: String| crate::lib_net::log_line(&format!("update: {t}"));
    let (start, quiet, pause) = times;
    let c = crate::lib_net::client(Some(quiet))?;
    let mut get = |a: &str, start: Option<Start>| {
        let since = Instant::now();
        let (bytes, broke) = netget::to_file_from(&c, a, f, pause, start, on)?;
        log(format!("from {}: {}", a.split('/').nth(2).unwrap_or(a), netget::took(bytes, since, broke)));
        Ok::<(), (String, End)>(())
    };
    let wrong = |e: String| {
        let _ = std::fs::remove_file(f);
        log(format!("signature check failed: {e}"));
    };
    if let Some(own) = own.filter(|_| !left.load(Relaxed)) {
        match get(own, Some(start)) {
            Ok(()) => match good(f) {
                Ok(()) => return Ok(()),
                Err(e) => wrong(e),
            },
            // a full disk is full for GitHub's file too
            Err((e, End::Disk)) => return Err(crate::updrun::didnt_load(e)),
            Err((e, _)) => log(e),
        }
        left.store(true, Relaxed);
        log("now from GitHub".into());
    }
    get(url, None).map_err(|(e, _)| crate::updrun::didnt_load(e))?;
    good(f).map_err(|e| {
        wrong(e);
        "The update wasn't installed because its signature didn't match".into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netget::tests::{file, serve};

    type Asked = std::sync::Arc<std::sync::Mutex<Vec<Option<u64>>>>;
    fn whole() -> (String, Asked) {
        serve(|_, _| ("200 OK\r\netag: \"a\"\r\ncontent-length: 300000".into(), file()))
    }
    fn says(head: &'static str, body: &'static [u8]) -> (String, Asked) {
        serve(move |_, _| (head.into(), body.to_vec()))
    }
    /// a server that sends `piece` bytes every `every` ms until `all` are out, then says nothing more and keeps the line open
    fn drip(piece: usize, every: u64, all: usize) -> String {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/f", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for s in l.incoming() {
                std::thread::spawn(move || {
                    let mut s = s.unwrap();
                    let _ = s.read(&mut [0; 4096]);
                    let _ = s.write_all(b"HTTP/1.1 200 OK\r\netag: \"a\"\r\ncontent-length: 300000\r\nconnection: close\r\n\r\n");
                    for p in file()[..all].chunks(piece) {
                        let _ = s.write_all(p);
                        std::thread::sleep(Duration::from_millis(every));
                    }
                    if all < 300_000 {
                        std::thread::sleep(Duration::from_secs(20));
                    }
                });
            }
        });
        url
    }
    fn good(f: &Path) -> Result<(), String> {
        (std::fs::read(f).unwrap() == file()).then_some(()).ok_or_else(|| "other bytes".into())
    }
    /// 50 KB in the first 1.5 s, dead after a second without a byte
    fn try_it(own: &str, url: &str, left: &AtomicBool) -> (Result<(), String>, bool) {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let f = std::env::temp_dir().join(format!("echo-updget-{}-{}", std::process::id(), N.fetch_add(1, Relaxed)));
        let ms = Duration::from_millis;
        let r = from(Some(own), url, &f, (Start { within: ms(1500), bytes: 50_000 }, ms(1000), ms(5)), left, &good, &mut |_, _| {});
        let there = f.exists();
        let _ = std::fs::remove_file(&f);
        (r, there)
    }
    fn count(a: &Asked) -> usize {
        a.lock().unwrap().len()
    }

    #[test]
    fn our_own_copy_is_enough() {
        let ((own, _), (git, asked), left) = (whole(), whole(), AtomicBool::new(false));
        assert_eq!(try_it(&own, &git, &left), (Ok(()), true));
        assert_eq!((count(&asked), left.load(Relaxed)), (0, false));
    }

    /// whatever is wrong with our address, the update comes from GitHub, and the next one in this run goes there at once
    #[test]
    fn a_bad_address_of_ours_goes_to_github() {
        let closed = format!("http://{}/f", std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap());
        let bad = [
            ("tidied up", says("404 Not Found\r\ncontent-length: 0", b"").0),
            ("a rule against us", says("403 Forbidden\r\ncontent-length: 4", b"nope").0),
            ("a broken server", says("503 Service Unavailable\r\ncontent-length: 0", b"").0),
            ("nobody there", closed),
            ("other bytes", says("200 OK\r\netag: \"a\"\r\ncontent-length: 5", b"other").0),
            ("never a word", drip(1, 0, 0)),
            ("16 KB, then nothing", drip(16_000, 0, 16_000)),
            ("a crawl", drip(1000, 50, 300_000)),
        ];
        for (what, own) in bad {
            let ((git, asked), left) = (whole(), AtomicBool::new(false));
            let since = Instant::now();
            assert_eq!(try_it(&own, &git, &left), (Ok(()), true), "{what}");
            assert!(since.elapsed() < Duration::from_secs(6), "{what}: {:?}", since.elapsed());
            assert_eq!((count(&asked), left.load(Relaxed)), (1, true), "{what}");
        }
        let ((own, ours), (git, asked), left) = (whole(), whole(), AtomicBool::new(true));
        assert_eq!(try_it(&own, &git, &left), (Ok(()), true));
        assert_eq!((count(&ours), count(&asked)), (0, 1));
    }

    /// a slow line that keeps going stays where it is: GitHub could be slower still
    #[test]
    fn a_slow_line_is_not_moved() {
        let ((git, asked), left) = (whole(), AtomicBool::new(false));
        assert_eq!(try_it(&drip(12_000, 100, 300_000), &git, &left), (Ok(()), true));
        assert_eq!((count(&asked), left.load(Relaxed)), (0, false));
    }

    /// after a good start our address gets every try a broken line gets, and goes on where it stopped
    #[test]
    fn a_line_that_breaks_later_goes_on_with_ours() {
        let (own, ours) = serve(|n, from| match (n, from) {
            (0, _) => ("200 OK\r\netag: \"a\"\r\ncontent-length: 300000".into(), file()[..150_000].to_vec()),
            (2, Some(at)) => (format!("206 Partial Content\r\netag: \"a\"\r\ncontent-range: bytes {at}-299999/300000\r\ncontent-length: {}", 300_000 - at), file()[at as usize..].to_vec()),
            _ => ("503 Service Unavailable\r\ncontent-length: 0".into(), vec![]),
        });
        let ((git, asked), left) = (whole(), AtomicBool::new(false));
        assert_eq!(try_it(&own, &git, &left), (Ok(()), true));
        assert_eq!((count(&asked), ours.lock().unwrap().clone()), (0, vec![None, Some(150_000), Some(150_000)]));
    }

    /// a network that begins to block us in the middle: a little comes with every try, but it's given up after five of them
    #[test]
    fn a_block_that_starts_later_goes_to_github() {
        let (own, ours) = serve(|_, from| match from {
            None => ("200 OK\r\netag: \"a\"\r\ncontent-length: 300000".into(), file()[..150_000].to_vec()),
            Some(at) => (format!("206 Partial Content\r\netag: \"a\"\r\ncontent-range: bytes {at}-299999/300000\r\ncontent-length: {}", 300_000 - at), file()[at as usize..at as usize + 1000].to_vec()),
        });
        let ((git, asked), left) = (whole(), AtomicBool::new(false));
        assert_eq!(try_it(&own, &git, &left), (Ok(()), true));
        assert_eq!((count(&ours), count(&asked), left.load(Relaxed)), (6, 1, true));
    }

    /// both dead, or GitHub's file isn't the one on offer any more: said once, no file is left, nothing loads for ever
    #[test]
    fn when_github_fails_too_it_says_so() {
        let ((own, _), left) = (says("404 Not Found\r\ncontent-length: 0", b""), AtomicBool::new(false));
        let (git, asked) = says("404 Not Found\r\ncontent-length: 0", b"");
        assert!(try_it(&own, &git, &left).0.unwrap_err().contains("didn't finish downloading"));
        assert_eq!(count(&asked), 1);
        let (git, asked) = says("200 OK\r\netag: \"b\"\r\ncontent-length: 5", b"other");
        assert_eq!(try_it(&own, &git, &left), (Err("The update wasn't installed because its signature didn't match".into()), false));
        assert_eq!(count(&asked), 1);
    }

    /// a file that can't be written is no reason to load it a second time
    #[test]
    fn a_disk_fault_does_not_go_to_github() {
        let ((own, _), (git, asked), left) = (whole(), whole(), AtomicBool::new(false));
        // one that can't be made, and one that is full while it is written
        let mut files = vec![std::env::temp_dir().join("echo-updget-no-such-folder").join("f")];
        if cfg!(target_os = "linux") {
            files.push("/dev/full".into());
        }
        for f in files {
            let r = from(Some(&own), &git, &f, (START, netget::QUIET, Duration::ZERO), &left, &good, &mut |_, _| {});
            assert!(r.is_err(), "{f:?}");
        }
        assert_eq!((count(&asked), left.load(Relaxed)), (0, false));
    }

    #[test]
    fn our_address_is_tried_unless_echo_keeps_ending_at_once() {
        assert_eq!((first("x", false), first("x", true), first("", false)), (Some("x"), None, None));
    }

    #[test]
    fn the_servers_answer_with_and_without_our_address() {
        let v = serde_json::json!({ "version": "2.0.70", "url": "https://github.com/x/Echo-Setup.exe", "signature": "s", "own": "https://files.echoclip.link/app/y/Echo-Setup.exe" });
        let u = offer(&v);
        assert_eq!((u.version.as_str(), u.own.as_str(), u.signature.as_str()), ("2.0.70", "https://files.echoclip.link/app/y/Echo-Setup.exe", "s"));
        assert_eq!((offer(&serde_json::json!({ "version": "2.0.70", "url": "u" })).own, offer(&serde_json::json!({ "own": 7 })).own), (String::new(), String::new()));
    }
}
