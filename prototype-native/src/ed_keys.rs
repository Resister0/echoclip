//! Keys on clips in the editor and its exports (22 Dec 2026). The keys the clip noted (keys.rs) are drawn with libass in
//! both: over the preview at the play head's moment, and as timed lines in the export's texts script, so what the editor
//! shows is what the file gets. The look is the one from Settings (keys.slint draws the same three in the player); the
//! edit itself keeps whether they show, on which side and how big (`keep["keys"]`, an older Echo carries it along).
//! Times: a key is first turned into when it was held inside each piece, in the piece's own output time, so a slow or a
//! reversed piece shows the right keys.
use crate::editor::{ass_family, ass_k, Editor, Seg};
use crate::keys::{self, Ev};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// a key held from .1 to .2, in seconds from the piece's start
pub type Held = (u8, f64, f64);

/// what the edit says about its keys
#[derive(Clone, Debug, PartialEq)]
pub struct Layer { pub on: bool, pub side: char, pub size: f64 }

impl Layer {
    pub fn from_json(v: Option<&Value>) -> Layer {
        let g = |k: &str| v.and_then(|v| v.get(k));
        Layer {
            on: g("on").and_then(|x| x.as_bool()).unwrap_or(true),
            side: match g("side").and_then(|x| x.as_str()) { Some("c") => 'c', Some("r") => 'r', _ => 'l' },
            size: g("size").and_then(|x| x.as_f64()).unwrap_or(1.0).clamp(0.6, 1.6),
        }
    }
    fn json(&self) -> Value { json!({ "on": self.on, "side": self.side.to_string(), "size": self.size }) }
}

thread_local! {
    /// the open clip's notes, read once per clip
    static NOTES: std::cell::RefCell<(PathBuf, Rc<Vec<Ev>>)> = std::cell::RefCell::new((PathBuf::new(), Rc::new(vec![])));
}

/// the editor closed: a trim in the player (Replace) or a new recording under this name has other keys, or none
pub fn forget() {
    NOTES.with(|n| *n.borrow_mut() = Default::default());
}

fn notes(clip: &Path) -> Rc<Vec<Ev>> {
    NOTES.with(|n| {
        let mut n = n.borrow_mut();
        if n.0 != clip { *n = (clip.to_path_buf(), Rc::new(keys::read(clip, &crate::library::find_clips_dir().join(".thumbs")))); }
        n.1.clone()
    })
}

/// the notes as held keys inside one piece. A freeze frame holds what was down at its moment; a piece from another file
/// or without its picture has none.
pub fn held(ev: &[Ev], s: &Seg) -> Vec<Held> {
    if s.src().is_some() || s.vhide() { return vec![]; }
    let len = s.end - s.start;
    let mut out = vec![];
    for id in 0..21u8 {
        let mut down: Option<f64> = None;
        let mut spans: Vec<(f64, f64)> = vec![];
        for e in ev.iter().filter(|e| e.1 == id) {
            if e.2 { down = down.or(Some(e.0 as f64)); } else if let Some(d) = down.take() { spans.push((d, e.0 as f64)); }
        }
        if let Some(d) = down { spans.push((d, f64::MAX)); }
        for (a, b) in spans {
            if s.freeze() {
                if a <= s.start && b > s.start { out.push((id, 0.0, len)); }
                continue;
            }
            let (a, b) = ((a - s.start).max(0.0), (b - s.start).min(len));
            if b <= a { continue; }
            let (a, b) = if s.rev() { (len - b, len - a) } else { (a, b) };
            let sp = s.speed.clamp(0.1, 4.0);
            out.push((id, a / sp, b / sp));
        }
    }
    out.sort_by(|a, b| a.1.total_cmp(&b.1));
    out
}

/// held keys back as notes, for keys.rs' working out at a moment
fn as_notes(h: &[Held]) -> Vec<Ev> {
    let mut v: Vec<Ev> = h.iter().flat_map(|k| [(k.1 as f32, k.0, true), (k.2 as f32, k.0, false)]).collect();
    // let go before pressed again at the same moment
    v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
    v
}

