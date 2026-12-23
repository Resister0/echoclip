//! The small card about a person: what the server says about them, checked, and kept a minute so a mouse that goes back and forth
//! asks once. No window here; lib_profile_look.rs (card) shows it.
use crate::i18n::tr;
use serde_json::Value;
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub bio: String,
    /// None = they don't show their numbers
    pub fans: Option<u64>,
    pub clips: Option<u64>,
    /// the two colours at its top, when there is no picture
    pub a: String,
    pub b: String,
    /// the picture at its top ("" = none); a video there isn't played, the colours stand in for it
    pub top: String,
}

fn text(v: &Value, most: usize) -> String {
    v.as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(most).collect()
}

pub fn read(v: &Value) -> Option<Card> {
    if v["handle"].as_str().unwrap_or("").is_empty() {
        return None;
    }
    let or = |x: &str, y: &str| if x.is_empty() { y.to_string() } else { x.to_string() };
    let color = text(&v["color"], 9);
    Some(Card {
        bio: text(&v["bio"], 160),
        fans: v["followers"].as_u64(),
        clips: v["clips"].as_u64(),
        a: or(&text(&v["hc1"], 9), &color),
        b: or(&text(&v["hc2"], 9), &or(&text(&v["color2"], 9), "#1e1e23")),
        top: if v["topvid"] == true { String::new() } else { text(&v["top"], 200) },
    })
}

/// "12 followers" as "12" and "followers", so the number can stand out
pub fn split(n: u64, one: &str, many: &str) -> (String, String) {
    let s = tr(if n == 1 { one } else { many });
    let short = crate::lib_profile::short(n);
    match s.strip_prefix("{}") {
        Some(word) => (short, word.trim_start().into()),
        None => (String::new(), s.replace("{}", &short)),
    }
}

#[derive(Default)]
pub struct Kept(HashMap<String, (Instant, Option<Card>)>);
impl Kept {
    /// Some = known (inside: None = no such person any more)
    pub fn get(&self, h: &str) -> Option<Option<Card>> {
        self.0.get(h).filter(|(at, _)| at.elapsed() < Duration::from_secs(60)).map(|(_, c)| c.clone())
    }
    pub fn put(&mut self, h: &str, c: Option<Card>) {
        if self.0.len() > 100 {
            self.0.clear();
        }
        self.0.insert(h.into(), (Instant::now(), c));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_card_needs_a_person_and_a_video_is_no_picture() {
        assert!(read(&json!({})).is_none());
        let c = read(&json!({ "handle": "nova", "bio": "hi", "followers": 3, "clips": null, "color": "#112233", "hc1": "", "hc2": "", "color2": "", "top": "/u/nova/banner?v=1" })).unwrap();
        assert_eq!((c.a.as_str(), c.b.as_str(), c.top.as_str()), ("#112233", "#1e1e23", "/u/nova/banner?v=1"));
        assert_eq!((c.fans, c.clips), (Some(3), None));
        assert_eq!(read(&json!({ "handle": "nova", "topvid": true, "top": "/u/nova/ncard?v=1" })).unwrap().top, "");
    }

    #[test]
    fn the_number_stands_alone() {
        assert_eq!(split(1, "{} follower", "{} followers"), ("1".into(), "follower".into()));
        assert_eq!(split(12, "{} public clip", "{} public clips"), ("12".into(), "public clips".into()));
    }

    #[test]
    fn asked_once_a_minute() {
        let mut k = Kept::default();
        assert_eq!(k.get("nova"), None);
        k.put("nova", None);
        assert_eq!(k.get("nova"), Some(None));
    }
}
