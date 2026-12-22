//! One clip of the Community pages and what people wrote under it: the server's answers read into plain values, the order of the
//! comments, the numbers about the recording and which clip comes next.
use super::feed::{self, By, Card};
use serde_json::Value;
use std::collections::HashSet;

/// comments shown at most
const MOST: usize = 200;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Full {
    pub card: Card,
    pub about: String,
    pub w: u64,
    pub h: u64,
    pub fps: f64,
    pub kbps: u64,
    pub fans: u64,
    /// the word in its link, when its owner gave it one
    pub slug: String,
}

/// the lists next to it: "mine" = more from this person, "game" = more of the game, "pop" = popular on Echo
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Side {
    pub k: String,
    pub clips: Vec<Card>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    pub id: i64,
    pub parent: i64,
    pub text: String,
    pub at: i64,
    pub likes: u64,
    pub liked: bool,
    pub mine: bool,
    /// why a moderator took it down; only its writer still gets it
    pub hidden: String,
    pub by: By,
    /// the clip's owner wrote it
    pub owner: bool,
    /// a badge of the people who run Echo: name, drawing, colour
    pub mark: Option<(String, String, String)>,
    /// a clip that came with it: id ("" = not public any more), title
    pub clip: Option<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chat {
    /// comments are on for this clip
    pub talk: bool,
    /// it's my clip
    pub owner: bool,
    /// I may write here
    pub can: bool,
    pub likes: u64,
    pub liked: bool,
    pub said: Vec<Said>,
}

/// what a press on a clip's page asks for
#[derive(Clone, Debug, PartialEq)]
pub enum Press {
    /// play or pause
    Play,
    Replay,
    Speed,
    /// the volume changed (it's the one of Echo's player)
    Volume,
    Full,
    Next,
    Like,
    Link,
    Web,
    Say(String),
    /// open or close the field under this comment
    Answer(i64),
    Reply(String),
    LikeWord(i64),
    Delete(i64),
    Block(String),
    /// the clip (0) or a comment
    Report(i64),
    /// my clip: title, description, game and comments in the posting window
    Edit,
    /// my clip: comments on or off
    Talk,
    /// my clip: off the Community page
    Off,
}

pub fn parse(what: &str, arg: &str) -> Option<Press> {
    let id = || arg.parse::<i64>().ok().filter(|n| *n > 0);
    let words = || Some(arg.trim().to_string()).filter(|t| !t.is_empty() && t.chars().count() <= 500);
    Some(match what {
        "play" => Press::Play,
        "replay" => Press::Replay,
        "speed" => Press::Speed,
        "volume" => Press::Volume,
        "full" => Press::Full,
        "next" => Press::Next,
        "like" => Press::Like,
        "link" => Press::Link,
        "web" => Press::Web,
        "say" => Press::Say(words()?),
        "answer" => Press::Answer(id()?),
        "reply" => Press::Reply(words()?),
        "likeword" => Press::LikeWord(id()?),
        "delete" => Press::Delete(id()?),
        "block" => Press::Block(Some(arg).filter(|h| !h.is_empty() && h.len() <= 40 && h.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))?.into()),
        "report" => Press::Report(if arg.is_empty() { 0 } else { id()? }),
        "edit" => Press::Edit,
        "talk" => Press::Talk,
        "off" => Press::Off,
        _ => return None,
    })
}

/// the open clip: what is known about it, and how watching it goes
#[derive(Default)]
pub struct Watch {
    pub id: String,
    pub full: Option<Full>,
    pub sides: Vec<Side>,
    pub chat: Option<Chat>,
    /// it isn't on the Community page any more
    pub gone: bool,
    /// one view per opening, counted after a second of it like on the website
    pub counted: bool,
    /// the comment whose answer field is open
    pub answer: i64,
    pub played: HashSet<String>,
    pub speed: usize,
}

const SPEEDS: [f64; 4] = [1.0, 1.5, 2.0, 0.5];
impl Watch {
    /// another clip, the ones that played already stay known
    pub fn open(&mut self, id: &str) {
        *self = Watch { id: id.into(), played: std::mem::take(&mut self.played), ..Default::default() };
    }
    pub fn speed(&self) -> f64 {
        SPEEDS[self.speed % SPEEDS.len()]
    }
    /// true = this is the moment the view counts
    pub fn seen(&mut self, at: f64) -> bool {
        at >= 1.0 && !std::mem::replace(&mut self.counted, true)
    }
    pub fn like(&mut self, on: bool) {
        if let Some(c) = self.chat.as_mut().filter(|c| c.liked != on) {
            c.liked = on;
            c.likes = if on { c.likes + 1 } else { c.likes.saturating_sub(1) };
        }
    }
    pub fn like_word(&mut self, id: i64, on: bool) {
        if let Some(s) = self.chat.as_mut().and_then(|c| c.said.iter_mut().find(|s| s.id == id && s.liked != on)) {
            s.liked = on;
            s.likes = if on { s.likes + 1 } else { s.likes.saturating_sub(1) };
        }
    }
}

