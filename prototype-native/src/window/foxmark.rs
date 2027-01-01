//! Echo's logo at the top left, the fox, in the theme's colours. Dark themes get the white fox on the theme's bright gradient,
//! Light and Paper the dark fox on a light tile, turned around like the text. It is the logo's own drawing with other colours
//! (drawn from Slint's shapes, the eye and the ears came out too thick at 28 px). lib_color.rs `logo` puts it in the window.
use crate::settings::{mix, rel_lum, theme_vars, Palette};

const DARK: &str = include_str!("../../../assets/icons/drawings/bright.svg");
const LIGHT: &str = include_str!("../../../assets/icons/drawings/light.svg");

/// the colours of one drawing: body, band and outer ear, inner ear, tail's tip, eye, gap under the chin (Light has none: the
/// eye's again), shadow, tile from / to, hill, near hill
#[derive(Clone, PartialEq, Debug)]
pub struct Look {
    light: bool,
    c: [String; 11],
}

fn hex(c: slint::Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.red(), c.green(), c.blue())
}

/// darker in small steps until the white fox can be seen on it: Mono's, Winter's and Sand's own colours are nearly white
fn cap(h: &str, most: f32) -> String {
    let mut h = h.to_string();
    for _ in 0..200 {
        if rel_lum(&h) <= most {
            break;
        }
        h = mix(&h, "#000000", 0.03);
    }
    h
}

/// the light themes' colours, by the theme's background
fn light(bg: &str) -> Option<[&'static str; 11]> {
    match bg {
        "#f4f4f7" => Some(["#2f2057", "#6247b3", "#503a94", "#5b449a", "#fff6fb", "#fff6fb", "#2a1650", "#c3b6ff", "#8e7bee", "#9d8bf2", "#8570e2"]),
        "#f6f2ea" => Some(["#47200a", "#92471a", "#783a15", "#814522", "#fdf8f3", "#fdf8f3", "#401800", "#eab599", "#ca784d", "#d28962", "#be6e43"]),
        _ => None,
    }
}

pub fn look(p: &Palette) -> Look {
    if let Some(c) = light(&p.bg_hex) {
        return Look { light: true, c: c.map(String::from) };
    }
    let (from, to) = (cap(&hex(p.grad[0]), 0.5), cap(&hex(p.grad[1]), 0.36));
    let paler = |by: f32| mix(&from, "#ffffff", by);
    let darker = |by: f32| mix(&to, "#000000", by);
    let inner = mix(&to, "#ffffff", 0.12);
    Look { light: false, c: ["#ffffff".into(), paler(0.55), inner, paler(0.42), darker(0.72), darker(0.6), darker(0.7), paler(0.04), darker(0.06), darker(0.1), darker(0.24)] }
}

/// The drawing in these colours. Each colour in the file is one of Violet's (or Light's) and gets its new one in a single pass,
/// so a new colour that happens to be an old one isn't changed twice.
pub fn drawn(l: &Look) -> String {
    let was = look(&theme_vars(if l.light { "light" } else { "" }, "", "", "")).c;
    let mut parts = (if l.light { LIGHT } else { DARK }).split('#');
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        out.push('#');
        match part.get(..6).and_then(|c| was.iter().position(|w| w[1..] == *c)) {
            Some(i) => {
                out.push_str(&l.c[i][1..]);
                out.push_str(&part[6..]);
            }
            None => out.push_str(part),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::THEMES;

    fn of(id: &str) -> Look {
        look(&theme_vars(id, "", "", ""))
    }
    fn contrast(a: &str, b: &str) -> f32 {
        let (a, b) = (rel_lum(a) + 0.05, rel_lum(b) + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn violet_and_light_are_the_chosen_drawings() {
        for (l, svg) in [(of(""), DARK), (of("light"), LIGHT)] {
            assert_eq!(drawn(&l), svg);
            for c in &l.c {
                assert!(svg.contains(c.as_str()), "{c} isn't in the drawing any more");
            }
        }
    }

    #[test]
    fn another_theme_leaves_no_violet() {
        for (id, own) in [("ember", ""), ("mono", ""), ("paper", "light")] {
            let svg = drawn(&of(id));
            for c in of(own).c.iter().filter(|c| *c != "#ffffff") {
                assert!(!svg.contains(c.as_str()), "{id} still has {c}");
            }
            assert!(slint::Image::load_from_svg_data(svg.as_bytes()).is_ok());
        }
    }

    #[test]
    fn the_fox_stands_out_in_every_theme() {
        for t in THEMES.iter().filter(|t| t.0 != "system") {
            let f = of(t.0);
            assert_eq!(f.light, rel_lum(t.5) > 0.5, "{}: a light theme needs its own colours in light()", t.1);
            for tile in &f.c[7..10] {
                assert!(contrast(&f.c[0], tile) > 1.8, "{}: {:.2}", t.1, contrast(&f.c[0], tile));
            }
            assert!(contrast(&f.c[4], &f.c[0]) > 5.0, "{}: the eye", t.1);
        }
    }

    #[test]
    fn a_picked_colour_works_too() {
        for accent in ["#ffffff", "#ffff00", "#000000", "#e03232"] {
            let f = look(&theme_vars("custom", accent, "#101014", ""));
            assert!(contrast(&f.c[0], &f.c[7]) > 1.8 && contrast(&f.c[0], &f.c[8]) > 2.4, "{accent}");
        }
    }
}
