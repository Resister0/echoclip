//! Draws one emoji from a font of the newer kind (COLRv1: shapes with gradients, no ready-made pictures). Fedora 43 and later
//! only have that kind, and swash can't draw it: skrifa reads the font, tiny-skia paints. No window here.
use skrifa::color::{Brush, ColorPainter, ColorStop, CompositeMode, Extend, Transform as Turn};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::prelude::{FontRef, GlyphId, LocationRef, Size};
use skrifa::raw::types::BoundingBox;
use skrifa::MetadataProvider;
use tiny_skia::{BlendMode, Color, FillRule, GradientStop, Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Point, Rect, Shader, SpreadMode, Transform};

/// `c` as straight RGBA, `px` square. None: the font has no colour shape for it
pub fn draw(font: &[u8], c: char, px: u32) -> Option<Vec<u8>> {
    let font = FontRef::from_index(font, 0).ok()?;
    let id = font.charmap().map(c)?;
    let glyph = font.color_glyphs().get(id)?;
    let upem = font.metrics(Size::unscaled(), LocationRef::default()).units_per_em as f32;
    let b = glyph.bounding_box(LocationRef::default(), Size::unscaled()).unwrap_or(BoundingBox { x_min: 0.0, y_min: 0.0, x_max: upem, y_max: upem });
    let (w, h) = (b.x_max - b.x_min, b.y_max - b.y_min);
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    // the whole shape in the middle of the square; a font counts upwards, a picture downwards
    let p = px as f32;
    let k = p / w.max(h);
    let ts = Transform::from_row(k, 0.0, 0.0, -k, (p - w * k) / 2.0 - b.x_min * k, (p + h * k) / 2.0 + b.y_min * k);
    let inks = font.color_palettes().get(0)?.colors().iter().map(|c| [c.red, c.green, c.blue, c.alpha]).collect();
    let mut hand = Hand { font: font.clone(), inks, turns: vec![ts], clips: vec![], layers: vec![(Pixmap::new(px, px)?, BlendMode::SourceOver)] };
    glyph.paint(LocationRef::default(), &mut hand).ok()?;
    let done = hand.layers.into_iter().next()?.0;
    Some(done.pixels().iter().map(|p| p.demultiply()).flat_map(|c| [c.red(), c.green(), c.blue(), c.alpha()]).collect())
}

struct Hand<'a> {
    font: FontRef<'a>,
    inks: Vec<[u8; 4]>,
    turns: Vec<Transform>,
    clips: Vec<Mask>,
    layers: Vec<(Pixmap, BlendMode)>,
}

