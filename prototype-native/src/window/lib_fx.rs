//! 9 Nov: Settings > Appearance > Background effect = Echo's bgFx (ui/index.html), ported 1:1:
//! Off / Snow / Stars / Fireflies / Embers / Leaves / Rain / Confetti (31 Dec 2026, not in the old Echo) + "Still" (one frame, never animates). Same particle counts,
//! speeds and colours. ~30 fps; draws NOTHING while Echo isn't in front (focus / minimized / hidden = while you play)
//! and while the player or the editor is open, like Echo. Per PC like Echo's localStorage: kept in
//! %APPDATA%\EchoClip\native_ui.json (was Clipper) (not settings.json - Echo's recorder rewrites that file).
use crate::AppWindow;
use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, Model, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone)]
struct P {
    x: f32,
    y: f32,
    r: f32,
    vx: f32,
    vy: f32,
    p: f32,
    s: f32,
}

#[derive(Default)]
struct State {
    kind: String,
    still: bool,
    parts: Vec<P>,
    size: (f32, f32),
    /// a still picture was drawn for this size / kind already
    drawn: bool,
}

thread_local! {
    static ST: RefCell<State> = RefCell::new(State::default());
    static MODEL: Rc<VecModel<crate::FxPart>> = Rc::new(VecModel::default());
}

fn file() -> std::path::PathBuf {
    crate::settings::path().with_file_name("native_ui.json")
}

/// any other per-PC UI value in native_ui.json (Echo keeps these in its WebView's localStorage)
pub fn ui_get(key: &str) -> serde_json::Value {
    // parsed again only when the file changed
    crate::library::json_cached(&file()).map(|v| v[key].clone()).unwrap_or(serde_json::Value::Null)
}
pub fn ui_set(key: &str, val: serde_json::Value) {
    change(&file(), |v| {
        if val.is_null() {
            v.remove(key);
        } else {
            v.insert(key.into(), val);
        }
    });
}

/// Changes the file in one piece. When it's there and can't be read (another program holds it), nothing is written: every other
/// value in it would be gone. A full drive or a power cut in the middle emptied it the same way (23 Dec 2026).
fn change(p: &std::path::Path, f: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>)) {
    let mut v = match crate::library::read_text(p) {
        Some(s) => serde_json::from_str(&s).unwrap_or_default(),
        None if p.exists() => return,
        None => Default::default(),
    };
    f(&mut v);
    let _ = crate::library::write_atomic(p, &serde_json::to_string_pretty(&v).unwrap_or_default());
}

/// true the first time it's asked for `key` on this PC, then never again. It's written down before the answer, and when that
/// doesn't work the answer is no: better not shown than shown every time.
pub fn once(key: &str) -> bool {
    if ui_get(key) == true {
        return false;
    }
    ui_set(key, true.into());
    ui_get(key) == true
}

fn load() -> (String, bool) {
    let v: serde_json::Value = crate::library::read_text(&file()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    (v["bgfx"].as_str().unwrap_or("").to_string(), v["bgfx_still"].as_bool().unwrap_or(false))
}

fn save(kind: &str, still: bool) {
    change(&file(), |v| {
        v.insert("bgfx".into(), kind.into());
        v.insert("bgfx_still".into(), still.into());
    });
}

/// for settings.rs: (kind, still)
pub fn state() -> (String, bool) {
    ST.with(|s| {
        let s = s.borrow();
        (s.kind.clone(), s.still)
    })
}

/// S.set hook (main.rs): true = it was one of ours ("bgfx" / "bgfx_still")
pub fn set(key: &str, val: &str) -> bool {
    match key {
        "bgfx" | "bgfx_still" => {
            ST.with(|s| {
                let mut s = s.borrow_mut();
                if key == "bgfx" {
                    s.kind = val.to_string();
                } else {
                    s.still = val == "true";
                }
                s.parts.clear(); // made again for the new kind on the next tick
                s.drawn = false;
                save(&s.kind, s.still);
            });
            true
        }
        _ => false,
    }
}

fn rnd(a: f32, b: f32) -> f32 {
    use std::cell::Cell;
    thread_local!(static SEED: Cell<u64> = Cell::new(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64) | 1));
    let x = SEED.with(|s| {
        let mut x = s.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        s.set(x);
        x
    });
    a + (x >> 11) as f32 / (1u64 << 53) as f32 * (b - a)
}

