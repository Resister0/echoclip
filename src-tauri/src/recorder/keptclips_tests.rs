//! keptclips.rs: which errors are a no, what the list does, and a whole save into a folder that is really closed.

use super::*;

fn root(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("echo-kept-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("clips")).unwrap();
    d
}

fn shelf(root: &Path) -> Shelf {
    Shelf { list: root.join("kept-clips.json"), dir: root.join("own") }
}

#[test]
fn only_the_systems_own_no_counts() {
    use ErrorKind::{NotFound, Other, PermissionDenied, StorageFull};
    // (kind, code, a folder above is there, Windows, a no)
    for (kind, code, there, windows, no) in [
        (NotFound, 2, true, true, true),            // the protection
        (PermissionDenied, 5, true, true, true),    // the protection, or the folder's rights
        (NotFound, 2, false, true, false),
        (NotFound, 3, true, true, false),           // a USB drive that isn't plugged in
        (Other, 53, true, true, false),             // a network folder that is away
        (Other, 67, true, true, false),
        (Other, 32, true, true, false),             // in use
        (StorageFull, 112, true, true, false),
        (PermissionDenied, 13, true, false, true),  // Linux: another account's folder
        (NotFound, 2, true, false, false),          // Linux: really not there
    ] {
        assert_eq!(says_no(kind, Some(code), || there, windows), no, "{kind:?} {code} {there} {windows}");
    }
}

#[test]
fn a_clip_goes_home_and_never_over_another() {
    let r = root("home");
    let (s, clips) = (shelf(&r), r.join("clips"));
    assert_eq!(s.bring(&clips), 0);
    let tmp = s.place("CS2 1 (Echo).mp4".as_ref(), 10, |_| Some(u64::MAX)).unwrap();
    assert!(tmp.starts_with(&s.dir) && tmp.to_string_lossy().ends_with(".saving.tmp"));
    fs::write(&tmp, b"mine").unwrap();
    let at = s.keep(&tmp, &Path::new("CS2").join("CS2 1 (Echo).mp4").to_string_lossy()).unwrap();
    assert!(at.ends_with("CS2 1 (Echo).mp4") && !tmp.exists());

    fs::create_dir_all(clips.join("CS2")).unwrap();
    fs::write(clips.join("CS2/CS2 1 (Echo).mp4"), b"another").unwrap();
    assert_eq!(s.bring(&clips), 1);
    assert_eq!(fs::read(clips.join("CS2/CS2 1 (Echo).mp4")).unwrap(), b"another");
    assert_eq!(fs::read(clips.join("CS2/CS2 1 (Echo) (2).mp4")).unwrap(), b"mine");
    assert!(!at.exists() && !s.list.exists(), "nothing waits any more");
    fs::remove_dir_all(&r).unwrap();
}

#[test]
fn what_is_gone_leaves_the_list_and_what_was_never_on_it_comes_too() {
    let r = root("gone");
    let (s, clips) = (shelf(&r), r.join("clips"));
    fs::create_dir_all(&s.dir).unwrap();
    s.add(&s.dir.join("deleted.mp4"), "deleted.mp4").unwrap();
    s.add(&r.join("unplugged/x.saving.tmp"), "x.mp4").unwrap();
    fs::create_dir(r.join("empty")).unwrap(); // the place of a drive that isn't mounted
    s.add(&r.join("empty/y.saving.tmp"), "y.mp4").unwrap();
    s.add(&clips.join("x"), "../outside.mp4").unwrap();
    fs::write(clips.join("x"), b"x").unwrap();
    fs::write(s.dir.join("cut off.mp4"), b"whole").unwrap(); // Echo ended before it stood on the list
    fs::write(s.dir.join("half.saving.tmp"), b"ha").unwrap();
    assert_eq!(s.bring(&clips), 1);
    assert!(clips.join("cut off.mp4").exists() && s.dir.join("half.saving.tmp").exists() && !r.join("outside.mp4").exists());
    let left: Vec<String> = s.read().unwrap().into_iter().map(|k| k.rel).collect();
    assert_eq!(left, ["x.mp4", "y.mp4", "../outside.mp4"], "a drive that is away stays on it");
    fs::remove_dir_all(&r).unwrap();
}

#[test]
fn there_has_to_be_room() {
    let r = root("room");
    let s = shelf(&r);
    let ask = |need: u64, free: u64| s.place("a.mp4".as_ref(), need, |_| Some(free)).is_some();
    assert!(ask(1000, LEFT_FREE + 1000));
    assert!(!ask(1001, LEFT_FREE + 1000), "a small drive isn't filled up");
    assert!(!ask(MOST + 1, u64::MAX));
    assert!(s.place("a.mp4".as_ref(), 1, |_| None).is_none(), "the drive doesn't say");
    fs::remove_dir_all(&r).unwrap();
}

#[test]
fn another_drive_gets_a_whole_copy_with_its_time() {
    let r = root("across");
    let (from, to) = (r.join("a.mp4"), r.join("clips/a.mp4"));
    fs::write(&from, vec![7u8; 100_000]).unwrap();
    let old = SystemTime::now() - Duration::from_secs(86_400);
    fs::File::options().write(true).open(&from).unwrap().set_modified(old).unwrap();
    assert!(across(&from, &r.join("no folder/a.mp4")).is_err());
    assert!(from.exists(), "a failed copy costs nothing");
    across(&from, &to).unwrap();
    assert!(!from.exists() && fs::read(&to).unwrap().len() == 100_000 && fs::read_dir(r.join("clips")).unwrap().count() == 1);
    assert!(old.duration_since(modified(&to).unwrap()).unwrap_or_default().as_secs() < 2 && SystemTime::now().duration_since(modified(&to).unwrap()).unwrap().as_secs() > 80_000);
    fs::remove_dir_all(&r).unwrap();
}

/// The list is all that keeps a clip without a name from the clean-up
#[test]
fn a_list_nobody_can_read_costs_no_clip() {
    let r = root("list");
    let s = shelf(&r);
    let whole = |n: &str| s.whole()(n.as_ref());
    s.add(&r.join("clips/a.saving.tmp"), "a.mp4").unwrap();
    assert!(whole("a.saving.tmp") && !whole("b.saving.tmp") && !whole("a.importing.tmp"));

    let kept = fs::read(&s.list).unwrap();
    fs::remove_file(&s.list).unwrap();
    fs::create_dir(&s.list).unwrap(); // there, and can't be read
    assert!(whole("b.saving.tmp") && !whole("b.importing.tmp"));
    assert!(s.add(&r.join("clips/b.saving.tmp"), "b.mp4").is_err() && s.list.is_dir());
    assert_eq!(s.bring(&r.join("clips")), 0);
    fs::remove_dir(&s.list).unwrap();

    fs::write(&s.list, &kept[..kept.len() / 2]).unwrap(); // cut off
    assert!(whole("b.saving.tmp"));
    s.add(&r.join("clips/b.saving.tmp"), "b.mp4").unwrap();
    assert!(s.read().unwrap().len() == 1 && whole("a.saving.tmp"), "what was on the damaged one stays safe too");
    fs::remove_dir_all(&r).unwrap();
}

#[test]
fn half_files_go_and_a_name_that_waits_is_never_written_over() {
    let r = root("half");
    let s = shelf(&r);
    let place = || s.place("a.mp4".as_ref(), 1, |_| Some(u64::MAX)).unwrap();
    let first = place();
    fs::write(&first, b"whole").unwrap();
    s.add(&first, "a.mp4").unwrap();
    let second = place();
    assert!(second != first && second.to_string_lossy().ends_with(".saving.tmp"));
    fs::write(&second, b"ha").unwrap();
    s.sweep(SystemTime::now() - Duration::from_secs(3600));
    assert!(second.exists(), "a save may be writing it");
    s.sweep(SystemTime::now() + Duration::from_secs(5));
    assert!(first.exists() && !second.exists());
    fs::remove_dir_all(&r).unwrap();
}

/// A clip in a closed folder may not leave it. The others move all the same, and the next round begins with another one
#[cfg(target_os = "linux")]
#[test]
fn one_that_cant_move_holds_nobody_up() {
    use std::os::unix::fs::PermissionsExt as _;
    let r = root("stuck");
    let (s, clips, shut) = (shelf(&r), r.join("clips"), r.join("shut"));
    for d in [&s.dir, &shut] {
        fs::create_dir_all(d).unwrap();
    }
    for (at, rel) in [(shut.join("a.saving.tmp"), "a.mp4"), (shut.join("b.saving.tmp"), "b.mp4"), (s.dir.join("c.mp4"), "c.mp4")] {
        fs::write(&at, b"x").unwrap();
        s.add(&at, rel).unwrap();
    }
    fs::set_permissions(&shut, fs::Permissions::from_mode(0o555)).unwrap();
    if sidewrite::echo_can(&shut).is_ok() {
        return; // root may write everywhere
    }
    let left = || s.read().unwrap().into_iter().map(|k| k.rel).collect::<Vec<_>>();
    assert_eq!(s.bring(&clips), 1);
    assert!(clips.join("c.mp4").exists());
    assert_eq!(left(), ["b.mp4", "a.mp4"]);
    assert_eq!(s.bring(&clips), 0);
    assert_eq!(left(), ["a.mp4", "b.mp4"]);
    // nothing is copied to another drive when the first file couldn't go afterwards
    assert!(across(&shut.join("a.saving.tmp"), &clips.join("a.mp4")).is_err());
    assert_eq!(fs::read_dir(&clips).unwrap().count(), 1);
    fs::set_permissions(&shut, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(s.bring(&clips), 2);
    fs::remove_dir_all(&r).unwrap();
}

/// Real folders without the right to write, real ffmpeg (skipped without one), in a scratch copy of this test program
#[cfg(target_os = "linux")]
#[test]
fn a_clip_for_a_closed_folder_is_kept_and_comes_home() {
    brokenpiece::tests::in_scratch("kept", "recorder::keptclips::tests::closed_inside_scratch");
}

#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn closed_inside_scratch() {
    use std::os::unix::fs::PermissionsExt as _;
    let Some(root) = brokenpiece::tests::scratch() else { return };
    let clips = root.join("clips");
    fs::create_dir_all(&clips).unwrap();
    let mode = |m: u32| fs::set_permissions(&clips, fs::Permissions::from_mode(m)).unwrap();
    let mut rec = Recorder::new(Settings { clips_dir: clips.to_string_lossy().into(), game_folders: false, ..Default::default() });
    let buf = root.join("buf");
    fs::create_dir_all(&buf).unwrap();
    if free_space(&root).is_none_or(|f| f < LEFT_FREE + 100_000_000) {
        eprintln!("too little room here - skipped");
        return;
    }
    let mut c = Command::new("ffmpeg");
    c.args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=160x90:r=30:d=6", "-f", "lavfi", "-i", "sine=f=440:r=48000:d=6", "-map", "0:v"]);
    for _ in 0..7 {
        c.args(["-map", "1:a"]);
    }
    c.args(["-c:v", "libx264", "-preset", "ultrafast", "-bf", "0", "-g", "60", "-keyint_min", "60", "-c:a", "s302m", "-strict", "-2", "-ac", "2"]);
    c.args(["-f", "segment", "-segment_time", "2", "-reset_timestamps", "1", "-segment_format", "mpegts"]);
    if !c.arg(buf.join("seg_%04d.ts")).output().is_ok_and(|o| o.status.success()) {
        eprintln!("no ffmpeg here that can make the pieces - skipped");
        return;
    }
    let start = SystemTime::now() - Duration::from_secs(60);
    for i in 0..3u64 {
        fs::File::options().write(true).open(buf.join(format!("seg_{i:04}.ts"))).unwrap().set_modified(start + Duration::from_secs(2 * i)).unwrap();
    }
    rec.buf = crate::bufplace::Place::new(buf);
    let log = || fs::read_to_string(log_path()).unwrap_or_default();

    mode(0o555);
    // switched off on the server: lost as before, with the new words
    OFF.store(true, Ordering::Relaxed);
    let r = rec.save(Some(4));
    assert!(r.as_ref().is_err_and(|e| e.starts_with("Echo can't write into your clips folder") && kept_at(e).is_none()), "{r:?}\n{}", log());
    OFF.store(false, Ordering::Relaxed);

    let refused = || log().lines().filter(|l| l.starts_with("save: ffmpeg: ") && l.contains("Permission denied")).count();
    let before = refused();
    let said = rec.save(Some(4)).unwrap_err();
    let at = kept_at(&said).unwrap_or_else(|| panic!("{said}\n{}", log()));
    assert!(at.starts_with(&root) && at.extension().is_some_and(|x| x == "mp4"), "{}", at.display());
    assert!(!blocked().is_empty() && fs::read_dir(&clips).unwrap().count() == 0);
    assert_eq!(refused() - before, 1, "one try at a closed folder, not eight\n{}", log());
    let o = Command::new("ffprobe").args(["-v", "error", "-show_entries", "stream=codec_type", "-of", "csv=p=0"]).arg(&at).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&o.stdout).lines().filter(|l| l.contains("audio")).count(), 7);
    assert_eq!(rec.bring_kept(), 0, "still closed");
    assert!(at.exists());

    // a finished clip without a name: older than an hour, and next to a real leftover
    mode(0o755);
    let old = SystemTime::now() - Duration::from_secs(7200);
    for n in ["whole.saving.tmp", "half.saving.tmp"] {
        fs::write(clips.join(n), b"x").unwrap();
        fs::File::options().write(true).open(clips.join(n)).unwrap().set_modified(old).unwrap();
    }
    assert!(name_later(&clips.join("whole.saving.tmp"), &clips.join("whole.mp4"), &clips.to_string_lossy()));
    rec.remove_stale_tmp();
    assert!(clips.join("whole.saving.tmp").exists() && !clips.join("half.saving.tmp").exists());

    // the folder is open again: the next save brings everything along
    let next = rec.save(Some(4)).unwrap_or_else(|e| panic!("{e}\n{}", log()));
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(10) && (at.exists() || !clips.join("whole.mp4").exists()) {
        std::thread::sleep(Duration::from_millis(50));
    }
    let there = fs::read_dir(&clips).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "mp4")).count();
    assert!(Path::new(&next).exists() && !at.exists() && there == 3 && blocked().is_empty(), "{there}\n{}", log());
}
