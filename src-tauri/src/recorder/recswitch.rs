//! What a Record and the recorder must not do to each other: the way back to the Clipping settings after a Record, a second
//! Record that starts meanwhile, and settings that change the picture while one runs.

use super::*;
use crate::settings::Picture;

/// Held by a Record that ends until the recorder is back on the Clipping settings, and by one that starts. Record pressed
/// twice within a few seconds started the second one in between: it emptied the buffer under the first one's last pieces, and
/// then the first one took its settings away (23 Dec 2026).
static SWITCH: Mutex<()> = Mutex::new(());
pub(super) fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    SWITCH.lock().unwrap_or_else(|e| e.into_inner())
}
/// The same for a Record that starts, but not for ever: a stop that hangs (a network drive that is gone) held up the watch loop
/// with it, and with that every repair of the recorder (23 Dec 2026)
pub(super) fn one_within(wait: Duration) -> Result<std::sync::MutexGuard<'static, ()>, String> {
    let t = Instant::now();
    loop {
        match SWITCH.try_lock() {
            Ok(g) => return Ok(g),
            Err(std::sync::TryLockError::Poisoned(e)) => return Ok(e.into_inner()),
            _ if super::recstart::called_off() => return Err(super::recstart::CALLED_OFF.into()),
            _ if t.elapsed() >= wait => return Err("The last recording is still being saved".into()),
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}
/// a Record is starting or ending right now. An ending one still reads its last pieces for 2-3 s after it stopped counting as
/// running: a restart in there empties the buffer under it
fn switching() -> bool {
    matches!(SWITCH.try_lock(), Err(std::sync::TryLockError::WouldBlock))
}

/// The settings to use now, and the picture that waits. A new codec, size or frame rate waits while a Record runs: pieces of two
/// formats join without an error, with the right length, but nothing after the change can be played (tried with H.264 and HEVC,
/// 23 Dec 2026), and the pieces were deleted after it. Until then the old one stays in the settings in use: a restart in the
/// middle (the PC slept, the graphics card reset) must bring the same picture, and a clip saved meanwhile is tagged by its codec.
fn take(old: &Settings, mut new: Settings, record: bool) -> (Settings, Option<Picture>) {
    let (was, is) = (Picture::of(old), Picture::of(&new));
    if !record || was == is {
        return (new, None);
    }
    was.put(&mut new);
    (new, Some(is))
}

/// Which pieces the Record has, by the time they were finished
pub(super) struct Taken {
    last: SystemTime,
    /// the newest ones, and after a clock change every one from before it
    known: std::collections::HashSet<SystemTime>,
}
impl Taken {
    pub fn since(last: SystemTime) -> Taken {
        Taken { last, known: Default::default() }
    }
    pub fn add(&mut self, t: SystemTime) {
        self.last = t;
        self.known.insert(t);
        if self.known.len() > 4000 {
            self.known.retain(|k| t.duration_since(*k).map_or(true, |d| d < Duration::from_secs(3600)));
        }
    }
    /// Keeps the pieces it doesn't have. The PC's clock was set back (time sync, another time zone in a second system): the new
    /// pieces all look older than the last one taken, and the Record had a hole until the clock was past it again. Then they
    /// count from the start, without the ones from before the change that are still in the list (23 Dec 2026).
    pub fn newer(&mut self, segs: &mut Vec<(SystemTime, PathBuf)>) {
        let now = SystemTime::now();
        if self.last.duration_since(now).is_ok_and(|ahead| ahead > Duration::from_secs(1)) {
            log_line("session: the PC's clock was set back - the Record goes on");
            self.known.extend(segs.iter().map(|s| s.0).filter(|t| *t > now));
            self.last = now - Duration::from_secs(SEG as u64);
        }
        segs.retain(|(t, _)| *t > self.last && *t <= now + Duration::from_secs(5) && !self.known.contains(t));
    }
}

/// Starts the recorder unless it's paused (no game open, privacy mode), and stops it again when a pause came while it started.
/// true = it runs. Before 23 Dec 2026 the end of a Record started it in any case: it recorded on while Echo said "paused".
fn start_unless(paused: &dyn Fn() -> bool, start: &dyn Fn() -> Result<(), String>, undo: &dyn Fn()) -> Result<bool, String> {
    if paused() {
        return Ok(false);
    }
    start()?;
    if paused() {
        undo();
        return Ok(false);
    }
    Ok(true)
}

impl Recorder {
    /// A Record starts or ends right now: nothing may empty the buffer or restart the recorder
    pub fn switching(&self) -> bool {
        switching()
    }
    /// waits for that, 10 s at most (a Record that hangs mustn't hold up everything else)
    pub fn until_switched(&self) {
        let t = Instant::now();
        while switching() && t.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// settings.json changed: takes the new settings. true = the recorder has to be restarted now.
    pub fn apply_now(&self, new: Settings) -> bool {
        let (now, waits) = take(&self.settings(), new, self.session_secs().is_some() || switching());
        if waits.is_some() {
            log_line("settings: the new codec, size, frame rate or monitor waits for the end of the Record");
            *Picture::picked() = waits;
            return self.apply(now);
        }
        let restart = self.apply(now);
        *Picture::picked() = None;
        restart
    }

    /// The Record is over: are there settings that waited for it?
    pub fn settings_wait(&self) -> bool {
        self.session_secs().is_none() && !recstart::starting() && Picture::picked().is_some() && !switching()
    }

    /// Back to Clipping's settings after a Record with its own: the buffer starts empty (its pieces have the Recording's
    /// frame rate / size, a clip can't mix them)
    pub(super) fn leave_rec_mode(&self) {
        if !REC_MODE.swap(false, Ordering::Relaxed) {
            return;
        }
        self.stop();
        let n = self.wipe_buffer();
        let picked = Picture::picked().clone();
        if let Some(p) = picked {
            let mut s = self.settings();
            p.put(&mut s);
            self.apply(s);
            *Picture::picked() = None;
        }
        let r = start_unless(&|| !self.pause_reason().is_empty(), &|| self.start(), &|| {
            self.stop();
            self.wipe_buffer();
        });
        let how = match r {
            Ok(true) => String::new(),
            Ok(false) => format!(r" - it stays off ({})", self.pause_reason()),
            Err(e) => format!(r" - restart failed: {e}"),
        };
        log_line(&format!("session: back to the Clipping settings ({n} recording pieces left the buffer){how}"));
    }
}

/// The Record's next pieces as files. The buffer's drive has no room: next to the Record itself, that may be another drive.
/// Failing again and again without a pause kept one processor core busy, and at the end nothing was saved (23 Dec 2026).
pub(super) fn pieces(buf: &Path, segs: Vec<(SystemTime, PathBuf)>, record: &Path) -> Result<(Vec<(SystemTime, PathBuf)>, membuf::Written), String> {
    membuf::files(buf, segs.clone()).or_else(|_| membuf::files_at(buf, segs, record)).inspect_err(|e| {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Ordering::Relaxed) {
            log_line(&format!("session: {e} - tried again"));
        }
        std::thread::sleep(Duration::from_millis(700));
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[test]
    fn a_paused_recorder_stays_off_after_a_record() {
        let did = RefCell::new(vec![]);
        let run = |paused: &dyn Fn() -> bool| {
            did.borrow_mut().clear();
            let r = start_unless(paused, &|| { did.borrow_mut().push("start"); Ok(()) }, &|| did.borrow_mut().push("stop"));
            (r, did.borrow().clone())
        };
        assert_eq!(run(&|| true), (Ok(false), vec![]), "the game closed before Stop");
        assert_eq!(run(&|| false), (Ok(true), vec!["start"]));
        let looks = Cell::new(0);
        let later = || { looks.set(looks.get() + 1); looks.get() > 1 };
        assert_eq!(run(&later), (Ok(false), vec!["start", "stop"]), "the privacy key while it started");
        assert_eq!(start_unless(&|| false, &|| Err("no encoder".into()), &|| {}), Err("no encoder".into()));
    }

    #[test]
    fn a_new_codec_waits_for_the_end_of_the_record() {
        let a = Settings::default();
        let with = |f: &dyn Fn(&mut Settings)| { let mut s = a.clone(); f(&mut s); s };
        let n = with(&|s| { s.codec = "other".into(); s.mic = !s.mic; s.rec_fps = 24; s.monitor = "DP-9".into() });
        let (now, waits) = take(&a, n.clone(), true);
        assert!(now.codec == a.codec && now.monitor == a.monitor && now.rec_fps == a.rec_fps && now.mic != a.mic, "the rest is taken at once");
        let mut later = now;
        waits.unwrap().put(&mut later);
        assert!(later.codec == "other" && later.monitor == "DP-9" && later.rec_fps == 24);
        // no Record, or nothing about the picture: at once, as before
        assert!(take(&a, n, false).1.is_none());
        let (now, waits) = take(&a, with(&|s| s.mic = !s.mic), true);
        assert!(waits.is_none() && now.mic != a.mic);
    }

    #[test]
    fn a_clock_set_back_leaves_no_hole() {
        let (now, s) = (SystemTime::now(), Duration::from_secs(1));
        let seg = |t: SystemTime| (t, PathBuf::from("x"));
        // an hour back: the pieces from before are an hour ahead now
        let (mut has, mut v) = (Taken::since(now + 3600 * s), vec![seg(now + 3598 * s), seg(now + 3600 * s), seg(now - s)]);
        has.newer(&mut v);
        assert!(v == [seg(now - s)] && has.last < now, "{v:?}");
        // as always
        let (mut has, mut v) = (Taken::since(now - 4 * s), vec![seg(now - 6 * s), seg(now - 4 * s), seg(now - 2 * s)]);
        has.newer(&mut v);
        assert_eq!((v, has.last), (vec![seg(now - 2 * s)], now - 4 * s));
        // ten seconds back: the pieces it has already are still in the list, and none comes a second time
        let mut has = Taken::since(now - 30 * s);
        let old: Vec<_> = (0..6).map(|i| seg(now + i * 2 * s)).collect();
        old.iter().for_each(|p| has.add(p.0));
        let mut v = [vec![seg(now - s)], old].concat();
        has.newer(&mut v);
        assert_eq!(v, vec![seg(now - s)]);
    }

    #[test]
    fn a_record_waits_until_the_one_before_is_done() {
        let g = one_at_a_time();
        assert!(switching(), "and new settings wait too");
        let t = std::thread::spawn(|| { let _g = one_at_a_time(); Instant::now() });
        std::thread::sleep(Duration::from_millis(150));
        assert!(one_within(Duration::from_millis(120)).is_err(), "one that hangs isn't waited for for ever");
        let freed = Instant::now();
        drop(g);
        assert!(t.join().unwrap() >= freed);
    }
}
