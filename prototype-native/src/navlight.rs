//! The colours of the light on the sidebar's open row: a game's icon gives the strongest colour of its left half and of its right
//! half, brought to about the same brightness, so a dark logo and a bright one light their row equally. Plain folders and the
//! filters take the theme's accent instead.
use slint::{Color, Image};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;

/// Icons are looked at in a 48 x 48 grid, like the drawing the look was picked from.
const N: usize = 48;
type Two = Option<(Color, Color)>;

thread_local! {
    // an icon is only read once; a new picture at the same place isn't equal to the kept one
    static SEEN: RefCell<HashMap<PathBuf, (Image, Two)>> = RefCell::default();
}

pub fn of_icon(img: Option<&Image>) -> Two {
    let img = img?;
    let path = img.path()?.to_path_buf();
    if let Some((old, two)) = SEEN.with(|s| s.borrow().get(&path).cloned()) {
        if old == *img {
            return two;
        }
    }
    let two = img.to_rgba8().and_then(|b| {
        let px = b.as_slice();
        of_pixels(b.width() as usize, b.height() as usize, |i| [px[i].r, px[i].g, px[i].b, px[i].a])
    });
    SEEN.with(|s| s.borrow_mut().insert(path, (img.clone(), two)));
    two
}

/// the same for a picture that has no file: `at` gives its pixels, row by row
pub fn of_pixels(w: usize, h: usize, at: impl Fn(usize) -> [u8; 4]) -> Two {
    if w == 0 || h == 0 {
        return None;
    }
    halves(|x, y| at((y * h / N) * w + x * w / N))
}

/// One colour family's pixels: their weight and the weighted sum of their colours.
#[derive(Clone, Copy, Default)]
struct Bin {
    w: f32,
    rgb: [f32; 3],
}

impl Bin {
    fn mean(&self) -> [f32; 3] {
        self.rgb.map(|c| c / self.w)
    }
}

fn halves(at: impl Fn(usize, usize) -> [u8; 4]) -> Two {
    // 18 families of hue; black, white and grey don't count
    let mut bins = [[Bin::default(); 18]; 2];
    for y in 0..N {
        for x in 0..N {
            let [r, g, b, a] = at(x, y);
            let c = [r, g, b].map(|v| v as f32 / 255.0);
            let (h, s, v) = hsv(c);
            if a < 128 || s < 0.3 || v < 0.22 {
                continue;
            }
            let bin = &mut bins[(x >= N / 2) as usize][(h * 18.0).round() as usize % 18];
            let w = s * s * v;
            bin.w += w;
            for (sum, c) in bin.rgb.iter_mut().zip(c) {
                *sum += c * w;
            }
        }
    }
    let top = |half: &[Bin; 18]| (0..18).max_by(|&a, &b| half[a].w.total_cmp(&half[b].w)).filter(|&h| half[h].w > 12.0).map(|h| (h, half[h].mean()));
    let (l, r) = (top(&bins[0]), top(&bins[1]));
    let (l, mut r) = (l.or(r)?, r.or(l)?);
    let far = |a: usize, b: usize| (a + 18 - b).rem_euclid(18).min((b + 18 - a).rem_euclid(18));
    // the same colour on both sides: the icon's second colour ends the light, if it has a strong one
    if far(l.0, r.0) < 2 {
        let all: Vec<Bin> = (0..18)
            .map(|h| {
                let (a, b) = (bins[0][h], bins[1][h]);
                Bin { w: a.w + b.w, rgb: [a.rgb[0] + b.rgb[0], a.rgb[1] + b.rgb[1], a.rgb[2] + b.rgb[2]] }
            })
            .collect();
        if let Some(h) = (0..18).filter(|&h| far(h, l.0) >= 2).max_by(|&a, &b| all[a].w.total_cmp(&all[b].w)) {
            if all[h].w > 12.0 && all[h].w > 0.35 * all[l.0].w {
                r = (h, all[h].mean());
            }
        }
    }
    Some((even(l.1), even(r.1)))
}

/// The same brightness to the eye for every colour: blue gets lighter, green and yellow a bit darker.
fn even(c: [f32; 3]) -> Color {
    let (h, s, _) = hsv(c);
    let q = from_hsv(h, s.min(0.85), 1.0);
    let lum = 0.21 * q[0] + 0.72 * q[1] + 0.07 * q[2];
    let q = q.map(|x| if lum > 0.62 { x * 0.62 / lum } else if lum < 0.5 { x + (1.0 - x) * (0.5 - lum) / (1.0 - lum) * 0.75 } else { x });
    let [r, g, b] = q.map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8);
    Color::from_rgb_u8(r, g, b)
}

fn hsv([r, g, b]: [f32; 3]) -> (f32, f32, f32) {
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let d = hi - lo;
    if d <= 0.0 {
        return (0.0, 0.0, hi);
    }
    let h = if hi == r { (g - b) / d } else if hi == g { 2.0 + (b - r) / d } else { 4.0 + (r - g) / d };
    ((h / 6.0).rem_euclid(1.0), d / hi, hi)
}

fn from_hsv(h: f32, s: f32, v: f32) -> [f32; 3] {
    let f = |n: f32| {
        let k = (n + h * 6.0) % 6.0;
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    [f(5.0), f(3.0), f(1.0)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hue(c: Color) -> f32 {
        hsv([c.red(), c.green(), c.blue()].map(|v| v as f32 / 255.0)).0 * 360.0
    }

    #[test]
    fn each_half_gives_its_colour() {
        let (l, r) = halves(|x, _| if x < 24 { [240, 150, 30, 255] } else { [40, 90, 220, 255] }).unwrap();
        assert!((20.0..50.0).contains(&hue(l)), "orange on the left: {l:?}");
        assert!((200.0..240.0).contains(&hue(r)), "blue on the right: {r:?}");
    }

    #[test]
    fn a_grey_or_see_through_icon_has_no_colour() {
        assert!(halves(|x, _| if x < 24 { [255, 255, 255, 255] } else { [20, 20, 20, 255] }).is_none());
        assert!(halves(|_, _| [250, 30, 30, 0]).is_none());
    }

    #[test]
    fn one_coloured_half_lights_both_ends() {
        let (l, r) = halves(|x, _| if x < 24 { [60, 180, 50, 255] } else { [255, 255, 255, 255] }).unwrap();
        assert_eq!(l, r);
    }

    #[test]
    fn a_second_colour_ends_the_light_when_both_halves_match() {
        let (l, r) = halves(|_, y| if y < 28 { [240, 200, 20, 255] } else { [220, 30, 30, 255] }).unwrap();
        assert!((hue(l) - hue(r)).abs() > 20.0);
    }

    #[test]
    fn dark_and_bright_colours_end_up_about_equally_bright() {
        let lum = |c: Color| 0.21 * c.red() as f32 + 0.72 * c.green() as f32 + 0.07 * c.blue() as f32;
        let (dark, bright) = (lum(even([0.1, 0.1, 0.5])), lum(even([1.0, 1.0, 0.1])));
        assert!((dark - bright).abs() < 60.0, "{dark} {bright}");
    }
}
