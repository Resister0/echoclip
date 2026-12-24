//! Linux: sound from the sound server through `parec` (the desktop, the mic, a voice chat device). When parec ends by itself -
//! the sound server started again, the device went away for a moment - it's opened again. Before 23 Dec 2026 that track stayed
//! silent in every clip until the recorder's next start. The recorder itself goes on: a restart would empty the replay buffer.

use super::audio::{cap_queue, Buf};
use super::log_line;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// before the next try: soon at first, then twice a minute (no sound server at all, a device that never comes back)
fn pause(tries: u32) -> Duration {
    Duration::from_millis(match tries { 0 => 500, 1 => 1000, 2 => 3000, 3 => 10_000, _ => 30_000 })
}

/// parec isn't installed: every clip is silent. The app says it once (rec_core.rs watch loop)
static MISSING: AtomicBool = AtomicBool::new(false);
pub fn take_missing() -> bool {
    static SAID: AtomicBool = AtomicBool::new(false);
    MISSING.swap(false, Ordering::Relaxed) && !SAID.swap(true, Ordering::Relaxed)
}

/// how soon a device that isn't there is asked for again (`open` gave nothing)
const NOTHING: Duration = Duration::from_secs(30);

/// `most`, or until `stop` or `again`
fn wait(most: Duration, stop: &AtomicBool, again: &AtomicBool) {
    let mut left = most;
    while !left.is_zero() && !stop.load(Ordering::Relaxed) && !again.load(Ordering::Relaxed) {
        std::thread::sleep(left.min(Duration::from_millis(100)));
        left = left.saturating_sub(Duration::from_millis(100));
    }
}

/// Fills `buf` until `stop`. `open` = parec on the device to record now, None = there's none right now; `again` = there's another device
/// now: this parec is ended and `open` asked anew (linuxdev.rs)
pub(super) fn run(what: &str, open: &dyn Fn() -> Option<Command>, buf: &Buf, stop: &AtomicBool, again: &AtomicBool, rate: u32, ch: u16) {
    let (mut tries, mut missing) = (0, false);
    while !stop.load(Ordering::Relaxed) {
        again.store(false, Ordering::Relaxed);
        let Some(cmd) = open() else {
            wait(NOTHING, stop, again);
            continue;
        };
        let got = match once(cmd, buf, &|| stop.load(Ordering::Relaxed) || again.load(Ordering::Relaxed), rate, ch) {
            Ok(n) => n,
            Err(e) => {
                if !missing {
                    log_line(&format!("audio: {what} capture needs parec ({}): {e}", crate::linuxutil::install_cmd("pulseaudio-utils")));
                }
                missing = true;
                if e.kind() == std::io::ErrorKind::NotFound {
                    MISSING.store(true, Ordering::Relaxed);
                }
                // looked for again: once it's installed the sound comes without a new start
                wait(NOTHING, stop, again);
                continue;
            }
        };
        if stop.load(Ordering::Relaxed) {
            return;
        }
        if again.load(Ordering::Relaxed) {
            tries = 0;
            continue;
        }
        // a second of sound came: it worked, so this is a new end and not the same one again
        if got >= rate as usize * ch as usize {
            tries = 0;
        }
        if tries == 3 && got == 0 {
            log_line(&format!("audio: {what}: parec gives no sound at all - on PipeWire it needs pipewire-pulse"));
        }
        if tries == 0 {
            log_line(&format!("audio: {what} capture ended by itself (sound server restarted, device gone?) - opening it again"));
        }
        wait(pause(tries), stop, again);
        tries += 1;
    }
}

/// one parec, until it ends or `over`; how many samples came
fn once(mut cmd: Command, buf: &Buf, over: &dyn Fn() -> bool, rate: u32, ch: u16) -> std::io::Result<usize> {
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let Some(mut out) = child.stdout.take() else { return Ok(0) };
    let mut b = vec![0u8; 4096 * 4];
    let mut rest: Vec<u8> = Vec::new();
    let mut got = 0;
    while !over() {
        let n = match out.read(&mut b) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        rest.extend_from_slice(&b[..n]);
        let whole = rest.len() / 4 * 4;
        {
            let mut q = buf.lock().unwrap_or_else(|e| e.into_inner());
            for c in rest[..whole].chunks_exact(4) {
                q.push_back(f32::from_le_bytes([c[0], c[1], c[2], c[3]]));
            }
            cap_queue(&mut q, rate, ch as usize);
        }
        rest.drain(..whole);
        got += whole / 4;
    }
    let _ = child.kill();
    let _ = child.wait();
    Ok(got)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{atomic::AtomicUsize, Arc};

    #[test]
    fn a_capture_that_ends_is_opened_again() {
        let (buf, stop, opened) = (Buf::default(), Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(0)));
        let (b, s, o) = (buf.clone(), stop.clone(), opened.clone());
        let t = std::thread::spawn(move || {
            let open = || {
                o.fetch_add(1, Ordering::SeqCst);
                let mut c = Command::new("sh");
                c.args(["-c", "head -c 400 /dev/zero"]);
                Some(c)
            };
            run("test", &open, &b, &s, &AtomicBool::new(false), 48000, 2);
        });
        let since = std::time::Instant::now();
        while opened.load(Ordering::SeqCst) < 2 && since.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(100));
        stop.store(true, Ordering::Relaxed);
        t.join().unwrap();
        assert!(opened.load(Ordering::SeqCst) >= 2);
        assert!(buf.lock().unwrap().len() >= 200, "both runs' sound is there");
    }

    /// a headset that connects after Echo started: nothing at first, then another device while one is recorded
    #[test]
    fn another_device_is_opened_at_once_and_none_is_waited_for() {
        let (buf, stop, again, opened) = (Buf::default(), Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(0)));
        let (b, s, a, o) = (buf.clone(), stop.clone(), again.clone(), opened.clone());
        let t = std::thread::spawn(move || {
            let open = || {
                let n = o.fetch_add(1, Ordering::SeqCst);
                let mut c = Command::new("cat");
                c.arg("/dev/zero");
                (n > 0).then_some(c)
            };
            run("test", &open, &b, &s, &a, 48000, 2);
        });
        let until = |n: usize| {
            let since = std::time::Instant::now();
            while opened.load(Ordering::SeqCst) < n && since.elapsed() < Duration::from_secs(10) {
                std::thread::sleep(Duration::from_millis(20));
            }
            std::thread::sleep(Duration::from_millis(100));
            assert_eq!(opened.load(Ordering::SeqCst), n);
        };
        until(1);
        assert!(buf.lock().unwrap().is_empty(), "no device: silence");
        for n in 2..4 {
            again.store(true, Ordering::Relaxed);
            until(n);
        }
        assert!(!buf.lock().unwrap().is_empty());
        stop.store(true, Ordering::Relaxed);
        t.join().unwrap();
    }

    #[test]
    fn a_device_that_never_comes_back_is_asked_for_twice_a_minute() {
        assert!((0..4).all(|n| pause(n) < pause(n + 1)));
        assert_eq!(pause(50), Duration::from_secs(30));
    }
}
