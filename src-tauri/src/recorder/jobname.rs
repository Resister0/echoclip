//! What a program Echo started is for ("Discord copy", "seek pictures"). Twenty things start an ffmpeg, and a sent log only said that "a
//! background job" had kept the processor busy, so nobody could tell which one to make lighter (24 Dec 2026). perf.rs asks here.

use std::sync::Mutex;
use std::time::{Duration, Instant};

static RUNNING: Mutex<Vec<(u32, &'static str)>> = Mutex::new(Vec::new());
/// a job this long gets a line in the log when it's over
const LONG: Duration = Duration::from_secs(10);

/// Keep it for as long as the program runs.
pub struct Job {
    pid: u32,
    what: &'static str,
    since: Option<Instant>,
}

pub fn started(pid: u32, what: &'static str) -> Job {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner()).push((pid, what));
    Job { pid, what, since: Some(Instant::now()) }
}
/// one that plays something for as long as a person looks: how long says nothing, so it gets no line at its end
pub fn plays(pid: u32, what: &'static str) -> Job {
    let mut j = started(pid, what);
    j.since = None;
    j
}

impl Drop for Job {
    fn drop(&mut self) {
        let mut r = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(i) = r.iter().position(|j| j.0 == self.pid) {
            r.swap_remove(i);
        }
        drop(r);
        if let Some(t) = self.since.map(|s| s.elapsed()).filter(|t| *t > LONG) {
            super::log_line(&format!("job: {} took {} s", self.what, t.as_secs()));
        }
    }
}

/// what this program is for, "" when nobody said
pub fn of(pid: u32) -> &'static str {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|j| j.0 == pid).map_or("", |j| j.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_has_its_name_while_it_runs() {
        let a = started(4_000_000_001, "seek pictures");
        let b = started(4_000_000_002, "Discord copy");
        assert_eq!((of(a.pid), of(b.pid)), ("seek pictures", "Discord copy"));
        drop(a);
        assert_eq!((of(4_000_000_001), of(b.pid)), ("", "Discord copy"));
    }
}
