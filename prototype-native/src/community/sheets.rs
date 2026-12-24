//! What stands behind a game's name: on its card the icon itself, printed in small round points; behind its page a faint light in
//! the icon's two colours. Nobody's clip is needed for either.
//! The website draws the same ones (cloud/site/sheets.js): what changes here changes there.
use std::f32::consts::PI;

/// red, green, blue, see-through
pub type Dot = [u8; 4];
type V3 = [f32; 3];

/// how large the print on a card is, in points: it stands at the card's right end, whatever the card's width
pub const PRINT: (f32, f32) = (320.0, 104.0);
/// the light's dots: it's stretched over the top of the page
pub const LIGHT: (u32, u32) = (160, 8);
const CARD: V3 = [22.0, 22.0, 26.0];
const STEP: f32 = 6.0;
const ROW: f32 = STEP * 0.866;
const SIDE: f32 = PRINT.1 * 1.7;
const LEFT: f32 = PRINT.0 - SIDE * 0.86;
const TOP: f32 = (PRINT.1 - SIDE) / 2.0;

fn to_lin(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
fn to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}
/// OKLab: how light, and where between green-red and blue-yellow. Colours mixed or darkened in it keep looking like themselves
fn lab([r, g, b]: V3) -> V3 {
    let l = (0.412_221_5 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}
fn from_lab([l, a, b]: V3) -> V3 {
    let x = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let y = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let z = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * x - 3.307_711_6 * y + 0.230_969_94 * z,
        -1.268_438 * x + 2.609_757_4 * y - 0.341_319_38 * z,
        -0.004_196_086 * x - 0.703_418_6 * y + 1.707_614_7 * z,
    ]
}
/// this light, this strong, this hue: weaker until a screen can show it
fn colour(l: f32, mut c: f32, h: f32) -> V3 {
    loop {
        let v = from_lab([l, c * h.cos(), c * h.sin()]);
        if c <= 0.0 || v.iter().all(|x| (-0.0005..=1.0005).contains(x)) {
            return v.map(|x| x.clamp(0.0, 1.0));
        }
        c = (c - 0.004).max(0.0);
    }
}
fn apart(a: f32, b: f32) -> f32 {
    ((a - b + PI).rem_euclid(2.0 * PI) - PI).abs()
}
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// one colour: its hue and how strong it is
#[derive(Clone, Copy, Debug)]
struct Hue {
    h: f32,
    c: f32,
}
const STEEL: Hue = Hue { h: 4.450_59, c: 0.018 };

/// up to three hues of an icon, strongest first: (hue, strength, how far right it stands), and how much of it is white or grey
fn hues(icon: &[Dot], w: usize) -> (Vec<(f32, f32, f32)>, f32) {
    const BINS: usize = 36;
    let bin = |h: f32| (((h + PI) / (2.0 * PI) * BINS as f32) as usize) % BINS;
    let mut dots = Vec::with_capacity(icon.len());
    let (mut hist, mut grey, mut all) = ([0.0f32; BINS], 0.0, 1e-9f32);
    for (i, p) in icon.iter().enumerate() {
        let a = p[3] as f32 / 255.0;
        let [l, x, y] = lab([p[0], p[1], p[2]].map(|v| to_lin(v as f32 / 255.0)));
        let (c, h) = (x.hypot(y), y.atan2(x));
        let weight = a * (c - 0.035).max(0.0).powf(1.2);
        all += a;
        if c < 0.035 && l > 0.45 {
            grey += a;
        }
        if weight > 0.0 {
            hist[bin(h)] += weight;
            dots.push((h, c, weight, (i % w) as f32 / (w.max(2) - 1) as f32));
        }
    }
    let total: f32 = dots.iter().map(|d| d.2).sum::<f32>() + 1e-9;
    let mut left: Vec<f32> = (0..BINS).map(|i| (hist[(i + BINS - 1) % BINS] + 2.0 * hist[i] + hist[(i + 1) % BINS]) / 4.0).collect();
    let mid = |k: usize| (k as f32 + 0.5) / BINS as f32 * 2.0 * PI - PI;
    let mut out = vec![];
    for _ in 0..3 {
        let k = (0..BINS).fold(0, |m, i| if left[i] > left[m] { i } else { m });
        let (mut sum, mut sin, mut cos, mut c, mut x) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for d in dots.iter().filter(|d| apart(d.0, mid(k)) < 28f32.to_radians()) {
            sum += d.2;
            sin += d.2 * d.0.sin();
            cos += d.2 * d.0.cos();
            c += d.2 * d.1;
            x += d.2 * d.3;
        }
        if sum / total < 0.10 {
            break;
        }
        out.push((sin.atan2(cos), c / sum, x / sum));
        for (b, v) in left.iter_mut().enumerate() {
            if apart(mid(b), mid(k)) < 45f32.to_radians() {
                *v = 0.0;
            }
        }
    }
    (out, grey / all)
}

