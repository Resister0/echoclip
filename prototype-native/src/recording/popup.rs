//! in-game "Clip saved" popup = Echo's toast()/toast_keeper()/make_toast() (src-tauri main.rs) as a Slint
//! window (ui/popup.slint). Windows: never takes focus (WS_EX_NOACTIVATE + TOOLWINDOW + TOPMOST from Echo's
//! winutil::make_overlay; first show with SW_SHOWNOACTIVATE via the winit "active: false" attribute), top right of
//! the main monitor, ~2.6 s. Kept alive while a game ran < 30 s ago or a popup < 60 s ago, else destroyed (memory).
//! Linux: desktop notification (Echo's linuxutil::notify) - ECHO_POPUP=window shows this window instead (cloud test).
use crate::rec_core::rec;
use slint::ComponentHandle;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

/// read by the winit attributes hook (main.rs select_backend): the next window made is the popup
pub static POPUP_NEXT: AtomicBool = AtomicBool::new(false);
static GEN: AtomicU64 = AtomicU64::new(0);
/// when the last popup was asked for (unix seconds)
static AT: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static WIN: RefCell<Option<(crate::PopupWin, isize)>> = const { RefCell::new(None) };
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
fn use_window() -> bool {
    cfg!(windows) || std::env::var("ECHO_POPUP").is_ok_and(|v| v == "window")
}

/// Pick the winit backend with one hook: the popup window is made inactive (never steals focus from a game) and
/// see-through. Every other window keeps its attributes untouched. Call first thing in main().
pub fn select_backend() {
    let mut b = slint::BackendSelector::new();
    if let Some(n) = crate::engine::choose() {
        b = b.renderer_name(n.into());
    }
    let r = b
        .with_winit_window_attributes_hook(|attrs| {
            if POPUP_NEXT.swap(false, Ordering::SeqCst) {
                attrs.with_active(false).with_transparent(true).with_decorations(false).with_resizable(false)
            } else {
                // Linux: Wayland app_id / X11 WM_CLASS "link.echoclip.Echo" = the desktop file name (linux.rs, Flatpak id). KWin's Alt+Tab
                // only finds the icon through a desktop file named exactly like the app_id (10 Nov 2026: was "echo" - taskbar OK, Alt+Tab blank)
                // was: "echo" = matches ~/.local/share/applications/echo.desktop
                // (build.sh, Icon=echo-clips). Without it KDE showed the generic Wayland "W" in the taskbar (9 Nov 2026)
                #[cfg(target_os = "linux")]
                let attrs = {
                    use slint::winit_030::winit::platform::{wayland::WindowAttributesExtWayland, x11::WindowAttributesExtX11};
                    let a = WindowAttributesExtWayland::with_name(attrs, "link.echoclip.Echo", "echo");
                    WindowAttributesExtX11::with_name(a, "link.echoclip.Echo", "echo")
                };
                // test hook (13 Nov 2026): ECHO_OFFSCREEN=<w>x<h> = the window opens far off screen, inactive and
                // without a taskbar button (snapshots via ECHO_CARD_SNAP while a game runs; size: rec_core::run)
                #[cfg(windows)]
                let attrs = if std::env::var_os("ECHO_OFFSCREEN").is_some() {
                    use slint::winit_030::winit::{dpi::PhysicalPosition, platform::windows::WindowAttributesExtWindows};
                    attrs.with_active(false).with_skip_taskbar(true).with_position(PhysicalPosition::new(-20000, -20000))
                } else {
                    attrs
                };
                attrs
            }
        })
        .select();
    if let Err(e) = r {
        eprintln!("backend: {e}");
    }
    // 27 Dec 2026: on Wayland the window is gone while Echo is in the tray, and Slint makes the next one without the hook above. It was
    // called "echo-clips" then, like the program file, and KDE showed another icon in the taskbar and Alt+Tab. This name stays.
    #[cfg(target_os = "linux")]
    if let Err(e) = slint::set_xdg_app_id("link.echoclip.Echo") {
        eprintln!("app id: {e}");
    }
}

