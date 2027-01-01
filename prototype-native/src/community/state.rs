//! Where somebody is in Community and what the server answered: the open pages, the lists that are kept, what was seen. Plain
//! data and choices with no window, so all of it is tested here; copy.rs asks the server and shows the result.
use super::clip::Watch;
use super::feed::{self, By, Front, Memory, Mine};
use super::pages::{self, Listing, View, What};
use crate::i18n::tr;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

pub const ASK_EVERY: Duration = Duration::from_secs(60);
/// a list older than this may look quite different: it isn't shown first and swapped then
const STALE: Duration = Duration::from_secs(600);

pub const FRONT: &str = "front";
pub const ME: &str = "me";
pub const CLIP: &str = "clip";

#[derive(Debug)]
pub struct Open {
    pub what: What,
    pub tab: usize,
    pub y: f32,
}

struct Kept {
    /// None = something of mine changed since: it's shown until the new one is here
    at: Option<Instant>,
    l: Listing,
    pages: u32,
}

#[derive(Default)]
pub struct State {
    pub on: bool,
    pub stack: Vec<Open>,
    /// the pages that were open when Home was left for the Library or Settings: Home brings them back
    left: Vec<Open>,
    /// the clip that played then, and where it was
    pub left_at: Option<(String, f64)>,
    pub front: Option<Front>,
    pub mine: Option<Mine>,
    /// when the two were last asked for
    pub asked: Option<Instant>,
    lists: HashMap<String, Kept>,
    pub busy: Option<String>,
    /// what the server didn't answer: a list's address, or FRONT, ME, CLIP. Each for itself, so an answer for one never hides
    /// that another is missing, and "Loading…" only stands there while something is on its way
    bad: HashSet<String>,
    pub mem: Memory,
    /// when Activity was looked at before it was opened this time: what came after it is marked as new
    news_seen: i64,
    /// typed on the Games page
    pub find: String,
    /// the clip that is open
    pub watch: Watch,
    /// @handle -> the name on the page that was open, for the way back to it
    pub names: HashMap<String, String>,
    /// the pages that were left and how far down, newest last
    been: Vec<(What, f32)>,
    /// the clips among them that were picked on somebody's page (`picked`)
    picks: HashSet<String>,
    /// the clip at the bottom of the stack is one of those
    lone: bool,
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
    /// what the way back to a page says: a person's name, and their @handle only while the name isn't here
    fn called(&self, what: &What) -> String {
        match what {
            What::Person(h) => self.names.get(h).filter(|n| !n.trim().is_empty()).cloned().unwrap_or_else(|| what.name()),
            _ => what.name(),
        }
    }
    /// Community was switched off: only what was seen stays
    pub fn forget(&mut self) {
        *self = State { mem: std::mem::take(&mut self.mem), ..Default::default() };
    }
    pub fn due(&self) -> bool {
        self.asked.is_none_or(|t| t.elapsed() >= ASK_EVERY)
    }
    /// something of mine changed on the server: every list is asked for again, the old one stays on screen meanwhile
    pub fn lapse(&mut self) {
        self.lists.values_mut().for_each(|k| k.at = None);
        self.asked = None;
    }
    /// the server answered this one, or didn't
    pub fn came(&mut self, what: &str, ok: bool) {
        if ok {
            self.bad.remove(what);
        } else {
            self.bad.insert(what.into());
        }
    }
    pub fn failed(&self, what: &str) -> bool {
        self.bad.contains(what)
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
    pub fn set_block(&mut self, h: &str, on: bool) {
        if let Some(m) = self.mine.as_mut() {
            m.blocked.retain(|b| b != h);
            if on {
                m.blocked.push(h.into());
            }
        }
        if on {
            self.set_follow(h, false);
        }
    }
    pub fn is_open(&self, f: impl Fn(&What) -> bool) -> bool {
        self.stack.last().is_some_and(|o| f(&o.what))
    }

    /// The open clip was picked on somebody's page, also after going on to the next one there: no clip starts by itself then
    pub fn picked(&self) -> bool {
        self.stack.iter().rev().find(|o| !matches!(o.what, What::Clip(_))).map_or(self.lone, |o| matches!(o.what, What::Person(_)))
    }

    /// the sidebar row that is lit: a clip or a person leaves the one of the page they were opened from
    pub fn row(&self) -> String {
        self.stack.iter().rev().find(|o| !matches!(o.what, What::Clip(_) | What::Person(_))).map(|o| o.what.row()).unwrap_or_default()
    }

    /// no page is open any more; `away` = another part of Echo opened over it, so it's kept for coming back
    pub fn shut(&mut self, y: f32, away: bool) {
        self.leave(y);
        if let Some(o) = self.stack.last_mut() {
            o.y = y;
        }
        let was = std::mem::take(&mut self.stack);
        self.let_go();
        if away {
            self.left = was;
        }
    }
    /// what was open before isn't wanted back
    pub fn let_go(&mut self) {
        self.left.clear();
        self.left_at = None;
    }
    /// Home again: the pages as they were, and how far down the last one was (None = the own Home)
    pub fn come_back(&mut self) -> Option<f32> {
        if self.stack.is_empty() {
            self.stack = std::mem::take(&mut self.left);
        }
        self.stack.last().map(|o| o.y)
    }

    /// before another page opens, or none: the clips of the people you follow count as seen once their page is left
    pub fn leave(&mut self, y: f32) {
        if let Some(o) = self.stack.last() {
            let what = o.what.clone();
            // the mouse's back button can bring it back without the pages that were under it
            if let What::Clip(id) = &what {
                if self.picked() { self.picks.insert(id.clone()); } else { self.picks.remove(id); }
            }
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
            self.lone = matches!(&what, What::Clip(id) if self.picks.contains(id));
        }
        if let Some(o) = self.stack.last_mut() {
            o.y = y;
        }
        self.find.clear();
        match &what {
            What::New => self.mem.look("", now()),
            What::Game(g) => self.mem.open(g, now()),
            What::News => {
                self.news_seen = self.mem.seen.get("!").copied().unwrap_or(0);
                self.mem.look("!", now());
            }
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
            (false, Some(k)) if k.at.is_some_and(|t| t.elapsed() < ASK_EVERY) => return None,
            _ => 0,
        };
        self.busy = Some(p.clone());
        self.bad.remove(&p);
        // the server counts its parts from 1
        let url = if page > 0 { format!("{p}&p={}", page + 1) } else { p.clone() };
        Some((p, url, page))
    }

    /// the open page's clips aren't here yet, or are so old that it may look different in a moment: the page before it stays that long
    pub fn waits(&self) -> bool {
        let Some(o) = self.stack.last() else { return false };
        match path(o) {
            Some(p) => !self.failed(&p) && self.lists.get(&p).is_none_or(|k| k.at.is_none_or(|t| t.elapsed() > STALE)),
            None => matches!(o.what, What::Week | What::Games) && self.front.is_none() && !self.failed(FRONT),
        }
    }

    /// what the search found for these words, when that was a moment ago
    pub fn found(&self, q: &str) -> Option<&Listing> {
        self.lists.get(&find_path(q)).filter(|k| k.at.is_some_and(|t| t.elapsed() < ASK_EVERY)).map(|k| &k.l)
    }
    /// an answer for the suggestions: the results page has it too then
    pub fn finds(&mut self, q: &str, v: Value) {
        self.got(find_path(q), 0, Some(v));
    }

    /// the answer to `wants` (None = it didn't come)
    pub fn got(&mut self, p: String, page: u32, v: Option<Value>) {
        if self.busy.as_ref() == Some(&p) {
            self.busy = None;
        }
        self.came(&p, v.is_some());
        let Some(v) = v else { return };
        let mut l = listing(&v);
        if let Some(k) = self.lists.get_mut(&p).filter(|_| page > 0) {
            // a clip posted meanwhile moves the pages on by one: never the same one twice
            l.clips.retain(|c| !k.l.clips.iter().any(|x| x.id == c.id));
            k.l.clips.append(&mut l.clips);
            (k.l.more, k.pages) = (l.more, page + 1);
        } else if let Some(k) = self.lists.get_mut(&p).filter(|k| k.pages > 1 && k.at.is_some()) {
            // more of it was opened: what's new comes on top and the rest stays, so nobody loses their place
            let old = std::mem::take(&mut k.l);
            let rest: Vec<_> = old.clips.into_iter().filter(|c| !l.clips.iter().any(|x| x.id == c.id)).collect();
            l.clips.extend(rest);
            (k.l, k.at) = (Listing { more: old.more, ..l }, Some(Instant::now()));
        } else {
            if self.lists.len() > 12 && !self.lists.contains_key(&p) {
                // the one that is longest ago
                if let Some(o) = self.lists.iter().min_by_key(|(_, k)| k.at).map(|(p, _)| p.clone()) {
                    self.lists.remove(&o);
                }
            }
            self.lists.insert(p, Kept { at: Some(Instant::now()), l, pages: 1 });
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
            What::Follow | What::News if signed && self.mine.is_none() => None,
            What::Follow => Some(pages::follow(self.mine.as_ref(), signed, games, &self.mem)),
            What::Games => front.as_ref().map(|f| pages::games(f, own, o.tab, &self.find)),
            What::Game(n) => list.map(|l| pages::game(n, &l, o.tab, games)),
            What::Find(q) => list.map(|l| pages::found(q, &l)),
            What::News => Some(pages::news(self.mine.as_ref(), signed, o.tab, self.news_seen, midnight())),
            What::Clip(_) => None,
            // drawn by the page of its own (lib_profile.rs)
            What::Person(_) => return Some((View::default(), "person")),
        };
        if let What::Clip(_) = o.what {
            let (up, up_do) = self.stack.iter().rev().nth(1).map_or((What::Week.name(), "week"), |p| (self.called(&p.what), "back"));
            let pic = self.watch.full.as_ref().map(|f| f.card.pic.clone()).unwrap_or_default();
            return Some((View { up, up_do: up_do.into(), back: pic, ..Default::default() }, if self.watch.full.is_some() { "clip" } else if self.watch.gone { "gone" } else if self.failed(CLIP) { "error" } else { "loading" }));
        }
        let needs = match &o.what {
            What::Follow | What::News => ME.to_string(),
            _ => path(o).unwrap_or_else(|| FRONT.into()),
        };
        let state = if v.is_some() { "ready" } else if self.failed(&needs) { "error" } else { "loading" };
        let v = v.unwrap_or_else(|| match &o.what {
            What::Week => View { title: tr("Community"), ..Default::default() },
            What::New => View { secs: vec![], ..pages::new(&Listing { more: true, ..Default::default() }, 0) },
            What::Top => View { secs: vec![], ..pages::top(&Listing::default(), o.tab) },
            What::Games => View { secs: vec![], ..pages::games(&Front::default(), &[], o.tab, "") },
            What::Game(n) => View { secs: vec![], game_sub: String::new(), ..pages::game(n, &Listing { game: games.iter().find(|g| g.name == *n).cloned(), ..Default::default() }, o.tab, &[]) },
            What::Find(q) => View { title: format!("“{q}”"), ..Default::default() },
            What::Follow => pages::follow(None, true, games, &self.mem),
            What::News => pages::news(None, true, 0, 0, 0),
            _ => View::default(),
        });
        Some((v, state))
    }
}

fn enc(s: &str) -> String {
    s.bytes().map(|c| if c.is_ascii_alphanumeric() || b"-_.".contains(&c) { (c as char).to_string() } else { format!("%{c:02X}") }).collect()
}
pub fn find_path(q: &str) -> String {
    format!("/app/community/find?q={}", enc(q))
}
/// what a page asks for besides the front list
fn path(o: &Open) -> Option<String> {
    Some(match &o.what {
        What::New => "/app/community/clips?list=new".into(),
        What::Top => format!("/app/community/clips?list={}", if o.tab == 0 { "month" } else { "top" }),
        What::Game(g) => format!("/app/community/clips?list=game&game={}&sort={}", enc(g), if o.tab == 0 { "top" } else { "new" }),
        What::Find(q) => find_path(q),
        _ => return None,
    })
}

fn listing(v: &Value) -> Listing {
    // the search calls its people "people"
    let (who, lately) = if v["people"].is_array() { (feed::people(&v["people"]), false) } else { feed::clippers(v) };
    let games = v["games"].as_array().into_iter().flatten().take(24).map(feed::game).collect();
    Listing { clips: feed::cards(&v["clips"]), more: v["more"] == true, game: v["game"].is_object().then(|| feed::game(&v["game"])), talk: feed::talks(&v["talk"]), who, lately, games }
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
        assert_eq!((url.as_str(), n), ("/app/community/clips?list=month&p=2", 1));
        assert!(s.wants(true).is_none(), "one at a time");
        s.got(p, 1, page(&["b", "c"], false));
        assert_eq!(shown(&s), 3);
        assert!(s.wants(true).is_none(), "that was the end");
    }

