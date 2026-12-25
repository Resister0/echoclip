//! Linux, the Flatpak on X11 (ffmpeg's X11 grab): how the recording keeps up and who has the processor and the memory, for the log. On a small
//! laptop (Pentium N5030, 4 GB) a game ran at 12 pictures a second with Echo on, 26 after the first fix, and its log couldn't say what
//! was short: the grab's speed was told once, after 30 s, when the game may not have been open yet. Now also every 5 minutes, six lines a start.

use std::time::{Duration, Instant};

const FIRST: Duration = Duration::from_secs(30);
const LATER: Duration = Duration::from_secs(300);
const LINES: u32 = 6;

/// hundredths of a second of the processor so far: Echo, the grab, all programs, and what all threads could have done
#[derive(Clone, Copy, Debug, PartialEq)]
struct Load {
    echo: f64,
    grab: f64,
    busy: f64,
    could: f64,
}

/// user and system time from /proc/<id>/stat. A program's name can have spaces and brackets: count from after the last one
fn used(stat: &str) -> Option<f64> {
    let f: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    Some(f.get(11)?.parse::<f64>().ok()? + f.get(12)?.parse::<f64>().ok()?)
}

fn load(all: &str, echo: &str, grab: &str) -> Option<Load> {
    // user, nice, system, idle, iowait, irq, softirq, steal; what follows is in user already
    let a: Vec<f64> = all.lines().next()?.split_whitespace().skip(1).take(8).map(|x| x.parse().unwrap_or(0.0)).collect();
    let could = a.iter().sum::<f64>();
    Some(Load { echo: used(echo)?, grab: used(grab).unwrap_or(0.0), busy: could - a.get(3)? - a.get(4)?, could })
}

/// "the processor: the grab 4 %, Echo 3 %, the whole PC 98 %", shares of all cores together
fn shares(was: &Load, now: &Load) -> Option<String> {
    let could = now.could - was.could;
    if could < 50.0 {
        return None;
    }
    let part = |n: f64, w: f64| ((n - w) / could * 100.0).clamp(0.0, 100.0);
    Some(format!("the processor: the grab {:.0} %, Echo {:.0} %, the whole PC {:.0} %", part(now.grab, was.grab), part(now.echo, was.echo), part(now.busy, was.busy))) // English for everybody
}

/// "memory: 0.4 of 3.7 GB free, 1.2 GB on the drive" from /proc/meminfo
fn memory(text: &str) -> Option<String> {
    let gb = |name: &str| text.lines().find(|l| l.starts_with(name))?.split_whitespace().nth(1)?.parse::<f64>().ok().map(|kb| kb / 1048576.0);
    let swapped = gb("SwapTotal:").unwrap_or(0.0) - gb("SwapFree:").unwrap_or(0.0);
    Some(format!("memory: {:.1} of {:.1} GB free, {:.1} GB on the drive", gb("MemAvailable:")?, gb("MemTotal:")?, swapped.max(0.0))) // English for everybody
}

pub struct Watch {
    grab: u32,
    was: Option<Load>,
    next: Instant,
    left: u32,
}
impl Watch {
    /// `grab` = the ffmpeg that was just started
    pub fn new(grab: u32) -> Watch {
        Watch { grab, was: look(grab), next: Instant::now() + FIRST, left: LINES }
    }
    /// what to add to the log now; None = not yet, or it was said often enough
    pub fn due(&mut self) -> Option<String> {
        if self.left == 0 || Instant::now() < self.next {
            return None;
        }
        (self.left, self.next) = (self.left - 1, Instant::now() + LATER);
        let now = look(self.grab);
        let mut out = vec![];
        if let (Some(w), Some(n)) = (&self.was, &now) {
            out.extend(shares(w, n));
        }
        out.extend(std::fs::read_to_string("/proc/meminfo").ok().and_then(|t| memory(&t)));
        self.was = now;
        Some(out.join("; "))
    }
}

fn look(grab: u32) -> Option<Load> {
    let read = |p: &str| std::fs::read_to_string(p).ok();
    load(&read("/proc/stat")?, &read("/proc/self/stat")?, &read(&format!("/proc/{grab}/stat")).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_who_has_the_processor() {
        let stat = |t: u32| format!("7 (a (b) c) S 1 1 1 0 -1 0 0 0 0 0 {t} 10 0 0 20 0 4 0 100 0 0");
        let a = load("cpu  100 0 100 800 0 0 0 0 0 0\ncpu0 1", &stat(20), &stat(40)).unwrap();
        let b = load("cpu  800 0 250 950 0 0 0 0 0 0\ncpu0 1", &stat(50), &stat(140)).unwrap();
        assert_eq!(shares(&a, &b).as_deref(), Some("the processor: the grab 10 %, Echo 3 %, the whole PC 85 %"));
        assert_eq!(shares(&a, &a), None, "no time went by");
        assert!(load("cpu  1 0 1 8 0 0 0 0", &stat(1), "").is_some(), "the grab just ended");
        assert!(load("", "", "").is_none());
    }

    #[test]
    fn it_says_when_the_memory_is_full() {
        let t = "MemTotal:        3880000 kB\nMemFree:          90000 kB\nMemAvailable:     420000 kB\nSwapTotal:       4000000 kB\nSwapFree:        2700000 kB\n";
        assert_eq!(memory(t).as_deref(), Some("memory: 0.4 of 3.7 GB free, 1.2 GB on the drive"));
        assert_eq!(memory("nothing"), None);
    }

    #[test]
    fn six_lines_a_start_and_the_first_not_before_its_time() {
        let mut w = Watch::new(std::process::id());
        assert_eq!(w.due(), None);
        let mut n = 0;
        for _ in 0..10 {
            w.next = Instant::now();
            n += w.due().is_some() as u32;
        }
        assert_eq!(n, LINES);
    }
}