/// The window made ahead of time goes, and with it whatever was up: the next message opens a new one
fn drop_window() -> Option<crate::PopupWin> {
    UP.with(|u| u.set(false));
    // the recorder looks for the card as long as it's up (the timer that hides it finds no window anymore)
    echo_core::popupmark::up(None);
    // or the next window, made ahead of time, came up empty over the game (its message went with this one)
    #[cfg(windows)]
    SHOWING.with(|s| s.set(false));
    WIN.with(|w| w.borrow_mut().take()).map(|(w, _)| w)
}

/// Any thread. `icon` = data:image/png;base64 (the game's icon) or "" (tick / cross).
pub fn show(title: &str, sub: &str, ok: bool, icon: &str) {
    if !rec().is_some_and(|r| r.settings().show_overlay) {
        return;
    }
    AT.store(now(), Ordering::Relaxed);
    if !allowed_now() {
        // the popup window made ahead of time goes too: showing nothing over the game is the point
        let _ = slint::invoke_from_event_loop(|| {
            if let Some(w) = drop_window() {
                let _ = w.hide();
            }
        });
        return;
    }
    if !use_window() {
        // one notification, counted the same way (notify replaces the last one)
        #[cfg(target_os = "linux")]
        {
            static LAST: std::sync::Mutex<Option<crate::notice::Card>> = std::sync::Mutex::new(None);
            let (head, _) = LAST.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).next(title, ok, std::time::Instant::now());
            echo_core::linuxutil::notify(&crate::i18n::tr(&head), &crate::i18n::tr(sub), ok);
        }
        return;
    }
    show_window(title, sub, ok, icon);
}

/// The line and picture of a clip's card that is still up, when the saved clip is another than the key expected. Never brings one back
pub fn correct(sub: &str, icon: &str) {
    if use_window() && can_show() {
        put(None, sub, true, icon);
    }
}

/// "Game · 30 s" stays on one line and a long name is cut; a sentence is shown whole
fn sentence(sub: &str, ok: bool) -> bool {
    !ok || !sub.contains(" · ")
}

/// a popup asked for now would be seen
pub fn can_show() -> bool {
    rec().is_some_and(|r| r.settings().show_overlay) && allowed_now()
}

/// Windows: no popup over a game in exclusive fullscreen - any window shown over it throws the game back to the
/// desktop (echo_core::notifystate). The log says what Windows answered each time it changes.
fn allowed_now() -> bool {
    #[cfg(windows)]
    {
        static LAST: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
        let q = echo_core::winutil::notify_state();
        if LAST.swap(q, Ordering::Relaxed) != q {
            let what = if echo_core::notifystate::popup_allowed(q) { "popups shown" } else { "no popups, the sound tells you instead" };
            echo_core::recorder::log_line(&format!("popup: Windows says {} - {what}", echo_core::notifystate::name(q)));
        }
        echo_core::notifystate::popup_allowed(q)
    }
    #[cfg(not(windows))]
    true
}

