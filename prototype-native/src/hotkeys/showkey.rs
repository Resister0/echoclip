//! 2.0.2: the Show / hide Echo hotkey (Settings > Hotkeys, `show_key`, off by default).
//! One key toggles: Echo hidden in the tray / minimized / behind other windows -> shown, raised and focused;
//! Echo already in front -> back to the tray (like the window's close button with "close to tray").
//! "In front" (Windows) = Echo has the keyboard OR nothing covers its window (13 Nov 2026, see state()).
//! - showing goes through rec_core::show_window (the tray's Open does the same), so the low-memory tray mode
//!   comes back the same way (main.rs's tick resumes the library once the window is visible)
//! - shown with no clip / editor open: Echo opens on Home, which shows the newest clip big
//! - Windows: SetForegroundWindow only works for the foreground process; when it didn't take, the
//!   attach-thread-input trick (once, small)
//! - Linux X11: winit's focus_window (_NET_ACTIVE_WINDOW)
//! - Linux Wayland: xdg_activation_v1 on the window's own wl_display. KWin's focus stealing prevention only
//!   lets a window come forward with a valid token: the KDE shortcut portal sends one with the key press
//!   (hotkey_linux.rs activation_token(), newer portals only). Without one (evdev keys, older portal) Echo asks
//!   for its own token; KWin usually turns that down and only flashes Echo's taskbar entry - a window that was
//!   hidden in the tray still opens (a new window), but may open behind the game.
use crate::AppWindow;
use slint::ComponentHandle;

/// hotkey id (beyond seconds, next to rec_core's BOOKMARK / SESSION / MIC_MUTE)
pub const SHOW: u32 = u32::MAX - 3;

/// The key was pressed (hotkey thread): toggle on the UI thread.
pub fn pressed() {
    #[cfg(target_os = "linux")]
    let tok = echo_core::hotkey::activation_token();
    #[cfg(not(target_os = "linux"))]
    let tok: Option<String> = None;
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(a) = crate::UI.with(|u| u.borrow().as_ref().and_then(|w| w.upgrade())) {
            toggle(&a, tok);
        }
    });
}

/// What the key does now (pure, for the tests): true = hide, false = show.
/// `has_keys` = Echo (or one of its own windows) has the keyboard; `on_top` = Echo's window is what you see
/// in the middle of it (nothing else covers it).
fn wants_hide(visible: bool, minimized: bool, has_keys: bool, on_top: bool) -> bool {
    visible && !minimized && (has_keys || on_top)
}

fn toggle(a: &AppWindow, tok: Option<String>) {
    let (visible, minimized, has_keys, on_top) = state(a);
    let hide_it = wants_hide(visible, minimized, has_keys, on_top);
    echo_core::recorder::log_line(&format!(
        "show key: visible {visible}, minimized {minimized}, keyboard {has_keys}, on top {on_top} -> {}",
        if hide_it { "hide" } else { "show" }
    ));
    if hide_it {
        hide(a);
    } else {
        show(a, tok);
    }
}

/// (visible, minimized, has the keyboard, on top). 13 Nov 2026 (2.0.8 report "it only shows, never hides"): the
/// key used to hide only when Echo's window was THE foreground window. Since every opening is maximized (d019451)
/// Echo can sit maximized over a game without Windows giving it the keyboard (Windows' foreground lock: the game
/// keeps it), so the key took "behind the game -> show" every time. Now Windows' own state decides: visible +
/// not minimized + (Echo has the keyboard, or nothing covers the middle of Echo's window).
#[cfg(windows)]
fn state(a: &AppWindow) -> (bool, bool, bool, bool) {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetAncestor, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, WindowFromPoint, GA_ROOT, GA_ROOTOWNER,
    };
    // never made yet (started into the tray): hidden
    let Some(h) = hwnd(a) else { return (false, false, false, false) };
    // SAFETY: window calls on Slint's own window handle; they only read its state.
    unsafe {
        let visible = a.window().is_visible() && IsWindowVisible(h) != 0;
        let minimized = IsIconic(h) != 0;
        let fg = GetForegroundWindow();
        let has_keys = !fg.is_null() && {
            let mut pid = 0u32;
            GetWindowThreadProcessId(fg, &mut pid);
            // Echo's window, or one of Echo's own (popup, menu, video window)
            GetAncestor(fg, GA_ROOTOWNER) == h || pid == GetCurrentProcessId()
        };
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        let on_top = GetWindowRect(h, &mut r) != 0 && r.right > r.left && r.bottom > r.top && {
            // click-through overlays (Discord, Steam, Echo's own popups) aren't hit; a game in front is
            let w = WindowFromPoint(POINT { x: r.left + (r.right - r.left) / 2, y: r.top + (r.bottom - r.top) / 2 });
            !w.is_null() && GetAncestor(w, GA_ROOT) == h
        };
        (visible, minimized, has_keys, on_top)
    }
}

