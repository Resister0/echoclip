//! How busy the processor is while a Community clip plays: Echo's share and the whole PC's, for the line in the log (clipnote.rs). On a
//! player's PC (24 Dec 2026) each step of a clip took 50 times longer than it should, and nothing said whether Echo or another program had
//! the processor. No window here.

/// seconds of processor time so far
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Load {
    echo: f64,
    /// all programs together
    busy: f64,
    /// what all threads of the processor could have done
    could: f64,
}
impl Load {
    /// "the processor: Echo 45 %, the whole PC 99 %" for the time since `before`; nothing when too little time went by to say
    pub fn since(&self, before: &Load) -> Option<String> {
        let could = self.could - before.could;
        if could < 0.5 {
            return None;
        }
        let part = |now: f64, then: f64| ((now - then) / could * 100.0).clamp(0.0, 100.0);
        Some(format!("the processor: Echo {:.0} %, the whole PC {:.0} %", part(self.echo, before.echo), part(self.busy, before.busy))) // English for everybody
    }
}

#[cfg(windows)]
pub fn now() -> Option<Load> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes, GetSystemTimes};
    let s = |f: &FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 1e7;
    let z = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut idle, mut kernel, mut user, mut born, mut end, mut k, mut u) = (z, z, z, z, z, z, z);
    // SAFETY: plain out values; the handle of the own process needs no closing.
    let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0 && GetProcessTimes(GetCurrentProcess(), &mut born, &mut end, &mut k, &mut u) != 0 };
    // Windows counts the idle time as part of the kernel's
    let could = s(&kernel) + s(&user);
    ok.then(|| Load { echo: s(&k) + s(&u), busy: could - s(&idle), could })
}

#[cfg(not(windows))]
pub fn now() -> Option<Load> {
    from(&std::fs::read_to_string("/proc/self/stat").ok()?, &std::fs::read_to_string("/proc/stat").ok()?)
}
/// both files count in hundredths of a second
#[cfg(not(windows))]
fn from(own: &str, all: &str) -> Option<Load> {
    // a program's name can have spaces and brackets: count from after the last one
    let f: Vec<f64> = own.rsplit_once(')')?.1.split_whitespace().map(|x| x.parse().unwrap_or(0.0)).collect();
    // user, nice, system, idle, iowait, irq, softirq, steal; what follows is in user already
    let a: Vec<f64> = all.lines().next()?.split_whitespace().skip(1).take(8).map(|x| x.parse().unwrap_or(0.0)).collect();
    let could: f64 = a.iter().sum();
    Some(Load { echo: (f.get(11)? + f.get(12)?) / 100.0, busy: (could - a.get(3)? - a.get(4)?) / 100.0, could: could / 100.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_who_has_the_processor() {
        let l = |echo, busy, could| Load { echo, busy, could };
        assert_eq!(l(11.0, 119.0, 220.0).since(&l(2.0, 100.0, 200.0)).unwrap(), "the processor: Echo 45 %, the whole PC 95 %");
        assert_eq!(l(2.0, 100.1, 200.1).since(&l(2.0, 100.0, 200.0)), None, "too short to say");
        assert_eq!(l(1.0, 90.0, 220.0).since(&l(2.0, 100.0, 200.0)).unwrap(), "the processor: Echo 0 %, the whole PC 0 %", "a clock that went back");
    }

    #[cfg(not(windows))]
    #[test]
    fn linux_files_are_read() {
        let own = "123 (my (odd) name) S 1 2 3 4 5 6 7 8 9 10 250 50 0 0 20 0 9 0 1 2 3";
        assert_eq!(from(own, "cpu  1000 0 500 8000 500 0 0 0 7 7\ncpu0 1 2 3").unwrap(), Load { echo: 3.0, busy: 15.0, could: 100.0 });
        assert_eq!(from("nothing", "cpu 1 2"), None);
    }

    /// the real numbers of this PC: work counts for Echo, and Echo is part of the whole
    #[test]
    fn work_shows_up() {
        let a = now().unwrap();
        let t = std::time::Instant::now();
        while t.elapsed().as_millis() < 300 {
            std::hint::black_box(t.elapsed());
        }
        let b = now().unwrap();
        assert!(b.echo - a.echo > 0.15 && b.could > a.could && b.busy > a.busy, "{a:?} {b:?}");
    }
}