/// test hook: ECHO_POPUP_TEST=1 runs ONLY the popup (no main window, recorder, hotkeys or tray - safe next to a
/// running Echo): one clip, three quick ones, a long failure into a short message, one more, then quits. Set TEMP to a scratch
/// folder: the log lines go to %TEMP%\clipper_ffmpeg.log. true = it ran (main() returns).
pub fn test_hook() -> bool {
    if std::env::var("ECHO_POPUP_TEST").is_err() {
        return false;
    }
    crate::i18n::set_lang(&crate::i18n::saved_lang());
    const LONG: &str = "Nothing to save yet - recording started a moment ago. Try again in a few seconds.";
    let shows: [(u64, &str, &str, bool); 8] = [
        (1300, "Clip saved", "Counter-Strike 2 · 30 s", true), // sample text
        (5300, "Clip saved", "Counter-Strike 2 · 30 s", true), // sample text
        (5900, "Clip saved", "Counter-Strike 2 · 1:00", true), // sample text
        (6200, "Auto-clip saved", "Ace · A game with quite a long name in its title bar", true), // sample text
        (10400, "Couldn't save clip", LONG, false), // sample text
        (13000, "Bookmark set", "", true), // sample text
        (13600, "Not recording", "Paused - no game is running", false), // sample text
        (20000, "Clip saved", "Minecraft · 20:00", true), // sample text
    ];
    for (at, t, s, ok) in shows {
        slint::Timer::single_shot(Duration::from_millis(at), move || show_window(t, s, ok, ""));
    }
    // ECHO_POPUP_TEST=<folder>: a picture every 40 ms too, to look at the way from one message to the next
    let (dir, frames, t0) = (std::path::PathBuf::from(std::env::var("ECHO_POPUP_TEST").unwrap_or_default()), slint::Timer::default(), std::time::Instant::now());
    if dir.is_dir() {
        frames.start(slint::TimerMode::Repeated, Duration::from_millis(40), move || {
            let Some(w) = WIN.with(|w| w.borrow().as_ref().map(|(w, _)| w.clone_strong())).filter(|_| UP.with(|u| u.get())) else { return };
            if let Ok(p) = w.window().take_snapshot() {
                let _ = image::save_buffer(dir.join(format!("{:06}.png", t0.elapsed().as_millis())), p.as_bytes(), p.width(), p.height(), image::ColorType::Rgba8);
            }
        });
    }
    slint::Timer::single_shot(Duration::from_millis(27500), || {
        let _ = slint::quit_event_loop();
    });
    let _ = slint::run_event_loop_until_quit();
    true
}