/// "0:08", "12:05", "1:02:05"
pub fn clock(t: f64) -> String {
    let s = if t.is_finite() { t.max(0.0) as u64 } else { 0 };
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

fn text(v: &Value, most: usize) -> String {
    v.as_str().unwrap_or("").chars().filter(|c| !c.is_control() || *c == '\n').take(most).collect()
}

/// None = the clip is gone or was never public
pub fn full(v: &Value) -> Option<(Full, Vec<Side>)> {
    let c = &v["clip"];
    let card = feed::card(c);
    if card.id.is_empty() {
        return None;
    }
    let n = |k: &str| c[k].as_u64().unwrap_or(0);
    let f = Full { about: text(&c["about"], 2000), w: n("w"), h: n("h"), fps: c["fps"].as_f64().unwrap_or(0.0), kbps: n("kbps"), fans: n("fans"), slug: text(&c["slug"], 60), card };
    let sides = v["sides"].as_array().into_iter().flatten().take(3).map(|s| Side { k: text(&s["k"], 8), clips: feed::cards(&s["clips"]) }).filter(|s| !s.clips.is_empty()).collect();
    Some((f, sides))
}

pub fn chat(v: &Value) -> Option<Chat> {
    if v["public"] != true {
        return None;
    }
    let said = v["comments"].as_array().into_iter().flatten().take(400).map(|c| {
        let b = &c["by"];
        let by = By { h: text(&b["handle"], 40), name: text(&b["name"], 60), col: text(&b["color"], 9), ink: b["ink"].as_array().into_iter().flatten().take(3).map(|x| text(x, 9)).collect(), pic: text(&b["avatar"], 200), ring: feed::ring(&b["ring"]) };
        let r = if b["role"].is_object() { &b["role"] } else { &b["supb"] };
        Said {
            id: c["id"].as_i64().unwrap_or(0),
            parent: c["parent"].as_i64().unwrap_or(0),
            text: text(&c["text"], 600),
            at: c["at"].as_i64().unwrap_or(0),
            likes: c["likes"].as_u64().unwrap_or(0),
            liked: c["liked"] == true,
            mine: c["mine"] == true,
            hidden: text(&c["hidden"], 200),
            owner: b["owner"] == true,
            mark: r.is_object().then(|| (text(&r["name"], 40), text(&r["icon"], 900), text(&r["color"], 9))),
            clip: c["clip"].is_object().then(|| (text(&c["clip"]["id"], 40), text(&c["clip"]["title"], 120))),
            by,
        }
    });
    Some(Chat { talk: v["talk"] == true, owner: v["owner"] == true, can: v["can"] != false, likes: v["likes"].as_u64().unwrap_or(0), liked: v["liked"] == true, said: said.collect() })
}

/// the newest first, each with its answers under it, the oldest answer first. true = an answer
pub fn threads(said: &[Said]) -> Vec<(&Said, bool)> {
    let ids: HashSet<i64> = said.iter().map(|s| s.id).collect();
    let mut tops: Vec<&Said> = said.iter().filter(|s| s.parent == 0 || !ids.contains(&s.parent)).collect();
    tops.sort_by_key(|s| std::cmp::Reverse((s.at, s.id)));
    let mut out = vec![];
    for t in tops {
        out.push((t, false));
        let mut under: Vec<&Said> = said.iter().filter(|s| s.parent == t.id).collect();
        under.sort_by_key(|s| (s.at, s.id));
        out.extend(under.into_iter().map(|s| (s, true)));
        if out.len() >= MOST {
            break;
        }
    }
    out
}

/// "1080p", "60 fps", "12 Mbps": what is known about the recording
pub fn facts(f: &Full) -> Vec<String> {
    let mut out = vec![];
    if f.w > 0 && f.h > 0 {
        out.push(format!("{}p", f.w.min(f.h)));
    }
    if f.fps >= 1.0 {
        out.push(format!("{} fps", f.fps.round()));
    }
    if f.kbps >= 1000 {
        out.push(format!("{} Mbps", (f.kbps as f64 / 1000.0).round()));
    }
    out
}

/// the clip that plays after this one: the first next to it that hasn't played yet
pub fn next<'a>(sides: &'a [Side], played: &HashSet<String>) -> Option<&'a Card> {
    sides.iter().flat_map(|s| &s.clips).find(|c| !played.contains(&c.id))
}

