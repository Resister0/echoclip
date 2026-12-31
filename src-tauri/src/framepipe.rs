//! Windows: each frame goes to ffmpeg with the time its picture was taken. The encoder's output used to go down the
//! pipe as a bare H.264 / HEVC / AV1 stream, which carries no times, so ffmpeg stamped each frame when it ARRIVED and
//! steady_ts (capture.rs) evened the steps out. While a game keeps the graphics card full, frames come out of the
//! encoder late and then in bursts (a GTX 1660 Super in Rust, Dec 2026: 70 ms waits, 150 ms stalls writing to ffmpeg),
//! and evening out a burst plays it as a pause, then a speed-up - clips that slow down and catch up again.
//! Now the frames travel in IVF (a 32-byte header, then 12 bytes before each frame: its size and its time): the time is
//! the moment the picture was grabbed, carried through the encoder as its sample time. A picture plays when it was on
//! screen: a burst is just frames that were on time, a gap is a gap, nothing is guessed. Times are microseconds of the
//! time of day, like the arrival times before (-use_wallclock_as_timestamps): the sound's -itsoffset counts the same way.
//! ffmpeg's IVF reader knows H.264 and AV1 by their tag but not HEVC, so HEVC's input names the codec (-c:v hevc); only
//! HEVC's: ffmpeg before 4.4 has no decoder called "av1" and would refuse the input. The sound lines up as before: ffmpeg
//! starts each input at its own first packet (tried with 8.1: a first picture 0.3 s earlier on the clock changes nothing).
//! The bare stream and steady_ts as before: the server switch `off:capture_times`, an ffmpeg without the IVF reader (or
//! without the HEVC decoder for HEVC; `ffmpeg_reads`), or ffmpeg quitting on the IVF input once in this run (capture.rs).
//! Tests run everywhere.

use std::time::{SystemTime, UNIX_EPOCH};

/// How much of the picture ffmpeg may read to learn when it starts (bytes). It needs the first ~8 H.264 frames for
/// that and reads no further, so a big number costs nothing. With 1 MB those frames didn't fit when a recording began in
/// a busy scene (one was 465 KB, 22 Dec 2026, RX 9060 XT; an RTX 3080 too): ffmpeg then took the time of day for the
/// picture's own time, waited for the sound to catch up with it, and recorded only sound.
const PROBE: &str = "100000000";

/// ffmpeg's input for the pipe `name`: IVF, HEVC named (output options as the bare stream had them)
pub fn input_args(codec: &str, name: &str) -> Vec<String> {
    let mut a: Vec<String> = ["-thread_queue_size", "1024", "-probesize", PROBE, "-analyzeduration", "0"].map(String::from).to_vec();
    if codec == "hevc" {
        a.extend(["-c:v".into(), "hevc".into()]);
    }
    a.extend(["-f", "ivf", "-i", name, "-map", "1:v", "-c:v", "copy"].map(String::from));
    a
}

/// can this ffmpeg take frames with their times for `codec`? From `ffmpeg -demuxers` and `ffmpeg -decoders`
/// (" D   ivf   On2 IVF", " VFS..D hevc   HEVC ...")
pub fn ffmpeg_reads(demuxers: &str, decoders: &str, codec: &str) -> bool {
    let has = |list: &str, flag_at: usize, name: &str| list.lines().any(|l| {
        let mut w = l.split_whitespace();
        matches!((w.next(), w.next()), (Some(f), Some(n)) if f.len() > flag_at && n == name)
    });
    has(demuxers, 0, "ivf") && (codec != "hevc" || has(decoders, 0, "hevc"))
}

/// IVF's file header: microsecond times (rate 1 000 000, scale 1)
pub fn header(codec: &str, w: u32, h: u32) -> [u8; 32] {
    let mut b = [0u8; 32];
    b[0..4].copy_from_slice(b"DKIF");
    b[6..8].copy_from_slice(&32u16.to_le_bytes());
    b[8..12].copy_from_slice(match codec { "hevc" => b"HEVC", "av1" => b"AV01", _ => b"H264" });
    b[12..14].copy_from_slice(&(w.min(65535) as u16).to_le_bytes());
    b[14..16].copy_from_slice(&(h.min(65535) as u16).to_le_bytes());
    b[16..20].copy_from_slice(&1_000_000u32.to_le_bytes());
    b[20..24].copy_from_slice(&1u32.to_le_bytes());
    b
}

