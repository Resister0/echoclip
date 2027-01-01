//! A clip that couldn't be joined or written: what ffmpeg's own words prove, and what the person reads.
//!
//! Windows' ransomware protection was blamed for every failed join on a PC that has it on, also for a broken buffer piece, and never
//! when only Echo itself was stopped (making the game's folder, naming the finished clip): that was a bare "os error 2" (error
//! reports, 23 Dec 2026). Now it's named only where writing was what failed. Nothing here changes a save that works.

use super::*;

/// how one join ended
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Join {
    Worked,
    /// ffmpeg couldn't create the clip's file
    Refused,
    /// ffmpeg couldn't, and the system says no to Echo in that folder too: no other try gets in (sidewrite.rs)
    Shut,
    /// anything else
    Failed,
}

impl Join {
    /// an ffmpeg that writes one file
    pub(super) fn of(r: std::io::Result<std::process::Output>) -> Join {
        match r {
            Ok(o) if o.status.success() => Join::Worked,
            Ok(o) if output_refused(&String::from_utf8_lossy(&o.stderr)) => Join::Refused,
            _ => Join::Failed,
        }
    }
}

/// ffmpeg says "Error opening output files" for a piece without sound or an option it doesn't know too: only these two reasons are
/// about the file itself. Its words are English everywhere.
pub(super) fn output_refused(said: &str) -> bool {
    [r"Error opening output files: No such file or directory", r"Error opening output files: Permission denied"].iter().any(|w| said.contains(w))
}

/// ffmpeg's words for a sound track without a single packet: up to version 7, and since version 8
pub(super) fn no_sound_track(said: &str) -> bool {
    said.contains(r"sample rate not set") || said.lines().any(|l| l.contains(r"Cannot determine format of input") && l.contains(r"after EOF"))
}

/// ffprobe's "video,120" / "audio,N/A" lines: (pictures, packets of each sound track)
pub(super) fn packets(out: &str) -> (u64, Vec<u64>) {
    let (mut pictures, mut sound) = (0, vec![]);
    for l in out.lines() {
        let mut w = l.trim().split(',');
        let (kind, n) = (w.next().unwrap_or(""), w.next().and_then(|n| n.trim().parse().ok()).unwrap_or(0));
        match kind {
            r"video" => pictures += n,
            r"audio" => sound.push(n),
            _ => {}
        }
    }
    (pictures, sound)
}

/// May the empty tracks be filled with silence? A piece cut in its first picture has no sound either, and would come out as a "clip"
/// of one broken picture.
pub(super) fn fill_with_silence(pictures: u64, sound: &[u64]) -> bool {
    pictures >= 2 && sound.contains(&0)
}

/// The ransomware protection is on: a company's policy decides, else the switch in Windows Security (1 = on, 2 = it only watches)
#[cfg_attr(not(windows), allow(dead_code))]
fn protection_on(policy: Option<u32>, own: Option<u32>) -> bool {
    policy.or(own) == Some(1)
}

/// The system said no (`no`): is it the protection, and the words for the log. Windows' setting is read here only, once, and never before a
/// write was refused.
fn guard(no: bool) -> (bool, String) {
    #[cfg(windows)]
    if no {
        let (policy, own) = crate::winutil::folder_protection();
        return (protection_on(policy, own), format!(", protection by policy and here: {:?}", (policy, own))); // English for everybody
    }
    let _ = no;
    (false, String::new())
}

fn number(e: &std::io::Error) -> i32 {
    e.raw_os_error().unwrap_or(0)
}

