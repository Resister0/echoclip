//! Puts the parts of a Record together so that one bad piece costs its own 2 seconds and nothing else. 23 Dec 2026: a
//! 33-minute Record had one empty piece after 10 minutes; ffmpeg stops a whole join at a piece it can't open, so the
//! Record was saved without the 20 minutes after it, and those were deleted. Now the pieces are joined in halves until
//! only the bad ones are left out, and whatever still can't be joined stays on the drive for the next start.
//!
//! ffmpeg's "worked" isn't enough here: at a piece in the middle it can't open, it stops and still ends without an error,
//! so a join only counts when nothing in its text says so and the file is about as long as its pieces.
use super::recfeed::{ENDS, INFO, KEEP, LENS, MARKS, SOUND};
use super::*;

/// More pieces than this in a row that can't be joined even alone: it isn't the pieces, so I stop trying
const MOST_BAD: usize = 30;
/// in front of a time in ENDS: that piece had nothing in it and has no number
pub(super) const LEFT: &str = "x";

/// ffmpeg stopped at a piece it couldn't open or read, whatever it said at the end
pub(super) fn stopped_early(msg: &str) -> bool {
    msg.contains("Impossible to open") || msg.contains("Error during demuxing")
}
/// which of `v` it couldn't open
pub(super) fn stopped_at(msg: &str, v: &[(PathBuf, f64)]) -> Option<usize> {
    let (_, rest) = msg.split_once("Impossible to open '")?;
    let name = rest.split('\'').next()?.rsplit(['/', '\\']).next()?;
    v.iter().position(|(p, _)| p.file_name().is_some_and(|n| n == name)).filter(|_| v.len() > 1)
}

/// A joined file has at least half the time of its pieces (they are `SEG` long, shorter only where the recorder
/// restarted). ffprobe can't tell = fine: ffmpeg said it worked.
pub(super) fn long_enough(f: &Path, pieces: usize) -> bool {
    if pieces < 4 {
        return true;
    }
    let secs = hidden("ffprobe").args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=duration", "-of", "csv=p=0"]).arg(f)
        .output().ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().trim_end_matches(',').parse::<f64>().ok());
    let ok = secs.is_none_or(|s| s >= pieces as f64 * SEG as f64 * 0.5);
    if !ok {
        log_line(&format!("session: {pieces} pieces joined to only {:.0} s - tried in halves", secs.unwrap_or(0.0)));
    }
    ok
}

/// The drive has room for these pieces once more
pub(super) fn has_room(dir: &Path, raw: &[PathBuf]) -> bool {
    let need: u64 = raw.iter().filter_map(|p| fs::metadata(p).ok()).map(|m| m.len()).sum();
    let ok = free_space(dir).is_none_or(|free| free > need + need / 50);
    if !ok {
        log_line(&format!("session: not enough room on the drive for {} MB - the pieces stay", need / 1_000_000));
    }
    ok
}

/// The whole Record is written once more before its pieces go: asked before that starts, or ffmpeg fills the drive for minutes and
/// the message says nothing about room (23 Dec 2026). The pieces stay, the next start saves them.
pub(super) fn no_room<'a>(dir: &Path, small: impl Iterator<Item = &'a PathBuf>, raw: &[PathBuf]) -> Option<String> {
    let size = |p: &PathBuf| fs::metadata(p).map_or(0, |m| m.len());
    let need = small.map(size).sum::<u64>() + raw.iter().map(|p| whole_piece(size(p))).sum::<u64>();
    let e = room_text(need, free_space(dir)?)?;
    log_line(&format!("session: {} MB of pieces, too little room to join them - they stay", need / 1_000_000));
    Some(e)
}

/// What is left of a whole piece in the finished file. Its sound isn't compressed yet: up to 7 tracks of about 230 KB a second each, which
/// is a third to half of an AV1 Record. With fewer tracks this takes off too much, and the question is only milder.
fn whole_piece(size: u64) -> u64 {
    size.saturating_sub(SEG as u64 * 7 * 230_000)
}