/// the 12 bytes before a frame: its size and its time (microseconds)
pub fn frame_head(len: usize, pts_us: i64) -> [u8; 12] {
    let mut b = [0u8; 12];
    b[0..4].copy_from_slice(&(len as u32).to_le_bytes());
    b[4..12].copy_from_slice(&(pts_us.max(0) as u64).to_le_bytes());
    b
}

fn tod_us() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros() as i64).unwrap_or(0)
}

/// One recording's frame times. `on` = false: the bare stream and the old counted sample times, untouched.
pub struct FramePipe {
    on: bool,
    codec: String,
    w: u32,
    h: u32,
    /// time of day (us) of the first picture: sample times count from it
    t0: Option<i64>,
    /// the last time written: each frame at least 1 us after it
    last: i64,
    warned: bool,
}

impl FramePipe {
    pub fn new(on: bool, codec: &str, w: u32, h: u32) -> Self {
        FramePipe { on, codec: codec.into(), w, h, t0: None, last: i64::MIN, warned: false }
    }

    /// before the first frame: the header (nothing for the bare stream). False = ffmpeg went away.
    pub fn start(&self, write: impl FnOnce(&[u8]) -> bool) -> bool {
        !self.on || write(&header(&self.codec, self.w, self.h))
    }

    /// the encoder's sample time for the picture just grabbed (100 ns units); `counted` = frame number x frame length,
    /// what the bare stream uses
    pub fn sample(&mut self, counted: i64) -> i64 {
        self.sample_at(counted, tod_us())
    }

    fn sample_at(&mut self, counted: i64, now: i64) -> i64 {
        if !self.on {
            return counted;
        }
        let t0 = *self.t0.get_or_insert(now);
        (now - t0) * 10
    }

    /// one encoded frame down the pipe; `time` = the sample time the encoder gave back with it. False = ffmpeg went away.
    pub fn packet(&mut self, time: Option<i64>, data: &[u8], log: impl Fn(&str), mut write: impl FnMut(&[u8]) -> bool) -> bool {
        if !self.on {
            return write(data);
        }
        let pts = self.pts_at(time, tod_us(), log);
        write(&frame_head(data.len(), pts)) && write(data)
    }

