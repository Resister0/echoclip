//! Linux: which monitor gpu-screen-recorder records. Echo used to pass `-w screen`, which records the first monitor
//! gpu-screen-recorder finds - on a PC with two (KDE Wayland, Dec 2026: DP-2 2560x1440 main, DP-3 1920x1080) that was
//! the second one, for weeks, and Settings > Quality > Monitor listed nothing on Linux to pick another.
//! Now the list is gpu-screen-recorder's own (`--list-capture-options`: "DP-2|2560x1440" lines) and Echo always names
//! the monitor: the one picked in Settings, else the desktop's main monitor (xrandr's "*", which KDE and GNOME set for
//! their Xwayland too), else the one at 0,0, else the first in the list. The Flatpak records through the screen-share
//! portal, where the desktop's own dialog picks the screen: no list there. Tests run everywhere.

/// a monitor gpu-screen-recorder can record: its connector name ("DP-2") and size
#[derive(Debug, Clone, PartialEq)]
pub struct Mon {
    pub name: String,
    pub w: u32,
    pub h: u32,
    pub main: bool,
}

/// `gpu-screen-recorder --list-capture-options`: the "name|WxH" lines (window, focused, region, portal are left out)
pub fn parse_gsr(out: &str) -> Vec<(String, u32, u32)> {
    out.lines()
        .filter_map(|l| {
            let (name, size) = l.trim().split_once('|')?;
            let (w, h) = size.split_once('x')?;
            Some((name.to_string(), w.trim().parse().ok()?, h.trim().parse().ok()?))
        })
        .collect()
}

/// `xrandr --listmonitors`: the main monitor's name ("*"), else the one at 0,0
pub fn parse_xrandr_main(out: &str) -> Option<String> {
    // " 0: +*DP-2 2560/698x1440/393+0+0  DP-2"
    let rows: Vec<(bool, bool, String)> = out
        .lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            it.next()?.strip_suffix(':')?.parse::<u32>().ok()?;
            let flags = it.next()?;
            let geo = it.next()?;
            let name = it.last()?.to_string();
            Some((flags.contains('*'), geo.ends_with("+0+0"), name))
        })
        .collect();
    rows.iter().find(|r| r.0).or_else(|| rows.iter().find(|r| r.1)).map(|r| r.2.clone())
}

/// the list with the main monitor marked (`main` = xrandr's answer, when there is one)
pub fn mark_main(list: Vec<(String, u32, u32)>, main: Option<&str>) -> Vec<Mon> {
    let at = main.and_then(|m| list.iter().position(|x| x.0 == m)).unwrap_or(0);
    list.into_iter().enumerate().map(|(i, (name, w, h))| Mon { name, w, h, main: i == at }).collect()
}

/// what `-w` gets: the chosen monitor when it is connected, else the main one; None = no list (gpu-screen-recorder
/// missing or too old) - `screen` then, as before
pub fn target(chosen: &str, mons: &[Mon]) -> Option<String> {
    mons.iter()
        .find(|m| !chosen.is_empty() && m.name == chosen)
        .or_else(|| mons.iter().find(|m| m.main))
        .or_else(|| mons.first())
        .map(|m| m.name.clone())
}

/// the last list and when it came, if it's one to use again
#[cfg(target_os = "linux")]
static KNOWN: std::sync::Mutex<Option<(std::time::Instant, Vec<Mon>)>> = std::sync::Mutex::new(None);

/// Only a list that took the whole time is used again: the window asks right before the recorder's first start, and a gpu-screen-recorder
/// that hangs would hold that one up for the whole limit once more. One that came in time is asked for anew. Right after signing in it
/// can be empty or miss a monitor, and with that one the start would record the wrong screen (`-w screen`) for the whole session.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn worth_keeping(late: bool, list: &[Mon]) -> Option<(std::time::Instant, Vec<Mon>)> {
    late.then(|| (std::time::Instant::now(), list.to_vec()))
}