// ---------- drawing: libass shapes, the sizes of keys.slint times u ----------

/// where the layer sits: its left top corner, and the size of one of keys.slint's pixels
#[derive(Clone, Copy)]
struct Pen { x: f64, y: f64, u: f64 }

fn alpha(a: f64) -> u8 { ((1.0 - a.clamp(0.0, 1.0)) * 255.0).round() as u8 }

/// a rounded box as an ASS drawing
fn round_box(w: f64, h: f64, r: f64) -> String {
    let r = r.min(w / 2.0).min(h / 2.0);
    let k = r * 0.45; // where a quarter circle's handles sit, from the corner
    format!("m {r:.1} 0 l {a:.1} 0 b {b:.1} 0 {w:.1} {k:.1} {w:.1} {r:.1} l {w:.1} {c:.1} b {w:.1} {d:.1} {b:.1} {h:.1} {a:.1} {h:.1} l {r:.1} {h:.1} b {k:.1} {h:.1} 0 {d:.1} 0 {c:.1} l 0 {r:.1} b 0 {k:.1} {k:.1} 0 {r:.1} 0",
        a = w - r, b = w - k, c = h - r, d = h - k)
}

/// a filled drawing at x, y; `edge` = its thin light line
fn fill(x: f64, y: f64, col: &str, a: f64, edge: f64, path: &str) -> String {
    let line = if edge > 0.0 { format!("\\bord{edge:.1}\\3c&HFFFFFF&\\3a&HD1&") } else { "\\bord0".into() };
    format!("{{\\an7\\pos({x:.1},{y:.1})\\p1\\shad0\\blur0{line}\\1c{col}\\1a&H{:02X}&}}{path}{{\\p0}}", alpha(a))
}

fn word(cx: f64, cy: f64, px: f64, col: &str, a: f64, s: &str) -> String {
    format!("{{\\an5\\pos({cx:.1},{cy:.1})\\fn{}\\b1\\fs{:.1}\\bord0\\shad0\\blur0\\q2\\1c{col}\\1a&H{:02X}&}}{s}", ass_family(), px * ass_k(), alpha(a))
}

const DARK: &str = "&H0E0B0B&";
const INK: &str = "&H141010&";
const WHITE: &str = "&HFFFFFF&";

/// one key: dark and see-through, or white while it's down
fn cap(p: Pen, x: f64, y: f64, w: f64, h: f64, label: &str, down: bool) -> Vec<String> {
    let u = p.u;
    let (px, py) = (p.x + x * u, p.y + y * u);
    let (cx, cy) = (px + w * u / 2.0, py + (h / 2.0 + if down { 2.0 } else { 0.0 }) * u);
    let (col, a) = if down { (INK, 1.0) } else { (WHITE, 0.79) };
    let mut v = vec![fill(px, py, if down { WHITE } else { DARK }, if down { 1.0 } else { 0.55 }, if down { 0.0 } else { (0.8 * u).max(0.6) }, &round_box(w * u, h * u, 8.0 * u))];
    if label == "␣" {
        // drawn: not every font has it
        let (bw, bh, t) = (14.0 * u, 5.0 * u, (1.6 * u).max(1.0));
        v.push(fill(cx - bw / 2.0, cy - bh / 2.0, col, a, 0.0, &format!("m 0 0 l {t:.1} 0 {t:.1} {i:.1} {j:.1} {i:.1} {j:.1} 0 {bw:.1} 0 {bw:.1} {bh:.1} 0 {bh:.1}", i = bh - t, j = bw - t)));
    } else {
        v.push(word(cx, cy, 15.0 * u, col, a, label));
    }
    v
}

