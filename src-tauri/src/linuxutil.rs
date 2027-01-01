//! Linux versions of the small Windows helpers in winutil.rs.

use std::io::{Read, Write};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::sync::OnceLock;

static LISTENER: OnceLock<UnixListener> = OnceLock::new();
/// the activation token a second launch passed on, and when (Wayland: KWin lets a window forward only with one)
static SHOW_TOKEN: std::sync::Mutex<Option<(String, std::time::Instant)>> = std::sync::Mutex::new(None);

fn addr() -> Option<SocketAddr> {
    // abstract socket (no file): per user, gone when Echo exits
    let user = std::env::var("USER").unwrap_or_default();
    SocketAddr::from_abstract_name(format!("echo-clips-{user}").as_bytes()).ok()
}

/// Single instance: true if Echo already runs (it was asked to show its window, so just exit).
/// Otherwise this process now owns the socket.
pub fn already_running() -> bool {
    let Some(a) = addr() else { return false };
    if ask_to_show(&a) {
        return true;
    }
    match UnixListener::bind_addr(&a) {
        Ok(l) => {
            let _ = LISTENER.set(l);
        }
        // 16 Dec 2026 (bug hunt A11): two Echos starting at once (two autostart entries) - the other one took the name
        // between my two tries, so it runs: I'm the second copy (both recorded into the same buffer folder)
        Err(_) => {
            std::thread::sleep(std::time::Duration::from_millis(200));
            return ask_to_show(&a);
        }
    }
    false
}

/// the running Echo is asked to show its window. The launch's activation token goes first on a connection of its
/// own: an Echo from before 16 Dec 2026 reads one 8-byte message and shows only for exactly "show" (bug hunt A14)
fn ask_to_show(a: &SocketAddr) -> bool {
    let Ok(mut s) = UnixStream::connect_addr(a) else { return false };
    if let Some(t) = std::env::var("XDG_ACTIVATION_TOKEN").ok().filter(|t| !t.is_empty() && t.len() < 1000) {
        let _ = s.write_all(format!("tok:{t}").as_bytes());
        drop(s);
        let Ok(s2) = UnixStream::connect_addr(a) else { return true };
        s = s2;
    }
    let _ = s.write_all(b"show");
    true
}

/// what a second launch said
#[derive(Debug, PartialEq)]
enum Said {
    Show,
    Save,
    Token(String),
    Other,
}

fn said(b: &[u8]) -> Said {
    match b {
        b"show" => Said::Show,
        b"save" => Said::Save,
        _ => match std::str::from_utf8(b).ok().and_then(|t| t.strip_prefix("tok:")) {
            Some(t) if !t.is_empty() => Said::Token(t.to_string()),
            _ => Said::Other,
        },
    }
}

/// the token the last second launch passed on (taken once, 5 s at most)
pub fn show_token() -> Option<String> {
    let t = SHOW_TOKEN.lock().unwrap_or_else(|e| e.into_inner()).take()?;
    (t.1.elapsed() < std::time::Duration::from_secs(5)).then_some(t.0)
}

/// `echo-clips --save` (linuxhelp.rs): what the running Echo does then
static ON_SAVE: OnceLock<fn()> = OnceLock::new();
pub fn on_save(f: fn()) {
    let _ = ON_SAVE.set(f);
}

/// Asks the running Echo to save a clip; false = none runs. One from before this doesn't know the word and does nothing
pub fn ask_to_save() -> bool {
    addr().and_then(|a| UnixStream::connect_addr(&a).ok()).is_some_and(|mut s| s.write_all(b"save").is_ok())
}

/// Calls `cb` whenever a second launch asks the running Echo to show itself.
pub fn listen_show(cb: impl Fn() + Send + 'static) {
    let Some(l) = LISTENER.get() else { return };
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let mut b = Vec::new();
            let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(1)));
            let _ = s.take(1024).read_to_end(&mut b);
            match said(&b) {
                Said::Show => cb(),
                Said::Save => { if let Some(f) = ON_SAVE.get() { std::thread::spawn(f); } }
                Said::Token(t) => *SHOW_TOKEN.lock().unwrap_or_else(|e| e.into_inner()) = Some((t, std::time::Instant::now())),
                Said::Other => {}
            }
        }
    });
}

/// Seconds since the last keyboard / mouse input (0 if unknown).
pub fn idle_seconds() -> u64 {
    if let Some(t) = wl_idle::seconds() {
        return t;
    }
    // X11 desktops, and GNOME's own counter
    use dbus::blocking::Connection;
    let Ok(c) = Connection::new_session() else { return 0 };
    let ask = std::time::Duration::from_secs(2);
    let r: Result<(u32,), _> = c
        .with_proxy("org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver", ask)
        .method_call("org.freedesktop.ScreenSaver", "GetSessionIdleTime", ());
    if let Ok((ms,)) = r {
        return ms as u64 / 1000;
    }
    let r: Result<(u64,), _> = c
        .with_proxy("org.gnome.Mutter.IdleMonitor", "/org/gnome/Mutter/IdleMonitor/Core", ask)
        .method_call("org.gnome.Mutter.IdleMonitor", "GetIdletime", ());
    if let Ok((ms,)) = r {
        return ms / 1000;
    }
    // 17 Dec 2026: X11 desktops without a screensaver service on D-Bus (Xfce without xfce4-screensaver, MATE, i3):
    // idle was always 0 - "pause when away" never paused. The X server's own counter (MIT-SCREEN-SAVER), Flatpak too.
    x11_idle_ms().map_or(0, |ms| ms / 1000)
}

/// milliseconds since the last key or mouse input, from the X server (None: no X server / no extension)
fn x11_idle_ms() -> Option<u64> {
    use x11rb::connection::Connection as _;
    use x11rb::protocol::screensaver::ConnectionExt as _;
    std::env::var_os("DISPLAY").filter(|d| !d.is_empty())?;
    let (c, screen) = x11rb::connect(None).ok()?;
    let root = c.setup().roots.get(screen)?.root;
    let info = c.screensaver_query_info(root).ok()?.reply().ok()?;
    Some(info.ms_since_user_input as u64)
}

