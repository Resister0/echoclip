//! Loads a big file (an update, a clip) to the disk. A connection that stops goes on where it broke off instead of from the start:
//! an update is 130 MB. No window code in here; whoever wants to show how far it is gets told.
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use reqwest::blocking::Client;
use reqwest::header::{CONTENT_RANGE, ETAG, IF_RANGE, RANGE};

/// so long without a single byte = that connection is dead
pub const QUIET: Duration = Duration::from_secs(20);
/// tries in a row that brought nothing, before anything came
const EMPTY_TRIES: u32 = 3;
const TRIES: u32 = 60;
/// once a part is here: so many pauses without a new byte (90 s with the usual 2 s). A router that starts again takes a minute
const PATIENCE: u32 = 45;
/// tries in a row that brought a little and then nothing, for an address with another one behind it: a network that began to block it
const THIN_TRIES: u32 = 5;

/// "bytes 100-199/200" -> (100, 200)
fn range(h: &str) -> Option<(u64, u64)> {
    let (part, all) = h.strip_prefix("bytes ")?.split_once('/')?;
    Some((part.split_once('-')?.0.parse().ok()?, all.parse().ok()?))
}

struct Got {
    have: u64,
    /// the server's mark of this very file: the rest of another one must not be put behind it
    mark: Option<String>,
}

/// why a try ended
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum End {
    /// the connection: asking again can help
    Broke,
    /// this address says no, or brings next to nothing
    Refused,
    /// this PC can't write the file, wherever it comes from
    Disk,
}

/// For an address that has another one behind it: this much has to be here after so long, and until then a single fault is enough to give
/// up. Looked at once, at the start: a line that is only slow is no reason to go elsewhere, it would be slow there too.
#[derive(Clone, Copy)]
pub struct Start {
    pub within: Duration,
    pub bytes: u64,
}

fn go(c: &Client, url: &str, f: &mut std::fs::File, g: &mut Got, too_slow: &dyn Fn(u64) -> bool, on: &mut dyn FnMut(u64, u64)) -> Result<u64, (String, End)> {
    let mut ask = c.get(url);
    match &g.mark {
        Some(m) if g.have > 0 => ask = ask.header(RANGE, format!("bytes={}-", g.have)).header(IF_RANGE, m),
        _ => g.have = 0,
    }
    let mut r = ask.send().map_err(|e| (crate::lib_net::describe(e), End::Broke))?;
    let code = r.status().as_u16();
    if !r.status().is_success() {
        return Err((format!("{url} answered {code}"), if code / 100 == 4 { End::Refused } else { End::Broke }));
    }
    let head = |n| r.headers().get(n).and_then(|v| v.to_str().ok());
    let all = match (code, head(CONTENT_RANGE).and_then(range)) {
        // the mark is compared here too: GitHub sends the rest of a new file as well, whatever IF_RANGE says (tried 27 Dec 2026)
        (206, Some((from, all))) if from == g.have && head(ETAG) == g.mark.as_deref() => all,
        (206, _) => {
            g.mark = None;
            return Err((format!("{url} sent another part than asked for"), End::Broke));
        }
        // the whole file again: another one by now, or a server that can't send parts
        _ => {
            g.have = 0;
            // a weak mark ("W/...") doesn't promise the same bytes
            g.mark = head(ETAG).filter(|m| m.starts_with('"')).map(String::from);
            r.content_length().unwrap_or(0)
        }
    };
    let disk = |e: std::io::Error| (e.to_string(), End::Disk);
    f.set_len(g.have).map_err(disk)?;
    f.seek(SeekFrom::Start(g.have)).map_err(disk)?;
    let mut buf = vec![0u8; 128 * 1024];
    loop {
        let n = r.read(&mut buf).map_err(|e| (format!("download of {url} broke off: {e}"), End::Broke))?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n]).map_err(disk)?;
        g.have += n as u64;
        on(g.have, all);
        if too_slow(g.have) {
            return Err((format!("{url} brought only {} bytes so far", g.have), End::Refused));
        }
    }
    if all > 0 && g.have != all {
        return Err((format!("download of {url} broke off: {} of {all} bytes", g.have), End::Broke));
    }
    Ok(g.have)
}

/// Blocking. `on(so far, all of it)` comes with every piece; all = 0 when the server doesn't say. Ok = the size and how often it broke off.
pub fn to_file(c: &Client, url: &str, to: &Path, pause: Duration, on: &mut dyn FnMut(u64, u64)) -> Result<(u64, u32), String> {
    to_file_from(c, url, to, pause, None, on).map_err(|(e, _)| e)
}

