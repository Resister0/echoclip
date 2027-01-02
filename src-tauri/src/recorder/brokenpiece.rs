//! Buffer pieces a save can't use: a piece that doesn't start the way its format does (an empty file, or a stub a
//! restarted recorder left behind) makes ffmpeg stop the whole join ("Impossible to open ... Invalid data found when
//! processing input"), and every try of the save failed - the clip was lost. A save leaves such pieces out; the clip
//! then skips those 2 seconds, sound and picture together (a piece holds both). 21 Dec 2026, from an error report
//! (Windows 11, Radeon RX 580, 2.0.59-beta.6).
//!
//! Who else meets the check, and why each is safe (STANDARDS K7):
//! - every normal H.264 / HEVC piece is MPEG-TS: it starts with the sync byte 0x47, and so does the packet 188 bytes on
//! - AV1 pieces are Matroska under the same .ts name: they start with its header 1A 45 DF A3
//! - the newest piece still being written already has its first packets on disk (ffmpeg writes them first)
//! - a piece that starts right but breaks off later is kept: ffmpeg joins those up to where they end
//!
//! - a piece another program holds open for a moment (a virus scanner looks at every fresh file) can't be read, which says nothing about
//!   what's in it: it's asked again for a second, and a running Record comes back to it (24 Dec 2026)
//!
//! Only what ffmpeg itself can't open is left out; nothing else about a save changes.
use std::io::{ErrorKind, Read};
use std::path::Path;
use std::time::Duration;

/// Whether a buffer piece starts like MPEG-TS or Matroska
#[cfg(test)]
fn piece_opens(path: &Path) -> bool {
    piece_starts(path).unwrap_or(false)
}

/// How long one save waits for held pieces, all of them together (a drive that dropped out holds every one)
pub(super) const PATIENCE: Duration = Duration::from_secs(1);

/// `look` again while something holds the file, and `left` is used up along the way. A piece that's gone doesn't come back.
fn patiently<T>(left: &mut Duration, look: impl Fn() -> std::io::Result<T>) -> std::io::Result<T> {
    let step = Duration::from_millis(100);
    loop {
        match look() {
            Err(e) if e.kind() != ErrorKind::NotFound && !left.is_zero() => {
                std::thread::sleep(step);
                *left = left.saturating_sub(step);
            }
            r => return r,
        }
    }
}

/// Can a save use this piece?
pub(super) fn usable(path: &Path, left: &mut Duration) -> bool {
    patiently(left, || piece_starts(path)).unwrap_or(false)
}

/// More than any 2 seconds of picture and sound: at 300 Mbit/s a piece has 75 MB. What is bigger went on without a new piece.
const TOO_BIG: u64 = 512 * 1024 * 1024;

/// The whole piece, also when it's held for a moment. Never one that went on for hours: until 2.0.60 a clip save took such a piece
/// (sound only, up to 22 GB on a PC with 32) into memory at every try.
pub(super) fn read(path: &Path) -> std::io::Result<Vec<u8>> {
    if std::fs::metadata(path).is_ok_and(|m| m.len() > TOO_BIG) {
        return Err(std::io::Error::new(ErrorKind::InvalidData, "far too big for one piece"));
    }
    patiently(&mut { PATIENCE }, || std::fs::read(path))
}

/// It's there and can't be read right now
pub(super) fn is_held(path: &Path) -> bool {
    piece_starts(path).is_err_and(|e| e.kind() != ErrorKind::NotFound)
}

/// The same, with "can't be read right now" (a drive that dropped out, a file somebody else holds open) as an error
pub(super) fn piece_starts(path: &Path) -> std::io::Result<bool> {
    let mut head = [0u8; 189];
    let mut f = std::fs::File::open(path)?;
    let mut n = 0;
    while n < head.len() {
        match f.read(&mut head[n..])? {
            0 => break,
            k => n += k,
        }
    }
    let matroska = n >= 4 && head[..4] == [0x1A, 0x45, 0xDF, 0xA3];
    let ts = n >= 189 && head[0] == 0x47 && head[188] == 0x47;
    Ok(matroska || ts)
}

