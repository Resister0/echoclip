//! Community's plain parts as the pieces the screens draw (community.slint). The lists stay the same objects and change in place, so
//! a new number doesn't build the page again. No window here; copy.rs hands the result over.
use super::feed::{self, By, Card, Game};
use super::mode::wants;
use super::pages::{self, Cell, Kind, View};
use super::pics;
use super::state::{now, State};
use crate::i18n::tr;
use crate::pagelook::{counted, length};
use crate::{CoBy, CoClip, CoNews, CoRing, CoRow, CoSec, CoTalk, CoTile, CoWho};
use slint::{Color, Model, VecModel};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

/// the models behind one part of a page, kept so a new number changes in place instead of building the page again
#[derive(Default)]
struct Parts {
    cells: Rc<VecModel<CoClip>>,
    tiles: Rc<VecModel<CoTile>>,
    talk: Rc<VecModel<CoTalk>>,
    who: Rc<VecModel<CoWho>>,
    news: Rc<VecModel<CoNews>>,
}

/// what is on the screen now
#[derive(Default)]
pub struct Drawn {
    /// the games in the order they stand in (feed::in_place)
    stay: RefCell<Vec<(String, bool)>>,
    pub view: Option<View>,
    parts: Vec<Parts>,
    pub secs: Rc<VecModel<CoSec>>,
    pub rows: Rc<VecModel<CoRow>>,
    pub games: Rc<VecModel<CoRow>>,
}
impl Drawn {
    /// the page is gone, its lists too
    pub fn clear(&mut self) {
        self.view = None;
        self.stay.take();
        self.parts.clear();
        self.secs.set_vec(vec![]);
    }
}

thread_local! {
    static DR: RefCell<Drawn> = RefCell::default();
}
pub fn with<T>(f: impl FnOnce(&mut Drawn) -> T) -> T {
    DR.with(|s| f(&mut s.borrow_mut()))
}

/// makes `m` hold `v` and touches only what differs
pub fn sync<T: Clone + PartialEq + 'static>(m: &VecModel<T>, v: Vec<T>) {
    while m.row_count() > v.len() {
        m.remove(m.row_count() - 1);
    }
    for (i, x) in v.into_iter().enumerate() {
        if i >= m.row_count() {
            m.push(x);
        } else if m.row_data(i).as_ref() != Some(&x) {
            m.set_row_data(i, x);
        }
    }
}

fn icon(name: &str) -> &'static str {
    match name {
        "week" => "M3.5 20v-5h5.7 M9.2 20V10.5h5.6V20 M14.8 13h5.7v7 M2.5 20h19 M11 5.2l1.4-1.2v4",
        "new" => "M12 20.5a8.5 8.5 0 1 0 0-17 8.5 8.5 0 0 0 0 17z M12 7.5V12l3.2 2",
        "top" => "M12 3c1 3.5 5.5 5.3 5.5 10.2A5.5 5.5 0 0 1 12 19.5a5.5 5.5 0 0 1-5.5-6.3c0-2 1-3.3 2-4.2.3 1.6 1 2.3 1.8 2.6C10 8.5 10.6 5.5 12 3z",
        "follow" => "M9 11a3 3 0 1 0 0-6 3 3 0 0 0 0 6z M3.5 19a5.5 5.5 0 0 1 11 0 M16 5.3a3 3 0 0 1 0 5.5 M17.3 13.8a5.5 5.5 0 0 1 3.2 5.2",
        _ => "M7.5 7h9a5.5 5.5 0 0 1 5.2 7.3l-.9 2.6a2.2 2.2 0 0 1-3.7.7L15 15.5H9l-2.1 2.1a2.2 2.2 0 0 1-3.7-.7l-.9-2.6A5.5 5.5 0 0 1 7.5 7z M8 9.8v3.4 M6.3 11.5h3.4 M15.5 11h.1 M17.5 12.5h.1",
    }
}

/// the sidebar's rows and its games; true = something new for the picture in the top bar
pub fn side(s: &State, d: &Drawn) -> bool {
    let f = s.front.clone().unwrap_or_default();
    let dot = wants("co_counts");
    let count = |n, most| if dot { feed::count(n, most) } else { String::new() };
    let (new, feed_new) = (s.mem.news("", &f.at), s.mine.as_ref().map_or(0, |m| s.mem.news("@", &m.feed.iter().map(|c| c.at).collect::<Vec<_>>())));
    let row = |id: &str, label: String, n: String| CoRow { id: id.into(), label: label.into(), icon: icon(id).into(), count: n.into(), pic: -1, ..Default::default() };
    sync(&d.rows, vec![row("week", tr("Clips"), String::new()), row("new", tr("New"), count(new, 60)), row("top", tr("Most watched"), String::new()), row("follow", pages::following_name(), count(feed_new, 60)), row("games", tr("Games"), String::new())]);
    // a game keeps its place in the list and only `pos` changes, so one that climbs glides there
    let stay = &mut d.stay.borrow_mut();
    let want = if wants("co_games") { feed::in_place(feed::side(&f.games, &s.mem, now(), stay), stay) } else { vec![] };
    let mut out: Vec<CoRow> = vec![CoRow::default(); want.len()];
    let mut free: Vec<usize> = (0..want.len()).collect();
    let at = |name: &str| (0..d.games.row_count().min(want.len())).find(|&i| d.games.row_data(i).is_some_and(|r| r.label == name));
    let mut later = vec![];
    for (pos, r) in want.iter().enumerate() {
        let row = CoRow { id: format!("game:{}", r.game.name).into(), label: r.game.name.clone().into(), icon: icon("games").into(), count: count(r.new, 40).into(), pic: pics::at(&r.game.icon, 24, 0.0), pop: r.popular && r.new == 0, pos: pos as i32 };
        match at(&r.game.name) {
            Some(i) => {
                out[i] = row;
                free.retain(|x| *x != i);
            }
            None => later.push(row),
        }
    }
    for (i, r) in free.into_iter().zip(later) {
        out[i] = r;
    }
    sync(&d.games, out);
    dot && s.mine.as_ref().is_some_and(|m| s.mem.news("!", &m.news.iter().map(|n| n.at).collect::<Vec<_>>()) > 0)
}

