//! Linux: can this desktop hand a Flatpak app the screen? The sandbox records only through the desktop's ScreenCast
//! portal. Cinnamon, MATE and Xfce don't have one (Linux Mint 22.3, 14 Dec 2026), so Echo's Flatpak can't record there
//! and says so, and nobody on such a desktop is sent to the Flatpak.

use std::time::Duration;

/// Some(false) only when the portal answered that it has no ScreenCast. No portal, a timeout or any other error = None:
/// recording is tried as always then.
pub fn offered() -> Option<bool> {
    let c = dbus::blocking::Connection::new_session().ok()?;
    let p = c.with_proxy("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", Duration::from_secs(5));
    let r: Result<(dbus::arg::Variant<u32>,), _> =
        p.method_call("org.freedesktop.DBus.Properties", "Get", ("org.freedesktop.portal.ScreenCast", "version"));
    answer(r.map(|_| ()).map_err(|e| e.to_string()))
}

fn answer(r: Result<(), String>) -> Option<bool> {
    match r {
        Ok(()) => Some(true),
        Err(e) if e.contains("No such interface") => Some(false),
        Err(_) => None,
    }
}

/// The Flatpak on such a desktop: the whole reason, for the status card and the log.
pub const NO_FLATPAK: &str = "Recorder failed to start: this desktop doesn't let Flatpak apps record the screen (Cinnamon, MATE and Xfce don't have it) - use Echo's AppImage instead (echoclip.link/linux)";

/// gpu-screen-recorder is missing: the Flatpak has it inside, where it can record.
pub fn recorder_missing(immutable: bool, offered: Option<bool>) -> &'static str {
    match (immutable, offered) {
        (_, Some(false)) => "Recorder failed to start: gpu-screen-recorder isn't installed - install it, then restart Echo (echoclip.link/linux says how). Echo's Flatpak can't record on this desktop",
        // Bazzite / Silverblue / SteamOS don't install programs like other distros (8 Dec 2026)
        (true, _) => "Recorder failed to start: gpu-screen-recorder isn't on this PC, and this system doesn't install programs the usual way - use Echo's Flatpak instead, it has it built in (echoclip.link/download)",
        // "from your software store" sent an Ubuntu player looking for something Ubuntu doesn't have (8 Dec 2026)
        (false, _) => "Recorder failed to start: gpu-screen-recorder isn't installed - the easiest fix is Echo's Flatpak, it has it built in (echoclip.link/download). Or install gpu-screen-recorder yourself, then restart Echo",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_missing_interface_means_no_screen() {
        assert_eq!(answer(Ok(())), Some(true));
        assert_eq!(answer(Err("No such interface “org.freedesktop.portal.ScreenCast”".into())), Some(false));
        assert_eq!(answer(Err("Did not receive a reply. Possible causes include: the remote application did not send a reply".into())), None);
        assert_eq!(answer(Err("The name org.freedesktop.portal.Desktop was not provided by any .service files".into())), None);
    }

    #[test]
    fn the_flatpak_is_only_suggested_where_it_records() {
        for immutable in [true, false] {
            assert!(recorder_missing(immutable, Some(false)).contains("can't record on this desktop"));
            for o in [Some(true), None] {
                assert!(recorder_missing(immutable, o).contains("use Echo's Flatpak") || recorder_missing(immutable, o).contains("fix is Echo's Flatpak"));
            }
        }
    }
}