/// the little keyboard: x, y, width, word, key id
const BOARD: [(f64, f64, f64, &str, u8); 10] = [
    (69.0, 0.0, 42.0, "Q", 7), (116.0, 0.0, 42.0, "W", 0), (163.0, 0.0, 42.0, "E", 8), (210.0, 0.0, 42.0, "R", 9),
    (0.0, 47.0, 64.0, "Shift", 5), (82.0, 47.0, 42.0, "A", 1), (129.0, 47.0, 42.0, "S", 2), (176.0, 47.0, 42.0, "D", 3),
    (0.0, 94.0, 64.0, "Ctrl", 6), (82.0, 94.0, 136.0, "Space", 4),
];
/// "With a trail": a lane's width, the space between, the bars' room, the keys' height
const LANE: (f64, f64, f64, f64) = (38.0, 5.0, 120.0, 34.0);
const LANE_WORDS: [&str; 7] = ["W", "A", "S", "D", "␣", "M1", "M2"];

/// the mouse's body, or one of its buttons lit
fn mouse(p: Pen, lit: Option<u8>) -> Vec<String> {
    let u = p.u;
    let (x, y) = (p.x + 228.0 * u, p.y + 46.0 * u);
    let (r, h) = (31.0 * u, 42.0 * u);
    let k = r * 0.45;
    let wheel = |a: f64| fill(x + 28.0 * u, y + 15.0 * u, WHITE, a, 0.0, &round_box(6.0 * u, 15.0 * u, 3.0 * u));
    match lit {
        None => {
            let line = |lx: f64, ly: f64, w: f64, h: f64| fill(lx, ly, WHITE, 0.18, 0.0, &round_box(w, h, 0.0));
            let t = (0.8 * u).max(0.6);
            vec![fill(x, y, DARK, 0.55, t, &round_box(62.0 * u, 90.0 * u, r)), line(x + r - t / 2.0, y, t, h), line(x, y + h, 62.0 * u, t), wheel(0.44)]
        }
        Some(16) => vec![fill(x, y, WHITE, 1.0, 0.0, &format!("m {r:.1} 0 l {r:.1} {h:.1} 0 {h:.1} 0 {r:.1} b 0 {k:.1} {k:.1} 0 {r:.1} 0"))],
        Some(17) => vec![fill(x + r, y, WHITE, 1.0, 0.0, &format!("m 0 0 b {b:.1} 0 {r:.1} {k:.1} {r:.1} {r:.1} l {r:.1} {h:.1} 0 {h:.1}", b = r - k))],
        Some(18) => vec![wheel(1.0)],
        _ => vec![],
    }
}

/// a key of "Only what's pressed": its width in keys.slint's pixels
fn chip_w(label: &str) -> f64 { crate::editor::text_em(label) * 14.0 + 24.0 }

/// how wide a look is (keys.slint's pixels), for the side it stands on
fn wide(look: &str, chips: &[(u8, f32)]) -> f64 {
    match look {
        "pressed" => chips.iter().map(|c| chip_w(&keys::label(c.0)) + 6.0).sum::<f64>() - if chips.is_empty() { 0.0 } else { 6.0 },
        "lanes" => 7.0 * LANE.0 + 6.0 * LANE.1,
        _ => 290.0,
    }
}

/// where the layer goes in a picture w x h at 0, 0
fn pen(l: &Layer, w: f64, h: f64, wide: f64, high: f64) -> Pen {
    let u = w.max(h * 1.3) / 1216.0 * l.size;
    // the right side stays above Echo's watermark
    let bottom = if l.side == 'r' { 0.88 } else { 0.955 };
    let x = match l.side { 'c' => (w - wide * u) / 2.0, 'r' => w * 0.97 - wide * u, _ => w * 0.03 };
    Pen { x, y: h * bottom - high * u, u }
}

/// one line of the script: from, to (seconds from the piece's start), its drawing
type Line = (f64, f64, String);

