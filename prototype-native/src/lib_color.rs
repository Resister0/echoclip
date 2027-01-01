//! colour picker for custom themes (Settings > Appearance > Your own colours) + RGB mode.
//! Picker = Echo's colour input (square for saturation / brightness, hue bar, R G B). Double-click the round
//! preview = that colour cycles through the rainbow (asked: "like Vape v4"); settings.json "theme_rgb" = the
//! keys that cycle (theme_accent / theme_bg / theme_hi). The stored colour keeps its saturation + brightness, only
//! the hue turns (one turn every 6 s). Only drawn while Echo shows a custom theme; the file is never written per frame.
use crate::settings::Store;
use crate::{foxmark, AppWindow, Cp, Fox, T};
use slint::{Color, ComponentHandle};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

fn parse(h: &str) -> (f32, f32, f32) {
    let h = h.trim().trim_start_matches('#');
    let n = u32::from_str_radix(h, 16).unwrap_or(0x7c5cff);
    (((n >> 16) & 255) as f32 / 255.0, ((n >> 8) & 255) as f32 / 255.0, (n & 255) as f32 / 255.0)
}
fn to_hex(r: f32, g: f32, b: f32) -> String {
    format!("#{:02x}{:02x}{:02x}", (r * 255.0).round() as u8, (g * 255.0).round() as u8, (b * 255.0).round() as u8)
}
pub fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    let h = if d == 0.0 {
        0.0
    } else if mx == r {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if mx == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, if mx == 0.0 { 0.0 } else { d / mx }, mx)
}
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h.rem_euclid(360.0) / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (r + m, g + m, b + m)
}
fn col(r: f32, g: f32, b: f32) -> Color {
    Color::from_rgb_u8((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}

fn rgb_keys(st: &Store) -> Vec<String> {
    st.v.get("theme_rgb").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

/// draws the logo at the top left in the theme's colours (foxmark.rs), if they are other ones than now
pub fn logo(a: &AppWindow, p: &crate::settings::Palette) {
    thread_local!(static NOW: RefCell<Option<foxmark::Look>> = const { RefCell::new(None) });
    let l = foxmark::look(p);
    if NOW.with(|n| n.borrow().as_ref() == Some(&l)) {
        return;
    }
    if let Ok(img) = slint::Image::load_from_svg_data(foxmark::drawn(&l).as_bytes()) {
        a.global::<Fox>().set_mark(img);
        NOW.with(|n| *n.borrow_mut() = Some(l));
    }
}

/// while the colours move by themselves (RGB, a colour under the mouse): five times a second is enough here, each one is drawn anew
fn logo_live(a: &AppWindow, p: &crate::settings::Palette) {
    thread_local!(static LAST: Cell<Option<Instant>> = const { Cell::new(None) });
    if LAST.get().is_none_or(|t| t.elapsed().as_millis() >= 200) {
        LAST.set(Some(Instant::now()));
        logo(a, p);
    }
}

/// the main buttons (Copy for Discord, Save, Done) in Violet, Light and Midnight: bluer than the logo, the same as on the website (29 Dec 2026)
pub const ACT: &str = "#4c57f6";

/// the main buttons' colour of a theme and the colour of what's picked, for both places that set T
pub fn buttons(t: &T, p: &crate::settings::Palette) {
    t.set_act_own(p.act.is_some());
    t.set_act(p.act.unwrap_or(p.accent));
    t.set_pick(p.pick);
    t.set_on_pick(p.on_pick);
}

/// the theme with these colours (hex) put into T right now - like main.rs apply_theme, without saving anything
fn apply_live(a: &AppWindow, st: &Store, over: &[(String, String)]) {
    let get = |k: &str| over.iter().find(|x| x.0 == k).map(|x| x.1.clone()).unwrap_or_else(|| st.s(k));
    let p = crate::settings::theme_vars(&st.s("theme"), &get("theme_accent"), &get("theme_bg"), &get("theme_hi"));
    let t = a.global::<T>();
    t.set_bg(p.bg);
    t.set_rail(p.rail);
    t.set_panel(p.panel);
    t.set_panel2(p.panel2);
    t.set_line(p.line);
    t.set_hover(p.hover);
    t.set_text(p.text);
    t.set_muted(p.muted);
    t.set_dim(p.dim);
    t.set_accent(p.accent);
    buttons(&t, &p);
    t.set_accent2(p.accent2);
    t.set_hi(p.hi);
    t.set_g0(p.grad[0]);
    t.set_g1(p.grad[1]);
    t.set_g2(p.grad[2]);
    // RGB mode turns the accent: the text on it follows (dark on yellow / cyan, white on blue / red)
    t.set_on_accent(p.on_accent);
    t.set_hi_text(p.hi_text);
    t.set_accent_text(p.accent_text);
    logo_live(a, &p);
}

thread_local! {
    /// RGB mode: how far the hues have turned (degrees)
    static TURN: Cell<f32> = const { Cell::new(0.0) };
    /// the colour being picked with the mouse (key, hex): RGB mode stands still meanwhile, so it doesn't fight the mouse
    static DRAG: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
}

/// the cycling colours as they are right now
fn turned(st: &Store) -> Vec<(String, String)> {
    let keys = if st.s("theme") == "custom" { rgb_keys(st) } else { Vec::new() };
    let turn = TURN.with(|t| t.get());
    keys.into_iter()
        .map(|k| {
            let (r, g, b) = parse(&st.s(&k));
            let (h, s, v) = rgb_to_hsv(r, g, b);
            let s = if s < 0.25 { 0.85 } else { s };
            let (r, g, b) = hsv_to_rgb((h + turn) % 360.0, s, v.max(0.35));
            let hx = to_hex(r, g, b);
            (k, hx)
        })
        .collect()
}

/// the theme was just put in from the file: the cycling colours go on from where they were (they flashed back to the
/// saved ones for a moment)
pub fn keep_turning(a: &AppWindow, st: &Store) {
    if a.global::<T>().get_rgb_live() {
        let mut over = turned(st);
        if let Some(d) = DRAG.with(|d| d.borrow().clone()) {
            over.retain(|x| x.0 != d.0);
            over.push(d);
        }
        if !over.is_empty() {
            apply_live(a, st, &over);
        }
    }
}

fn show(a: &AppWindow, st: &Store, key: &str, h: f32, s: f32, v: f32) {
    let cp = a.global::<Cp>();
    let (r, g, b) = hsv_to_rgb(h, s, v);
    let (hr, hg, hbb) = hsv_to_rgb(h, 1.0, 1.0);
    cp.set_h(h);
    cp.set_s(s);
    cp.set_v(v);
    cp.set_cur(col(r, g, b));
    cp.set_hue_color(col(hr, hg, hbb));
    cp.set_r((r * 255.0).round() as i32);
    cp.set_g((g * 255.0).round() as i32);
    cp.set_b((b * 255.0).round() as i32);
    cp.set_rgb(rgb_keys(st).iter().any(|k| k == key));
}

/// Settings > Appearance > Animations: T.motion follows motion.rs (the pick, and Auto's check of the driver)
pub fn motion(app: &AppWindow) {
    let w = app.as_weak();
    crate::motion::install(Box::new(move |on| {
        if let Some(a) = w.upgrade() {
            a.global::<T>().set_motion(on);
        }
    }));
}

pub fn wire(app: &AppWindow, store: Rc<RefCell<Store>>, r: Rc<dyn Fn()>) {
    let cp = app.global::<Cp>();
    {
        let (w, store) = (app.as_weak(), store.clone());
        cp.on_open_at(move |key, x, y| {
            let Some(a) = w.upgrade() else { return };
            let st = store.borrow();
            let (r, g, b) = parse(&st.s(&key));
            let (h, s, v) = rgb_to_hsv(r, g, b);
            let cp = a.global::<Cp>();
            cp.set_key(key.clone());
            cp.set_px(x);
            cp.set_py(y);
            show(&a, &st, &key, h, s, v);
            cp.set_open(true);
        });
    }
    {
        let (w, store, r) = (app.as_weak(), store.clone(), r.clone());
        cp.on_changed(move |h, s, v, fin| {
            let Some(a) = w.upgrade() else { return };
            let key = a.global::<Cp>().get_key().to_string();
            let (cr, cg, cb) = hsv_to_rgb(h, s, v);
            let hex = to_hex(cr, cg, cb);
            show(&a, &store.borrow(), &key, h, s, v);
            if fin {
                DRAG.with(|d| *d.borrow_mut() = None);
                let _ = store.borrow_mut().set(&key, &hex);
                r();
            } else {
                // the cycling colours start again from the one picked, all together
                TURN.with(|t| t.set(0.0));
                DRAG.with(|d| *d.borrow_mut() = Some((key.clone(), hex.clone())));
                apply_live(&a, &store.borrow(), &[(key, hex)]);
            }
        });
    }
    {
        let (w, store, r) = (app.as_weak(), store.clone(), r.clone());
        cp.on_set_rgb(move |cr, cg, cb| {
            let Some(a) = w.upgrade() else { return };
            let key = a.global::<Cp>().get_key().to_string();
            let c = |x: i32| x.clamp(0, 255) as f32 / 255.0;
            let hex = to_hex(c(cr), c(cg), c(cb));
            let _ = store.borrow_mut().set(&key, &hex);
            r();
            let (h, s, v) = rgb_to_hsv(c(cr), c(cg), c(cb));
            show(&a, &store.borrow(), &key, h, s, v);
        });
    }
    {
        let (w, store, r) = (app.as_weak(), store.clone(), r.clone());
        cp.on_toggle_rgb(move || {
            let Some(a) = w.upgrade() else { return };
            let key = a.global::<Cp>().get_key().to_string();
            let mut keys = rgb_keys(&store.borrow());
            let on = if let Some(p) = keys.iter().position(|k| *k == key) {
                keys.remove(p);
                false
            } else {
                keys.push(key.clone());
                true
            };
            let _ = store.borrow_mut().write(&[("theme_rgb", serde_json::json!(keys))]);
            a.global::<Cp>().set_rgb(on);
            r();
            crate::toast(&a, if on { "RGB on - this colour cycles through the rainbow" } else { "RGB off" });
        });
    }
    // RGB mode: the hue turns once every 6 s while the custom theme is shown AND Echo is the window in front.
    // 11 Nov (idle CPU, a user's report: window open = ~1 core on an RTX 5060 / Windows): it was 30 steps a second, and
    // each step restarted the colour fades, so the whole window repainted at the monitor's full rate nonstop. Now:
    // ~30 steps a second (2 deg each, same speed as before: users like how quick it cycles; 10 a second looked
    // steppy), T.rgb-live switches the colour fades off (1 step = 1 repaint), and nothing
    // turns while another window is in front (= while you play), minimized or hidden. The hue continues where it
    // stopped (it only moves while running), so coming back doesn't jump.
    let last = Cell::new(Instant::now());
    let t = slint::Timer::default();
    let w = app.as_weak();
    t.start(slint::TimerMode::Repeated, Duration::from_millis(33), move || {
        let Some(a) = w.upgrade() else { return };
        let st = store.borrow();
        let dt = last.replace(Instant::now()).elapsed().as_secs_f32().min(0.2);
        let keys = if st.s("theme") == "custom" { rgb_keys(&st) } else { Vec::new() };
        let win = a.window();
        let front = win.is_visible() && !win.is_minimized() && {
            use slint::winit_030::WinitWindowAccessor;
            // test hook: ECHO_FX_ANYWAY=1 also turns it without focus (lib_fx.rs - a test copy can't take the focus)
            win.with_winit_window(|w| w.has_focus()).unwrap_or(true) || std::env::var_os("ECHO_FX_ANYWAY").is_some()
        };
        let live = !keys.is_empty() && front;
        let tg = a.global::<T>();
        if tg.get_rgb_live() != live {
            tg.set_rgb_live(live);
        }
        if !live {
            return;
        }
        if DRAG.with(|d| d.borrow().is_some()) {
            if a.global::<Cp>().get_open() {
                return;
            }
            DRAG.with(|d| *d.borrow_mut() = None); // closed while the mouse was still down
        }
        TURN.with(|t| t.set((t.get() + dt * 60.0) % 360.0)); // one turn every 6 s
        let over = turned(&st);
        apply_live(&a, &st, &over);
        // the open picker follows its colour
        let cp = a.global::<Cp>();
        if cp.get_open() {
            if let Some((_, hx)) = over.iter().find(|x| x.0 == cp.get_key().as_str()) {
                let (r, g, b) = parse(hx);
                cp.set_cur(col(r, g, b));
            }
        }
    });
    crate::idle::keep_front(t); // only while Echo is in front
}

#[cfg(test)]
mod tests {
    use crate::settings::{on_colour, theme_vars, THEMES};

    // a highlight of one's own showed on a star and a few buttons only, everything picked stayed in the accent (1 Jan 2027)
    #[test]
    fn what_is_picked_takes_a_highlight_of_ones_own() {
        let own = theme_vars("custom", "#2266ff", "#101010", "#ffcc00");
        assert_eq!((own.pick, own.on_pick), (own.hi, theme_vars("custom", "#ffcc00", "", "").on_accent));
        // none picked, or a ready-made theme that still has one saved: the accent, as before
        for (id, hi) in [("custom", ""), ("custom", "blue"), ("", "#ffcc00"), ("midnight", "#ffcc00"), ("light", "")] {
            let p = theme_vars(id, "#2266ff", "", hi);
            assert_eq!((p.pick, p.on_pick), (p.accent, p.on_accent), "{id} {hi}");
        }
    }

    // the button colour belongs to Echo's violet: any other theme, and a colour somebody picked, keeps its own buttons
    #[test]
    fn only_the_violet_themes_have_their_own_buttons() {
        let own: Vec<&str> = THEMES.iter().map(|t| t.0).filter(|id| *id != "system" && theme_vars(id, "", "", "").act.is_some()).collect();
        assert_eq!(own, ["", "midnight", "light"]);
        assert!(theme_vars("custom", "#7c5cff", "", "").act.is_none());
        // the words on them are white like on the accent, so on_accent fits both
        for id in own {
            assert_eq!(on_colour(super::ACT), on_colour(&theme_vars(id, "", "", "").accent_hex), "{id}");
        }
    }
}