/// how room_text starts: recorder.rs shows this one as it is
pub(super) const FULL: &str = "The drive is too full"; // English for everybody
/// Only when it surely can't fit: the finished file is a few percent smaller than its pieces
fn room_text(need: u64, free: u64) -> Option<String> {
    (free < need / 10 * 9).then(|| format!("The drive is too full to finish the recording: it needs {:.1} GB free. Echo keeps it and saves it the next time it starts.", need as f64 / 1e9))
}

/// Pieces joined into files in `dir`, as few files as the bad pieces among them allow
pub(super) struct Halves<'a> {
    dir: &'a Path,
    /// the files made, in order
    pub parts: Vec<PathBuf>,
    /// which pieces had to be left out
    pub left: Vec<usize>,
    row: usize,
}

impl Halves<'_> {
    pub fn new(dir: &Path) -> Halves<'_> {
        Halves { dir, parts: vec![], left: vec![], row: 0 }
    }
    pub fn next(&self) -> PathBuf {
        self.dir.join(format!("part{:04}.mp4", self.parts.len()))
    }
    /// All at once first. When that fails (and there is `room` for more tries), both halves on their own, down to one
    /// piece. False = given up.
    pub fn join<T>(&mut self, segs: &[T], join: &mut dyn FnMut(&[T], &Path) -> bool, room: &dyn Fn() -> bool) -> bool {
        if segs.is_empty() || self.one(segs, 0, join) {
            return true;
        }
        room() && self.split(segs, 0, join)
    }
    fn one<T>(&mut self, segs: &[T], at: usize, join: &mut dyn FnMut(&[T], &Path) -> bool) -> bool {
        let out = self.next();
        if join(segs, &out) {
            self.parts.push(out);
            self.row = 0;
            return true;
        }
        let _ = fs::remove_file(&out);
        if segs.len() == 1 {
            self.left.push(at);
            self.row += 1;
        }
        false
    }
    /// `segs` together failed; `at` = the first one's place in the whole list
    fn split<T>(&mut self, segs: &[T], at: usize, join: &mut dyn FnMut(&[T], &Path) -> bool) -> bool {
        if segs.len() == 1 {
            return self.row <= MOST_BAD;
        }
        let half = segs.len() / 2;
        [(&segs[..half], at), (&segs[half..], at + half)].into_iter().all(|(s, at)| self.one(s, at, join) || self.split(s, at, join))
    }
}

/// `part0003.mp4`: what a try left behind
pub(super) fn drop_parts(dir: &Path) {
    for f in fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path()).collect::<Vec<_>>()).unwrap_or_default() {
        let name = f.file_name().unwrap_or_default().to_string_lossy().to_string();
        if name.strip_prefix("part").and_then(|n| n.strip_suffix(".mp4")).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
            let _ = fs::remove_file(f);
        }
    }
}

/// Finished parts -> one file, copied. A single part is only moved.
pub(super) fn join_parts(parts: &[PathBuf], out: &Path) -> bool {
    if let [one] = parts {
        return fs::rename(one, out).is_ok() || fs::copy(one, out).is_ok(); // the game's folder can be on another drive
    }
    let list = out.with_extension("parts.txt");
    let body: String = parts.iter().map(|p| format!("file '{}'\n", p.to_string_lossy().replace('\\', "/").replace('\'', "'\\''"))).collect();
    if fs::write(&list, body).is_err() {
        return false;
    }
    let ok = save::ffmpeg_save().args(["-hide_banner", "-loglevel", "error", "-y", "-f", "concat", "-safe", "0", "-i"]).arg(&list)
        .args(["-map", "0", "-c", "copy", "-f", "mp4"]).arg(out).stdout(Stdio::null()).stderr(Stdio::piped()).output()
        .is_ok_and(|o| o.status.success() && !stopped_early(&String::from_utf8_lossy(&o.stderr)));
    let _ = fs::remove_file(&list);
    ok
}

/// When each piece of a Record was finished, and whether it's in the video
#[derive(Debug, Default, PartialEq)]
pub(super) struct Times {
    /// the number in the first piece's name
    first: usize,
    /// by number from there: (when, in the video)
    all: Vec<(f64, bool)>,
    /// pieces without a number, they had nothing in them
    gone: Vec<f64>,
}

