//! Echo Profile > Your page: the parts of the profile page that /customize sets (featured clip, boxes and their order,
//! ring style, name in two colours, links, Best moments, Setup). Plain data here: read from the server's /profile/me,
//! changed by the page's actions, written back as the body of POST /profile/look. The window side is lib_profile_look.rs.

use serde_json::{json, Value};

/// the boxes on the page, in the server's names; the last two only show with Echo Premium
pub const BOXES: [&str; 5] = ["featured", "games", "numbers", "moments", "setup"];
pub const PREMIUM_BOXES: [&str; 2] = ["moments", "setup"];
pub const RINGS: [&str; 3] = ["turn", "still", "glow"];
pub const MAX_LINKS: usize = 6;
pub const MAX_MOMENTS: usize = 4;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub featured: String,
    pub grad: bool,
    pub ringstyle: String,
    pub order: Vec<String>,
    pub off: Vec<String>,
    /// (clip id, word)
    pub moments: Vec<(String, String)>,
    /// (field key, text), in the server's field order
    pub setup: Vec<(String, String)>,
    /// (site key, name)
    pub links: Vec<(String, String)>,
    // what the server offers (the lists can grow without a new Echo)
    pub sites: Vec<(String, String)>,
    pub labels: Vec<String>,
    pub fields: Vec<(String, String)>,
    // the pictures set on the website
    pub has_bg: bool,
    pub has_banner: bool,
    pub has_av: bool,
    /// Echo Premium: its boxes show in the list
    pub pro: bool,
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

impl Look {
    /// from GET /profile/me's "look"
    pub fn from_me(me: &Value) -> Look {
        let l = &me["look"];
        let c = &l["cases"];
        let mut order: Vec<String> = c["order"].as_array().map(|a| a.iter().map(s).filter(|k| BOXES.contains(&k.as_str())).collect()).unwrap_or_default();
        // a box the server's list doesn't have yet goes at the end
        for b in BOXES {
            if !order.iter().any(|k| k == b) {
                order.push(b.into());
            }
        }
        let fields: Vec<(String, String)> = l["setup_fields"].as_array().map(|a| a.iter().map(|f| (s(&f[0]), s(&f[1]))).filter(|f| !f.0.is_empty()).collect()).unwrap_or_default();
        let setup = fields.iter().map(|(k, _)| (k.clone(), s(&c["setup"][k]))).collect();
        let mut sites: Vec<(String, String)> = l["links"].as_object().map(|o| o.iter().map(|(k, n)| (k.clone(), s(n))).collect()).unwrap_or_default();
        sites.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
        Look {
            featured: s(&l["featured"]),
            grad: l["grad"].as_bool().unwrap_or(false),
            ringstyle: Some(s(&l["ringstyle"])).filter(|r| RINGS.contains(&r.as_str())).unwrap_or_else(|| "turn".into()),
            order,
            off: c["off"].as_array().map(|a| a.iter().map(s).filter(|k| BOXES.contains(&k.as_str())).collect()).unwrap_or_default(),
            moments: c["moments"].as_array().map(|a| a.iter().take(MAX_MOMENTS).map(|m| (s(&m["id"]), s(&m["label"]))).filter(|m| !m.0.is_empty()).collect()).unwrap_or_default(),
            setup,
            links: c["about"]["links"].as_array().map(|a| a.iter().take(MAX_LINKS).map(|x| (s(&x["k"]), s(&x["v"]))).collect()).unwrap_or_default(),
            sites,
            labels: l["labels"].as_array().map(|a| a.iter().map(s).collect()).unwrap_or_default(),
            fields,
            has_bg: !s(&l["bg"]).is_empty(),
            has_banner: !s(&l["banner"]).is_empty(),
            has_av: !s(&l["av"]).is_empty(),
            pro: me["premium"].as_bool().or(me["supporter"].as_bool()).unwrap_or(false),
        }
    }

    /// the boxes the page shows in the list (without Premium the Premium ones stay hidden, and keep their place)
    pub fn boxes(&self) -> Vec<String> {
        self.order.iter().filter(|k| self.pro || !PREMIUM_BOXES.contains(&k.as_str())).cloned().collect()
    }

    /// what the user may change and what was loaded, for the save bar
    fn edits(&self) -> (&String, bool, &String, &Vec<String>, &Vec<String>, &Vec<(String, String)>, &Vec<(String, String)>, &Vec<(String, String)>) {
        (&self.featured, self.grad, &self.ringstyle, &self.order, &self.off, &self.moments, &self.setup, &self.links)
    }
    pub fn same_edits(&self, other: &Look) -> bool {
        self.edits() == other.edits()
    }