thread_local! {
    static CARD: RefCell<crate::notice::Card> = RefCell::default();
    /// the card is on screen (also while it fades out)
    static UP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn show_window(title: &str, sub: &str, ok: bool, icon: &str) {
    put(Some(title), sub, ok, icon);
}
/// no title = the card that's up keeps its headline and its time
fn put(title: Option<&str>, sub: &str, ok: bool, icon: &str) {
    let (title, sub, icon) = (title.map(str::to_string), sub.to_string(), icon.to_string());
    // 0 = the tick or the cross
    let pic = if icon.is_empty() { 0 } else { icon.bytes().fold(7i32, |h, b| h.wrapping_mul(31).wrapping_add(b as i32)) | 1 };
    let png = icon.strip_prefix("data:image/png;base64,").and_then(echo_core::recorder::unb64);
    let _ = slint::invoke_from_event_loop(move || {
        let now = std::time::Instant::now();
        let Some((head, stays)) = CARD.with(|c| match &title {
            Some(t) => Some(c.borrow_mut().next(t, ok, now)),
            None => c.borrow().again(now),
        }) else { return };
        let Some((w, hwnd)) = ensure() else { return };
        let gen = GEN.fetch_add(1, Ordering::SeqCst) + 1;
        // 9 Dec 2026: its slide and fade follow Settings > Appearance > Animations like the main window's
        w.set_motion(crate::motion::on());
        crate::i18n::font_popup(&w);
        let img = png.and_then(|b| image::load_from_memory_with_format(&b, image::ImageFormat::Png).ok()).map(|i| {
            let i = i.to_rgba8();
            slint::Image::from_rgba8(slint::SharedPixelBuffer::clone_from_slice(i.as_raw(), i.width(), i.height()))
        });
        let wraps = sentence(&sub, ok);
        let stays = if ok && wraps && sub.chars().count() > 40 { stays.max(Duration::from_secs(6)) } else { stays };
        let note = crate::PopNote { head: head.into(), sub: sub.into(), ok, wraps, has_icon: ok && img.is_some(), pic, icon: img.unwrap_or_default() };
        if let Some((a, b)) = crate::rec_core::accent() {
            w.set_grad_a(a);
            w.set_grad_b(b);
        }
        // up already: the new message fades in over the old one and the card glides to its size. Else it opens at that size
        let up = UP.with(|u| u.replace(true));
        w.set_glide(up);
        let second = !w.get_second();
        if second { w.set_b(note) } else { w.set_a(note) }
        w.set_second(second);
        if up {
            w.set_on(true);
            follow(&w, hwnd);
        } else {
            w.set_on(false);
            visible(&w, hwnd, true);
            let w2 = w.as_weak();
            slint::Timer::single_shot(Duration::from_millis(30), move || {
                if let Some(w) = w2.upgrade() {
                    w.set_on(true);
                }
            });
        }
        let w3 = w.as_weak();
        slint::Timer::single_shot(stays, move || {
            if GEN.load(Ordering::SeqCst) == gen {
                if let Some(w) = w3.upgrade() {
                    w.set_on(false);
                }
            }
        });
        let w4 = w.as_weak();
        slint::Timer::single_shot(stays + Duration::from_millis(300), move || {
            if GEN.load(Ordering::SeqCst) == gen {
                UP.with(|u| u.set(false));
                if let Some(w) = w4.upgrade() {
                    visible(&w, hwnd, false);
                }
            }
        });
    });
}

/// While the card changes its size the window is cut along with it, every few ms: cut to the new size at once, a driver without
/// see-through showed black where the card wasn't yet, and cut to the old one the card had a straight edge.
fn follow(w: &crate::PopupWin, hwnd: isize) {
    #[cfg(windows)]
    {
        thread_local! { static T: slint::Timer = slint::Timer::default(); }
        let (ww, end) = (w.as_weak(), std::time::Instant::now() + Duration::from_millis(400));
        T.with(|t| t.start(slint::TimerMode::Repeated, Duration::from_millis(8), move || {
            let hwnd = if hwnd != 0 { hwnd } else { WIN.with(|x| x.borrow().as_ref().map_or(0, |x| x.1)) };
            if let Some(w) = ww.upgrade().filter(|_| hwnd != 0) {
                cut(&w, hwnd);
            }
            if std::time::Instant::now() > end {
                T.with(|t| t.stop());
                if let Some(w) = ww.upgrade().filter(|_| hwnd != 0 && UP.with(|u| u.get())) {
                    echo_core::popupmark::up(Some(card_at(&w, hwnd)));
                }
            }
        }));
    }
    #[cfg(not(windows))]
    let _ = (w, hwnd);
}

/// show / hide without activating (Windows: Echo's overlay_visible = SetWindowPos NOACTIVATE / SW_HIDE)
fn visible(w: &crate::PopupWin, hwnd: isize, on: bool) {
    // the handle often isn't there yet when ensure() runs (winit makes the window a moment after show()), which
    // skipped the overlay styles AND the position (reported: "notifs appear in wrong spots" = Windows' default
    // spot, top left). Fetch it now; the first time, make it Echo's no-focus overlay and remember it.
    #[cfg(windows)]
    SHOWING.with(|s| s.set(on));
    #[cfg(windows)]
    let hwnd = if hwnd != 0 {
        hwnd
    } else {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let h = match w.window().window_handle().window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
            _ => 0,
        };
        if h != 0 {
            echo_core::winutil::make_overlay(h);
            WIN.with(|x| {
                if let Some((_, slot)) = x.borrow_mut().as_mut() {
                    *slot = h;
                }
            });
        }
        h
    };
    #[cfg(windows)]
    if hwnd != 0 {
        if on {
            // reported: "notifs appear in wrong spots" - Slint's set_position at creation didn't stick (Windows put the
            // popup at its default spot, top left). Place it right before every show, cut to this text's card width.
            place(w, hwnd);
        }
        on_screen(w, hwnd, on);
        if on {
            // once more after the first frames: moving to the main monitor can change the DPI (other scale), and
            // Slint only picks up the new scale factor on a later event-loop turn
            let ww = w.as_weak();
            slint::Timer::single_shot(Duration::from_millis(150), move || {
                if let Some(w) = ww.upgrade() {
                    place(&w, hwnd);
                }
            });
        }
        return;
    }
    // Windows, very first popup: the native window isn't made yet - try again on the next event-loop turn (once)
    #[cfg(windows)]
    if on && !RETRIED.with(|r| r.replace(true)) {
        let ww = w.as_weak();
        slint::Timer::single_shot(Duration::from_millis(1), move || {
            if let Some(w) = ww.upgrade() {
                visible(&w, 0, true);
            }
        });
        return;
    }
    let _ = hwnd;
    if on {
        let _ = w.show();
    } else {
        let _ = w.hide();
    }
}

