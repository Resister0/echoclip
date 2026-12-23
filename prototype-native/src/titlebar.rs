//! Echo's own title bar (title bar + header in one 52 px row). No Windows frame:
//! empty bar space drags the window (native move = Windows snap / Aero shake still work), double-click maximizes,
//! own minimize / maximize / close (close = rec_core's close-to-tray rule), 5 px invisible edges resize.
//! ECHO_NATIVE_FRAME=1 brings the normal frame back (fallback if something misbehaves on a PC).
use crate::AppWindow;
use slint::winit_030::{winit, WinitWindowAccessor};
use slint::ComponentHandle;

/// what a fullscreen window covers here
pub fn screen_size(a: &crate::AppWindow) -> Option<(u32, u32)> {
    use slint::winit_030::WinitWindowAccessor;
    a.window().with_winit_window(|w| w.current_monitor().map(|m| (m.size().width, m.size().height + fs_extra()))).flatten()
}

/// Windows: a frameless window keeps its invisible 8 px resize border, so MAXIMIZED it hangs 8 px past every screen
/// edge (the bottom 8 px under the taskbar, the bar's top cut). Standard fix: while maximized, WM_NCCALCSIZE makes the
/// client area exactly the monitor's work area (the overhang becomes non-client, off screen). Subclass = runs before
/// winit's own window procedure; everything else is passed on unchanged.
/// how much taller than the monitor the player's fullscreen window is (see the window procedure below)
pub fn fs_extra() -> u32 {
    u32::from(cfg!(windows) && std::env::var("ECHO_FS_EXACT").is_err())
}

/// The player went to fullscreen or back: the window's next sizes go into the log for a second. On a maximized window it
/// happened in two steps you could see, everywhere but the taskbar first (Nov 2026).
#[cfg(windows)]
static FS_AT: std::sync::Mutex<Option<(std::time::Instant, bool, u32)>> = std::sync::Mutex::new(None);
pub fn fs_toggled(_on: bool) {
    #[cfg(windows)]
    if let Ok(mut f) = FS_AT.lock() {
        *f = Some((std::time::Instant::now(), _on, 0));
    }
}
#[cfg(windows)]
fn fs_size(w: u32, h: u32, zoomed: bool, sizable: bool) {
    let Ok(mut f) = FS_AT.try_lock() else { return };
    if let Some((t, on, n)) = f.as_mut().filter(|f| f.0.elapsed().as_millis() < 1000 && f.2 < 6) {
        *n += 1;
        echo_core::recorder::log_line(&format!("window: fullscreen {} +{} ms, inside {w}x{h}, zoomed {zoomed}, resizable {sizable}", if *on { "in" } else { "out" }, t.elapsed().as_millis()));
    }
}

impl crate::Player {
    /// Windows, right after the window got its fullscreen size: the video goes to its final size here too. My next frame would
    /// place it, but that comes a moment later, and Windows shows the big window with the small picture until then.
    /// ECHO_FS_LATE=1 = with the next frame, as before.
    pub fn fill_screen(&self, _size: (u32, u32), _editor: bool) {
        #[cfg(windows)]
        if let Some(vw) = self.vwin.as_ref().filter(|v| v.is_shown()) {
            if self.mode == crate::Mode::Window && self.first_frame && !_editor && std::env::var("ECHO_FS_LATE").is_err() {
                vw.place(0, 0, _size.0 as i32, _size.1 as i32, 0, vec![]);
            }
        }
    }
}

