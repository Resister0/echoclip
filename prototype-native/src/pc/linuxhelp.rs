//! Linux: what a new player is told once, after the setup, when a part of the desktop is missing: the program that records
//! (gpu-screen-recorder, Echo outside the Flatpak) or shortcuts for apps (GNOME before 48, sway and other small desktops). Both stood
//! in a hover box or only in the log. Also `echo-clips --save`, which any desktop can put on a key of its own.

use echo_core::{hotkey, linuxutil, recorder};
use std::time::Duration;

/// `--save`: the running Echo saves a clip. Never opens a window and never starts an Echo
pub fn save_and_quit() {
    if std::env::args().nth(1).as_deref() == Some("--save") {
        let there = linuxutil::ask_to_save();
        if !there {
            eprintln!("Echo isn't running");
        }
        std::process::exit(if there { 0 } else { 1 });
    }
}

/// what goes on a key in the desktop's own settings
fn save_cmd(flatpak: bool, own: &str) -> String {
    if flatpak {
        "flatpak run link.echoclip.Echo --save".into() // English for everybody
    } else if own.contains(' ') {
        format!("\"{own}\" --save") // English for everybody
    } else {
        format!("{own} --save") // English for everybody
    }
}

/// The command that gets the recording program onto this PC. Not every system has it: there it's Echo's own Flatpak, with it inside
fn gsr_cmd(os_release: &str, immutable: bool) -> String {
    let id = os_release.lines().find_map(|l| l.strip_prefix("ID=")).unwrap_or("").trim_matches('"').to_lowercase();
    match id.as_str() {
        "nobara" if !immutable => "sudo dnf install gpu-screen-recorder".into(), // English for everybody
        "arch" | "cachyos" | "endeavouros" | "manjaro" if !immutable => "sudo pacman -S gpu-screen-recorder".into(), // English for everybody
        _ => "flatpak install https://flatpak.echoclip.link/echo.flatpakref".into(), // English for everybody
    }
}

/// `say(title, text, command)` shows a box with a button that copies the command. Runs on a thread of its own, once the setup is done and ffmpeg is there (linux.rs `wire`)
pub fn after_setup(say: &dyn Fn(&'static str, &'static str, String)) {
    if linuxutil::gsr_missing() && !linuxutil::in_flatpak() && !linuxutil::x11_grab() {
        let cmd = gsr_cmd(&std::fs::read_to_string("/etc/os-release").unwrap_or_default(), linuxutil::immutable_os());
        let own = !cmd.starts_with("flatpak");
        let msg = if own {
            "Echo records with a program called gpu-screen-recorder, and it isn't on this PC. Once it's installed, Echo starts recording by itself."
        } else {
            "Echo records with a program called gpu-screen-recorder, and it isn't on this PC. Echo's Flatpak has it built in."
        };
        say("Echo can't record yet", msg, cmd);
        // installed meanwhile: no restart of Echo needed
        while linuxutil::gsr_missing() {
            std::thread::sleep(Duration::from_secs(15));
        }
        recorder::log_line("gsr: gpu-screen-recorder is there now - starting the recorder");
        recorder::RESTART_REC.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    // the shortcuts service answers within seconds of the start
    std::thread::sleep(Duration::from_secs(5));
    if !hotkey::no_shortcuts() || !crate::lib_fx::ui_get("echo_nokeys").is_null() {
        return;
    }
    crate::lib_fx::ui_set("echo_nokeys", serde_json::json!("1"));
    let own = crate::linux::own_appimage().or_else(|| std::env::current_exe().ok()).map_or("echo-clips".into(), |p| p.to_string_lossy().into_owned());
    say("Echo's keys don't work on this desktop",
        "This desktop has no shortcuts for apps. In its own keyboard settings, put the command below on a key. It saves a clip while Echo is running.",
        save_cmd(linuxutil::in_flatpak(), &own));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_fits_the_system() {
        assert_eq!(gsr_cmd("NAME=x\nID=cachyos\nID_LIKE=arch\n", false), "sudo pacman -S gpu-screen-recorder");
        assert_eq!(gsr_cmd("ID=nobara\n", false), "sudo dnf install gpu-screen-recorder");
        // not in Fedora's own packages, nor in Ubuntu 24.04's; a system that can't install programs
        for (os, fixed) in [("ID=fedora\n", false), ("ID=ubuntu\n", false), ("ID=\"arch\"\n", true), ("", false)] {
            assert!(gsr_cmd(os, fixed).starts_with("flatpak install https://flatpak.echoclip.link/"), "{os}");
        }
    }

    #[test]
    fn the_save_command_works_with_a_space_in_the_path() {
        assert_eq!(save_cmd(true, "/app/bin/echo"), "flatpak run link.echoclip.Echo --save");
        assert_eq!(save_cmd(false, "/opt/Echo.AppImage"), "/opt/Echo.AppImage --save");
        assert_eq!(save_cmd(false, "/opt/my apps/Echo.AppImage"), "\"/opt/my apps/Echo.AppImage\" --save");
    }
}