/// shows or hides the window, and tells the recorder where the card is: it looks whether the card stays out of the recording
#[cfg(windows)]
fn on_screen(w: &crate::PopupWin, hwnd: isize, on: bool) {
    echo_core::winutil::overlay_visible(hwnd, on);
    echo_core::popupmark::up(on.then(|| card_at(w, hwnd)));
}

/// The card on the screen: left, top, right, bottom in pixels
#[cfg(windows)]
fn card_at(w: &crate::PopupWin, hwnd: isize) -> [i32; 4] {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;
    let h = hwnd as windows_sys::Win32::Foundation::HWND;
    // SAFETY: reads the popup window's own size and place into structs Windows fills.
    let (right, top) = unsafe {
        let (mut c, mut p): (RECT, POINT) = (std::mem::zeroed(), POINT { x: 0, y: 0 });
        GetClientRect(h, &mut c);
        ClientToScreen(h, &mut p);
        (p.x + c.right, p.y)
    };
    let px = |v: f32| (v * w.window().scale_factor()).round() as i32;
    [right - px(w.get_card_w()), top, right, top + px(w.get_card_h())]
}

#[cfg(windows)]
thread_local! {
    static RETRIED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// a popup is meant to be on screen right now (visible(on)); ensure()'s handle timer must not hide it
    static SHOWING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
#[cfg(windows)]
static GL_LOGGED: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static PLACE_LOGGED: AtomicBool = AtomicBool::new(false);

/// Windows: put the popup top right of the main monitor and cut the window to the card's rounded rectangle.
/// 11 Nov 2026: on a tester's PC (AMD, Echo 2.0.4) the see-through part of the popup drew BLACK - a box around and
/// left of the card (the window was 360x84 for a 220-340 x 58 card). See-through on Windows = winit's DWM blur-behind
/// + an OpenGL surface with alpha; whether DWM honours the alpha depends on the GPU driver's OpenGL present path.
/// With the window region (SetWindowRgn, physical pixels) nothing outside the card is drawn at all, see-through or not.
#[cfg(windows)]
fn place(w: &crate::PopupWin, hwnd: isize) {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetSystemMetrics, GetWindowRect, SetWindowPos, SM_CXSCREEN, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER};
    let h = hwnd as windows_sys::Win32::Foundation::HWND;
    // 1080p vs 1440p: the popup's scale = system x Echo's size (uiscale.rs), before the window is cut to the card
    crate::uiscale::fit_popup(w);
    let sf = w.window().scale_factor();
    let px = |v: f32| (v * sf).round() as i32;
    // window rect, client size, and where the client area starts inside the window (0,0 for Echo's frameless popup)
    // SAFETY: reads the popup window's own rects into structs Windows fills.
    let rects = || unsafe {
        let (mut r, mut c, mut p): (RECT, RECT, POINT) = (std::mem::zeroed(), std::mem::zeroed(), POINT { x: 0, y: 0 });
        GetWindowRect(h, &mut r);
        GetClientRect(h, &mut c);
        ClientToScreen(h, &mut p);
        (r, c.right - c.left, c.bottom - c.top, p.x - r.left, p.y - r.top)
    };
    let (_, cw, _, ox, oy) = rects();
    // the card's right edge 30 px from the main monitor's right edge, its top 34 px down (where it was before:
    // window at right - 380 / top 24 with the old 10 px margin)
    // SAFETY: positions the popup window Echo made; a stale handle only makes it fail.
    unsafe {
        SetWindowPos(h, std::ptr::null_mut(), GetSystemMetrics(SM_CXSCREEN) - px(30.0) - (ox + cw), px(34.0) - oy, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
    let ok = cut(w, hwnd);
    let (r, cw, ch, ox, oy) = rects();
    let card = px(w.get_card_w());
    if !PLACE_LOGGED.swap(true, Ordering::Relaxed) {
        let (os, gpu) = crate::specs::os_gpu();
        echo_core::recorder::log_line(&format!(
            "popup: {os}, GPU '{gpu}', scale {sf}, window {}x{} px (client {cw}x{ch} at +{ox}+{oy}), card {card}x{ch} px, cut to the card: {}, {}",
            r.right - r.left,
            r.bottom - r.top,
            if ok { "yes" } else { "FAILED" },
            see_through_info(h)
        ));
    }
}

/// The window cut to the card as large as it is right now. true = Windows took it
#[cfg(windows)]
fn cut(w: &crate::PopupWin, hwnd: isize) -> bool {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, CreateRoundRectRgn, SetWindowRgn};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetWindowRect};
    thread_local! { static WAS: std::cell::Cell<[i32; 6]> = const { std::cell::Cell::new([0; 6]) }; }
    let h = hwnd as windows_sys::Win32::Foundation::HWND;
    let sf = w.window().scale_factor();
    let px = |v: f32| (v * sf).round() as i32;
    // moving can change the DPI and with it the size: read here each time
    // SAFETY: reads the popup window's own rects into structs Windows fills.
    let (cw, ch, ox, oy) = unsafe {
        let (mut r, mut c, mut p): (RECT, RECT, POINT) = (std::mem::zeroed(), std::mem::zeroed(), POINT { x: 0, y: 0 });
        GetWindowRect(h, &mut r);
        GetClientRect(h, &mut c);
        ClientToScreen(h, &mut p);
        (c.right - c.left, c.bottom - c.top, p.x - r.left, p.y - r.top)
    };
    let (cardw, cardh) = (px(w.get_card_w()).clamp(1, cw.max(1)), px(w.get_card_h()).clamp(1, ch.max(1)));
    let now = [hwnd as i32, cw, ox, oy, cardw, cardh];
    if WAS.with(|c| c.get()) == now {
        return true;
    }
    let d = px(28.0) + 2; // 2 x the card's 14 px corner radius
    // 1 px extra all round so the card's anti-aliased border isn't cut (CreateRoundRectRgn leaves out right / bottom)
    // SAFETY: the region goes to Windows with SetWindowRgn (it owns and frees it); a null region is checked.
    unsafe {
        let rgn = CreateRoundRectRgn(ox + cw - cardw - 1, oy - 1, ox + cw + 2, oy + cardh + 2, d, d);
        let ok = !rgn.is_null() && SetWindowRgn(h, rgn, 1) != 0; // the system owns the region from here
        // remembered only when it worked: after a failure the next call tries again
        WAS.with(|c| c.set(if ok { now } else { [0; 6] }));
        ok
    }
}