// Another folder comes first: it needs no protection lowered. A program Windows let in has to start again before it counts.
const RANSOM: &str = "Echo can't write into your clips folder. Windows' ransomware protection (Controlled folder access) may be blocking it. In Settings > Storage, pick a folder outside Videos, Documents and Pictures, or allow EchoClip.exe and ffmpeg.exe in Windows Security and restart Echo";
const NO_RIGHTS: &str = "Echo can't write into your clips folder. Pick another one in Settings > Storage";
const RANSOM_KEPT: &str = "The clip is kept in another folder, because Echo can't write into your clips folder. Windows' ransomware protection (Controlled folder access) may be blocking it. In Settings > Storage, pick a folder outside Videos, Documents and Pictures, or allow EchoClip.exe and ffmpeg.exe in Windows Security and restart Echo. The clip moves over then";
const KEPT: &str = "The clip is kept in another folder, because Echo can't write into your clips folder. Pick another one in Settings > Storage, and the clip moves over";

/// A folder that couldn't be made or written into: what the person reads. `kept` = the system said no to a folder that is there, so the
/// clip can go elsewhere (keptclips.rs), and what they read then.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct No {
    pub text: String,
    pub kept: Option<&'static str>,
}

impl No {
    fn shut(protected: bool) -> No {
        let (text, kept) = if protected { (RANSOM, RANSOM_KEPT) } else { (NO_RIGHTS, KEPT) };
        No { text: text.into(), kept: Some(kept) }
    }

    fn other(text: String) -> No {
        No { text, kept: None }
    }
}

pub(super) fn is_kept(said: &str) -> bool {
    said == RANSOM_KEPT || said == KEPT
}

/// The clips folder itself couldn't be made, or not written into. A report takes the last of these log lines along (errsend.rs)
pub(super) fn no_clips(clips: &str, e: &std::io::Error) -> No {
    let no = closed(clips, e);
    let (on, said) = guard(no);
    log_line(&format!("save: the clips folder - error {}{said}", number(e)));
    clips_no(clips, e, no.then_some(on))
}

/// The same at the recorder's start, where nobody has saved anything yet: Windows' setting isn't read. "Not found" for a folder in one that
/// is there is an answer only the protection gives.
pub(super) fn no_start(clips: &str, e: &std::io::Error) -> No {
    clips_no(clips, e, closed(clips, e).then_some(cfg!(windows) && number(e) == 2))
}

/// On Linux a missing folder says "no permission" for a USB drive that isn't plugged in (its place belongs to the system), so only one that is
/// there counts as closed
fn closed(clips: &str, e: &std::io::Error) -> bool {
    let dir = Path::new(clips);
    (cfg!(windows) || dir.is_dir()) && keptclips::refused(e, dir)
}

/// `no` = the folder is closed, and whether by the protection
fn clips_no(clips: &str, e: &std::io::Error, no: Option<bool>) -> No {
    use std::io::ErrorKind::{ReadOnlyFilesystem, StorageFull};
    match (e.kind(), no) {
        (StorageFull, _) => No::other("Your clips can't be saved, because the drive they go to is full".into()),
        (ReadOnlyFilesystem, _) => No::other("Your clips can't be saved, because the drive they go to is write-protected".into()),
        (_, Some(protected)) => No::shut(protected),
        _ => No::other(no_clips_folder(clips, &e.to_string())),
    }
}

/// ffmpeg and Echo were both refused
pub(super) fn shut() -> No {
    let (on, said) = guard(true);
    log_line(&format!("save: nobody may write there{said}"));
    No::shut(on)
}

fn no_clips_folder(clips: &str, why: &str) -> String {
    format!("The clips folder {clips} isn't there - is its drive connected? ({why})")
}

/// Every try of a save failed. `refused` = ffmpeg couldn't create the file `out` in one of them
pub(super) fn not_joined(refused: bool, clips: &str, out: &Path) -> String {
    let (on, said) = guard(refused);
    if refused {
        log_line(&format!("save: ffmpeg couldn't write - {}{said}", look(out.parent().unwrap_or(Path::new(clips)))));
    }
    join_failed(refused, fs::metadata(clips).err().map(|e| no_clips_folder(clips, &e.to_string())), on, cfg!(windows))
}

