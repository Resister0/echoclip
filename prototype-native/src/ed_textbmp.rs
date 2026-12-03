//! Editor texts drawn as pictures (ab_glyph) while a pasted picture or a video layer is on screen. mpv draws those
//! as bitmaps OVER its own text overlay, so the texts and captions hid under a full-screen picture (3 Dec 2026). These
//! bitmaps get higher ids than the pictures, so the texts stay on top like in the export. Same font, size, glow and
//! colours as the ASS texts in edrender::text_event; without a picture on screen the ASS texts are used as before.

use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};

/// a piece of one line in one colour; `shown` false = it takes its room but isn't drawn (typewriter)
pub struct Run {
    pub text: String,
    pub rgb: [u8; 3],
    pub shown: bool,
}

pub struct Spec {
    pub lines: Vec<Vec<Run>>,
    /// font size in px, the same number as the ASS \fs
    pub fs: f64,
    pub sx: f64,
    pub sy: f64,
    /// 0..1 for the whole text
    pub op: f64,
    pub bord: f64,
    pub blur: f64,
    /// the selection frame around the text: (width, height, line, handle size), centred like the text
    pub frame: Option<(f64, f64, f64, f64)>,
}

/// premultiplied BGRA, ready for mpv's overlay-add; (cx, cy) = where the text's centre sits in it
pub struct Bitmap {
    pub w: u32,
    pub h: u32,
    pub cx: f64,
    pub cy: f64,
    pub px: Vec<u8>,
}

// the glow's strength at full opacity: the ASS texts use \3a&H50& (edrender::text_event)
const GLOW: f64 = 1.0 - 80.0 / 255.0;