#[cfg(windows)]
fn fix_maximized_overhang(app: &AppWindow) {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongW, IsZoomed, PostMessageW, SetWindowPos, GWL_STYLE, NCCALCSIZE_PARAMS, SIZE_MAXIMIZED, SIZE_MINIMIZED, SIZE_RESTORED, SWP_FRAMECHANGED, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WINDOWPOS, WM_APP, WM_NCCALCSIZE, WM_SIZE, WM_WINDOWPOSCHANGING, WS_THICKFRAME,
    };
    use std::sync::atomic::{AtomicBool, Ordering};
    /// Coming back from the taskbar MAXIMIZED, Windows works out the frame while the window is still minimized (so
    /// not "zoomed" yet, and the fix below doesn't apply) and keeps that: its own title bar showed above Echo's,
    /// Echo's picture slid down under it and no click or hover reached Echo until the window was un-maximized and
    /// maximized again (a tester's video, 4 Dec 2026). Once it's back, I ask Windows for the frame again.
    static WAS_MIN: AtomicBool = AtomicBool::new(false);
    const REFRAME: u32 = WM_APP + 0x4E;
    static FS_LOGGED: AtomicBool = AtomicBool::new(false);
    unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
        if msg == WM_SIZE {
            fs_size((lp & 0xFFFF) as u32, ((lp >> 16) & 0xFFFF) as u32, IsZoomed(h) != 0, (GetWindowLongW(h, GWL_STYLE) as u32 & WS_THICKFRAME) != 0);
            if wp == SIZE_MINIMIZED as usize {
                WAS_MIN.store(true, Ordering::Relaxed);
            } else if (wp == SIZE_MAXIMIZED as usize || wp == SIZE_RESTORED as usize) && WAS_MIN.swap(false, Ordering::Relaxed) {
                // not from inside WM_SIZE: a frame change right here would send WM_SIZE again
                PostMessageW(h, REFRAME, 0, 0);
            }
        }
        if msg == REFRAME {
            SetWindowPos(h, std::ptr::null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
            echo_core::recorder::log_line(&format!("window: back from the taskbar ({}), frame worked out again", if IsZoomed(h) != 0 { "maximized" } else { "normal" }));
            return 0;
        }
        // only a normal maximized window (still resizable): player fullscreen drops WS_THICKFRAME and must keep
        // the whole monitor (no taskbar gap)
        let sizable = (GetWindowLongW(h, GWL_STYLE) as u32 & WS_THICKFRAME) != 0;
        if msg == WM_NCCALCSIZE && wp != 0 && sizable && IsZoomed(h) != 0 {
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            let p = lp as *mut NCCALCSIZE_PARAMS;
            let r = (*p).rgrc[0];
            // going fullscreen: Windows still says "maximized" for a moment while the proposed rect is already the
            // whole monitor - leave it alone (clamping it to the work area showed the video at the maximized size
            // for ~80 ms - the "half fullscreen" frame)
            let fullscreen = |m: RECT| r.left == m.left && r.top == m.top && r.right == m.right && r.bottom == m.bottom;
            if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 && !fullscreen(mi.rcMonitor) {
                (*p).rgrc[0] = RECT { left: mi.rcWork.left, top: mi.rcWork.top, right: mi.rcWork.right, bottom: mi.rcWork.bottom };
                return 0;
            }
        }
        // player fullscreen: the whole window is picture. winit's shadow (window_edge) would keep a 1 px strip at the top.
        // Keep this answer for the way INTO fullscreen too: from a maximized window winit would cut the picture off at the
        // taskbar for one more step (its place stayed black for a moment) - Windows still says "maximized" there.
        if msg == WM_NCCALCSIZE && wp != 0 && !sizable {
            return 0;
        }
        // Player fullscreen: a window that covers the monitor exactly is taken over by some drivers like a game in
        // fullscreen, and the video window inside it isn't shown any more - on an RX 580 the screen went black while
        // a recording of it still had the video (Dec 2026). One pixel taller than the monitor, off the bottom edge,
        // and it stays a normal window. ECHO_FS_EXACT=1 = exactly the monitor again.
        if msg == WM_WINDOWPOSCHANGING && !sizable && fs_extra() == 1 {
            let res = DefSubclassProc(h, msg, wp, lp);
            let p = &mut *(lp as *mut WINDOWPOS);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if p.flags & SWP_NOSIZE == 0 && GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 {
                let m = mi.rcMonitor;
                if (p.x, p.y, p.cx, p.cy) == (m.left, m.top, m.right - m.left, m.bottom - m.top) {
                    p.cy += 1;
                    if !FS_LOGGED.swap(true, Ordering::Relaxed) {
                        echo_core::recorder::log_line(&format!("window: fullscreen {}x{} (1 px taller than the monitor)", p.cx, p.cy));
                    }
                }
            }
            return res;
        }
        DefSubclassProc(h, msg, wp, lp)
    }
    let Some(hwnd) = hwnd_of(app).map(|h| h as HWND) else { return };
    // SAFETY: subclasses Slint's own window with a proc that only handles the messages it knows and passes the rest on.
    unsafe {
        SetWindowSubclass(hwnd, Some(proc), 0xEC40, 0);
    }
}

