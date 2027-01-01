//! Linux-only pieces (10 Nov 2026): the AppImage menu entry, Flatpak-safe file pickers and the other things only
//! Linux needs. Windows never compiles this file.
use crate::AppWindow;
use echo_core::linuxutil;
use echo_core::recorder::{log_line, sys_cmd};
use slint::ComponentHandle;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

// ---------------------------------------------------------------- start

/// First thing in main() (rec_core::early_env), before any thread exists.
pub fn early() {
    // AppImage: programs we start (ffmpeg, kdialog, xdg-open, wl-copy, gio…) must not load the AppImage's own
    // libraries. Echo's recorder does this per command (sys_cmd); the native app's many Command::new calls didn't -
    // so clean this process' environment once. ld.so read LD_LIBRARY_PATH at start already, so our own libmpv
    // loading is unchanged.
    for (k, v) in echo_core::recorder::appimage_env_fixes() {
        match v {
            Some(v) => std::env::set_var(k, v),
            None => std::env::remove_var(k),
        }
    }
    desktop_entry();
}

/// 16 Dec 2026: $APPIMAGE only when this process really runs from it. A program started from inside another AppImage
/// (a terminal or an editor that is one) inherits that app's APPIMAGE, so a tar.gz Echo took it for itself and an update
/// replaced the OTHER app with Echo. Echo's own program file then sits inside $APPDIR (the AppImage's mount).
pub fn own_appimage() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    appimage_is_ours(std::env::var_os("APPIMAGE"), std::env::var_os("APPDIR"), &exe, linuxutil::in_flatpak())
}

fn appimage_is_ours(appimage: Option<std::ffi::OsString>, appdir: Option<std::ffi::OsString>, exe: &Path, flatpak: bool) -> Option<PathBuf> {
    let img = PathBuf::from(appimage.filter(|p| !p.is_empty())?);
    let dir = PathBuf::from(appdir.filter(|p| !p.is_empty())?);
    if flatpak || !img.is_file() {
        return None;
    }
    let canon = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
    (exe.starts_with(&dir) || exe.starts_with(&canon)).then_some(img)
}