pub fn render(font: &FontVec, s: &Spec) -> Option<Bitmap> {
    if s.fs < 1.0 || s.lines.is_empty() {
        return None;
    }
    let scale = PxScale { x: (s.fs * s.sx.max(0.01)) as f32, y: (s.fs * s.sy.max(0.01)) as f32 };
    let sf = font.as_scaled(scale);
    let lh = (sf.ascent() - sf.descent()) as f64;
    let widths: Vec<f64> = s.lines.iter().map(|l| l.iter().flat_map(|r| r.text.chars()).map(|c| sf.h_advance(font.glyph_id(c)) as f64).sum()).collect();
    let tw = widths.iter().cloned().fold(0.0, f64::max);
    let th = lh * s.lines.len() as f64;
    let m = (s.bord + 3.0 * s.blur).ceil() + 2.0;
    let (fw, fh) = s.frame.map(|(w, h, l, hs)| (w + hs + l * 2.0 + 2.0, h + hs + l * 2.0 + 2.0)).unwrap_or((0.0, 0.0));
    let w = (tw + 2.0 * m).max(fw).ceil().min(8192.0) as usize;
    let h = (th + 2.0 * m).max(fh).ceil().min(8192.0) as usize;
    if w < 2 || h < 2 {
        return None;
    }
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let mut cov = vec![0f32; w * h];
    let mut col = vec![[255u8; 3]; w * h];
    for (i, line) in s.lines.iter().enumerate() {
        let mut x = cx - widths[i] / 2.0;
        let base = cy - th / 2.0 + i as f64 * lh + sf.ascent() as f64;
        for r in line {
            for c in r.text.chars() {
                let id = font.glyph_id(c);
                let adv = sf.h_advance(id) as f64;
                if r.shown {
                    let g = id.with_scale_and_position(scale, point(x as f32, base as f32));
                    if let Some(o) = font.outline_glyph(g) {
                        let b = o.px_bounds();
                        o.draw(|gx, gy, v| {
                            let (px, py) = (b.min.x as i64 + gx as i64, b.min.y as i64 + gy as i64);
                            if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                                let k = py as usize * w + px as usize;
                                if v > 0.02 {
                                    col[k] = r.rgb;
                                }
                                cov[k] = (cov[k] + v).min(1.0);
                            }
                        });
                    }
                }
                x += adv;
            }
        }
    }
    // the soft dark glow: grow the letters by the border, then blur (three box blurs ~ a gaussian)
    let mut glow = dilate(&cov, w, h, s.bord.round() as usize);
    let rb = (s.blur * 0.6).round().max(1.0) as usize;
    for _ in 0..3 {
        glow = box_blur(&glow, w, h, rb);
    }
    let op = s.op.clamp(0.0, 1.0) as f32;
    let mut px = vec![0u8; w * h * 4];
    for k in 0..w * h {
        let fa = cov[k] * op;
        let ga = glow[k] * GLOW as f32 * op;
        let a = fa + ga * (1.0 - fa);
        let c = col[k];
        // premultiplied: the glow is black, so only the letters add colour
        px[k * 4] = (c[2] as f32 * fa).round() as u8;
        px[k * 4 + 1] = (c[1] as f32 * fa).round() as u8;
        px[k * 4 + 2] = (c[0] as f32 * fa).round() as u8;
        px[k * 4 + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    if let Some((fw, fh, l, hs)) = s.frame {
        let (x0, y0) = (cx - fw / 2.0, cy - fh / 2.0);
        let mut fill = |x: f64, y: f64, rw: f64, rh: f64| {
            let (xa, ya) = (x.round().max(0.0) as usize, y.round().max(0.0) as usize);
            let (xb, yb) = (((x + rw).round().max(0.0) as usize).min(w), ((y + rh).round().max(0.0) as usize).min(h));
            for yy in ya..yb {
                for xx in xa..xb {
                    px[(yy * w + xx) * 4..(yy * w + xx) * 4 + 4].copy_from_slice(&[255, 255, 255, 255]);
                }
            }
        };
        let l = l.max(1.0);
        fill(x0, y0, fw, l);
        fill(x0, y0 + fh - l, fw, l);
        fill(x0, y0, l, fh);
        fill(x0 + fw - l, y0, l, fh);
        for (hx, hy) in [(x0, y0), (x0 + fw, y0), (x0, y0 + fh), (x0 + fw, y0 + fh)] {
            fill(hx - hs / 2.0, hy - hs / 2.0, hs, hs);
        }
    }
    Some(Bitmap { w: w as u32, h: h as u32, cx, cy, px })
}

use crate::editor::{ass_k, Editor, Sel, Txt};
use crate::edrender::anim_state;

impl Editor {
    /// the clip has a pasted picture or a video layer: mpv draws those over the ASS overlay, so the texts go on top
    /// as pictures of their own (ed_textbmp)
    pub fn pics_on(&self) -> bool {
        // any picture anywhere in the clip, not only at the playhead: libass and these bitmaps never look exactly
        // alike (libass kerns letter pairs, for one), so switching between them made texts jump as a picture came on
        self.p.boxes.iter().any(|b| b.kind == "image" && b.extra.get("src").and_then(|x| x.as_str()).is_some_and(|s| !s.is_empty()))
            || !self.p.over.is_empty()
    }

    /// the texts to draw as pictures right now: (event text as a cache key, spec, centre x, centre y)
    pub fn text_pics(&self) -> Vec<(String, Spec, f64, f64)> {
        let g = self.geo;
        let sel = self.sel_txt();
        let mut out = vec![];
        for (i, t) in self.p.texts.iter().enumerate() {
            let is_sel = sel == Some(i) || self.msel.contains(&Sel::Txt(i));
            let inside = self.t >= t.start && self.t <= t.end;
            if (!is_sel || t.cap) && !inside {
                continue;
            }
            if t.text.trim().is_empty() && t.words.is_empty() {
                continue;
            }
            let frame = (is_sel && !t.cap).then(|| {
                let (_, _, w, h) = self.text_rect(t);
                (w, h, 1.5 * g.sf, 8.0 * g.sf)
            });
            let (spec, x, y) = self.text_spec(t, self.t, !inside, frame);
            let key = format!("{}|{:?}", self.text_event(t, self.t, !inside), frame.map(|f| (f.0.round(), f.1.round())));
            out.push((key, spec, x, y));
        }
        out
    }

    /// the same text as text_event, as a spec for ed_textbmp; also returns where its centre goes
    fn text_spec(&self, t: &Txt, now: f64, dim: bool, frame: Option<(f64, f64, f64, f64)>) -> (Spec, f64, f64) {
        let g = self.geo;
        let (fx, fw, fh) = g.frame(self.p.vertical);
        let px = t.size * fh;
        let (mut op, sx, sy, dy) = anim_state(t, now);
        if dim {
            op = 0.45;
        }
        let rgb = |hex: &str| {
            let h: String = hex.chars().filter(|c| c.is_ascii_hexdigit()).collect();
            let v = u32::from_str_radix(if h.len() == 6 { &h } else { "FFFFFF" }, 16).unwrap_or(0xFFFFFF);
            [(v >> 16) as u8, (v >> 8) as u8, v as u8]
        };
        let base = rgb(&t.color);
        let mut lines: Vec<Vec<Run>> = vec![vec![]];
        if !t.words.is_empty() && !t.hl.is_empty() {
            let hl = rgb(&t.hl);
            for (k, w) in t.words.iter().enumerate() {
                if k > 0 {
                    if w.nl {
                        lines.push(vec![]);
                    } else {
                        lines.last_mut().unwrap().push(Run { text: " ".into(), rgb: base, shown: true });
                    }
                }
                let on = now >= w.start && now < w.end;
                lines.last_mut().unwrap().push(Run { text: w.text.clone(), rgb: if on { hl } else { base }, shown: true });
            }
        } else {
            // typewriter: the letters not typed yet keep their room but aren't drawn
            let mut shown_n = usize::MAX;
            if t.anim == "type" && now >= t.start && now <= t.end {
                let n = t.text.chars().filter(|c| !c.is_whitespace()).count().max(1);
                let step = 0.06f64.min((t.end - t.start) * 0.6 / n as f64).max(0.001);
                shown_n = ((now - t.start) / step).floor() as usize + 1;
            }
            let mut k = 0;
            for c in t.text.trim_end().chars() {
                if c == '\n' {
                    lines.push(vec![]);
                    continue;
                }
                let shown = k < shown_n;
                if !c.is_whitespace() {
                    k += 1;
                }
                let l = lines.last_mut().unwrap();
                match l.last_mut() {
                    Some(r) if r.shown == shown => r.text.push(c),
                    _ => l.push(Run { text: c.to_string(), rgb: base, shown }),
                }
            }
        }
        let spec = Spec { lines, fs: px * ass_k() * crate::editor::bmp_k(), sx, sy, op, bord: (px / 28.0).max(1.0), blur: (px / 14.0).max(2.0), frame };
        (spec, fx + t.x * fw, g.cy + (t.y + dy) * fh)
    }

}

// mpv's bitmap ids: stickers use 10..49 (pl_sticker), so the texts take the ones above them
const FIRST_ID: usize = 50;
const LAST_ID: usize = 62;

thread_local! {
    /// id -> (cache key, position, pixels mpv reads from)
    static SHOWN: std::cell::RefCell<std::collections::HashMap<usize, (String, (i32, i32), Vec<u8>)>> = Default::default();
}

/// every frame the editor is open (render hook): with a picture on screen the texts go to mpv as bitmaps, else none
pub fn overlay(e: &Editor, m: &crate::mpv::Mpv) {
    let pics = if e.pics_on() { e.text_pics() } else { vec![] };
    let (ow, oh) = (e.geo.ow, e.geo.oh);
    SHOWN.with(|s| {
        let mut s = s.borrow_mut();
        let mut used = std::collections::HashSet::new();
        for (n, (key, spec, x, y)) in pics.into_iter().enumerate() {
            let id = FIRST_ID + n;
            if id > LAST_ID {
                break;
            }
            let key = format!("{key}|{x:.0},{y:.0}|{ow}x{oh}");
            used.insert(id);
            if s.get(&id).is_some_and(|v| v.0 == key) {
                continue;
            }
            let Some(b) = crate::editor::with_font(|f| render(f, &spec)).flatten() else { continue };
            let (bx, by) = ((x - b.cx).round() as i32, (y - b.cy).round() as i32);
            // mpv refuses a bitmap that starts outside the OSD: cut off what sticks out on the left / top / right / bottom
            let (cx, cy) = ((-bx).max(0) as u32, (-by).max(0) as u32);
            let vw = (b.w.saturating_sub(cx)).min((ow as i64 - bx.max(0) as i64).max(0) as u32);
            let vh = (b.h.saturating_sub(cy)).min((oh as i64 - by.max(0) as i64).max(0) as u32);
            if vw < 1 || vh < 1 {
                if s.remove(&id).is_some() {
                    crate::edui::ov(m, &["overlay-remove", &id.to_string()]);
                }
                continue;
            }
            let mut buf = Vec::with_capacity((vw * vh * 4) as usize);
            for row in cy..cy + vh {
                let a = ((row * b.w + cx) * 4) as usize;
                buf.extend_from_slice(&b.px[a..a + (vw * 4) as usize]);
            }
            let addr = buf.as_ptr() as usize;
            crate::edui::ov(m, &["overlay-add", &id.to_string(), &bx.max(0).to_string(), &by.max(0).to_string(), &format!("&{addr}"), "0", "bgra", &vw.to_string(), &vh.to_string(), &(vw * 4).to_string()]);
            // the old pixels may only go once mpv has the new ones
            s.insert(id, (key, (bx, by), buf));
        }
        let gone: Vec<usize> = s.keys().filter(|k| !used.contains(k)).copied().collect();
        for id in gone {
            crate::edui::ov(m, &["overlay-remove", &id.to_string()]);
            s.remove(&id);
        }
    });
}

/// editor closed: the text bitmaps off the video
pub fn clear(m: Option<&crate::mpv::Mpv>) {
    SHOWN.with(|s| {
        let mut s = s.borrow_mut();
        if let Some(m) = m {
            for id in s.keys() {
                crate::edui::ov(m, &["overlay-remove", &id.to_string()]);
            }
        }
        s.clear();
    });
}

fn dilate(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    if r == 0 {
        return src.to_vec();
    }
    let mut tmp = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let (a, b) = (x.saturating_sub(r), (x + r).min(w - 1));
            tmp[y * w + x] = src[y * w + a..=y * w + b].iter().cloned().fold(0.0, f32::max);
        }
    }
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        let (a, b) = (y.saturating_sub(r), (y + r).min(h - 1));
        for x in 0..w {
            out[y * w + x] = (a..=b).map(|yy| tmp[yy * w + x]).fold(0.0, f32::max);
        }
    }
    out
}