/// Windows: Slint's window is created see-through (winit: DWM blur-behind with an empty region), so every spot Slint
/// hasn't painted yet shows the DESKTOP - e.g. for ~80 ms where the video window was when E opens the editor (measured
/// with ui.ps1 burst, reported: "flickers, shows my desktop background briefly"). Nothing needs see-through any more
/// (winvideo set_behind is unused), so it's switched off: unpainted spots are black for a frame instead.
/// ECHO_SEE_THROUGH=1 keeps the old behaviour.
#[cfg(windows)]
fn no_see_through(app: &AppWindow) {
    use windows_sys::Win32::Graphics::Dwm::{DwmEnableBlurBehindWindow, DWM_BB_ENABLE, DWM_BLURBEHIND};
    if std::env::var("ECHO_SEE_THROUGH").is_ok() {
        return;
    }
    let Some(hwnd) = hwnd_of(app).map(|h| h as windows_sys::Win32::Foundation::HWND) else { return };
    let bb = DWM_BLURBEHIND { dwFlags: DWM_BB_ENABLE, fEnable: 0, hRgnBlur: std::ptr::null_mut(), fTransitionOnMaximized: 0 };
    // SAFETY: Slint's own window handle and a struct that outlives the call.
    let hr = unsafe { DwmEnableBlurBehindWindow(hwnd, &bb) };
    echo_core::recorder::log_line(&format!("window: see-through off (hwnd {:?}, hr {hr:#x})", hwnd));
}

/// Windows 11: the soft shadow, thin edge and round corners every normal window has. A frameless window loses them,
/// and Echo's dark window on a dark desktop looked like it was floating (a tester, 8 Dec 2026). Echo's own title bar
/// stays; winit's shadow keeps a 1 px frame row at the top, which Windows draws as part of the edge. Maximized stays
/// square and edge to edge (Windows doesn't round it); fullscreen has no frame (the window procedure above).
/// ECHO_NO_SHADOW=1 = as before.
#[cfg(windows)]
fn window_edge(app: &AppWindow) {
    use winit::platform::windows::{CornerPreference, WindowExtWindows};
    if std::env::var("ECHO_NO_SHADOW").is_ok() {
        return;
    }
    app.window().with_winit_window(|ww| {
        ww.set_undecorated_shadow(true);
        ww.set_corner_preference(CornerPreference::Round);
    });
}

#[cfg(windows)]
thread_local! {
    static HOOK_TIMER: slint::Timer = slint::Timer::default();
}

/// 9 Nov: the taskbar showed Windows' blank icon - winit only sets the window's SMALL icon (Slint's
/// `icon:`), the taskbar uses the BIG one. It comes from the exe's own icon (build.rs embeds echo.ico as icon 1).
#[cfg(windows)]
fn big_icon(app: &AppWindow) {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{LoadImageW, SendMessageW, ICON_BIG, IMAGE_ICON, LR_DEFAULTSIZE, WM_SETICON};
    let Some(hwnd) = hwnd_of(app).map(|h| h as windows_sys::Win32::Foundation::HWND) else { return };
    // SAFETY: loads Echo's own icon resource 1; the window takes the icon with WM_SETICON.
    unsafe {
        let h = LoadImageW(GetModuleHandleW(std::ptr::null()), 1 as _, IMAGE_ICON, 0, 0, LR_DEFAULTSIZE);
        if !h.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, h as isize);
        } else {
            echo_core::recorder::log_line("window: no icon in the exe (built without build.rs resources?)");
        }
    }
}