/// Time without input on Wayland (ext-idle-notify: KDE, wlroots). KDE answers the D-Bus question above with "not supported"
/// there, so idle was always 0 and nothing that waits for an unused PC ever ran.
mod wl_idle {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    use wayland_client::globals::{registry_queue_init, GlobalListContents};
    use wayland_client::protocol::{wl_registry, wl_seat::WlSeat};
    use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
    use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::{Event, ExtIdleNotificationV1};
    use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1;

    /// the desktop speaks up after this long without input
    const AFTER: u64 = 60;
    /// unix time of the last input, 0 = the PC is in use
    static SINCE: AtomicU64 = AtomicU64::new(0);
    static RUNS: AtomicBool = AtomicBool::new(false);
    /// when it last failed to start: asked again after ten minutes (the desktop restarted, X11 has none)
    static FAILED: AtomicU64 = AtomicU64::new(0);

    fn unix() -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
    }

    /// None = not Wayland, or a desktop without it
    pub fn seconds() -> Option<u64> {
        std::env::var_os("WAYLAND_DISPLAY")?;
        let now = unix();
        if !RUNS.load(Relaxed) {
            if now.saturating_sub(FAILED.load(Relaxed)) < 600 {
                return None;
            }
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || run(tx));
            if !rx.recv_timeout(Duration::from_secs(2)).unwrap_or(false) {
                FAILED.store(now, Relaxed);
                return None;
            }
        }
        Some(match SINCE.load(Relaxed) {
            0 => 0,
            t => now.saturating_sub(t),
        })
    }

    struct St;

    /// Waits for the desktop's "idle" / "in use" until the connection ends; no wake-ups in between.
    fn run(started: std::sync::mpsc::Sender<bool>) {
        let Ok(conn) = Connection::connect_to_env() else { return };
        let Ok((globals, mut queue)) = registry_queue_init::<St>(&conn) else { return };
        let qh = queue.handle();
        let Ok(seat) = globals.bind::<WlSeat, _, _>(&qh, 1..=1, ()) else { return };
        let Ok(n) = globals.bind::<ExtIdleNotifierV1, _, _>(&qh, 1..=1, ()) else { return };
        let _note = n.get_idle_notification((AFTER * 1000) as u32, &seat, &qh, ());
        if queue.roundtrip(&mut St).is_err() || RUNS.swap(true, Relaxed) {
            return;
        }
        SINCE.store(0, Relaxed);
        let _ = started.send(true);
        while queue.blocking_dispatch(&mut St).is_ok() {}
        SINCE.store(0, Relaxed);
        RUNS.store(false, Relaxed);
    }

    impl Dispatch<ExtIdleNotificationV1, ()> for St {
        fn event(_: &mut Self, _: &ExtIdleNotificationV1, e: Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
            match e {
                Event::Idled => SINCE.store(unix().saturating_sub(AFTER), Relaxed),
                Event::Resumed => SINCE.store(0, Relaxed),
                _ => {}
            }
        }
    }
    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for St {
        fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
    }
    impl Dispatch<WlSeat, ()> for St {
        fn event(_: &mut Self, _: &WlSeat, _: <WlSeat as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    }
    impl Dispatch<ExtIdleNotifierV1, ()> for St {
        fn event(_: &mut Self, _: &ExtIdleNotifierV1, _: <ExtIdleNotifierV1 as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    }
}

/// Free bytes on the drive that holds `dir`.
pub fn disk_free(dir: &str) -> u64 {
    let o = crate::recorder::sys_cmd("df").args(["--output=avail", "-B1", dir]).output();
    o.ok().and_then(|o| String::from_utf8_lossy(&o.stdout).lines().nth(1).and_then(|l| l.trim().parse().ok())).unwrap_or(0)
}

static DND: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);   // 0 unknown, 1 off, 2 on

/// Was the desktop's Do Not Disturb on when Echo last sent a notification? (the window's one-time tip)
pub fn dnd_on() -> bool {
    DND.load(std::sync::atomic::Ordering::Relaxed) == 2
}

/// Desktop notification (shows over games in KDE's corner; the Windows popup window can't on Wayland).
/// Straight over D-Bus (no notify-send needed - it isn't in the Flatpak); each new one replaces the last.
pub fn notify(title: &str, sub: &str, ok: bool) {
    use std::sync::atomic::{AtomicU32, Ordering};
    static LAST: AtomicU32 = AtomicU32::new(0);
    let (title, sub) = (title.to_string(), sub.to_string());
    std::thread::spawn(move || {
        use dbus::arg::{PropMap, RefArg, Variant};
        // Err(true) = the desktop shows no more popups for a moment
        let sent = (|| -> Result<u32, bool> {
            let c = dbus::blocking::Connection::new_session().map_err(|_| false)?;
            let p = c.with_proxy("org.freedesktop.Notifications", "/org/freedesktop/Notifications", std::time::Duration::from_secs(3));
            // KDE turns on Do Not Disturb by itself while the screen is shared - and the Flatpak records THROUGH screen
            // sharing, so nothing pops up. Remember it: the window shows a one-time tip (desktop_dnd).
            // ("critical" urgency gets past DND, but KDE keeps those up until clicked away - rejected.)
            use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;
            if let Ok(on) = p.get::<bool>("org.freedesktop.Notifications", "Inhibited") { DND.store(if on { 2 } else { 1 }, Ordering::Relaxed); }
            let mut hints = PropMap::new();
            hints.insert("urgency".into(), Variant(Box::new(if ok { 0u8 } else { 1u8 }) as Box<dyn RefArg>));
            hints.insert("x-canonical-private-synchronous".into(), Variant(Box::new("echo".to_string()) as Box<dyn RefArg>));
            // which app sent it (KDE / GNOME group and allow notifications per app by this)
            hints.insert("desktop-entry".into(), Variant(Box::new(if in_flatpak() { "link.echoclip.Echo" } else { "echo" }.to_string()) as Box<dyn RefArg>));
            let icon = if in_flatpak() { "link.echoclip.Echo" } else { "echo-clips" };
            let (id,): (u32,) = p.method_call("org.freedesktop.Notifications", "Notify",
                ("Echo", LAST.load(Ordering::Relaxed), icon, title.as_str(), sub.as_str(), Vec::<String>::new(), hints, if ok { 2500i32 } else { 5000 }))
                .map_err(|e| { static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                    if !SAID.swap(true, Ordering::Relaxed) { crate::recorder::log_line(&format!("notify: the desktop refused the notification: {e}")); }
                    too_many(e.name()) })?;
            Ok(id)
        })();
        // every notification in the log (none showed in the Flatpak, no error either)
        crate::recorder::log_line(&format!("notify: \"{title}\" -> {}", sent.map_or_else(|limit| String::from(if limit { "not shown (the desktop limits popups)" } else { "not sent (no session bus?) - trying notify-send" }), |id| format!("shown as #{id}{}",
            match DND.load(Ordering::Relaxed) { 2 => " - but the desktop's Do Not Disturb is ON (popups only in the history)", 1 => " (Do Not Disturb off)", _ => "" }))));
        match sent {
            Ok(id) => LAST.store(id, Ordering::Relaxed),
            Err(true) => {} // notify-send asks the same service
            Err(false) => {   // no notification service on the bus, or it didn't like something in Echo's: the old way
                let _ = crate::recorder::sys_cmd("notify-send")
                    .args(["-a", "Echo", "-i", "echo-clips", "-t", if ok { "2500" } else { "5000" }, "-u", if ok { "low" } else { "normal" }, "-h", "string:x-canonical-private-synchronous:echo", &title, &sub])
                    .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
            }
        }
    });
}