/// its address for other people
pub fn link(f: &Full) -> String {
    let ok = !f.slug.is_empty() && f.slug.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_');
    format!("https://echoclip.link/s/{}", if ok { &f.slug } else { &f.card.id })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_clip_that_is_gone_is_nothing() {
        assert!(full(&json!({ "error": "gone" })).is_none());
        assert!(chat(&json!({ "public": false, "talk": true })).is_none());
        let (f, s) = full(&json!({ "clip": { "id": "ab12cd34", "title": "Ace", "w": 1920, "h": 1080, "fps": 59.94, "kbps": 12100, "slug": "ab12cd34" }, "sides": [{ "k": "mine", "clips": [] }, { "k": "pop", "clips": [{ "id": "x" }] }] })).unwrap();
        assert_eq!(facts(&f), ["1080p", "60 fps", "12 Mbps"]);
        assert_eq!(s.len(), 1, "an empty list has no heading");
        assert_eq!(link(&f), "https://echoclip.link/s/ab12cd34");
        assert!(facts(&Full::default()).is_empty());
        assert_eq!(link(&Full { slug: "a/../b".into(), card: Card { id: "ab".into(), ..Default::default() }, ..Default::default() }), "https://echoclip.link/s/ab");
    }

    #[test]
    fn a_view_counts_once_after_a_second() {
        let mut w = Watch::default();
        w.open("a");
        assert!(!w.seen(0.0) && !w.seen(0.9));
        assert!(w.seen(1.0));
        assert!(!w.seen(1.2) && !w.seen(0.1) && !w.seen(3.0));
        w.open("b");
        assert!(w.seen(2.0), "the next clip counts on its own");
    }

    #[test]
    fn a_like_goes_there_and_back() {
        let mut w = Watch { chat: Some(Chat { likes: 4, said: vec![Said { id: 7, likes: 0, ..Default::default() }], ..Default::default() }), ..Default::default() };
        w.like(true);
        w.like(true);
        assert_eq!((w.chat.as_ref().unwrap().likes, w.chat.as_ref().unwrap().liked), (5, true));
        w.like(false);
        w.like_word(7, true);
        assert_eq!((w.chat.as_ref().unwrap().likes, w.chat.as_ref().unwrap().said[0].likes), (4, 1));
    }

    #[test]
    fn only_known_presses() {
        assert_eq!(parse("say", "  gg "), Some(Press::Say("gg".into())));
        assert_eq!(parse("delete", "12"), Some(Press::Delete(12)));
        assert_eq!(parse("report", ""), Some(Press::Report(0)));
        for (w, a) in [("say", "  "), ("delete", "x"), ("delete", "-1"), ("block", "a/b"), ("report", "x"), ("nope", "")] {
            assert_eq!(parse(w, a), None, "{w} {a}");
        }
        assert_eq!(parse("say", &"x".repeat(501)), None);
        assert_eq!((clock(8.4), clock(725.0), clock(3725.0), clock(f64::NAN)), ("0:08".into(), "12:05".into(), "1:02:05".into(), "0:00".into()));
    }

    #[test]
    fn newest_first_and_answers_in_order_under_theirs() {
        let s = |id, parent, at| Said { id, parent, at, ..Default::default() };
        let all = [s(1, 0, 10), s(2, 0, 20), s(4, 1, 40), s(3, 1, 30), s(5, 99, 5)];
        assert_eq!(threads(&all).iter().map(|(s, r)| (s.id, *r)).collect::<Vec<_>>(), [(2, false), (1, false), (3, true), (4, true), (5, false)]);
    }

    #[test]
    fn who_may_write_and_what_stands_next_to_a_name() {
        let c = chat(&json!({ "public": true, "talk": true, "can": false, "likes": 3, "comments": [{ "id": 1, "text": "hi\nthere\u{7}", "by": { "handle": "nova", "name": "Nova", "sup": true, "supb": { "name": "Echo Premium", "icon": "M0 0", "color": "#fff" } }, "clip": { "gone": true } }] })).unwrap();
        assert!(!c.can && c.talk);
        assert_eq!(c.said[0].text, "hi\nthere");
        assert_eq!(c.said[0].mark.as_ref().unwrap().0, "Echo Premium");
        assert_eq!(c.said[0].clip.as_ref().unwrap().0, "");
        assert!(chat(&json!({ "public": true })).unwrap().can, "nothing said about it = may write");
    }

    #[test]
    fn the_next_clip_is_one_that_did_not_play() {
        let c = |id: &str| Card { id: id.into(), ..Default::default() };
        let s = [Side { k: "mine".into(), clips: vec![c("a"), c("b")] }, Side { k: "pop".into(), clips: vec![c("b"), c("d")] }];
        let mut done: HashSet<String> = ["a".to_string()].into();
        assert_eq!(next(&s, &done).unwrap().id, "b");
        done.insert("b".into());
        assert_eq!(next(&s, &done).unwrap().id, "d");
        done.insert("d".into());
        assert!(next(&s, &done).is_none());
    }
}