    /// the body of POST /profile/look: without Premium only what free profiles have (the server keeps the rest)
    pub fn save_body(&self, pro: bool) -> Value {
        let mut b = json!({ "featured": self.featured, "order": self.order, "off": self.off });
        if pro {
            b["grad"] = json!(self.grad);
            b["ringstyle"] = json!(self.ringstyle);
            b["moments"] = Value::Array(self.moments.iter().filter(|m| !m.0.is_empty()).map(|(id, w)| json!({ "id": id, "label": w })).collect());
            b["setup"] = Value::Object(self.setup.iter().map(|(k, v)| (k.clone(), json!(v.trim()))).collect());
            b["about"] = json!({ "links": self.links.iter().filter(|l| !l.0.is_empty() && !l.1.trim().is_empty()).map(|(k, v)| json!({ "k": k, "v": v.trim() })).collect::<Vec<_>>() });
        }
        b
    }

    /// one change from the page; false = nothing changed
    pub fn apply(&mut self, a: &LookAct) -> bool {
        let before = self.clone();
        match a {
            LookAct::Featured(id) => self.featured = id.clone(),
            LookAct::Grad(on) => self.grad = *on,
            LookAct::Ring(r) => {
                if RINGS.contains(&r.as_str()) {
                    self.ringstyle = r.clone()
                }
            }
            LookAct::BoxOn(k, on) => {
                self.off.retain(|x| x != k);
                if !on && BOXES.contains(&k.as_str()) {
                    self.off.push(k.clone());
                }
            }
            LookAct::BoxMove(k, d) => {
                // the neighbour in the shown list: a free profile steps over the hidden Premium boxes
                let shown = self.boxes();
                if let Some(i) = shown.iter().position(|x| x == k) {
                    let j = i as i64 + d;
                    if j >= 0 && (j as usize) < shown.len() {
                        let other = shown[j as usize].clone();
                        let (a, b) = (self.order.iter().position(|x| x == k), self.order.iter().position(|x| *x == other));
                        if let (Some(a), Some(b)) = (a, b) {
                            self.order.swap(a, b);
                        }
                    }
                }
            }
            LookAct::LinkSite(i, k) => {
                if *i < MAX_LINKS {
                    while self.links.len() <= *i {
                        self.links.push(Default::default());
                    }
                    self.links[*i].0 = k.clone();
                }
            }
            LookAct::LinkName(i, v) => {
                if *i < MAX_LINKS {
                    while self.links.len() <= *i {
                        self.links.push(Default::default());
                    }
                    self.links[*i].1 = v.chars().take(40).collect();
                }
            }
            LookAct::LinkAdd => {
                if self.links.len() < MAX_LINKS {
                    self.links.push(Default::default())
                }
            }
            LookAct::LinkRemove(i) => {
                if *i < self.links.len() {
                    self.links.remove(*i);
                }
            }
            LookAct::MomentClip(i, id) => {
                if *i < MAX_MOMENTS {
                    while self.moments.len() <= *i {
                        self.moments.push((String::new(), self.labels.first().cloned().unwrap_or_else(|| "Moment".into())));
                    }
                    self.moments[*i].0 = id.clone();
                }
            }
            LookAct::MomentWord(i, w) => {
                if *i < self.moments.len() {
                    self.moments[*i].1 = w.clone();
                }
            }
            LookAct::Setup(k, v) => {
                if let Some(f) = self.setup.iter_mut().find(|f| &f.0 == k) {
                    f.1 = v.chars().take(48).collect();
                }
            }
        }
        *self != before
    }
}

/// what the Your page part of the window asks for: Pp.act(what, arg)
#[derive(Clone, Debug, PartialEq)]
pub enum LookAct {
    Featured(String),
    Grad(bool),
    Ring(String),
    BoxOn(String, bool),
    BoxMove(String, i64),
    LinkSite(usize, String),
    LinkName(usize, String),
    LinkAdd,
    LinkRemove(usize),
    MomentClip(usize, String),
    MomentWord(usize, String),
    Setup(String, String),
}