/// everything for one piece of `len` seconds, as timed lines
fn timed(look: &str, l: &Layer, h: &[Held], len: f64, w: f64, hh: f64) -> Vec<Line> {
    let mut out: Vec<Line> = vec![];
    let mut put = |a: f64, b: f64, v: Vec<String>| { let b = b.min(len); if b - a > 0.004 { out.extend(v.into_iter().map(|s| (a, b, s))); } };
    match look {
        "pressed" => {
            let ev = as_notes(h);
            let fade = keys::FADE as f64;
            let mut cuts: Vec<f64> = h.iter().flat_map(|k| [k.1, k.2, k.2 + fade]).chain([0.0, len]).filter(|t| (0.0..=len).contains(t)).collect();
            cuts.sort_by(f64::total_cmp);
            cuts.dedup_by(|a, b| (*a - *b).abs() < 0.005);
            for c in cuts.windows(2) {
                let at = |t: f64| keys::state_at(&ev, t as f32);
                let (mid, since) = at((c[0] + c[1]) / 2.0);
                let (a0, a1) = (at(c[0] + 0.002).0, at(c[1] - 0.002).0);
                let chips = keys::shown(&mid, &since);
                let p = pen(l, w, hh, wide(look, &chips), 34.0);
                let ms = ((c[1] - c[0]) * 1000.0).round() as i64;
                let mut x = 0.0;
                for (id, _) in &chips {
                    let (from, to) = (a0[*id as usize] as f64, a1[*id as usize] as f64);
                    let v = chip(p, x, *id, from).into_iter().zip(chip(p, x, *id, to)).map(|(s, e)| if from == to { s } else { fading(&s, &e, ms) }).collect();
                    put(c[0], c[1], v);
                    x += chip_w(&keys::label(*id)) + 6.0;
                }
            }
        }
        "lanes" => {
            let p = pen(l, w, hh, wide(look, &[]), LANE.2 + LANE.3);
            for i in 0..7 { put(0.0, len, lane_cap(p, i, false)); }
            for k in h {
                let Some(i) = keys::LANES.iter().position(|x| *x == k.0) else { continue };
                put(k.1, k.2, lane_cap(p, i, true));
                put(k.1, k.2 + keys::SPAN as f64, vec![rising(p, i, k, len)]);
            }
        }
        _ => {
            let p = pen(l, w, hh, wide(look, &[]), 136.0);
            for c in BOARD { put(0.0, len, cap(p, c.0, c.1, c.2, 42.0, c.3, false)); }
            put(0.0, len, mouse(p, None));
            for k in h {
                match BOARD.iter().find(|c| c.4 == k.0) {
                    Some(c) => put(k.1, k.2, cap(p, c.0, c.1, c.2, 42.0, c.3, true)),
                    None => put(k.1, k.2, mouse(p, Some(k.0))),
                }
            }
        }
    }
    out
}

fn lane_cap(p: Pen, i: usize, down: bool) -> Vec<String> { cap(p, i as f64 * (LANE.0 + LANE.1), LANE.2, LANE.0, LANE.3, LANE_WORDS[i], down) }

fn chip(p: Pen, x: f64, id: u8, a: f64) -> Vec<String> {
    let label = keys::label(id);
    let w = chip_w(&label);
    vec![
        fill(p.x + x * p.u, p.y, DARK, 0.72 * a, 0.0, &round_box(w * p.u, 34.0 * p.u, 8.0 * p.u)),
        word(p.x + (x + w / 2.0) * p.u, p.y + 17.0 * p.u, 14.0 * p.u, WHITE, a, &crate::edrender::ass_escape(&label)),
    ]
}

/// a drawing that goes from its look `s` to the same one with `e`'s alpha in `ms`
fn fading(s: &str, e: &str, ms: i64) -> String {
    let tag = |x: &str| x.find("\\1a&H").map(|i| x[i..i + 8].to_string());
    match (tag(e), s.find('}')) {
        (Some(to), Some(end)) => format!("{}\\t(0,{ms},{to}){}", &s[..end], &s[end..]),
        _ => s.to_string(),
    }
}

