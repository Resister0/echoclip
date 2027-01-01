//! One clip of the Community pages and what people wrote under it: the server's answers read into plain values, the order of the
//! comments, the numbers about the recording and which clip comes next.
use super::feed::{self, By, Card};
use serde_json::Value;
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// comments shown at most
const MOST: usize = 200;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Full {
    pub card: Card,
    pub about: String,
    /// false = on its owner's page, not on Community: no likes and no comments (an older server never says it)
    pub public: bool,
    pub w: u64,
    pub h: u64,
    pub fps: f64,
    pub kbps: u64,
    pub fans: u64,
    /// the word in its link, when its owner gave it one
    pub slug: String,
    /// its owner's badges as the server sends them, since when they have Premium, and since when they're here
    pub marks: Vec<Value>,
    pub premium: i64,
    pub made: i64,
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
    /// the badges next to the name (who runs Echo, Echo Premium): name, drawing, colour
    /// what stands next to the name: a role, Premium (cloud/src/badges.js markOf)
    pub marks: Vec<Value>,
    /// a clip that came with it
    pub clip: Option<Shown>,
}

/// the clip a comment carries. No id = it isn't public any more
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub id: String,
    pub title: String,
    pub by: String,
    pub game: String,
    pub dur: f64,
    pub pic: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chat {
    /// comments are on for this clip
    pub talk: bool,
    /// it's my clip
    pub owner: bool,
    /// I may write here, as far as the owner is asked
    pub can: bool,
    pub stop: Stop,
    pub likes: u64,
    pub liked: bool,
    pub said: Vec<Said>,
}

/// why I can't write although the owner has nothing against it, known before a word is typed
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stop {
    #[default]
    No,
    /// the sign-in ended
    SignIn,
    Profile,
    /// paused, blocked or something newer: the server's own words
    Said(String),
}

/// what stands where a comment is written: "" = the box, else one line, with a button for "signin" and "profile"
pub fn door(signed: bool, c: &Chat) -> &'static str {
    match &c.stop {
        _ if !signed => "signin",
        Stop::SignIn => "signin",
        _ if !c.can => "closed",
        Stop::No => "",
        Stop::Profile => "profile",
        Stop::Said(_) => "said",
    }
}

/// what a press on a clip's page asks for
#[derive(Clone, Debug, PartialEq)]
pub enum Press {
    /// play or pause
    Play,
    Replay,
    Speed(f64),
    /// the volume changed (it's the one of Echo's player)
    Volume,
    Full,
    /// the next clip; true = the countdown ran out, nobody clicked
    Next(bool),
    Like,
    Link,
    Web,
    /// the video as a file in the Downloads folder
    Get,
    Say(String),
    /// open or close the field under this comment
    Answer(i64),
    Reply(String),
    LikeWord(i64),
    /// newest first or most liked first
    Order,
    Delete(i64),
    Block(String),
    /// the clip (0) or a comment
    Report(i64),
    /// my clip: title, description, game and comments in the posting window
    Edit,
    /// the comments didn't come: once more
    TalkAgain,
    /// my clip: comments on or off
    Talk,
    /// my clip: off the Community page
    Off,
    /// my clip: its link stops working, here and on the website
    End,
}