    /// a player on somebody's profile watched one clip there and the next one began (29 Dec 2026)
    #[test]
    fn only_a_clip_from_a_list_goes_on_by_itself() {
        let (clip, nova) = (|i: &str| What::Clip(i.into()), What::Person("nova".into()));
        let mut s = State::default();
        s.push(What::Top, 0.0, true);
        s.push(clip("a"), 0.0, false);
        assert!(!s.picked(), "a list of Community");
        s.push(nova, 0.0, false);
        s.push(clip("b"), 0.0, false);
        assert!(s.picked(), "a profile, wherever that was opened from");
        s.push(clip("c"), 0.0, false);
        assert!(s.picked(), "and the clips picked next to it");
        s.push(What::New, 0.0, false);
        s.push(clip("d"), 0.0, false);
        assert!(!s.picked(), "a list again");
        let mut s = State::default();
        s.push(clip("a"), 0.0, true);
        assert!(!s.picked(), "nothing under it");
        // from a profile, then to the Library, and the mouse's back button: the clip alone
        s.push(What::Person("nova".into()), 0.0, true);
        s.push(clip("b"), 0.0, false);
        s.shut(0.0, true);
        s.let_go();
        s.push(clip("b"), 0.0, true);
        assert!(s.picked());
        s.push(clip("c"), 0.0, false);
        assert!(s.picked(), "and what is picked next to it");
        s.push(clip("a"), 0.0, true);
        assert!(!s.picked());
    }

