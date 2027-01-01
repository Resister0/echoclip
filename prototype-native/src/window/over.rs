//! 10 Nov 2026: menus that go over the video, and clicks that close a menu and still go through.
//! Slint side: ui/over.slint.
//!
//! Windows (video in its own D3D11 child window): Slint can't draw over that window, so a menu that reaches into
//! the video (player Copy ▾ / Share / Cloud / MP3, the header's clip-length list, editor Sticker / Export / timeline
//! menus) was hidden behind it. Window regions can't help with the flip model (mpv's default, it ignores regions).
//! So while such a menu is open the video window is parked (like for a dialog) and Slint shows a still of the
//! current picture in its place - the menu draws over that like over any Slint item. Sound keeps playing.
//! Tooltips don't park the video: TipLayer puts them on the side away from the video (ui/theme.slint).
//!
//! Echo closes its editor menus on pointerdown and the click still reaches what's under it. Slint's full-window
//! catcher swallows that press, so the catcher closes the menu and calls Over.pass; the same press is sent again
//! here, one event-loop turn later (the catcher is gone by then, so the press lands on what's under it).
//!
//! 23 Dec 2026: a menu that closes fades out (menufade.rs has the logic, the window's side is at the end here).
use crate::{menufade, AppWindow, Moves, Over};
use glow::HasContext;
use slint::ComponentHandle;
#[cfg(windows)]
use std::cell::Cell;
use std::time::Duration;

pub fn init(app: &AppWindow) {
    // Over.win-w / win-h: the window's logical size - polled, like titlebar.rs does for win-hh
    win_size(app);
    let t = Box::leak(Box::new(slint::Timer::default()));
    let w = app.as_weak();
    t.start(slint::TimerMode::Repeated, Duration::from_millis(250), move || {
        if let Some(a) = w.upgrade() {
            win_size(&a);
        }
    });
    let w = app.as_weak();
    app.global::<Over>().on_pass(move |x, y, b| {
        let w = w.clone();
        slint::Timer::single_shot(Duration::ZERO, move || {
            let Some(a) = w.upgrade() else { return };
            let button = match b {
                1 => slint::platform::PointerEventButton::Right,
                2 => slint::platform::PointerEventButton::Middle,
                _ => slint::platform::PointerEventButton::Left,
            };
            a.window().dispatch_event(slint::platform::WindowEvent::PointerPressed { position: slint::LogicalPosition::new(x, y), button });
        });
    });
}

/// a menu, a list or a colour picker is open somewhere
pub fn any_menu(a: &AppWindow) -> bool {
    use slint::private_unstable_api::re_exports::{WindowInner, WindowKind};
    WindowInner::from_pub(a.window()).active_popups().iter().any(|p| !matches!(p.window_kind, WindowKind::ToolTip))
        || a.global::<crate::SDrop>().get_open()
        || a.global::<crate::Cp>().get_open()
        || a.global::<crate::Cm>().get_open()
        || a.global::<crate::EdShape>().get_open()
}

/// The window's size for the screens. When it changed, every open menu closes: each hangs at the place its button had, and that
/// is somewhere else now (23 Dec 2026: the three dots' menu stayed behind when the window went fullscreen). A page that keeps
/// its own menu listens to `Over.sized`.
pub fn win_size(a: &AppWindow) {
    let s = a.window().size().to_logical(a.window().scale_factor());
    let o = a.global::<Over>();
    let (w, h) = (s.width > 0.0 && (o.get_win_w() - s.width).abs() > 0.5, s.height > 0.0 && (o.get_win_h() - s.height).abs() > 0.5);
    if w {
        o.set_win_w(s.width);
    }
    if h {
        o.set_win_h(s.height);
    }
    if w || h {
        slint::private_unstable_api::re_exports::WindowInner::from_pub(a.window()).close_all_popups();
        a.global::<crate::SDrop>().set_open(false);
        a.global::<crate::Cp>().set_open(false);
        a.global::<crate::Cm>().set_open(false);
        a.global::<crate::Ed>().set_menu_open(false);
        // its boxes have the keys
        let shape = a.global::<crate::EdShape>();
        if shape.get_open() {
            shape.set_open(false);
            crate::focus::back(a);
        }
        o.set_sized(o.get_sized().wrapping_add(1));
    }
}

