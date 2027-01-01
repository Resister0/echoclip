//! A person's page, from the server's list (cloud/src/apppage.js) to what ui/page_view.slint draws. Every value is checked
//! here once more: colours are #rrggbb or #rrggbbaa, numbers stay between limits, pictures only come from Echo's server, and
//! a kind this Echo doesn't know is left out. No window in here, so all of it can be tested.
use crate::i18n::tr;
use crate::{PgBand, PgBoxLook, PgClip, PgGame, PgGlow, PgInk, PgLine, PgLink, PgLook, PgPair, PgPart, PgPiece};
use serde_json::Value;
use slint::{Color, ModelRc, SharedString, VecModel};

/// the list this Echo can draw (cloud/src/parts.js LIST)
pub const KNOWS: u32 = 1;
/// more than this is never read from one page
const MOST: usize = 60;

/// The pictures of a page. A part keeps the place of its picture here; the picture itself comes when it's near the window.
#[derive(Default)]
pub struct Pics {
    /// address on the server ("" = none yet, a moving picture without a still) and the longest side it's shown at
    pub list: Vec<(String, u32)>,
}
impl Pics {
    pub fn add(&mut self, v: &Value, most: u32) -> i32 {
        let Some(p) = path(v) else { return -1 };
        self.list.push((p, most));
        self.list.len() as i32 - 1
    }
    /// a place without a picture of its own: something moving fills it
    pub fn empty(&mut self) -> i32 {
        self.list.push((String::new(), 0));
        self.list.len() as i32 - 1
    }
}

/// an address on Echo's server for a picture, a clip or a song; anything else is dropped. /glow/ and echo-card.png: what a
/// link's card shows of somebody without a banner or a picture
pub fn path(v: &Value) -> Option<String> {
    let p = v.as_str()?;
    let ok = p.len() < 200 && (p == "/echo-card.png" || ["/u/", "/s/", "/g/", "/glow/"].iter().any(|x| p.starts_with(x))) && !p.contains("..");
    (ok && p.bytes().all(|c| c.is_ascii_alphanumeric() || b"/_-.?=&".contains(&c))).then(|| p.to_string())
}