/// The same for an address with another one behind it (`Start`), and it says what kind of fault it was
pub fn to_file_from(c: &Client, url: &str, to: &Path, pause: Duration, start: Option<Start>, on: &mut dyn FnMut(u64, u64)) -> Result<(u64, u32), (String, End)> {
    let mut f = std::fs::File::create(to).map_err(|e| (e.to_string(), End::Disk))?;
    // the most that was here at once: a try that starts over isn't judged by its own beginning again
    let (since, best) = (Instant::now(), std::cell::Cell::new(0));
    let too_slow = |have: u64| {
        best.set(have.max(best.get()));
        start.is_some_and(|s| best.get() < s.bytes && since.elapsed() >= s.within)
    };
    let mut g = Got { have: 0, mark: None };
    let (mut empty, mut last) = (0, String::new());
    let (mut came, mut thin) = (Instant::now(), 0);
    for broke in 0..TRIES {
        let before = g.have;
        match go(c, url, &mut f, &mut g, &too_slow, on) {
            Ok(n) => return Ok((n, broke)),
            Err((e, End::Broke)) if start.is_none_or(|s| best.get() >= s.bytes) => last = e,
            Err(e) => return Err(e),
        }
        if let (Some(s), n @ 1..) = (start, g.have.saturating_sub(before)) {
            thin = if n < s.bytes { thin + 1 } else { 0 };
            if thin >= THIN_TRIES {
                break;
            }
        }
        // without a mark the next try starts over, so what came doesn't count
        if g.have > before && g.mark.is_some() {
            (empty, came) = (0, Instant::now());
        } else {
            empty += 1;
        }
        let part = g.have > 0 && g.mark.is_some();
        if empty >= EMPTY_TRIES && !(part && came.elapsed() < pause * PATIENCE) {
            break;
        }
        std::thread::sleep(pause);
    }
    Err((last, End::Broke))
}

