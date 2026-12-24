//! The recorder follows HDR switched on or off (hdrwatch.rs says when to ask). A child module of gpucap.rs.

use super::*;

/// Asks Windows beside the capture whether this monitor is in HDR now. The list has to be new: an old one keeps the old answer.
fn ask(name: String, answer: Arc<std::sync::atomic::AtomicU8>) {
    std::thread::spawn(move || {
        let list: Vec<(String, bool)> = all_outputs().map(|v| v.into_iter().map(|(o, _)| (o.name, o.hdr)).collect()).unwrap_or_default();
        answer.store(said(&list, &name), Ordering::Relaxed);
    });
}
/// hdrwatch.rs's answer: 0 = the monitor isn't there right now (nothing changes), 1 = off, 2 = on
fn said(monitors: &[(String, bool)], name: &str) -> u8 {
    monitors.iter().find(|m| m.0 == name).map_or(0, |m| 1 + m.1 as u8)
}

impl Capture {
    /// The converter for the picture as big as it is now. It draws into `bgra`: a new one of those needs a new converter, else only the
    /// top left part of a screen that changed its resolution was recorded in HDR
    pub(super) fn make_hdr(&mut self) {
        let made = HdrConv::new(&self.device, &self.bgra, self.width, self.height, sdr_scale(&self.monitor));
        if let Err(err) = &made {
            (self.log)(&format!("gpu: HDR conversion unavailable ({err}) - colours may look washed out"));
        }
        self.hdr = made.ok();
    }

    /// The screen changed size while HDR was on. Without a converter for the new size the capture is made again: it still
    /// handed over HDR pictures that nothing could read, and the recording stood still
    pub(super) fn hdr_resized(&mut self) {
        if self.hdr.is_none() {
            return;
        }
        self.make_hdr();
        if self.hdr.is_none() {
            crate::hdrshot::ACTIVE.store(false, Ordering::Relaxed);
            self.redo_dup();
        }
    }

    /// Whole-monitor capture, every look
    pub(super) fn follow_hdr(&mut self, now: Instant) {
        let name = &self.monitor;
        let Some(on) = self.hdr_watch.step(now, |a| ask(name.clone(), a)) else { return };
        self.hdr = None;
        if on {
            self.make_hdr();
        }
        crate::hdrshot::ACTIVE.store(self.hdr.is_some(), Ordering::Relaxed);
        self.redo_dup(); // the capture hands over the other kind of picture from here on
        (self.log)(if on { "gpu: HDR was switched on - converting to SDR from here on" } else { "gpu: HDR was switched off - recording the picture as it is" });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_monitor_that_is_gone_changes_nothing() {
        let l = [("A".to_string(), true), ("B".to_string(), false)];
        assert_eq!([super::said(&l, "A"), super::said(&l, "B"), super::said(&l, "C")], [2, 1, 0]);
    }
}