/// Nothing of Echo's window can be seen: other windows lie over all of it, a game in fullscreen for example. Echo on a second screen while
/// something else has the keyboard isn't covered, and neither is one that shows at a side by more than a tenth.
#[cfg(windows)]
pub fn covered(a: &AppWindow) -> bool {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, GetWindowThreadProcessId, WindowFromPoint};
    let Some(h) = hwnd(a) else { return false };
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: window calls that only read; a window that is gone answers 0 or null.
    unsafe {
        if GetWindowRect(h, &mut r) == 0 {
            return false;
        }
        !spots((r.left, r.top, r.right, r.bottom)).into_iter().any(|(x, y)| {
            let mut pid = 0u32;
            // click-through overlays aren't hit
            GetWindowThreadProcessId(WindowFromPoint(POINT { x, y }), &mut pid);
            pid == std::process::id()
        })
    }
}
/// Linux doesn't say what lies over a window
#[cfg(not(windows))]
pub fn covered(_: &AppWindow) -> bool {
    false
}

/// 25 places all over a window (left, top, right, bottom)
#[cfg(any(windows, test))]
fn spots((l, t, r, b): (i32, i32, i32, i32)) -> Vec<(i32, i32)> {
    let at = |from: i32, to: i32, n: i32| from + (to - from) * (2 * n + 1) / 10;
    (0..25).map(|n| (at(l, r, n % 5), at(t, b, n / 5))).collect()
}

/// Linux: Echo's window has the keyboard (Wayland gives no z-order to check)
#[cfg(not(windows))]
fn state(a: &AppWindow) -> (bool, bool, bool, bool) {
    use slint::winit_030::WinitWindowAccessor;
    let w = a.window();
    let has_keys = w.with_winit_window(|w| w.has_focus()).unwrap_or(false);
    (w.is_visible(), w.is_minimized(), has_keys, false)
}

fn hide(a: &AppWindow) {
    if crate::tray::exists() {
        // the close button's tray path (rec_core::close_requested), without its "quit when close to tray is off":
        // a hotkey never quits Echo
        crate::rec_core::hide_hook(a);
        let _ = a.hide();
    } else {
        // no tray icon to come back from (GNOME without the AppIndicator extension): minimize instead
        a.window().set_minimized(true);
    }
}

fn show(a: &AppWindow, tok: Option<String>) {
    let busy = a.get_player_open() || a.global::<crate::Ed>().get_open();
    crate::rec_core::show_window(a);
    if a.window().is_minimized() {
        a.window().set_minimized(false);
    }
    if !busy {
        a.invoke_page("Home".into()); // Home = the newest clip, big (main.rs's on_page fills it)
    }
    raise(a, tok);
}

/// Linux: a second launch / the tray's Open (rec_core Ev::Show) raise the window like the key does - with the launch's
/// activation token on Wayland, and out of minimized (16 Dec 2026, bug hunt A14: the token was dropped)
#[cfg(target_os = "linux")]
pub fn bring_up(a: &AppWindow) {
    crate::rec_core::show_window(a);
    if a.window().is_minimized() {
        a.window().set_minimized(false);
    }
    raise(a, echo_core::linuxutil::show_token());
}

/// Windows / others: as before (show_window brings it forward)
#[cfg(not(target_os = "linux"))]
pub fn bring_up(a: &AppWindow) {
    crate::rec_core::show_window(a);
}

#[cfg(windows)]
fn hwnd(a: &AppWindow) -> Option<windows_sys::Win32::Foundation::HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let h = a.window().window_handle();
    let h = h.window_handle().ok()?;
    match h.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get() as windows_sys::Win32::Foundation::HWND),
        _ => None,
    }
}

