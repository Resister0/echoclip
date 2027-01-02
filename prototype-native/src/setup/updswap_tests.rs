//! The files of an update that looks like a restart (updswap.rs), on real folders: exchanged, put back, and mended after a cut
//! at every single step.
use super::*;

const NAMES: [&str; 8] = ["EchoClip.exe", "libmpv-2.dll", "tools/ffmpeg.exe", "tools/ffprobe.exe", "tools/rclone.exe", "uninstall.exe", "vulkan/VulkanRT-License.txt", "vulkan/vulkan-1.dll"];

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn put(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// an installed Echo without `fresh`, and a new version with everything in update-77
fn installed(name: &str, fresh: &str) -> (Dir, PathBuf) {
    let d = std::env::temp_dir().join(format!("echo-updswap-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let stage = d.join("update-77");
    for n in NAMES {
        if n != fresh {
            put(&d.join(n), &format!("old {n}"));
        }
        put(&stage.join(n), &format!("the new {n}"));
    }
    put(&d.join("proto.log"), "log");
    put(&stage.join(READY), &format!("2.0.65\r\n{}", NAMES.len()));
    (Dir(d), stage)
}

/// "old", "new" or what else the files in place are together; a file only one version has doesn't count
fn is(d: &Path, fresh: &str) -> String {
    let kind = |n: &str| match std::fs::read_to_string(d.join(n)) {
        Ok(t) if t == format!("old {n}") => "old",
        Ok(t) if t == format!("the new {n}") => "new",
        Ok(_) => "strange",
        Err(_) => "gone",
    };
    let first = kind(NAMES[0]);
    for n in NAMES {
        let want = if n == fresh && first == "old" { "gone" } else { first };
        if kind(n) != want {
            return format!("a mix: {n} is {}, {} is {first}", kind(n), NAMES[0]);
        }
    }
    first.into()
}

#[test]
fn the_new_version_takes_the_old_ones_place() {
    let (d, stage) = installed("good", "vulkan/vulkan-1.dll");
    let s = swap(&d.0, &stage, 77).unwrap();
    assert_eq!(is(&d.0, "vulkan/vulkan-1.dll"), "new");
    assert_eq!(std::fs::read_to_string(d.0.join("EchoClip.exe.77.old")).unwrap(), "old EchoClip.exe", "the running one only has another name");
    assert_eq!(clean(&d.0, |_| false), 0, "nothing goes while the exchange isn't over");
    s.keep();
    assert!(!d.0.join(NOTE).exists() && d.0.join("proto.log").exists());
    // the next start: the old files and the empty folder go, once that Echo is gone
    assert_eq!(clean(&d.0, |p| p == 77), 7, "its folder stays while it runs");
    assert_eq!(clean(&d.0, |_| false), 1);
    assert!(!stage.exists());
    assert_eq!(is(&d.0, ""), "new");
}

#[test]
fn undone_when_the_new_echo_does_not_start() {
    let (d, stage) = installed("undo", "vulkan/vulkan-1.dll");
    swap(&d.0, &stage, 77).unwrap().undo().unwrap();
    assert_eq!(is(&d.0, "vulkan/vulkan-1.dll"), "old");
    assert!(!d.0.join(NOTE).exists());
    assert!(whole(&stage).is_ok(), "the new files are in their folder again");
}

/// a Record began while the new Echo started: that one goes again, and the new files lie ready for the next quiet moment
#[test]
#[cfg(target_os = "linux")]
fn a_recording_that_starts_meanwhile_keeps_this_echo() {
    use crate::updrun::{start_new, No};
    use std::os::unix::fs::PermissionsExt;
    let (d, stage) = installed("record", "");
    let exe = stage.join(EXE);
    put(&exe, &format!("#!/bin/sh\necho $$ > ../pid\ncp ../pid '{}'\nexec sleep 30\n", stage.join(HERE).display()).replace("../", &format!("{}/", d.0.display())));
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    let r = start_new(swap(&d.0, &stage, 77).unwrap(), &stage, || Some("a recording started"));
    assert!(matches!(r, Err(No::NotNow("a recording started"))));
    let pid = std::fs::read_to_string(d.0.join("pid")).unwrap();
    assert!(!Path::new("/proc").join(pid.trim()).exists(), "only one Echo is left");
    assert_eq!(std::fs::read_to_string(d.0.join(EXE)).unwrap(), "old EchoClip.exe");
    assert_eq!(is(&d.0, ""), "old");
    assert!(whole(&stage).is_ok() && !open(&d.0), "no second download");
    // the next time nothing is in the way
    let mut new = start_new(swap(&d.0, &stage, 77).unwrap(), &stage, || None).ok().unwrap();
    assert_eq!(std::fs::read_to_string(d.0.join("libmpv-2.dll")).unwrap(), "the new libmpv-2.dll");
    let _ = new.kill();
    let _ = new.wait();
}

#[test]
fn one_file_that_cannot_be_exchanged_puts_all_back() {
    let (d, stage) = installed("stuck", "vulkan/vulkan-1.dll");
    // a folder in its place: no rename gets over it (a file that is held fast on Windows)
    put(&d.0.join("vulkan/vulkan-1.dll/x"), "x");
    let e = swap(&d.0, &stage, 77).err().unwrap();
    assert!(e.starts_with("vulkan/vulkan-1.dll:"), "{e}");
    std::fs::remove_dir_all(d.0.join("vulkan/vulkan-1.dll")).unwrap();
    assert_eq!(is(&d.0, "vulkan/vulkan-1.dll"), "old");
    assert!(!d.0.join(NOTE).exists() && !d.0.join("libmpv-2.dll.77.old").exists());
    assert!(swap(&d.0, &stage, 77).is_ok(), "and it works as soon as nothing is in the way");
}

/// every rename there is, cut off after each one: the next start always finds one whole version
#[test]
fn a_cut_at_any_step_is_mended() {
    for fresh in ["", "vulkan/vulkan-1.dll"] {
        let (d, stage) = installed("steps", fresh);
        let s = swap(&d.0, &stage, 77).unwrap();
        let (text, files) = (s.note.text(), s.note.files.clone());
        assert_eq!(files.last().unwrap().name, EXE, "Echo itself comes last");
        s.undo().unwrap();
        // the renames in their order: (from, to)
        let mut moves = Vec::new();
        for f in &files {
            if f.old.is_some() {
                moves.push((f.name.clone(), format!("{}.77.old", f.name)));
            }
            moves.push((format!("update-77/{}", f.name), f.name.clone()));
        }
        for cut in 0..=moves.len() {
            std::fs::write(d.0.join(NOTE), &text).unwrap();
            for (from, to) in &moves[..cut] {
                std::fs::rename(d.0.join(from), d.0.join(to)).unwrap();
            }
            let want = if cut == moves.len() { (Fixed::New, "new") } else { (Fixed::Old, "old") };
            assert_eq!(repair(&d.0, false), Ok(want.0), "cut after {cut} of {}", moves.len());
            assert_eq!(is(&d.0, fresh), want.1, "cut after {cut} of {}", moves.len());
            assert!(!d.0.join(NOTE).exists());
        }
        assert_eq!(repair(&d.0, false), Ok(Fixed::Nothing), "nothing to do at a normal start");
    }
}

/// a drive that kept a later rename but lost an earlier one: Echo itself is new, so the rest follows
#[test]
fn a_new_echo_gets_the_rest_of_its_files() {
    let (d, stage) = installed("late", "");
    let s = swap(&d.0, &stage, 77).unwrap();
    let (text, dir) = (s.note.text(), &d.0);
    s.keep();
    std::fs::rename(dir.join("libmpv-2.dll"), stage.join("libmpv-2.dll")).unwrap();
    std::fs::rename(dir.join("libmpv-2.dll.77.old"), dir.join("libmpv-2.dll")).unwrap();
    std::fs::write(dir.join(NOTE), text).unwrap();
    assert_eq!(repair(dir, false), Ok(Fixed::New));
    assert_eq!(is(dir, ""), "new");
}

#[test]
fn a_setup_that_ran_since_is_left_alone() {
    let (d, stage) = installed("since", "");
    let s = swap(&d.0, &stage, 77).unwrap();
    let text = s.note.text();
    s.keep();
    for n in NAMES {
        put(&d.0.join(n), &format!("a third version of {n}"));
    }
    std::fs::write(d.0.join(NOTE), text).unwrap();
    assert_eq!(repair(&d.0, false), Ok(Fixed::Strange));
    assert!(NAMES.iter().all(|n| std::fs::read_to_string(d.0.join(n)).unwrap().starts_with("a third")));
    // a list that was cut off while it was written: nothing was renamed yet
    std::fs::write(d.0.join(NOTE), "{\"stage\": \"upd").unwrap();
    assert_eq!(repair(&d.0, false), Ok(Fixed::Strange));
    assert!(!d.0.join(NOTE).exists());
}

#[test]
fn a_new_version_with_a_hole_is_never_used() {
    let (d, stage) = installed("hole", "");
    assert_eq!(whole(&stage).as_deref(), Ok("2.0.65"));
    settle(&stage, Duration::from_millis(10)).unwrap();
    // a file Echo has no name for here: the setup said how many it wrote
    std::fs::remove_file(stage.join("vulkan/vulkan-1.dll")).unwrap();
    assert_eq!(whole(&stage), Err("1 of 8 files are missing".into()));
    put(&stage.join("vulkan/vulkan-1.dll"), "the new vulkan/vulkan-1.dll");
    put(&stage.join(HERE), "");
    assert_eq!(whole(&stage).as_deref(), Ok("2.0.65"), "the new Echo's sign isn't one of its files");
    std::fs::write(stage.join("tools/rclone.exe"), "").unwrap();
    assert!(swap(&d.0, &stage, 77).is_err(), "an empty file");
    std::fs::remove_file(stage.join("tools/rclone.exe")).unwrap();
    assert!(swap(&d.0, &stage, 77).err().unwrap().contains("rclone.exe"), "a virus scanner took it");
    put(&stage.join("tools/rclone.exe"), "x");
    std::fs::remove_file(stage.join(READY)).unwrap();
    assert!(swap(&d.0, &stage, 77).is_err(), "the setup stopped before its end");
    assert_eq!(is(&d.0, ""), "old");
}

#[test]
fn a_list_from_elsewhere_reaches_no_other_folder() {
    let one = |name: &str| json!({"stage": "update-7", "tag": ".7.old", "files": [[name, [1, 2], null]]}).to_string();
    assert!(Note::read(&one("tools/ffmpeg.exe")).is_some());
    assert!(Note::read(&one("../ffmpeg.exe")).is_none() && Note::read(&one("/etc/x")).is_none() && Note::read(&one("")).is_none());
    assert!(Note::read("{}").is_none() && Note::read("").is_none());
}

#[test]
fn a_setup_says_what_it_can() {
    let d = Dir(std::env::temp_dir().join(format!("echo-updswap-{}-knows", std::process::id())));
    let with = |mark: &str| {
        let mut b = vec![7u8; 300_001];
        b.extend(mark.encode_utf16().flat_map(u16::to_le_bytes));
        b.extend([7u8; 5000]);
        put(&d.0.join("setup.exe"), "");
        std::fs::write(d.0.join("setup.exe"), b).unwrap();
        knows(&d.0.join("setup.exe"))
    };
    assert!(with("EchoSwap1") && !with("EchoSwap") && !with(""));
    assert!(!knows(&d.0.join("none.exe")));
    // the installer's side has the same words
    let hooks = include_str!("../../../src-tauri/windows/hooks.nsh");
    assert!(hooks.contains(&format!("\"Comments\" \"{MARK}\"")) && hooks.contains(READY) && hooks.contains(NOTE));
}

#[test]
fn only_our_own_leftovers_go() {
    assert_eq!((old_name("EchoClip.exe.77.old"), old_name("libmpv-2.dll.4242.old")), (Some("EchoClip.exe"), Some("libmpv-2.dll")));
    assert!(["ffmpeg.exe.old", "notes.old", ".77.old", "EchoClip.exe", "a..old"].iter().all(|n| old_name(n).is_none()));
    assert_eq!((stage_pid("update-77"), stage_pid("update-"), stage_pid("update-x"), stage_pid("updates-7")), (Some(77), None, None, None));
}

#[test]
fn an_old_file_whose_place_is_empty_comes_back() {
    let (d, stage) = installed("empty", "");
    std::fs::remove_dir_all(&stage).unwrap();
    std::fs::rename(d.0.join("tools/ffmpeg.exe"), d.0.join("tools/ffmpeg.exe.77.old")).unwrap();
    put(&d.0.join("libmpv-2.dll.77.old"), "older");
    assert_eq!(clean(&d.0, |_| false), 1, "only the one that has a newer file in its place goes");
    assert_eq!(is(&d.0, ""), "old");
}

#[test]
fn the_list_of_programs_is_put_right() {
    let echo = r"C:\Users\Ann\AppData\Local\Echo";
    let wrong = |uninstaller: &str, shown: &str| listed_wrong(uninstaller, shown, echo, "2.0.65");
    let own = r#""C:\Users\Ann\AppData\Local\Echo\uninstall.exe""#;
    assert_eq!(wrong(own, "2.0.65"), (false, false));
    assert_eq!(wrong(own, "2.0.64"), (false, true), "a setup that ended late, or a cut before the version was written");
    assert_eq!(wrong(r#""c:\users\ann\appdata\local\echo\update-77\uninstall.exe""#, "2.0.66"), (true, true), "a cut in the setup's last moment");
    assert_eq!(wrong(r#""D:\Echo\uninstall.exe""#, "2.0.1"), (false, false), "another copy of Echo");
    assert_eq!(wrong(r#""D:\Echo\update-77\uninstall.exe""#, "2.0.1"), (false, false));
    assert_eq!(wrong("", ""), (false, false), "no entry");
}

/// what holds a file on Windows: here a folder with something in it, no rename gets over that
fn hold(p: &Path) {
    let _ = std::fs::remove_file(p);
    put(&p.join("x"), "x");
}

#[test]
fn an_undo_that_fails_is_mended_at_the_next_start() {
    let (d, stage) = installed("undo2", "vulkan/vulkan-1.dll");
    let s = swap(&d.0, &stage, 77).unwrap();
    hold(&stage.join("tools/ffmpeg.exe"));
    assert!(s.undo().unwrap_err().starts_with("tools/ffmpeg.exe:"));
    assert!(is(&d.0, "vulkan/vulkan-1.dll").starts_with("a mix"), "all others went back");
    // what the caller does after a failure: the list needs that folder, so it stays, and no second exchange starts
    assert!(!drop_stage(&d.0, &stage) && stage.exists());
    assert_eq!(clean(&d.0, |_| false), 0);
    assert!(swap(&d.0, &stage, 78).is_err() && open(&d.0));
    // still held: it says so and keeps everything for the time after
    assert!(repair(&d.0, false).is_err() && open(&d.0));
    std::fs::remove_dir_all(stage.join("tools/ffmpeg.exe")).unwrap();
    assert_eq!(repair(&d.0, false), Ok(Fixed::Old));
    assert_eq!(is(&d.0, "vulkan/vulkan-1.dll"), "old");
    assert!(drop_stage(&d.0, &stage) && !stage.exists());
    assert_eq!(clean(&d.0, |_| false), 0, "nothing is left over");
}

#[test]
fn an_echo_that_cannot_go_back_keeps_its_other_files() {
    for back in [false, true] {
        let (d, stage) = installed(&format!("exe-{back}"), "");
        let s = swap(&d.0, &stage, 77).unwrap();
        hold(&stage.join(EXE));
        assert!(s.undo().is_err());
        assert_eq!(is(&d.0, ""), "new", "one whole version, not the new Echo with old files");
        std::fs::remove_dir_all(stage.join(EXE)).unwrap();
        // the next start goes on with the new one; the old Echo that still runs tries to go back
        let want = if back { (Fixed::Old, "old") } else { (Fixed::New, "new") };
        assert_eq!(repair(&d.0, back), Ok(want.0));
        assert_eq!(is(&d.0, ""), want.1);
    }
}

/// rclone is a tool some virus scanners and companies don't allow: Echo runs there without it, and gets its updates
#[test]
fn a_tool_this_pc_never_keeps_is_no_reason() {
    let (d, stage) = installed("never", "");
    std::fs::remove_file(stage.join("tools/rclone.exe")).unwrap();
    assert_eq!(whole(&stage), Err("tools/rclone.exe is missing".into()), "the installed Echo has it");
    std::fs::remove_file(d.0.join("tools/rclone.exe")).unwrap();
    assert_eq!(whole(&stage).as_deref(), Ok("2.0.65"));
    swap(&d.0, &stage, 77).unwrap().keep();
    assert_eq!(std::fs::read_to_string(d.0.join(EXE)).unwrap(), "the new EchoClip.exe");
    // not so ffmpeg: no clip without it
    let (d, stage) = installed("never-2", "");
    for at in [&d.0, &stage] {
        std::fs::remove_file(at.join("tools/ffmpeg.exe")).unwrap();
    }
    assert!(whole(&stage).is_err());
}

/// the setup finished and the new EchoClip.exe is gone: no way may write that file over the installed one
#[test]
fn a_new_echo_the_scanner_took_is_told_apart() {
    let (_d, stage) = installed("took", "");
    std::fs::remove_file(stage.join("tools/rclone.exe")).unwrap();
    assert!(!taken(&stage), "Echo runs without that one");
    std::fs::remove_file(stage.join("libmpv-2.dll")).unwrap();
    assert!(taken(&stage), "not without its player");
    let (_d, stage) = installed("took-2", "");
    std::fs::remove_file(stage.join(EXE)).unwrap();
    assert!(taken(&stage));
    std::fs::remove_file(stage.join(READY)).unwrap();
    assert!(!taken(&stage), "the setup stopped before its end: that says nothing about the file");
}

/// a virus scanner takes one of the new files away: in the middle of the exchange, or after a cut
#[test]
fn a_new_file_that_disappears_leaves_the_old_version() {
    for exe_was_new in [false, true] {
        let (d, stage) = installed(&format!("taken-{exe_was_new}"), "");
        let s = swap(&d.0, &stage, 77).unwrap();
        let (text, note, dir) = (s.note.text(), s.note.clone(), &d.0);
        s.undo().unwrap();
        std::fs::remove_file(stage.join("tools/rclone.exe")).unwrap();
        let gone = note.files.iter().find(|f| f.name == "tools/rclone.exe").unwrap();
        assert!(forward(dir, &note, gone).is_err(), "it isn't taken for done");
        assert_eq!(is(dir, ""), "old", "and its old file is back in its place");
        if exe_was_new {
            forward(dir, &note, note.files.last().unwrap()).unwrap();
        }
        std::fs::write(dir.join(NOTE), &text).unwrap();
        assert_eq!(repair(dir, false), Ok(Fixed::Old));
        assert_eq!(is(dir, ""), "old");
    }
}

/// the same setup by hand after a cut: it stopped after its first file, and the list is still there (hooks.nsh takes it away last)
#[test]
fn a_setup_that_stopped_leaves_the_list_of_use() {
    let (d, stage) = installed("stopped", "");
    let s = swap(&d.0, &stage, 77).unwrap();
    let (text, dir) = (s.note.text(), &d.0);
    s.undo().unwrap();
    // cut after the first two renames
    std::fs::rename(dir.join("libmpv-2.dll"), dir.join("libmpv-2.dll.77.old")).unwrap();
    std::fs::rename(stage.join("libmpv-2.dll"), dir.join("libmpv-2.dll")).unwrap();
    std::fs::write(dir.join(NOTE), &text).unwrap();
    // the setup's copy has the time of the file inside it, as the prepared one
    let time = std::fs::metadata(stage.join(EXE)).unwrap().modified().unwrap();
    std::fs::copy(stage.join(EXE), dir.join(EXE)).unwrap();
    std::fs::File::options().write(true).open(dir.join(EXE)).unwrap().set_modified(time).unwrap();
    assert_eq!(repair(dir, false), Ok(Fixed::New));
    assert_eq!(is(dir, ""), "new");
}

#[test]
fn the_c_runtime_stays_when_it_is_the_same() {
    let (d, stage) = installed("runtime", "");
    for (n, new) in [("vcruntime140.dll", "same"), ("msvcp140.dll", "newer")] {
        put(&d.0.join(n), "same");
        put(&stage.join(n), new);
    }
    let s = swap(&d.0, &stage, 77).unwrap();
    assert!(s.note.files.iter().all(|f| f.name != "vcruntime140.dll") && s.note.files.iter().any(|f| f.name == "msvcp140.dll"));
    s.undo().unwrap();
    assert_eq!(std::fs::read_to_string(d.0.join("msvcp140.dll")).unwrap(), "same");
}

/// the ordinary setup asks for every file before it writes the first one: none may be missing in its list
#[test]
fn the_setup_checks_every_file_it_writes() {
    let hooks = include_str!("../../../src-tauri/windows/hooks.nsh");
    let names = NAMES.iter().chain(&RUNTIME).filter(|n| **n != EXE);
    for n in names {
        assert!(hooks.contains(&format!("!insertmacro EchoFile ${{STEP}} \"{}\"", n.replace('/', "\\"))), "{n}");
    }
}
