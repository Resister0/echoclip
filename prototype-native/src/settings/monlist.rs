//! Settings > Quality > Monitor. Windows answers at once. On Linux the list is gpu-screen-recorder's own, and it can take up to 30 seconds
//! or never come: on a Debian PC the program hung (22 Dec 2026), and Echo's window asked it before it opened. So it's asked on a thread
//! there, and the page fills in when the answer comes. Until then it has "Main monitor" and the one that was picked, by its plain name.

use crate::settings::Store;
use std::cell::RefCell;
use std::rc::Rc;

/// `redraw` draws the Settings page again. Once, on the window's thread, before the page is drawn the first time.
#[cfg(not(target_os = "linux"))]
pub fn fill(store: &Rc<RefCell<Store>>, _redraw: impl Fn() + 'static) {
    store.borrow_mut().monitors = crate::settings::monitors();
}

#[cfg(target_os = "linux")]
pub fn fill(store: &Rc<RefCell<Store>>, redraw: impl Fn() + 'static) {
    let store = store.clone();
    crate::lib_net::bg(echo_core::linuxmon::list, move |mons| {
        let list = rows(mons);
        let shown = {
            let mut st = store.borrow_mut();
            let new = st.monitors != list;
            st.monitors = list;
            new && (st.sec == "quality" || !st.query.is_empty())
        };
        if shown {
            redraw();
        }
    });
}

/// The setting's choices: the main monitor, the list, and the `picked` one when it isn't in there. "(not connected)" only next to others
/// that are: an empty list says nothing about it (no answer yet, or none at all).
pub fn choices(list: &[(String, String)], picked: &str) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Main monitor".to_string())];
    v.extend_from_slice(list);
    if !v.iter().any(|m| m.0 == picked) {
        v.push((picked.into(), if list.is_empty() { picked.into() } else { format!("{picked} (not connected)") }));
    }
    v
}

/// The choices for the second monitor: off, and every one but the monitor Echo records already (`first`, "" = the main one)
pub fn second(list: &[(String, String)], first: &str, picked: &str) -> Vec<(String, String)> {
    let recorded = list.iter().find(|m| m.0 == first).or_else(|| list.iter().find(|m| m.1.contains(" · main")));
    let mut v = vec![(String::new(), "Off".to_string())];
    v.extend(list.iter().filter(|m| recorded.is_none_or(|r| r.0 != m.0)).cloned());
    match list.iter().find(|m| m.0 == picked) {
        _ if v.iter().any(|m| m.0 == picked) => {}
        Some(m) => v.push((picked.into(), format!("{} (already recorded)", m.1))),
        None => v.push((picked.into(), if list.is_empty() { picked.into() } else { format!("{picked} (not connected)") })),
    }
    v
}

/// (name, "Monitor 1 · 2560×1440 · main"), as on Windows
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn rows(mons: Vec<echo_core::linuxmon::Mon>) -> Vec<(String, String)> {
    mons.into_iter()
        .enumerate()
        .map(|(i, m)| (m.name, format!("Monitor {} · {}×{}{}", i + 1, m.w, m.h, if m.main { " · main" } else { "" })))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picked_monitor_is_called_gone_only_when_others_are_there() {
        let two = [("DP-2".to_string(), "Monitor 1".to_string()), ("DP-3".to_string(), "Monitor 2".to_string())];
        let last = |list: &[(String, String)], picked: &str| choices(list, picked).pop().unwrap().1;
        assert_eq!(last(&[], "DP-2"), "DP-2", "no answer yet");
        assert_eq!(last(&two, "HDMI-1"), "HDMI-1 (not connected)");
        assert_eq!((choices(&two, "DP-3").len(), choices(&two, "").len(), choices(&[], "").len()), (3, 3, 1));
    }

    #[test]
    fn the_second_monitor_is_never_the_recorded_one() {
        let two = [("DP-2".to_string(), "Monitor 1 · 2560×1440 · main".to_string()), ("DP-3".to_string(), "Monitor 2 · 1920×1080".to_string())];
        let ids = |list: &[(String, String)], first: &str, picked: &str| second(list, first, picked).into_iter().map(|m| m.0).collect::<Vec<_>>();
        assert_eq!(ids(&two, "", ""), ["", "DP-3"]);
        assert_eq!(ids(&two, "DP-3", ""), ["", "DP-2"]);
        assert_eq!(ids(&two, "HDMI-1", ""), ["", "DP-3"], "the main one is recorded while that one is away");
        // a pick that does nothing right now stays, and says why
        assert_eq!(second(&two, "DP-3", "DP-3").pop().unwrap().1, "Monitor 2 · 1920×1080 (already recorded)");
        assert_eq!(second(&two, "", "HDMI-1").pop().unwrap().1, "HDMI-1 (not connected)");
        // one monitor: only "Off", so there is no row
        assert_eq!((ids(&two[..1], "", "").len(), ids(&[], "", "").len(), ids(&[], "", "DP-3").len()), (1, 1, 2));
    }

    #[test]
    fn the_rows_name_the_main_one() {
        let m = |name: &str, w, h, main| echo_core::linuxmon::Mon { name: name.into(), w, h, main };
        let r = rows(vec![m("DP-2", 2560, 1440, true), m("DP-3", 1920, 1080, false)]);
        assert_eq!(r[0], ("DP-2".into(), "Monitor 1 · 2560×1440 · main".into()));
        assert_eq!(r[1], ("DP-3".into(), "Monitor 2 · 1920×1080".into()));
        assert!(rows(vec![]).is_empty());
    }
}