/// show_window already called SetForegroundWindow; Windows ignores it when another app (the game) is in front
/// and Echo didn't get the last input. Then: join the front window's input queue for a moment and try again.
#[cfg(windows)]
fn raise(a: &AppWindow, _tok: Option<String>) {
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging::{BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow};
    let Some(h) = hwnd(a) else { return };
    // SAFETY: focus calls on Slint's own window handle; a refused one changes nothing.
    unsafe {
        let fg = GetForegroundWindow();
        if fg == h {
            return;
        }
        let them = GetWindowThreadProcessId(fg, std::ptr::null_mut());
        let me = GetCurrentThreadId();
        let joined = them != 0 && them != me && AttachThreadInput(me, them, 1) != 0;
        BringWindowToTop(h);
        SetForegroundWindow(h);
        if joined {
            AttachThreadInput(me, them, 0);
        }
        if GetForegroundWindow() != h {
            echo_core::recorder::log_line("show key: Windows kept another window in front (Echo's taskbar button flashes)");
        }
    }
}

#[cfg(target_os = "linux")]
fn raise(a: &AppWindow, tok: Option<String>) {
    use slint::winit_030::WinitWindowAccessor;
    // X11: _NET_ACTIVE_WINDOW (on Wayland winit does nothing here)
    a.window().with_winit_window(|w| w.focus_window());
    // a window that was hidden in the tray is made again on show: give it a moment to be on screen
    let wk = a.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(150), move || {
        if let Some(a) = wk.upgrade() {
            match wl::activate(&a, tok) {
                Ok(how) => echo_core::recorder::log_line(&format!("show key: window raised ({how})")),
                Err(e) => echo_core::recorder::log_line(&format!("show key: couldn't raise the window: {e}")),
            }
        }
    });
}

#[cfg(not(any(windows, target_os = "linux")))]
fn raise(_: &AppWindow, _: Option<String>) {}

/// Wayland: xdg_activation_v1.activate(token, Echo's surface), on winit's own connection (like wl_dnd.rs).
#[cfg(target_os = "linux")]
pub use wl::token_for_other;
#[cfg(target_os = "linux")]
mod wl {
    use crate::AppWindow;
    use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
    use slint::ComponentHandle;
    use wayland_client::globals::{registry_queue_init, GlobalListContents};
    use wayland_client::protocol::{wl_registry, wl_surface::WlSurface};
    use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
    use wayland_protocols::xdg::activation::v1::client::xdg_activation_token_v1::{self, XdgActivationTokenV1};
    use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;

    #[derive(Default)]
    struct St {
        token: Option<String>,
    }

    /// 21 Dec 2026: a token for another program Echo starts (the browser for a link), so KWin lets its window come
    /// forward: without one the share page opened behind Echo. KWin grants it while Echo's window is in front, which it
    /// is when a button in it was clicked. None on X11 or when the compositor says no.
    pub fn token_for_other(a: &AppWindow) -> Option<String> {
        let wh = a.window().window_handle();
        let dh = wh.display_handle().ok()?;
        let RawDisplayHandle::Wayland(d) = dh.as_raw() else { return None };
        let h = wh.window_handle().ok()?;
        let RawWindowHandle::Wayland(w) = h.as_raw() else { return None };
        // SAFETY: winit's live Wayland display; from_foreign_display borrows it and never closes it.
        let backend = unsafe { wayland_backend::client::Backend::from_foreign_display(d.display.as_ptr() as *mut _) };
        let conn = Connection::from_backend(backend);
        // SAFETY: winit's live surface of this window, which stays open while the connection uses it.
        let sid = unsafe { wayland_backend::client::ObjectId::from_ptr(WlSurface::interface(), w.surface.as_ptr() as *mut _) }.ok()?;
        let surface = WlSurface::from_id(&conn, sid).ok()?;
        let (globals, mut q) = registry_queue_init::<St>(&conn).ok()?;
        let qh = q.handle();
        let act: XdgActivationV1 = globals.bind(&qh, 1..=1, ()).ok()?;
        let mut st = St::default();
        let t = act.get_activation_token(&qh, ());
        t.set_surface(&surface);
        t.set_app_id("echo".into());
        t.commit();
        for _ in 0..10 {
            if st.token.is_some() || q.roundtrip(&mut st).is_err() {
                break;
            }
        }
        t.destroy();
        act.destroy();
        let _ = conn.flush();
        st.token
    }

