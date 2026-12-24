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
    /// anything else
    Failed,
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

fn protected() -> bool {
    #[cfg(windows)]
    {
        let (policy, own) = crate::winutil::folder_protection();
        protection_on(policy, own)
    }
    #[cfg(not(windows))]
    false
}

const RANSOM: &str = "The clip couldn't be written - Windows' ransomware protection (Controlled folder access) may be blocking Echo. Allow EchoClip.exe and ffmpeg.exe in Windows Security, or pick another clips folder";

fn no_clips_folder(clips: &str, why: &str) -> String {
    format!("The clips folder {clips} isn't there - is its drive connected? ({why})")
}

/// Every try of a save failed. `refused` = ffmpeg couldn't create the file `out` in one of them
pub(super) fn not_joined(refused: bool, clips: &str, out: &Path) -> String {
    if refused {
        log_line(&format!("save: ffmpeg couldn't write - {}", look(out.parent().unwrap_or(Path::new(clips)))));
    }
    join_failed(refused, fs::metadata(clips).err().map(|e| no_clips_folder(clips, &e.to_string())), protected(), cfg!(windows))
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
    let test = dir.join(format!(".echo-{}.saving.tmp", std::process::id())); // left behind, it goes with the other leftovers
    let own = match fs::File::create_new(&test).and_then(|mut f| f.write_all(b"echo")).and_then(|_| fs::remove_file(&test)) {
        Ok(()) => "yes".to_string(),
        Err(e) => format!("no, error {}", e.raw_os_error().unwrap_or(0)), // English for everybody
    };
    #[cfg(windows)]
    let guard = format!(", protection by policy and here: {:?}", crate::winutil::folder_protection()); // English for everybody
    #[cfg(not(windows))]
    let guard = "";
    format!("folder there: {}, Echo can: {own}{guard}", if dir.is_dir() { "yes" } else { "no" }) // English for everybody
}

/// The game's folder in the clips folder couldn't be made
pub(super) fn no_folder(clips: &str, dir: &Path, e: &std::io::Error) -> String {
    let gone = fs::metadata(clips).err().map(|e| no_clips_folder(clips, &e.to_string()));
    let name = place(clips, dir);
    folder_text(gone, &name, e.raw_os_error(), &e.to_string(), protected())
}

/// The protection answers 5, or 2 as if there were no such folder
fn folder_text(gone: Option<String>, name: &str, code: Option<i32>, why: &str, protected: bool) -> String {
    match gone {
        Some(t) => t,
        None if protected && matches!(code, Some(2 | 5)) => RANSOM.into(),
        // names stand in quotes here and below: an error report takes out what is quoted (errsend.rs)
        None => format!("Echo couldn't make the folder \"{name}\" in your clips folder ({why})"),
    }
}

/// The finished clip `tmp` couldn't get its name
pub(super) fn not_named(clips: &str, tmp: &Path, why: &str) -> String {
    if !tmp.exists() {
        let gone = fs::metadata(clips).err().map(|e| no_clips_folder(clips, &e.to_string()));
        return lost_text(gone, why, cfg!(windows));
    }
    log_line(&format!("save: the finished clip is still there as {}", tmp.display()));
    left_text(&place(clips, tmp), why, protected())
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

/// Leftovers are cleaned up after an hour (`remove_stale_tmp`), so a whole clip must not go without a word
fn left_text(file: &str, why: &str, protected: bool) -> String {
    if protected {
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
            assert_eq!(folder_text(None, "CS2", Some(code), "x", true), RANSOM);
            assert_eq!(folder_text(None, "CS2", Some(code), "x", false), "Echo couldn't make the folder \"CS2\" in your clips folder (x)");
        }
        assert!(folder_text(None, "CS2", Some(112), "disk full", true).contains("(disk full)"), "another reason than the protection's");
        assert!(folder_text(Some("gone".into()), "CS2", Some(2), "x", true) == "gone");

        let file = "CS2/CS2 2026-12-23 20-00-00 (Echo).saving.tmp";
        for on in [true, false] {
            let t = left_text(file, "os error 2", on);
            assert!(t.contains(&format!("as \"{file}\" - ")) && !t.contains("was gone") && t.contains("ransomware") == on, "{t}");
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
        // the drive is away, then only the clip is
        assert!(not_named(&clips, &tmp, "x").contains("is its drive connected?"));
        fs::create_dir_all(d.join("CS2")).unwrap();
        assert!(not_named(&clips, &tmp, "x").contains("was gone"));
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
            rec.buf_dir = buf.clone();
            let clip = root.join(format!("{n}.mp4"));
            let r = rec.save_to(Some(4), Some(clip.clone()));
            assert!(r.is_ok(), "{empty}: {r:?}\n{}", fs::read_to_string(log_path()).unwrap_or_default());
            let o = Command::new("ffprobe").args(["-v", "error", "-count_packets", "-show_entries", "stream=codec_type,nb_read_packets", "-of", "csv=p=0"]).arg(&clip).output().unwrap();
            let (pictures, sound) = packets(&String::from_utf8_lossy(&o.stdout));
            assert!(pictures >= 120 && sound.len() == 7 && !sound.contains(&0), "{empty}: {pictures} pictures, sound {sound:?}");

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
