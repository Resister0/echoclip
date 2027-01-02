//! Windows keeps its own copy of every program's icon. After the update that brought the fox the taskbar button still showed the old logo,
//! while the window beside it had the new one (a tester's PC, 27 Dec 2026): Echo's file was exchanged and nobody told Windows. So the first
//! start with a new picture says it, once: for Echo's file, for its shortcuts, and that the kept icons are to be read again.
//! KDE does the same: the taskbar and Alt+Tab keep a picture by its name until the next login, also when its file is new or gone. They read
//! all icons again on the signal KDE's own settings send for another icon theme.
use std::path::{Path, PathBuf};

/// goes up with every new picture in the program file; the picture's name is what is written down
const PICTURE: &str = "icon_told_fox";

/// Echo's own shortcuts: Start menu, desktop, pinned to the taskbar. `there` = is the file there?
fn shortcuts(roaming: &Path, home: &Path, there: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    [
        roaming.join("Microsoft/Windows/Start Menu/Programs/Echo.lnk"),
        roaming.join("Microsoft/Internet Explorer/Quick Launch/User Pinned/TaskBar/Echo.lnk"),
        home.join("Desktop/Echo.lnk"),
    ]
    .into_iter()
    .filter(|f| there(f))
    .collect()
}

/// a moment after the start, on a worker
pub fn tell() {
    #[cfg(target_os = "linux")]
    kde();
    if !cfg!(windows) || !crate::lib_fx::once(PICTURE) {
        return;
    }
    let dir = |k: &str| PathBuf::from(std::env::var_os(k).unwrap_or_default());
    let mut files = shortcuts(&dir("APPDATA"), &dir("USERPROFILE"), Path::is_file);
    files.extend(std::env::current_exe());
    #[cfg(windows)]
    windows(&files);
    crate::lib_net::log_line(&format!("icon: Windows was told about Echo's new picture ({} files)", files.len()));
}

/// "read your icons again", to every KDE program of this desktop
#[cfg(target_os = "linux")]
fn icons_changed() -> Result<dbus::Message, String> {
    Ok(dbus::Message::new_signal("/KIconLoader", "org.kde.KIconLoader", "iconChanged")?.append1(0i32))
}

/// Not from the Flatpak: it may not talk to the desktop's programs, and its picture comes with Flatpak's own update
#[cfg(target_os = "linux")]
fn kde() {
    use dbus::channel::Sender;
    let here = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').any(|x| x == "KDE"));
    if !here || echo_core::linuxutil::in_flatpak() || !crate::lib_fx::once(PICTURE) {
        return;
    }
    let sent = dbus::blocking::Connection::new_session().map_err(|e| e.to_string()).and_then(|c| {
        c.send(icons_changed()?).map_err(|()| "not sent".to_string())?;
        c.channel().flush();
        Ok(())
    });
    crate::lib_net::log_line(&format!("icon: KDE was told about Echo's new picture{}", sent.err().map(|e| format!(", without luck: {e}")).unwrap_or_default()));
}

#[cfg(windows)]
fn windows(files: &[PathBuf]) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNE_UPDATEITEM, SHCNF_IDLIST, SHCNF_PATHW};
    for f in files {
        // Windows takes no "/" in these paths
        let path: Vec<u16> = f.as_os_str().encode_wide().map(|c| if c == u16::from(b'/') { u16::from(b'\\') } else { c }).chain(Some(0)).collect();
        // SAFETY: the path ends in a zero and lives until the call is back.
        unsafe { SHChangeNotify(SHCNE_UPDATEITEM as i32, SHCNF_PATHW, path.as_ptr().cast(), std::ptr::null()) };
    }
    // SAFETY: this message takes no paths.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null()) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_shortcuts_that_are_there_are_named() {
        let (r, h) = (Path::new("r"), Path::new("h"));
        assert_eq!(shortcuts(r, h, |_| true).len(), 3);
        assert_eq!(shortcuts(r, h, |f| f.starts_with("h")), [h.join("Desktop/Echo.lnk")]);
        assert!(shortcuts(r, h, |_| false).is_empty());
    }

    /// word for word what KDE listens for: with another path or without the number nothing happens, and nobody says so
    #[cfg(target_os = "linux")]
    #[test]
    fn kde_understands_the_signal() {
        let m = icons_changed().unwrap();
        assert_eq!((m.path().unwrap().to_string(), m.interface().unwrap().to_string(), m.member().unwrap().to_string()), ("/KIconLoader".into(), "org.kde.KIconLoader".into(), "iconChanged".into()));
        assert_eq!(m.get1::<i32>(), Some(0));
    }

    /// the program file's icon is a new one: PICTURE needs a new name, or everybody's taskbar keeps the old one
    #[test]
    fn a_new_picture_gets_a_new_name() {
        let ico = include_bytes!("../../echo.ico");
        assert_eq!((PICTURE, ico.len()), ("icon_told_fox", ICO));
    }
    const ICO: usize = 79313;
}
