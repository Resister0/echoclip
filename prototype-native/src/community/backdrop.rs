//! What stands behind a Community page, soft and dark: it goes out towards the top bar, the sidebar and the page's end, so no line shows where it
//! stops. The window drew that as the picture and three wide gradients over it, for every picture of a clip that plays, and on slow
//! graphics that was most of its work (24 Dec 2026). Now the picture is see-through where it goes out, worked out once.
use slint::{Rgba8Pixel, SharedPixelBuffer};

/// how much is covered at a place, as the gradients had it: (from 0 to 1, covered)
const TOP: [(f32, f32); 5] = [(0.0, 1.0), (0.17, 0.78), (0.42, 0.4), (0.71, 0.12), (1.0, 0.0)];
const DOWN: [(f32, f32); 5] = [(0.0, 0.0), (0.25, 0.14), (0.52, 0.42), (0.78, 0.76), (1.0, 1.0)];
const SIDE: [(f32, f32); 7] = [(0.0, 1.0), (0.03, 0.78), (0.08, 0.4), (0.14, 0.12), (0.2, 0.0), (0.86, 0.0), (1.0, 0.45)];
/// the first gradient's height, the second starts under it
const HEAD: f32 = 116.0;

fn covered(stops: &[(f32, f32)], at: f32) -> f32 {
    let i = stops.iter().position(|s| s.0 >= at).unwrap_or(stops.len() - 1).max(1);
    let ((x0, a0), (x1, a1)) = (stops[i - 1], stops[i]);
    a0 + (a1 - a0) * ((at - x0) / (x1 - x0)).clamp(0.0, 1.0)
}

/// `high` = how high the box is it's drawn in; the picture is stretched to it
pub fn fade(mut px: SharedPixelBuffer<Rgba8Pixel>, high: u32) -> SharedPixelBuffer<Rgba8Pixel> {
    let (w, h, high) = (px.width() as usize, px.height() as usize, high as f32);
    let side: Vec<f32> = (0..w).map(|x| 1.0 - covered(&SIDE, (x as f32 + 0.5) / w as f32)).collect();
    for (i, row) in px.make_mut_slice().chunks_exact_mut(w.max(1)).enumerate() {
        let y = (i as f32 + 0.5) / h as f32 * high;
        let left = 1.0 - if y < HEAD { covered(&TOP, y / HEAD) } else { covered(&DOWN, (y - HEAD) / (high - HEAD)) };
        for (p, s) in row.iter_mut().zip(&side) {
            p.a = (p.a as f32 * left * s).round() as u8;
        }
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_gone_at_the_edges_and_whole_in_the_middle() {
        let mut b = SharedPixelBuffer::<Rgba8Pixel>::new(480, 270);
        b.make_mut_slice().fill(Rgba8Pixel { r: 9, g: 8, b: 7, a: 255 });
        let px = fade(b, 900);
        let a = |x: usize, y: usize| px.as_slice()[y * 480 + x].a as i32;
        // the top bar, the sidebar and the page's end show no line (the first row's middle is 1.7 px down, the gradient left 1.9 % = 5 there)
        assert!(a(240, 0) <= 5 && a(0, 40) <= 8 && a(240, 269) <= 4, "{} {} {}", a(240, 0), a(0, 40), a(240, 269));
        assert!(a(240, 35) >= 250, "right under the head all of it is there: {}", a(240, 35));
        assert!((a(479, 35) - 140).abs() <= 6, "at the right a bit more than half stays: {}", a(479, 35));
        // halfway down as the gradient had it
        let y = 0.52 * (900.0 - 116.0) + 116.0;
        assert!((a(240, (y / 900.0 * 270.0) as usize) - 148).abs() <= 3);
        assert_eq!((px.as_slice()[0].r, px.as_slice()[0].g), (9, 8), "the colours stay");
    }
}