/// 16 Dec 2026: the new Echo of an update or restart is started with `--wait-pid <this pid>`, and waits (up to 15 s)
/// for this one to be gone before it takes the recorder lock. It found the old one still closing, handed over to it
/// and quit - and then the old one was gone too: no Echo at all. (Windows does the same in adminrun.rs.)
pub fn wait_for_old() {
    let args: Vec<String> = std::env::args().collect();
    let Some(pid) = crate::adminrun::wait_pid(&args) else { return };
    let t = std::time::Instant::now();
    while Path::new(&format!("/proc/{pid}")).exists() && t.elapsed().as_secs() < 15 {
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// this process runs as its own systemd service: the LAST part of its cgroup ends in ".service" (GNOME's autostart
/// units do). The ".service" further up the path is the user's session manager, not ours (test below).
fn in_own_service(cgroup: &str) -> bool {
    cgroup.lines().filter_map(|l| l.rsplit(':').next()).any(|p| p.rsplit('/').next().is_some_and(|last| last.ends_with(".service")))
}

/// a new Echo has to be started outside of this one's systemd service, or it ends with it
pub fn needs_own_scope() -> bool {
    in_own_service(&std::fs::read_to_string("/proc/self/cgroup").unwrap_or_default()) && Path::new("/usr/bin/systemd-run").exists()
}

/// 16 Dec 2026: starts the new Echo of an update or restart so it outlives this one. Started from the autostart entry
/// Echo runs as a systemd service on many desktops; on systemd 249 (Ubuntu 22.04) that service ends when its main
/// process quits and takes everything in it along, the new Echo too. Then the new Echo gets its own scope; if
/// systemd-run fails at once (no user bus), a plain start. True = the new Echo runs.
pub fn spawn_new_echo(exe: &Path, args: &[String]) -> bool {
    no_inherit_fds(); // 12 Nov 2026: the new Echo doesn't keep this run's AppImage runtime alive
    if needs_own_scope() {
        if let Ok(mut c) = std::process::Command::new("/usr/bin/systemd-run")
            .args(["--user", "--scope", "--collect", "--quiet", "--"])
            .arg(exe)
            .args(args)
            .stdin(Stdio::null())
            .spawn()
        {
            // systemd-run execs Echo inside the new scope: still running after a moment = it works. Gone with an
            // error = it couldn't (Echo itself waits for this process, so it doesn't quit that fast)
            let t = std::time::Instant::now();
            loop {
                match c.try_wait() {
                    Ok(Some(st)) if !st.success() => {
                        log_line(&format!("restart: systemd-run failed ({st}) - starting Echo directly"));
                        break;
                    }
                    Ok(Some(_)) => return true,
                    Ok(None) if t.elapsed() >= Duration::from_millis(1500) => return true,
                    Ok(None) => std::thread::sleep(Duration::from_millis(100)),
                    Err(_) => break,
                }
            }
        }
    }
    std::process::Command::new(exe).args(args).spawn().is_ok()
}

/// 16 Dec 2026: a new AppImage is started once with --selftest before it replaces the working one (main.rs answers
/// and quits before anything else): one that can't start on this PC (a library it needs is missing) is not swapped in.
pub fn selftest(f: &Path) -> bool {
    let mut c = match std::process::Command::new(f).arg("--selftest").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() {
        Ok(c) => c,
        Err(e) => {
            log_line(&format!("update: the new version doesn't start: {e}"));
            return false;
        }
    };
    let t = std::time::Instant::now();
    loop {
        match c.try_wait() {
            Ok(Some(st)) => {
                let mut out = String::new();
                if let Some(mut o) = c.stdout.take() {
                    use std::io::Read;
                    let _ = o.read_to_string(&mut out);
                }
                let ok = st.success() && out.contains(SELFTEST_OK);
                if !ok {
                    log_line(&format!("update: the new version didn't start here ({st}, {:?})", out.trim()));
                }
                return ok;
            }
            Ok(None) if t.elapsed() >= Duration::from_secs(30) => {
                let _ = c.kill();
                let _ = c.wait();
                log_line("update: the new version didn't answer its start test within 30 s");
                return false;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => {
                log_line(&format!("update: the start test failed: {e}"));
                return false;
            }
        }
    }
}
pub const SELFTEST_OK: &str = "echo-selftest-ok";

/// main(), first thing: started with --selftest (above), getting here means this build starts on this PC - answer and
/// quit, touching nothing. Before early_env, which writes the menu entry (it would point at the update's temporary file).
pub fn answer_selftest() {
    if std::env::args().nth(1).as_deref() == Some("--selftest") {
        println!("{} {}", SELFTEST_OK, env!("CARGO_PKG_VERSION"));
        std::process::exit(0);
    }
    crate::linuxhelp::save_and_quit();
}

/// 12 Nov 2026: call right before Echo starts a new Echo (Restart now, after an update) and quits.
/// The AppImage runtime that mounted this run (an "Echo.AppImage" process, ~17 MB) only ends when no process holds
/// its keep-alive pipe any more - and every program Echo starts inherits that pipe (and the mount folder handle,
/// fd 1023): a plain pipe, not close-on-exec. So the new Echo kept the old runtime alive for as long as it ran: one
/// more "Echo.AppImage" process per update / restart (the replaced file shows as "(deleted)").
/// Fix: every inherited descriptor from 3 up closes when the new program starts. Safe: this Echo quits right after.
pub fn no_inherit_fds() {
    extern "C" {
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    }
    const F_GETFD: i32 = 1;
    const F_SETFD: i32 = 2;
    const FD_CLOEXEC: i32 = 1;
    let fds: Vec<i32> = std::fs::read_dir("/proc/self/fd")
        .map(|rd| rd.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).filter(|&fd| fd > 2).collect())
        .unwrap_or_default();
    for fd in fds {
        // SAFETY: fcntl only reads / sets this descriptor's flags; one that is gone by now just returns -1
        unsafe {
            let f = fcntl(fd, F_GETFD);
            if f >= 0 && f & FD_CLOEXEC == 0 {
                fcntl(fd, F_SETFD, f | FD_CLOEXEC);
            }
        }
    }
}

/// The icon's name in the menu entry. KDE's running panel keeps the picture it has for a name until the next login, a changed
/// file doesn't matter to it (27 Dec 2026, tried with KIconLoader 6.32): a new picture needs a new name here.
const ICON: &str = "link.echoclip.Echo-fox";

/// the icon under its own name, and under the plain one for the entries that ask for that (autostart, the Flatpak's, older copies)
fn put_icons(data: &std::path::Path) {
    let dir = data.join("icons/hicolor/256x256/apps");
    let png: &[u8] = include_bytes!("../../../src-tauri/icons/icon.png");
    for name in [ICON, "link.echoclip.Echo"] {
        let f = dir.join(format!("{name}.png"));
        if std::fs::read(&f).map_or(true, |b| b != png) {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(&f, png);
        }
    }
}

/// Port of src-tauri main.rs linux_desktop_entry(): the app menu entry + icon in your own folders,
/// rewritten only when they change. The old Tauri app wrote StartupWMClass=link.echoclip.Echo; the native window's
/// id is "echo" (popup.rs), so after the auto-update from Tauri KDE showed a generic taskbar icon. Same file name
/// as before = no second menu entry. Visible for every copy (a hidden entry gives no Alt+Tab icon on KDE); a copy
/// never takes over an entry that starts another existing Echo. The Flatpak brings its own.
fn desktop_entry() {
    if linuxutil::in_flatpak() {
        return;
    }
    let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from) else { return };
    let data = std::env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()).map(PathBuf::from).unwrap_or_else(|| home.join(".local/share"));
    put_icons(&data);
    let appimage = own_appimage().map(|p| p.to_string_lossy().to_string());
    let exe = appimage.clone().unwrap_or_else(|| std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default());
    if exe.is_empty() {
        return;
    }
    // 10 Nov 2026: never hidden (NoDisplay) - KDE's Alt+Tab / task switcher only takes the window's icon from a
    // visible entry, so the tar.gz and hand builds showed no icon there
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=Echo\nComment=Game clips and instant replays\nExec=\"{exe}\"\nIcon={ICON}\nStartupWMClass=link.echoclip.Echo\nCategories=AudioVideo;Video;Game;\nTerminal=false\n"
    );
    // 17 Nov 2026: with the Flatpak Echo also installed, our file of the same name hid the Flatpak's own entry
    // (the menu started the AppImage). Then this copy gets its own file + name; KWin still finds the icon
    // through the Flatpak's exported link.echoclip.Echo.desktop (same app_id/WM class)
    let flatpak = [home.join(".local/share/flatpak/app/link.echoclip.Echo"), PathBuf::from("/var/lib/flatpak/app/link.echoclip.Echo")]
        .iter()
        .any(|p| p.exists());
    // a build by hand has its own entry from build.sh ("Echo (Dev)") and needs no second one
    let starts_this = |f: &std::path::Path| std::fs::read_to_string(f).is_ok_and(|s| s.lines().any(|l| l.strip_prefix("Exec=").is_some_and(|e| e.trim().trim_matches('"') == exe)));
    if starts_this(&data.join("applications/echo-dev.desktop")) {
        return;
    }
    let local = data.join("applications/echoclip-local.desktop");
    // the Flatpak is gone: this copy is "Echo" again, so its own second entry goes
    if !flatpak && starts_this(&local) {
        let _ = std::fs::remove_file(&local);
    }
    let (f, entry) = if flatpak {
        let shared = data.join("applications/link.echoclip.Echo.desktop");
        // our own old entry in front of the Flatpak's: take it away (only when it starts THIS copy)
        if starts_this(&shared) {
            match std::fs::remove_file(&shared) {
                Ok(()) => log_line("linux: Flatpak Echo installed - removed this copy's link.echoclip.Echo.desktop so the menu starts the Flatpak"),
                Err(e) => log_line(&format!("linux: couldn't remove the old menu entry: {e}")),
            }
        }
        (local, entry.replacen("Name=Echo\n", "Name=Echo (AppImage)\n", 1))
    } else {
        (data.join("applications/link.echoclip.Echo.desktop"), entry)
    };
    // 10 Nov 2026: leave an entry alone that starts ANOTHER Echo which still exists (a dev build in the repo took
    // over your own AppImage entry, like autostart in rec_core.rs) - the window still gets the icon from it
    let other = std::fs::read_to_string(&f).ok().and_then(|s| {
        let e = s.lines().find_map(|l| l.strip_prefix("Exec="))?.trim().to_string();
        let path = match e.strip_prefix('"') { Some(r) => r.split('"').next()?.to_string(), None => e.split_whitespace().next()?.to_string() };
        (path != exe && std::path::Path::new(&path).exists()).then_some(path)
    });
    if let Some(p) = other {
        log_line(&format!("linux: app menu entry left alone - it starts another Echo ({p})"));
        return;
    }
    if std::fs::read_to_string(&f).map_or(true, |s| s != entry) {
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        match std::fs::write(&f, entry) {
            Ok(()) => log_line("linux: app menu entry written (StartupWMClass=link.echoclip.Echo)"),
            Err(e) => log_line(&format!("linux: couldn't write the app menu entry: {e}")),
        }
    }
}

