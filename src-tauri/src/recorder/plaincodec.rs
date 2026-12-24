//! AV1 or HEVC is picked and this graphics card can't record it: a GeForce RTX 30 or Radeon RX 6000 with AV1, a system without HEVC,
//! settings copied from another PC. Every graphics way failed then, and Echo recorded with the processor, 720p at 30, on a card that
//! records H.264 at full size (K7 check, 23 Dec 2026). Now the graphics ways are tried once more with H.264 before the processor.
//!
//! H.264 is taken only when it records where the picked format didn't, so nobody whose card can do it is changed. Left out where the
//! format can't be the reason: Windows' lock screen is in front, or on Linux gpu-screen-recorder ended for anything but a missing encoder.
//! The setting stays as it is: each start tries the picked format first, so a new card or driver is used by itself.
//!
//! "Didn't record just now" is no proof that the card can't: a driver that is replaced fails the picked format, and is back a few seconds
//! later for H.264. A format that wrote a piece of the buffer earlier in this run is one the card can do, so H.264 only stands in for it then:
//! gpuagain.rs goes back to it, and nobody is told that the card can't. Nor after a start in which a way got no picture in time without any
//! proof against its encoder: that is what a full PC looks like (24 Dec 2026).

use super::SOFTWARE_MODE;
use std::path::Path;
use std::sync::Mutex;

struct Seen {
    /// the format that was picked, while H.264 is recorded in its place
    instead_of: Option<&'static str>,
    /// the picked format that is recorded itself now (AV1 or HEVC)
    itself: Option<&'static str>,
    /// the formats that wrote a piece in this run
    wrote: Vec<&'static str>,
    /// a way of this start ran out of time, and that wasn't its encoder's fault as far as I can tell
    late: bool,
}

static SEEN: Mutex<Seen> = Mutex::new(Seen::new());

impl Seen {
    const fn new() -> Seen {
        Seen { instead_of: None, itself: None, wrote: Vec::new(), late: false }
    }
    /// true = H.264 stands in for a format that recorded earlier in this run
    fn records(&mut self, plain: bool, codec: &str, soft: bool) -> bool {
        self.instead_of = name(codec).filter(|_| plain);
        self.itself = name(codec).filter(|_| !plain && !soft); // the processor always makes H.264
        self.stands_in()
    }
    fn stands_in(&self) -> bool {
        self.instead_of.is_some_and(|f| self.wrote.contains(&f))
    }
    fn ended(&mut self, wrote: bool) {
        if let Some(f) = self.itself.take().filter(|f| wrote && !self.wrote.contains(f)) {
            self.wrote.push(f);
        }
    }
    fn cant(&self) -> Option<&'static str> {
        self.instead_of.filter(|_| !self.late && !self.stands_in())
    }
}

fn seen() -> std::sync::MutexGuard<'static, Seen> {
    SEEN.lock().unwrap_or_else(|e| e.into_inner())
}

/// The ways of `order` (places in `all`) as they are tried; true = with H.264 in place of `codec`
pub(super) fn tries(order: &[usize], all: &[&str], codec: &str) -> Vec<(usize, bool)> {
    let soft = |i: &usize| all[*i] == SOFTWARE_MODE;
    let mut v: Vec<(usize, bool)> = order.iter().map(|i| (*i, false)).collect();
    if name(codec).is_some() {
        let at = order.iter().position(|i| soft(i)).unwrap_or(order.len());
        let again: Vec<(usize, bool)> = order.iter().filter(|i| !soft(i)).map(|i| (*i, true)).collect();
        drop(v.splice(at..at, again));
    }
    v
}

fn name(codec: &str) -> Option<&'static str> {
    match codec {
        "hevc" => Some("HEVC"),
        "av1" => Some("AV1"),
        _ => None,
    }
}

/// can the format be the reason that nothing worked so far?
pub(super) fn may_help() -> bool {
    if cfg!(windows) { !crate::lockstart::seen() } else { crate::gsrwatch::end() == Some(crate::gsrwatch::End::NoEncoder) }
}

/// a start begins
pub(super) fn begin() {
    seen().late = false;
}