/// Echo's make()
fn make(kind: &str, w: f32, h: f32) -> Vec<P> {
    let n = match kind {
        "stars" => 90,
        "fireflies" => 26,
        "leaves" => 22,
        "confetti" => 60,
        "rain" => 110,
        _ => 70,
    };
    (0..n)
        .map(|_| P {
            x: rnd(0.0, w),
            y: rnd(0.0, h),
            r: match kind {
                "stars" => rnd(0.5, 1.6),
                "fireflies" => rnd(1.5, 3.0),
                "leaves" => rnd(4.0, 7.0),
                "confetti" => rnd(2.5, 4.5),
                _ => rnd(1.0, 2.6),
            },
            vx: if kind == "rain" { -1.2 } else { rnd(-0.3, 0.3) },
            vy: match kind {
                "embers" => -rnd(0.3, 1.0),
                "stars" => 0.0,
                "fireflies" => rnd(-0.3, 0.3),
                "rain" => rnd(9.0, 14.0),
                _ => rnd(0.4, 1.2),
            },
            p: rnd(0.0, std::f32::consts::TAU),
            s: rnd(0.01, 0.04),
        })
        .collect()
}

fn rgba(r: f32, g: f32, b: f32, a: f32) -> slint::Color {
    slint::Color::from_argb_u8((a.clamp(0.0, 1.0) * 255.0) as u8, r as u8, g as u8, b as u8)
}

/// Echo's frame(): move (unless Still) and turn every particle into a shape
fn step(kind: &str, still: bool, parts: &mut [P], w: f32, h: f32, accent: slint::Color) -> Vec<crate::FxPart> {
    let mut out = Vec::with_capacity(parts.len());
    for q in parts.iter_mut() {
        if !still {
            q.x += q.vx;
            q.y += q.vy;
            q.p += q.s;
            if kind == "fireflies" {
                q.vx += rnd(-0.03, 0.03);
                q.vy += rnd(-0.03, 0.03);
                q.vx *= 0.98;
                q.vy *= 0.98;
            }
        }
        if q.y > h + 10.0 {
            q.y = -10.0;
        }
        if q.y < -10.0 {
            q.y = h + 10.0;
        }
        if q.x > w + 10.0 {
            q.x = -10.0;
        }
        if q.x < -10.0 {
            q.x = w + 10.0;
        }
        let dot = |cx: f32, cy: f32, r: f32, col: slint::Color, glow: bool| crate::FxPart {
            x: cx - r,
            y: cy - r,
            w: r * 2.0,
            h: r * 2.0,
            rot: 0.0,
            col,
            glow,
        };
        out.push(match kind {
            "snow" => dot(q.x + q.p.sin() * 6.0, q.y, q.r, rgba(255.0, 255.0, 255.0, 0.8), false),
            "stars" => dot(q.x, q.y, q.r, rgba(255.0, 255.0, 255.0, 0.35 + 0.45 * q.p.sin().abs()), false),
            "fireflies" => dot(q.x, q.y, q.r, rgba(255.0, 228.0, 138.0, 0.4 + 0.5 * q.p.sin().abs()), true),
            "embers" => dot(q.x + q.p.sin() * 4.0, q.y, q.r, rgba(255.0, 120.0 + (q.r * 30.0).floor(), 60.0, 0.5 + 0.4 * q.p.sin()), false),
            // a 1 px streak from (x, y) back along the fall direction (Echo: lineTo(x + vx*1.6, y - vy*1.6))
            "rain" => {
                let (dx, dy) = (q.vx * 1.6, -q.vy * 1.6);
                let len = (dx * dx + dy * dy).sqrt();
                crate::FxPart {
                    x: q.x + dx / 2.0 - 0.5,
                    y: q.y + dy / 2.0 - len / 2.0,
                    w: 1.0,
                    h: len,
                    rot: -dx.atan2(-dy).to_degrees(),
                    col: rgba(180.0, 200.0, 255.0, 0.35),
                    glow: false,
                }
            }
            // a slip of paper that turns: its height goes to nothing and back, its colour comes from its size
            "confetti" => {
                let (rw, rh) = (q.r * 2.0, (q.r * 1.2 * (q.p * 1.7).cos().abs()).max(0.8));
                let (r, g, b) = [(240.0, 199.0, 94.0), (240.0, 110.0, 160.0), (110.0, 140.0, 255.0), (90.0, 210.0, 190.0), (255.0, 244.0, 220.0)][(q.r * 1000.0) as usize % 5];
                crate::FxPart {
                    x: q.x + q.p.sin() * 10.0 - rw / 2.0,
                    y: q.y - rh / 2.0,
                    w: rw,
                    h: rh,
                    rot: q.p.to_degrees() * 0.8,
                    col: rgba(r, g, b, 0.9),
                    glow: false,
                }
            }
            // an ellipse r x r/2.2 in the accent colour, swaying and turning (Echo: alpha .55)
            _ => {
                let (rw, rh) = (q.r * 2.0, q.r / 2.2 * 2.0);
                crate::FxPart {
                    x: q.x + q.p.sin() * 14.0 - rw / 2.0,
                    y: q.y - rh / 2.0,
                    w: rw,
                    h: rh,
                    rot: q.p.to_degrees(),
                    col: accent.with_alpha(0.55),
                    glow: false,
                }
            }
        });
    }
    out
}