pub fn color(v: &Value) -> Color {
    let Some(h) = v.as_str().and_then(|s| s.strip_prefix('#')).filter(|h| h.len() == 6 || h.len() == 8) else { return Color::default() };
    let Ok(n) = u32::from_str_radix(h, 16) else { return Color::default() };
    let (rgb, a) = if h.len() == 8 { (n >> 8, n as u8) } else { (n, 255) };
    Color::from_argb_u8(a, (rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}
fn num(v: &Value, lo: f32, hi: f32) -> f32 {
    (v.as_f64().unwrap_or(lo as f64) as f32).clamp(lo, hi)
}
fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
/// a text from a page: no control characters, and an end
fn text(v: &Value, most: usize) -> SharedString {
    s(v).chars().filter(|c| !c.is_control() || *c == '\n').take(most).collect::<String>().into()
}
fn first(t: &str) -> SharedString {
    t.trim().chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default().into()
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map(|a| &a[..a.len().min(MOST)]).unwrap_or(&[])
}
fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}
fn glow(v: &Value) -> PgGlow {
    if v.is_null() { PgGlow::default() } else { PgGlow { r: num(&v["r"], 0.0, 80.0), c: color(&v["c"]) } }
}

/// "1.2k views", "1 view" in Echo's language
pub fn counted(n: u64, one: &str, many: &str) -> String {
    tr(&if n == 1 { one } else { many }.replace("{}", &crate::lib_profile::short(n)))
}
pub fn length(d: f64) -> String {
    let d = d.clamp(0.0, 359_999.0).round() as u64;
    match d {
        0 => String::new(),
        3600.. => format!("{}:{:02}:{:02}", d / 3600, d / 60 % 60, d % 60),
        _ => format!("{}:{:02}", d / 60, d % 60),
    }
}

fn box_look(v: &Value, pics: &mut Pics) -> PgBoxLook {
    PgBoxLook {
        fill: color(&v["fill"]),
        edge: color(&v["edge"]),
        bw: num(&v["bw"], 0.0, 6.0),
        r: num(&v["r"], 0.0, 40.0),
        title: color(&v["title"]),
        text: color(&v["text"]),
        glow: glow(&v["glow"]),
        pic: pics.add(&v["pic"], 720),
    }
}

/// the whole page's look; `z` = the sizes the website uses too
pub fn look(l: &Value, z: &Value, pics: &mut Pics) -> PgLook {
    let (page, head, frame, name, fx) = (&l["page"], &l["head"], &l["frame"], &l["name"], &l["fx"]);
    let stop = |i: usize| color(&frame["stops"][i]);
    let ink = |i: usize| color(&name["colors"][i]);
    // a page without a still for its moving background gets an empty place, the loop fills it
    let bg = match pics.add(&page["pic"], if num(&page["blur"], 0.0, 40.0) > 0.0 { 480 } else { 1600 }) {
        -1 if path(&page["video"]).is_some() => pics.empty(),
        i => i,
    };
    let size = |k: &str, i: usize, lo: f32, hi: f32| num(&z[k][i], lo, hi);
    PgLook {
        color: color(&l["color"]),
        ink: color(&l["ink"]),
        fill: color(&page["fill"]),
        width: num(&page["width"], 600.0, 2400.0),
        pic: bg,
        show: num(&page["show"], 0.0, 1.0),
        veil: color(&page["veil"]),
        full: page["full"] == true,
        col: color(&page["col"]),
        head_min: num(&head["h"][0], 60.0, 400.0),
        head_vw: num(&head["h"][1], 1.0, 60.0),
        head_max: num(&head["h"][2], 60.0, 500.0),
        c1: color(&head["c1"]),
        c2: color(&head["c2"]),
        banner: pics.add(&head["banner"], 1500),
        card: color(&head["card"]),
        card_edge: color(&head["edge"]),
        card_glow: glow(&head["glow"]),
        frame: match s(&frame["kind"]) {
            k @ ("ring" | "square" | "glow" | "double" | "dashed") => k.into(),
            "none" | "" => "none".into(),
            // a frame from a newer server: the plain ring is the nearest
            _ => "ring".into(),
        },
        f1: stop(0),
        f2: stop(1),
        f3: stop(2),
        f4: stop(3),
        two: color(&frame["c2"]),
        turn: frame["turn"] == true,
        frame_glow: glow(&frame["glow"]),
        beat: glow(&frame["beat"]),
        name_n: list(&name["colors"]).len().clamp(1, 3) as i32,
        n1: ink(0),
        n2: ink(1),
        n3: ink(2),
        name_angle: num(&name["angle"], 0.0, 360.0),
        name_weight: num(&name["weight"], 400.0, 800.0) as i32,
        name_glow: glow(&name["glow"]),
        name_min: size("name", 0, 16.0, 60.0),
        name_max: size("name", 1, 16.0, 80.0),
        title: num(&z["title"], 14.0, 48.0),
        card_w: num(&z["card"], 160.0, 800.0),
        gap_x: size("gap", 1, 0.0, 80.0),
        gap_y: size("gap", 0, 0.0, 80.0),
        top: num(&z["top"], 0.0, 120.0),
        chip: l["chip"] == true,
        clip_edge: color(&l["clip"]["edge"]),
        clip_bw: num(&l["clip"]["bw"], 0.0, 6.0),
        clip_glow: glow(&l["clip"]["glow"]),
        clip_over: glow(&l["clip"]["over"]),
        btn: color(&l["btn"]["fill"]),
        btn_ink: color(&l["btn"]["ink"]),
        btn_r: num(&l["btn"]["r"], 0.0, 999.0),
        line: color(&l["line"]),
        lead: color(&l["lead"]),
        // an older server doesn't say it
        tint: color(if l["tint"].is_string() { &l["tint"] } else { &l["color"] }),
        pulse: fx["pulse"] == true,
        shine: fx["shine"] == true,
        drift: fx["drift"] == true,
        speed: num(&fx["s"], 1.0, 30.0),
    }
}

/// the games' own icons by name, from the clips part
pub type Icons = std::collections::HashMap<String, i32>;

pub fn clip(c: &Value, sub: Option<String>, pics: &mut Pics, icons: &Icons) -> PgClip {
    let (id, game) = (text(&c["id"], 40), text(&c["game"], 80));
    let thumb = if c["thumb"] == true { pics.add(&Value::from(format!("/s/{id}.jpg")), 480) } else { -1 };
    PgClip {
        title: text(&c["title"], 200),
        sub: sub.unwrap_or_else(|| counted(c["views"].as_u64().unwrap_or(0), "{} view", "{} views")).into(),
        dur: length(c["dur"].as_f64().unwrap_or(0.0)).into(),
        pic: thumb,
        icon: icons.get(game.as_str()).copied().unwrap_or(-1),
        letter: first(&game),
        id,
        game,
        at: 0,
        shown: true,
        slide: false,
    }
}

pub fn games(c: &Value, pics: &mut Pics) -> (Vec<PgGame>, Icons) {
    let mut icons = Icons::new();
    let out = list(&c["games"])
        .iter()
        .map(|g| {
            let name = text(&g["name"], 80);
            let hash = s(&g["icon"]);
            let icon = if hash.is_empty() { -1 } else { pics.add(&Value::from(format!("/g/{hash}.png")), 64) };
            if icon >= 0 {
                icons.insert(name.to_string(), icon);
            }
            PgGame { n: g["n"].as_u64().unwrap_or(0).to_string().into(), letter: first(&name), icon, name }
        })
        .collect();
    (out, icons)
}

/// one drawing of a site's mark as the server sends it: only what an svg path is made of, up to three colours from the top down
fn ink(v: &Value) -> Option<PgInk> {
    let d = s(&v["d"]);
    if d.len() > 4000 || !d.starts_with(['M', 'm']) || !d.chars().all(|c| c.is_ascii_digit() || " .,-+MmLlHhVvCcSsQqTtAaZz".contains(c)) {
        return None;
    }
    let to: Vec<Color> = list(&v["c"]).iter().take(3).map(color).collect();
    let (c, low) = (*to.first()?, *to.last()?);
    let num = |k: &str, or: f64| v[k].as_f64().unwrap_or(or) as f32;
    Some(PgInk { d: d.into(), c, mid: to[to.len() / 2], low, s: num("s", 1.0).clamp(0.1, 4.0), x: num("x", 0.0), y: num("y", 0.0) })
}

pub fn links(h: &Value) -> Vec<PgLink> {
    list(&h["links"])
        .iter()
        .map(|l| PgLink {
            site: text(&l["site"], 40),
            mark: ModelRc::new(VecModel::from(list(&l["mark"]).iter().take(6).filter_map(ink).collect::<Vec<_>>())),
            col: color(&l["color"]),
            url: Some(s(&l["url"])).filter(|u| u.starts_with("https://")).unwrap_or("").into(),
            name: text(&l["name"], 80),
        })
        .collect()
}

fn pair(name: &str, value: impl Into<SharedString>) -> PgPair {
    PgPair { name: name.into(), value: value.into() }
}
fn likes(n: u64) -> String {
    counted(n, "{} like", "{} likes")
}
fn joined(parts: &[&str]) -> String {
    parts.iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(" · ")
}

/// one part, or None for a kind this Echo doesn't know
fn part(p: &Value, l: &Value, pics: &mut Pics, icons: &Icons) -> Option<PgPart> {
    let k = s(&p["k"]);
    let base = PgPart { k: k.into(), clip: PgClip { pic: -1, icon: -1, ..Default::default() }, ..Default::default() };
    let n = |v: &Value| v.as_u64().unwrap_or(0);
    let own = &l["boxes"][k];
    let look = |pics: &mut Pics| box_look(if own.is_null() { &l["box"] } else { own }, pics);
    Some(match k {
        "head" | "clips" | "wall" => base,
        "featured" => {
            let c = &p["clip"];
            let mut rows = vec![pair(if n(&c["views"]) == 1 { "view" } else { "views" }, crate::lib_profile::short(n(&c["views"])))];
            if p["shown"] == true {
                rows.push(pair(if n(&c["likes"]) == 1 { "like" } else { "likes" }, crate::lib_profile::short(n(&c["likes"]))));
                rows.push(pair(if n(&c["comments"]) == 1 { "comment" } else { "comments" }, crate::lib_profile::short(n(&c["comments"]))));
            }
            let icon = s(&p["icon"]);
            let mut big = clip(c, None, pics, icons);
            if big.pic >= 0 {
                pics.list[big.pic as usize].1 = 960;
            }
            if big.icon < 0 && !icon.is_empty() {
                big.icon = pics.add(&Value::from(format!("/g/{icon}.png")), 64);
            }
            let side = &p["side"];
            let liked = s(&side["tag"]) == "liked";
            let sides = if side["clip"].is_object() {
                let x = &side["clip"];
                let sub = if liked { likes(n(&x["likes"])) } else { counted(n(&x["views"]), "{} view", "{} views") };
                vec![clip(x, Some(joined(&[&sub, s(&x["game"])])), pics, icons)]
            } else {
                vec![]
            };
            let said = &p["said"];
            let facts = text(&p["recorded"], 80);
            // "Recorded in 1440p · 60 fps" as a small row of its facts
            let facts = facts.strip_prefix("Recorded in ").unwrap_or(&facts).to_uppercase().replace(" · ", "  "); // sample text
            let lines = if said.is_object() {
                vec![PgLine { pieces: model(vec![PgPiece { under: text(&said["name"], 40), text: text(&said["text"], 200), ..Default::default() }]) }]
            } else {
                vec![]
            };
            PgPart {
                sub: joined(&[&big.game, &crate::badge_when::short(p["at"].as_i64().unwrap_or(0))]).into(),
                tag: facts.into(),
                title: match s(&side["tag"]) {
                    "liked" => tr("Most liked"),
                    "newest" => tr("Newest clip"),
                    "watched" => tr("Most watched clip"),
                    _ => tr("Another clip"),
                }
                .into(),
                text: text(&p["about"], 240),
                clip: big,
                clips: model(sides),
                rows: model(rows),
                lines: model(lines),
                ..base
            }
        }
        "pinned" => PgPart { clips: model(list(&p["clips"]).iter().map(|c| clip(c, None, pics, icons)).collect()), ..base },
        "numbers" => {
            let mut rows = vec![
                pair(if n(&p["likes"]) == 1 { "like on clips" } else { "likes on clips" }, crate::lib_profile::short(n(&p["likes"]))),
                pair(if n(&p["comments"]) == 1 { "comment" } else { "comments" }, crate::lib_profile::short(n(&p["comments"]))),
            ];
            if !s(&p["topGame"]).is_empty() {
                rows.push(pair("clipped most", text(&p["topGame"], 80)));
            }
            rows.push(pair("joined", crate::badge_when::short(p["joined"].as_i64().unwrap_or(0))));
            PgPart { rows: model(rows), look: look(pics), ..base }
        }
        "moments" => PgPart {
            title: tr("Best moments").into(),
            clips: model(list(&p["rows"]).iter().map(|r| clip(&r["clip"], Some(text(&r["word"], 40).into()), pics, icons)).collect()),
            look: look(pics),
            ..base
        },
        "note" => {
            let t = text(&p["title"], 60);
            PgPart { title: if t.is_empty() { tr("About me").into() } else { t }, text: text(&p["text"], 1000), look: look(pics), ..base }
        }
        "favgame" => {
            let mut c = clip(&p["clip"], None, pics, icons);
            c.game = text(&p["game"], 80);
            let sub = joined(&[&counted(n(&p["n"]), "{} clip", "{} clips"), &counted(n(&p["views"]), "{} view", "{} views")]);
            PgPart { title: tr("Favourite game").into(), sub: sub.into(), clip: c, look: look(pics), ..base }
        }
        "toplike" => {
            let c = &p["clip"];
            PgPart {
                title: tr("Most liked clip").into(),
                sub: joined(&[&likes(n(&c["likes"])), s(&c["game"])]).into(),
                clip: clip(c, None, pics, icons),
                look: look(pics),
                ..base
            }
        }
        "setup" => PgPart {
            title: tr("Setup").into(),
            rows: model(list(&p["rows"]).iter().map(|r| PgPair { name: text(&r["name"], 40), value: text(&r["value"], 120) }).collect()),
            look: look(pics),
            ..base
        },
        "box" => PgPart {
            title: text(&p["title"], 60),
            lines: model(list(&p["rows"]).iter().map(|r| PgLine { pieces: model(list(r).iter().filter_map(|q| piece(q, pics)).collect()) }).collect()),
            look: look(pics),
            ..base
        },
        _ => return None,
    })
}

fn piece(q: &Value, pics: &mut Pics) -> Option<PgPiece> {
    let (t, to) = (s(&q["t"]), s(&q["to"]));
    let base = PgPiece { t: t.into(), text: text(&q["text"], 300), pic: -1, ..Default::default() };
    Some(match t {
        "text" => PgPiece { strong: q["strong"] == true, ..base },
        "num" => PgPiece { under: text(&q["under"], 80), ..base },
        "bar" => PgPiece { part: num(&q["part"], 0.0, 1.0), ..base },
        // what a press may do is a fixed list; a page is a path on Echo's site
        "link" if matches!(s(&q["do"]), "clip" | "profile" | "game") || (s(&q["do"]) == "page" && site_path(to)) => PgPiece { r#do: s(&q["do"]).into(), to: to.into(), ..base },
        "pic" => PgPiece { pic: pics.add(&Value::from(format!("/s/{}.jpg", s(&q["clip"]))), 320), to: text(&q["clip"], 40), ..base },
        _ => return None,
    })
}
/// "/pricing" and the like: never "//somewhere.else"
pub fn site_path(p: &str) -> bool {
    p.starts_with('/') && !p.starts_with("//") && p.len() < 200 && p.bytes().all(|c| c.is_ascii_alphanumeric() || b"/_-?=&#".contains(&c))
}

/// The page's rows: boxes that fit half a row stand next to each other, the way the server marked them.
/// The second answer: something was left out because this Echo doesn't know it.
pub fn bands(parts: &Value, l: &Value, pics: &mut Pics, icons: &Icons) -> (Vec<PgBand>, bool) {
    const BOXES: [&str; 6] = ["moments", "note", "favgame", "toplike", "setup", "box"];
    let (mut out, mut newer): (Vec<PgBand>, bool) = (vec![], false);
    let (mut half, mut any_box) = (false, false);
    let all = list(parts);
    for p in all {
        let Some(mut x) = part(p, l, pics, icons) else {
            newer = true;
            continue;
        };
        let k = s(&p["k"]);
        let boxed = BOXES.contains(&k);
        // boxes can stand above the big clip and under the clips: the first of each group keeps its room
        let box_row = boxed || k == "numbers";
        if box_row && !any_box {
            x.tag = "first".into();
        }
        any_box = box_row;
        if boxed && half {
            if let Some(b) = out.last_mut() {
                b.b = x;
                b.two = true;
            }
            half = false;
            continue;
        }
        half = boxed && p["wide"] != true;
        out.push(PgBand { k: if boxed { "boxes" } else { k }.into(), a: x, ..Default::default() });
    }
    let has = |k: &str| all.iter().any(|p| s(&p["k"]) == k);
    let none = !has("featured") && !has("pinned") && !all.iter().any(|p| s(&p["k"]) == "clips" && !list(&p["clips"]).is_empty());
    if none {
        // after the head and the clips row, before the boxes
        let at = out.iter().rposition(|b| b.k == "head" || b.k == "clips").map_or(0, |i| i + 1);
        out.insert(at, PgBand { k: "empty".into(), ..Default::default() });
    }
    (out, newer)
}

/// a name of only small letters has its badges a little lower, like on the website
pub fn low(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| "acegmnopqrsuvwxyz .,_-".contains(c)) // sample text
}

/// a page's list without what moves by itself (views, likes, a "since" the server counts from now): two lists that differ only in those look the same
pub fn steady(v: &Value) -> Value {
    match v {
        Value::Object(o) => o.iter().filter(|(k, _)| !matches!(k.as_str(), "views" | "likes" | "comments" | "followers" | "premiumSince" | "at")).map(|(k, v)| (k.clone(), steady(v))).collect::<serde_json::Map<_, _>>().into(),
        Value::Array(x) => x.iter().map(steady).collect::<Vec<_>>().into(),
        _ => v.clone(),
    }
}

#[cfg(test)]
#[path = "pagelook_tests.rs"]
mod pages;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_numbers_changed() {
        let page = |views: u32, title: &str| serde_json::json!({ "parts": [{ "k": "head", "counts": { "views": views, "clips": 2 } }, { "clips": [{ "title": title, "likes": views }] }] });
        assert_eq!(steady(&page(1, "a")), steady(&page(9, "a")));
        assert_ne!(steady(&page(1, "a")), steady(&page(1, "b")));
        // a plan that was given: the server counts "since" from now
        let given = |t: u64| serde_json::json!({ "k": "head", "premiumSince": t, "badges": [{ "id": "premium", "when": { "text": "Since {}", "at": t } }] });
        assert_eq!(steady(&given(100)), steady(&given(101)));
    }

    #[test]
    fn words_and_lengths() {
        assert_eq!((length(0.0), length(4.4), length(61.0), length(3725.0)), ("".into(), "0:04".into(), "1:01".into(), "1:02:05".into()));
        assert_eq!((counted(1, "{} view", "{} views"), counted(1234, "{} view", "{} views")), ("1 view".into(), "1.2k views".into()));
        assert!(low("nosamayy") && !low("Mira") && !low("bold") && !low(""));
    }
}