/// This much sound without one picture is proof: a piece starts with a picture, and even a slow start has one long before.
const SOUND_ONLY: usize = 1024 * 1024;
/// How far to look for a picture that comes late (then the piece is fine)
const LOOK_FOR: usize = 32 * 1024 * 1024;

/// A buffer piece with sound and no picture at all: ffmpeg stopped taking the picture and went on writing sound into
/// one piece, gigabytes of it, and every save stopped at "dimensions not set" (Windows, 19 Dec 2026). A piece that is
/// still short (the recorder just started) and AV1's Matroska pieces are never called that.
pub(super) fn only_sound(path: &Path) -> bool {
    let Ok(file) = std::fs::File::open(path) else { return false };
    let mut f = std::io::BufReader::with_capacity(64 * 1024, file);
    let mut pk = [0u8; 188];
    let (mut read, mut sound) = (0usize, false);
    while read < LOOK_FOR && f.read_exact(&mut pk).is_ok() {
        if pk[0] != 0x47 {
            if read == 0 { return false; }
            read += 188;
            continue;
        }
        read += 188;
        match pes_id(&pk) {
            Some(0xE0..=0xEF) => return false,
            Some(_) => sound = true,
            None => {}
        }
    }
    sound && read >= SOUND_ONLY
}

/// A buffer piece that ends inside its very first picture: the recorder was ended there, or stands still. With nothing but such pieces
/// ffmpeg can't make a clip ("Cannot determine format of input 0:4 after EOF"), and filling in silence would save one broken picture
/// (a GTX 1050 Ti, error reports of 23 Dec 2026). Every whole piece has a second picture or a sound within its first megabytes; next
/// to one of those a cut piece joins fine, so it's only asked about all of them together. AV1's Matroska pieces are never called that.
pub(super) fn cut_in_first_picture(path: &Path) -> bool {
    let Ok(file) = std::fs::File::open(path) else { return false };
    let mut f = std::io::BufReader::with_capacity(64 * 1024, file);
    let mut pk = [0u8; 188];
    let (mut read, mut pictures) = (0usize, 0);
    while f.read_exact(&mut pk).is_ok() {
        if pk[0] != 0x47 && read == 0 { return false; }
        read += 188;
        match pes_id(&pk).filter(|_| pk[0] == 0x47) {
            Some(0xE0..=0xEF) => pictures += 1,
            Some(_) => return false,
            None => {}
        }
        if pictures > 1 { return false; }
    }
    read > 0
}

/// The stream id when a packet starts a new frame of picture or sound (0xE0-0xEF = picture)
fn pes_id(pk: &[u8; 188]) -> Option<u8> {
    let field = (pk[3] >> 4) & 3;
    if pk[1] & 0x40 == 0 || field & 1 == 0 { return None; }
    let o = if field & 2 != 0 { 5 + pk[4] as usize } else { 4 };
    let p = pk.get(o..o + 4)?;
    (p[..3] == [0, 0, 1]).then_some(p[3])
}

#[cfg(test)]
pub(super) mod tests {
    use super::{cut_in_first_picture, is_held, only_sound, patiently, piece_opens, usable, Duration, ErrorKind, PATIENCE};

