//! Why a copy of a clip couldn't be made (a smaller one, a share copy, H.264 from AV1): ffmpeg's own words. They were thrown away, so
//! "see the log" led to a log without a reason, and nobody could tell from a sent one that every copy went to the processor because the
//! graphics card's encoder refuses (K7 check, 23 Dec 2026). Each reason is written once for each encoder until Echo restarts: the same
//! one comes back with every clip. An encoder whose card isn't there isn't tried at all (encgpu.rs), so its line means something.

use super::log_line;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Run ffmpeg `c` (with "-progress pipe:1 -nostats" in its options) until it ends: `progress` gets 0..1 of `dur`
/// seconds from its out_time_us lines, `cancel` stops it, `what` names it in the log. true = it finished OK. (10 Nov 2026)
pub(crate) fn ffmpeg_watch(what: &'static str, c: &mut Command, dur: f64, progress: &dyn Fn(f64), cancel: &dyn Fn() -> bool) -> bool {
    let Ok(mut ch) = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() else { return false };
    let _job = super::jobname::started(ch.id(), what);
    let (said, mut stopped) = (listen(&mut ch), false);
    let us = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let reader = ch.stdout.take().map(|out| {
        let us = us.clone();
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                if let Some(v) = line.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<u64>().ok()) {
                    us.store(v, Ordering::Relaxed);
                }
            }
        })
    });
    let dur = dur.max(1.0);
    let ok = loop {
        match ch.try_wait() {
            Ok(Some(s)) => break s.success(),
            Ok(None) if cancel() => { let _ = ch.kill(); let _ = ch.wait(); stopped = true; break false; }
            Ok(None) => {
                progress((us.load(Ordering::Relaxed) as f64 / 1e6 / dur).clamp(0.0, 1.0));
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(_) => break false,
        }
    };
    if let Some(r) = reader { let _ = r.join(); }
    if !ok && !stopped { failed(c, said); }
    ok
}

/// ffmpeg's error text, read while it runs: a pipe nobody empties would stop it
pub(super) struct Said(Option<std::thread::JoinHandle<String>>);

pub(super) fn listen(child: &mut Child) -> Said {
    Said(child.stderr.take().map(|mut e| std::thread::spawn(move || {
        let (mut kept, mut b) = (Vec::new(), [0u8; 4096]);
        while let Ok(n) = e.read(&mut b) {
            if n == 0 { break; }
            // the first lines say why; a broken clip can bring thousands
            if kept.len() < 32 * 1024 { kept.extend_from_slice(&b[..n]); }
        }
        String::from_utf8_lossy(&kept).into_owned()
    })))
}

/// `c` ended without its file, and nobody stopped it
pub(super) fn failed(c: &Command, said: Said) {
    let text = said.0.and_then(|t| t.join().ok()).unwrap_or_default();
    let line = format!("copy: {} didn't work: {}", encoder(c), crate::failtext::boil(&text));
    static TOLD: Mutex<Vec<String>> = Mutex::new(Vec::new());
    if new(&mut TOLD.lock().unwrap_or_else(|e| e.into_inner()), &line) {
        log_line(&line);
    }
}

fn new(told: &mut Vec<String>, line: &str) -> bool {
    let yes = told.len() < 40 && !told.iter().any(|t| t == line);
    if yes { told.push(line.into()); }
    yes
}

/// "h264_nvenc" out of ffmpeg's options
fn encoder(c: &Command) -> String {
    let args: Vec<_> = c.get_args().map(|a| a.to_string_lossy()).collect();
    args.iter().rposition(|a| a == "-c:v").and_then(|i| args.get(i + 1)).map_or("ffmpeg".into(), |a| a.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_encoder_is_named_and_each_reason_is_told_once() {
        let mut c = Command::new("ffmpeg");
        c.args(["-c:v", "av1_amf", "-i", "a.mp4", "-c:a", "copy", "-c:v", "h264_nvenc", "-b:v", "8000k"]);
        assert_eq!(encoder(&c), "h264_nvenc", "the decoder's name comes before the input");
        assert_eq!(encoder(&Command::new("ffmpeg")), "ffmpeg");
        let mut told = vec![];
        assert!(new(&mut told, "copy: h264_nvenc didn't work: a") && !new(&mut told, "copy: h264_nvenc didn't work: a"));
        assert!(new(&mut told, "copy: h264_amf didn't work: a"));
        assert!((0..1000).filter(|i| new(&mut told, &i.to_string())).count() < 40, "a log isn't filled with it");
    }

    #[cfg(unix)]
    #[test]
    fn a_lot_of_words_holds_nobody_up() {
        let mut ch = Command::new("sh").args(["-c", "echo 'No capable devices found' >&2; head -c 900000 /dev/zero >&2; exit 1"])
            .stderr(std::process::Stdio::piped()).spawn().unwrap();
        let said = listen(&mut ch);
        assert!(!ch.wait().unwrap().success());
        let text = said.0.unwrap().join().unwrap();
        assert!(text.starts_with("No capable devices found") && text.len() <= 40 * 1024);
    }
}