fn box_blur(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let n = (2 * r + 1) as f32;
    let mut tmp = vec![0f32; w * h];
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        let mut acc: f32 = (0..=r).map(|i| row[i.min(w - 1)]).sum::<f32>() + row[0] * r as f32;
        for x in 0..w {
            tmp[y * w + x] = acc / n;
            acc += row[(x + r + 1).min(w - 1)] - row[x.saturating_sub(r)];
        }
    }
    let mut out = vec![0f32; w * h];
    for x in 0..w {
        let at = |y: usize| tmp[y * w + x];
        let mut acc: f32 = (0..=r).map(|i| at(i.min(h - 1))).sum::<f32>() + at(0) * r as f32;
        for y in 0..h {
            out[y * w + x] = acc / n;
            acc += at((y + r + 1).min(h - 1)) - at(y.saturating_sub(r));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn spec(t: &str, shown: bool) -> Spec {
        Spec { lines: vec![vec![Run { text: t.into(), rgb: [255, 0, 0], shown }]], fs: 40.0, sx: 1.0, sy: 1.0, op: 1.0, bord: 1.5, blur: 3.0, frame: None }
    }
    #[test]
    fn draws_letters_with_a_dark_glow() {
        let Some(font) = crate::osd::load_font(&["segoeuib.ttf", "segoeui.ttf"]) else { return };
        let b = render(&font, &spec("Hello", true)).unwrap();
        assert_eq!(b.px.len(), (b.w * b.h * 4) as usize);
        // some pixels are the red letters (BGRA: red is the 3rd byte), some only the black glow
        assert!(b.px.chunks(4).any(|p| p[2] > 200 && p[3] > 200 && p[1] < 40));
        assert!(b.px.chunks(4).any(|p| p[3] > 20 && p[2] == 0));
        // a text that isn't shown yet (typewriter) draws nothing
        let e = render(&font, &spec("Hello", false)).unwrap();
        assert!(e.px.chunks(4).all(|p| p[3] == 0));
    }
}
