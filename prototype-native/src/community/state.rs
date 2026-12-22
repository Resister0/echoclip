//! Where somebody is in Community and what the server answered: the open pages, the lists that are kept, what was seen. Plain
//! data and choices with no window, so all of it is tested here; copy.rs asks the server and shows the result.
use super::clip::Watch;
use super::feed::{self, By, Front, Memory, Mine};
use super::pages::{self, Listing, View, What};
use crate::i18n::tr;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const ASK_EVERY: Duration = Duration::from_secs(60);

#[derive(Debug)]
pub struct Open {
    pub what: What,
    pub tab: usize,
    pub y: f32,
}

struct Kept {
    at: Instant,
    l: Listing,
    pages: u32,
}

#[derive(Default)]
pub struct State {
    pub on: bool,
    pub stack: Vec<Open>,
    pub front: Option<Front>,
    pub mine: Option<Mine>,
    /// when the two were last asked for
    pub asked: Option<Instant>,
    lists: HashMap<String, Kept>,
    pub busy: Option<String>,
    pub failed: bool,
    pub mem: Memory,
    /// typed on the Games page
    pub find: String,
    /// the clip that is open
    pub watch: Watch,
    /// the pages that were left and how far down, newest last
    been: Vec<(What, f32)>,
}

thread_local! {
    static ST: RefCell<State> = RefCell::default();
}
pub fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    ST.with(|s| f(&mut s.borrow_mut()))
}
pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
fn midnight() -> i64 {
    chrono::Local::now().date_naive().and_hms_opt(0, 0, 0).and_then(|t| t.and_local_timezone(chrono::Local).earliest()).map_or(0, |t| t.timestamp())
}

impl State {
    /// Community was switched off: only what was seen stays
    pub fn forget(&mut self) {
        *self = State { mem: std::mem::take(&mut self.mem), ..Default::default() };
    }
    pub fn due(&self) -> bool {
        self.asked.is_none_or(|t| t.elapsed() >= ASK_EVERY)
    }
    /// something of mine changed on the server: every list is asked for again
    pub fn lapse(&mut self) {
        self.lists.clear();
        self.asked = None;
    }
    pub fn follows(&self, h: &str) -> bool {
        self.mine.as_ref().is_some_and(|m| m.follows.iter().any(|b| b.h == h))
    }
    pub fn set_follow(&mut self, h: &str, on: bool) {
        let Some(m) = self.mine.as_mut() else { return };
        m.follows.retain(|b| b.h != h);
        if on {
            m.follows.push(By { h: h.into(), ..Default::default() });
        }
    }
    pub fn is_open(&self, f: impl Fn(&What) -> bool) -> bool {
        self.stack.last().is_some_and(|o| f(&o.what))
    }

    /// the sidebar row that is lit: a clip or a person leaves the one of the page they were opened from
    pub fn row(&self) -> String {
        self.stack.iter().rev().find(|o| !matches!(o.what, What::Clip(_) | What::Person(_))).map(|o| o.what.row()).unwrap_or_default()
    }

    /// before another page opens, or none: the clips of the people you follow count as seen once their page is left
    pub fn leave(&mut self, y: f32) {
        if let Some(o) = self.stack.last() {
            let what = o.what.clone();
            self.been.retain(|b| b.0 != what);
            self.been.push((what, y));
            if self.been.len() > 60 {
                self.been.remove(0);
            }
        }
        if self.mine.is_some() && self.is_open(|w| *w == What::Follow) {
            self.mem.look("@", now());
        }
    }

    /// the page with this name (its Debug text, as Co.page has it), if it was open before, and how far down it was left
    pub fn was(&self, page: &str) -> Option<(What, f32)> {
        self.been.iter().rev().find(|b| format!("{:?}", b.0) == page).cloned()
    }

    /// opens a page on top of the one that was left at `y`; `fresh` = from the own Home, there is nothing to go back to
    pub fn push(&mut self, what: What, y: f32, fresh: bool) {
        self.leave(y);
        if fresh {
            self.stack.clear();
        }
        if let Some(o) = self.stack.last_mut() {
            o.y = y;
        }
        self.find.clear();
        self.failed = false;
        match &what {
            What::New => self.mem.look("", now()),
            What::Game(g) => self.mem.open(g, now()),
            What::News => self.mem.look("!", now()),
            _ => {}
        }
        self.stack.push(Open { what, tab: 0, y: 0.0 });
        if self.stack.len() > 40 {
            self.stack.remove(0);
        }
    }

    /// what the open page has to ask for now (its key, the address): what's here is good for a minute, `more` = its next part
    pub fn wants(&mut self, more: bool) -> Option<(String, String, u32)> {
        let p = path(self.stack.last()?)?;
        let page = match (more, self.lists.get(&p)) {
            (true, Some(k)) if k.l.more && self.busy.is_none() => k.pages,
            (true, _) => return None,
            (false, Some(k)) if k.at.elapsed() < ASK_EVERY => return None,
            _ => 0,
        };
        self.busy = Some(p.clone());
        let url = if page > 0 { format!("{p}&p={page}") } else { p.clone() };
        Some((p, url, page))
    }

