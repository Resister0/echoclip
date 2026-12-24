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

/// Whether a game's window is on a monitor in HDR, and that monitor's name. Until 24 Dec 2026 the monitor picked in Settings answered for
/// it: with one HDR monitor and one normal, a game on the other one was too dark or washed out in every clip. `picked` = that one's
/// answer, for a window whose monitor can't be told. A window that is moved to another monitor later keeps the first answer.
pub(super) fn of_window(hwnd: isize, picked: (bool, &str)) -> (bool, String) {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTONULL};
    let mut mi = MONITORINFOEXW::default();
    mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: Windows checks the window handle; mi is the whole EX struct with its size set, alive for the call.
    let known = unsafe {
        let m = MonitorFromWindow(HWND(hwnd as _), MONITOR_DEFAULTTONULL);
        !m.is_invalid() && GetMonitorInfoW(m, &mut mi as *mut MONITORINFOEXW as *mut MONITORINFO).as_bool()
    };
    let at = if known { wide(&mi.szDevice) } else { String::new() };
    let list: Vec<(String, bool)> = all_outputs().map(|v| v.into_iter().map(|(o, _)| (o.name, o.hdr)).collect()).unwrap_or_default();
    its_own(&list, &at, picked)
}
fn its_own(monitors: &[(String, bool)], at: &str, picked: (bool, &str)) -> (bool, String) {
    monitors.iter().find(|m| m.0.eq_ignore_ascii_case(at)).map_or((picked.0, picked.1.to_string()), |m| (m.1, m.0.clone()))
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
    fn a_games_window_goes_by_the_monitor_its_on() {
        let l = [(r"\\.\DISPLAY1".to_string(), true), (r"\\.\DISPLAY2".to_string(), false)];
        // HDR main monitor picked, the game on the normal one, and the other way round
        assert_eq!(super::its_own(&l, r"\\.\DISPLAY2", (true, r"\\.\DISPLAY1")), (false, r"\\.\DISPLAY2".into()));
        assert_eq!(super::its_own(&l, r"\\.\DISPLAY1", (false, r"\\.\DISPLAY2")), (true, r"\\.\DISPLAY1".into()));
        // not known (closed, minimised away, a list that failed): the picked one's, as before
        assert_eq!(super::its_own(&l, "", (true, r"\\.\DISPLAY1")), (true, r"\\.\DISPLAY1".into()));
        assert_eq!(super::its_own(&[], r"\\.\DISPLAY2", (false, "x")), (false, "x".into()));
    }

    #[test]
    fn a_monitor_that_is_gone_changes_nothing() {
        let l = [("A".to_string(), true), ("B".to_string(), false)];
        assert_eq!([super::said(&l, "A"), super::said(&l, "B"), super::said(&l, "C")], [2, 1, 0]);
    }
}