/// Once the window exists (rec_core::wire): the "Echo needs ffmpeg" dialog when there is none.
pub fn wire(a: &AppWindow) {
    let w = a.as_weak();
    std::thread::spawn(move || {
        // after the Welcome screen, like every other first-run question
        while !setup_done() {
            std::thread::sleep(Duration::from_secs(2));
        }
        std::thread::sleep(Duration::from_secs(3));
        if crate::sheets::ffmpeg().is_some() {
            return crate::linuxhelp::after_setup(&|title, msg, cmd| command_box(&w, title, msg, cmd));
        }
        log_line("ffmpeg: not found (ECHO_FFMPEG, next to Echo, PATH, /usr/bin, /usr/local/bin, ~/.local/bin) - telling the user");
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(a) = w.upgrade() {
                no_ffmpeg_dialog(&a);
            }
        });
    });
}

/// Echo's settings.json says the Welcome screen is done (read straight from the file: cheap, no keyring).
fn setup_done() -> bool {
    crate::library::read_text(&crate::settings::path())
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.get("setup_done").and_then(|b| b.as_bool()))
        .unwrap_or(false)
}

// ---------------------------------------------------------------- ffmpeg

/// sheets::ffmpeg() on Linux after ECHO_FFMPEG. The old Linux Echo (AppImage / tar.gz) never downloaded ffmpeg -
/// it used the system's (the Flatpak has its own in /app/bin). Same here, but also: a copy next to Echo (a future
/// bundled one), and the usual folders a desktop/menu start may leave out of PATH. Every candidate is test-run
/// once (a found-but-broken ffmpeg is logged and skipped). Returns an absolute path.
pub fn find_ffmpeg() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        dirs.push(d.join("tools"));
        dirs.push(d);
    }
    dirs.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
    for d in ["/app/bin", "/usr/bin", "/usr/local/bin", "/snap/bin", "/home/linuxbrew/.linuxbrew/bin"] {
        dirs.push(d.into());
    }
    if let Some(h) = std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from) {
        dirs.push(h.join(".local/bin"));
        dirs.push(h.join("bin"));
    }
    let mut tried: Vec<PathBuf> = Vec::new();
    for d in dirs {
        let f = d.join("ffmpeg");
        if tried.contains(&f) || !is_exec(&f) {
            continue;
        }
        tried.push(f.clone());
        let ok = sys_cmd(&f.to_string_lossy()).arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
        if ok {
            return Some(f);
        }
        log_line(&format!("ffmpeg: {} is there but doesn't run - skipped", f.display()));
    }
    None
}