/// what decides whether the popup's see-through part works: the window's pixel format (alpha bits, DWM composition),
/// DWM blur-behind (what winit uses for transparent windows) and the "Transparency effects" setting
#[cfg(windows)]
fn see_through_info(h: windows_sys::Win32::Foundation::HWND) -> String {
    use windows_sys::Win32::Graphics::Dwm::{DwmEnableBlurBehindWindow, DwmIsCompositionEnabled, DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BLURBEHIND};
    use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, GetDC, ReleaseDC};
    use windows_sys::Win32::Graphics::OpenGL::{DescribePixelFormat, GetPixelFormat, PFD_SUPPORT_COMPOSITION, PIXELFORMATDESCRIPTOR};
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    // SAFETY: reads the popup's pixel format through its own DC and a zeroed descriptor of the right size; the DC is released below.
    unsafe {
        let dc = GetDC(h);
        let n = GetPixelFormat(dc);
        let mut pfd: PIXELFORMATDESCRIPTOR = std::mem::zeroed();
        let pf = if n > 0 && DescribePixelFormat(dc, n, std::mem::size_of::<PIXELFORMATDESCRIPTOR>() as u32, &mut pfd) != 0 {
            format!("pixel format {n}: {} alpha bits, composition {}", pfd.cAlphaBits, if pfd.dwFlags & PFD_SUPPORT_COMPOSITION != 0 { "yes" } else { "no" })
        } else {
            format!("pixel format {n} (unknown)")
        };
        ReleaseDC(h, dc);
        let mut comp = 0;
        DwmIsCompositionEnabled(&mut comp);
        // the same call winit makes for a transparent window (empty blur region = see-through where alpha < 1);
        // made again here only to learn its result, which winit doesn't show
        let rgn = CreateRectRgn(0, 0, -1, -1);
        let bb = DWM_BLURBEHIND { dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION, fEnable: 1, hRgnBlur: rgn, fTransitionOnMaximized: 0 };
        let hr = DwmEnableBlurBehindWindow(h, &bb);
        DeleteObject(rgn);
        let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let (k, v) = (w(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w("EnableTransparency"));
        let (mut val, mut size) = (0u32, 4u32);
        let te = match RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), &mut val as *mut u32 as *mut _, &mut size) {
            0 if val == 0 => "off",
            0 => "on",
            _ => "unknown",
        };
        format!("{pf}, DWM composition {}, blur-behind hr {hr:#x}, Transparency effects {te}", if comp != 0 { "on" } else { "off" })
    }
}