/// The monitors on this PC (empty in the Flatpak, or without gpu-screen-recorder). Asks gpu-screen-recorder, which can take up to
/// `gsrask::LIMIT`: never on the window's thread (monlist.rs asks for it).
pub fn list() -> Vec<Mon> {
    #[cfg(target_os = "linux")]
    {
        // one question at a time, so the second one knows whether the first ran out of time
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        if crate::linuxutil::portal_capture() {
            return vec![];
        }
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let fresh = KNOWN.lock().unwrap_or_else(|e| e.into_inner()).clone().filter(|k| k.0.elapsed().as_secs() < 60);
        if let Some((_, l)) = fresh {
            return l;
        }
        let l = ask_gsr();
        *KNOWN.lock().unwrap_or_else(|e| e.into_inner()) = worth_keeping(crate::gsrask::late(), &l);
        l
    }
    #[cfg(not(target_os = "linux"))]
    {
        vec![]
    }
}

#[cfg(target_os = "linux")]
fn ask_gsr() -> Vec<Mon> {
    use crate::gsrask::{ask, note_list, No, LIMIT};
    let said = ask("gpu-screen-recorder", &["--list-capture-options"], LIMIT);
    note_list(matches!(said, Err(No::Late)));
    let gsr = match said {
        Ok(s) if s.ok => parse_gsr(&s.out),
        Err(No::Late) => {
            // the X server's names are the same ones; on Wayland it stays at `-w screen`
            let x = if crate::linuxutil::x11_session() { x11_monitors().unwrap_or_default() } else { vec![] };
            crate::recorder::log_line(&format!("gsr: gpu-screen-recorder didn't say its monitors within {} s and was ended, the X server names {}", LIMIT.as_secs(), x.len()));
            return from_x11(x);
        }
        _ => vec![],
    };
    if gsr.is_empty() {
        return vec![];
    }
    // without xrandr (the Flatpak) the X server's own list says which one is the primary monitor
    let main = ask("xrandr", &["--listmonitors"], std::time::Duration::from_secs(5)).ok().filter(|s| s.ok).and_then(|s| parse_xrandr_main(&s.out))
        .or_else(|| x11_monitors().and_then(|l| l.into_iter().find(|m| m.primary).map(|m| m.name)));
    mark_main(gsr, main.as_deref())
}

/// the X server's monitors as gpu-screen-recorder would list them
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn from_x11(mons: Vec<XMon>) -> Vec<Mon> {
    let main = mons.iter().find(|m| m.primary).or_else(|| mons.iter().find(|m| m.x == 0 && m.y == 0)).map(|m| m.name.clone());
    mark_main(mons.into_iter().filter(|m| !m.name.is_empty()).map(|m| (m.name, m.w, m.h)).collect(), main.as_deref())
}

/// Is a monitor on? From the kernel's own list (/sys/class/drm, readable in the Flatpak too): Some(true) = one is plugged in, in use
/// and awake, Some(false) = not one of those listed is, None = nothing there to read (a virtual machine, an NVIDIA driver without
/// kernel mode setting, Windows). For telling "gpu-screen-recorder found no screen" on a PC whose monitor sleeps from one whose monitor
/// is on. ⚠ A driver that leaves the state at "On" gives Some(true) for a sleeping one, so no start should wait for this.
pub fn screen_on() -> Option<bool> {
    let read = |p: std::path::PathBuf| std::fs::read_to_string(p).ok().map(|s| s.trim().to_string());
    let list: Vec<[String; 3]> = std::fs::read_dir("/sys/class/drm").ok()?.flatten()
        .filter(|e| is_output(&e.file_name().to_string_lossy()))
        .filter_map(|e| Some([read(e.path().join("status"))?, read(e.path().join("enabled"))?, read(e.path().join("dpms"))?])).collect();
    lit(&list)
}

/// "card1-DP-2" is an output; "card1" is the graphics card, and a writeback output has no monitor
fn is_output(name: &str) -> bool {
    name.starts_with("card") && name.contains('-') && !name.contains("Writeback")
}

/// each output's status, enabled and dpms
fn lit(list: &[[String; 3]]) -> Option<bool> {
    (!list.is_empty()).then(|| list.iter().any(|o| o[0] == "connected" && o[1] == "enabled" && o[2] == "On"))
}