struct Pen(PathBuilder);
impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.0.quad_to(a, b, x, y);
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.cubic_to(a, b, c, d, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

fn turned(t: &Turn) -> Transform {
    Transform::from_row(t.xx, t.yx, t.xy, t.yy, t.dx, t.dy)
}

fn spread(e: Extend) -> SpreadMode {
    match e {
        Extend::Repeat => SpreadMode::Repeat,
        Extend::Reflect => SpreadMode::Reflect,
        _ => SpreadMode::Pad,
    }
}

fn blend(m: CompositeMode) -> BlendMode {
    use CompositeMode as C;
    match m {
        C::Clear => BlendMode::Clear,
        C::Src => BlendMode::Source,
        C::Dest => BlendMode::Destination,
        C::DestOver => BlendMode::DestinationOver,
        C::SrcIn => BlendMode::SourceIn,
        C::DestIn => BlendMode::DestinationIn,
        C::SrcOut => BlendMode::SourceOut,
        C::DestOut => BlendMode::DestinationOut,
        C::SrcAtop => BlendMode::SourceAtop,
        C::DestAtop => BlendMode::DestinationAtop,
        C::Xor => BlendMode::Xor,
        C::Plus => BlendMode::Plus,
        C::Screen => BlendMode::Screen,
        C::Overlay => BlendMode::Overlay,
        C::Darken => BlendMode::Darken,
        C::Lighten => BlendMode::Lighten,
        C::ColorDodge => BlendMode::ColorDodge,
        C::ColorBurn => BlendMode::ColorBurn,
        C::HardLight => BlendMode::HardLight,
        C::SoftLight => BlendMode::SoftLight,
        C::Difference => BlendMode::Difference,
        C::Exclusion => BlendMode::Exclusion,
        C::Multiply => BlendMode::Multiply,
        C::HslHue => BlendMode::Hue,
        C::HslSaturation => BlendMode::Saturation,
        C::HslColor => BlendMode::Color,
        C::HslLuminosity => BlendMode::Luminosity,
        _ => BlendMode::SourceOver,
    }
}

/// A gradient's circle may start below nothing (a negative radius): the part of 0..1 where there is a circle
fn real(r0: f32, r1: f32) -> (f32, f32) {
    let zero = if r1 == r0 { 0.0 } else { -r0 / (r1 - r0) };
    (if r0 < 0.0 { zero.clamp(0.0, 1.0) } else { 0.0 }, if r1 < 0.0 { zero.clamp(0.0, 1.0) } else { 1.0 })
}

impl Hand<'_> {
    fn turn(&self) -> Transform {
        self.turns.last().copied().unwrap_or_default()
    }
    fn ink(&self, i: u16, alpha: f32) -> Color {
        // 0xffff = the colour of the text around it
        let [r, g, b, a] = self.inks.get(i as usize).copied().unwrap_or([255; 4]);
        let mut c = Color::from_rgba8(r, g, b, a);
        c.apply_opacity(alpha);
        c
    }
    fn stops(&self, s: &[ColorStop]) -> Vec<(f32, Color)> {
        s.iter().map(|s| (s.offset, self.ink(s.palette_index, s.alpha))).collect()
    }
    fn shape(&self, id: GlyphId) -> Option<Path> {
        let mut pen = Pen(PathBuilder::new());
        self.font.outline_glyphs().get(id)?.draw(DrawSettings::unhinted(Size::unscaled(), LocationRef::default()), &mut pen).ok()?;
        pen.0.finish()?.transform(self.turn())
    }
    fn shader(&self, b: &Brush, ts: Transform) -> Option<Shader<'static>> {
        let all = |s: Vec<(f32, Color)>| s.into_iter().map(|(o, c)| GradientStop::new(o, c)).collect::<Vec<_>>();
        let at = |p: &skrifa::raw::types::Point<f32>| Point::from_xy(p.x, p.y);
        let (stops, made) = match b {
            Brush::Solid { palette_index, alpha } => return Some(Shader::SolidColor(self.ink(*palette_index, *alpha))),
            Brush::LinearGradient { p0, p1, color_stops, extend } => {
                let s = self.stops(color_stops);
                (s.clone(), tiny_skia::LinearGradient::new(at(p0), at(p1), all(s), spread(*extend), ts))
            }
            Brush::RadialGradient { c0, r0, c1, r1, color_stops, extend } => {
                let s = self.stops(color_stops);
                let (from, to) = real(*r0, *r1);
                let mix = |t: f32| (Point::from_xy(c0.x + (c1.x - c0.x) * t, c0.y + (c1.y - c0.y) * t), (r0 + (r1 - r0) * t).max(0.0));
                let part = if to > from { s.iter().map(|(o, c)| (((o - from) / (to - from)).clamp(0.0, 1.0), *c)).collect() } else { s.clone() };
                let ((a, ra), (z, rz)) = (mix(from), mix(to));
                (s, tiny_skia::RadialGradient::new(a, ra, z, rz, all(part), spread(*extend), ts))
            }
            Brush::SweepGradient { c0, start_angle, end_angle, color_stops, extend } => {
                let s = self.stops(color_stops);
                (s.clone(), tiny_skia::SweepGradient::new(at(c0), *start_angle, *end_angle, all(s), spread(*extend), ts))
            }
        };
        // a gradient without any length is its last colour
        made.or_else(|| stops.last().map(|s| Shader::SolidColor(s.1)))
    }
    fn lay(&mut self, shape: &Path, brush: &Brush, ts: Transform) {
        let Some(shader) = self.shader(brush, ts) else { return };
        let paint = Paint { shader, anti_alias: true, ..Default::default() };
        if let Some((on, _)) = self.layers.last_mut() {
            on.fill_path(shape, &paint, FillRule::Winding, Transform::identity(), self.clips.last());
        }
    }
    /// from here on only inside this shape, and inside the one before
    fn within(&mut self, shape: Option<Path>) {
        let Some(size) = self.layers.first().map(|l| (l.0.width(), l.0.height())) else { return };
        let Some(mut m) = Mask::new(size.0, size.1) else { return };
        if let Some(p) = shape {
            match self.clips.last() {
                Some(before) => {
                    m = before.clone();
                    m.intersect_path(&p, FillRule::Winding, true, Transform::identity());
                }
                None => m.fill_path(&p, FillRule::Winding, true, Transform::identity()),
            }
        }
        self.clips.push(m);
    }
}

