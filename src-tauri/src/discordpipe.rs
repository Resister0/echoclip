//! The way to the local Discord app: finding it, calling it, one answer for each message. What Echo tells it is in the app's discord.rs.
//! Linux $XDG_RUNTIME_DIR/discord-ipc-N (+ Flatpak/Snap Discord paths), Windows \\.\pipe\discord-ipc-N.
//! Frame = op (u32 LE) + length (u32 LE) + JSON. op 0 = handshake, op 1 = command, op 2 = close.

use std::io::{Error, ErrorKind, Read, Result, Write};
use std::time::Duration;

#[cfg(unix)]
pub type Pipe = std::os::unix::net::UnixStream;
#[cfg(windows)]
pub type Pipe = std::fs::File;

/// how long Discord may take for an answer. Without a limit an Echo that starts with the PC, before Discord is ready, waited for ever and
/// showed no status until its next start (Windows, 25 Dec 2026)
const PATIENCE: Duration = Duration::from_secs(5);

/// Everywhere a Discord may listen, the usual one first. Several can run, and one that is still starting takes the call without answering
pub fn places() -> Vec<String> {
    #[cfg(unix)]
    {
        let base = std::env::var("XDG_RUNTIME_DIR").or_else(|_| std::env::var("TMPDIR")).unwrap_or_else(|_| "/tmp".into());
        // inside a Flatpak XDG_RUNTIME_DIR is the sandbox's; the host's is /run/user/<uid>
        // SAFETY: getuid takes nothing and can't fail.
        let mut dirs = vec![base, format!("/run/user/{}", unsafe { libc_getuid() })];
        dirs.dedup();
        let subs = ["", "app/com.discordapp.Discord/", "app/dev.vencord.Vesktop/", "snap.discord/", ".flatpak/com.discordapp.Discord/xdg-run/"];
        dirs.iter().flat_map(|d| subs.iter().flat_map(move |s| (0..10).map(move |i| format!("{d}/{s}discord-ipc-{i}")))).collect()
    }
    #[cfg(windows)]
    (0..10).map(|i| format!(r"\\.\pipe\discord-ipc-{i}")).collect()
}

fn open(at: &str) -> Result<Pipe> {
    #[cfg(unix)]
    {
        let s = Pipe::connect(at)?;
        let _ = (s.set_read_timeout(Some(PATIENCE)), s.set_write_timeout(Some(PATIENCE)));
        Ok(s)
    }
    #[cfg(windows)]
    std::fs::OpenOptions::new().read(true).write(true).open(at)
}

/// A Discord that took the call
#[derive(Debug)]
pub struct Found {
    pub pipe: Pipe,
    /// the ones before it that are there but didn't take it: the usual one may only have been slow, so it's asked again later
    pub before: Vec<String>,
}

/// The first Discord that answers, or what went wrong with each that is there (none = Discord isn't running)
pub fn connect(places: &[String], id: &str) -> std::result::Result<Found, Vec<String>> {
    let (mut why, mut before, mut silent) = (vec![], vec![], 0);
    for at in places {
        let e = match open(at) {
            // nothing there; on Linux also the file of a Discord that is gone
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused | ErrorKind::NotADirectory) => continue,
            // there, and it doesn't let Echo in: started as administrator, or busy with somebody else's call
            Err(e) => e,
            Ok(mut pipe) => match send(&mut pipe, 0, &serde_json::json!({ "v": 1, "client_id": id })) {
                Ok(_) => return Ok(Found { pipe, before }),
                Err(e) => {
                    silent += 1;
                    e
                }
            },
        };
        why.push(e.to_string());
        before.push(at.clone());
        if silent >= 3 { break; }
    }
    Err(why)
}