fn is_exec(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// The install command for this distro (from /etc/os-release), "" = unknown distro.
fn ffmpeg_install_cmd() -> &'static str {
    let os = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let mut ids = String::new();
    for l in os.lines() {
        if let Some(v) = l.strip_prefix("ID=").or_else(|| l.strip_prefix("ID_LIKE=")) {
            ids.push(' ');
            ids.push_str(&v.trim_matches('"').to_lowercase());
        }
    }
    let has = |w: &str| ids.split_whitespace().any(|x| x == w);
    if has("fedora") || has("nobara") || has("rhel") {
        "sudo dnf install ffmpeg-free"
    } else if has("debian") || has("ubuntu") {
        "sudo apt install ffmpeg"
    } else if has("arch") {
        "sudo pacman -S ffmpeg"
    } else if has("suse") || has("opensuse") {
        "sudo zypper install ffmpeg"
    } else {
        ""
    }
}

fn no_ffmpeg_dialog(a: &AppWindow) {
    let cmd = ffmpeg_install_cmd();
    let how = if cmd.is_empty() {
        "Install the ffmpeg package from your distro (Fedora / Nobara: ffmpeg-free, Ubuntu / Debian / Arch: ffmpeg), then restart Echo.".to_string()
    } else {
        format!("Install it, then restart Echo:\n{cmd}")
    };
    let msg = format!("Saving clips, thumbnails, the seek pictures, the editor and exports all use ffmpeg, and it isn't on this PC.\n\n{how}");
    let mut choices: Vec<(&str, &str, &str)> = Vec::new();
    if !cmd.is_empty() {
        choices.push(("Copy command", "copy", ""));
    }
    choices.push(("Got it", "ok", "primary"));
    crate::ask(a, "Echo needs ffmpeg", &msg, &choices, None, "ok", move |a, v, _| {
        if v == "copy" {
            match crate::lib_net::copy_text(cmd) {
                Ok(()) => crate::toast(a, "Command copied - paste it in a terminal"),
                Err(e) => crate::toast(a, e),
            }
        }
    });
}

