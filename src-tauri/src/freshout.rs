//! The monitor's capture is refused again and again, or Windows closed it: look whether the monitor is back as a new object, and take that
//! one (capretry.rs says when). A child module of gpucap.rs.

use super::*;
use crate::capretry::{Act, Retry};

/// Windows closed the monitor's own capture item (Windows.Graphics.Capture)
const CLOSED: i32 = 0x8000_0013_u32 as i32;

#[derive(Default)]
pub(super) struct Fresh {
    pub(super) retry: Retry,
    /// why this capture has to end, so that a new start finds another way
    pub(super) broken: Option<String>,
    /// draw the pointer (Windows' own capture does that itself)
    pub(super) cursor: bool,
}

enum Found {
    Works,
    /// it's on another graphics card now
    OtherCard,
    /// not there, or it can't be captured either
    No(String),
}

fn the_same(there: &str, recorded: &str) -> bool {
    !recorded.is_empty() && there.eq_ignore_ascii_case(recorded)
}

impl Capture {
    /// Drop the whole-monitor duplication and make a new one (the old one must be gone first)
    pub(super) fn redo_dup(&mut self) {
        let t = Instant::now();
        if let Source::Dup { dup, .. } = &mut self.src {
            *dup = None;
        }
        crate::longpause::capture_again();
        let code = self.reduplicate();
        self.old.made_again();
        let now = Instant::now();
        self.hdr_watch.lost(now);
        let ms = now.duration_since(t).as_secs_f64() * 1000.0;
        self.redo_ms = (ms, self.redo_ms.1.max(ms));
        self.retry_at = now + RETRY_EVERY;
        self.redone_with(now, code);
    }

    /// Windows answered the wish for a new capture: 0 = it's there, else the error
    pub(super) fn redone_with(&mut self, now: Instant, code: i32) {
        if code == 0 {
            return self.fresh.retry.worked();
        }
        match self.fresh.retry.failed(now, code, self.desk_locked || !input_desktop_normal()) {
            Act::Wait => {}
            Act::GiveUp => self.fresh.broken = Some(format!("the screen is unlocked and Desktop Duplication still refuses ({code:#x})")),
            Act::Look(long) => {
                let first = self.fresh.retry.first_look();
                match self.monitor_anew() {
                    Found::Works => {
                        self.fresh.retry.worked();
                        self.old.made_again();
                        self.hdr_watch.lost(now);
                        (self.log)(&format!("gpu: the monitor was away ({code:#x}) - capture made again on the new list after {} s", long.as_secs()));
                    }
                    // this card can't capture it. The buffer holds seconds of a still picture by then
                    Found::OtherCard if long >= Duration::from_secs(5) => self.fresh.broken = Some("the monitor is on another graphics card now".into()),
                    Found::No(why) if first => (self.log)(&format!("gpu: the screen capture is refused ({code:#x}) for {} s, and {why} - Echo keeps looking", long.as_secs())),
                    _ => {}
                }
            }
        }
    }

    /// Whole monitor with Windows.Graphics.Capture: Windows closed it. true = there is no picture to take this time
    pub(super) fn monitor_closed(&mut self, now: Instant) -> bool {
        if !matches!(&self.src, Source::Win { gone: Some(g), .. } if g.load(Ordering::Relaxed)) {
            return false;
        }
        if now >= self.retry_at {
            self.retry_at = now + RETRY_EVERY;
            self.redone_with(now, CLOSED);
        }
        true
    }

    /// The monitor by its name in a new list, and a capture of it with the same device. Never another monitor: one that is switched off
    /// for the evening isn't replaced by the one next to it
    fn monitor_anew(&mut self) -> Found {
        let list = match all_outputs() {
            Ok(l) => l,
            Err(err) => return Found::No(err),
        };
        let Some((sel, _)) = list.into_iter().find(|(o, _)| the_same(&o.name, &self.monitor)) else {
            return Found::No("the monitor isn't there".into());
        };
        // SAFETY: GetDesc1 on an adapter of the list just made; monitor_source gets this struct's live device and an output of that list.
        unsafe {
            if let Source::Win { .. } = self.src {
                return match monitor_source(&self.device, &sel.output, self.hdr.is_some(), self.fresh.cursor) {
                    Ok((s, w, h)) => {
                        self.src = s;
                        if (w, h) != (self.width, self.height) && self.resize_input(w, h).is_ok() && self.hdr.is_some() { self.make_hdr(); }
                        Found::Works
                    }
                    Err(err) => Found::No(format!("the new one can't be captured either ({err})")),
                };
            }
            let same = |a: LUID, b: LUID| a.LowPart == b.LowPart && a.HighPart == b.HighPart;
            if !sel.adapter.GetDesc1().is_ok_and(|d| same(d.AdapterLuid, self.luid)) {
                return Found::OtherCard;
            }
        }
        let was = std::mem::replace(&mut self.src, Source::Dup { output: sel.output, dup: None });
        match self.reduplicate() {
            0 => Found::Works,
            code => {
                self.src = was;
                Found::No(format!("the new one can't be captured either ({code:#x})"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_monitor_that_is_away_is_never_replaced_by_the_next_one() {
        assert!(the_same(r"\\.\DISPLAY2", r"\\.\display2"));
        assert!(!the_same(r"\\.\DISPLAY1", r"\\.\DISPLAY2"));
        assert!(!the_same("", ""), "a name Windows didn't tell fits nothing");
    }
}