pub fn wire(app: &AppWindow) {
    let (kind, still) = load();
    ST.with(|s| {
        let mut s = s.borrow_mut();
        s.kind = kind;
        s.still = still;
    });
    MODEL.with(|m| app.global::<crate::Fx>().set_parts(m.clone().into()));
    let w = app.as_weak();
    let t = slint::Timer::default();
    t.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(33), move || {
        let Some(a) = w.upgrade() else { return };
        tick(&a);
    });
    crate::idle::keep_front(t); // only while Echo is in front
}

fn tick(a: &AppWindow) {
    let fx = a.global::<crate::Fx>();
    let (kind, still) = state();
    let win = a.window();
    // Echo's busy(): not in front (= while you play), or the player / editor is open
    // test hook: ECHO_FX_ANYWAY=1 draws it without focus (a test copy must not take the focus from a running game)
    let focused = win.with_winit_window(|w| w.has_focus()).unwrap_or(true) || std::env::var_os("ECHO_FX_ANYWAY").is_some();
    let busy = kind.is_empty() || !focused || win.is_minimized() || !win.is_visible() || a.get_player_open() || a.global::<crate::Ed>().get_open();
    if busy {
        if fx.get_on() {
            fx.set_on(false);
        }
        return;
    }
    let sz = win.size().to_logical(win.scale_factor());
    let (w, h) = (sz.width, sz.height);
    let bg = a.global::<crate::T>().get_bg();
    fx.set_light((bg.red() as u32 + bg.green() as u32 + bg.blue() as u32) > 3 * 150);
    let accent = a.global::<crate::T>().get_accent2();
    let shapes = ST.with(|s| {
        let mut s = s.borrow_mut();
        if s.parts.is_empty() || (s.size.0 - w).abs() > 1.0 || (s.size.1 - h).abs() > 1.0 {
            // Echo: made again on resize
            s.parts = make(&kind, w, h);
            s.size = (w, h);
            s.drawn = false;
        }
        if still && s.drawn {
            return None;
        }
        s.drawn = true;
        Some(step(&kind, still, &mut s.parts, w, h, accent))
    });
    if let Some(shapes) = shapes {
        MODEL.with(|m| {
            if m.row_count() == shapes.len() {
                for (i, p) in shapes.into_iter().enumerate() {
                    m.set_row_data(i, p);
                }
            } else {
                m.set_vec(shapes);
            }
        });
    }
    if !fx.get_on() {
        fx.set_on(true);
    }
}

#[cfg(test)]
mod confetti_tests {
    use super::*;

    #[test]
    fn it_has_every_colour_and_stands_when_still() {
        let mut parts = make("confetti", 1440.0, 900.0);
        let mut draw = |still: bool| step("confetti", still, &mut parts, 1440.0, 900.0, slint::Color::default());
        let colours: std::collections::HashSet<_> = draw(false).iter().map(|p| (p.col.red(), p.col.green(), p.col.blue())).collect();
        assert!(colours.len() >= 4, "{colours:?}");
        let place = |v: Vec<crate::FxPart>| v.iter().map(|p| (p.x, p.y, p.rot)).collect::<Vec<_>>();
        let (a, b) = (place(draw(true)), place(draw(true)));
        assert!(a == b && a != place(draw(false)));
    }
}

#[cfg(test)]
mod file_tests {
    use super::change;

    #[test]
    fn a_file_that_cant_be_read_is_left_alone() {
        let dir = std::env::temp_dir().join(format!("echo-ui-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("native_ui.json");
        change(&p, |v| drop(v.insert("sort".into(), "name".into())));
        change(&p, |v| drop(v.insert("scale".into(), 1.into())));
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains("sort") && text.contains("scale"));
        // there, but not readable as text (stands for a file another program holds)
        let held = dir.join("held.json");
        let _ = std::fs::create_dir_all(&held);
        change(&held, |v| drop(v.insert("x".into(), 1.into())));
        assert!(held.is_dir() && std::fs::read_dir(&dir).unwrap().count() == 2, "nothing written, nothing left over");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
