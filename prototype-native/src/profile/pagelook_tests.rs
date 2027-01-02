//! Tests of pagelook.rs: the five test profiles as the server answers them (cloud/test/testsite.mjs), and values that
//! aren't what they should be.
use super::*;
use serde_json::json;
use slint::Model;

/// written by `node cloud/test/pages.mjs`: { empty: {...}, plain: {...}, everything: {...}, longnames: {...}, german: {...} }
fn page(k: &str) -> Value {
    let all: Value = serde_json::from_str(include_str!("../../testdata/pages.json")).expect("pages.json");
    all[k].clone()
}
fn draw(v: &Value) -> (PgLook, Vec<PgBand>, bool, Pics) {
    let mut pics = Pics::default();
    let l = look(&v["look"], &v["sizes"], &mut pics);
    let clips = v["parts"].as_array().and_then(|a| a.iter().find(|p| p["k"] == "clips")).cloned().unwrap_or_default();
    let (_, icons) = games(&clips, &mut pics);
    let (b, newer) = bands(&v["parts"], &v["look"], &mut pics, &icons);
    (l, b, newer, pics)
}
fn kinds(b: &[PgBand]) -> Vec<String> {
    b.iter().map(|x| if x.two { format!("{}+{}", x.a.k, x.b.k) } else if x.k == "boxes" { x.a.k.to_string() } else { x.k.to_string() }).collect()
}

#[test]
fn the_five_pages_come_out_in_order() {
    let (l, b, newer, pics) = draw(&page("everything"));
    assert!(!newer);
    assert_eq!(kinds(&b), ["head", "featured", "pinned", "clips", "numbers", "moments", "setup+note", "favgame", "wall"]);
    assert_eq!((l.frame.as_str(), l.name_n, l.turn, l.name_weight), ("ring", 3, true, 700));
    assert!(l.pulse && l.shine && l.drift && l.speed == 3.0);
    assert!(l.banner >= 0 && l.pic >= 0 && l.full);
    assert!(pics.list.iter().all(|(p, most)| p.starts_with('/') && *most > 0));
    assert_eq!(b[5].a.clips.row_count(), 3);
    assert_eq!(kinds(&draw(&page("empty")).1)[..2], ["head", "empty"]);
    assert_eq!(kinds(&draw(&page("plain")).1)[..2], ["head", "clips"]);
    for k in ["longnames", "german"] {
        let (_, b, newer, _) = draw(&page(k));
        assert!(!newer && b.len() > 1, "{k}");
    }
}

/// the order from /customize: boxes above the featured clip stay there, and both groups of boxes keep their room
#[test]
fn boxes_stand_above_and_under_the_featured_clip() {
    let mut v = page("everything");
    let all = v["parts"].as_array().cloned().unwrap_or_default();
    let take = |k: &str| all.iter().find(|p| p["k"] == k).cloned().unwrap_or_else(|| panic!("{k}"));
    v["parts"] = json!(["head", "numbers", "featured", "clips", "moments", "favgame"].map(take));
    let (_, b, newer, _) = draw(&v);
    assert!(!newer);
    assert_eq!(kinds(&b), ["head", "numbers", "featured", "clips", "moments", "favgame"]);
    assert_eq!(b.iter().filter(|x| x.a.tag == "first").map(|x| x.a.k.to_string()).collect::<Vec<_>>(), ["numbers", "moments"]);
}

/// a featured clip that only has a link is still a clip on the page
#[test]
fn no_clips_yet_is_not_said_under_a_featured_clip() {
    let (mut v, full) = (page("empty"), page("everything"));
    let feat = full["parts"].as_array().and_then(|a| a.iter().find(|p| p["k"] == "featured")).cloned().expect("featured");
    assert!(kinds(&draw(&v).1).contains(&"empty".to_string()));
    v["parts"].as_array_mut().expect("parts").insert(1, feat);
    assert!(!kinds(&draw(&v).1).contains(&"empty".to_string()));
}