/// A dark photo as an icon (Resident Evil 4: half of it under 51 of 255) was printed nearly black on the dark card. Its middle is lifted,
/// each colour keeps its hue, black stays black. Drawn icons are far above DARK and stay as they are.
const DARK: usize = 110;
const LIFTED: f32 = 150.0;
fn lift(icon: &[Dot]) -> std::borrow::Cow<'_, [Dot]> {
    let top = |p: &Dot| p[0].max(p[1]).max(p[2]);
    let mut lit: Vec<u8> = icon.iter().filter(|p| p[3] > 100 && top(p) > 20).map(top).collect();
    lit.sort_unstable();
    // like the website counts: one above the middle dot's own light
    let mid = lit.get(lit.len() / 2).map_or(255, |v| *v as usize + 1);
    if mid >= DARK {
        return icon.into();
    }
    let up = ((LIFTED / 255.0).ln() / (mid as f32 / 255.0).ln()).max(0.25);
    let one = |p: &Dot| {
        let v = top(p) as f32;
        if v == 0.0 {
            return *p;
        }
        let k = 1.0 + (255.0 * (v / 255.0).powf(up) / v - 1.0) * smooth(8.0, 40.0, v);
        let c = |x: u8| (x as f32 * k + 0.5).min(255.0) as u8;
        [c(p[0]), c(p[1]), c(p[2]), p[3]]
    };
    icon.iter().map(one).collect::<Vec<_>>().into()
}

/// the two colours of a game: the left one and the right one
fn pair(icon: &[Dot], w: usize) -> (Hue, Hue) {
    let (found, grey) = hues(icon, w);
    let of = |&(h, c, _): &(f32, f32, f32)| Hue { h, c: c.clamp((c * 1.6).min(0.10), 0.155) };
    match found.as_slice() {
        [] => (STEEL, Hue { c: 0.03, ..STEEL }),
        // white with one colour: steel next to it
        [a] if grey > 0.45 => (STEEL, of(a)),
        [a] => {
            let (b, deg) = (of(a), a.0.to_degrees().rem_euclid(360.0));
            let turn = if (100.0..230.0).contains(&deg) || (280.0..320.0).contains(&deg) { 7f32 } else { -7.0 };
            (Hue { h: b.h + turn.to_radians(), c: b.c * 0.85 }, b)
        }
        [a, b, ..] if a.2 <= b.2 => (of(a), of(b)),
        [a, b, ..] => (of(b), of(a)),
    }
}

fn mix(a: V3, b: V3, k: f32) -> V3 {
    std::array::from_fn(|n| a[n] + (b[n] - a[n]) * k)
}
/// the two as they stand on a card, as bright as each other to the eye
fn inks(icon: &[Dot], w: usize) -> (V3, V3) {
    let (a, b) = pair(icon, w.max(1));
    let ink = |k: Hue| colour(0.64, k.c, k.h).map(|v| to_srgb(v) * 255.0);
    (ink(a), ink(b))
}

/// one point of the print: its colour, its radius, how strong it is
type Point = (V3, f32, f32);

/// what the icon has around this place of the card: its colour, and how much of it is there
fn look(icon: &[Dot], iw: usize, x: f32, y: f32) -> (V3, f32) {
    let ih = icon.len() / iw.max(1);
    let (u, v) = ((x - LEFT) / SIDE * iw as f32, (y - TOP) / SIDE * ih as f32);
    let r = STEP / SIDE * iw as f32 / 2.0;
    let (mut sum, mut there, mut n) = ([0.0f32; 3], 0.0f32, 0.0f32);
    for b in (v - r).floor() as i32..=(v + r).floor() as i32 {
        for a in (u - r).floor() as i32..=(u + r).floor() as i32 {
            n += 1.0;
            if a < 0 || b < 0 || a >= iw as i32 || b >= ih as i32 {
                continue;
            }
            let p = icon[b as usize * iw + a as usize];
            let al = p[3] as f32 / 255.0;
            (0..3).for_each(|k| sum[k] += p[k] as f32 * al);
            there += al;
        }
    }
    if there > 0.0 { (sum.map(|k| k / there), there / n) } else { (sum, 0.0) }
}