/// a Slint menu / popup is open that may reach over the video: any PopupWindow (except Slint's own tooltips), the
/// cloud menu layer, the editor's own menus
#[cfg(windows)]
pub fn menu_open(a: &AppWindow) -> bool {
    use slint::private_unstable_api::re_exports::{WindowInner, WindowKind};
    // 11 Nov 2026: real popups (PopupWindow) are shown over the LIVE video by menuwin.rs - no parking, no still -
    // unless that doesn't work on this PC (menuwin::broken). The cloud menu layer and the editor's own menus are
    // plain rectangles: those still park the video.
    let popups = crate::menuwin::broken() && WindowInner::from_pub(a.window()).active_popups().iter().any(|p| !matches!(p.window_kind, WindowKind::ToolTip));
    let ed = a.global::<crate::Ed>();
    popups || a.global::<crate::Cm>().get_open() || (ed.get_open() && (ed.get_sticker_menu() || ed.get_export_menu() || ed.get_menu_open() || a.global::<crate::EdShape>().get_open()))
}

#[cfg(windows)]
thread_local! {
    /// a menu was open over the video at the last frame
    static PARKED: Cell<bool> = const { Cell::new(false) };
}

/// Called every frame in Windows window mode. `shown` = the video window is on screen right now. Returns true while a
/// menu is open: the caller parks the video window then. On the first frame of a menu, the picture on screen is
/// grabbed for the still (before the window goes away); when the menu closes the still goes.
#[cfg(windows)]
pub fn park_for_menu(a: &AppWindow, m: &crate::mpv::Mpv, shown: bool) -> bool {
    let menu = menu_open(a);
    let o = a.global::<Over>();
    if menu && !PARKED.with(|p| p.replace(true)) {
        if shown {
            // "window" = exactly what is on screen, incl. the editor's texts / boxes (an mpv overlay); "video" = the bare frame
            let shot = m.screenshot_raw("window").or_else(|| m.screenshot_raw("video"));
            if let Some((w, h, rgb)) = shot {
                let buf = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::clone_from_slice(&rgb, w, h);
                o.set_still(slint::Image::from_rgb8(buf));
                o.set_still_on(true);
            }
        }
    } else if !menu && PARKED.with(|p| p.replace(false)) {
        o.set_still_on(false);
        o.set_still(slint::Image::default());
    }
    menu
}

/// 12 Nov 2026: the player closed - a still shown for a menu goes too (park_for_menu only runs while the player is
/// open, so a menu closing together with the player left it on, over the next clip's video)
pub fn player_closed(a: &AppWindow) {
    #[cfg(windows)]
    PARKED.with(|p| p.set(false));
    let o = a.global::<Over>();
    o.set_still_on(false);
    o.set_still(slint::Image::default());
}

/// tooltips keep off the video window (TipLayer reads Over.video-win)
#[cfg(windows)]
pub fn set_video_win(a: &AppWindow, on: bool) {
    let o = a.global::<Over>();
    if o.get_video_win() != on {
        o.set_video_win(on);
    }
}