impl ColorPainter for Hand<'_> {
    fn push_transform(&mut self, t: Turn) {
        self.turns.push(self.turn().pre_concat(turned(&t)));
    }
    fn pop_transform(&mut self) {
        self.turns.pop();
    }
    fn push_clip_glyph(&mut self, id: GlyphId) {
        let p = self.shape(id);
        self.within(p);
    }
    fn push_clip_box(&mut self, b: BoundingBox<f32>) {
        let p = Rect::from_ltrb(b.x_min, b.y_min, b.x_max, b.y_max).map(PathBuilder::from_rect).and_then(|p| p.transform(self.turn()));
        self.within(p);
    }
    fn pop_clip(&mut self) {
        self.clips.pop();
    }
    fn fill(&mut self, brush: Brush<'_>) {
        let Some(all) = self.layers.first().and_then(|l| Rect::from_xywh(0.0, 0.0, l.0.width() as f32, l.0.height() as f32)) else { return };
        let ts = self.turn();
        self.lay(&PathBuilder::from_rect(all), &brush, ts);
    }
    fn fill_glyph(&mut self, id: GlyphId, own: Option<Turn>, brush: Brush<'_>) {
        let Some(p) = self.shape(id) else { return };
        let ts = own.map_or(self.turn(), |t| self.turn().pre_concat(turned(&t)));
        self.lay(&p, &brush, ts);
    }
    fn push_layer(&mut self, m: CompositeMode) {
        let Some(new) = self.layers.first().and_then(|l| Pixmap::new(l.0.width(), l.0.height())) else { return };
        self.layers.push((new, blend(m)));
    }
    fn pop_layer(&mut self) {
        if self.layers.len() < 2 {
            return;
        }
        let Some((top, mode)) = self.layers.pop() else { return };
        if let Some((on, _)) = self.layers.last_mut() {
            on.draw_pixmap(0, 0, top.as_ref(), &PixmapPaint { blend_mode: mode, ..Default::default() }, Transform::identity(), self.clips.last());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_circle_below_nothing_starts_where_it_is_one() {
        assert_eq!(real(0.0, 10.0), (0.0, 1.0));
        assert_eq!(real(-10.0, 10.0), (0.5, 1.0));
        assert_eq!(real(30.0, -10.0), (0.0, 0.75));
        assert_eq!(real(5.0, 5.0), (0.0, 1.0));
    }

    /// Needs a font of this kind on the PC (Fedora has one); elsewhere there is nothing to draw
    #[test]
    fn every_sticker_comes_out_in_colour() {
        let Ok(font) = std::fs::read("/usr/share/fonts/google-noto-color-emoji-fonts/Noto-COLRv1.ttf") else { return };
        let mut sheet = Pixmap::new(9 * 72, 4 * 72).unwrap();
        for (i, e) in crate::pl_sticker::EMOJI.iter().enumerate() {
            let p = draw(&font, e.chars().next().unwrap(), 72).unwrap_or_else(|| panic!("{e} isn't drawn"));
            let coloured = p.chunks(4).filter(|c| c[3] > 200 && c[0].abs_diff(c[1]).max(c[1].abs_diff(c[2])) > 24).count();
            assert!(coloured > 200 || ["💀", "🗿", "🎮", "👀"].contains(e), "{e}: only {coloured} coloured dots");
            assert!(p.chunks(4).filter(|c| c[3] > 200).count() > 500, "{e} is nearly empty");
            for (y, row) in p.chunks(72 * 4).enumerate() {
                let at = (((i / 9) * 72 + y) * 9 * 72 + (i % 9) * 72) * 4;
                sheet.data_mut()[at..at + row.len()].copy_from_slice(row);
            }
        }
        if let Ok(to) = std::env::var("ECHO_EMOJI_SHEET") {
            sheet.save_png(to).unwrap();
        }
    }
}
