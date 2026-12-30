//! "Webcam on top" in the editor's 9:16 (22 Dec 2026): the person puts a box over the webcam that is already in the clip's
//! picture, and the export has that part on top (as tall as the box's shape asks for, about a third) with the game below it.
//! Echo opens no camera for this, it only cuts a part out of the video. The box is kept in the edit (`keep["cam"]`, an older
//! Echo carries it along) and remembered per game, since a webcam sits in the same corner every time.
//! Preview: a small mpv shader draws the clip smaller on the left and the finished 9:16 picture on the right. `Geo` then
//! holds the small clip (boxes, layers and stickers are placed on it as always) and `Geo::out` the finished picture, where
//! the texts, captions and keys are. Without a graphics card there is no shader: the clip keeps its full size, with the box
//! and the game's frame on it, and only the export shows the two put together.
use crate::editor::{BoxFx, Drag, Editor, Geo};
use crate::ed_place::Way;
use serde_json::{json, Value};

/// x, y, width, height
pub type R = (f64, f64, f64, f64);

/// how tall the webcam's part may get (a share of the 9:16 picture); a box that asks for more is cut to fit
const LOW: f64 = 0.2;
const HIGH: f64 = 0.45;
/// the room between the clip and the finished picture in the preview (a share of the picture's width)
const GAP: f64 = 0.014;
/// the smallest box (a share of the picture)
const MIN: f64 = 0.05;

/// the box over the webcam: its top left corner and its size, as shares of the picture
#[derive(Clone, Debug, PartialEq)]
pub struct Cam { pub on: bool, pub x: f64, pub y: f64, pub w: f64, pub h: f64 }

impl Default for Cam {
    /// bottom left, where most people have it
    fn default() -> Cam { Cam { on: true, x: 0.02, y: 0.74, w: 0.24, h: 0.24 } }
}

impl Cam {
    pub fn from_json(v: Option<&Value>) -> Option<Cam> {
        let g = |k: &str| v.and_then(|v| v.get(k)).and_then(|x| x.as_f64()).filter(|x| x.is_finite());
        Some(Cam { on: v?.get("on").and_then(|x| x.as_bool()).unwrap_or(false), x: g("x")?, y: g("y")?, w: g("w")?, h: g("h")? }.tidy())
    }
    pub fn json(&self) -> Value { json!({ "on": self.on, "x": self.x, "y": self.y, "w": self.w, "h": self.h }) }
    /// never smaller than MIN, never outside the picture
    fn tidy(mut self) -> Cam {
        (self.w, self.h) = (self.w.clamp(MIN, 1.0), self.h.clamp(MIN, 1.0));
        (self.x, self.y) = (self.x.clamp(0.0, 1.0 - self.w), self.y.clamp(0.0, 1.0 - self.h));
        self
    }
}

/// what the 9:16 picture is made of, for a clip of shape `a` (width / height)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parts {
    /// how much of the height the webcam takes
    pub top: f64,
    /// what is cut out for it, as shares of the clip's picture (the box, less what doesn't fit)
    pub cam: R,
    /// the game's part, always the clip's full height: its left edge and its width
    pub game: (f64, f64),
}

pub fn parts(c: &Cam, a: f64, place: f64) -> Parts {
    let shape = c.w * a / c.h.max(1e-6); // the box's own width / height
    let top = (9.0 / 16.0 / shape).clamp(LOW, HIGH);
    // the room up there has another shape than the box only past LOW / HIGH: the box's middle is taken then
    let room = 9.0 / 16.0 / top;
    let (w, h) = if shape > room { (c.w * room / shape, c.h) } else { (c.w, c.h * shape / room) };
    let gw = (9.0 / 16.0 / (1.0 - top) / a).min(1.0);
    Parts { top, cam: (c.x + (c.w - w) / 2.0, c.y + (c.h - h) / 2.0, w, h), game: ((place - gw / 2.0).clamp(0.0, 1.0 - gw), gw) }
}

/// the preview's two pictures side by side, as shares of the video area: how big the clip is drawn (left, centred), then the
/// finished picture's left edge and width (its height is the whole area)
fn sides(a: f64) -> (f64, f64, f64) {
    let rw = 9.0 / 16.0 / a;
    (1.0 - rw - GAP, 1.0 - rw, rw)
}

