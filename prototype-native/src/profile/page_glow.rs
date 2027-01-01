//! The light around a box on a person's page (its shadow on the website). CSS draws it outside the box only; Slint's own shadow also lies
//! under the box, and a see-through box let it shine through as a solid colour. So the light is a small picture with a hole
//! where the box is, cut in nine: one picture fits every box size, and a glow that comes and goes needs no new blur each time.
//!
//! The lights have their colour here already. With `colorize` Slint lets the graphics card paint a white one over in a second picture, and
//! two PCs with Radeon RX 9000 cards (Linux and Windows, December 2026) had holes in just those: dark dots in a banner that stayed until the
//! page was opened again. Pictures that are only shown never had any.
use slint::{Color, Image, Rgba8Pixel, SharedPixelBuffer};
use std::cell::RefCell;

/// how much of the colour is left `d` px outside the edge: a blur of `blur` px is a bell curve half as wide
fn left(d: f32, blur: f32) -> f32 {
    if blur <= 0.0 || d >= blur {
        return 0.0;
    }
    let x = d.max(0.0) / (blur * 0.5 * std::f32::consts::SQRT_2);
    // the curve's own end at `blur` is 2 %: taken off, so the picture has no visible edge
    let erfc = |x: f32| {
        let t = 1.0 / (1.0 + 0.3275911 * x);
        t * (0.254_829_6 + t * (-0.284_496_74 + t * (1.421_413_7 + t * (-1.453_152 + t * 1.061_405_4)))) * (-x * x).exp()
    };
    let end = 0.5 * erfc(std::f32::consts::SQRT_2);
    ((0.5 * erfc(x) - end) / (0.5 - end) * 0.5).max(0.0)
}

/// the picture's edge pieces for corners of `round` px: the light around them, and the corner itself. A square corner gets
/// 2 px too, or the middle that is stretched over the whole box would still hold the light's last bit
fn piece(blur: f32, round: f32) -> u16 {
    (blur.ceil() + round.ceil().max(2.0)) as u16
}

/// a point of a light: how strong it is there (0 to 1), and the colour with its own strength
fn lit(a: f32, c: Color) -> Rgba8Pixel {
    Rgba8Pixel { r: c.red(), g: c.green(), b: c.blue(), a: (a * c.alpha() as f32).round() as u8 }
}

fn draw(blur: f32, round: f32, c: Color) -> Image {
    let e = piece(blur, round) as u32;
    let size = 2 * e + 1;
    let mut b = SharedPixelBuffer::<Rgba8Pixel>::new(size, size);
    let (mid, half) = (size as f32 / 2.0, size as f32 / 2.0 - blur.ceil());
    for (i, p) in b.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = ((i as u32 % size) as f32 + 0.5 - mid, (i as u32 / size) as f32 + 0.5 - mid);
        // how far outside the rounded box this point is; under 0 = inside
        let (qx, qy) = (x.abs() - (half - round), y.abs() - (half - round));
        let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - round;
        // half a pixel goes under the edge, so no thin line stays open between the two
        let on = (d + 1.0).clamp(0.0, 1.0);
        *p = lit(left(d, blur) * on, c);
    }
    let mut img = Image::from_rgba8(b);
    img.set_nine_slice_edges(e as u16, e as u16, e as u16, e as u16);
    img
}

/// the light for a blur, a corner and a colour; the last few are kept, a page asks for the same one for every box
pub fn image(blur: f32, round: f32, c: Color) -> Image {
    type Kept = Vec<((u32, u32, Color), Image)>;
    thread_local!(static KEPT: RefCell<Kept> = const { RefCell::new(vec![]) });
    let key = (blur.clamp(0.0, 120.0).round() as u32, round.clamp(0.0, 200.0).round() as u32, c);
    KEPT.with(|k| {
        let mut k = k.borrow_mut();
        if let Some((_, img)) = k.iter().find(|(x, _)| *x == key) {
            return img.clone();
        }
        let img = draw(key.0 as f32, key.1 as f32, c);
        if k.len() > 11 {
            k.remove(0);
        }
        k.push((key, img.clone()));
        img
    })
}