impl LookAct {
    /// `arg` is "<number or key>|<value>" where two things are needed
    pub fn parse(what: &str, arg: &str) -> Option<LookAct> {
        let (a, b) = arg.split_once('|').unwrap_or((arg, ""));
        let n = || a.parse::<usize>().ok();
        Some(match what {
            "featured" => LookAct::Featured(arg.into()),
            "grad" => LookAct::Grad(arg == "1"),
            "ring" => LookAct::Ring(arg.into()),
            "box-on" => LookAct::BoxOn(a.into(), b == "1"),
            "box-move" => LookAct::BoxMove(a.into(), b.parse().ok()?),
            "link-site" => LookAct::LinkSite(n()?, b.into()),
            "link-name" => LookAct::LinkName(n()?, b.into()),
            "link-add" => LookAct::LinkAdd,
            "link-remove" => LookAct::LinkRemove(n()?),
            "moment-clip" => LookAct::MomentClip(n()?, b.into()),
            "moment-word" => LookAct::MomentWord(n()?, b.into()),
            "setup" => LookAct::Setup(a.into(), b.into()),
            _ => return None,
        })
    }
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

    fn me() -> Value {
        json!({ "look": {
            "featured": "abc", "grad": true, "ringstyle": "glow",
            "cases": { "order": ["games", "featured", "numbers", "moments"], "off": ["numbers"],
                "moments": [{ "id": "c1", "label": "Ace" }], "setup": { "gpu": "RX 9070 XT" },
                "about": { "links": [{ "k": "twitch", "v": "someone" }] } },
            "labels": ["Ace", "Clutch"], "links": { "twitch": "Twitch", "youtube": "YouTube" },
            "setup_fields": [["gpu", "Graphics"], ["cpu", "Processor"]], "bg": "/u/x/bg?v=1", "banner": "", "av": "" } })
    }

    #[test]
    fn reads_what_the_server_sends() {
        let l = Look::from_me(&me());
        assert_eq!(l.featured, "abc");
        assert_eq!(l.ringstyle, "glow");
        // "setup" wasn't in the saved order: it goes at the end
        assert_eq!(l.order, vec!["games", "featured", "numbers", "moments", "setup"]);
        assert_eq!(l.setup, vec![("gpu".into(), "RX 9070 XT".into()), ("cpu".into(), String::new())]);
        assert_eq!(l.sites[0].1, "Twitch");
        assert!(l.has_bg && !l.has_banner);
        assert_eq!(l.boxes(), vec!["games", "featured", "numbers"]);
        // nothing there at all (an old server): every box, the turning ring
        let e = Look::from_me(&json!({}));
        assert_eq!(e.order.len(), 5);
        assert_eq!(e.ringstyle, "turn");
    }

    #[test]
    fn actions_change_the_look() {
        let mut l = Look::from_me(&me());
        let old = l.clone();
        assert!(l.apply(&LookAct::parse("box-on", "numbers|1").unwrap()));
        assert!(l.off.is_empty());
        assert!(l.apply(&LookAct::parse("box-move", "featured|-1").unwrap()));
        assert_eq!(&l.order[..2], &["featured", "games"]);
        // the first box can't go further up
        assert!(!l.apply(&LookAct::parse("box-move", "featured|-1").unwrap()));
        assert!(l.apply(&LookAct::parse("link-site", "1|youtube").unwrap()));
        assert!(l.apply(&LookAct::parse("link-name", "1|  me ").unwrap()));
        assert!(l.apply(&LookAct::parse("moment-clip", "1|c2").unwrap()));
        assert_eq!(l.moments[1], ("c2".into(), "Ace".into()));
        assert!(l.apply(&LookAct::parse("setup", "cpu|9800X3D").unwrap()));
        assert!(!l.apply(&LookAct::parse("ring", "spin").unwrap()));
        assert!(!l.same_edits(&old));
        assert!(LookAct::parse("nope", "").is_none());
        // free: "numbers" down steps over the hidden "moments" and "setup", so it's already last
        let mut f = Look::from_me(&me());
        assert!(!f.apply(&LookAct::parse("box-move", "numbers|1").unwrap()));
        assert!(f.apply(&LookAct::parse("box-move", "numbers|-1").unwrap()));
        assert_eq!(f.boxes(), vec!["games", "numbers", "featured"]);
        assert!(LookAct::parse("link-name", "x|y").is_none());
    }

    #[test]
    fn the_save_body_holds_only_what_the_plan_has() {
        let mut l = Look::from_me(&me());
        l.apply(&LookAct::LinkAdd);
        let free = l.save_body(false);
        assert!(free.get("moments").is_none() && free.get("about").is_none());
        assert_eq!(free["featured"], "abc");
        let pro = l.save_body(true);
        // the empty link row isn't sent
        assert_eq!(pro["about"]["links"].as_array().unwrap().len(), 1);
        assert_eq!(pro["setup"]["gpu"], "RX 9070 XT");
        assert_eq!(pro["ringstyle"], "glow");
    }
}