/// the native window handle, once winit has made the window (None before that)
#[cfg(windows)]
fn hwnd_of(app: &AppWindow) -> Option<isize> {
    match raw_window_handle::HasWindowHandle::window_handle(&app.window().window_handle()).ok()?.as_raw() {
        raw_window_handle::RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

/// Linux (Wayland/X11): after drag_window / drag_resize_window the compositor runs the move and the button release
/// never reaches the app, so Slint kept the pressed TouchArea grabbed and routed EVERY later click to it -> the whole
/// window acted as the title bar (9 Nov 2026, Nobara KDE Wayland). Hand Slint the missing release. Windows: no-op.
fn end_grab(_a: &AppWindow) {
    #[cfg(not(windows))]
    {
        let w = _a.as_weak();
        slint::Timer::single_shot(std::time::Duration::ZERO, move || {
            if let Some(a) = w.upgrade() {
                a.window().dispatch_event(slint::platform::WindowEvent::PointerReleased {
                    position: slint::LogicalPosition::new(1.0, 1.0),
                    button: slint::platform::PointerEventButton::Left,
                });
            }
        });
    }
}

pub fn wire(app: &AppWindow) {
    let custom = std::env::var("ECHO_NATIVE_FRAME").is_err();
    app.set_custom_frame(custom);
    app.set_edge_line(custom && cfg!(not(windows)));
    app.set_drag_on_move(cfg!(not(windows)));
    // Windows hooks need the native window, which winit makes only after the event loop shows it (a 0 ms timer was
    // too early: both hooks silently did nothing). Try every 100 ms until it exists, then once.
    #[cfg(windows)]
    {
        let w = app.as_weak();
        let tries = std::cell::Cell::new(0u32);
        HOOK_TIMER.with(|t| {
            t.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(100), move || {
                let Some(a) = w.upgrade() else { return };
                tries.set(tries.get() + 1);
                if hwnd_of(&a).is_none() && tries.get() < 100 {
                    return;
                }
                no_see_through(&a);
                if custom {
                    fix_maximized_overhang(&a);
                    window_edge(&a);
                }
                big_icon(&a);
                if let Some(h) = hwnd_of(&a) {
                    crate::windrop::wire(h, crate::drop::dropped_here);
                }
                echo_core::recorder::log_line(&format!("window: hooks done after {} tries", tries.get()));
                // run once - and stop waking up every 100 ms (it used to keep ticking for the whole session)
                HOOK_TIMER.with(|t| t.stop());
            });
        });
    }
    let w = app.as_weak();
    app.on_win_act(move |what| {
        let Some(a) = w.upgrade() else { return };
        let win = a.window();
        match what.as_str() {
            "min" => win.set_minimized(true),
            "max" => {
                win.set_maximized(!win.is_maximized());
                a.set_win_max(win.is_maximized());
            }
            "close" => {
                let _ = crate::rec_core::close_requested(&a);
            }
            "drag" => {
                win.with_winit_window(|ww| {
                    let _ = ww.drag_window();
                });
                // Linux: compositor keeps the button release -> see end_grab()
                end_grab(&a);
            }
            r if r.starts_with("resize:") => {
                use winit::window::ResizeDirection as D;
                let d = match &r[7..] {
                    "n" => D::North,
                    "s" => D::South,
                    "e" => D::East,
                    "w" => D::West,
                    "ne" => D::NorthEast,
                    "nw" => D::NorthWest,
                    "se" => D::SouthEast,
                    _ => D::SouthWest,
                };
                win.with_winit_window(|ww| {
                    let _ = ww.drag_resize_window(d);
                });
                end_grab(&a);
            }
            _ => {}
        }
    });
    // maximized by Windows itself (snap to the top, Win+Up, double-click handled by us): keep the button icon right
    let t = Box::leak(Box::new(slint::Timer::default()));
    let w = app.as_weak();
    // window height for the update card + Home (win-hh), its width for the title bar (win-ww): set from here, because reading root.height inside the
    // layout made a binding loop (Slint: "deprecated, may panic at runtime")
    fn win_h(a: &AppWindow) {
        let size = a.window().size().to_logical(a.window().scale_factor());
        let h = size.height;
        if h > 0.0 && (a.get_win_hh() - h).abs() > 0.5 {
            a.set_win_hh(h);
        }
        let w = size.width;
        if w > 0.0 && (a.get_win_ww() - w).abs() > 0.5 {
            a.set_win_ww(w);
        }
    }
    win_h(app);
    t.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(400), move || {
        if let Some(a) = w.upgrade() {
            let m = a.window().is_maximized();
            if a.get_win_max() != m {
                a.set_win_max(m);
            }
            win_h(&a);
        }
    });
}