/// UI thread: the popup window, made on first use (hidden right after making on Windows).
fn ensure() -> Option<(crate::PopupWin, isize)> {
    if let Some(x) = WIN.with(|w| w.borrow().as_ref().map(|(w, h)| (w.clone_strong(), *h))) {
        return Some(x);
    }
    let w = crate::PopupWin::new().ok()?;
    crate::uiscale::hook_popup(&w);
    crate::i18n::hook_popup(&w);
    #[cfg(windows)]
    RETRIED.with(|r| r.set(false));
    // log which OpenGL driver draws the popup (once per run): see-through depends on it
    #[cfg(windows)]
    let _ = w.window().set_rendering_notifier(|state, api| {
        if let (slint::RenderingState::RenderingSetup, slint::GraphicsAPI::NativeOpenGL { get_proc_address }) = (state, api) {
            if !GL_LOGGED.swap(true, Ordering::Relaxed) {
                use glow::HasContext;
                // SAFETY: Slint hands a get_proc_address for the popup's current OpenGL context.
                let gl = unsafe { glow::Context::from_loader_function_cstr(|s| get_proc_address(s)) };
                // SAFETY: plain queries on the context made on the line above.
                let (r, v) = unsafe { (gl.get_parameter_string(glow::RENDERER), gl.get_parameter_string(glow::VERSION)) };
                echo_core::recorder::log_line(&format!("popup: drawn with OpenGL '{r}' ({v})"));
            }
        }
    });
    POPUP_NEXT.store(true, Ordering::SeqCst);
    let _ = w.show();
    POPUP_NEXT.store(false, Ordering::SeqCst);
    #[allow(unused_mut)]
    let mut hwnd = 0isize;
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(h) = w.window().window_handle().window_handle() {
            if let RawWindowHandle::Win32(h) = h.as_raw() {
                hwnd = h.hwnd.get();
            }
        }
        if hwnd != 0 {
            echo_core::winutil::make_overlay(hwnd);
            // top right of the main monitor, cut to the card (see place)
            place(&w, hwnd);
            echo_core::winutil::overlay_visible(hwnd, false);
        } else {
            // the handle often isn't there yet right after show(): the empty, see-through popup then stayed shown -
            // in Alt+Tab as "Echo popup" from startup until the first real popup (10 Nov 2026). Look again
            // every 50 ms (up to 5 s); once it's there: no-focus tool window (out of Alt+Tab / taskbar) + hidden.
            let ww = w.as_weak();
            let tries = std::rc::Rc::new(std::cell::Cell::new(0u32));
            let t = std::rc::Rc::new(slint::Timer::default());
            let t2 = t.clone();
            t.start(slint::TimerMode::Repeated, Duration::from_millis(50), move || {
                tries.set(tries.get() + 1);
                let Some(w) = ww.upgrade() else { t2.stop(); return };
                use raw_window_handle::{HasWindowHandle, RawWindowHandle};
                let h = match w.window().window_handle().window_handle().map(|h| h.as_raw()) {
                    Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
                    _ => 0,
                };
                if h != 0 {
                    // 11 Nov 2026: this hid the window even while the very first popup was showing (made on first use,
                    // e.g. the first save outside a game: that popup never appeared). visible() may have set it up
                    // already; else set it up here and keep it shown if a popup is up right now.
                    let known = WIN.with(|x| x.borrow().as_ref().is_some_and(|(_, slot)| *slot != 0));
                    if !known {
                        echo_core::winutil::make_overlay(h);
                        place(&w, h);
                        on_screen(&w, h, SHOWING.with(|s| s.get()));
                        WIN.with(|x| {
                            if let Some((_, slot)) = x.borrow_mut().as_mut() {
                                *slot = h;
                            }
                        });
                    }
                    t2.stop();
                } else if tries.get() >= 100 {
                    let _ = w.hide();
                    t2.stop();
                }
            });
        }
    }
    #[cfg(not(windows))]
    {
        let _ = w.hide();
        w.window().set_position(slint::LogicalPosition::new(1500.0, 14.0));
    }
    WIN.with(|x| *x.borrow_mut() = Some((w.clone_strong(), hwnd)));
    Some((w, hwnd))
}