/// KDE's answer to many popups within a few seconds, by the error's name: its text comes in the desktop's language. Every other refusal
/// keeps notify-send, which may be the only thing that works there.
fn too_many(error: Option<&str>) -> bool {
    error == Some("org.freedesktop.Notifications.Error.ExcessNotificationGeneration")
}

pub fn pid_alive(pid: u32) -> bool {
    std::path::Path::new(&format!("/proc/{pid}")).exists()
}

// ---------------- Flatpak (Flathub / Bazaar build) ----------------

/// Running inside a Flatpak sandbox: no self-updates (the store updates Echo), system programs come from the
/// Flatpak itself, screen capture goes through the desktop's portal, pickers and autostart too.
pub fn in_flatpak() -> bool {
    static F: OnceLock<bool> = OnceLock::new();
    *F.get_or_init(|| std::env::var_os("FLATPAK_ID").is_some() || std::path::Path::new("/.flatpak-info").exists())
}

/// an X11 desktop (no Wayland): XFCE, MATE, Cinnamon, i3, Plasma / GNOME on X11
pub fn x11_session() -> bool {
    x11_from(std::env::var("XDG_SESSION_TYPE").ok().as_deref(), std::env::var_os("WAYLAND_DISPLAY"), std::env::var_os("DISPLAY"))
}

fn x11_from(kind: Option<&str>, wayland: Option<std::ffi::OsString>, display: Option<std::ffi::OsString>) -> bool {
    if kind == Some("wayland") {
        return false;
    }
    wayland.filter(|w| !w.is_empty()).is_none() && display.is_some_and(|d| !d.is_empty())
}

/// 16 Dec 2026: the Flatpak records through the desktop's screen-share portal only on Wayland. On X11
/// gpu-screen-recorder refuses it ("desktop portal capture is not supported on X11") and records the screen straight
/// from X11 instead - no root rights needed, so that works in the sandbox too (it gets the X11 socket: fallback-x11).
/// A Void Linux XFCE PC could never record with the Flatpak before.
pub fn portal_capture() -> bool {
    in_flatpak() && !x11_session()
}

/// server switch off:x11_grab (rec_core.rs sets it): the Flatpak on X11 asks gpu-screen-recorder again
pub static X11GRAB_OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// the Flatpak on X11 records with ffmpeg's X11 grab (capture.rs) - STANDARDS K7:
/// - proof: there gpu-screen-recorder reaches a monitor on Intel / AMD only through its KMS helper, which needs root
///   rights, and its way out of the sandbox (flatpak-spawn --host to the official gsr Flatpak's kms-server-proxy) is
///   closed to Echo's Flatpak - it can never record there ("kms server died or never started", 2.0.58).
/// - who else: an X screen on NVIDIA keeps gpu-screen-recorder (it records X11 with NvFBC, no rights needed); Wayland
///   desktops keep the portal; Echo outside the Flatpak keeps gpu-screen-recorder (its helper asks for the rights there).
///   17 Dec 2026: "NVIDIA" = every connected monitor is on an NVIDIA card - a hybrid laptop whose panel is on the Intel
///   / AMD chip (PRIME) had the NVIDIA driver loaded, skipped the grab, and gsr's KMS path never recorded.
///
/// 23 Dec 2026: also Echo outside the Flatpak when gpu-screen-recorder isn't installed (Linux Mint 22 and Ubuntu 24.04 don't have it in
/// their stores). It only needs ffmpeg. Looked for at every start, so gpu-screen-recorder is used once it's there.
/// And when gpu-screen-recorder answers nothing and gives no picture (gsrask.rs).
/// Test hook: ECHO_X11GRAB=1 takes this path outside the Flatpak too.
pub fn x11_grab() -> bool {
    x11_grab_if(in_flatpak() || gsr_missing() || crate::gsrask::hung() || std::env::var_os("ECHO_X11GRAB").is_some())
}

/// `needed` = gpu-screen-recorder can't record here. Is this a screen the grab can take?
pub fn x11_grab_if(needed: bool) -> bool {
    let nvidia = std::path::Path::new("/proc/driver/nvidia/version").exists() && nvidia_screen_from(&drm_outputs());
    x11_grab_from(needed, x11_session(), nvidia,
        X11GRAB_OFF.load(std::sync::atomic::Ordering::Relaxed))
}

/// A Flatpak brings NVIDIA's driver files along itself, one package for each driver version. After an update of the PC's driver the old
/// package doesn't fit any more, and nothing in the Flatpak can use the card. Some = this Flatpak has none for the driver that runs.
pub fn flatpak_without_driver() -> Option<String> {
    let text = std::fs::read_to_string("/proc/driver/nvidia/version").ok().filter(|_| in_flatpak())?;
    let gl = format!("/usr/lib/{}-linux-gnu/GL", std::env::consts::ARCH);
    let there: Vec<String> = std::fs::read_dir(gl).ok()?.flatten().map(|e| e.file_name().to_string_lossy().into()).collect();
    no_driver_for(&text, &there)
}