/// A soft round light, strongest in the middle and gone at 70 % of the way out: stretched over a banner it's the oval the website draws.
/// Not kept: the colours of a page that drifts are new thirty times a second, so only the shape is
pub fn spot(c: Color) -> Image {
    const SIZE: u32 = 192;
    thread_local!(static SHAPE: Vec<f32> = {
        let mid = SIZE as f32 / 2.0;
        let at = |i: u32| ((i % SIZE) as f32 + 0.5 - mid).hypot((i / SIZE) as f32 + 0.5 - mid);
        (0..SIZE * SIZE).map(|i| (1.0 - at(i) / mid / 0.7).max(0.0)).collect()
    });
    let mut b = SharedPixelBuffer::<Rgba8Pixel>::new(SIZE, SIZE);
    SHAPE.with(|s| b.make_mut_slice().iter_mut().zip(s).for_each(|(p, a)| *p = lit(*a, c)));
    Image::from_rgba8(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// a see-through box on a profile was filled with its glow's colour (22 Dec 2026): inside the box there must be none
    #[test]
    fn the_light_is_only_outside_the_box() {
        for (blur, round) in [(23.0, 20.0), (50.0, 10.0), (90.0, 0.0), (8.0, 16.0)] {
            let px = image(blur, round, Color::from_rgb_u8(255, 255, 255)).to_rgba8().unwrap();
            let (size, e) = (px.width() as usize, piece(blur, round) as usize);
            let a = |x: usize, y: usize| px.as_slice()[y * size + x].a;
            let (mid, edge) = (size / 2, blur as usize);
            assert_eq!((size, a(mid, mid)), (2 * e + 1, 0));
            assert!((edge + 2..size - edge - 2).all(|x| a(x, mid) == 0), "inside, {blur} {round}");
            // about half the colour right at the edge, less and less further out, nothing at the picture's end
            assert!((100..=128).contains(&a(mid, edge - 1)), "{}", a(mid, edge - 1));
            assert!((1..edge).all(|y| a(mid, y) >= a(mid, y - 1)));
            assert!(a(mid, 0) <= 3 && a(0, 0) == 0);
        }
    }

    /// dark dots in a profile's banner on Radeon RX 9000 cards (29 Dec 2026): the graphics card must not colour these
    #[test]
    fn the_lights_come_in_their_colour() {
        for (name, ui) in [("page_view", include_str!("../../ui/page_view.slint")), ("page_parts", include_str!("../../ui/page_parts.slint"))] {
            assert!(!ui.contains("colorize:"), "{name}: a light goes through `light` or `spot` with its colour");
        }
        let half = Color::from_argb_u8(128, 40, 200, 90);
        let px = spot(half).to_rgba8().unwrap();
        let at = |x: usize, y: usize| px.as_slice()[y * 192 + x];
        // strongest in the middle, nothing in a corner, and the same colour everywhere: a light that is stretched mixes its neighbours
        assert!((126..=128).contains(&at(96, 96).a) && at(0, 0).a == 0);
        assert!(px.as_slice().iter().all(|p| (p.r, p.g, p.b) == (40, 200, 90)));
        assert!((97..191).all(|x| at(x, 96).a <= at(x - 1, 96).a), "no holes on the way out");
        // two colours of the same box are two pictures
        let edge = |c: Color| { let p = image(20.0, 10.0, c).to_rgba8().unwrap(); let w = p.width() as usize; p.as_slice()[18 * w + w / 2] };
        assert_eq!((edge(half).r, edge(Color::from_rgb_u8(9, 8, 7)).r), (40, 9));
        assert!(edge(half).a < edge(Color::from_rgb_u8(9, 8, 7)).a);
    }
}