/// `gone` = the sentence for a clips folder that isn't there now
fn join_failed(refused: bool, gone: Option<String>, protected: bool, windows: bool) -> String {
    match gone {
        _ if !refused => "ffmpeg failed to join the clip".into(),
        Some(t) => t,
        None if protected => RANSOM.into(),
        // a drive that dropped out for a moment can be back by now, so nobody is blamed
        None if windows => "ffmpeg couldn't write into the clips folder. Is its drive still connected? If it is, a security program may be blocking ffmpeg.exe".into(),
        None => "ffmpeg couldn't write into the clips folder. Is its drive still connected, and may you write there?".into(),
    }
}

/// For the log only, since it says how things are now and not a moment ago: is the folder there, and can Echo itself write into it?
/// Short, because an error report takes 140 characters of a line.
fn look(dir: &Path) -> String {
    let own = match sidewrite::echo_can(dir) {
        Ok(()) => "yes".to_string(),
        Err(e) => format!("no, error {}", number(&e)), // English for everybody
    };
    format!("folder there: {}, Echo can: {own}", if dir.is_dir() { "yes" } else { "no" }) // English for everybody
}

/// The game's folder in the clips folder couldn't be made
pub(super) fn no_folder(clips: &str, dir: &Path, e: &std::io::Error) -> No {
    let no = keptclips::refused(e, dir);
    let (on, said) = guard(no);
    log_line(&format!("save: the game's folder - error {}{said}", number(e)));
    let gone = fs::metadata(clips).err().map(|e| no_clips_folder(clips, &e.to_string()));
    folder_no(gone, &place(clips, dir), no.then_some(on), &e.to_string())
}

fn folder_no(gone: Option<String>, name: &str, no: Option<bool>, why: &str) -> No {
    match (gone, no) {
        (Some(t), _) => No::other(t),
        (None, Some(protected)) => No::shut(protected),
        // names stand in quotes here and below: an error report takes out what is quoted (errsend.rs)
        (None, None) => No::other(format!("Echo couldn't make the folder \"{name}\" in your clips folder ({why})")),
    }
}

/// A file that couldn't get its new name (`rename_patient`)
pub(super) fn rename_words(e: &std::io::Error) -> String {
    if e.raw_os_error() == Some(32) {
        "The clip is open in another program (a video player or editor) - close it and try again".into()
    } else {
        e.to_string()
    }
}

/// The finished clip `tmp` couldn't get its name `fin`
pub(super) fn not_named(clips: &str, tmp: &Path, fin: &Path, e: &std::io::Error) -> String {
    let why = &rename_words(e);
    if !tmp.exists() {
        let gone = fs::metadata(clips).err().map(|e| no_clips_folder(clips, &e.to_string()));
        return lost_text(gone, why, cfg!(windows));
    }
    // the self-test's clip lies in the temp folder and is nobody's
    let later = fin.starts_with(clips) && keptclips::name_later(tmp, fin, clips);
    let (on, said) = guard(keptclips::refused(e, tmp.parent().unwrap_or(tmp)));
    log_line(&format!("save: the finished clip has no name - error {}{said}", number(e)));
    log_line(&format!("save: it is still there as {}", tmp.display())); // a line of its own: a report takes the one above
    left_text(&place(clips, tmp), why, on, later)
}

/// Where it lies in the clips folder. With its folder: most clips lie in their game's, and the bare name sent people to the wrong place.
fn place(clips: &str, tmp: &Path) -> String {
    tmp.strip_prefix(clips).unwrap_or(tmp).to_string_lossy().into_owned()
}

/// The clip isn't there any more. With its whole folder (a drive that dropped out) nobody took it, and only Windows has programs that do.
fn lost_text(gone: Option<String>, why: &str, windows: bool) -> String {
    match gone {
        Some(t) => t,
        None if windows => format!("The finished clip was gone before Echo could name it. A security program may have taken it ({why})"),
        None => format!("The finished clip was gone before Echo could name it ({why})"),
    }
}

