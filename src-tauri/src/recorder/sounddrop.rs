//! The recorder's sound queue to ffmpeg (audio.rs Writer) when ffmpeg stops reading: the oldest sound goes after 14 s (8 s until 22 Dec 2026),
//! and the recorder is restarted to put the sound back in step (16 Dec 2026, bug hunt R12). Moved out of audio.rs.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};

/// Sound was dropped since the last look: sound has no timestamps (its place is the sample count), so from then on
/// every clip had its sound early by the dropped time - a 9-14 s stall was under the 15 s restart check (16 Dec 2026,
/// bug hunt R12). The health check restarts the recorder, which puts it back in step.
static SOUND_DROPPED: AtomicBool = AtomicBool::new(false);

pub(super) fn take_sound_dropped() -> bool {
    SOUND_DROPPED.swap(false, Ordering::Relaxed)
}

/// the oldest chunks go while the queue holds more than `cap` bytes (the newest always stays); the bytes dropped. Any
/// drop asks for a restart.
pub(super) fn drop_oldest(q: &mut VecDeque<Vec<u8>>, total: &mut usize, cap: usize) -> usize {
    let mut gone = 0;
    while *total > cap && q.len() > 1 {
        let c = q.pop_front().unwrap_or_default();
        *total -= c.len();
        gone += c.len();
    }
    if gone > 0 {
        SOUND_DROPPED.store(true, Ordering::Relaxed);
    }
    gone
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_sound_asks_for_a_restart() {
        let mut q: VecDeque<Vec<u8>> = (0..10).map(|_| vec![0u8; 100]).collect();
        let mut total = 1000;
        assert_eq!(drop_oldest(&mut q, &mut total, 1000), 0, "at the cap: nothing goes");
        assert_eq!(drop_oldest(&mut q, &mut total, 450), 600);
        assert_eq!((q.len(), total), (4, 400));
        let mut one: VecDeque<Vec<u8>> = [vec![0u8; 900]].into();
        let mut t1 = 900;
        assert_eq!(drop_oldest(&mut one, &mut t1, 100), 0, "the newest stays");
    }
}