    /// the answer to `wants` (None = it didn't come)
    pub fn got(&mut self, p: String, page: u32, v: Option<Value>) {
        if self.busy.as_ref() == Some(&p) {
            self.busy = None;
        }
        self.failed = v.is_none();
        let Some(v) = v else { return };
        let mut l = listing(&v);
        if let Some(k) = self.lists.get_mut(&p).filter(|_| page > 0) {
            // a clip posted meanwhile moves the pages on by one: never the same one twice
            l.clips.retain(|c| !k.l.clips.iter().any(|x| x.id == c.id));
            k.l.clips.append(&mut l.clips);
            (k.l.more, k.pages) = (l.more, page + 1);
        } else {
            if self.lists.len() > 12 {
                self.lists.clear();
            }
            self.lists.insert(p, Kept { at: Instant::now(), l, pages: 1 });
        }
    }

    /// the open page and whether its list is here; without it the page shows its heading, so nothing jumps when the clips come
    pub fn view(&self, signed: bool, own: &[String]) -> Option<(View, &'static str)> {
        let o = self.stack.last()?;
        let blocked = self.mine.as_ref().map(|m| m.blocked.clone()).unwrap_or_default();
        let front = self.front.clone().map(|f| feed::without(f, &blocked));
        let list = path(o).and_then(|p| self.lists.get(&p)).map(|k| {
            let mut l = k.l.clone();
            l.clips.retain(|c| !blocked.contains(&c.by.h));
            l.talk.retain(|t| !blocked.contains(&t.clip.by.h));
            l.who.retain(|w| !blocked.contains(&w.by.h));
            l
        });
        let games: &[feed::Game] = front.as_ref().map_or(&[], |f| &f.games);
        let v = match &o.what {
            What::Week => front.as_ref().map(pages::week),
            What::New => list.map(|l| pages::new(&l, midnight())),
            What::Top => list.map(|l| pages::top(&l, o.tab)),
            What::Follow => Some(pages::follow(self.mine.as_ref(), signed, games, &self.mem)),
            What::Games => front.as_ref().map(|f| pages::games(f, own, o.tab, &self.find)),
            What::Game(n) => list.map(|l| pages::game(n, &l, o.tab)),
            What::Find(q) => list.map(|l| pages::found(q, &l)),
            What::News => Some(pages::news(self.mine.as_ref(), signed)),
            What::Clip(_) => None,
            // drawn by the page of its own (lib_profile.rs)
            What::Person(_) => return Some((View::default(), "person")),
        };
        if let What::Clip(_) = o.what {
            let (up, up_do) = self.stack.iter().rev().nth(1).map_or((What::Week.name(), "week"), |p| (p.what.name(), "back"));
            let pic = self.watch.full.as_ref().map(|f| f.card.pic.clone()).unwrap_or_default();
            return Some((View { up, up_do: up_do.into(), back: pic, ..Default::default() }, if self.watch.full.is_some() { "clip" } else if self.watch.gone { "gone" } else if self.failed { "error" } else { "loading" }));
        }
        let state = if v.is_some() { "ready" } else if self.failed { "error" } else { "loading" };
        let v = v.unwrap_or_else(|| match &o.what {
            What::Week => View { title: tr("Community"), ..Default::default() },
            What::New => View { secs: vec![], ..pages::new(&Listing { more: true, ..Default::default() }, 0) },
            What::Top => View { secs: vec![], ..pages::top(&Listing::default(), o.tab) },
            What::Games => View { secs: vec![], ..pages::games(&Front::default(), &[], o.tab, "") },
            What::Game(n) => View { secs: vec![], game_sub: String::new(), ..pages::game(n, &Listing { game: games.iter().find(|g| g.name == *n).cloned(), ..Default::default() }, o.tab) },
            What::Find(q) => View { title: format!("“{q}”"), ..Default::default() },
            _ => View::default(),
        });
        Some((v, state))
    }
}

fn enc(s: &str) -> String {
    s.bytes().map(|c| if c.is_ascii_alphanumeric() || b"-_.".contains(&c) { (c as char).to_string() } else { format!("%{c:02X}") }).collect()
}
/// what a page asks for besides the front list
fn path(o: &Open) -> Option<String> {
    Some(match &o.what {
        What::New => "/app/community/clips?list=new".into(),
        What::Top => format!("/app/community/clips?list={}", if o.tab == 0 { "month" } else { "top" }),
        What::Game(g) => format!("/app/community/clips?list=game&game={}&sort={}", enc(g), if o.tab == 0 { "top" } else { "new" }),
        What::Find(q) => format!("/app/community/find?q={}", enc(q)),
        _ => return None,
    })
}