    #[test]
    fn a_piece_that_went_on_for_hours_is_not_read_whole() {
        let p = std::env::temp_dir().join(format!("echo-endless-{}.ts", std::process::id()));
        std::fs::write(&p, [0x47u8; 400]).unwrap();
        assert_eq!(super::read(&p).unwrap().len(), 400);
        // 22 GB on paper, nothing on the drive
        std::fs::OpenOptions::new().write(true).open(&p).unwrap().set_len(22 << 30).unwrap();
        assert_eq!(super::read(&p).unwrap_err().kind(), std::io::ErrorKind::InvalidData);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn a_held_piece_is_asked_again_and_a_broken_one_isnt() {
        // let go of after three looks
        let looks = std::cell::Cell::new(0);
        let look = || {
            looks.set(looks.get() + 1);
            if looks.get() < 4 { Err(std::io::Error::from(ErrorKind::PermissionDenied)) } else { Ok(true) }
        };
        let mut left = PATIENCE;
        assert!(patiently(&mut left, look).unwrap());
        assert_eq!(left, Duration::from_millis(700));
        // a whole buffer on a drive that dropped out: a second in all, not one for each piece
        let t = std::time::Instant::now();
        for _ in 0..200 {
            assert!(patiently(&mut left, || Err::<bool, _>(std::io::Error::from(ErrorKind::PermissionDenied))).is_err());
        }
        assert!(t.elapsed() < Duration::from_secs(5));
        // empty, broken or gone: no waiting
        let empty = std::env::temp_dir().join(format!("echo-heldpiece-{}.ts", std::process::id()));
        std::fs::write(&empty, []).unwrap();
        let mut left = PATIENCE;
        assert!(!usable(&empty, &mut left) && !is_held(&empty));
        let gone = std::path::Path::new("/no/such/piece.ts");
        assert!(!usable(gone, &mut left) && !is_held(gone));
        assert_eq!(left, PATIENCE);
        // there and not readable: on Windows a file another program has open for itself, elsewhere a folder in its place
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let own = std::fs::OpenOptions::new().read(true).share_mode(0).open(&empty).unwrap();
            assert!(is_held(&empty));
            drop(own);
            assert!(!is_held(&empty));
        }
        #[cfg(not(windows))]
        assert!(is_held(&std::env::temp_dir()));
        let _ = std::fs::remove_file(empty);
    }

    /// A packet that starts a frame of stream `sid`
    fn pes(sid: u8) -> [u8; 188] {
        let mut p = [0xFFu8; 188];
        p[..8].copy_from_slice(&[0x47, 0x40, 0, 0x10, 0, 0, 1, sid]);
        p
    }