    /// Ok("portal token" / "own token" / "X11"), or why not
    pub fn activate(a: &AppWindow, tok: Option<String>) -> Result<&'static str, String> {
        let wh = a.window().window_handle();
        let dh = wh.display_handle().map_err(|e| e.to_string())?;
        let RawDisplayHandle::Wayland(d) = dh.as_raw() else { return Ok("X11") };
        let h = wh.window_handle().map_err(|e| e.to_string())?;
        let RawWindowHandle::Wayland(w) = h.as_raw() else { return Err("no Wayland surface".into()) };
        // SAFETY: winit's wl_display + the window's wl_surface, both alive while the window is shown; "guest"
        // backend: it never closes the display, and the surface proxy is only used right here
        // SAFETY: winit's live Wayland display; from_foreign_display borrows it and never closes it.
        let backend = unsafe { wayland_backend::client::Backend::from_foreign_display(d.display.as_ptr() as *mut _) };
        let conn = Connection::from_backend(backend);
        // SAFETY: winit's live surface of this window, which stays open while the connection uses it.
        let sid = unsafe { wayland_backend::client::ObjectId::from_ptr(WlSurface::interface(), w.surface.as_ptr() as *mut _) }
            .map_err(|e| format!("surface: {e:?}"))?;
        let surface = WlSurface::from_id(&conn, sid).map_err(|e| format!("surface: {e:?}"))?;
        let (globals, mut q) = registry_queue_init::<St>(&conn).map_err(|e| e.to_string())?;
        let qh = q.handle();
        let act: XdgActivationV1 = globals.bind(&qh, 1..=1, ()).map_err(|e| format!("no xdg_activation_v1: {e}"))?;
        let mut st = St::default();
        let (token, how) = match tok {
            Some(t) => (t, "portal token"),
            None => {
                // our own token: KWin only grants it to the window in front, else it flashes the taskbar entry
                let t = act.get_activation_token(&qh, ());
                t.set_surface(&surface);
                t.set_app_id("echo".into());
                t.commit();
                for _ in 0..10 {
                    if st.token.is_some() {
                        break;
                    }
                    q.roundtrip(&mut st).map_err(|e| e.to_string())?;
                }
                t.destroy();
                (st.token.take().ok_or("no token from the compositor")?, "own token")
            }
        };
        act.activate(token, &surface);
        act.destroy();
        conn.flush().map_err(|e| e.to_string())?;
        Ok(how)
    }

    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for St {
        fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
    }
    impl Dispatch<XdgActivationV1, ()> for St {
        fn event(_: &mut Self, _: &XdgActivationV1, _: <XdgActivationV1 as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    }
    impl Dispatch<XdgActivationTokenV1, ()> for St {
        fn event(st: &mut Self, _: &XdgActivationTokenV1, ev: xdg_activation_token_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
            if let xdg_activation_token_v1::Event::Done { token } = ev {
                st.token = Some(token);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strip_of_echo_that_shows_is_found() {
        // Echo from 100, 100 to 1100, 700: a window that leaves its right fifth free, or its lowest one, doesn't cover it
        let s = spots((100, 100, 1100, 700));
        assert_eq!(s.len(), 25);
        assert!(s.iter().all(|&(x, y)| (100..1100).contains(&x) && (100..700).contains(&y)), "{s:?}");
        assert!(s.iter().any(|p| p.0 >= 900) && s.iter().any(|p| p.1 >= 580), "{s:?}");
        // a second screen left of the first one has places below 0
        assert_eq!(spots((-1920, 0, 0, 1080))[0], (-1728, 108));
    }

    #[test]
    fn toggles() {
        assert!(wants_hide(true, false, true, true)); // in front with the keyboard -> tray
        assert!(!wants_hide(false, false, false, false)); // in the tray -> show
        assert!(!wants_hide(true, true, false, false)); // minimized -> show
        assert!(!wants_hide(true, false, false, false)); // behind the game -> show
    }

    #[test]
    fn hides_when_seen_without_keyboard() {
        // 13 Nov 2026: maximized over the game, the game kept the keyboard -> still hides (was: show, every time)
        assert!(wants_hide(true, false, false, true));
        // has the keyboard but something small covers the middle (a dialog of Echo's own counts as Echo) -> hides
        assert!(wants_hide(true, false, true, false));
        // hidden in the tray: Windows' stale "on top" / keyboard never makes it hide
        assert!(!wants_hide(false, false, true, true));
        // minimized wins
        assert!(!wants_hide(true, true, true, true));
    }

    #[test]
    fn id_is_free() {
        // the other ids beyond seconds (rec_core BOOKMARK / SESSION / MIC_MUTE) and real clip lengths
        assert!(![u32::MAX, u32::MAX - 1, u32::MAX - 2].contains(&SHOW));
        const { assert!(SHOW > 100_000) };
    }
}