impl Times {
    /// from a Record's folder; `first` = its first piece
    pub fn of(dir: &Path, first: Option<&PathBuf>) -> Times {
        let text = fs::read_to_string(dir.join(ENDS)).unwrap_or_default();
        let num = |l: &str| l.trim().parse::<f64>().ok();
        Times {
            first: first.and_then(|p| number(p)).unwrap_or(0),
            all: text.lines().filter_map(num).map(|t| (t, true)).collect(),
            gone: text.lines().filter_map(|l| num(l.strip_prefix(LEFT)?)).collect(),
        }
    }
    fn at(&self, p: &Path) -> Option<usize> {
        number(p)?.checked_sub(self.first).filter(|&i| i < self.all.len())
    }
    pub fn leave_out(&mut self, p: &Path) {
        if let Some(i) = self.at(p) {
            self.all[i].1 = false;
        }
    }
    pub fn ends(&self) -> Vec<f64> {
        self.all.iter().filter(|t| t.1).map(|t| t.0).collect()
    }
    /// where bookmarks (unix seconds) are in the video
    pub fn marks(&self, marks: &[Bookmark]) -> Vec<Bookmark> {
        let left: Vec<f64> = self.all.iter().filter(|t| !t.1).map(|t| t.0).chain(self.gone.iter().copied()).collect();
        mark_times_of(&self.ends(), &left, marks)
    }
}

/// The number in a piece's name: `000318.ts` was the Record's piece 318
fn number(p: &Path) -> Option<usize> {
    p.file_stem()?.to_str()?.parse().ok()
}

/// Takes the pieces ffmpeg can't open out of `raw`. Returns how many there were. A piece that can't be read right now
/// (the drive dropped out, a virus scanner has it open) isn't broken: then nothing is saved yet and everything stays.
pub(super) fn drop_broken(raw: &mut Vec<PathBuf>, times: &mut Times) -> Result<usize, String> {
    let mut good = vec![];
    for p in raw.iter() {
        if brokenpiece::piece_starts(p).map_err(|e| format!("a piece can't be read right now ({e})"))? {
            good.push(p.clone());
        } else {
            times.leave_out(p);
        }
    }
    let n = raw.len() - good.len();
    *raw = good;
    Ok(n)
}

/// The whole pieces couldn't be joined now: they move into a folder of their own, which the next start saves as a
/// Record (`recover_records`). `times` keeps those of the pieces that are in the saved file.
pub(super) fn set_aside(dir: &Path, raw: &[PathBuf], times: &mut Times) -> Result<(), String> {
    let rest = dir.with_extension("rest");
    // the folder keeps its broken pieces too, so the times start at the first file in it
    let first = recfeed::contents(dir)?.1.first().or(raw.first()).and_then(|p| times.at(p)).unwrap_or(times.all.len());
    let later = times.all.split_off(first);
    let at = later.first().map_or_else(|| unix_secs(SystemTime::now()), |e| e.0 as u64);
    let ends: String = later.iter().map(|e| format!("{:.3}\n", e.0)).chain(times.gone.iter().map(|t| format!("{LEFT}{t:.3}\n"))).collect();
    if rest.join("raw").exists() || fs::create_dir_all(&rest).and_then(|_| fs::rename(dir.join("raw"), rest.join("raw"))).is_err() {
        // the folder itself stays then, see `only_the_rest`. Not even that = nothing may be deleted
        log_line("session: the pieces that didn't join couldn't be moved - the Record's folder stays");
        return fs::write(dir.join(KEEP), format!("{at}\n{ends}")).map_err(err);
    }
    let _ = fs::write(rest.join(INFO), format!("{at}\n"));
    let _ = fs::write(rest.join(ENDS), ends);
    let _ = fs::copy(dir.join(MARKS), rest.join(MARKS));
    log_line(&format!("session: {} pieces after the first part didn't join - kept for the next start", raw.len()));
    Ok(())
}

