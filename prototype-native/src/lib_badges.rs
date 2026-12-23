//! The badges of a profile, from what the server sends to what ui/badge_tip.slint draws. Which badges there are, how they
//! look and what stands under them is decided on the server (cloud/src/badgebook.js), so a new or changed one needs no new
//! Echo: a shape this version doesn't know is drawn as a medal, a picture that doesn't come as its icon.
use crate::PfBadge;
use serde_json::Value;
use slint::{Model, ModelRc, VecModel};
use std::rc::Rc;

/// the shapes this Echo draws; anything else, and a server that doesn't say one, is a medal
fn shape(b: &Value) -> &'static str {
    match b["shape"].as_str() {
        Some("round") => "round",
        Some("wide") => "wide",
        // next to a name in the comments the server says it with the website's class
        None if b["cls"].as_str().is_some_and(|c| c.contains("b-round")) => "round",
        _ => "medal",
    }
}

/// the address of a badge's own picture: only a path on Echo's server, nothing else is ever fetched
fn picture(b: &Value) -> Option<String> {
    let p = b["pic"].as_str()?;
    let name = p.strip_prefix("/badge/")?;
    let ok = !name.is_empty() && name.len() < 60 && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
    ok.then(|| format!("https://echoclip.link{p}"))
}

/// the line under a badge: the server's, or for a server that doesn't send one yet the rule it had
fn line(b: &Value, premium_since: i64, created: i64) -> String {
    crate::badge_when::sent(&b["when"]).unwrap_or_else(|| {
        crate::badge_when::when(b["id"].as_str().unwrap_or(""), b["at"].as_i64().unwrap_or(0), premium_since, created)
            .map(|(text, at, day)| crate::i18n::tr(text).replace("{}", &crate::badge_when::date(at, day)))
            .unwrap_or_default()
    })
}

/// everything but the picture, and where that one is
pub fn of(b: &Value, premium_since: i64, created: i64) -> (PfBadge, Option<String>) {
    let t = |k: &str| b[k].as_str().unwrap_or("");
    let badge = PfBadge {
        name: crate::i18n::tr(t("name")).into(),
        about: crate::i18n::tr(t("about")).into(),
        when: line(b, premium_since, created).into(),
        icon: crate::lib_profile::icon_path(t("icon")).into(),
        col: crate::lib_profile::hex(t("color")),
        shape: shape(b).into(),
        shine: b["tier"].as_u64() == Some(3) || t("cls").split(' ').any(|c| c == "t3" || c == "shine") || t("id").contains("premium"),
        has_pic: false,
        pic: Default::default(),
    };
    (badge, picture(b))
}

/// a row of badges for the screen, at most 12. One with a picture of its own shows its icon until that is here
pub fn fill<'a>(list: impl IntoIterator<Item = &'a Value>, premium_since: i64, created: i64, set: impl FnOnce(ModelRc<PfBadge>)) {
    let (marks, urls): (Vec<_>, Vec<_>) = list.into_iter().take(12).map(|b| of(b, premium_since, created)).unzip();
    let marks = Rc::new(VecModel::from(marks));
    set(marks.clone().into());
    for (i, url) in urls.into_iter().enumerate() {
        let marks = marks.clone();
        crate::lib_profile::fetch(url.unwrap_or_default(), move |img| {
            if let Some(b) = marks.row_data(i) {
                marks.set_row_data(i, PfBadge { pic: img, has_pic: true, ..b });
            }
        });
    }
}

thread_local! {
    static ROWS: std::cell::RefCell<Vec<(String, ModelRc<PfBadge>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// the badges next to a name. The same ones are the same list every time, so a comment that didn't change isn't drawn again
pub fn row(list: &[Value]) -> ModelRc<PfBadge> {
    if list.is_empty() {
        return ModelRc::default();
    }
    let key = list.iter().map(Value::to_string).collect::<String>();
    if let Some(r) = ROWS.with(|r| r.borrow().iter().find(|(k, _)| *k == key).map(|x| x.1.clone())) {
        return r;
    }
    let mut made = ModelRc::default();
    fill(list, 0, 0, |m| made = m);
    ROWS.with(|r| {
        let mut r = r.borrow_mut();
        if r.len() > 60 {
            r.clear();
        }
        r.push((key, made.clone()));
    });
    made
}

#[cfg(test)]
mod tests {
    use super::{line, of, picture, row, shape};
    use serde_json::{json, Value};

    #[test]
    fn the_same_badges_are_the_same_list() {
        let a = json!({"name": "Founder", "icon": "M4 4h2z", "color": "#e3b341", "cls": "bd medal t3"});
        let one = std::slice::from_ref(&a);
        assert!(row(one) == row(one));
        assert!(row(one) != row(&[a.clone(), a.clone()]));
        assert_eq!(shape(&a), "medal");
        assert_eq!(shape(&json!({"cls": "bd b-round t2"})), "round");
    }

    #[test]
    fn the_rare_ones_and_premium_catch_the_light() {
        let shines = |b: Value| of(&b, 0, 0).0.shine;
        assert!(shines(json!({"id": "founder", "tier": 3})) && shines(json!({"id": "early_premium", "tier": 1})) && shines(json!({"cls": "bd medal t3"})));
        assert!(!shines(json!({"id": "tester", "tier": 2})) && !shines(json!({"cls": "bd medal t1"})));
    }

    #[test]
    fn an_unknown_shape_is_a_medal() {
        assert_eq!(shape(&json!({"shape": "round"})), "round");
        assert_eq!(shape(&json!({"shape": "wide"})), "wide");
        for b in [json!({}), json!({"shape": "medal"}), json!({"shape": "a_new_one"}), json!({"shape": "pic"})] {
            assert_eq!(shape(&b), "medal");
        }
    }

    #[test]
    fn pictures_only_come_from_echo_s_server() {
        assert_eq!(picture(&json!({"pic": "/badge/duck-0a1b2c3d4e5f"})).as_deref(), Some("https://echoclip.link/badge/duck-0a1b2c3d4e5f"));
        for p in ["", "/badge/", "https://example.com/x.png", "/badge/../u/x", "/badge/x?y", "@example.com/badge/x", "/u/mira/banner"] {
            assert_eq!(picture(&json!({"pic": p})), None, "{p}");
        }
        assert_eq!(picture(&json!({})), None);
    }

    #[test]
    fn the_server_s_line_first_then_the_old_rule() {
        let b = json!({"id": "tester", "at": 1_793_491_200, "when": {"text": "Best clip: {} views", "n": "6,000"}});
        assert_eq!(line(&b, 0, 0), "Best clip: 6,000 views");
        assert_eq!(line(&json!({"id": "x", "when": {"text": "Given {}", "at": 1_793_491_200}}), 0, 0), "Given November 2026");
        assert_eq!(line(&json!({"id": "tester", "at": 1_793_491_200}), 0, 0), "Given November 2026");
        assert_eq!(line(&json!({"id": "tester"}), 0, 0), "");
    }
}