/// a press in "With a trail": a bar that comes out of its key and rises; the room above the keys cuts it off
fn rising(p: Pen, i: usize, k: &Held, len: f64) -> String {
    let (u, span) = (p.u, keys::SPAN as f64);
    let v = LANE.2 * u / span;
    let x = p.x + (i as f64 * (LANE.0 + LANE.1) + 4.0) * u;
    let (w, h) = ((LANE.0 - 8.0) * u, ((k.2 - k.1) * v - 3.0 * u).max(5.0 * u));
    let (floor, end) = (p.y + LANE.2 * u, (k.2 + span).min(len));
    let (t0, t1) = (((k.2 - k.1) * 1000.0).round() as i64, ((k.2 - k.1 + span) * 1000.0).round() as i64);
    format!("{{\\an7\\move({x:.1},{floor:.1},{x:.1},{:.1})\\clip({:.0},{:.0},{:.0},{floor:.0})\\p1\\bord0\\shad0\\blur0\\1c{WHITE}\\1a&H{:02X}&\\t({t0},{t1},\\1a&H{:02X}&)}}{}{{\\p0}}",
        floor - (end - k.1) * v, x - 1.0, p.y, x + w + 1.0, alpha(0.85), alpha(0.25), round_box(w, h, 8.0 * u))
}

/// the same at one moment, for the preview
fn still(look: &str, l: &Layer, h: &[Held], t: f64, w: f64, hh: f64) -> Vec<String> {
    let ev = as_notes(h);
    let (a, since) = keys::state_at(&ev, t as f32);
    let down = |id: u8| a[id as usize] >= 0.99;
    let mut out = vec![];
    match look {
        "pressed" => {
            let chips = keys::shown(&a, &since);
            let p = pen(l, w, hh, wide(look, &chips), 34.0);
            let mut x = 0.0;
            for (id, a) in chips { out.extend(chip(p, x, id, a as f64)); x += chip_w(&keys::label(id)) + 6.0; }
        }
        "lanes" => {
            let p = pen(l, w, hh, wide(look, &[]), LANE.2 + LANE.3);
            for (i, y0, y1) in keys::bars(&ev, t as f32) {
                let (y0, y1) = (y0 as f64, y1 as f64);
                let bh = ((LANE.2 * (y0 - y1) - 3.0) * p.u).max(5.0 * p.u);
                out.push(fill(p.x + (i as f64 * (LANE.0 + LANE.1) + 4.0) * p.u, p.y + LANE.2 * (1.0 - y0) * p.u, WHITE, 0.25 + 0.6 * (1.0 - y1), 0.0, &round_box((LANE.0 - 8.0) * p.u, bh, 8.0 * p.u)));
            }
            for (i, id) in keys::LANES.iter().enumerate() { out.extend(lane_cap(p, i, down(*id))); }
        }
        _ => {
            let p = pen(l, w, hh, wide(look, &[]), 136.0);
            for c in BOARD { out.extend(cap(p, c.0, c.1, c.2, 42.0, c.3, down(c.4))); }
            out.extend(mouse(p, None));
            for id in 16..19 { if down(id) { out.extend(mouse(p, Some(id))); } }
        }
    }
    out
}

/// a drawing moved to where the picture sits in the window (every place in it is a \pos or a \move with two)
fn shifted(s: &str, dx: f64, dy: f64) -> String {
    let Some(i) = s.find("\\pos(") else { return s.to_string() };
    let Some(j) = s[i..].find(')').map(|j| i + j) else { return s.to_string() };
    let xy: Vec<f64> = s[i + 5..j].split(',').filter_map(|v| v.parse().ok()).collect();
    if xy.len() != 2 { return s.to_string(); }
    format!("{}\\pos({:.1},{:.1}{}", &s[..i], xy[0] + dx, xy[1] + dy, &s[j..])
}

fn look() -> String { crate::rec_core::rec().map(|r| r.settings().keys_look).unwrap_or_default() }

