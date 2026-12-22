//! The badges of a profile, from what the server sends to what ui/badge_tip.slint draws. Which badges there are, how they
//! look and what stands under them is decided on the server (cloud/src/badgebook.js), so a new or changed one needs no new
//! Echo: a shape this version doesn't know is drawn as a medal, a picture that doesn't come as its icon.
use crate::PfBadge;
use serde_json::Value;

/// the shapes this Echo draws; anything else, and a server that doesn't say one, is a medal
fn shape(b: &Value) -> &'static str {
    match b["shape"].as_str() {
        Some("round") => "round",
        Some("wide") => "wide",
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
        has_pic: false,
        pic: Default::default(),
    };
    (badge, picture(b))
}

#[cfg(test)]
mod tests {
    use super::{line, picture, shape};
    use serde_json::json;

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