/// X11: the place on the screen (x, y, w, h) of the monitor picked in Settings (`chosen`, a name like "DP-2"), else
/// the main one - straight from the X server's monitor list (RandR): the Flatpak has no xrandr. For ffmpeg's X11 grab
/// (capture.rs), which otherwise takes every monitor as one picture.
#[cfg(target_os = "linux")]
pub fn x11_rect(chosen: &str) -> Option<(i32, i32, u32, u32)> {
    pick_rect(chosen, &x11_monitors()?)
}

/// the X server's monitor list (RandR); None = no X server / no RandR
#[cfg(target_os = "linux")]
fn x11_monitors() -> Option<Vec<XMon>> {
    use x11rb::connection::Connection as _;
    use x11rb::protocol::randr::ConnectionExt as _;
    use x11rb::protocol::xproto::ConnectionExt as _;
    let (c, screen) = x11rb::connect(None).ok()?;
    let root = c.setup().roots.get(screen)?.root;
    let mons = c.randr_get_monitors(root, true).ok()?.reply().ok()?.monitors;
    let list: Vec<XMon> = mons.iter().map(|m| XMon {
        name: c.get_atom_name(m.name).ok().and_then(|r| r.reply().ok()).map(|r| String::from_utf8_lossy(&r.name).into_owned()).unwrap_or_default(),
        primary: m.primary, x: m.x as i32, y: m.y as i32, w: m.width as u32, h: m.height as u32,
    }).collect();
    Some(list)
}

/// The window in front on X11 (16 Dec 2026): the Flatpak sees no other programs in /proc, but the X server still says
/// which window is active, its WM_CLASS (instance, class), its title and whether it fills a monitor.
#[cfg(target_os = "linux")]
pub struct XFront { pub instance: String, pub class: String, pub title: String, pub fullscreen: bool }

/// the window in front (None: no X server, or nothing active)
#[cfg(target_os = "linux")]
pub fn x11_front() -> Option<XFront> {
    x11_windows()?.into_iter().find(|w| w.1).map(|w| w.0)
}

/// Every window the window manager lists (_NET_CLIENT_LIST), each with "it's the one in front". A game stays found
/// while it's in the background (Echo's own settings in front, alt-tab), as /proc does outside the Flatpak.
#[cfg(target_os = "linux")]
pub fn x11_windows() -> Option<Vec<(XFront, bool)>> {
    use x11rb::connection::Connection as _;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};
    let (c, screen) = x11rb::connect(None).ok()?;
    let root = c.setup().roots.get(screen)?.root;
    let atom = |n: &str| c.intern_atom(false, n.as_bytes()).ok()?.reply().ok().map(|r| r.atom);
    let prop = |w: u32, a: u32, t: u32| c.get_property(false, w, a, t, 0, 4096).ok()?.reply().ok();
    let active = atom("_NET_ACTIVE_WINDOW").and_then(|a| prop(root, a, AtomEnum::WINDOW.into()))
        .and_then(|p| p.value32()?.next()).unwrap_or(0);
    let mut wins: Vec<u32> = atom("_NET_CLIENT_LIST").and_then(|a| prop(root, a, AtomEnum::WINDOW.into()))
        .and_then(|p| p.value32().map(|v| v.collect())).unwrap_or_default();
    if active != 0 && !wins.contains(&active) {
        wins.push(active);
    }
    let utf8 = atom("UTF8_STRING")?;
    let (name_atom, state_atom, fs_atom) = (atom("_NET_WM_NAME"), atom("_NET_WM_STATE"), atom("_NET_WM_STATE_FULLSCREEN"));
    let mons = x11_monitors().unwrap_or_default();
    let mut out = Vec::new();
    for win in wins {
        let cls = prop(win, AtomEnum::WM_CLASS.into(), AtomEnum::STRING.into()).map(|p| p.value).unwrap_or_default();
        let mut parts = cls.split(|b| *b == 0).map(|s| String::from_utf8_lossy(s).into_owned());
        let (instance, class) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
        let title = name_atom.and_then(|a| prop(win, a, utf8)).filter(|p| !p.value.is_empty())
            .or_else(|| prop(win, AtomEnum::WM_NAME.into(), AtomEnum::STRING.into()))
            .map(|p| String::from_utf8_lossy(&p.value).into_owned()).unwrap_or_default();
        // full screen: the window manager says so, or the window covers a whole monitor (games that skip the hint).
        // A maximised window also covers a monitor when no panel takes space; that is not fullscreen
        // (1 Jan 2027 on Windows: maximised Cursor on the second screen was written into games.json).
        let states: Vec<u32> = state_atom.and_then(|a| prop(win, a, AtomEnum::ATOM.into()))
            .and_then(|p| p.value32().map(|v| v.collect())).unwrap_or_default();
        let mut fullscreen = fs_atom.is_some_and(|a| states.contains(&a));
        let maximized = [atom("_NET_WM_STATE_MAXIMIZED_VERT"), atom("_NET_WM_STATE_MAXIMIZED_HORZ")]
            .into_iter().flatten().any(|a| states.contains(&a));
        if !fullscreen && !maximized {
            let g = c.get_geometry(win).ok().and_then(|r| r.reply().ok());
            let t = c.translate_coordinates(win, root, 0, 0).ok().and_then(|r| r.reply().ok());
            if let (Some(g), Some(t)) = (g, t) {
                fullscreen = mons.iter().any(|m| m.x == t.dst_x as i32 && m.y == t.dst_y as i32 && m.w == g.width as u32 && m.h == g.height as u32);
            }
        }
        out.push((XFront { instance, class, title, fullscreen }, win == active));
    }
    Some(out)
}