impl Editor {
    /// the clip has keys; what the edit says about them
    pub fn keys_layer(&self) -> Option<Layer> { (!notes(&self.clip).is_empty()).then(|| Layer::from_json(self.p.keep.get("keys"))) }

    /// they're drawn into this edit's export
    pub fn keys_shown(&self) -> bool {
        let n = notes(&self.clip);
        self.keys_layer().is_some_and(|l| l.on) && self.p.segs.iter().any(|s| !held(&n, s).is_empty())
    }

    /// the export's script lines, before the texts so a caption stays on top
    pub fn keys_ass(&self, w: u32, h: u32) -> String {
        let Some(l) = self.keys_layer().filter(|l| l.on) else { return String::new() };
        let (n, look) = (notes(&self.clip), look());
        let mut out = String::new();
        for s in self.p.segs.iter().filter(|s| s.src().is_none() && !s.vhide() && s.end - s.start >= 0.05) {
            let len = if s.freeze() { s.end - s.start } else { s.len() };
            for (a, b, d) in timed(&look, &l, &held(&n, s), len, w as f64, h as f64) {
                out += &format!("Dialogue: 0,{},{},C,,0,0,0,,{d}\n", crate::edrender::ass_time(s.at + a), crate::edrender::ass_time(s.at + b));
            }
        }
        out
    }

    /// the preview's drawings at the play head
    pub fn keys_now(&self) -> Vec<String> {
        let Some(l) = self.keys_layer().filter(|l| l.on) else { return vec![] };
        let Some(s) = self.p.segs.get(self.cur).filter(|s| !self.gap && s.src().is_none() && !s.vhide()) else { return vec![] };
        let (x, w, h) = self.geo.frame(self.place());
        still(&look(), &l, &held(&notes(&self.clip), s), self.t - s.at, w, h).iter().map(|d| shifted(d, x, self.geo.fy())).collect()
    }
}

/// what the side panel changes: the switch, the side, the size (SizeLive while its slider moves)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part { On, Side, Size, SizeLive }

impl Part {
    pub fn parse(s: &str) -> Option<Part> {
        Some(match s { "keys-on" => Part::On, "keys-side" => Part::Side, "keys-size" => Part::Size, "keys-size-live" => Part::SizeLive, _ => return None })
    }
}

