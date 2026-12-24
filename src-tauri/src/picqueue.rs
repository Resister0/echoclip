//! Windows: the finished pictures wait in memory when ffmpeg stops reading for a moment, like the sound does (audio.rs
//! Writer). The encoder loop used to write them into ffmpeg's pipe itself, so while ffmpeg stood still - a busy drive, a
//! virus scan, a save - the loop stood still too and those seconds were missing from the clip. 22 Dec 2026: 71 minutes
//! like that in one day of 2.0.60, on 31 kinds of PC up to an RTX 4090, 0.5 to 13 s each.
//!
//! Now a thread of its own writes. A picture carries the time it was taken (framepipe.rs), so it can arrive late and
//! still plays at the right moment; the bare stream has no times and is written directly as before (as with the switch
//! `off:picture_queue`). Nothing waits on a normal PC: the queue is empty and holds no memory. In a stall it holds
//! KEEP_S seconds, never more than MOST bytes; then the loop waits like it always did. A write that takes over 15 s is
//! still seen (recorder/writewatch.rs) and the recorder is started again. Tests run everywhere.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// just under the 15 s after which the recorder is started again; the sound waits as long (audio.rs MAX_WAIT)
pub const KEEP_S: usize = 14;
const MOST: usize = 128 << 20;

/// server switch `off:picture_queue`: the loop writes by itself again (from the next recorder start)
pub static OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

type Write = Box<dyn FnMut(&[u8]) -> bool + Send>;

#[derive(Default)]
struct Line {
    q: VecDeque<Vec<u8>>,
    bytes: usize,
    /// no more pictures come: write what's left and go
    closed: bool,
    /// ffmpeg went away
    gone: bool,
}

pub struct PicQueue {
    line: Arc<(Mutex<Line>, Condvar)>,
    most: usize,
    /// the bare stream writes here itself
    direct: Option<Write>,
    writer: Option<std::thread::JoinHandle<()>>,
}

/// how many bytes may wait at this bitrate (the encoder goes over it in busy scenes: twice as much)
pub fn room(mbps: u32) -> usize {
    (mbps as usize * 1_000_000 / 8 * KEEP_S * 2).clamp(8 << 20, MOST)
}

impl PicQueue {
    pub fn new(on: bool, most: usize, log: impl Fn(&str) + Send + 'static, write: impl FnMut(&[u8]) -> bool + Send + 'static) -> PicQueue {
        let line = Arc::new((Mutex::new(Line::default()), Condvar::new()));
        let mut write: Write = Box::new(write);
        if !on {
            return PicQueue { line, most, direct: Some(write), writer: None };
        }
        let l = line.clone();
        let writer = std::thread::spawn(move || while let Some(d) = next(&l) {
            let t = Instant::now();
            if !write(&d) {
                let mut g = l.0.lock().unwrap();
                g.gone = true;
                (g.q, g.bytes) = (VecDeque::new(), 0);
                l.1.notify_all();
                return;
            }
            let ms = t.elapsed().as_millis() as u64;
            let waiting = l.0.lock().unwrap().q.len() / 2; // each picture is a small head and its data
            crate::hiccups::note("picture-pipe", ms, 500, &log, || format!("gpu: ffmpeg took no picture for {ms} ms until {}, {waiting} waited in memory (nothing lost)", crate::recorder::clock()));
        });
        PicQueue { line, most, direct: None, writer: Some(writer) }
    }

    /// Hands over a piece of the stream. Waits only when the line is full. False = ffmpeg went away.
    pub fn write(&mut self, data: &[u8]) -> bool {
        if let Some(w) = self.direct.as_mut() {
            return w(data);
        }
        let (m, cv) = &*self.line;
        let mut g = m.lock().unwrap();
        while !g.gone && g.bytes > 0 && g.bytes + data.len() > self.most {
            g = cv.wait_timeout(g, Duration::from_secs(1)).unwrap_or_else(|e| e.into_inner()).0;
        }
        if g.gone {
            return false;
        }
        g.bytes += data.len();
        g.q.push_back(data.to_vec());
        drop(g);
        cv.notify_all();
        true
    }
}