/// a way of this start got no picture in time, without proof against its encoder (ways.rs)
pub(super) fn too_late() {
    seen().late = true;
}

/// A start went through with `mode`; `plain` = with H.264 in place of `codec`. True = `codec` recorded earlier in this run, so the graphics
/// card can do it and H.264 only stands in for it
pub(super) fn records(plain: bool, codec: &str, mode: &str) -> bool {
    let lost = seen().records(plain, codec, mode == SOFTWARE_MODE);
    if lost {
        super::log_line("the picked format recorded earlier in this run - H.264 only until the graphics card is tried again"); // English for everybody
    }
    lost
}

/// The recorder ended, its pieces are still there. ffmpeg writes nothing into one before the encoder gave a picture, so a piece with data is
/// the proof for the format. (A backup counts as started before its encoder has shown anything, see encproof.rs.)
pub(super) fn ended(buf: &Path) {
    let wrote = super::recstart::has_bytes(buf);
    seen().ended(wrote);
}

/// "AV1" / "HEVC" while H.264 is recorded in its place
pub fn instead_of() -> Option<&'static str> {
    seen().instead_of
}

/// The same, but only when it looks as if the graphics card can't record that format
pub fn cant() -> Option<&'static str> {
    seen().cant()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [&str; 5] = ["gpu", "cpu", "cpu-nvenc", "cpu-qsv", SOFTWARE_MODE];

    #[test]
    fn a_card_without_av1_records_h264_before_the_processor() {
        // an RTX 30: AMD's and Intel's ways are left out already
        let t = tries(&[0, 2, 4], &ALL, "av1");
        assert_eq!(t, [(0, false), (2, false), (0, true), (2, true), (4, false)]);
        assert_eq!(tries(&[0, 1], &["gpu", SOFTWARE_MODE], "hevc"), [(0, false), (0, true), (1, false)], "Linux");
        // another card picked for the encoding goes first, with either format
        assert_eq!(tries(&[1, 0, 4], &ALL, "hevc")[..4], [(1, false), (0, false), (1, true), (0, true)]);
    }

    #[test]
    fn nothing_changes_with_h264() {
        assert_eq!(tries(&[0, 2, 4], &ALL, "h264"), [(0, false), (2, false), (4, false)]);
        assert_eq!(tries(&[0, 2, 4], &ALL, ""), [(0, false), (2, false), (4, false)]);
        let mut s = Seen::new();
        assert!(!s.records(true, "av1", false));
        assert_eq!((s.instead_of, s.cant()), (Some("AV1"), Some("AV1")));
        s.records(false, "av1", false);
        assert_eq!(s.instead_of, None, "the picked format records");
        s.records(true, "h264", false);
        assert_eq!(s.instead_of, None);
    }

    #[test]
    fn h264_only_stands_in_for_a_format_that_recorded_before() {
        let mut s = Seen::new();
        // HEVC records, then the driver is replaced and H.264 is the first that works again
        s.records(false, "hevc", false);
        s.ended(true);
        assert!(s.records(true, "hevc", false));
        assert_eq!((s.instead_of, s.cant()), (Some("HEVC"), None), "nobody is told that the card can't");
        s.ended(true);
        assert!(s.records(true, "hevc", false), "still so after a saved setting");
        assert!(!s.records(true, "av1", false), "that says nothing about AV1");
        assert_eq!(s.cant(), Some("AV1"));
    }

    #[test]
    fn only_a_piece_proves_the_format() {
        let mut s = Seen::new();
        s.records(false, "hevc", false);
        s.ended(false); // a backup that started, and whose encoder never opened
        assert!(!s.records(true, "hevc", false));
        s.ended(true); // that was H.264
        s.records(false, "hevc", true);
        s.ended(true); // so was the processor's
        assert!(!s.records(true, "hevc", false));
        assert_eq!(s.cant(), Some("HEVC"));
    }

    #[test]
    fn a_full_pc_isnt_told_that_its_card_cant() {
        let mut s = Seen::new();
        s.late = true;
        assert!(!s.records(true, "hevc", false));
        assert_eq!((s.instead_of, s.cant()), (Some("HEVC"), None));
    }
}