/// `there` = the driver packages this Flatpak sees. "host" is a system that lends its own driver.
fn no_driver_for(version: &str, there: &[String]) -> Option<String> {
    let number = |w: &&str| w.contains('.') && w.starts_with(|c: char| c.is_ascii_digit()) && w.chars().all(|c| c.is_ascii_digit() || c == '.');
    let v = version.lines().next()?.split_whitespace().find(number)?;
    let own = format!("nvidia-{}", v.replace('.', "-"));
    (!there.iter().any(|t| *t == own || t == "host")).then(|| v.into())
}

/// gpu-screen-recorder isn't in any of the PATH's folders
pub fn gsr_missing() -> bool {
    not_in_path("gpu-screen-recorder", std::env::var_os("PATH"))
}

fn not_in_path(name: &str, path: Option<std::ffi::OsString>) -> bool {
    path.is_some_and(|p| !std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}

/// every monitor output the kernel knows: (its card's PCI vendor id, connected) - /sys/class/drm, readable in the Flatpak
fn drm_outputs() -> Vec<(String, bool)> {
    let Ok(rd) = std::fs::read_dir("/sys/class/drm") else { return Vec::new() };
    rd.flatten().filter_map(|e| {
        let n = e.file_name().to_string_lossy().into_owned();
        let card = n.strip_prefix("card").and_then(|r| r.split_once('-')).map(|(c, _)| format!("card{c}"))?;
        let status = std::fs::read_to_string(e.path().join("status")).ok()?;
        let vendor = std::fs::read_to_string(format!("/sys/class/drm/{card}/device/vendor")).unwrap_or_default();
        Some((vendor.trim().to_lowercase(), status.trim() == "connected"))
    }).collect()
}

/// the NVIDIA driver is loaded: does NVIDIA drive the X screen? Only when every connected monitor is on an NVIDIA card
/// (0x10de); nothing readable = yes (as before)
fn nvidia_screen_from(outputs: &[(String, bool)]) -> bool {
    let on: Vec<&String> = outputs.iter().filter(|o| o.1).map(|o| &o.0).collect();
    on.is_empty() || on.iter().all(|v| v.as_str() == "0x10de")
}

/// `flatpak` = gpu-screen-recorder can't record here: the Flatpak, or it isn't installed
fn x11_grab_from(flatpak: bool, x11: bool, nvidia: bool, off: bool) -> bool {
    flatpak && x11 && !nvidia && !off
}

#[cfg(test)]
mod session_tests {
    use super::x11_from;

    #[test]
    fn hybrid_laptops_take_the_x11_grab() {
        use super::nvidia_screen_from as nv;
        let o = |v: &str, c: bool| (v.to_string(), c);
        assert!(nv(&[o("0x10de", true), o("0x10de", false)]), "a desktop on its NVIDIA card");
        assert!(!nv(&[o("0x8086", true), o("0x10de", false)]), "PRIME laptop: the panel on Intel");
        assert!(!nv(&[o("0x8086", true), o("0x10de", true)]), "a panel on Intel + a monitor on NVIDIA");
        assert!(nv(&[]), "nothing readable: as before");
    }

    #[test]
    fn a_program_is_looked_for_in_the_path() {
        assert!(!super::not_in_path("sh", Some("/nowhere:/bin:/usr/bin".into())));
        assert!(super::not_in_path("no-such-program-here", Some("/bin:/usr/bin".into())));
        assert!(!super::not_in_path("sh", None), "nothing known: as if it's there");
    }

    #[test]
    fn the_x11_grab_only_in_the_flatpak_on_x11_without_nvidia() {
        assert!(super::x11_grab_from(true, true, false, false), "the Flatpak on an Intel / AMD X11 desktop");
        assert!(!super::x11_grab_from(true, false, false, false), "Wayland: the portal");
        assert!(!super::x11_grab_from(false, true, false, false), "outside the Flatpak: gpu-screen-recorder");
        assert!(!super::x11_grab_from(true, true, true, false), "NVIDIA: NvFBC");
        assert!(!super::x11_grab_from(true, true, false, true), "server switch off:x11_grab");
    }

    #[test]
    fn x11_only_without_wayland() {
        let s = |v: &str| Some(std::ffi::OsString::from(v));
        assert!(x11_from(Some("x11"), None, s(":0")), "XFCE on X11");
        assert!(x11_from(None, None, s(":0")), "no session type, only DISPLAY");
        assert!(!x11_from(Some("wayland"), s("wayland-0"), s(":0")), "Wayland with XWayland");
        assert!(!x11_from(None, s("wayland-0"), s(":0")), "Wayland, no session type");
        assert!(!x11_from(Some("wayland"), None, s(":0")), "the session says Wayland");
        assert!(!x11_from(Some("tty"), None, None), "no display at all");
        assert!(x11_from(Some("x11"), s(""), s(":1")), "an empty WAYLAND_DISPLAY is none");
    }
}

/// A system that doesn't install programs the usual way: Fedora Atomic (Silverblue, Kinoite, Bazzite, Bluefin: ostree)
/// and SteamOS. There the Flatpak is the way to get Echo with its recorder.
pub fn immutable_os() -> bool {
    if std::path::Path::new("/run/ostree-booted").exists() {
        return true;
    }
    let os = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    os.lines().any(|l| matches!(l.trim(), "ID=steamos" | "ID=\"steamos\"" | "ID=bazzite" | "ID=\"bazzite\""))
}

/// How to install `pkg` here, for messages like "install wl-clipboard (sudo apt install wl-clipboard)": the command of
/// this distro's package manager, from /etc/os-release. 8 Dec 2026: an Ubuntu player was told to run "sudo dnf install".
pub fn install_cmd(pkg: &str) -> String {
    install_for(&os_release(), immutable_os(), pkg)
}

/// the PC's own /etc/os-release: the Flatpak's is its runtime's, the PC's is under /run/host
pub fn os_release() -> String {
    let host = if in_flatpak() { std::fs::read_to_string("/run/host/os-release").ok() } else { None };
    host.or_else(|| std::fs::read_to_string("/etc/os-release").ok()).unwrap_or_default()
}

/// Can gpu-screen-recorder be installed by its name? Not on Ubuntu 22.04 and 24.04 and what is built on them (Linux Mint 21 and 22): a
/// Mint player was told a command that finds nothing (1 Jan 2027; looked up in 24.04's own list). Mint names its Ubuntu in UBUNTU_CODENAME.
pub fn store_has_gsr(os_release: &str) -> bool {
    !os_release.lines().filter_map(|l| l.strip_prefix("UBUNTU_CODENAME=")).any(|v| ["focal", "jammy", "noble"].contains(&v.trim_matches('"')))
}

fn install_for(os_release: &str, immutable: bool, pkg: &str) -> String {
    let mut ids = String::new();
    for l in os_release.lines() {
        if let Some(v) = l.strip_prefix("ID=").or_else(|| l.strip_prefix("ID_LIKE=")) {
            ids.push(' ');
            ids.push_str(&v.trim_matches('"').to_lowercase());
        }
    }
    let has = |w: &str| ids.split_whitespace().any(|x| x == w);
    // the few packages with another name somewhere: (Fedora, Debian / Ubuntu, Arch, openSUSE)
    let (f, d, a, z) = match pkg {
        "pulseaudio-utils" => ("pulseaudio-utils", "pulseaudio-utils", "libpulse", "pulseaudio-utils"),
        "ffmpeg" => ("ffmpeg-free", "ffmpeg", "ffmpeg", "ffmpeg"),
        // the library Echo's player needs, not the program: Fedora, Debian and openSUSE have it in a package of its own
        "mpv" => ("mpv-libs", "libmpv2", "mpv", "libmpv2"),
        p => (p, p, p, p),
    };
    if immutable {
        // Bazzite, Silverblue, SteamOS: no package manager to type into; Echo's Flatpak has the tools inside
        "or use Echo's Flatpak".to_string()
    } else if has("fedora") || has("nobara") || has("rhel") {
        format!("sudo dnf install {f}")
    } else if has("debian") || has("ubuntu") {
        format!("sudo apt install {d}")
    } else if has("arch") {
        format!("sudo pacman -S {a}")
    } else if has("suse") || has("opensuse") {
        format!("sudo zypper install {z}")
    } else if has("void") && pkg != "mpv" {
        format!("sudo xbps-install -S {d}")
    } else {
        "with your package manager".to_string()
    }
}


/// 16 Dec 2026: the clipboard without wl-copy / xclip. The Flatpak on X11 has neither (a Void Linux Xfce PC: Copy for
/// Discord and Send log's link failed). arboard talks to the X server / the compositor itself, from any thread. One
/// Clipboard lives for the whole run: on X11 Echo serves what it copied until something else is copied, and the
/// last Clipboard going away would take it off the clipboard again.
fn board<T>(f: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>) -> Result<T, String> {
    static B: std::sync::Mutex<Option<arboard::Clipboard>> = std::sync::Mutex::new(None);
    let mut g = B.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        *g = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
    }
    f(g.as_mut().expect("set above")).map_err(|e| e.to_string())
}