// ---------------------------------------------------------------- Trash without gio

/// Delete = Trash, never a permanent delete: echo-core's trash_linux (15 Dec 2026: moved there so the recorder's own
/// deletes - Storage limit, "delete after N days" - use the same chain and never delete for good)
pub use echo_core::trash_linux::trash;

// ---------------------------------------------------------------- Do Not Disturb tip

/// After a saved clip (Echo's dndTip, 1.5 s later): KDE turns Do Not Disturb on by itself while the screen is
/// shared, so "Clip saved" never pops up. Say so ONCE (native_ui.json "echo_dndtip" = Echo's localStorage key).
pub fn clip_saved(a: &AppWindow) {
    let w = a.as_weak();
    slint::Timer::single_shot(Duration::from_millis(1500), move || {
        let Some(a) = w.upgrade() else { return };
        if !crate::lib_fx::ui_get("echo_dndtip").is_null() || !linuxutil::dnd_on() {
            return;
        }
        crate::lib_fx::ui_set("echo_dndtip", serde_json::json!("1"));
        log_line("ui: Do Not Disturb tip shown");
        crate::ask(
            &a,
            "Your \"Clip saved\" popups are hidden",
            "Your desktop's Do Not Disturb is on, so Echo's popups only go to the notification history. KDE switches it on by itself while your screen is being shared (by Discord, a browser, or the Flatpak version of Echo, which records that way).\n\nTo see them: System Settings > Notifications > Do Not Disturb, and untick \"During screen sharing\".\n\nThe save sound still plays either way. This tip only shows once.",
            &[("Got it", "ok", "primary")],
            None,
            "ok",
            |_, _, _| {},
        );
    });
}