/// The icon (w dots wide, may be empty) printed in small round points for a card, `q` pixels a point. To the left the points get
/// smaller and paler until nothing is left of them, and the colour between them ends in the card's own ground.
pub fn draw(icon: &[Dot], iw: usize, q: f32) -> (Vec<Dot>, u32) {
    let icon = &*lift(icon);
    let (w, h) = ((PRINT.0 * q).round() as u32, (PRINT.1 * q).round() as u32);
    let (c1, c2) = inks(icon, iw);
    let side = |x: f32| mix(c1, c2, smooth(0.45, 0.95, x / PRINT.0));
    let far = |x: f32| smooth(30.0, 290.0, x);
    let point = |x: f32, y: f32| -> Option<Point> {
        let (f, own) = (far(x), side(x));
        if f <= 0.0 {
            return None;
        }
        let (c, there) = if iw > 0 { look(icon, iw, x, y) } else { (own, 0.0) };
        let hi = c[0].max(c[1]).max(c[2]);
        let sat = if hi > 0.0 { (hi - c[0].min(c[1]).min(c[2])) / hi } else { 0.0 };
        // its colours stay, white is a light tint of them, black and the holes are a darker shade
        let (ink, big) = if sat > 0.25 && hi > 51.0 {
            (c, 0.95)
        } else if hi > 153.0 {
            (mix(own, [235.0, 235.0, 240.0], 0.6), 0.8)
        } else {
            (own, 0.22)
        };
        let much = there * smooth(LEFT, LEFT + SIDE * 0.45, x);
        let k = 0.22 + (big - 0.22) * much;
        // quieter where the name can stand
        let low = 1.0 - 0.5 * smooth(0.42, 0.62, y / PRINT.1) * smooth(PRINT.0 - 20.0, PRINT.0 - 80.0, x);
        Some((mix(CARD, mix(own, ink, much), 0.35 + 0.65 * k), STEP * 0.46 * (k * f).sqrt(), 0.55 * f * low))
    };
    let off = |r: usize| (r % 2) as f32 * STEP / 2.0;
    let (rows, cols) = (((PRINT.1 + STEP) / ROW).ceil() as usize, ((PRINT.0 + STEP) / STEP).ceil() as usize);
    let points: Vec<Vec<Option<Point>>> = (0..rows).map(|r| (0..cols).map(|i| point(i as f32 * STEP + off(r), r as f32 * ROW)).collect()).collect();
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        let py = (y as f32 + 0.5) / q;
        for x in 0..w {
            let px = (x as f32 + 0.5) / q;
            let mut c = mix(CARD, side(px), 0.15 * far(px));
            let above = (py / ROW).floor() as usize;
            for r in [above, above + 1] {
                let i = ((px - off(r)) / STEP + 0.5).floor();
                let Some(p) = points.get(r).filter(|_| i >= 0.0).and_then(|row| row.get(i as usize).copied().flatten()) else { continue };
                let gap = (px - off(r) - i * STEP).hypot(py - r as f32 * ROW);
                c = mix(c, p.0, ((p.1 - gap) * q + 0.5).clamp(0.0, 1.0) * p.2);
            }
            let [r, g, b] = c.map(|v| v.round().clamp(0.0, 255.0) as u8);
            out.push([r, g, b, 255]);
        }
    }
    (out, w)
}

/// the light behind a game's page: its icon's two colours next to each other. The page itself lets it fade out
pub fn light(icon: &[Dot], iw: usize) -> Vec<Dot> {
    let (a, b) = inks(&lift(icon), iw);
    let dot = |x: u32| {
        let [r, g, b] = mix(a, b, smooth(0.1, 0.9, (x as f32 + 0.5) / LIGHT.0 as f32)).map(|v| v.round() as u8);
        [r, g, b, 255]
    };
    (0..LIGHT.0 * LIGHT.1).map(|i| dot(i % LIGHT.0)).collect()
}