thread_local! {
    static KEPT: std::cell::RefCell<menufade::Kept> = Default::default();
    static PAGE: std::cell::RefCell<Page> = Default::default();
    /// a frame for the open menu's picture is asked for already
    static LATER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// What the window shows. Another page took every menu of the page before with it, and a menu that goes together with its page
/// can't say so any more: a click on a person in Community's search closes the list and opens the person in one go.
type Page = (slint::SharedString, slint::SharedString, slint::SharedString, i32, bool, bool);

fn page(a: &AppWindow) -> Page {
    let c = a.global::<crate::Co>();
    (a.get_view(), c.get_page(), c.get_state(), a.global::<crate::Po>().get_step(), a.global::<crate::Cc>().get_full(), a.global::<crate::Pg>().get_open())
}

/// the open menu's piece of the window: one of Slint's popups, or a menu that is part of a page (`Closing`, ui/motion.slint)
fn open_menu(a: &AppWindow) -> Option<menufade::Area> {
    use i_slint_core::window::PopupWindowLocation;
    use slint::private_unstable_api::re_exports::{vtable, WindowInner, WindowKind};
    let (s, sf) = (a.window().size(), a.window().scale_factor());
    let win = (s.width, s.height);
    let inner = WindowInner::from_pub(a.window());
    if let Some(p) = inner.active_popups().iter().rev().find(|p| !matches!(p.window_kind, WindowKind::ToolTip)) {
        let PopupWindowLocation::ChildWindow(at) = &p.location else { return None };
        let g = vtable::VRc::borrow_pin(&p.component).as_ref().item_geometry(0);
        return menufade::piece(at.x, at.y, g.size.width, g.size.height, sf, win);
    }
    let m = a.global::<Moves>();
    m.get_layer().then(|| menufade::piece(m.get_mx(), m.get_my(), m.get_mw(), m.get_mh(), sf, win)).flatten()
}

/// Before a frame is drawn: a menu that was open in the last one and is gone now fades out (menufade.rs)
pub fn frame_starts(a: &AppWindow) {
    crate::gpuload::drew();
    let m = a.global::<Moves>();
    let now = page(a);
    if PAGE.with(|p| p.replace(now.clone()) != now) {
        m.set_layer(false);
    }
    let (s, sf) = (a.window().size(), a.window().scale_factor());
    match KEPT.with(|k| k.borrow_mut().before(open_menu(a).is_some(), (s.width, s.height), m.get_on())) {
        menufade::Next::Rest => {}
        menufade::Next::Start(r, px) => {
            m.set_out(slint::Image::from_rgba8(slint::SharedPixelBuffer::clone_from_slice(&px, r.2 as u32, r.3 as u32)));
            m.set_out_x(r.0 as f32 / sf);
            m.set_out_y(r.1 as f32 / sf);
            m.set_out_w(r.2 as f32 / sf);
            m.set_out_h(r.3 as f32 / sf);
            m.set_out_left(1.0);
            a.window().request_redraw();
        }
        menufade::Next::Left(l) if l > 0.0 => {
            m.set_out_left(l);
            a.window().request_redraw();
        }
        menufade::Next::Left(_) | menufade::Next::Drop => {
            m.set_out_left(0.0);
            m.set_out(slint::Image::default());
        }
    }
}

/// After a frame is drawn (OpenGL's context is current, the frame not shown yet): the parts of open menus over a video in a window
/// of its own (Windows, `own_video`) go into a window above it, and the open menu's picture is kept for its way out.
pub fn frame_drawn(a: &AppWindow, gl: Option<&glow::Context>, own_video: bool) {
    let px = |v: f32| (v * a.window().scale_factor()).round() as i32;
    let video = own_video.then(|| (px(a.get_video_x()), px(a.get_video_y()), px(a.get_video_w()), px(a.get_video_h())));
    #[cfg(windows)]
    match gl {
        Some(gl) => crate::menuwin::after_render(a, gl, video),
        None => crate::menuwin::hide(),
    }
    let Some(gl) = gl else { return };
    KEPT.with(|k| {
        let k = &mut *k.borrow_mut();
        // what lies over that video isn't in this frame: no picture, it closes at once there
        let Some(r) = open_menu(a).filter(|r| a.global::<Moves>().get_on() && !video.is_some_and(|v| menufade::crosses(*r, v))) else {
            return k.forget();
        };
        let s = a.window().size();
        if !k.wants(r, (s.width, s.height)) {
            // left out because the last one is new: one more frame a little later, so the last thing that lit up is in it
            if !LATER.replace(true) {
                let w = a.as_weak();
                slint::Timer::single_shot(Duration::from_millis(menufade::EVERY_MS as u64 + 5), move || {
                    LATER.set(false);
                    if let Some(a) = w.upgrade() {
                        a.window().request_redraw();
                    }
                });
            }
            return;
        }
        // SAFETY: called with Slint's OpenGL context current; rgba holds the w * h * 4 bytes read_pixels writes; the read binding is put back.
        unsafe {
            let prev = gl.get_parameter_i32(glow::READ_FRAMEBUFFER_BINDING);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, None);
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 4);
            gl.read_pixels(r.0, s.height as i32 - (r.1 + r.3), r.2, r.3, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut k.rgba)));
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, std::num::NonZeroU32::new(prev as u32).map(glow::NativeFramebuffer));
        }
    });
}