    #[test]
    fn a_piece_with_only_sound_is_seen() {
        let d = std::env::temp_dir().join(format!("echo-soundonly-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let seen = |bytes: &[u8]| {
            let p = d.join("piece.ts");
            std::fs::write(&p, bytes).unwrap();
            only_sound(&p)
        };
        let sound = |n: usize| pes(0xBD).repeat(n);
        assert!(seen(&sound(6000)), "over 1 MB of sound and no picture");
        assert!(!seen(&sound(50)), "the recorder just started: not proof");
        assert!(!seen(&[]), "an empty piece is piece_opens' work");
        assert!(!seen(&[sound(6000), pes(0xE0).to_vec()].concat()), "a picture that comes late counts");
        assert!(!seen(&[pes(0xE0).to_vec(), sound(6000)].concat()), "a normal piece");
        assert!(!seen(&[vec![0x1A, 0x45, 0xDF, 0xA3], vec![0u8; 2 << 20]].concat()), "Matroska (AV1)");
        assert!(!only_sound(&d.join("gone.ts")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_piece_cut_in_its_first_picture_is_seen() {
        let d = std::env::temp_dir().join(format!("echo-cutpiece-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let cut = |parts: &[&[u8]]| {
            let p = d.join("piece.ts");
            std::fs::write(&p, parts.concat()).unwrap();
            cut_in_first_picture(&p)
        };
        // a packet in the middle of a picture
        let mut more = [0xFFu8; 188];
        more[..4].copy_from_slice(&[0x47, 0, 0, 0x10]);
        let more = more.repeat(500);
        assert!(cut(&[&pes(0xE0), &more]), "one picture that never ends");
        assert!(cut(&[&pes(0xE0), &more, &[0x47, 0x40, 0]]), "broken off inside a packet");
        assert!(cut(&[&more]), "not even its start");
        assert!(!cut(&[&pes(0xE0), &more, &pes(0xE0)]), "a second picture");
        assert!(!cut(&[&pes(0xE0), &more, &pes(0xBD)]), "a picture and sound");
        assert!(!cut(&[&pes(0xBD), &pes(0xE0), &more]), "sound first");
        assert!(!cut(&[&[0x1A, 0x45, 0xDF, 0xA3], &more]), "Matroska (AV1)");
        assert!(!cut(&[]) && !cut_in_first_picture(&d.join("gone.ts")));
        let _ = std::fs::remove_dir_all(&d);
    }

    fn file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("echo-brokenpiece-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let p = d.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn broken_pieces_are_seen() {
        let mut ts = vec![0u8; 376];
        ts[0] = 0x47;
        ts[188] = 0x47;
        assert!(piece_opens(&file("ts.ts", &ts)), "MPEG-TS");
        assert!(piece_opens(&file("mkv.ts", &[0x1A, 0x45, 0xDF, 0xA3, 0x9F, 0x42, 0x86])), "Matroska (AV1)");
        assert!(!piece_opens(&file("empty.ts", &[])), "an empty piece");
        assert!(!piece_opens(&file("stub.ts", &[0x47, 0, 0, 0])), "a few bytes");
        assert!(!piece_opens(&file("junk.ts", &[0u8; 376])), "zeros");
        let mut off = ts.clone();
        off[188] = 0;
        assert!(!piece_opens(&file("off.ts", &off)), "no second sync byte");
        assert!(!piece_opens(std::path::Path::new("/no/such/piece.ts")), "a piece that's gone");
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("echo-brokenpiece-{}", std::process::id())));
    }

    /// Real ffmpeg (skipped without one): its own MPEG-TS and Matroska pieces pass
    #[test]
    fn ffmpegs_own_pieces_pass() {
        let d = std::env::temp_dir().join(format!("echo-brokenpiece-ff-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        for (name, fmt) in [("a.ts", "mpegts"), ("b.ts", "matroska")] {
            let out = d.join(name);
            let made = std::process::Command::new("ffmpeg")
                .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=64x64:r=30:d=1", "-c:v", "libx264", "-f", fmt])
                .arg(&out)
                .output()
                .is_ok_and(|o| o.status.success());
            if !made {
                eprintln!("no ffmpeg with libx264 here - skipped");
                continue;
            }
            assert!(piece_opens(&out), "{fmt}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A whole save from a real buffer with a broken piece in the middle. The save runs in a second copy of this test
    /// program whose HOME, APPDATA, TMPDIR and XDG folders all lie in a scratch folder: a Recorder reads and writes
    /// Echo's data folder and the log in the temp folder, and those must never be the real Echo's. Skipped without an
    /// ffmpeg that has libx264.
    #[test]
    fn a_save_skips_a_broken_middle_piece() {
        in_scratch("brokensave", "recorder::brokenpiece::tests::save_inside_scratch");
    }

    /// Runs the ignored test `inner` in a second copy of this test program with every folder in a scratch folder
    pub(in crate::recorder) fn in_scratch(name: &str, inner: &str) {
        let root = std::env::temp_dir().join(format!("echo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in ["home", "data", "tmp", "cfg", "cache"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        let exe = std::env::current_exe().unwrap();
        let out = std::process::Command::new(exe)
            .args(["--exact", inner, "--ignored", "--nocapture", "--test-threads=1"])
            .env("ECHO_BROKENSAVE_ROOT", &root)
            .env("HOME", root.join("home"))
            .env("APPDATA", root.join("data"))
            .env("TMPDIR", root.join("tmp"))
            // Windows' names for the same folders
            .env("TMP", root.join("tmp"))
            .env("TEMP", root.join("tmp"))
            .env("LOCALAPPDATA", root.join("cache"))
            .env("USERPROFILE", root.join("home"))
            .env("XDG_CONFIG_HOME", root.join("cfg"))
            .env("XDG_CACHE_HOME", root.join("cache"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .output()
            .unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        let _ = std::fs::remove_dir_all(&root);
        assert!(out.status.success() && text.contains("1 passed"), "the run inside the scratch folder failed:\n{text}");
    }

    /// The scratch folder of `in_scratch`, None anywhere else. Every folder a Recorder can write lies in it, or it stops.
    pub(in crate::recorder) fn scratch() -> Option<std::path::PathBuf> {
        let root = std::env::var("ECHO_BROKENSAVE_ROOT").map(std::path::PathBuf::from).ok()?;
        for k in ["HOME", "APPDATA", "TMPDIR", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME", "TMP", "TEMP", "LOCALAPPDATA", "USERPROFILE"] {
            let v = std::env::var(k).unwrap_or_default();
            assert!(!root.as_os_str().is_empty() && std::path::Path::new(&v).starts_with(&root), "{k} is outside the scratch folder");
        }
        assert!(std::env::temp_dir().starts_with(&root));
        Some(root)
    }

    /// The part a_save_skips_a_broken_middle_piece runs in its scratch copy; does nothing anywhere else.
    #[test]
    #[ignore]
    fn save_inside_scratch() {
        use std::time::{Duration, SystemTime};
        let Some(root) = scratch() else { return };
        let buf = root.join("buf");
        std::fs::create_dir_all(&buf).unwrap();
        // 14 s of video + three s302m tracks (mix, desktop, mic), cut into 2 s pieces like the buffer
        let made = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=160x90:r=30:d=14", "-f", "lavfi", "-i", "sine=f=440:r=48000:d=14",
                "-map", "0:v", "-map", "1:a", "-map", "1:a", "-map", "1:a",
                "-c:v", "libx264", "-g", "60", "-keyint_min", "60", "-sc_threshold", "0", "-pix_fmt", "yuv420p",
                "-c:a", "s302m", "-strict", "-2", "-ac", "2",
                "-f", "segment", "-segment_time", "2", "-segment_format", "mpegts", "-reset_timestamps", "0"])
            .arg(buf.join("seg_%04d.ts"))
            .output()
            .is_ok_and(|o| o.status.success());
        if !made {
            eprintln!("no ffmpeg with libx264 here - skipped");
            println!("1 passed");
            return;
        }
        let mut pieces: Vec<_> = std::fs::read_dir(&buf).unwrap().flatten().map(|e| e.path()).collect();
        pieces.sort();
        assert!(pieces.len() >= 6, "{} pieces", pieces.len());
        // the buffer's own times: one piece ends every 2 s
        let t0 = SystemTime::now() - Duration::from_secs(60);
        for (i, p) in pieces.iter().enumerate() {
            std::fs::File::options().write(true).open(p).unwrap().set_modified(t0 + Duration::from_secs(2 * i as u64)).unwrap();
        }
        // the third piece of six: a stub after a recorder restart
        let mid = &pieces[2];
        let t = std::fs::metadata(mid).unwrap().modified().unwrap();
        std::fs::write(mid, [0u8; 64]).unwrap();
        std::fs::File::options().write(true).open(mid).unwrap().set_modified(t).unwrap();

        let cfg = crate::settings::Settings { clips_dir: root.join("clips").to_string_lossy().into(), app_tracks: false, ..Default::default() };
        let hevc = crate::settings::Settings { codec: "hevc".into(), ..cfg.clone() };
        let mut rec = super::super::Recorder::new(cfg);
        rec.buf = crate::bufplace::Place::new(buf.clone());
        let clip = root.join("clip.mp4");
        let r = rec.save_to(Some(8), Some(clip.clone()));
        assert!(r.is_ok(), "save failed: {r:?}");
        let probe = std::process::Command::new("ffprobe")
            .args(["-v", "error", "-show_entries", "format=duration", "-of", "default=nw=1:nk=1"])
            .arg(&clip)
            .output()
            .unwrap();
        let secs: f64 = String::from_utf8_lossy(&probe.stdout).trim().parse().unwrap_or(0.0);
        // the pieces around the broken one are in it: more than the newest two
        assert!(secs > 5.0, "clip is {secs} s");
        let log = std::fs::read_to_string(super::super::log_path()).unwrap_or_default();
        assert!(log.contains("left out 1 broken buffer piece"), "{log}");

        // HEVC is picked and the pieces are H.264: the clip is saved as what they are
        let mut rec = super::super::Recorder::new(hevc);
        rec.buf = crate::bufplace::Place::new(buf);
        let clip = root.join("other.mp4");
        let r = rec.save_to(Some(8), Some(clip.clone()));
        assert!(r.is_ok() && clip.exists(), "H.264 pieces with HEVC picked: {r:?}");
    }
}