/// text onto the clipboard (after wl-copy / xclip)
pub fn clip_text(text: &str) -> Result<(), String> {
    board(|c| c.set_text(text.to_string()))
}

/// files onto the clipboard as text/uri-list, the way xclip -t text/uri-list did (Discord, file managers)
pub fn clip_files(paths: &[std::path::PathBuf]) -> Result<(), String> {
    board(|c| c.set().file_list(paths))
}

/// files someone copied (a file manager's Copy) - the editor's Ctrl+V without wl-paste / xclip
pub fn clip_read_files() -> Result<Vec<std::path::PathBuf>, String> {
    board(|c| c.get().file_list())
}

/// Waits for an xdg-desktop-portal Request's "Response" signal: (0 = ok, results). `call` starts the request
/// with the given handle_token and returns the request path the portal answered with.
fn portal_request<F>(handle_token: &str, timeout: std::time::Duration, call: F) -> Option<(u32, dbus::arg::PropMap)>
where F: FnOnce(&dbus::blocking::Connection) -> Result<dbus::Path<'static>, String> {
    use dbus::blocking::Connection;
    use dbus::message::MatchRule;
    use std::sync::{Arc, Mutex};
    let conn = Connection::new_session().ok()?;
    let sender = conn.unique_name().trim_start_matches(':').replace('.', "_");
    // listen BEFORE calling (the portal may answer at once); the path is predictable from the token
    let expect = format!("/org/freedesktop/portal/desktop/request/{sender}/{handle_token}");
    let got: Arc<Mutex<Option<(u32, dbus::arg::PropMap)>>> = Default::default();
    let g2 = got.clone();
    let rule = MatchRule::new_signal("org.freedesktop.portal.Request", "Response");
    conn.add_match(rule, move |_: (), _, msg| {
        if msg.path().map_or(false, |p| p.to_string() == expect) {
            if let (Some(code), Some(res)) = msg.get2::<u32, dbus::arg::PropMap>() { *g2.lock().unwrap() = Some((code, res)); }
        }
        true
    }).ok()?;
    if let Err(e) = call(&conn) {
        crate::recorder::log_line(&format!("portal: {e}"));
        return None;
    }
    let end = std::time::Instant::now() + timeout;
    while std::time::Instant::now() < end {
        let _ = conn.process(std::time::Duration::from_millis(250));
        if let Some(r) = got.lock().unwrap().take() { return Some(r); }
    }
    None
}

fn token(what: &str) -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    format!("echo_{what}_{}_{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))
}

fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) { out.push(v); i += 3; continue; }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// File / folder picker through the desktop's FileChooser portal (works in the Flatpak, no kdialog/zenity needed).
/// `filter` = ("Videos", "*.mp4;*.mkv").
pub fn portal_pick(title: &str, filter: Option<(&str, &str)>, folder: bool) -> Option<String> {
    use dbus::arg::{PropMap, RefArg, Variant};
    let tok = token("pick");
    let (code, res) = portal_request(&tok, std::time::Duration::from_secs(3600), |conn| {
        let p = conn.with_proxy("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", std::time::Duration::from_secs(10));
        let mut opt = PropMap::new();
        opt.insert("handle_token".into(), Variant(Box::new(tok.clone()) as Box<dyn RefArg>));
        opt.insert("modal".into(), Variant(Box::new(true) as Box<dyn RefArg>));
        if folder { opt.insert("directory".into(), Variant(Box::new(true) as Box<dyn RefArg>)); }
        if let Some((name, pats)) = filter {
            let list: Vec<(u32, String)> = pats.split(';').map(|p| p.trim()).filter(|p| !p.is_empty()).map(|p| (0u32, p.to_string())).collect();
            let filters: Vec<(String, Vec<(u32, String)>)> = vec![(name.to_string(), list)];
            opt.insert("filters".into(), Variant(Box::new(filters) as Box<dyn RefArg>));
        }
        let (path,): (dbus::Path<'static>,) = p.method_call("org.freedesktop.portal.FileChooser", "OpenFile", ("", title, opt))
            .map_err(|e| format!("file chooser: {e}"))?;
        Ok(path)
    })?;
    if code != 0 { return None; }
    let uris = res.get("uris")?;
    let first = uris.0.as_iter()?.next()?.as_str()?.to_string();
    let path = first.strip_prefix("file://").map(url_decode)?;
    (!path.is_empty()).then_some(path)
}

/// Start with the computer, Flatpak style: the Background portal writes the autostart entry for us
/// (~/.config/autostart is outside the sandbox); the desktop may ask you once. Waits for its answer: Ok = the portal said
/// yes, Err = no portal / it said no (logged either way). 17 Dec 2026: without xdg-desktop-portal the switch showed on
/// and nothing started with the PC, silently.
pub fn portal_autostart_wait(on: bool) -> Result<(), String> {
    {
        use dbus::arg::{PropMap, RefArg, Variant};
        let tok = token("bg");
        let r = portal_request(&tok, std::time::Duration::from_secs(120), |conn| {
            let p = conn.with_proxy("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", std::time::Duration::from_secs(10));
            let mut opt = PropMap::new();
            opt.insert("handle_token".into(), Variant(Box::new(tok.clone()) as Box<dyn RefArg>));
            opt.insert("reason".into(), Variant(Box::new("Echo keeps recording in the background so you can save clips".to_string()) as Box<dyn RefArg>));
            opt.insert("autostart".into(), Variant(Box::new(on) as Box<dyn RefArg>));
            opt.insert("commandline".into(), Variant(Box::new(vec!["echo-clips".to_string(), "--autostart".to_string()]) as Box<dyn RefArg>));
            opt.insert("dbus-activatable".into(), Variant(Box::new(false) as Box<dyn RefArg>));
            let (path,): (dbus::Path<'static>,) = p.method_call("org.freedesktop.portal.Background", "RequestBackground", ("", opt))
                .map_err(|e| format!("background: {e}"))?;
            Ok(path)
        });
        let (ok, msg) = match r {
            Some((0, res)) => (true, format!("autostart {} (portal: background {}, autostart {})", if on { "on" } else { "off" },
                res.get("background").and_then(|v| v.0.as_u64()).map_or("?".into(), |b| (b != 0).to_string()),
                res.get("autostart").and_then(|v| v.0.as_u64()).map_or("?".into(), |b| (b != 0).to_string()))),
            Some((c, _)) => (false, format!("autostart: the desktop said no (portal answer {c})")),
            None => (false, "autostart: no answer from the Background portal".into()),
        };
        crate::recorder::log_line(&format!("flatpak: {msg}"));
        if ok { Ok(()) } else { Err(msg) }
    }
}

// ---------------- Flatpak first start: one dialog at a time ----------------
// The sandbox asks the desktop for everything: shortcuts (KDE dialog) and screen recording (screen-share
// dialog). All of them at once on top of the Welcome screen was a mess: the shortcut dialog
// waits for the Welcome screen, the screen-share dialog waits for the shortcut dialog.

static PORTALS_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SHORTCUTS_SETTLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// May the shortcut portal ask you yet? (always outside the Flatpak)
pub fn portals_open() -> bool {
    !in_flatpak() || PORTALS_OPEN.load(std::sync::atomic::Ordering::Relaxed)
}
pub fn open_portals() {
    PORTALS_OPEN.store(true, std::sync::atomic::Ordering::Relaxed);
}
/// The shortcut dialog was answered (OK or Cancel), timed out, or never came: `why` goes to the log.
pub fn set_shortcuts_settled(why: &str) {
    if !SHORTCUTS_SETTLED.swap(true, std::sync::atomic::Ordering::Relaxed) && in_flatpak() {
        crate::recorder::log_line(&format!("flatpak: {why} - recording can ask for the screen now"));
    }
}
pub fn shortcuts_settled() -> bool {
    SHORTCUTS_SETTLED.load(std::sync::atomic::Ordering::Relaxed)
}
/// Background work (a save's sound encoding, preview pictures) behind the game - what BELOW_NORMAL_PRIORITY_CLASS does
/// on Windows (16 Dec 2026: a 4-core Celeron went from 120 to 12 fps in Minecraft while a clip saved). nice 10 alone
/// isn't enough: with autogroups (the kernel's default) nice only counts inside a session, and the Flatpak runs Echo in a
/// session of its own (bwrap --new-session) - so a save got as much processor as the whole game. The child gets a
/// session of its own at nice 10 (its autogroup too) and the lowest disk priority. Every step may fail: it still runs.
pub fn background(c: &mut std::process::Command) {
    use std::os::unix::process::CommandExt;
    use std::ffi::{c_char, c_int, c_long, c_void};
    extern "C" {
        fn setsid() -> c_int;
        fn setpriority(which: c_int, who: u32, prio: c_int) -> c_int;
        fn open(path: *const c_char, flags: c_int, ...) -> c_int;
        fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
        fn close(fd: c_int) -> c_int;
        fn syscall(n: c_long, ...) -> c_long;
    }
    // SAFETY: runs in the child between fork and exec; setsid / setpriority / open / write / close / syscall are
    // async-signal-safe, the path is a static C string and nothing is allocated
    unsafe {
        c.pre_exec(|| {
            setsid();
            let fd = open(c"/proc/self/autogroup".as_ptr(), 1 /* O_WRONLY */);
            if fd >= 0 {
                write(fd, b"10".as_ptr().cast(), 2);
                close(fd);
            }
            setpriority(0 /* PRIO_PROCESS */, 0, 10);
            // ioprio_set(IOPRIO_WHO_PROCESS, self, best effort level 7)
            #[cfg(target_arch = "x86_64")]
            syscall(251, 1 as c_int, 0 as c_int, (2 << 13) | 7 as c_int);
            #[cfg(target_arch = "aarch64")]
            syscall(30, 1 as c_int, 0 as c_int, (2 << 13) | 7 as c_int);
            Ok(())
        });
    }
}

/// Is xdg-desktop-portal there (running, or started on demand)? A Flatpak app reaches links, folders, file pickers and
/// autostart only through it; a desktop without it (Xfce on Void Linux, 16 Dec 2026) breaks all of them at once.
pub fn portal_present() -> bool {
    let Ok(c) = dbus::blocking::Connection::new_session() else { return false };
    let p = c.with_proxy("org.freedesktop.DBus", "/org/freedesktop/DBus", std::time::Duration::from_secs(5));
    let name = "org.freedesktop.portal.Desktop";
    let has: Result<(bool,), _> = p.method_call("org.freedesktop.DBus", "NameHasOwner", (name,));
    let can: Result<(Vec<String>,), _> = p.method_call("org.freedesktop.DBus", "ListActivatableNames", ());
    has.is_ok_and(|h| h.0) || can.is_ok_and(|n| n.0.iter().any(|x| x == name))
}

/// Recording (= the screen-share dialog) may start: outside the Flatpak always.
pub fn flatpak_may_record() -> bool {
    !in_flatpak() || (portals_open() && shortcuts_settled())
}

/// Screenshot through the desktop's Screenshot portal (no dialog: interactive = false), saved as `out`.
/// KDE may ask once whether Echo may take screenshots. false = no answer / refused / failed.
pub fn portal_screenshot(out: &std::path::Path) -> bool {
    use dbus::arg::{PropMap, RefArg, Variant};
    let tok = token("shot");
    let Some((code, res)) = portal_request(&tok, std::time::Duration::from_secs(20), |conn| {
        let p = conn.with_proxy("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", std::time::Duration::from_secs(10));
        let mut opt = PropMap::new();
        opt.insert("handle_token".into(), Variant(Box::new(tok.clone()) as Box<dyn RefArg>));
        opt.insert("interactive".into(), Variant(Box::new(false) as Box<dyn RefArg>));
        let (path,): (dbus::Path<'static>,) = p.method_call("org.freedesktop.portal.Screenshot", "Screenshot", ("", opt))
            .map_err(|e| format!("screenshot: {e}"))?;
        Ok(path)
    }) else { return false };
    if code != 0 {
        crate::recorder::log_line(&format!("screenshot: the desktop said no (portal answer {code})"));
        return false;
    }
    let Some(uri) = res.get("uri").and_then(|v| v.0.as_str()).map(|s| s.to_string()) else { return false };
    let Some(src) = uri.strip_prefix("file://").map(url_decode) else { return false };
    // the portal saves it somewhere of its own (often ~/Pictures): move it into Echo's Screenshots folder
    let ok = std::fs::rename(&src, out).is_ok() || (std::fs::copy(&src, out).is_ok() && { let _ = std::fs::remove_file(&src); true });
    ok && std::fs::metadata(out).map_or(false, |m| m.len() > 0)
}

/// "Show in folder": the file manager opens the clip's folder with the clip selected. Straight over D-Bus
/// (FileManager1 - Dolphin, Nautilus…; dbus-send isn't in the Flatpak = the folder button did nothing there),
/// then the Flatpak's OpenURI portal (OpenDirectory). false = the caller falls back to xdg-open.
pub fn show_in_folder(path: &std::path::Path) -> bool {
    use dbus::blocking::Connection;
    let Ok(c) = Connection::new_session() else { return false };
    let how = (|| {
        if !path.is_dir() {
            let uri = format!("file://{}", path.to_string_lossy().replace('%', "%25").replace(' ', "%20").replace('#', "%23"));
            let p = c.with_proxy("org.freedesktop.FileManager1", "/org/freedesktop/FileManager1", std::time::Duration::from_secs(5));
            let r: Result<(), _> = p.method_call("org.freedesktop.FileManager1", "ShowItems", (vec![uri], ""));
            match r {
                Ok(()) => return Some("file manager".to_string()),
                Err(e) => crate::recorder::log_line(&format!("folder: file manager didn't answer ({e})")),
            }
        }
        if in_flatpak() {
            use std::os::fd::IntoRawFd;
            let f = std::fs::File::open(path).ok()?;
            // SAFETY: the fd was just taken out of the File, so the OwnedFd is its only owner.
            let fd = unsafe { dbus::arg::OwnedFd::new(f.into_raw_fd()) };
            let p = c.with_proxy("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", std::time::Duration::from_secs(10));
            let mut opt = dbus::arg::PropMap::new();
            opt.insert("handle_token".into(), dbus::arg::Variant(Box::new(token("dir")) as Box<dyn dbus::arg::RefArg>));
            let r: Result<(dbus::Path<'static>,), _> = p.method_call("org.freedesktop.portal.OpenURI", "OpenDirectory", ("", fd, opt));
            match r {
                Ok(_) => return Some("portal".to_string()),
                Err(e) => crate::recorder::log_line(&format!("folder: portal didn't open it ({e})")),
            }
        }
        None
    })();
    if let Some(h) = &how { crate::recorder::log_line(&format!("folder: shown ({h})")); }
    how.is_some()
}

#[cfg(test)]
mod driver_tests {
    use super::no_driver_for;

    #[test]
    fn a_flatpak_without_the_running_driver_is_noticed() {
        let closed = "NVRM version: NVIDIA UNIX x86_64 Kernel Module  565.77  Wed Nov 27 23:33:08 UTC 2024\nGCC version:  gcc version 14.2.1";
        let open = "NVRM version: NVIDIA UNIX Open Kernel Module for x86_64  580.95.05  Release Build  (builder@host)";
        let has = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(no_driver_for(closed, &has(&["default", "lib", "nvidia-565-77"])), None);
        assert_eq!(no_driver_for(open, &has(&["default", "nvidia-580-95-05"])), None);
        assert_eq!(no_driver_for(open, &has(&["default", "nvidia-580-82-09"])).as_deref(), Some("580.95.05"), "the PC's driver is newer");
        assert_eq!(no_driver_for(closed, &has(&["default", "lib"])).as_deref(), Some("565.77"));
        assert_eq!(no_driver_for(closed, &has(&["default", "host"])), None, "the system lends its own");
        assert_eq!(no_driver_for("something else", &has(&["default"])), None, "not understood: say nothing");
    }
}

#[cfg(test)]
mod install_tests {
    #[test]
    fn a_command_that_finds_nothing_isnt_suggested() {
        let mint = "NAME=\"Linux Mint\"\nVERSION=\"22.3 (Zena)\"\nID=linuxmint\nID_LIKE=\"ubuntu debian\"\nUBUNTU_CODENAME=noble";
        assert!(!super::store_has_gsr(mint) && !super::store_has_gsr("ID=ubuntu\nUBUNTU_CODENAME=\"jammy\""));
        for other in ["ID=nobara", "ID=arch", "ID=debian\nVERSION_CODENAME=forky", "ID=ubuntu\nUBUNTU_CODENAME=resolute", ""] {
            assert!(super::store_has_gsr(other), "{other}");
        }
    }

    #[test]
    fn background_work_runs_behind_the_game() {
        let mut c = std::process::Command::new("sh");
        c.args(["-c", "nice; ionice -p $$; cat /proc/self/autogroup 2>/dev/null; cut -d' ' -f6 /proc/$$/stat; echo $$"]);
        super::background(&mut c);
        let out = String::from_utf8_lossy(&c.output().unwrap().stdout).to_string();
        let l: Vec<&str> = out.lines().map(str::trim).collect();
        assert!(l[0].parse::<i32>().is_ok_and(|n| n >= 10), "{out}"); // more when the test itself runs niced
        assert!(l[1].contains("best-effort") && l[1].ends_with("prio 7"), "{out}");
        // its own session (= its own autogroup, at nice 10 where autogroups are on)
        assert_eq!(l[l.len() - 2], l[l.len() - 1], "{out}");
        if std::path::Path::new("/proc/self/autogroup").exists() {
            assert!(l[2].ends_with("nice 10"), "{out}");
        }
    }

    /// idle time from the X server, by hand on a scratch X server: DISPLAY=:7 cargo test -- --ignored x11_idle
    #[test]
    #[ignore]
    fn x11_idle_counts_up_without_input() {
        let a = super::x11_idle_ms().expect("the X server answers");
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let b = super::x11_idle_ms().unwrap();
        assert!(b >= a + 1000, "{a} -> {b}");
    }

    /// copy and paste without wl-copy / xclip, by hand on a scratch X server: DISPLAY=:7 cargo test -- --ignored clip_
    #[test]
    #[ignore]
    fn clip_files_go_out_as_a_uri_list() {
        let f = std::env::temp_dir().join("echo clip test.mp4");
        std::fs::write(&f, b"x").unwrap();
        super::clip_files(std::slice::from_ref(&f)).unwrap();
        let out = std::process::Command::new("xclip").args(["-selection", "clipboard", "-t", "text/uri-list", "-o"]).output().unwrap();
        let got = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(got.contains("echo%20clip%20test.mp4"), "{got}");
        assert_eq!(super::clip_read_files().unwrap(), vec![f]);
        super::clip_text("hello").unwrap();
        let out = std::process::Command::new("xclip").args(["-selection", "clipboard", "-o"]).output().unwrap();
        assert_eq!(out.stdout, b"hello");
    }

    #[test]
    fn the_command_of_this_distro() {
        let ubuntu = "NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\n";
        assert_eq!(super::install_for(ubuntu, false, "wl-clipboard"), "sudo apt install wl-clipboard");
        assert_eq!(super::install_for("ID=fedora\n", false, "wl-clipboard"), "sudo dnf install wl-clipboard");
        assert_eq!(super::install_for("NAME=\"Void\"\nID=\"void\"\n", false, "xdg-desktop-portal-gtk"), "sudo xbps-install -S xdg-desktop-portal-gtk");
        assert_eq!(super::install_for("ID=nobara\nID_LIKE=\"rhel centos fedora\"\n", false, "ffmpeg"), "sudo dnf install ffmpeg-free");
        assert_eq!(super::install_for("ID=cachyos\nID_LIKE=arch\n", false, "pulseaudio-utils"), "sudo pacman -S libpulse");
        assert_eq!(super::install_for("ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n", false, "wl-clipboard"), "sudo zypper install wl-clipboard");
        assert_eq!(super::install_for("ID=gentoo\n", false, "wl-clipboard"), "with your package manager");
        // the player's library has another name on most systems
        for (os, cmd) in [("ID=cachyos\nID_LIKE=arch\n", "sudo pacman -S mpv"), ("ID=nobara\nID_LIKE=\"rhel centos fedora\"\n", "sudo dnf install mpv-libs"),
            ("ID=devuan\nID_LIKE=debian\n", "sudo apt install libmpv2"), ("ID=\"void\"\n", "with your package manager")] {
            assert_eq!(super::install_for(os, false, "mpv"), cmd);
        }
        assert_eq!(super::install_for("ID=bazzite\nID_LIKE=fedora\n", true, "wl-clipboard"), "or use Echo's Flatpak");
    }
}

#[cfg(test)]
mod show_tests {
    use super::{said, Said};

    #[test]
    fn show_message_carries_the_token() {
        assert_eq!(said(b"show"), Said::Show, "what every Echo sends");
        assert_eq!(said(b"tok:kwin-1234_abc"), Said::Token("kwin-1234_abc".into()));
        assert_eq!(said(b"tok:"), Said::Other);
        assert_eq!(said(b"sho"), Said::Other);
        assert_eq!(said(b"save"), Said::Save);
        // an Echo from before reads 8 bytes: the token's message is never its "show"
        assert_ne!(&b"tok:kwin-1234_abc"[..8], b"show");
    }

    #[test]
    fn a_failed_bind_tries_connect_again() {
        // a name nobody listens on: no second try finds anyone, so this copy runs (and doesn't hang)
        use std::os::linux::net::SocketAddrExt;
        let a = std::os::unix::net::SocketAddr::from_abstract_name(format!("echo-test-none-{}", std::process::id()).as_bytes()).unwrap();
        assert!(!super::ask_to_show(&a));
        // one that listens: the second copy hands over
        let l = std::os::unix::net::UnixListener::bind_addr(&a).unwrap();
        assert!(super::ask_to_show(&a));
        drop(l);
    }

    #[test]
    fn only_kdes_own_limit_leaves_a_popup_out() {
        assert!(super::too_many(Some("org.freedesktop.Notifications.Error.ExcessNotificationGeneration")));
        for other in [None, Some("org.freedesktop.DBus.Error.InvalidArgs"), Some("org.freedesktop.DBus.Error.ServiceUnknown"), Some("org.freedesktop.DBus.Error.NoReply")] {
            assert!(!super::too_many(other), "{other:?}: notify-send is tried");
        }
    }
}