pub fn parse(what: &str, arg: &str) -> Option<Press> {
    let id = || arg.parse::<i64>().ok().filter(|n| *n > 0);
    let words = || Some(arg.trim().to_string()).filter(|t| !t.is_empty() && t.chars().count() <= 500);
    Some(match what {
        "play" => Press::Play,
        "replay" => Press::Replay,
        "speed" => Press::Speed(arg.trim().trim_end_matches(['×', 'x']).replace(',', ".").parse().ok().filter(|v| (0.1..=4.0).contains(v))?),
        "volume" => Press::Volume,
        "full" => Press::Full,
        "next" => Press::Next(arg == "auto"),
        "like" => Press::Like,
        "link" => Press::Link,
        "web" => Press::Web,
        "get" => Press::Get,
        "say" => Press::Say(words()?),
        "answer" => Press::Answer(id()?),
        "reply" => Press::Reply(words()?),
        "likeword" => Press::LikeWord(id()?),
        "order" => Press::Order,
        "delete" => Press::Delete(id()?),
        "block" => Press::Block(Some(arg).filter(|h| !h.is_empty() && h.len() <= 40 && h.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))?.into()),
        "report" => Press::Report(if arg.is_empty() { 0 } else { id()? }),
        "edit" => Press::Edit,
        "talk" => Press::Talk,
        "talk-again" => Press::TalkAgain,
        "off" => Press::Off,
        "end" => Press::End,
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
    /// the most liked comments on top
    pub by_likes: bool,
    pub played: HashSet<String>,
    pub speed: Option<f64>,
}

impl Watch {
    /// another clip: the ones that played already stay known, and it goes on at the speed that was picked
    pub fn open(&mut self, id: &str) {
        *self = Watch { id: id.into(), played: std::mem::take(&mut self.played), speed: self.speed, ..Default::default() };
    }
    pub fn speed(&self) -> f64 {
        self.speed.unwrap_or(1.0)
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
        if let Some(c) = self.chat.as_mut() {
            c.like_word(id, on);
        }
    }
}
impl Chat {
    pub fn word(&self, id: i64) -> Option<&Said> {
        self.said.iter().find(|s| s.id == id)
    }
    pub fn like_word(&mut self, id: i64, on: bool) {
        if let Some(s) = self.said.iter_mut().find(|s| s.id == id && s.liked != on) {
            s.liked = on;
            s.likes = if on { s.likes + 1 } else { s.likes.saturating_sub(1) };
        }
    }
}

/// Somebody drags the line, or jumped: until the player is there too, the line shows where they want it, not where the player still is.
/// Without this the ring sprang back and forth between the mouse and the player.
#[derive(Default)]
pub struct Hold {
    /// Some while the button is down: did it play before that
    down: Option<bool>,
    /// the second it should land on, and since when it has been on its way
    to: Option<(f64, Instant)>,
}
impl Hold {
    /// the button went down (true the first time only: that's when playing stops)
    pub fn grab(&mut self, played: bool) -> bool {
        let first = self.down.is_none();
        self.down.get_or_insert(played);
        first
    }
    /// let go at `to` seconds: does it play on?
    pub fn drop_at(&mut self, to: f64, now: Instant) -> bool {
        self.to = Some((to, now));
        self.down.take() == Some(true)
    }
    pub fn dragging(&self) -> bool {
        self.down.is_some()
    }
    /// may the line follow the player again? 2 s at most, a jump that never lands must not freeze it
    pub fn free(&mut self, at: f64, now: Instant) -> bool {
        if self.to.is_some_and(|(to, t)| (at - to).abs() < 0.4 || now.duration_since(t) > Duration::from_secs(2)) {
            self.to = None;
        }
        self.down.is_none() && self.to.is_none()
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

/// what's left, rounded up: a clip of 0:08 starts with 0:08 and never says 0:00 while it still plays
pub fn left(at: f64, dur: f64) -> String {
    if dur <= 0.0 {
        return String::new();
    }
    clock((dur - at).clamp(0.0, dur).ceil())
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
    let f = Full { about: text(&c["about"], 2000), public: c["public"] != false, w: n("w"), h: n("h"), fps: c["fps"].as_f64().unwrap_or(0.0), kbps: n("kbps"), fans: n("fans"), slug: text(&c["slug"], 60), marks: c["marks"]["badges"].as_array().map(|a| a.iter().take(12).cloned().collect()).unwrap_or_default(), premium: c["marks"]["premiumSince"].as_i64().unwrap_or(0), made: c["marks"]["since"].as_i64().unwrap_or(0), card };
    let sides = v["sides"].as_array().into_iter().flatten().take(3).map(|s| Side { k: text(&s["k"], 8), clips: feed::cards(&s["clips"]) }).filter(|s| !s.clips.is_empty()).collect();
    Some((f, sides))
}

pub fn chat(v: &Value) -> Option<Chat> {
    if v["public"] != true {
        return None;
    }
    Some(chat_of(v))
}

fn stop(v: &Value) -> Stop {
    match (v["need"].as_str(), text(&v["say"], 400)) {
        (Some("signin"), _) => Stop::SignIn,
        (Some("profile"), _) => Stop::Profile,
        (Some(_), say) if !say.is_empty() => Stop::Said(say),
        _ => Stop::No,
    }
}

/// the comments and what I may do there; a person's wall (GET /u/<name>/wall) looks the same
pub fn chat_of(v: &Value) -> Chat {
    let said = v["comments"].as_array().into_iter().flatten().take(400).map(|c| {
        let b = &c["by"];
        let by = By { h: text(&b["handle"], 40), name: text(&b["name"], 60), col: text(&b["color"], 9), ink: b["ink"].as_array().into_iter().flatten().take(3).map(|x| text(x, 9)).collect(), pic: text(&b["avatar"], 200), ring: feed::ring(&b["ring"]) };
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
            marks: [&b["role"], &b["supb"]].into_iter().filter(|r| r.is_object()).cloned().collect(),
            clip: c["clip"].is_object().then(|| {
                let k = &c["clip"];
                // a strange id can't be opened: it's shown as gone
                let id = Some(text(&k["id"], 40)).filter(|i| i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')).unwrap_or_default();
                Shown { id, title: text(&k["title"], 120), by: text(&k["by"], 60), game: text(&k["game"], 60), dur: k["dur"].as_f64().unwrap_or(0.0), pic: text(&k["thumb"], 200) }
            }),
            by,
        }
    });
    Chat { talk: v["talk"] == true, owner: v["owner"] == true, can: v["can"] != false, stop: stop(&v["stop"]), likes: v["likes"].as_u64().unwrap_or(0), liked: v["liked"] == true, said: said.collect() }
}

/// the newest (or the most liked) first, each with its answers under it, the oldest answer first. true = an answer
pub fn threads(said: &[Said], by_likes: bool) -> Vec<(&Said, bool)> {
    let ids: HashSet<i64> = said.iter().map(|s| s.id).collect();
    let mut tops: Vec<&Said> = said.iter().filter(|s| s.parent == 0 || !ids.contains(&s.parent)).collect();
    tops.sort_by_key(|s| std::cmp::Reverse((if by_likes { s.likes } else { 0 }, s.at, s.id)));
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

/// "1920×1080", "60 FPS", "12 MBPS": what is known about the recording, one line each like on the website
pub fn facts(f: &Full) -> Vec<String> {
    let mut out = vec![];
    if f.w > 0 && f.h > 0 {
        out.push(format!("{}×{}", f.w, f.h));
    }
    if f.fps >= 1.0 {
        out.push(format!("{} FPS", f.fps.round()));
    }
    if f.kbps >= 1000 {
        out.push(format!("{} MBPS", (f.kbps as f64 / 1000.0).round()));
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

/// What I send: Some(true) = an answer to a comment, Some(false) = a comment of its own, None = no words (a like). After the
/// "13 or older" question only the comment's field was emptied, so an answer stood there again and went out twice.
pub fn is_answer(sent: &Value) -> Option<bool> {
    sent["text"].is_string().then(|| sent["parent"].as_i64().unwrap_or(0) > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_field_that_was_sent_is_the_one_that_empties() {
        assert_eq!(is_answer(&json!({ "text": "nice", "parent": 7 })), Some(true));
        assert_eq!(is_answer(&json!({ "text": "nice", "parent": 0 })), Some(false));
        assert_eq!(is_answer(&json!({ "on": true })), None);
    }

    #[test]
    fn what_is_left_counts_down_and_never_says_nothing_while_it_plays() {
        assert_eq!((left(0.0, 8.0), left(0.4, 8.0), left(7.9, 8.0)), ("0:08".into(), "0:08".into(), "0:01".into()));
        assert_eq!((left(70.0, 200.0), left(9.0, 8.0), left(0.0, 0.0)), ("2:10".into(), "0:00".into(), String::new()));
    }

    #[test]
    fn the_line_stays_under_the_mouse_until_the_player_is_there() {
        let (mut h, t) = (Hold::default(), Instant::now());
        assert!(h.free(3.0, t), "nobody touches it");
        assert!(h.grab(true), "playing stops at the first press");
        assert!(!h.grab(false), "and only then");
        assert!(h.dragging() && !h.free(3.0, t));
        assert!(h.drop_at(9.0, t), "it played before, so it plays on");
        assert!(!h.free(3.1, t), "the player is still at the old place");
        assert!(h.free(9.1, t) && h.free(9.5, t));
        assert!(!h.drop_at(2.0, t), "an arrow key: nothing was held down");
        assert!(!h.free(9.5, t) && h.free(9.5, t + Duration::from_secs(3)), "a jump that never lands lets go");
        h.grab(false);
        assert!(!h.drop_at(1.0, t), "it was paused and stays paused");
    }

    #[test]
    fn a_picked_speed_stays_for_the_next_clip() {
        assert_eq!(parse("speed", "1.5"), Some(Press::Speed(1.5)));
        assert_eq!((parse("speed", " 1,75× "), parse("speed", "9"), parse("speed", "fast")), (Some(Press::Speed(1.75)), None, None), "typed by hand");
        assert_eq!(parse("speed", "9"), None);
        let mut w = Watch::default();
        assert_eq!(w.speed(), 1.0);
        w.speed = Some(1.5);
        w.open("x");
        assert_eq!(w.speed(), 1.5);
    }

    #[test]
    fn a_clip_that_is_gone_is_nothing() {
        assert!(full(&json!({ "error": "gone" })).is_none());
        assert!(chat(&json!({ "public": false, "talk": true })).is_none());
        let (f, s) = full(&json!({ "clip": { "id": "ab12cd34", "title": "Ace", "w": 1920, "h": 1080, "fps": 59.94, "kbps": 12100, "slug": "ab12cd34" }, "sides": [{ "k": "mine", "clips": [] }, { "k": "pop", "clips": [{ "id": "x" }] }] })).unwrap();
        assert_eq!(facts(&f), ["1920×1080", "60 FPS", "12 MBPS"]);
        assert_eq!(s.len(), 1, "an empty list has no heading");
        assert!(f.public, "a server that says nothing about it");
        let (f, _) = full(&json!({ "clip": { "id": "ab12cd34", "public": false } })).unwrap();
        assert!(!f.public, "pinned on a page with only a link");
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
        assert_eq!((parse("next", "auto"), parse("next", "")), (Some(Press::Next(true)), Some(Press::Next(false))));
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
        assert_eq!(threads(&all, false).iter().map(|(s, r)| (s.id, *r)).collect::<Vec<_>>(), [(2, false), (1, false), (3, true), (4, true), (5, false)]);
        let liked = [s(1, 0, 10), Said { likes: 3, ..s(5, 0, 5) }, s(2, 0, 20)];
        assert_eq!(threads(&liked, true).iter().map(|(s, _)| s.id).collect::<Vec<_>>(), [5, 2, 1], "the most liked, then the newest");
    }

    #[test]
    fn who_may_write_and_what_stands_next_to_a_name() {
        let c = chat(&json!({ "public": true, "talk": true, "can": false, "likes": 3, "comments": [{ "id": 1, "text": "hi\nthere\u{7}", "by": { "handle": "nova", "name": "Nova", "sup": true, "role": { "name": "Developer", "icon": "M0 0", "color": "#fff" }, "supb": { "name": "Echo Premium", "icon": "M0 0", "color": "#fff" } }, "clip": { "gone": true } }] })).unwrap();
        assert!(!c.can && c.talk);
        assert_eq!(c.said[0].text, "hi\nthere");
        assert_eq!(c.said[0].marks.iter().map(|m| m["name"].as_str().unwrap_or("")).collect::<Vec<_>>(), ["Developer", "Echo Premium"]);
        assert_eq!(c.said[0].clip.as_ref().unwrap().id, "");
        assert!(chat(&json!({ "public": true })).unwrap().can, "nothing said about it = may write");
        let at = |signed, v| door(signed, &chat_of(&v));
        assert_eq!(at(true, json!({})), "", "an older server says nothing: the box");
        assert_eq!(at(false, json!({ "can": false })), "signin");
        assert_eq!(at(true, json!({ "stop": { "need": "signin", "say": "x" } })), "signin", "the sign-in ended");
        assert_eq!(at(true, json!({ "can": false, "stop": { "need": "profile", "say": "x" } })), "closed", "a profile wouldn't help there");
        assert_eq!(at(true, json!({ "stop": { "need": "profile" } })), "profile");
        assert_eq!(at(true, json!({ "stop": { "need": "paused", "say": "Paused" } })), "said");
        assert_eq!(at(true, json!({ "stop": { "need": "newer" } })), "", "no words, no line");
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