    #[test]
    fn what_the_suggestions_found_opens_as_a_page_at_once() {
        let mut s = State::default();
        assert!(s.found("ace").is_none());
        s.finds("ace", page(&["a", "b"], false).unwrap());
        assert_eq!(s.found("ace").map(|l| l.clips.len()), Some(2));
        s.push(What::Find("ace".into()), 0.0, true);
        assert!(s.wants(false).is_none(), "it isn't asked for a second time");
        assert_eq!((shown(&s), s.view(false, &[]).unwrap().1), (2, "ready"));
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
    fn a_change_of_mine_never_empties_the_open_list() {
        let mut s = State::default();
        s.push(What::New, 0.0, true);
        let (p, ..) = s.wants(false).unwrap();
        s.got(p, 0, page(&["a", "b"], true));
        s.lapse();
        assert_eq!((shown(&s), s.view(false, &[]).unwrap().1), (2, "ready"), "it stays until the new one is here");
        let (p, ..) = s.wants(false).expect("and it's asked for at once");
        s.got(p, 0, page(&["b"], false));
        assert_eq!(shown(&s), 1);
    }

    #[test]
    fn an_answer_for_one_thing_never_hides_that_another_is_missing() {
        let mut s = State::default();
        s.push(What::New, 0.0, true);
        let (p, ..) = s.wants(false).unwrap();
        s.got(p, 0, None);
        s.came(FRONT, true);
        assert_eq!(s.view(false, &[]).unwrap().1, "error", "not an endless Loading");
        s.wants(false).unwrap();
        s.came(FRONT, false);
        assert_eq!(s.view(false, &[]).unwrap().1, "loading", "this list is on its way");
        // the pages about me wait for their own answer
        s.push(What::News, 0.0, true);
        assert_eq!(s.view(true, &[]).unwrap().1, "loading");
        s.came(ME, false);
        assert_eq!(s.view(true, &[]).unwrap().1, "error");
        assert_eq!(s.view(false, &[]).unwrap().1, "ready", "signed out it says how to sign in");
    }

    #[test]
    fn a_long_list_asked_for_again_keeps_its_parts() {
        let mut s = State::default();
        s.push(What::Top, 0.0, true);
        let (p, ..) = s.wants(false).unwrap();
        s.got(p, 0, page(&["a", "b"], true));
        let (p, ..) = s.wants(true).unwrap();
        s.got(p.clone(), 1, page(&["c", "d"], true));
        s.got(p, 0, page(&["new", "a"], true));
        assert_eq!(shown(&s), 5);
        assert_eq!(s.wants(true).unwrap().1, "/app/community/clips?list=month&p=3");
    }

    #[test]
    fn somebody_i_block_is_not_followed_any_more() {
        let mut s = State { mine: Some(Mine::default()), ..Default::default() };
        s.set_follow("kite", true);
        s.set_block("kite", true);
        assert!(!s.follows("kite"));
        s.set_block("kite", false);
        assert!(s.mine.unwrap().blocked.is_empty());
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
    fn home_brings_the_page_back_that_was_left_for_the_library() {
        let mut s = State::default();
        s.push(What::Week, 0.0, true);
        s.push(What::Clip("abc".into()), 120.0, false);
        s.shut(35.0, true);
        assert!(s.stack.is_empty());
        s.left_at = Some(("abc".into(), 7.5));
        assert_eq!((s.come_back(), s.stack.len(), s.stack[0].y), (Some(35.0), 2, 120.0));
        // Home pressed on the page itself is the own Home, and it stays that
        s.shut(35.0, false);
        assert_eq!((s.come_back(), &s.left_at), (None, &None));
        // another page was opened from the Library: the old one doesn't come instead
        s.push(What::New, 0.0, true);
        s.shut(0.0, true);
        s.let_go();
        assert_eq!(s.come_back(), None);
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
    fn the_way_back_to_a_person_says_their_name() {
        let mut s = State::default();
        s.push(What::Person("100".into()), 0.0, true);
        s.push(What::Clip("ab12cd34".into()), 0.0, false);
        assert_eq!(s.view(false, &[]).unwrap().0.up, "@100", "the page never came");
        s.names.insert("100".into(), "pure".into());
        assert_eq!(s.view(false, &[]).unwrap().0.up, "pure");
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

    #[test]
    fn a_page_waits_for_its_clips_only_when_they_arent_here() {
        let mut s = State { on: true, ..Default::default() };
        assert!(!s.waits(), "nothing is open");
        s.push(What::Game("FiveM".into()), 0.0, true);
        let (p, _, n) = s.wants(false).unwrap();
        assert!(s.waits());
        s.got(p.clone(), n, page(&["a"], false));
        assert!(!s.waits());
        s.lists.get_mut(&p).unwrap().at = Instant::now().checked_sub(Duration::from_secs(90));
        assert!(!s.waits(), "a minute and a half old: shown at once, asked again behind it");
        s.lists.get_mut(&p).unwrap().at = Instant::now().checked_sub(STALE + Duration::from_secs(1));
        assert!(s.waits());
        let (p, _, n) = s.wants(false).unwrap();
        s.got(p, n, None);
        assert!(!s.waits(), "no answer: the page opens and says so");
        s.push(What::Clip("abc".into()), 0.0, false);
        assert!(!s.waits(), "a clip's page has its own way of loading");
    }
}