pub fn body(s: &State, d: &mut Drawn, v: &View) {
    let same = d.view.as_ref().is_some_and(|o| o.secs.len() == v.secs.len() && o.secs.iter().zip(&v.secs).all(|(x, y)| x.k == y.k));
    if !same {
        d.parts = v.secs.iter().map(|_| Parts::default()).collect();
    }
    let follows: Vec<String> = s.mine.as_ref().map(|m| m.follows.iter().map(|b| b.h.clone()).collect()).unwrap_or_default();
    let me = s.mine.as_ref().and_then(|m| m.me.as_ref()).map(|b| b.h.clone()).unwrap_or_default();
    let secs: Vec<CoSec> = v
        .secs
        .iter()
        .zip(&d.parts)
        .map(|(x, p)| {
            let (big, plain) = (matches!(x.k, Kind::Stage | Kind::Pair), x.k == Kind::Person);
            sync(&p.cells, x.cells.iter().enumerate().map(|(i, c)| cell(c, if big && (i == 0 || x.k == Kind::Pair) { 960 } else { 480 }, plain, i == 0 && x.k == Kind::Stage)).collect());
            sync(&p.tiles, x.tiles.iter().map(|g| if x.k == Kind::Sums { sum(g) } else { tile(g, 320) }).collect());
            sync(&p.talk, x.talk.iter().map(|t| (t, super::hover::split(t.said, "{} comment", "{} comments"))).map(|(t, said)| CoTalk { clip: cell(&Cell::Clip(t.clip.clone(), 0), 160, false, false), who: if t.text.is_empty() { String::new() } else { t.by.clone() }.into(), text: t.text.clone().into(), n: said.0.into(), said: said.1.into(), when: ago(t.last).into() }).collect());
            sync(&p.who, x.who.iter().map(|w| CoWho { by: by(&w.by), sub: if w.games.is_empty() { counted(w.n, "{} clip", "{} clips") } else { w.games.join(", ") }.into(), follows: follows.contains(&w.by.h), mine: w.by.h == me }).collect());
            sync(&p.news, x.news.iter().map(|n| CoNews { follows: follows.contains(&n.by.h), fresh: x.seen > 0 && n.at > x.seen, ..news(n) }).collect());
            CoSec {
                k: format!("{:?}", x.k).to_lowercase().into(),
                title: x.title.clone().into(),
                sub: x.sub.clone().into(),
                cells: p.cells.clone().into(),
                tiles: p.tiles.clone().into(),
                talk: p.talk.clone().into(),
                who: p.who.clone().into(),
                news: p.news.clone().into(),
                by: x.by.as_ref().map(by).unwrap_or_default(),
                act: x.act.clone().into(),
                btn: x.btn.clone().into(),
            }
        })
        .collect();
    if same {
        sync(&d.secs, secs);
    } else {
        d.secs.set_vec(secs);
    }
}