/// Fills `buf` within PATIENCE. A pipe on Windows has no time limit of its own: only what is there already is read.
fn read(p: &mut Pipe, buf: &mut [u8]) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        let since = std::time::Instant::now();
        loop {
            let mut there = 0u32;
            // SAFETY: asks Echo's own open pipe how much is waiting; only `there` is written.
            unsafe { windows::Win32::System::Pipes::PeekNamedPipe(windows::Win32::Foundation::HANDLE(p.as_raw_handle()), None, 0, None, Some(&mut there), None) }
                .map_err(|_| Error::last_os_error())?;
            if there as usize >= buf.len() { break; }
            if since.elapsed() > PATIENCE { return Err(Error::new(ErrorKind::TimedOut, "no answer")); }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    p.read_exact(buf)
}

#[cfg(unix)]
extern "C" {
    #[link_name = "getuid"]
    fn libc_getuid() -> u32;
}

pub fn send(p: &mut Pipe, op: u32, body: &serde_json::Value) -> Result<serde_json::Value> {
    let data = body.to_string();
    let mut frame = Vec::with_capacity(8 + data.len());
    frame.extend_from_slice(&op.to_le_bytes());
    frame.extend_from_slice(&(data.len() as u32).to_le_bytes());
    frame.extend_from_slice(data.as_bytes());
    p.write_all(&frame)?;
    // every frame gets an answer; read it so the pipe never fills up
    let mut head = [0u8; 8];
    read(p, &mut head)?;
    let rop = u32::from_le_bytes(head[0..4].try_into().unwrap_or([0; 4]));
    let len = u32::from_le_bytes(head[4..8].try_into().unwrap_or([0; 4])) as usize;
    if len > 1 << 20 {
        return Err(Error::other("answer too big"));
    }
    let mut buf = vec![0u8; len];
    read(p, &mut buf)?;
    let v: serde_json::Value = serde_json::from_slice(&buf).unwrap_or_default();
    if rop == 2 {
        return Err(Error::other(format!("Discord closed the connection: {v}")));
    }
    if v["evt"] == "ERROR" {
        return Err(Error::other(format!("Discord said: {}", v["data"])));
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[derive(Clone, Copy, PartialEq)]
    enum Kind {
        /// answers every message
        Good,
        /// takes the call and hangs up
        HangsUp,
        /// takes the call and says nothing, like one that is still starting
        Silent,
    }

    /// the other end: reads messages and answers them the way `kind` does
    fn talk(mut s: impl Read + Write, kind: Kind) {
        if kind == Kind::HangsUp { return; }
        let mut head = [0u8; 8];
        while s.read_exact(&mut head).is_ok() {
            let mut body = vec![0u8; u32::from_le_bytes(head[4..].try_into().unwrap()) as usize];
            s.read_exact(&mut body).unwrap();
            if kind == Kind::Silent { std::thread::sleep(PATIENCE * 3); }
            let said = br#"{"cmd":"DISPATCH","evt":"READY"}"#;
            // in two halves: an answer may come in pieces
            let _ = s.write_all(&[&1u32.to_le_bytes()[..], &(said.len() as u32).to_le_bytes(), &said[..5]].concat());
            std::thread::sleep(Duration::from_millis(120));
            if s.write_all(&said[5..]).is_err() { return; }
        }
    }

    #[cfg(unix)]
    fn place(n: u32) -> String {
        let dir = std::env::temp_dir().join(format!("echo_discord_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(format!("{:?}-discord-ipc-{n}", std::thread::current().id())).to_string_lossy().into_owned()
    }
    #[cfg(windows)]
    fn place(n: u32) -> String { format!(r"\\.\pipe\echo-test-{}-{:?}-{n}", std::process::id(), std::thread::current().id()) }

    #[cfg(unix)]
    fn discord(at: &str, kind: Kind) {
        let l = std::os::unix::net::UnixListener::bind(at).unwrap();
        std::thread::spawn(move || l.incoming().flatten().for_each(|s| drop(std::thread::spawn(move || talk(s, kind)))));
    }
    #[cfg(windows)]
    fn discord(at: &str, kind: Kind) {
        use std::os::windows::io::FromRawHandle;
        use windows::Win32::{Storage::FileSystem::PIPE_ACCESS_DUPLEX, System::Pipes::*};
        let name: Vec<u16> = at.encode_utf16().chain([0]).collect();
        let (ready, up) = std::sync::mpsc::channel();
        std::thread::spawn(move || loop {
            // SAFETY: a test's own pipe; the handle goes to exactly one File, which closes it.
            let s = unsafe {
                let h = CreateNamedPipeW(windows::core::PCWSTR(name.as_ptr()), PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE | PIPE_WAIT, 8, 65536, 65536, 0, None);
                assert!(!h.is_invalid());
                let _ = ready.send(());
                let _ = ConnectNamedPipe(h, None); // an error when somebody was quicker: connected all the same
                std::fs::File::from_raw_handle(h.0)
            };
            std::thread::spawn(move || talk(s, kind));
        });
        up.recv().unwrap();
    }

    fn call(at: &[String]) -> std::result::Result<Found, Vec<String>> { connect(at, "1") }

    #[test]
    fn a_discord_that_hangs_up_doesnt_hide_the_next_one() {
        let at = [place(0), place(1), place(2)];
        discord(&at[0], Kind::HangsUp);
        assert_eq!(call(&at).unwrap_err().len(), 1, "it runs, and says why it didn't work");
        discord(&at[2], Kind::Good);
        let mut f = call(&at).unwrap();
        assert_eq!(f.before, [at[0].clone()], "asked again later");
        for _ in 0..3 { send(&mut f.pipe, 1, &serde_json::json!({ "cmd": "SET_ACTIVITY" })).unwrap(); }
    }

    #[test]
    fn a_silent_discord_is_waited_for_a_moment_only() {
        let at = [place(0), place(1)];
        discord(&at[0], Kind::Silent);
        discord(&at[1], Kind::Good);
        let t = Instant::now();
        assert_eq!(call(&at).unwrap().before.len(), 1);
        assert!((PATIENCE..PATIENCE + Duration::from_secs(4)).contains(&t.elapsed()), "{:?}", t.elapsed());
    }

    #[test]
    fn no_discord_is_no_error() {
        assert_eq!(call(&[place(8), place(9)]).unwrap_err(), Vec::<String>::new());
    }

    /// there, but it doesn't let Echo in: that isn't "Discord isn't running"
    #[cfg(unix)]
    #[test]
    fn a_locked_discord_is_told_apart_from_none() {
        use std::os::unix::fs::PermissionsExt;
        let at = place(5);
        discord(&at, Kind::Good);
        std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o0)).unwrap();
        // SAFETY: getuid takes nothing and can't fail.
        if unsafe { libc_getuid() } != 0 { assert_eq!(call(&[at]).unwrap_err().len(), 1); }
    }
    #[cfg(windows)]
    #[test]
    fn a_busy_discord_is_told_apart_from_none() {
        use windows::Win32::{Storage::FileSystem::PIPE_ACCESS_DUPLEX, System::Pipes::*};
        let at = place(5);
        let name: Vec<u16> = at.encode_utf16().chain([0]).collect();
        // SAFETY: a test's own pipe with room for one call, open until the test's end.
        let _h = unsafe { CreateNamedPipeW(windows::core::PCWSTR(name.as_ptr()), PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE | PIPE_WAIT, 1, 65536, 65536, 0, None) };
        let _first = open(&at).unwrap();
        assert_eq!(call(&[at]).unwrap_err().len(), 1);
    }

    #[test]
    fn the_usual_place_comes_first() {
        let p = places();
        assert!(p[0].ends_with("discord-ipc-0") && p.len() >= 10);
        #[cfg(unix)]
        assert!(p.iter().any(|x| x.contains("com.discordapp.Discord")));
    }
}