/// Windows: Echo ends, and the popup's window is left to the system instead of being put away. Slint wants the graphics driver once more for
/// that, and at the very end of a program, or after the driver was reset, it doesn't answer: Echo quit with a crash (two Windows 10 PCs,
/// error reports of 21-23 December 2026). Slint's own guard covers only windows it knows are hidden, and this one is hidden behind its back
/// (overlay_visible). Nothing is lost: the process ends in the same moment. On Linux Slint hides it itself.
pub fn leave() {
    #[cfg(windows)]
    if let Some(x) = WIN.with(|w| w.borrow_mut().take()) {
        std::mem::forget(x);
    }
}

/// Echo's toast_keeper: ready while a game runs (so "Clip saved" is instant in games), gone a minute after.
pub fn keeper() {
    if !use_window() {
        return;
    }
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_secs(5));
        let Some(r) = rec() else { return };
        let game = r.last_game.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|(_, t)| t.elapsed().as_secs() < 30);
        let recent = now().saturating_sub(AT.load(Ordering::Relaxed)) < 60;
        // nothing made ahead of time over a game in exclusive fullscreen either
        let want = r.settings().show_overlay && (game || recent) && allowed_now();
        let _ = slint::invoke_from_event_loop(move || {
            let has = WIN.with(|w| w.borrow().is_some());
            if want && !has {
                let _ = ensure();
            } else if !want && has {
                if let Some(w) = drop_window() {
                    let _ = w.hide();
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    /// the window made after the tray is made without the hook: only this name reaches it (Wayland)
    #[test]
    fn every_window_gets_the_apps_name() {
        let src = include_str!("popup.rs");
        let f = &src[src.find("pub fn select_backend").unwrap()..src.find("fn drop_window").unwrap()];
        assert!(f.find(".select();").unwrap() < f.find("slint::set_xdg_app_id(\"link.echoclip.Echo\")").unwrap());
    }
}