/// "131 MB in 74 s (1.8 MB/s)", for the log
pub fn took(bytes: u64, since: Instant, broke: u32) -> String {
    let (mb, s) = (bytes as f64 / 1048576.0, since.elapsed().as_secs_f64().max(0.1));
    let again = if broke > 0 { format!(", the connection broke off {broke} times") } else { String::new() };
    format!("{mb:.0} MB in {s:.0} s ({:.1} MB/s){again}", mb / s)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};

    /// a server on this PC; `answer(n, from)` = the head and the bytes of answer n, which then hangs up. Returns what was asked for.
    pub fn serve(answer: impl Fn(usize, Option<u64>) -> (String, Vec<u8>) + Send + 'static) -> (String, std::sync::Arc<std::sync::Mutex<Vec<Option<u64>>>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/f", l.local_addr().unwrap());
        let asked = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let seen = asked.clone();
        std::thread::spawn(move || {
            for (n, s) in l.incoming().enumerate() {
                let mut s = s.unwrap();
                let mut from = None;
                for line in BufReader::new(s.try_clone().unwrap()).lines() {
                    let line = line.unwrap().to_lowercase();
                    if let Some(x) = line.strip_prefix("range: bytes=") {
                        from = x.trim_end_matches('-').parse().ok();
                    }
                    if line.is_empty() {
                        break;
                    }
                }
                seen.lock().unwrap().push(from);
                let (head, body) = answer(n, from);
                let _ = s.write_all(format!("HTTP/1.1 {head}\r\nconnection: close\r\n\r\n").as_bytes()).and_then(|_| s.write_all(&body));
            }
        });
        (url, asked)
    }
    fn load(url: &str, name: &str) -> (Result<(u64, u32), String>, Vec<u8>, (u64, u64)) {
        let f = std::env::temp_dir().join(format!("echo-netget-{}-{name}", std::process::id()));
        let mut last = (0, 0);
        let c = crate::lib_net::client(Some(Duration::from_secs(5))).unwrap();
        let r = to_file(&c, url, &f, Duration::from_millis(5), &mut |a, b| last = (a, b));
        let b = std::fs::read(&f).unwrap_or_default();
        let _ = std::fs::remove_file(&f);
        (r, b, last)
    }
    pub fn file() -> Vec<u8> {
        (0..300_000u32).map(|i| (i % 251) as u8).collect()
    }

    /// it broke off five times: every time it went on from there, and the file is right
    #[test]
    fn a_broken_download_goes_on_where_it_stopped() {
        let (url, asked) = serve(|_, from| {
            let (b, at) = (file(), from.unwrap_or(0) as usize);
            let piece = b[at..(at + 50_000).min(b.len())].to_vec();
            let head = if at == 0 { "200 OK".into() } else { format!("206 Partial Content\r\ncontent-range: bytes {at}-{}/{}", b.len() - 1, b.len()) };
            (format!("{head}\r\netag: \"a\"\r\ncontent-length: {}", b.len() - at), piece)
        });
        let (r, b, last) = load(&url, "on");
        assert_eq!(r, Ok((300_000, 5)));
        assert!(b == file());
        assert_eq!(last, (300_000, 300_000));
        assert_eq!(*asked.lock().unwrap(), [None, Some(50_000), Some(100_000), Some(150_000), Some(200_000), Some(250_000)]);
    }

    /// another file by now (the server sends all of it), and a server without a mark: from the start, never two files in one
    #[test]
    fn another_file_starts_over() {
        for mark in ["etag: \"new\"\r\n", ""] {
            let (url, _) = serve(move |n, _| if n == 0 { (format!("200 OK\r\n{mark}content-length: 9000"), vec![7; 4000]) } else { (format!("200 OK\r\n{mark}content-length: 300000"), file()) });
            let (r, b, _) = load(&url, if mark.is_empty() { "plain" } else { "new" });
            assert_eq!(r, Ok((300_000, 1)));
            assert!(b == file());
        }
    }

    /// GitHub's way: the rest of another file, although only the same one was asked for
    #[test]
    fn the_rest_of_another_file_is_not_taken() {
        let (url, asked) = serve(|n, from| match (n, from) {
            (0, _) => ("200 OK\r\netag: \"old\"\r\ncontent-length: 300000".into(), vec![7; 4000]),
            (_, Some(at)) => (format!("206 Partial Content\r\netag: \"new\"\r\ncontent-range: bytes {at}-299999/300000\r\ncontent-length: {}", 300_000 - at), file()[at as usize..].to_vec()),
            _ => ("200 OK\r\netag: \"new\"\r\ncontent-length: 300000".into(), file()),
        });
        let (r, b, _) = load(&url, "github");
        assert_eq!(r, Ok((300_000, 2)));
        assert!(b == file());
        assert_eq!(*asked.lock().unwrap(), [None, Some(4000), None]);
    }

    #[test]
    fn it_gives_up_when_nothing_comes() {
        let (url, asked) = serve(|_, _| ("404 Not Found\r\ncontent-length: 0".into(), vec![]));
        assert!(load(&url, "404").0.unwrap_err().ends_with("answered 404"));
        assert_eq!(asked.lock().unwrap().len(), 1);
        let (url, asked) = serve(|_, _| ("200 OK\r\netag: \"a\"\r\ncontent-length: 9".into(), vec![]));
        assert!(load(&url, "empty").0.is_err());
        assert_eq!(asked.lock().unwrap().len(), 3);
    }

    /// the internet was gone for a while in the middle: six tries for nothing don't throw away what is here already
    #[test]
    fn a_longer_break_in_the_middle_is_waited_out() {
        let half = |ends: bool| serve(move |n, from| match (n, from) {
            (0, _) => ("200 OK\r\netag: \"a\"\r\ncontent-length: 300000".into(), file()[..100_000].to_vec()),
            (7.., Some(at)) if ends => (format!("206 Partial Content\r\netag: \"a\"\r\ncontent-range: bytes {at}-299999/300000\r\ncontent-length: {}", 300_000 - at), file()[at as usize..].to_vec()),
            _ => ("503 Service Unavailable\r\ncontent-length: 0".into(), vec![]),
        });
        let (r, b, _) = load(&half(true).0, "break");
        assert_eq!(r, Ok((300_000, 7)));
        assert!(b == file());
        assert!(load(&half(false).0, "gone").0.is_err(), "and it does give up some time");
    }

    /// How fast the real way is, with the longest wait between two pieces: ECHO_GET_URL=<address> ECHO_GET_TIMES=3
    #[test]
    #[ignore]
    fn how_fast() {
        let url = std::env::var("ECHO_GET_URL").unwrap();
        let c = crate::lib_net::client(Some(QUIET)).unwrap();
        let f = std::env::temp_dir().join(format!("echo-netget-{}-fast", std::process::id()));
        for _ in 0..std::env::var("ECHO_GET_TIMES").map_or(1, |n| n.parse().unwrap()) {
            let (since, mut at, mut first, mut wait) = (Instant::now(), Instant::now(), None, Duration::ZERO);
            let r = to_file(&c, &url, &f, Duration::from_secs(2), &mut |_, _| {
                first.get_or_insert(since.elapsed());
                wait = wait.max(at.elapsed());
                at = Instant::now();
            });
            println!("{} first piece {first:?} longest wait {wait:?}", r.map_or_else(|e| e, |(n, b)| took(n, since, b)));
        }
        let _ = std::fs::remove_file(&f);
    }

    #[test]
    fn a_range_is_read() {
        assert_eq!(range("bytes 100-199/200"), Some((100, 200)));
        assert_eq!((range("bytes 100-199/*"), range("x")), (None, None));
    }
}