fn listing(v: &Value) -> Listing {
    let games = v["games"].as_array().into_iter().flatten().take(24).map(feed::game).collect();
    Listing { clips: feed::cards(&v["clips"]), more: v["more"] == true, game: v["game"].is_object().then(|| feed::game(&v["game"])), talk: feed::talks(&v["talk"]), who: feed::people(if v["people"].is_array() { &v["people"] } else { &v["who"] }), games }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn page(ids: &[&str], more: bool) -> Option<Value> {
        Some(json!({ "clips": ids.iter().map(|i| json!({ "id": i, "title": i, "by": { "h": "nova" } })).collect::<Vec<_>>(), "more": more }))
    }
    fn shown(s: &State) -> usize {
        s.view(false, &[]).map_or(0, |(v, _)| v.secs.iter().map(|x| x.cells.iter().filter(|c| matches!(c, pages::Cell::Clip(..))).count()).sum())
    }

    #[test]
    fn a_list_is_asked_once_a_minute_and_its_next_part_never_repeats_a_clip() {
        let mut s = State::default();
        assert!(s.wants(false).is_none(), "the own Home asks for no list");
        s.push(What::Top, 0.0, true);
        let (p, url, n) = s.wants(false).unwrap();
        assert_eq!((url.as_str(), n), ("/app/community/clips?list=month", 0));
        assert_eq!(s.view(false, &[]).unwrap().1, "loading");
        s.got(p.clone(), 0, page(&["a", "b"], true));
        assert_eq!((shown(&s), s.view(false, &[]).unwrap().1), (2, "ready"));
        assert!(s.wants(false).is_none(), "it is fresh");
        let (p, url, n) = s.wants(true).unwrap();
        assert_eq!((url.as_str(), n), ("/app/community/clips?list=month&p=1", 1));
        assert!(s.wants(true).is_none(), "one at a time");
        s.got(p, 1, page(&["b", "c"], false));
        assert_eq!(shown(&s), 3);
        assert!(s.wants(true).is_none(), "that was the end");
    }

    #[test]
    fn no_answer_says_so_and_keeps_what_was_there() {
        let mut s = State::default();
        s.push(What::New, 0.0, true);
        let (p, ..) = s.wants(false).unwrap();
        s.got(p, 0, None);
        assert_eq!(s.view(false, &[]).unwrap().1, "error");
        assert!(s.wants(false).is_some(), "Try again asks again");
    }

    #[test]
    fn back_finds_the_page_where_it_was_left() {
        let mut s = State::default();
        s.push(What::Week, 0.0, true);
        s.push(What::Game("Dota 2 & co".into()), 340.0, false);
        assert_eq!((s.stack.len(), s.stack[0].y), (2, 340.0));
        assert_eq!(path(&s.stack[1]).unwrap(), "/app/community/clips?list=game&game=Dota%202%20%26%20co&sort=top");
        s.push(What::New, 0.0, true);
        assert_eq!(s.stack.len(), 1, "a row in the sidebar starts over");
        // the mouse's back button finds it still
        assert_eq!(s.was("Week"), Some((What::Week, 340.0)));
        assert_eq!(s.was("Top"), None);
    }

    #[test]
    fn new_clips_of_people_you_follow_are_seen_when_their_page_is_left() {
        let mut s = State { mine: Some(Mine::default()), ..Default::default() };
        s.mem.look("@", now() - 1000);
        s.push(What::Follow, 0.0, true);
        assert_eq!(s.mem.news("@", &[now() - 10]), 1, "still new while the page is open");
        s.push(What::New, 0.0, true);
        assert_eq!(s.mem.news("@", &[now() - 10]), 0);
    }

    #[test]
    fn a_clip_leads_back_to_where_it_was_opened() {
        let mut s = State::default();
        s.push(What::Game("Dota 2".into()), 0.0, true);
        s.push(What::Clip("ab12cd34".into()), 0.0, false);
        let (v, state) = s.view(false, &[]).unwrap();
        assert_eq!((v.up.as_str(), v.up_do.as_str(), state, s.row().as_str()), ("Dota 2", "back", "loading", "game:Dota 2"));
        s.push(What::Clip("ab12cd34".into()), 0.0, true);
        assert_eq!(s.view(false, &[]).unwrap().0.up_do, "week");
        s.watch.gone = true;
        assert_eq!(s.view(false, &[]).unwrap().1, "gone");
    }

    #[test]
    fn a_person_is_drawn_by_their_own_page_and_keeps_the_row_they_were_opened_from() {
        let mut s = State::default();
        s.push(What::Game("Dota 2".into()), 0.0, true);
        s.push(What::Clip("ab12cd34".into()), 0.0, false);
        s.push(What::Person("kite".into()), 0.0, false);
        assert_eq!(s.row(), "game:Dota 2");
        assert_eq!(s.view(true, &[]).map(|v| v.1), Some("person"));
        assert!(s.wants(true).is_none(), "the page asks for the person itself");
    }

    #[test]
    fn off_lets_everything_go_but_what_was_seen() {
        let mut s = State { on: true, asked: Some(Instant::now()), ..Default::default() };
        s.push(What::New, 0.0, true);
        let (p, ..) = s.wants(false).unwrap();
        s.got(p, 0, page(&["a"], false));
        let seen = s.mem.save();
        s.forget();
        assert!(!s.on && s.stack.is_empty() && s.lists.is_empty() && s.front.is_none() && s.due());
        assert_eq!(s.mem.save(), seen);
    }
}