pub fn set(e: &mut Editor, part: Part, val: &str) {
    let mut l = Layer::from_json(e.p.keep.get("keys"));
    match part {
        Part::On => l.on = val == "1",
        Part::Side => l.side = val.chars().next().unwrap_or('l'),
        Part::Size | Part::SizeLive => l.size = val.parse().unwrap_or(1.0),
    }
    e.p.keep.insert("keys".into(), l.json());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(start: f64, end: f64, at: f64, extra: Value) -> Seg {
        let mut s = Seg::new(start, end, at);
        s.extra = extra.as_object().cloned().unwrap_or_default();
        s
    }

    #[test]
    fn keys_follow_the_pieces() {
        // W held 1..3, left click 2..2.5
        let ev = vec![(1.0, 0, true), (2.0, 16, true), (2.5, 16, false), (3.0, 0, false)];
        assert_eq!(held(&ev, &seg(2.0, 4.0, 10.0, json!({}))), vec![(0, 0.0, 1.0), (16, 0.0, 0.5)], "a key held across a cut is down at once");
        let mut slow = seg(2.0, 4.0, 0.0, json!({}));
        slow.speed = 0.5;
        assert_eq!(held(&ev, &slow), vec![(0, 0.0, 2.0), (16, 0.0, 1.0)], "half speed: twice as long");
        assert_eq!(held(&ev, &seg(2.0, 4.0, 0.0, json!({"rev": true}))), vec![(0, 1.0, 2.0), (16, 1.5, 2.0)], "backwards");
        assert_eq!(held(&ev, &seg(2.2, 5.2, 0.0, json!({"freeze": true}))), vec![(0, 0.0, 3.0), (16, 0.0, 3.0)], "a freeze frame holds them");
        assert!(held(&ev, &seg(0.0, 4.0, 0.0, json!({"src": "/other.mp4"}))).is_empty(), "another file's piece has none");
    }

    #[test]
    fn a_closed_editor_remembers_no_keys() {
        // a trim in the player keeps the name, but the keys of before belong to other moments
        let clip = PathBuf::from("/nowhere/trimmed.mp4");
        NOTES.with(|n| *n.borrow_mut() = (clip.clone(), Rc::new(vec![(1.0, 0, true)])));
        assert_eq!(notes(&clip).len(), 1);
        forget();
        assert!(notes(&clip).is_empty());
    }

    #[test]
    fn an_edit_without_a_word_about_keys_shows_them() {
        assert_eq!(Layer::from_json(None), Layer { on: true, side: 'l', size: 1.0 });
        let l = Layer { on: false, side: 'r', size: 1.4 };
        assert_eq!(Layer::from_json(Some(&l.json())), l);
        assert_eq!(Layer::from_json(Some(&json!({"size": 99, "side": "x"}))), Layer { on: true, side: 'l', size: 1.6 });
    }

    #[test]
    fn the_panels_words() {
        for (w, p) in [("keys-on", Part::On), ("keys-side", Part::Side), ("keys-size", Part::Size), ("keys-size-live", Part::SizeLive)] {
            assert_eq!(Part::parse(w), Some(p));
        }
        assert_eq!(Part::parse("mute"), None);
    }

    #[test]
    fn the_export_lights_a_key_only_while_its_down() {
        let l = Layer { on: true, side: 'l', size: 1.0 };
        let h = vec![(0u8, 1.0, 2.0)];
        for look in ["", "lanes"] {
            let v = timed(look, &l, &h, 5.0, 1920.0, 1080.0);
            assert!(v.iter().any(|x| x.0 == 1.0 && x.1 == 2.0 && x.2.contains("\\1c&HFFFFFF&\\1a&H00&")), "{look}: white from 1 to 2");
            assert!(v.iter().all(|x| x.1 <= 5.0));
        }
        let v = timed("pressed", &l, &h, 5.0, 1920.0, 1080.0);
        assert!(v.iter().all(|x| x.0 >= 1.0 && x.1 < 2.5), "nothing before the press, gone after the fade");
        assert!(v.iter().any(|x| x.2.contains("\\t(0,450,")), "it fades once let go");
    }

    #[test]
    fn it_stays_inside_the_picture_on_every_side() {
        for (w, h) in [(1920.0, 1080.0), (608.0, 1080.0), (3440.0, 1440.0)] {
            for side in ['l', 'c', 'r'] {
                for (look, high) in [("", 136.0), ("lanes", 154.0)] {
                    let l = Layer { on: true, side, size: 1.0 };
                    let p = pen(&l, w, h, wide(look, &[]), high);
                    assert!(p.x >= 0.0 && p.x + wide(look, &[]) * p.u <= w && p.y > 0.0 && p.y + high * p.u <= h, "{look} {side} {w}x{h}");
                }
            }
        }
    }

    #[test]
    fn the_preview_and_the_export_draw_the_same_keys() {
        let l = Layer { on: true, side: 'l', size: 1.0 };
        let h = vec![(0u8, 0.5, 2.0), (16u8, 1.0, 1.5)];
        let mut now = still("", &l, &h, 1.2, 1920.0, 1080.0);
        let mut file: Vec<String> = timed("", &l, &h, 5.0, 1920.0, 1080.0).into_iter().filter(|x| x.0 <= 1.2 && x.1 > 1.2).map(|x| x.2).collect();
        // the file keeps the dark key under the white one; the preview draws only the white one
        file.retain(|d| now.contains(d));
        now.sort(); file.sort();
        assert_eq!(now, file);
    }
}