// ---------------------------------------------------------------- Flatpak first start

/// Flatpak: one desktop dialog at a time - the Welcome screen, then the shortcut dialog (hotkey_linux waits for
/// open_portals), then the screen-share dialog (= recording starts). Blocks the recorder's start thread until
/// then; returns at once outside the Flatpak. Same loop as src-tauri main.rs.
pub fn flatpak_wait() {
    if !linuxutil::in_flatpak() {
        return;
    }
    // 16 Dec 2026: a desktop without xdg-desktop-portal (Xfce on Void Linux) - said once, so a log shows why links,
    // folders and the folder picker do nothing
    if !linuxutil::portal_present() {
        log_line(&format!("flatpak: no xdg-desktop-portal on this desktop - links, folders, the folder picker and Start with your PC can't work in the Flatpak (fix: {})",
            linuxutil::install_cmd("xdg-desktop-portal-gtk")));
    }
    let mut said = false;
    loop {
        if !linuxutil::portals_open() && setup_done() {
            std::thread::sleep(Duration::from_millis(1500));
            linuxutil::open_portals();
        }
        if linuxutil::flatpak_may_record() {
            break;
        }
        if !said {
            said = true;
            log_line("flatpak: recording starts after the Welcome screen and the shortcut dialog");
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Flatpak "Start with the computer": the Background portal writes the autostart entry (~/.config/autostart is
/// outside the sandbox). Like src-tauri: only when it changes, never a "no" on the first call; and not before the
/// Welcome screen is done (it can be a desktop dialog too).
pub fn flatpak_autostart(on: bool) {
    static LAST: std::sync::Mutex<Option<bool>> = std::sync::Mutex::new(None);
    {
        let mut l = LAST.lock().unwrap_or_else(|e| e.into_inner());
        let prev = l.replace(on);
        if prev == Some(on) || (prev.is_none() && !on) {
            return;
        }
    }
    std::thread::spawn(move || {
        while !linuxutil::portals_open() {
            std::thread::sleep(Duration::from_millis(500));
        }
        // no portal on this desktop: say so instead of a switch that shows on and does nothing
        if linuxutil::portal_autostart_wait(on).is_err() && on && !linuxutil::portal_present() {
            crate::rec_core::push(crate::rec_core::Ev::Toast(format!(
                "Start with your PC needs xdg-desktop-portal on this desktop - {}", linuxutil::install_cmd("xdg-desktop-portal-gtk"))));
        }
    });
}

// ---------------------------------------------------------------- file pickers

/// File / folder picker (Echo's picker::pick_path): the desktop's portal in the Flatpak (no kdialog / zenity
/// there); otherwise KDE's kdialog, zenity, and the FileChooser portal when neither is installed.
/// `filter` = ("Videos", "*.mp4;*.mkv"). Blocking: call it on a worker thread.
pub fn pick(title: &str, filter: Option<(&str, &str)>, folder: bool) -> Option<PathBuf> {
    let some = |s: String| (!s.is_empty()).then(|| PathBuf::from(s));
    if linuxutil::in_flatpak() {
        let got = linuxutil::portal_pick(title, filter, folder);
        // 17 Dec 2026: no portal on this desktop - the button did nothing at all
        if got.is_none() && !linuxutil::portal_present() {
            crate::rec_core::push(crate::rec_core::Ev::Toast(format!(
                "Choosing a folder or file needs xdg-desktop-portal on this desktop - {}", linuxutil::install_cmd("xdg-desktop-portal-gtk"))));
        }
        return got.and_then(some);
    }
    let home = std::env::var("HOME").unwrap_or_default();
    let mut k = sys_cmd("kdialog");
    k.arg("--title").arg(title);
    if folder {
        k.arg("--getexistingdirectory").arg(&home);
    } else {
        k.arg("--getopenfilename").arg(&home);
        if let Some((n, p)) = filter {
            k.arg(format!("{n} ({})", p.replace(';', " ")));
        }
    }
    let out = match k.output() {
        Ok(o) => o,
        Err(_) => {
            let mut z = sys_cmd("zenity");
            z.args(["--file-selection", "--title", title]);
            if folder {
                z.arg("--directory");
            }
            if let Some((n, p)) = filter {
                z.arg(format!("--file-filter={n} | {}", p.replace(';', " ")));
            }
            match z.output() {
                Ok(o) => o,
                Err(_) => {
                    log_line("picker: no kdialog or zenity - using the desktop's file chooser portal");
                    return linuxutil::portal_pick(title, filter, folder).and_then(some);
                }
            }
        }
    };
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() {
        some(s)
    } else {
        None
    }
}

/// a box with a command and a button that copies it (linuxhelp.rs says when)
fn command_box(w: &slint::Weak<AppWindow>, title: &'static str, msg: &'static str, cmd: String) {
    log_line(&format!("linux: said: {title}"));
    let w = w.clone();
    let _ = slint::invoke_from_event_loop(move || {
        let Some(a) = w.upgrade() else { return };
        let text = format!("{}\n\n{cmd}", crate::i18n::tr(msg));
        crate::ask(&a, title, &text, &[("Copy command", "copy", ""), ("Got it", "ok", "primary")], None, "ok", move |a, v, _| {
            if v == "copy" {
                match crate::lib_net::copy_text(&cmd) {
                    Ok(()) => crate::toast(a, "Command copied"),
                    Err(e) => crate::toast(a, e),
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_icon_has_a_name_of_its_own_and_the_old_name_gets_the_new_picture() {
        let d = std::env::temp_dir().join(format!("echo-icons-{}", std::process::id()));
        let apps = d.join("icons/hicolor/256x256/apps");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(apps.join("link.echoclip.Echo.png"), b"the old logo").unwrap();
        put_icons(&d);
        let (own, plain) = (std::fs::read(apps.join(format!("{ICON}.png"))).unwrap(), std::fs::read(apps.join("link.echoclip.Echo.png")).unwrap());
        let _ = std::fs::remove_dir_all(&d);
        assert_ne!(ICON, "link.echoclip.Echo");
        assert!(own.starts_with(b"\x89PNG") && own == plain);
    }

    #[test]
    fn appimage_is_only_ours_when_echo_runs_from_it() {
        let d = std::env::temp_dir().join(format!("echo_appimg_{}", std::process::id()));
        std::fs::create_dir_all(d.join("mnt/usr/bin")).unwrap();
        let img = d.join("Echo.AppImage");
        std::fs::write(&img, b"x").unwrap();
        let exe = d.join("mnt/usr/bin/echo-clips");
        let s = |p: &Path| Some(p.as_os_str().to_owned());
        assert_eq!(appimage_is_ours(s(&img), s(&d.join("mnt")), &exe, false), Some(img.clone()));
        // a tar.gz Echo started from a terminal inside another AppImage: its program isn't in that mount
        assert_eq!(appimage_is_ours(s(&img), s(&d.join("mnt")), Path::new("/opt/echo/echo-clips"), false), None);
        assert_eq!(appimage_is_ours(s(&img), None, &exe, false), None, "no APPDIR: not an AppImage run");
        assert_eq!(appimage_is_ours(s(&img), s(&d.join("mnt")), &exe, true), None, "the Flatpak never swaps itself");
        assert_eq!(appimage_is_ours(s(&d.join("gone.AppImage")), s(&d.join("mnt")), &exe, false), None, "moved or deleted");
        assert_eq!(appimage_is_ours(Some("".into()), s(&d.join("mnt")), &exe, false), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_a_service_of_its_own_counts() {
        assert!(in_own_service("0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-echo@autostart.service\n"));
        assert!(!in_own_service("0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-org.kde.konsole-123.scope\n"));
        assert!(!in_own_service("1:net_cls:/\n0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-org.mozilla.firefox-4508.scope\n"));
        assert!(!in_own_service(""));
    }
}
