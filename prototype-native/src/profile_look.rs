//! The colours at the top of a profile (banner, name, the ring around the picture), worked out from the theme set on the
//! website's Customise page. Plain data here; lib_profile.rs hands it to the window.

use serde_json::Value;

fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

/// The header's colours as the website draws them (cloud/src/theme.js themeCss): the theme set on the Customise page wins
/// over the two profile colours. `color2` is already "" without Premium, like on the site.
#[derive(Debug, PartialEq)]
pub struct HeadPaint {
    /// the banner's two glows and how strong the second one is
    pub c1: String,
    pub c2: String,
    pub c2_alpha: f32,
    /// the name: empty = the app's text colour, one = a plain colour, two or three = a gradient
    pub name: Vec<String>,
    pub angle: f32,
    /// the ring around the picture (theme.js "the frame around the picture"): its three colours with their opacity, in the
    /// site's order (first, second at 35 %, first at 70 %, the third, first), and whether the frame is the rounded square
    pub ring: [(String, f32); 3],
    pub square: bool,
}

fn mix_white(c: &str, part: f32) -> String {
    let h = |i: usize| u8::from_str_radix(c.get(i..i + 2).unwrap_or("ff"), 16).unwrap_or(255) as f32;
    let m = |v: f32| (v * part + 255.0 * (1.0 - part)).round() as u8;
    format!("#{:02x}{:02x}{:02x}", m(h(1)), m(h(3)), m(h(5)))
}

pub fn head_paint(theme: &Value, color: &str, color2: &str) -> HeadPaint {
    let c = |v: &Value| Some(s(v)).filter(|x| x.len() == 7 && x.starts_with('#'));
    let (h, n) = (&theme["head"], &theme["name"]);
    let (h1, h2) = (c(&h["c1"]), c(&h["c2"]));
    let second = if color2.is_empty() { color } else { color2 };
    let (c2, c2_alpha) = if h1.is_some() || h2.is_some() {
        (h2.unwrap_or_else(|| second.to_string()), 0.7)
    } else if color2.is_empty() {
        (color.to_string(), 0.4)
    } else {
        (color2.to_string(), 0.7)
    };
    let name = if s(&n["style"]) == "grad" {
        let g2 = c(&n["g2"]).unwrap_or_else(|| if color2.is_empty() { mix_white(color, 0.35) } else { color2.to_string() });
        [Some(c(&n["g1"]).unwrap_or_else(|| color.to_string())), Some(g2), c(&n["g3"])].into_iter().flatten().collect()
    } else {
        c(&n["ink"]).into_iter().collect()
    };
    // 6 Dec 2026: the ring kept the two old profile colours while the site uses the frame's own (Customise > Picture)
    let av = &theme["av"];
    let (r1, r2) = (c(&av["c1"]).unwrap_or_else(|| color.to_string()), c(&av["c2"]));
    let ring = [
        (r1.clone(), 1.0),
        r2.clone().map(|x| (x, 1.0)).unwrap_or_else(|| if color2.is_empty() { ("#ffffff".into(), 0xb0 as f32 / 255.0) } else { (color2.to_string(), 1.0) }),
        (r2.unwrap_or_else(|| r1.clone()), 0xaa as f32 / 255.0),
    ];
    HeadPaint { c1: h1.unwrap_or_else(|| color.to_string()), c2, c2_alpha, name, angle: n["angle"].as_f64().unwrap_or(90.0) as f32, ring, square: s(&av["frame"]) == "square" }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_header_follows_the_theme_from_the_website() {
        // no theme: the two profile colours, as before
        let p = head_paint(&json!({}), "#3366ff", "#ff2222");
        assert_eq!((p.c1.as_str(), p.c2.as_str(), p.c2_alpha, p.name.len()), ("#3366ff", "#ff2222", 0.7, 0));
        assert_eq!(head_paint(&json!({}), "#3366ff", "").c2_alpha, 0.4);
        // banner colours and a name gradient picked on the Customise page win
        let t = json!({ "head": { "c1": "#5522ff", "c2": "#22cc55" }, "name": { "style": "grad", "g1": "#7c5cff", "g2": "", "g3": "", "angle": 45 } });
        let p = head_paint(&t, "#3366ff", "#ff2222");
        assert_eq!((p.c1.as_str(), p.c2.as_str(), p.angle), ("#5522ff", "#22cc55", 45.0));
        assert_eq!(p.name, vec!["#7c5cff".to_string(), "#ff2222".into()]);
        // only one banner colour set: the other one is the profile colour
        let p = head_paint(&json!({ "head": { "c1": "", "c2": "#22cc55" } }), "#3366ff", "");
        assert_eq!((p.c1.as_str(), p.c2.as_str(), p.c2_alpha), ("#3366ff", "#22cc55", 0.7));
        // a gradient without a second colour fades to a light version of the first, like the site
        assert_eq!(head_paint(&json!({ "name": { "style": "grad" } }), "#000000", "").name[1], "#a6a6a6");
        // a plain name colour; a bad value is ignored
        assert_eq!(head_paint(&json!({ "name": { "ink": "#ffcc00" } }), "#000000", "").name, vec!["#ffcc00".to_string()]);
        assert!(head_paint(&json!({ "head": { "c1": "red" }, "name": { "ink": "url(x)" } }), "#000000", "").name.is_empty());
    }

    #[test]
    fn the_ring_uses_the_frame_colours_from_the_website() {
        let t = json!({ "av": { "frame": "ring", "c1": "#22e4ff", "c2": "#ff2bd6" } });
        let p = head_paint(&t, "#3366ff", "#ff2222");
        assert_eq!(p.ring[0], ("#22e4ff".to_string(), 1.0));
        assert_eq!(p.ring[1], ("#ff2bd6".to_string(), 1.0));
        assert_eq!(p.ring[2].0, "#ff2bd6");
        assert!(!p.square);
        // no frame colours: the profile colour, then the second colour - or see-through white without one, like the site
        let p = head_paint(&json!({ "av": { "frame": "square" } }), "#3366ff", "");
        assert_eq!((p.ring[0].0.as_str(), p.ring[1].0.as_str(), p.ring[2].0.as_str()), ("#3366ff", "#ffffff", "#3366ff"));
        assert!(p.ring[1].1 < 0.7 && p.square);
        assert_eq!(head_paint(&json!({}), "#3366ff", "#ff2222").ring[1].0, "#ff2222");
    }
}