/// the mpv shader for the preview. `zoom` = the zoom boxes at the play head (strength, middle x, y): only the game's part
/// of the finished picture is zoomed, as in the export. The clip beside it stays whole, so the box stays on the webcam.
pub fn shader(p: &Parts, a: f64, zoom: (f64, f64, f64)) -> String {
    let (s, rx, rw) = sides(a);
    let (z, zx, zy) = zoom;
    let lim = 0.5 / z.max(1.0);
    let (zx, zy) = (zx.clamp(lim, 1.0 - lim), zy.clamp(lim, 1.0 - lim));
    let (cx, cy, cw, ch) = p.cam;
    format!("//!HOOK MAIN
//!BIND HOOKED
//!DESC Echo 9:16 with the webcam on top

// a spot of the clip's frame in this file's picture (a file of another shape has black beside it, as in the export)
vec4 pick(vec2 p) {{
    float f = HOOKED_size.x / HOOKED_size.y / {a:.6};
    vec2 q = f > 1.0 ? vec2(p.x, (p.y - 0.5) * f + 0.5) : vec2((p.x - 0.5) / f + 0.5, p.y);
    if (q.x < 0.0 || q.x > 1.0 || q.y < 0.0 || q.y > 1.0) return vec4(0.0, 0.0, 0.0, 1.0);
    return HOOKED_tex(q);
}}

vec2 zoomed(vec2 p) {{ return vec2({zx:.5}, {zy:.5}) + (p - 0.5) / {z:.4}; }}

vec4 hook() {{
    vec2 n = HOOKED_pos;
    if (n.x >= {rx:.6}) {{
        float u = (n.x - {rx:.6}) / {rw:.6};
        if (n.y < {top:.6}) return pick(vec2({cx:.6} + u * {cw:.6}, {cy:.6} + n.y / {top:.6} * {ch:.6}));
        return pick(zoomed(vec2({gx:.6} + u * {gw:.6}, (n.y - {top:.6}) / {low:.6})));
    }}
    vec2 p = vec2(n.x, n.y - {t:.6}) / {s:.6};
    if (p.x <= 1.0 && p.y >= 0.0 && p.y <= 1.0) return pick(p);
    return vec4(0.043, 0.043, 0.059, 1.0);
}}
", top = p.top, low = 1.0 - p.top, gx = p.game.0, gw = p.game.1, t = (1.0 - s) / 2.0)
}

/// the export's end of it: the finished video is split, the webcam's box and the game's part cut out, sized and put on
/// top of each other. `way` = where the game's part stands (ed_place.rs). `from` = the video the webcam is taken from when
/// a zoom changed the main one. The picture comes out at `oh` high at once: sized down for 1080p and up again for 1920 the
/// game would be softer.
pub fn stack(g: &mut Vec<String>, last: &mut String, from: Option<String>, p: &Parts, (w, h): (u32, u32), oh: u32, way: &Way) {
    let even = |x: f64| ((x / 2.0).round() as u32 * 2).max(2);
    let (oh, ow) = (oh / 2 * 2, even(oh as f64 * 9.0 / 16.0));
    let th = even(oh as f64 * p.top);
    let cut = |x: f64, y: f64, cw: f64, ch: f64| {
        let (bw, bh) = (even(cw * w as f64).min(w / 2 * 2), even(ch * h as f64).min(h / 2 * 2));
        let (bx, by) = (((x * w as f64).round() as u32 / 2 * 2).min(w - bw), ((y * h as f64).round() as u32 / 2 * 2).min(h - bh));
        format!("crop={bw}:{bh}:{bx}:{by}")
    };
    let cam = match from {
        Some(f) => f,
        None => {
            g.push(format!("[{last}]split[cgame][ccam]"));
            *last = "cgame".into();
            "ccam".into()
        }
    };
    let (cx, cy, cw, ch) = p.cam;
    g.push(format!("[{cam}]{},scale={ow}:{th}:flags=lanczos,setsar=1[ctop]", cut(cx, cy, cw, ch)));
    g.push(format!("[{last}]{},scale={ow}:{}:flags=lanczos,setsar=1[clow]", way.crop(w, h, even(p.game.1 * w as f64).min(w / 2 * 2)), oh - th));
    g.push("[ctop][clow]vstack=inputs=2[vcam]".into());
    *last = "vcam".into();
}

thread_local! {
    /// the shape mpv was told to show every file in (its address, the value; "" = the file's own)
    static SHAPE: std::cell::RefCell<(usize, String)> = Default::default();
}

/// a piece from a file of another shape fills the video area like the clip while the shader is on (it puts the black beside
/// it back); without it mpv shows each file in its own shape again. The clip stretched to 16:9 (ed_stretch.rs) is shown so too,
/// a piece from another file isn't.
pub fn keep_shape(e: Option<&Editor>, m: &crate::mpv::Mpv) {
    let want = e.filter(|e| e.geo.out.is_some() || (e.stretched() && e.loaded.is_none())).map(|e| format!("{:.6}", e.shape())).unwrap_or_default();
    let addr = m as *const _ as usize;
    SHAPE.with(|s| {
        let mut s = s.borrow_mut();
        if s.0 != addr { *s = (addr, String::new()); }
        if s.1 != want {
            m.set("video-aspect-override", if want.is_empty() { "-1" } else { &want });
            s.1 = want;
        }
    });
}

/// the box last used in this game ("" = no game known), else the usual corner
pub fn remembered(all: &Value, game: &str) -> Cam {
    Cam { on: true, ..Cam::from_json(all.get(game)).unwrap_or_default() }
}

/// the box goes in the list under its game
pub fn remember(all: Value, game: &str, c: &Cam) -> Value {
    let mut m = match all { Value::Object(m) => m, _ => Default::default() };
    m.insert(game.into(), json!({ "x": c.x, "y": c.y, "w": c.w, "h": c.h }));
    Value::Object(m)
}

const KEY: &str = "ed_cam";

/// the open clip's game, None without a library (then nothing is remembered)
fn game_of(e: &Editor) -> Option<String> {
    let lib = crate::LIB.with(|l| l.borrow().clone())?;
    Some(lib.index_of_path(&e.clip).map(|i| lib.clip(i).game.to_string()).unwrap_or_default())
}

fn save(e: &Editor, c: &Cam) {
    if let Some(g) = game_of(e) { crate::lib_fx::ui_set(KEY, remember(crate::lib_fx::ui_get(KEY), &g, c)); }
}

impl Editor {
    /// the switch in the Clip panel: the edit's own box again, else the one last used in this game
    pub fn cam_switch(&mut self, on: bool) {
        let c = self.cam_box().unwrap_or_else(|| game_of(self).map(|g| remembered(&crate::lib_fx::ui_get(KEY), &g)).unwrap_or_default());
        self.set_cam(Cam { on, ..c });
    }

    fn shape(&self) -> f64 { let (w, h) = self.size(); w.max(1) as f64 / h.max(1) as f64 }

    /// 9:16 with the webcam on top is on (a clip that is upright itself has no room for it)
    pub fn cam(&self) -> Option<Cam> {
        self.cam_box().filter(|c| c.on && self.p.vertical.is_some())
    }

    /// the edit's box, also while it's switched off
    pub fn cam_box(&self) -> Option<Cam> {
        Cam::from_json(self.p.keep.get("cam")).filter(|_| self.w > self.h)
    }

    pub fn set_cam(&mut self, c: Cam) { self.p.keep.insert("cam".into(), c.tidy().json()); }

    /// what goes where, with the frame at `place`
    pub fn cam_parts(&self, place: f64) -> Option<Parts> { self.cam().map(|c| parts(&c, self.shape(), place)) }

    /// the video area `full` (Geo as it always was): with the webcam on top the clip gets smaller and the finished picture
    /// stands beside it
    pub fn cam_layout(&self, full: Geo, gpu: bool) -> Geo {
        if !gpu || self.cam().is_none() { return full; }
        let (s, rx, rw) = sides(self.shape());
        Geo { cy: full.cy + full.ch * (1.0 - s) / 2.0, cw: full.cw * s, ch: full.ch * s,
            out: Some((full.cx + full.cw * rx, full.cy, full.cw * rw, full.ch)), ..full }
    }

    /// the preview's shader now, "" = none. While it plays, a zoom or a gliding frame goes in small steps: every new text
    /// is one more shader for mpv to compile.
    pub fn cam_shader(&self, place: f64, zoom: (f64, f64, f64)) -> String {
        let step = |v: f64, n: f64| if self.playing { (v * n).round() / n } else { v };
        let (place, zoom) = (step(place, 100.0), (step(zoom.0, 12.0), step(zoom.1, 50.0), step(zoom.2, 50.0)));
        match self.cam_parts(place).filter(|_| self.geo.out.is_some()) { Some(p) => shader(&p, self.shape(), zoom), None => String::new() }
    }

    /// the game's part of the clip in the preview: left edge and width (window pixels), full height
    pub fn crop_px(&self) -> Option<(f64, f64)> {
        let place = self.place()?;
        let g = self.geo;
        Some(match self.cam_parts(place) {
            Some(p) => (g.cx + p.game.0 * g.cw, p.game.1 * g.cw),
            None => { let f = g.frame(Some(place)); (f.0, f.1) }
        })
    }

    /// the box in the preview
    pub fn cam_px(&self) -> Option<R> {
        let (c, g) = (self.cam()?, self.geo);
        Some((g.cx + c.x * g.cw, g.cy + c.y * g.ch, c.w * g.cw, c.h * g.ch))
    }

    /// where something lying on the clip's picture shows in the preview: on the clip, and again in the finished picture
    /// where that part of the clip went. Each with the area it has to stay inside.
    pub fn places(&self, r: R) -> Vec<(R, R)> {
        let g = self.geo;
        let (Some(o), Some(p)) = (g.out, self.place().and_then(|v| self.cam_parts(v))) else { return vec![(r, (0.0, 0.0, f64::MAX, f64::MAX))] };
        let mut v = vec![(r, (g.cx, g.cy, g.cw, g.ch))];
        let top = o.3 * p.top;
        for (from, to) in [((p.game.0, 0.0, p.game.1, 1.0), (o.0, o.1 + top, o.2, o.3 - top)), (p.cam, (o.0, o.1, o.2, top))] {
            let (kx, ky) = (to.2 / (from.2 * g.cw), to.3 / (from.3 * g.ch));
            let q = (to.0 + (r.0 - g.cx - from.0 * g.cw) * kx, to.1 + (r.1 - g.cy - from.1 * g.ch) * ky, r.2 * kx, r.3 * ky);
            if inside(q, to).is_some() { v.push((q, to)); }
        }
        v
    }

    /// the pictures the preview shows (black gaps and fades cover all of them)
    pub fn pictures(&self) -> Vec<R> {
        let g = self.geo;
        std::iter::once((g.cx, g.cy, g.cw, g.ch)).chain(g.out).collect()
    }

    /// a press on the video: on the box's edge or corner = its size, inside = move it
    pub fn cam_press(&mut self, x: f64, y: f64) -> bool {
        let (Some((bx, by, bw, bh)), Some(orig)) = (self.cam_px(), self.cam()) else { return false };
        let tol = 9.0 * self.geo.sf;
        if x < bx - tol || x > bx + bw + tol || y < by - tol || y > by + bh + tol { return false; }
        let side = |a: f64, lo: f64, len: f64| if (a - lo).abs() <= tol { -1 } else if (a - lo - len).abs() <= tol { 1 } else { 0 };
        self.sel = None;
        self.msel.clear();
        self.drag = Some(Drag::Cam { edge: (side(x, bx, bw), side(y, by, bh)), orig, x0: x, y0: y, pushed: false });
        true
    }

    /// the box follows the mouse: moved, or an edge with the other side staying put
    pub fn cam_drag(&mut self, edge: (i8, i8), orig: &Cam, dx: f64, dy: f64) {
        let (dx, dy) = (dx / self.geo.cw.max(1.0), dy / self.geo.ch.max(1.0));
        if edge == (0, 0) {
            self.set_cam(Cam { x: orig.x + dx, y: orig.y + dy, ..orig.clone() });
            return;
        }
        let pull = |e: i8, at: f64, len: f64, d: f64| match e {
            -1 => { let a = (at + d).clamp(0.0, at + len - MIN); (a, at + len - a) }
            1 => (at, (len + d).clamp(MIN, 1.0 - at)),
            _ => (at, len),
        };
        let ((x, w), (y, h)) = (pull(edge.0, orig.x, orig.w, dx), pull(edge.1, orig.y, orig.h, dy));
        self.set_cam(Cam { x, y, w, h, on: true });
    }

    /// the box was let go: it's the one for this game from now on
    pub fn cam_let_go(&mut self, d: &Option<Drag>) -> bool {
        let Some(Drag::Cam { pushed, .. }) = d else { return false };
        if let Some(c) = self.cam().filter(|_| *pushed) { save(self, &c); }
        true
    }

    /// what 9:16 draws over the clip: everything that won't be in the video darker, the game's frame, the box
    pub fn frame_events(&self, accent: &str) -> Vec<String> {
        let (Some((fx, fw)), g) = (self.crop_px(), self.geo) else { return vec![] };
        let mut dark = vec![(g.cx, g.cy, fx - g.cx, g.ch), (fx + fw, g.cy, g.cx + g.cw - fx - fw, g.ch)];
        let cam = self.cam_px();
        if let Some(c) = cam { dark = dark.into_iter().flat_map(|d| without(d, c)).collect(); }
        let mut ev: Vec<String> = dark.into_iter().filter(|d| d.2 > 0.5 && d.3 > 0.5).map(|d| crate::edrender::rect(d.0, d.1, d.2, d.3, "&H000000&", 0x60)).collect();
        ev.push(crate::edrender::outline(fx, g.cy, fw, g.ch, accent, 2.0 * g.sf));
        if let Some((x, y, w, h)) = cam {
            ev.push(crate::edrender::outline(x, y, w, h, "&HFFFFFF&", 1.5 * g.sf));
            let hs = 8.0 * g.sf;
            for (hx, hy) in [(x, y), (x + w, y), (x, y + h), (x + w, y + h)] {
                ev.push(crate::edrender::rect(hx - hs / 2.0, hy - hs / 2.0, hs, hs, "&HFFFFFF&", 0));
            }
        }
        ev
    }

    /// a colour box as it shows in the preview, on the clip and in the finished picture
    pub fn color_events(&self, r: R, col: &str, alpha: u8) -> Vec<String> {
        self.places(r).into_iter().filter_map(|(q, to)| inside(q, to)).map(|q| crate::edrender::rect(q.0, q.1, q.2, q.3, col, alpha)).collect()
    }

    /// the zoom boxes at the play head: strength, and the middle of what's shown
    pub fn zoom_now(&self) -> (f64, f64, f64) {
        let (mut z, mut cx, mut cy) = (1.0f64, 0.5f64, 0.5f64);
        for b in self.p.boxes.iter().filter(|b| is_zoom(b)) {
            let zf = (1.0 / b.w.max(b.h)).clamp(1.0, 5.0);
            let r = 0.4f64.min((b.end - b.start) / 2.0);
            let ramp = ((self.t - b.start) / r).min((b.end - self.t) / r).clamp(0.0, 1.0);
            z += (zf - 1.0) * ramp;
            cx += (b.x.clamp(0.0, 1.0) - 0.5) * ramp;
            cy += (b.y.clamp(0.0, 1.0) - 0.5) * ramp;
        }
        (z, cx, cy)
    }
}

/// a zoom box that does something
pub fn is_zoom(b: &BoxFx) -> bool { b.kind == "zoom" && b.end - b.start >= 0.2 && b.w > 0.0 && b.h > 0.0 }

/// the part of `r` inside `to`
fn inside(r: R, to: R) -> Option<R> {
    let (x, y) = (r.0.max(to.0), r.1.max(to.1));
    let (w, h) = ((r.0 + r.2).min(to.0 + to.2) - x, (r.1 + r.3).min(to.1 + to.3) - y);
    (w > 0.0 && h > 0.0).then_some((x, y, w, h))
}

/// the part of a picture that is drawn: what's left out on its left and top, then the width and height that stay
pub type Cut = (u32, u32, u32, u32);

/// a picture's place in whole pixels (x, y, w, h) and its part inside the area it has to stay in and mpv's screen (mpv
/// refuses a bitmap that starts outside). None = nothing of it shows, or it's bigger than `max`.
pub fn cut((q, to): (R, R), max: u32) -> Option<(i32, i32, u32, u32, Cut)> {
    let (x, y, w, h) = (q.0.round() as i32, q.1.round() as i32, q.2.round().max(2.0) as u32, q.3.round().max(2.0) as u32);
    if w > max || h > max { return None; }
    let side = |at: i32, len: u32, lo: f64, room: f64| {
        let (a, b) = ((lo.round().max(0.0) as i32 - at).max(0), ((lo + room).min(1e6).round() as i32 - at).min(len as i32));
        (b > a).then_some((a as u32, (b - a) as u32))
    };
    let ((cx, vw), (cy, vh)) = (side(x, w, to.0, to.2)?, side(y, h, to.1, to.3)?);
    Some((x, y, w, h, (cx, cy, vw, vh)))
}

/// `r` without `hole`: up to four pieces
fn without(r: R, hole: R) -> Vec<R> {
    let Some(c) = inside(hole, r) else { return vec![r] };
    let (right, low) = (c.0 + c.2, c.1 + c.3);
    [(r.0, r.1, r.2, c.1 - r.1), (r.0, low, r.2, r.1 + r.3 - low), (r.0, c.1, c.0 - r.0, c.3), (right, c.1, r.0 + r.2 - right, c.3)]
        .into_iter().filter(|p| p.2 > 0.01 && p.3 > 0.01).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HD: f64 = 16.0 / 9.0;

    fn ed() -> Editor {
        let mut e = Editor::new("/c/a.mp4".into(), "a".into(), 20.0, 1920, 1080);
        e.p.vertical = Some(0.5);
        e.geo = Geo { ow: 1600.0, oh: 900.0, cx: 0.0, cy: 0.0, cw: 1600.0, ch: 900.0, sf: 1.0, out: None };
        e
    }

    #[test]
    fn a_wide_webcam_takes_about_a_third() {
        let p = parts(&Cam { on: true, x: 0.0, y: 0.75, w: 0.25, h: 0.25 }, HD, 0.5);
        assert!((p.top - 0.3164).abs() < 0.001, "{}", p.top);
        assert_eq!(p.cam, (0.0, 0.75, 0.25, 0.25), "nothing of the box is cut off");
        // the game's part has the shape of the room under the webcam: 9 wide, 16 * 0.684 high
        assert!((p.game.1 * HD - 9.0 / (16.0 * (1.0 - p.top))).abs() < 1e-9);
        assert!((p.game.0 + p.game.1 / 2.0 - 0.5).abs() < 1e-9);
    }

    #[test]
    fn a_tall_or_a_flat_box_is_cut_to_the_room_it_gets() {
        for (w, h) in [(0.1, 0.6), (0.8, 0.1)] {
            let p = parts(&Cam { on: true, x: 0.1, y: 0.2, w, h }, HD, 0.5);
            assert!((LOW..=HIGH).contains(&p.top));
            let shape = p.cam.2 * HD / p.cam.3;
            assert!((shape - 9.0 / 16.0 / p.top).abs() < 1e-6, "never stretched: {shape}");
            assert!(p.cam.2 <= w + 1e-9 && p.cam.3 <= h + 1e-9);
            assert!((p.cam.0 + p.cam.2 / 2.0 - 0.1 - w / 2.0).abs() < 1e-9, "its middle");
        }
    }

    #[test]
    fn the_games_frame_stays_in_the_picture() {
        let c = Cam::default();
        for a in [HD, 21.0 / 9.0, 4.0 / 3.0, 1.1] {
            for place in [0.0, 0.5, 1.0] {
                let p = parts(&c, a, place);
                assert!(p.game.0 >= 0.0 && p.game.0 + p.game.1 <= 1.0 + 1e-9, "{a} {place}");
            }
        }
    }

    #[test]
    fn the_box_is_kept_in_the_edit_and_an_old_edit_has_none() {
        let mut e = ed();
        assert_eq!(e.cam(), None);
        assert_eq!(e.crop_px(), Some((1600.0 * 0.5 - 900.0 * 9.0 / 32.0, 900.0 * 9.0 / 16.0)), "9:16 as it was");
        e.set_cam(Cam { on: true, x: 0.9, y: 0.0, w: 0.25, h: 0.25 });
        let c = e.cam().expect("on");
        assert_eq!((c.x, c.w), (0.75, 0.25), "pushed back into the picture");
        let back = crate::editor::Proj::from_state(&e.p.state_json(), 20.0);
        assert_eq!(back, e.p);
        e.p.vertical = None;
        assert_eq!(e.cam(), None, "only in 9:16");
        assert!(e.cam_box().is_some());
        e.p.vertical = Some(0.5);
        (e.w, e.h) = (1080, 1920);
        assert_eq!(e.cam(), None, "an upright clip has no room for it");
    }

    #[test]
    fn each_game_has_its_own_box() {
        let all = remember(Value::Null, "Minecraft", &Cam { on: true, x: 0.7, y: 0.0, w: 0.3, h: 0.3 });
        let all = remember(all, "", &Cam { on: false, x: 0.0, y: 0.0, w: 0.2, h: 0.2 });
        assert_eq!(remembered(&all, "Minecraft"), Cam { on: true, x: 0.7, y: 0.0, w: 0.3, h: 0.3 });
        assert_eq!(remembered(&all, "").w, 0.2);
        assert_eq!(remembered(&all, "Overwatch 2"), Cam::default());
        assert_eq!(remembered(&Value::Null, "x"), Cam::default());
    }

    #[test]
    fn the_preview_stands_beside_the_clip() {
        let mut e = ed();
        e.set_cam(Cam::default());
        assert_eq!(e.cam_layout(e.geo, false).out, None, "no graphics card: the clip as it was");
        let g = e.cam_layout(e.geo, true);
        let o = g.out.expect("the finished picture");
        assert!((o.2 / o.3 - 9.0 / 16.0).abs() < 1e-6 && o.3 == 900.0 && (o.0 + o.2 - 1600.0).abs() < 1e-6);
        assert!((g.cw / g.ch - HD).abs() < 1e-6 && g.cx + g.cw < o.0, "the clip keeps its shape and ends before it");
        assert_eq!(g.frame(Some(0.5)), (o.0, o.2, o.3), "the texts go on the finished picture");
        assert_eq!(g.frame(None).1, g.cw);
    }

    #[test]
    fn what_lies_on_the_clip_lands_in_the_right_part() {
        let mut e = ed();
        e.set_cam(Cam { on: true, x: 0.0, y: 0.75, w: 0.25, h: 0.25 });
        e.geo = e.cam_layout(e.geo, true);
        let (g, o) = (e.geo, e.geo.out.unwrap());
        // exactly the webcam's box: all of the top
        let v = e.places(e.cam_px().unwrap());
        assert_eq!(v.len(), 2);
        let top = o.3 * parts(&e.cam().unwrap(), HD, 0.5).top;
        for (a, b) in [(v[1].0 .0, o.0), (v[1].0 .1, o.1), (v[1].0 .2, o.2), (v[1].0 .3, top)] { assert!((a - b).abs() < 0.01, "{a} {b}"); }
        // the clip's middle: the middle of the lower part
        let v = e.places((g.cx + g.cw / 2.0 - 5.0, g.cy + g.ch / 2.0 - 5.0, 10.0, 10.0));
        assert_eq!(v.len(), 2);
        assert!((v[1].0 .0 + v[1].0 .2 / 2.0 - o.0 - o.2 / 2.0).abs() < 0.01 && (v[1].0 .1 + v[1].0 .3 / 2.0 - top - (o.3 - top) / 2.0).abs() < 0.01);
        // the top right corner: not in the video
        assert_eq!(e.places((g.cx + g.cw - 20.0, g.cy, 20.0, 20.0)).len(), 1);
    }

    #[test]
    fn a_picture_is_cut_to_its_area() {
        let all = (0.0, 0.0, f64::MAX, f64::MAX);
        assert_eq!(cut(((10.0, 20.0, 30.0, 40.0), all), 100), Some((10, 20, 30, 40, (0, 0, 30, 40))));
        assert_eq!(cut(((-10.0, -5.0, 30.0, 40.0), all), 100), Some((-10, -5, 30, 40, (10, 5, 20, 35))), "off the screen at the left and top");
        assert_eq!(cut(((90.0, 20.0, 30.0, 40.0), (50.0, 30.0, 50.0, 10.0)), 100), Some((90, 20, 30, 40, (0, 10, 10, 10))));
        assert_eq!(cut(((90.0, 20.0, 30.0, 40.0), (0.0, 0.0, 50.0, 100.0)), 100), None);
        assert_eq!(cut(((0.0, 0.0, 300.0, 40.0), all), 100), None);
    }

    #[test]
    fn the_box_moves_and_its_edges_pull() {
        let mut e = ed();
        e.set_cam(Cam { on: true, x: 0.25, y: 0.25, w: 0.25, h: 0.5 });
        assert!(!e.cam_press(100.0, 100.0), "beside it");
        assert!(e.cam_press(600.0, 450.0));
        assert!(matches!(e.drag, Some(Drag::Cam { edge: (0, 0), .. })));
        assert!(e.cam_press(400.0, 225.0));
        assert!(matches!(e.drag, Some(Drag::Cam { edge: (-1, -1), .. })));
        let c = e.cam().unwrap();
        e.cam_drag((-1, -1), &c, 160.0, 90.0);
        let n = e.cam().unwrap();
        assert!((n.x - 0.35).abs() < 1e-9 && (n.w - 0.15).abs() < 1e-9 && (n.y + n.h - 0.75).abs() < 1e-9, "the other corner stays: {n:?}");
        e.cam_drag((1, 0), &c, 9999.0, 0.0);
        assert!((e.cam().unwrap().w - 0.75).abs() < 1e-9);
        e.cam_drag((0, 0), &c, -9999.0, 9999.0);
        assert_eq!((e.cam().unwrap().x, e.cam().unwrap().y), (0.0, 0.5));
        e.cam_drag((-1, 0), &c, 9999.0, 0.0);
        assert!((e.cam().unwrap().w - MIN).abs() < 1e-9);
    }

    #[test]
    fn the_darker_part_leaves_the_webcam_out() {
        let area = |v: &[R]| v.iter().map(|r| r.2 * r.3).sum::<f64>();
        let v = without((0.0, 0.0, 100.0, 100.0), (10.0, 20.0, 30.0, 40.0));
        assert_eq!(area(&v), 10000.0 - 1200.0);
        assert!(v.iter().all(|r| inside(*r, (10.0, 20.0, 30.0, 40.0)).is_none()));
        assert_eq!(without((0.0, 0.0, 10.0, 10.0), (50.0, 50.0, 5.0, 5.0)), vec![(0.0, 0.0, 10.0, 10.0)]);
        assert!(without((0.0, 0.0, 10.0, 10.0), (-5.0, -5.0, 50.0, 50.0)).is_empty());
    }

    #[test]
    fn the_exports_parts_have_even_sizes_that_add_up() {
        for (w, h, oh) in [(1920, 1080, 1080), (2560, 1440, 1920), (1280, 720, 1920), (3440, 1440, 1080), (1366, 768, 768)] {
            let p = parts(&Cam::default(), w as f64 / h as f64, 0.3);
            let (mut g, mut last) = (vec![], "vc".to_string());
            stack(&mut g, &mut last, None, &p, (w, h), oh, &Way::still(0.3));
            assert_eq!(last, "vcam");
            let nums = |s: &str, k: &str| s.split(k).nth(1).unwrap().split([':', ',']).take(4).filter_map(|x| x.parse::<u32>().ok()).collect::<Vec<_>>();
            let (top, low) = (nums(&g[1], "scale="), nums(&g[2], "scale="));
            assert_eq!(top[0], low[0]);
            assert_eq!(top[1] + low[1], oh);
            for s in [&g[1], &g[2]] {
                let c = nums(s, "crop=");
                assert!(c.iter().all(|x| x % 2 == 0) && c[0] + c[2] <= w && c[1] + c[3] <= h, "{s}");
            }
        }
    }

    #[test]
    fn playing_makes_few_shaders_and_a_still_picture_an_exact_one() {
        let mut e = ed();
        e.set_cam(Cam::default());
        assert_eq!(e.cam_shader(0.5, (1.0, 0.5, 0.5)), "", "no room made for it: no shader");
        e.geo = e.cam_layout(e.geo, true);
        let count = |e: &Editor| (0..60).map(|i| e.cam_shader(0.5, (1.0 + i as f64 / 60.0, 0.5, 0.5))).collect::<std::collections::HashSet<_>>().len();
        assert_eq!(count(&e), 60);
        e.playing = true;
        assert!(count(&e) <= 13);
    }

    #[test]
    fn a_zoom_leaves_the_webcam_alone() {
        let p = parts(&Cam::default(), HD, 0.5);
        let s = shader(&p, HD, (2.0, 0.9, 0.5));
        assert!(s.contains("vec2(0.75000, 0.50000) + (p - 0.5) / 2.0000"), "held inside the picture");
        assert_eq!(s.matches("return pick(zoomed(").count(), 1, "only the game's part");
        assert!(!s.contains("PARAM"));
        let (mut g, mut last) = (vec![], "vz".to_string());
        stack(&mut g, &mut last, Some("camin".into()), &p, (1920, 1080), 1080, &Way::still(0.5));
        assert!(g[0].starts_with("[camin]crop=") && g[1].starts_with("[vz]crop="));
    }
}
