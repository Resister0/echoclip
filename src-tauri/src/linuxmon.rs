//! Linux: which monitor gpu-screen-recorder records. Echo used to pass `-w screen`, which records the first monitor
//! gpu-screen-recorder finds - on a PC with two (KDE Wayland, Dec 2026: DP-2 2560x1440 main, DP-3 1920x1080) that was
//! the second one, for weeks, and Settings > Quality > Monitor listed nothing on Linux to pick another.
//! Now the list is gpu-screen-recorder's own (`--list-capture-options`: "DP-2|2560x1440" lines) and Echo always names
//! the monitor: the one picked in Settings, else the desktop's main monitor (xrandr's "*", which KDE and GNOME set for
//! their Xwayland too), else the one at 0,0, else the first in the list. The Flatpak records through the screen-share
//! portal, where the desktop's own dialog picks the screen: no list there. Tests run everywhere.

use std::process::Command;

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

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let o = Command::new(cmd).args(args).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// the monitors on this PC (empty in the Flatpak, or without gpu-screen-recorder)
pub fn list() -> Vec<Mon> {
    #[cfg(target_os = "linux")]
    if crate::linuxutil::portal_capture() {
        return vec![];
    }
    let gsr = run("gpu-screen-recorder", &["--list-capture-options"]).map(|o| parse_gsr(&o)).unwrap_or_default();
    if gsr.is_empty() {
        return vec![];
    }
    let main = run("xrandr", &["--listmonitors"]).and_then(|o| parse_xrandr_main(&o));
    mark_main(gsr, main.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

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