/// `later` = it's on the list and gets its name by itself (keptclips.rs). Without that, leftovers are cleaned up after an hour
/// (`remove_stale_tmp`), so a whole clip must not go without a word.
fn left_text(file: &str, why: &str, protected: bool, later: bool) -> String {
    if later && protected {
        format!("Echo couldn't name the finished clip. Windows' ransomware protection may be blocking it. The clip is in your clips folder as \"{file}\". In Settings > Storage, pick a folder outside Videos, Documents and Pictures for new clips, or allow EchoClip.exe in Windows Security and restart Echo, then this one gets its name too")
    } else if later {
        format!("Echo couldn't give the finished clip its name ({why}). It's in your clips folder as \"{file}\", and Echo tries again later")
    } else if protected {
        format!("Windows' ransomware protection may have kept Echo from naming the clip. Allow EchoClip.exe and ffmpeg.exe in Windows Security. The clip stays in your clips folder for an hour as \"{file}\" - give it the ending .mp4 to keep it")
    } else {
        format!("Echo couldn't give the finished clip its name ({why}). It stays in your clips folder for an hour as \"{file}\" - give it the ending .mp4 to keep it")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// how ffmpeg 8 ended with a missing folder, a read-only one, a piece without a sound track and a bitstream filter it hasn't got
    const ENDS: [(&str, bool); 4] = [
        ("[out#0/mp4 @ 0x5] Error opening output x.saving.tmp: No such file or directory\nError opening output file x.saving.tmp.\nError opening output files: No such file or directory", true),
        ("Error opening output files: Permission denied", true),
        ("Error opening output files: Invalid argument", false),
        ("Error opening output files: Bitstream filter not found", false),
    ];

    #[test]
    fn only_a_refused_file_is_blamed_on_the_protection() {
        for (said, refused) in ENDS {
            assert_eq!(output_refused(said), refused, "{said}");
            for on in [true, false] {
                let t = join_failed(output_refused(said), None, on, true);
                assert_eq!(t.contains("Controlled folder access"), refused && on, "{said}: {t}");
                assert_eq!(t == "ffmpeg failed to join the clip", !refused, "{t}");
            }
        }
        assert!(join_failed(true, None, true, true).contains("EchoClip.exe and ffmpeg.exe"));
        assert!(join_failed(true, None, false, true).contains("drive still connected"));
        assert!(!join_failed(true, None, false, false).contains(".exe"), "Linux");
        // the folder is gone: that's the reason, whatever else is on
        assert!(join_failed(true, Some(no_clips_folder("D:/Clips", "x")), true, true).contains("D:/Clips isn't there"));
    }

    #[test]
    fn a_policy_decides_over_the_switch() {
        assert!(protection_on(None, Some(1)) && protection_on(Some(1), Some(0)) && protection_on(Some(1), None));
        assert!(!protection_on(None, None) && !protection_on(Some(0), Some(1)) && !protection_on(None, Some(2)));
    }

    #[test]
    fn a_bare_system_error_says_what_echo_was_doing() {
        for code in [2, 5] {
            let e = std::io::Error::from_raw_os_error(code);
            assert!(!cfg!(windows) || keptclips::refused(&e, &std::env::temp_dir()), "{code}");
        }
        assert_eq!(folder_no(None, "CS2", Some(true), "x"), No { text: RANSOM.into(), kept: Some(RANSOM_KEPT) });
        assert_eq!(folder_no(None, "CS2", Some(false), "x"), No { text: NO_RIGHTS.into(), kept: Some(KEPT) });
        let full = folder_no(None, "CS2", None, "disk full");
        assert!(full.text.contains("(disk full)") && full.kept.is_none(), "another reason than the protection's");
        assert_eq!(folder_no(Some("gone".into()), "CS2", Some(true), "x"), No::other("gone".into()));
        assert_eq!(guard(false), (false, String::new()), "the setting is only read after a no");
        let full = std::io::Error::from(std::io::ErrorKind::StorageFull);
        assert!(no_clips("D:/Clips", &full).text.contains("they go to is full") && no_start("D:/Clips", &full).kept.is_none());
        assert!(is_kept(KEPT) && is_kept(RANSOM_KEPT) && !is_kept(RANSOM) && !is_kept(NO_RIGHTS));

        let file = "CS2/CS2 2026-12-23 20-00-00 (Echo).saving.tmp";
        for on in [true, false] {
            for later in [true, false] {
                let t = left_text(file, "os error 2", on, later);
                assert!(t.contains(&format!("as \"{file}\"")) && !t.contains("was gone") && t.contains("ransomware") == on, "{t}");
                assert_eq!(t.contains("for an hour"), !later, "{t}");
            }
        }
    }

    #[test]
    fn a_clip_that_is_gone_blames_the_drive_first() {
        for windows in [true, false] {
            let t = lost_text(None, "os error 2", windows);
            assert!(t.contains("was gone") && t.contains("(os error 2)") && t.contains("security program") == windows, "{t}");
            assert_eq!(lost_text(Some(no_clips_folder("E:/Clips", "x")), "os error 2", windows), no_clips_folder("E:/Clips", "x"));
        }
    }

    #[test]
    fn the_text_names_the_place_in_the_clips_folder() {
        let d = std::env::temp_dir().join(format!("echo-notnamed-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let clips = d.to_string_lossy().into_owned();
        let tmp = d.join("CS2").join("CS2 1 (Echo).saving.tmp");
        let e = std::io::Error::from_raw_os_error(2);
        // the drive is away, then only the clip is
        assert!(not_named(&clips, &tmp, &tmp, &e).contains("is its drive connected?"));
        fs::create_dir_all(d.join("CS2")).unwrap();
        assert!(not_named(&clips, &tmp, &tmp, &e).contains("was gone"));
        let _ = fs::remove_dir_all(&d);
        assert_eq!(Path::new(&place(&clips, &tmp)), Path::new("CS2").join("CS2 1 (Echo).saving.tmp"));
        assert_eq!(place(&clips, &d.join("Clip 1.saving.tmp")), "Clip 1.saving.tmp", "no folder of its own");
    }

    #[test]
    fn echo_looks_and_leaves_nothing_behind() {
        let d = std::env::temp_dir().join(format!("echo-joinwhy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        assert!(look(&d).contains("folder there: no, Echo can: no, error"));
        fs::create_dir_all(&d).unwrap();
        assert!(look(&d).starts_with("folder there: yes, Echo can: yes"));
        assert_eq!(fs::read_dir(&d).unwrap().count(), 0);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn an_empty_sound_track_is_known_in_both_wordings() {
        assert!(no_sound_track("[mp4 @ 0x5] Could not write header: sample rate not set"));
        assert!(no_sound_track("[af#0:4 @ 0x5] Cannot determine format of input 0:4 after EOF\nTask finished"));
        assert!(!no_sound_track("Cannot determine format of input stream 0:1"));
        assert!(!no_sound_track(ENDS[0].0));

        assert_eq!(packets("video,120\naudio,375\naudio,N/A\n"), (120, vec![375, 0]));
        assert_eq!(packets(""), (0, vec![]));
        assert!(fill_with_silence(120, &[375, 0]) && fill_with_silence(120, &[0, 0, 0]));
        assert!(!fill_with_silence(120, &[375, 375]), "no track is empty: something else is wrong");
        assert!(!fill_with_silence(1, &[0; 7]) && !fill_with_silence(0, &[0; 7]), "cut in its first picture");
        assert!(!fill_with_silence(120, &[]));
    }

    /// Real ffmpeg (skipped without one) and the real save, in a scratch copy of this test program
    #[test]
    fn a_track_without_sound_gets_silence_and_half_a_picture_is_no_clip() {
        brokenpiece::tests::in_scratch("silence", "recorder::joinwhy::tests::tracks_inside_scratch");
    }

    /// The part that runs in its scratch copy; does nothing anywhere else.
    #[test]
    #[ignore]
    fn tracks_inside_scratch() {
        let Some(root) = brokenpiece::tests::scratch() else { return };
        let mut rec = Recorder::new(Settings { clips_dir: root.join("clips").to_string_lossy().into(), app_tracks: true, ..Default::default() });
        // "-bsf:a:4" takes every packet out of the fifth track, "-bsf:a" out of all seven
        for (n, empty) in ["-bsf:a:4", "-bsf:a"].into_iter().enumerate() {
            let buf = root.join(format!("buf-{n}"));
            fs::create_dir_all(&buf).unwrap();
            let mut c = Command::new("ffmpeg");
            c.args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=160x90:r=30:d=6", "-f", "lavfi", "-i", "sine=f=440:r=48000:d=6", "-map", "0:v"]);
            for _ in 0..7 {
                c.args(["-map", "1:a"]);
            }
            c.args(["-c:v", "libx264", "-preset", "ultrafast", "-bf", "0", "-g", "60", "-keyint_min", "60", "-c:a", "s302m", "-strict", "-2", "-ac", "2"]);
            c.args([empty, "noise=drop=1", "-f", "segment", "-segment_time", "2", "-reset_timestamps", "1", "-segment_format", "mpegts"]);
            if !c.arg(buf.join("seg_%04d.ts")).output().is_ok_and(|o| o.status.success()) {
                eprintln!("no ffmpeg here that can make the pieces - skipped");
                return;
            }
            let start = SystemTime::now() - Duration::from_secs(60);
            for i in 0..3u64 {
                fs::File::options().write(true).open(buf.join(format!("seg_{i:04}.ts"))).unwrap().set_modified(start + Duration::from_secs(2 * i)).unwrap();
            }
            rec.buf = crate::bufplace::Place::new(buf.clone());
            let clip = root.join(format!("{n}.mp4"));
            let r = rec.save_to(Some(4), Some(clip.clone()));
            assert!(r.is_ok(), "{empty}: {r:?}\n{}", fs::read_to_string(log_path()).unwrap_or_default());
            let o = Command::new("ffprobe").args(["-v", "error", "-count_packets", "-show_entries", "stream=codec_type,nb_read_packets", "-of", "csv=p=0"]).arg(&clip).output().unwrap();
            let (pictures, sound) = packets(&String::from_utf8_lossy(&o.stdout));
            assert!(pictures >= 120 && sound.len() == 7 && !sound.contains(&0), "{empty}: {pictures} pictures, sound {sound:?}");
            let o = Command::new("ffprobe").args(["-v", "error", "-select_streams", "a", "-show_entries", "stream_tags=handler_name", "-of", "csv=p=0"]).arg(&clip).output().unwrap();
            let names = String::from_utf8_lossy(&o.stdout).lines().map(|l| l.trim().to_string()).collect::<Vec<_>>();
            assert!(names.len() == 7 && names[0] == "Mix" && names[1] == "Desktop" && names[3] == "Game", "{empty}: {names:?}");

            // the same piece cut inside its first picture: neither the save nor the join alone makes a clip of it
            let whole = fs::read(buf.join("seg_0001.ts")).unwrap();
            for i in 0..3 {
                let _ = fs::remove_file(buf.join(format!("seg_{i:04}.ts")));
            }
            let cut = buf.join("seg_0001.ts");
            fs::write(&cut, &whole[..8 * 188]).unwrap();
            let r = rec.save_to(Some(4), Some(root.join("cut.mp4")));
            assert!(r.as_ref().is_err_and(|e| e.starts_with("Buffer is empty")), "{r:?}");
            assert_eq!(rec.join(&[(SystemTime::now(), cut)], &root.join("cut.mp4")), Ok(Join::Failed));
        }
    }
}