/// the next piece to write, None = closed and nothing left
fn next(line: &(Mutex<Line>, Condvar)) -> Option<Vec<u8>> {
    let (m, cv) = line;
    let mut g = m.lock().unwrap();
    loop {
        if let Some(d) = g.q.pop_front() {
            g.bytes -= d.len();
            if g.q.is_empty() && g.q.capacity() > 256 {
                g.q = VecDeque::new(); // a stall is over: give its room back
            }
            cv.notify_all();
            return Some(d);
        }
        if g.closed {
            return None;
        }
        g = cv.wait(g).unwrap_or_else(|e| e.into_inner());
    }
}

impl Drop for PicQueue {
    /// What still waits is written first, and only then may the pipe be closed. Doesn't hang: a write ffmpeg never takes
    /// ends when ffmpeg is stopped, as it did when the loop wrote by itself.
    fn drop(&mut self) {
        self.line.0.lock().unwrap().closed = true;
        self.line.1.notify_all();
        if let Some(w) = self.writer.take() {
            let _ = w.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// a reader that stands still until `go`, and everything it got
    fn stalled(on: bool, most: usize) -> (PicQueue, Arc<AtomicBool>, Arc<Mutex<Vec<u8>>>) {
        let (go, got) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(vec![])));
        let (g, o) = (go.clone(), got.clone());
        let q = PicQueue::new(on, most, |_| {}, move |b| {
            while !g.load(Ordering::Relaxed) { std::thread::sleep(Duration::from_millis(1)); }
            o.lock().unwrap().extend_from_slice(b);
            true
        });
        (q, go, got)
    }

    #[test]
    fn a_stalled_ffmpeg_holds_nobody_up_and_loses_nothing() {
        let (mut q, go, got) = stalled(true, 1 << 20);
        let t = Instant::now();
        for i in 0..200u8 { assert!(q.write(&[i; 1000])); }
        assert!(t.elapsed() < Duration::from_millis(500), "the encoder loop waited {:?}", t.elapsed());
        assert!(got.lock().unwrap().is_empty());
        go.store(true, Ordering::Relaxed);
        drop(q); // writes the rest before the pipe may close
        let want: Vec<u8> = (0..200u8).flat_map(|i| [i; 1000]).collect();
        assert!(*got.lock().unwrap() == want, "everything, in order");
    }

    #[test]
    fn a_full_line_waits_as_before() {
        let (mut q, go, got) = stalled(true, 3000);
        for _ in 0..4 { assert!(q.write(&[1; 1000])); } // one is being written, three wait
        std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(150)); go.store(true, Ordering::Relaxed); });
        let t = Instant::now();
        assert!(q.write(&[2; 1000]));
        assert!(q.write(&[2; 1000]));
        assert!(t.elapsed() >= Duration::from_millis(100), "it may not grow past its room: {:?}", t.elapsed());
        drop(q);
        assert_eq!(got.lock().unwrap().len(), 6000);
    }

    #[test]
    fn a_picture_bigger_than_the_room_still_goes_through() {
        let (mut q, go, got) = stalled(true, 100);
        go.store(true, Ordering::Relaxed);
        assert!(q.write(&[7; 5000]) && q.write(&[8; 5000]));
        drop(q);
        assert_eq!(got.lock().unwrap().len(), 10_000);
    }

    #[test]
    fn ffmpeg_gone_ends_the_loop() {
        let mut q = PicQueue::new(true, 1 << 20, |_| {}, |_| false);
        let t = Instant::now();
        while q.write(&[0; 10]) {
            assert!(t.elapsed() < Duration::from_secs(5), "never noticed");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(!q.write(&[0; 10]));
    }

    #[test]
    fn the_bare_stream_is_written_directly() {
        let (mut q, go, got) = stalled(false, 100);
        go.store(true, Ordering::Relaxed);
        assert!(q.write(b"abc"));
        assert_eq!(*got.lock().unwrap(), b"abc", "already there, no thread between");
    }

    #[test]
    fn room_for_fourteen_seconds() {
        assert_eq!(room(20), 70_000_000);
        assert_eq!(room(1), 8 << 20);
        assert_eq!(room(200), MOST);
    }
}