/// The first part of a Record is saved, its whole pieces are still in the folder (`KEEP`): what was saved goes, so the
/// next start saves only the rest. False = nothing in the folder has to stay.
pub(super) fn only_the_rest(dir: &Path) -> bool {
    let Ok(text) = fs::read_to_string(dir.join(KEEP)) else { return dir.join(KEEP).exists() };
    let (at, ends) = text.split_once('\n').unwrap_or((&text, ""));
    if fs::write(dir.join(INFO), format!("{at}\n")).is_ok() && fs::write(dir.join(ENDS), ends).is_ok() {
        let _ = fs::remove_file(dir.join(LENS));
        let _ = fs::remove_file(dir.join(SOUND));
        let _ = fs::remove_dir_all(dir.join("v"));
        liverec::clear_growing(dir);
        let _ = fs::remove_file(dir.join(KEEP));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn too_little_room_is_said_before_the_join() {
        assert_eq!(room_text(18_000_000_000, 40_000_000_000), None);
        assert_eq!(room_text(18_000_000_000, 17_000_000_000), None); // may just fit: ffmpeg decides
        assert!(room_text(18_000_000_000, 5_000_000_000).unwrap().contains("needs 18.0 GB free"));
        assert_eq!(room_text(0, 0), None);
        assert!(room_text(18_000_000_000, 0).unwrap().starts_with(FULL), "recorder.rs shows it by these words");
        // whole AV1 pieces of 2 s at 20 Mbit/s with 7 sound tracks: 14 GB of them become about 9.6 GB
        let (n, each) = (1820u64, 7_690_000u64);
        assert_eq!(room_text(n * whole_piece(each), 11_000_000_000), None);
        assert!(room_text(n * whole_piece(each), 6_000_000_000).is_some());
    }

    #[test]
    fn a_bad_piece_costs_only_itself() {
        let all: Vec<usize> = (0..700).collect();
        for bad in [vec![0], vec![318], vec![699], vec![10, 11, 500], (300..320).collect()] {
            let mut got: Vec<usize> = vec![];
            let mut h = Halves::new(Path::new("/x"));
            assert!(h.join(&all, &mut |s: &[usize], _| {
                let ok = !s.iter().any(|x| bad.contains(x));
                if ok { got.extend(s); }
                ok
            }, &|| true));
            assert_eq!(h.left, bad);
            assert_eq!(got, all.iter().copied().filter(|x| !bad.contains(x)).collect::<Vec<_>>(), "in order, all but the bad ones");
            assert!(h.parts.len() < 40, "{} parts", h.parts.len());
        }
        let mut h = Halves::new(Path::new("/x"));
        assert!(h.join(&all, &mut |_: &[usize], _| true, &|| false));
        assert_eq!((h.parts.len(), h.left.len()), (1, 0), "nothing wrong: one join, as before");
    }

    #[test]
    fn a_full_drive_ends_the_tries_soon() {
        let tries = std::cell::Cell::new(0);
        let mut no = |_: &[u8], _: &Path| { tries.set(tries.get() + 1); false };
        assert!(!Halves::new(Path::new("/x")).join(&[0u8; 2000], &mut no, &|| true));
        assert!(tries.get() < 110, "{} tries", tries.get());
        tries.set(0);
        assert!(!Halves::new(Path::new("/x")).join(&[0u8; 2000], &mut no, &|| false));
        assert_eq!(tries.get(), 1, "no room for a second copy");
    }

    #[test]
    fn ffmpeg_saying_it_worked_is_not_enough() {
        let v = vec![(PathBuf::from("/a/v/000001.ts"), 2.0), (PathBuf::from("/a/v/000002.ts"), 2.0)];
        let msg = "[concat @ 0x1] Impossible to open 'C:/a/v/000002.ts'\n[in#0/concat @ 0x2] Error during demuxing: Invalid data";
        assert!(stopped_early(msg) && stopped_early("[in#0 @ 0x2] Error during demuxing: Input/output error"));
        assert!(!stopped_early("[s302m @ 0x5] frame has invalid header") && !stopped_early(""));
        assert_eq!((stopped_at(msg, &v), stopped_at(msg, &v[1..]), stopped_at("something else", &v)), (Some(1), None, None));
    }

    fn folder(name: &str, pieces: &[(&str, bool)]) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("echo-recjoin-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dir = root.join("1797980036");
        fs::create_dir_all(dir.join("raw")).unwrap();
        let mut ts = vec![0u8; 376];
        (ts[0], ts[188]) = (0x47, 0x47);
        for (n, good) in pieces {
            fs::write(dir.join("raw").join(n), if *good { &ts[..] } else { &[] }).unwrap();
        }
        (root, dir)
    }

    #[test]
    fn what_cant_be_joined_waits_in_its_own_folder() {
        let (root, dir) = folder("rest", &[("000002.ts", true), ("000003.ts", false), ("000004.ts", true)]);
        fs::write(dir.join(ENDS), "1000.000\n1002.000\nx1003.000\n1004.000\n1006.000\n1008.000\n").unwrap();
        fs::write(dir.join(MARKS), "1007.5\n").unwrap();
        let (_, mut raw) = recfeed::contents(&dir).unwrap();
        let mut times = Times::of(&dir, Some(&PathBuf::from("000000.ts")));
        assert_eq!(drop_broken(&mut raw, &mut times), Ok(1), "the empty one");
        assert_eq!(times.ends(), [1000.0, 1002.0, 1004.0, 1008.0]);
        set_aside(&dir, &raw, &mut times).unwrap();
        assert_eq!(times.ends(), [1000.0, 1002.0], "the first part's times");
        let rest = root.join("1797980036.rest");
        let (_, mut raw) = recfeed::contents(&rest).unwrap();
        assert_eq!(raw.len(), 3, "nothing is deleted");
        assert_eq!(fs::read_to_string(rest.join(INFO)).unwrap(), "1004\n");
        assert!(!dir.join("raw").exists() && !dir.join(KEEP).exists());
        // the next start: its names go on from 2, the times start at the first line, the bookmark is still there
        let mut times = Times::of(&rest, raw.first());
        assert_eq!(drop_broken(&mut raw, &mut times), Ok(1));
        assert_eq!(times.ends(), [1004.0, 1008.0]);
        assert_eq!(times.marks(&[Bookmark::plain(1007.5)])[0].t, 3.5);
        assert!(rest.join(MARKS).exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn pieces_that_cant_be_moved_stay_and_the_saved_part_goes_once() {
        let (root, dir) = folder("keep", &[("000001.ts", true)]);
        fs::create_dir_all(root.join("1797980036.rest/raw")).unwrap(); // in the way
        fs::create_dir_all(dir.join("v")).unwrap();
        fs::write(dir.join(ENDS), "1000.000\n1002.000\n").unwrap();
        fs::write(dir.join(LENS), "000000.ts,2.0\n").unwrap();
        let (_, raw) = recfeed::contents(&dir).unwrap();
        let mut times = Times::of(&dir, Some(&PathBuf::from("000000.ts")));
        set_aside(&dir, &raw, &mut times).unwrap();
        recfeed::clear(&dir);
        assert_eq!(recfeed::contents(&dir).unwrap().1.len(), 1, "the piece is still there");
        assert!(!dir.join("v").exists() && !dir.join(KEEP).exists());
        assert_eq!(Times::of(&dir, raw.first()).ends(), [1002.0]);
        recfeed::clear(&dir);
        assert!(!dir.exists(), "saved at the next start: all of it goes");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_piece_that_cant_be_read_now_is_not_broken() {
        let (root, dir) = folder("read", &[("000000.ts", true)]);
        let mut raw = vec![dir.join("raw/000000.ts"), dir.join("raw/000001.ts")];
        assert!(drop_broken(&mut raw, &mut Times::default()).is_err());
        assert_eq!(raw.len(), 2);
        fs::write(dir.join("part0002.mp4"), "x").unwrap();
        fs::write(dir.join("partner.mp4"), "x").unwrap();
        drop_parts(&dir);
        assert!(!dir.join("part0002.mp4").exists() && dir.join("partner.mp4").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_record_with_bad_pieces_keeps_everything_else() {
        brokenpiece::tests::in_scratch("badrecord", "recorder::recjoin::tests::record_inside_scratch");
    }

    /// The part of the test above that runs in its scratch copy: 20 s of real pieces with an empty one in the middle (the
    /// normal way goes on), with one ffmpeg can't read (whole pieces from there), and with that one in the middle of the whole
    /// pieces or of the encoded ones, where ffmpeg stops without an error. All must come out 20 s long.
    #[test]
    #[ignore]
    fn record_inside_scratch() {
        let Some(root) = brokenpiece::tests::scratch() else { return };
        let buf = root.join("buf");
        fs::create_dir_all(&buf).unwrap();
        let made = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=160x90:r=30:d=20", "-f", "lavfi", "-i", "sine=f=440:r=48000:d=20",
                "-map", "0:v", "-map", "1:a", "-map", "1:a", "-map", "1:a", "-c:v", "libx264", "-bf", "0", "-g", "60", "-keyint_min", "60",
                "-sc_threshold", "0", "-pix_fmt", "yuv420p", "-c:a", "s302m", "-strict", "-2", "-ac", "2",
                "-f", "segment", "-segment_time", "2", "-segment_format", "mpegts", "-reset_timestamps", "1"])
            .arg(buf.join("seg_%04d.ts")).output().is_ok_and(|o| o.status.success());
        if !made {
            eprintln!("no ffmpeg with libx264 here - skipped");
            println!("1 passed");
            return;
        }
        let mut pieces: Vec<_> = fs::read_dir(&buf).unwrap().flatten().map(|e| e.path()).collect();
        pieces.sort();
        assert_eq!(pieces.len(), 10);
        let (empty, junk) = (root.join("empty.ts"), root.join("junk.ts"));
        fs::write(&empty, b"").unwrap();
        // starts like a piece, but there is nothing ffmpeg can read in it
        let mut b = vec![0u8; 1880];
        b.iter_mut().step_by(188).for_each(|x| *x = 0x47);
        fs::write(&junk, b).unwrap();
        let cfg = crate::settings::Settings { clips_dir: root.join("clips").to_string_lossy().into(), app_tracks: false, ..Default::default() };
        let mut rec = Recorder::new(cfg);
        rec.buf = crate::bufplace::Place::new(buf);
        for (name, bad) in [("empty", &empty), ("junk", &junk), ("middle", &junk), ("encoded", &junk)] {
            let dir = root.join(name);
            fs::create_dir_all(&dir).unwrap();
            let mut feed = recfeed::Feed::new(dir.clone());
            for (i, p) in pieces.iter().enumerate() {
                if i == 2 && name == "middle" {
                    feed.to_raw("test");
                }
                if i == 5 && name != "encoded" {
                    feed.take(bad, 11.0, None);
                }
                assert!(feed.take(p, i as f64 * 2.0, None), "{name}: piece {i}");
            }
            feed.close();
            let out = root.join(format!("{name}.mp4"));
            if name == "encoded" {
                fs::copy(bad, dir.join("v/000004.ts")).unwrap();
            }
            rec.finish_record(&dir, &out, &|_, _| {}).unwrap();
            assert!(!fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("part")), "{name}: parts left");
            let probe = |what: &str| {
                let o = std::process::Command::new("ffprobe").args(["-v", "error", "-select_streams", what, "-show_entries", "stream=duration", "-of", "csv=p=0"]).arg(&out).output().unwrap();
                String::from_utf8_lossy(&o.stdout).lines().filter_map(|l| l.trim().trim_end_matches(',').parse::<f64>().ok()).collect::<Vec<_>>()
            };
            let log = fs::read_to_string(log_path()).unwrap_or_default();
            let (v, a) = (probe("v"), probe("a"));
            assert!(v.len() == 1 && (v[0] - 20.0).abs() < 0.3, "{name}: video {v:?}\n{log}");
            assert!(a.len() == 3 && a.iter().all(|x| (x - 20.0).abs() < 0.3), "{name}: sound {a:?}\n{log}");
        }
    }
}