    fn pts_at(&mut self, time: Option<i64>, now: i64, log: impl Fn(&str)) -> i64 {
        // the picture's own time; an encoder that gives none back, or one that isn't between 5 s before now and now
        // (it can't come out before it went in), gets its arrival time like before - said once
        let own = match (time, self.t0) {
            (Some(t), Some(t0)) => Some(t0 + t / 10).filter(|p| *p <= now + 1000 && *p >= now - 5_000_000),
            _ => None,
        };
        if own.is_none() && !self.warned {
            self.warned = true;
            log(&format!("gpu: the encoder gave a frame without its picture's time ({time:?}) - its arrival time is used"));
        }
        let pts = own.unwrap_or(now).max(self.last.saturating_add(1));
        self.last = pts;
        pts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_says_ivf_codec_size_and_microseconds() {
        let h = header("h264", 1920, 1080);
        assert_eq!(&h[0..4], b"DKIF");
        assert_eq!(u16::from_le_bytes([h[6], h[7]]), 32);
        assert_eq!(&h[8..12], b"H264");
        assert_eq!(&header("hevc", 1, 1)[8..12], b"HEVC");
        assert_eq!(&header("av1", 1, 1)[8..12], b"AV01");
        assert_eq!((u16::from_le_bytes([h[12], h[13]]), u16::from_le_bytes([h[14], h[15]])), (1920, 1080));
        assert_eq!(u32::from_le_bytes(h[16..20].try_into().unwrap()), 1_000_000);
        assert_eq!(u32::from_le_bytes(h[20..24].try_into().unwrap()), 1);
        let f = frame_head(5000, 1_765_000_000_123_456);
        assert_eq!(u32::from_le_bytes(f[0..4].try_into().unwrap()), 5000);
        assert_eq!(u64::from_le_bytes(f[4..12].try_into().unwrap()), 1_765_000_000_123_456);
    }

    #[test]
    fn a_frame_keeps_the_time_its_picture_was_taken() {
        let mut p = FramePipe::new(true, "h264", 1920, 1080);
        let t = 1_765_000_000_000_000i64;
        // grabbed at +0, +16.7 ms, +86.7 ms (a 70 ms wait), +103.4 ms
        let s: Vec<i64> = [0, 16_667, 86_667, 103_334].iter().map(|d| p.sample_at(0, t + d)).collect();
        assert_eq!(s, [0, 166_670, 866_670, 1_033_340]);
        // they come out of the encoder together, 150 ms later: each keeps its own time
        let out: Vec<i64> = s.iter().map(|&x| p.pts_at(Some(x), t + 253_334, |_| {})).collect();
        assert_eq!(out, [t, t + 16_667, t + 86_667, t + 103_334]);
    }

    #[test]
    fn no_time_or_a_wrong_one_falls_back_to_arrival_once_said() {
        let mut p = FramePipe::new(true, "h264", 1, 1);
        let t = 1_765_000_000_000_000i64;
        p.sample_at(0, t);
        let said = std::cell::RefCell::new(vec![]);
        let log = |l: &str| said.borrow_mut().push(l.to_string());
        assert_eq!(p.pts_at(None, t + 30_000, log), t + 30_000);
        // a time from the future (the encoder changed it) and one from long ago
        assert_eq!(p.pts_at(Some(10_000_000_000), t + 60_000, log), t + 60_000);
        assert_eq!(p.pts_at(Some(-100_000_000), t + 90_000, log), t + 90_000);
        assert_eq!(said.borrow().len(), 1);
        // never the same time twice, never backwards
        assert_eq!(p.pts_at(Some(0), t + 95_000, log), t + 90_001);
    }

    #[test]
    fn only_an_ffmpeg_that_reads_ivf_gets_it() {
        let dem = " D   h264            raw H.264 video\n D   ivf             On2 IVF\n";
        let dec = " VFS..D h264                 H.264\n VFS..D hevc                 HEVC (High Efficiency Video Coding)\n";
        assert!(ffmpeg_reads(dem, dec, "h264") && ffmpeg_reads(dem, dec, "hevc") && ffmpeg_reads(dem, dec, "av1"));
        assert!(!ffmpeg_reads(" D   h264            raw H.264 video\n", dec, "h264"));
        assert!(!ffmpeg_reads(dem, " VFS..D h264                 H.264\n", "hevc"));
        assert!(ffmpeg_reads(dem, " VFS..D h264                 H.264\n", "h264"));
        assert!(!ffmpeg_reads("", "", "h264"));
        // only HEVC names its decoder: an old ffmpeg knows no "av1" decoder
        assert!(input_args("hevc", "p").windows(2).any(|w| w == ["-c:v", "hevc"]));
        assert_eq!(input_args("av1", "p")[..8], ["-thread_queue_size", "1024", "-probesize", PROBE, "-analyzeduration", "0", "-f", "ivf"]);
        assert_eq!(input_args("h264", "p").iter().filter(|a| *a == "-c:v").count(), 1); // the output's copy only
    }

    #[test]
    fn switched_off_it_is_the_bare_stream() {
        let mut p = FramePipe::new(false, "h264", 1, 1);
        assert_eq!(p.sample_at(123, 999), 123);
        let mut got = vec![];
        assert!(p.start(|b| { got.extend_from_slice(b); true }));
        assert!(p.packet(Some(5), b"abc", |_| {}, |b| { got.extend_from_slice(b); true }));
        assert_eq!(got, b"abc");
    }

    /// real ffmpeg (skipped where there is none): frames grabbed unevenly and written by FramePipe come out of the
    /// same input options Echo uses with exactly those times, for all three codecs
    #[test]
    fn ffmpeg_reads_each_frame_at_its_own_time() {
        use std::process::Command;
        if Command::new("ffmpeg").arg("-version").output().is_err() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("echo-framepipe-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        for (codec, enc, raw) in [("h264", "libx264", "h264"), ("hevc", "libx265", "hevc"), ("av1", "libsvtav1", "obu")] {
            let es = dir.join(format!("a.{codec}"));
            let ok = Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=320x180:r=60:d=1", "-c:v", enc, "-bf", "0"])
                .args(if codec == "hevc" { vec!["-x265-params", "log-level=none:bframes=0"] } else if codec == "av1" { vec!["-svtav1-params", "lp=2"] } else { vec![] })
                .args(["-f", raw]).arg(&es).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
            if !ok {
                continue; // this ffmpeg has no such encoder
            }
            let sizes: Vec<usize> = String::from_utf8_lossy(&Command::new("ffprobe").args(["-v", "error", "-f", raw, "-i"]).arg(&es)
                .args(["-show_entries", "packet=size", "-of", "csv=p=0"]).output().unwrap().stdout)
                .split_whitespace().filter_map(|x| x.parse().ok()).collect();
            let data = std::fs::read(&es).unwrap();
            let mut p = FramePipe::new(true, codec, 320, 180);
            let mut file = vec![];
            p.start(|b| { file.extend_from_slice(b); true });
            let t = 1_765_000_000_000_000i64;
            let (mut at, mut off, mut want) = (t, 0, vec![]);
            for (i, n) in sizes.iter().enumerate() {
                at += if i % 7 == 6 { 70_000 } else { 16_667 }; // a 70 ms wait every 7th frame
                let s = p.sample_at(0, at);
                want.push(at - t - 16_667);
                // out of the encoder 50 ms after it was grabbed
                file.extend_from_slice(&frame_head(*n, p.pts_at(Some(s), at + 50_000, |_| {})));
                file.extend_from_slice(&data[off..off + n]);
                off += n;
            }
            let ivf = dir.join(format!("a_{codec}.ivf"));
            std::fs::write(&ivf, &file).unwrap();
            let mut args = crate::recorder::no_tqs(input_args(codec, ivf.to_str().unwrap()));
            args.retain(|a| a != "-map" && a != "1:v"); // one input here, not Echo's sound first
            let out = Command::new("ffmpeg").arg("-v").arg("error").args(&args).args(["-f", "framecrc", "-"]).output().unwrap();
            let got: Vec<i64> = String::from_utf8_lossy(&out.stdout).lines().filter(|l| !l.starts_with('#'))
                .filter_map(|l| l.split(',').nth(1).and_then(|x| x.trim().parse().ok())).collect();
            assert_eq!(got.len(), sizes.len(), "{codec}: {}", String::from_utf8_lossy(&out.stderr));
            assert_eq!(got, want, "{codec}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// real ffmpeg (skipped where there is none): a recording that starts in a busy scene, so the first frames are
    /// far over 1 MB together. ffmpeg has to know when the picture starts, or it never takes the rest of it.
    #[test]
    fn big_first_frames_still_start_the_picture() {
        use std::{io::Write, process::{Command, Stdio}};
        let Ok(made) = Command::new("ffmpeg").args(["-v", "error", "-f", "lavfi", "-i", "color=s=320x180:r=60:d=1", "-c:v", "libx264", "-bf", "0",
            "-x264-params", "aud=1:repeat-headers=1", "-f", "h264", "-"]).stderr(Stdio::null()).output() else { return };
        const AUD: &[u8] = &[0, 0, 0, 1, 9]; // starts every frame
        let mut at: Vec<usize> = made.stdout.windows(5).enumerate().filter(|(_, w)| *w == AUD).map(|x| x.0).collect();
        if at.len() < 30 {
            return; // this ffmpeg has no libx264
        }
        at.push(made.stdout.len());
        let mut p = FramePipe::new(true, "h264", 320, 180);
        let mut sent = vec![];
        p.start(|b| { sent.extend_from_slice(b); true });
        let t = 1_797_800_000_000_000i64;
        p.sample_at(0, t);
        for (i, f) in at.windows(2).enumerate() {
            let mut frame = made.stdout[f[0]..f[1]].to_vec();
            // filler data (NAL type 12) makes it as big as in a game; the picture stays the same
            frame.extend([0, 0, 0, 1, 12]);
            frame.resize(if i == 0 { 465_021 } else { 270_000 }, 0xFF);
            frame.push(0x80);
            let now = t + i as i64 * 16_667;
            sent.extend(frame_head(frame.len(), p.pts_at(Some((now - t) * 10), now, |_| {})));
            sent.extend(frame);
        }
        let mut args = crate::recorder::no_tqs(input_args("h264", "pipe:0"));
        args.retain(|a| a != "-map" && a != "1:v");
        let mut child = Command::new("ffmpeg").args(["-v", "error"]).args(&args).args(["-f", "framecrc", "-"])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let mut pipe = child.stdin.take().unwrap();
        let feed = std::thread::spawn(move || { let _ = pipe.write_all(&sent); });
        let out = String::from_utf8_lossy(&child.wait_with_output().unwrap().stdout).into_owned();
        let _ = feed.join();
        let got: Vec<i64> = out.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split(',').nth(2)?.trim().parse().ok()).collect();
        assert_eq!(got.len(), at.len() - 1);
        assert_eq!(got[..3], [0, 16_667, 33_334], "the picture has to start at 0, not at the time of day");
    }
}