#[test]
fn only_real_colours_and_numbers_get_through() {
    for bad in [json!("red"), json!("#12345"), json!("url(x)"), json!(7), Value::Null, json!("#zzzzzz")] {
        assert_eq!(color(&bad), Color::default(), "{bad}");
    }
    assert_eq!(color(&json!("#ff8000")), Color::from_rgb_u8(255, 128, 0));
    assert_eq!(color(&json!("#ff800080")), Color::from_argb_u8(128, 255, 128, 0));
    let mut v = page("everything");
    v["look"]["box"]["bw"] = json!(5000);
    v["look"]["head"]["h"] = json!([1e9, -4, "x"]);
    v["look"]["name"]["angle"] = json!(-1);
    v["look"]["fx"]["s"] = json!(0);
    v["look"]["frame"]["kind"] = json!("a_new_one");
    let (l, b, _, _) = draw(&v);
    assert_eq!((l.head_min, l.head_vw, l.name_angle, l.speed, l.frame.as_str()), (400.0, 1.0, 0.0, 1.0, "ring"));
    assert!(b.iter().all(|x| x.a.look.bw <= 6.0));
}

#[test]
fn pictures_only_from_echo_s_server() {
    for ok in ["/u/mira/banner?v=4", "/s/abc123.jpg", "/g/0a1b.png"] {
        assert_eq!(path(&json!(ok)).as_deref(), Some(ok));
    }
    for bad in ["https://example.com/a.png", "//example.com/a.png", "/u/../admin", "/admin/x", "", "/s/a b.jpg", "/u/x\"y"] {
        assert_eq!(path(&json!(bad)), None, "{bad}");
    }
    let l = links(&json!({ "links": [{ "site": "A", "url": "javascript:alert(1)" }, { "site": "B", "url": "https://twitch.tv/x", "mark": [{ "d": "M7 4v16l13-8z", "c": ["#ff0000"], "s": 0.5 }] }, { "site": "C", "mark": [{ "d": "url(x)", "c": ["#ff0000"] }, { "d": "M0 0z", "c": [] }] }] }));
    assert_eq!((l[0].url.as_str(), l[1].url.as_str()), ("", "https://twitch.tv/x"));
    assert_eq!((l[0].mark.row_count(), l[1].mark.row_count(), l[2].mark.row_count()), (0, 1, 0), "only a drawing with a colour");
}

#[test]
fn a_kind_from_a_newer_server_is_left_out_and_said() {
    let mut v = page("plain");
    v["parts"].as_array_mut().unwrap().push(json!({ "k": "globe", "x": 1 }));
    let n = draw(&page("plain")).1.len();
    let (_, b, newer, _) = draw(&v);
    assert!(newer && b.len() == n);
}

#[test]
fn a_box_made_on_the_server() {
    let mut pics = Pics::default();
    let rows = json!([{ "k": "box", "title": "Season", "wide": true, "rows": [
        [{ "t": "text", "text": "K/D", "strong": true }, { "t": "num", "text": "2.1", "under": "this week" }, { "t": "bar", "part": 9 }],
        [{ "t": "link", "text": "x", "do": "page", "to": "//evil.example" }, { "t": "link", "text": "y", "do": "run", "to": "/a" }, { "t": "link", "text": "z", "do": "page", "to": "/pricing" }],
        [{ "t": "script" }]] }]);
    let (b, _) = bands(&rows, &page("plain")["look"], &mut pics, &Icons::new());
    let lines: Vec<PgLine> = b.iter().find(|x| x.k == "boxes").unwrap().a.lines.iter().collect();
    assert_eq!(lines.iter().map(|l| l.pieces.row_count()).collect::<Vec<_>>(), [3, 1, 0]);
    assert_eq!(lines[0].pieces.row_data(2).unwrap().part, 1.0);
    assert_eq!(lines[1].pieces.row_data(0).unwrap().to, "/pricing");
}