/// one monitor in the X server's list
pub struct XMon { pub name: String, pub primary: bool, pub x: i32, pub y: i32, pub w: u32, pub h: u32 }

/// the chosen monitor when it is connected, else the primary one, else the one at 0,0, else the first
pub fn pick_rect(chosen: &str, mons: &[XMon]) -> Option<(i32, i32, u32, u32)> {
    let m = mons.iter().find(|m| !chosen.is_empty() && m.name == chosen)
        .or_else(|| mons.iter().find(|m| m.primary))
        .or_else(|| mons.iter().find(|m| m.x == 0 && m.y == 0))
        .or(mons.first())?;
    (m.w > 0 && m.h > 0).then_some((m.x, m.y, m.w, m.h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_x11_grab_takes_the_chosen_else_the_primary_monitor() {
        let m = |name: &str, primary, x, w, h| XMon { name: name.into(), primary, x, y: 0, w, h };
        let two = [m("HDMI-1", false, 0, 1920, 1080), m("DP-2", true, 1920, 2560, 1440)];
        assert_eq!(pick_rect("", &two), Some((1920, 0, 2560, 1440)));
        assert_eq!(pick_rect("HDMI-1", &two), Some((0, 0, 1920, 1080)));
        assert_eq!(pick_rect("DP-9", &two), Some((1920, 0, 2560, 1440)), "a monitor that's gone: the primary one");
        assert_eq!(pick_rect("", &[m("DP-2", false, 1920, 2560, 1440), m("eDP-1", false, 0, 1920, 1080)]), Some((0, 0, 1920, 1080)));
        assert_eq!(pick_rect("", &[m("X", false, 0, 0, 0)]), None);
        assert_eq!(pick_rect("", &[]), None);
    }

    #[test]
    fn the_x_servers_names_stand_in_for_a_list_that_never_came() {
        let m = |name: &str, primary, x| XMon { name: name.into(), primary, x, y: 0, w: 1920, h: 1080 };
        let l = from_x11(vec![m("HDMI-1", false, 0), m("DP-2", true, 1920)]);
        assert_eq!((target("", &l), target("HDMI-1", &l)), (Some("DP-2".into()), Some("HDMI-1".into())));
        assert_eq!(target("", &from_x11(vec![m("DP-2", false, 1920), m("eDP-1", false, 0)])), Some("eDP-1".into()));
        assert_eq!(target("", &from_x11(vec![])), None, "`-w screen` then, as before");
    }

    #[test]
    fn a_list_that_came_in_time_is_asked_for_again() {
        let one = mark_main(vec![("DP-3".into(), 1920, 1080)], None);
        assert_eq!(worth_keeping(false, &[]), None, "no screen yet, right after signing in");
        assert_eq!(worth_keeping(false, &one), None, "the second monitor may still come");
        assert_eq!(worth_keeping(true, &one).unwrap().1, one, "it took the whole time: not twice");
    }

    #[test]
    fn a_monitor_counts_as_on_when_the_kernel_says_all_three() {
        let o = |status: &str, enabled: &str, dpms: &str| [status.to_string(), enabled.to_string(), dpms.to_string()];
        let (on, asleep, free) = (o("connected", "enabled", "On"), o("connected", "enabled", "Off"), o("disconnected", "disabled", "Off"));
        assert_eq!(lit(&[free.clone(), on.clone()]), Some(true));
        assert_eq!(lit(&[asleep.clone(), on]), Some(true), "one of two is enough");
        assert_eq!(lit(&[asleep, free]), Some(false));
        assert_eq!(lit(&[o("connected", "disabled", "On")]), Some(false), "plugged in, switched off in the desktop's settings");
        assert_eq!(lit(&[]), None);
        assert!(is_output("card1-DP-2") && is_output("card0-eDP-1"));
        assert!(!is_output("card1") && !is_output("renderD128") && !is_output("card1-Writeback-1"));
    }

    const GSR: &str = "DP-2|2560x1440\nDP-3|1920x1080\nregion\nportal\n";
    const XR: &str = "Monitors: 2\n 0: +*DP-2 2560/698x1440/393+0+0  DP-2\n 1: +DP-3 1920/598x1080/336+2560+210  DP-3\n";

    #[test]
    fn the_list_is_the_monitors_gsr_offers() {
        assert_eq!(parse_gsr(GSR), vec![("DP-2".into(), 2560, 1440), ("DP-3".into(), 1920, 1080)]);
        assert_eq!(parse_gsr("window\nfocused\nportal\n"), vec![]);
    }

    #[test]
    fn the_main_monitor_is_xrandrs_star_else_the_one_at_0_0() {
        assert_eq!(parse_xrandr_main(XR).as_deref(), Some("DP-2"));
        // main monitor on the right this time
        let right = "Monitors: 2\n 0: +HDMI-1 1920/598x1080/336+0+0  HDMI-1\n 1: +*DP-1 2560/698x1440/393+1920+0  DP-1\n";
        assert_eq!(parse_xrandr_main(right).as_deref(), Some("DP-1"));
        let nostar = "Monitors: 2\n 0: +DP-3 1920/598x1080/336+2560+0  DP-3\n 1: +DP-2 2560/698x1440/393+0+0  DP-2\n";
        assert_eq!(parse_xrandr_main(nostar).as_deref(), Some("DP-2"));
        assert_eq!(parse_xrandr_main(""), None);
    }

    /// 12 Dec 2026: "Main monitor" recorded DP-3 (gsr's `-w screen`); it is DP-2 now, and a picked one is kept
    #[test]
    fn main_monitor_records_the_main_one_and_a_picked_one_is_kept() {
        let mons = mark_main(parse_gsr(GSR), parse_xrandr_main(XR).as_deref());
        assert_eq!(mons.iter().filter(|m| m.main).map(|m| m.name.as_str()).collect::<Vec<_>>(), ["DP-2"]);
        assert_eq!(target("", &mons).as_deref(), Some("DP-2"));
        assert_eq!(target("DP-3", &mons).as_deref(), Some("DP-3"));
        // a monitor that isn't plugged in now: the main one
        assert_eq!(target("HDMI-1", &mons).as_deref(), Some("DP-2"));
        // no xrandr: the first in gsr's list
        assert_eq!(target("", &mark_main(parse_gsr(GSR), None)).as_deref(), Some("DP-2"));
        assert_eq!(target("", &[]), None);
    }
}