/// Some icons come with a black box around the drawing (Grand Theft Auto V). It's cut away from the rim inwards; an icon with
/// another ground, or one that would be nearly gone after it, stays as it is. true = something was cut.
pub fn cut(icon: &mut [Dot], w: usize) -> bool {
    let h = icon.len() / w.max(1);
    if w < 8 || h < 8 {
        return false;
    }
    let top = |p: &Dot| p[0].max(p[1]).max(p[2]);
    let mut rim: Vec<u8> = vec![];
    let mut round = 0;
    for i in (0..w).flat_map(|x| [w + x, (h - 2) * w + x]).chain((0..h).flat_map(|y| [y * w + 1, y * w + w - 2])) {
        round += 1;
        if icon[i][3] > 200 {
            rim.push(top(&icon[i]));
        }
    }
    rim.sort_unstable();
    if rim.len() * 10 < round * 7 || rim[rim.len() / 2] > 40 {
        return false;
    }
    let ground = |p: &Dot| p[3] < 40 || top(p) <= 52;
    let beside = |i: usize| {
        let (x, y) = (i % w, i / w);
        [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), (y > 0).then(|| i - w), (y + 1 < h).then_some(i + w)].into_iter().flatten()
    };
    let mut gone = vec![false; w * h];
    let mut next: Vec<usize> = (0..w).flat_map(|x| [x, (h - 1) * w + x]).chain((0..h).flat_map(|y| [y * w, y * w + w - 1])).collect();
    while let Some(i) = next.pop() {
        if gone[i] || !ground(&icon[i]) {
            continue;
        }
        gone[i] = true;
        next.extend(beside(i));
    }
    // specks that stand alone (the box's own bright corners) aren't part of the drawing
    let mut seen = gone.clone();
    for i in 0..w * h {
        let (mut one, mut at) = (vec![], 0);
        if !std::mem::replace(&mut seen[i], true) {
            one.push(i);
        }
        while let Some(&n) = one.get(at) {
            at += 1;
            for m in beside(n) {
                if !std::mem::replace(&mut seen[m], true) {
                    one.push(m);
                }
            }
        }
        if one.len() * 50 < w * h {
            one.iter().for_each(|n| gone[*n] = true);
        }
    }
    let left = gone.iter().filter(|g| !**g).count();
    if left * 100 < w * h * 8 || left == w * h {
        return false;
    }
    let was = icon.to_vec();
    for i in 0..w * h {
        if gone[i] {
            icon[i] = [0; 4];
            continue;
        }
        let (x, y) = (i % w, i / w);
        let near = || (y.saturating_sub(1)..=(y + 1).min(h - 1)).flat_map(|b| (x.saturating_sub(1)..=(x + 1).min(w - 1)).map(move |a| b * w + a));
        // a dot at the edge is the drawing mixed with the black behind it: as see-through as it is darker than the dots next to it
        if near().any(|n| gone[n]) {
            let full = near().filter(|n| !gone[*n]).map(|n| top(&was[n])).max().unwrap_or(255).max(1) as f32;
            let a = (top(&was[i]) as f32 / full).clamp(0.05, 1.0);
            let c = |v: u8| (v as f32 / a).min(255.0) as u8;
            icon[i] = [c(was[i][0]), c(was[i][1]), c(was[i][2]), (was[i][3] as f32 * a) as u8];
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// left half orange, right half blue
    fn two() -> Vec<Dot> {
        (0..256).map(|i| if i % 16 < 8 { [230, 155, 26, 255] } else { [40, 56, 138, 255] }).collect()
    }

    #[test]
    fn the_app_and_the_website_draw_the_same_card() {
        // the same numbers stand in cloud/test/sheets.test.mjs
        let (p, w) = draw(&two(), 16, 1.0);
        assert_eq!((w, p.len()), (320, 320 * 104));
        for (x, y, want) in SAME {
            let is = p[y * 320 + x];
            assert!((0..3).all(|n| is[n].abs_diff(want[n]) <= 2), "{x},{y}: {is:?}, not {want:?}");
        }
    }
    const SAME: [(usize, usize, [u8; 3]); 9] = [(10, 50, [22, 22, 26]), (120, 20, [36, 31, 25]), (150, 88, [33, 29, 25]), (186, 31, [63, 50, 31]), (213, 47, [90, 69, 40]), (240, 62, [84, 65, 39]), (276, 26, [37, 44, 81]), (300, 78, [36, 44, 83]), (312, 99, [36, 44, 80])];

    /// a dark brown photo with a lighter patch on the right
    fn dim() -> Vec<Dot> {
        (0..256).map(|i| if i % 16 > 9 && i / 16 > 4 && i / 16 < 12 { [96, 70, 52, 255] } else { [44, 34, 28, 255] }).collect()
    }

    #[test]
    fn a_dark_icon_can_be_seen_and_a_drawn_one_stays_as_it_is() {
        assert!(matches!(lift(&two()), std::borrow::Cow::Borrowed(_)));
        let (p, _) = draw(&dim(), 16, 1.0);
        for (x, y, want) in DIM {
            let is = p[y * 320 + x];
            assert!((0..3).all(|n| is[n].abs_diff(want[n]) <= 2), "{x},{y}: {is:?}, not {want:?}");
        }
        assert_eq!(lift(&[[0, 0, 0, 255]; 4])[0], [0, 0, 0, 255], "black stays black");
    }
    // the same numbers stand in cloud/test/sheets.test.mjs
    const DIM: [(usize, usize, [u8; 3]); 4] = [(186, 31, [63, 48, 43]), (240, 62, [70, 55, 49]), (276, 52, [107, 81, 66]), (300, 78, [94, 71, 57])];

    #[test]
    fn the_print_runs_out_without_an_edge_and_the_name_stays_readable() {
        let white = [[245, 245, 250, 255]; 256];
        for (icon, iw) in [(&two()[..], 16), (&white[..], 16), (&[][..], 0)] {
            let (p, w) = draw(icon, iw, 1.0);
            let at = |x: usize, y: usize| p[y * w as usize + x];
            assert!((0..104).all(|y| (0..30).all(|x| at(x, y) == [22, 22, 26, 255])), "the left end is the card's own ground");
            // the strongest dot in 12 columns, 6 columns further it may only be a little stronger (points that just stop: 13)
            let top = |x: usize| (x..x + 12).flat_map(|x| (0..104).map(move |y| (x, y))).map(|(x, y)| (0..3).map(|n| at(x, y)[n].abs_diff([22, 22, 26][n]) as i32).sum::<i32>()).max().unwrap_or(0);
            for x in 0..160 {
                assert!((top(x + 6) - top(x)).abs() < 11, "{x}: {} then {}", top(x), top(x + 6));
            }
            // 4.5 to 1 is what small text needs: the white name, and the grey line under it, on a card 270 points wide
            for (ink, rows, to) in [(0.91, 52..71, 240), (0.68, 72..90, 170)] {
                for (x, y) in (107..to).flat_map(|x| rows.clone().map(move |y| (x, y))) {
                    let l = [0.2126, 0.7152, 0.0722].iter().zip(at(x, y)).map(|(k, v)| k * to_lin(v as f32 / 255.0)).sum::<f32>();
                    let much = (ink + 0.05) / (l + 0.05);
                    assert!(much > 4.5, "{x},{y}: {much}");
                }
            }
        }
        let l = light(&two(), 16);
        assert!(l[2][0] > l[2][2] && l[157][2] > l[157][0], "orange on the left, blue on the right");
    }

    #[test]
    fn only_a_black_box_is_cut_from_an_icon() {
        // a white square on black
        let on = |ground: Dot, from: usize, to: usize| -> Vec<Dot> { (0..400).map(|i| if (from..to).contains(&(i % 20)) && (from..to).contains(&(i / 20)) { [240, 240, 240, 255] } else { ground }).collect() };
        let mut p = on([4, 4, 4, 255], 5, 15);
        p[0] = [120, 120, 120, 255]; // a bright corner of the box
        assert!(cut(&mut p, 20));
        assert_eq!((p[0][3], p[210][3], p[21][3]), (0, 255, 0));
        for (mut p, why) in [(on([20, 60, 200, 255], 5, 15), "blue ground"), (on([0, 0, 0, 0], 5, 15), "see-through already"), (on([4, 4, 4, 255], 9, 11), "nearly all of it is black")] {
            let was = p.clone();
            assert!(!cut(&mut p, 20), "{why}");
            assert_eq!(p, was, "{why}");
        }
    }
}