pub fn ago(t: i64) -> String {
    tr(&crate::library::ago(std::time::UNIX_EPOCH + Duration::from_secs(t.max(0) as u64)))
}
pub fn col(s: &str) -> Option<Color> {
    Some(crate::pagelook::color(&s.into())).filter(|c| c.alpha() > 0)
}
pub fn by(b: &By) -> CoBy {
    let own = col(&b.col).unwrap_or(Color::from_rgb_u8(0x7c, 0x5c, 0xff));
    let ink: Vec<Color> = b.ink.iter().filter_map(|c| col(c)).collect();
    // nobody picked a colour for the name: see-through, and the screen writes it in the text's own colour, like the website
    let at = |i: usize| ink.get(i.min(ink.len().saturating_sub(1))).copied().unwrap_or_default();
    let name = if b.name.is_empty() { b.h.clone() } else { b.name.clone() };
    CoBy { h: b.h.clone().into(), letter: name.chars().next().unwrap_or('?').to_uppercase().to_string().into(), name: name.into(), col: own, a: at(0), b: at(1), c: at(2), pic: pics::at(&b.pic, 60, 0.0), ring: ring(b, own) }
}
fn ring(b: &By, own: Color) -> CoRing {
    let Some(r) = &b.ring else { return CoRing::default() };
    let at = |i: usize| r.stops.get(i).and_then(|c| col(c)).unwrap_or(own);
    CoRing { kind: r.kind.clone().into(), a: at(0), b: at(1), c: at(2), d: at(3), two: col(&r.two).unwrap_or(own), turn: r.turn }
}
pub fn cell(c: &Cell, most: u32, plain: bool, full: bool) -> CoClip {
    let Cell::Clip(c, place) = c else { return CoClip { free: true, pic: -1, ..Default::default() } };
    let views = counted(c.views, "{} view", "{} views");
    let sub = if full && c.likes + c.comments > 0 { [views, counted(c.likes, "{} like", "{} likes"), counted(c.comments, "{} comment", "{} comments")].join(" · ") } else { views };
    CoClip { id: c.id.clone().into(), title: title(c).into(), game: c.game.clone().into(), by: by(&c.by), dur: length(c.dur).into(), views: sub.into(), pic: pics::at(&c.pic, most, 0.0), place: *place as i32, free: false, plain }
}
fn title(c: &Card) -> String {
    match (c.title.is_empty(), c.game.is_empty()) {
        (false, _) => c.title.clone(),
        (true, false) => c.game.clone(),
        _ => tr("Clip"),
    }
}
pub fn tile(g: &Game, most: u32) -> CoTile {
    // until somebody's Echo has sent the icon, the name's first letter stands in its place
    let letter: String = if g.icon.is_empty() { g.name.trim().chars().take(1).flat_map(char::to_uppercase).collect() } else { String::new() };
    CoTile { name: g.name.clone().into(), letter: letter.into(), count: counted(g.n, "{} clip", "{} clips").into(), pic: pics::sheet(&g.icon, most > 320), icon: pics::at(&g.icon, if most > 320 { 64 } else { 28 }, 0.0) }
}
/// one of Activity's three numbers, with the word its tab has
fn sum(g: &Game) -> CoTile {
    CoTile { name: tr(&g.name).into(), letter: Default::default(), count: crate::lib_profile::short(g.n).into(), pic: -1, icon: -1 }
}
fn news(n: &feed::News) -> CoNews {
    let what = match n.k.as_str() {
        "comment" => tr("commented on your clip"),
        "answer" => tr("answered you"),
        "wall" => tr("wrote on your page"),
        "likes" => counted(n.n, "{} new like", "{} new likes"),
        "cheers" => counted(n.n, "{} new like on your comment", "{} new likes on your comment"),
        "fan" => tr("follows you now"),
        _ => counted(n.n, "{} new follower", "{} new followers"),
    };
    let text = if n.k == "shy" { tr("Not shown in follower lists") } else if n.k == "fan" { format!("@{}", n.by.h) } else { n.text.clone() };
    let icon = match n.k.as_str() { "likes" | "cheers" => "like", "fan" | "shy" | "fans" => "fan", _ => "talk" };
    CoNews { icon: icon.into(), said: icon == "talk" || n.k == "cheers", follows: false, fresh: false, by: by(&n.by), who: !n.by.h.is_empty(), what: what.into(), text: text.into(), title: n.title.clone().into(), when: ago(n.at).into(), clip: n.clip.clone().into(), pic: pics::at(&n.pic, 160, 0.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_changes_in_place() {
        let m = VecModel::from(vec![1, 2, 3]);
        sync(&m, vec![1, 5]);
        assert_eq!(m.iter().collect::<Vec<_>>(), [1, 5]);
        sync(&m, vec![1, 5, 6, 7]);
        assert_eq!(m.iter().collect::<Vec<_>>(), [1, 5, 6, 7]);
    }

    #[test]
    fn a_clip_without_a_title_goes_by_its_game() {
        assert_eq!(title(&Card { game: "Dota 2".into(), ..Default::default() }), "Dota 2");
        assert_eq!(title(&Card { title: "Ace".into(), game: "Dota 2".into(), ..Default::default() }), "Ace");
        assert!(!title(&Card::default()).is_empty());
    }

    #[test]
    fn a_game_that_climbs_keeps_its_place_in_the_list() {
        let g = |name: &str, n| Game { name: name.into(), n, ..Default::default() };
        let mut s = State::default();
        s.front = Some(feed::Front { games: vec![g("One", 9), g("Two", 4)], ..Default::default() });
        let d = Drawn::default();
        side(&s, &d);
        let was: Vec<_> = d.games.iter().map(|r| r.label).collect();
        s.front = Some(feed::Front { games: vec![g("Two", 12), g("One", 9)], ..Default::default() });
        side(&s, &d);
        assert_eq!(was, d.games.iter().map(|r| r.label).collect::<Vec<_>>());
        let mut pos: Vec<_> = d.games.iter().map(|r| r.pos).collect();
        pos.sort();
        assert_eq!(pos, (0..was.len() as i32).collect::<Vec<_>>());
    }
}
