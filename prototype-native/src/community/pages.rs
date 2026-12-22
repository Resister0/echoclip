//! Each Community page as a plain list of parts, made from the lists in feed.rs. Two equal ones mean nothing changed, so the
//! screen isn't touched. The view (draw.rs) only turns them into Slint's values.
use super::feed::{all_games, blocks, days, By, Card, Front, Game, Memory, Mine, News, Talk, Who};
use crate::i18n::tr;
use crate::pagelook::counted;

/// which page is open
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Week,
    New,
    Top,
    Follow,
    Games,
    Game(String),
    Find(String),
    Clip(String),
    /// somebody's page, by their @name
    Person(String),
    News,
}

impl What {
    /// the sidebar row that is lit while this page is open
    pub fn row(&self) -> String {
        match self {
            What::Week => "week".into(),
            What::New => "new".into(),
            What::Top => "top".into(),
            What::Follow => "follow".into(),
            What::Games => "games".into(),
            What::Game(g) => format!("game:{g}"),
            What::Find(_) | What::Clip(_) | What::Person(_) | What::News => String::new(),
        }
    }
    /// what the way back to it is called
    pub fn name(&self) -> String {
        match self {
            What::Week => tr("This week"),
            What::New => tr("New"),
            What::Top => tr("Most watched"),
            What::Follow => following_name(),
            What::Games => tr("Games"),
            What::Game(g) => g.clone(),
            What::Find(q) => format!("“{q}”"),
            What::Clip(_) => tr("Back"),
            What::Person(h) => format!("@{h}"),
            What::News => tr("Activity"),
        }
    }
    pub fn of_row(id: &str) -> Option<What> {
        Some(match id {
            "week" => What::Week,
            "new" => What::New,
            "top" => What::Top,
            "follow" => What::Follow,
            "games" => What::Games,
            "news" => What::News,
            _ => What::Game(id.strip_prefix("game:").filter(|g| !g.is_empty())?.into()),
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    /// the three best, the first one bigger
    #[default]
    Stage,
    /// two big ones next to each other
    Pair,
    Grid,
    Tiles,
    /// talked about, and next to it who clips this week
    Two,
    /// one followed person and their newest clips
    Person,
    /// people with a Follow button
    People,
    News,
    /// only a line of text, and maybe a button
    Note,
}

/// a clip's place in a list: its number (0 = none), or a free place for one of mine
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Clip(Card, u32),
    Free,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sec {
    pub k: Kind,
    pub title: String,
    pub sub: String,
    pub cells: Vec<Cell>,
    pub tiles: Vec<Game>,
    pub talk: Vec<Talk>,
    pub who: Vec<Who>,
    pub news: Vec<News>,
    pub by: Option<By>,
    /// Note: what its button does ("" = none) and says
    pub act: String,
    pub btn: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub title: String,
    pub sub: String,
    /// "← Games", and what it does: "back", else the row it opens
    pub up: String,
    pub up_do: String,
    pub tabs: Vec<String>,
    pub tab: usize,
    /// the game page's wide picture
    pub game: Option<Game>,
    pub game_sub: String,
    /// the soft picture behind the page
    pub back: String,
    pub secs: Vec<Sec>,
    pub more: bool,
    /// the search field only looks through the games
    pub games_only: bool,
}

/// one page of a list from the server, as far as it was asked
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listing {
    pub clips: Vec<Card>,
    pub more: bool,
    pub game: Option<Game>,
    pub talk: Vec<Talk>,
    pub who: Vec<Who>,
    pub games: Vec<Game>,
}

fn sec(k: Kind, title: String) -> Sec {
    Sec { k, title, ..Default::default() }
}
fn note(title: &str, sub: &str, act: &str, btn: &str) -> Sec {
    Sec { k: Kind::Note, title: tr(title), sub: tr(sub), act: act.into(), btn: tr(btn), ..Default::default() }
}
fn plain(c: impl IntoIterator<Item = Card>) -> Vec<Cell> {
    c.into_iter().map(|c| Cell::Clip(c, 0)).collect()
}
/// a row that isn't full ends with a free place, a full one stays full
fn free(mut v: Vec<Cell>) -> Vec<Cell> {
    if v.len() % 3 != 0 || v.is_empty() {
        v.push(Cell::Free);
    }
    v
}
fn two(talk: &[Talk], who: &[Who]) -> Option<Sec> {
    (!talk.is_empty() || !who.is_empty()).then(|| Sec { k: Kind::Two, talk: talk.to_vec(), who: who.to_vec(), ..Default::default() })
}

pub fn week(f: &Front) -> View {
    let mut best: Vec<Cell> = f.best.iter().enumerate().map(|(i, c)| Cell::Clip(c.clone(), if f.ranked { i as u32 + 1 } else { 0 })).collect();
    best.resize(3, Cell::Free);
    let mut secs = vec![Sec { cells: best, ..Default::default() }];
    if !f.games.is_empty() {
        secs.push(Sec { tiles: f.games.iter().take(4).cloned().collect(), ..sec(Kind::Tiles, tr("Games")) });
    }
    if !f.fresh.is_empty() {
        secs.push(Sec { cells: free(plain(f.fresh.iter().take(6).cloned())), ..sec(Kind::Grid, tr("New")) });
    }
    secs.extend(two(&f.talk, &f.who));
    let sub = match (f.clips, f.people) {
        (0, _) => tr("Clips other players chose to show everyone"),
        (1, _) => tr("1 new clip this week"),
        (n, 1) => tr("{} new clips this week from 1 person").replace("{}", &n.to_string()),
        (n, p) => tr("{} new clips this week from {} people").replacen("{}", &n.to_string(), 1).replacen("{}", &p.to_string(), 1),
    };
    View { title: tr("Community"), sub, back: f.best.first().map(|c| c.pic.clone()).unwrap_or_default(), secs, ..Default::default() }
}

pub fn new(l: &Listing, today: i64) -> View {
    let names = [tr("Today"), tr("Yesterday"), tr("Earlier this week"), tr("Earlier")];
    let mut secs: Vec<Sec> = days(l.clips.clone(), today).into_iter().map(|(d, c)| Sec { cells: plain(c), ..sec(Kind::Grid, names[d].clone()) }).collect();
    // the end of the list, not of what was asked so far
    if !l.more {
        match secs.last_mut() {
            Some(s) => s.cells = free(std::mem::take(&mut s.cells)),
            None => secs.push(Sec { cells: free(vec![]), ..sec(Kind::Grid, String::new()) }),
        }
    }
    View { title: tr("New"), sub: tr("The newest clips first"), secs, more: l.more, ..Default::default() }
}

/// the higher the place, the bigger the picture
fn places(l: &Listing) -> Vec<Sec> {
    let mut all: Vec<Cell> = l.clips.iter().enumerate().map(|(i, c)| Cell::Clip(c.clone(), i as u32 + 1)).collect();
    if all.len() < 2 {
        all.resize(2, Cell::Free);
    }
    let rest = all.split_off(2);
    let mut out = vec![Sec { cells: all, ..sec(Kind::Pair, String::new()) }];
    if !rest.is_empty() {
        out.push(Sec { cells: if l.more { rest } else { free(rest) }, ..sec(Kind::Grid, String::new()) });
    }
    out
}

pub fn top(l: &Listing, tab: usize) -> View {
    View { title: tr("Most watched"), tabs: vec![tr("This month"), tr("All time")], tab, secs: places(l), more: l.more, ..Default::default() }
}

pub fn game(name: &str, l: &Listing, tab: usize) -> View {
    let g = l.game.clone().unwrap_or(Game { name: name.into(), ..Default::default() });
    let mut secs = if tab == 0 { places(l) } else { vec![Sec { cells: if l.more { plain(l.clips.clone()) } else { free(plain(l.clips.clone())) }, ..sec(Kind::Grid, String::new()) }] };
    secs.extend(two(&l.talk, &l.who));
    let game_sub = [counted(g.n, "{} clip", "{} clips"), counted(g.people, "{} person", "{} people")].join(" · ");
    View { up: tr("Games"), up_do: "games".into(), tabs: vec![tr("Most watched"), tr("New")], tab, game: Some(g), game_sub, secs, more: l.more, ..Default::default() }
}

/// where "People you follow" stands: in English the word on the button is the heading too, in other languages that word is
/// one for a button only
pub fn following_name() -> String {
    if crate::i18n::current() == "en" { "Following".into() } else { tr("People you follow") }
}

pub fn follow(m: Option<&Mine>, signed: bool, games: &[Game], mem: &Memory) -> View {
    let head = |secs| View { title: following_name(), sub: tr("The newest clips of the people you follow"), secs, ..Default::default() };
    if !signed {
        return head(vec![note("Sign in to follow people", "It's your free Echo account. Watching clips works without it.", "signin", "Sign in")]);
    }
    let Some(m) = m else { return head(vec![]) };
    let mut secs: Vec<Sec> = blocks(m.feed.clone())
        .into_iter()
        .map(|(by, c)| {
            let new = mem.news("@", &c.iter().map(|c| c.at).collect::<Vec<_>>()) as u64;
            Sec { k: Kind::Person, sub: if new > 0 { counted(new, "{} new clip", "{} new clips") } else { String::new() }, cells: plain(c), by: Some(by), ..Default::default() }
        })
        .collect();
    if m.follows.is_empty() {
        secs.push(note("You don't follow anyone yet", "Their newest clips come here.", "", ""));
    } else if secs.is_empty() {
        secs.push(note("Nothing here yet", "The people you follow haven't posted a clip.", "", ""));
    }
    if !m.more.is_empty() {
        // whoever clips the games with their own page first, the server's order otherwise
        let mut more = m.more.clone();
        more.sort_by_key(|w| !w.games.iter().any(|g| games.iter().any(|x| x.name == *g) && mem.opened.contains_key(g)));
        secs.push(Sec { who: more, ..sec(Kind::People, tr("More people")) });
    }
    head(secs)
}

pub fn games(f: &Front, mine: &[String], tab: usize, find: &str) -> View {
    let (own, rest) = all_games(&f.games, mine, tab == 1, find);
    let mut secs = vec![];
    let both = !own.is_empty() && !rest.is_empty();
    if !own.is_empty() {
        secs.push(Sec { tiles: own, ..sec(Kind::Tiles, tr("Games you clip")) });
    }
    if !rest.is_empty() {
        secs.push(Sec { tiles: rest, ..sec(Kind::Tiles, if both { tr("Other games") } else { String::new() }) });
    }
    if secs.is_empty() {
        secs.push(note(if find.trim().is_empty() { "No games yet" } else { "No game with that name" }, "", "", ""));
    }
    View { title: tr("Games"), tabs: vec![tr("Most clips this week"), tr("A to Z")], tab, secs, games_only: true, ..Default::default() }
}

pub fn found(q: &str, l: &Listing) -> View {
    let mut secs = vec![];
    if !l.games.is_empty() {
        secs.push(Sec { tiles: l.games.clone(), ..sec(Kind::Tiles, tr("Games")) });
    }
    if !l.who.is_empty() {
        secs.push(Sec { who: l.who.clone(), ..sec(Kind::People, tr("People")) });
    }
    if !l.clips.is_empty() {
        secs.push(Sec { cells: plain(l.clips.clone()), ..sec(Kind::Grid, tr("Clips")) });
    }
    if secs.is_empty() {
        secs.push(note("Nothing found", "Try another word, or a person's @name.", "", ""));
    }
    View { title: format!("“{q}”"), secs, ..Default::default() }
}

pub fn news(m: Option<&Mine>, signed: bool) -> View {
    let head = |secs| View { title: tr("Activity"), sub: tr("The last 30 days on your clips and your page"), secs, ..Default::default() };
    if !signed {
        return head(vec![note("Sign in to see it", "It's your free Echo account. Watching clips works without it.", "signin", "Sign in")]);
    }
    let Some(m) = m else { return head(vec![]) };
    if m.news.is_empty() {
        return head(vec![note("Nothing new yet", "Comments, likes and followers come here.", "", "")]);
    }
    head(vec![Sec { news: m.news.clone(), ..sec(Kind::News, String::new()) }])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(id: &str) -> Card {
        Card { id: id.into(), pic: format!("/s/{id}.jpg"), by: By { h: "nova".into(), ..Default::default() }, ..Default::default() }
    }
    fn cs(n: usize) -> Vec<Card> {
        (0..n).map(|i| c(&i.to_string())).collect()
    }
    fn free_in(s: &Sec) -> usize {
        s.cells.iter().filter(|c| **c == Cell::Free).count()
    }

    #[test]
    fn this_week_with_none_one_and_many() {
        let v = week(&Front::default());
        assert_eq!((v.secs.len(), free_in(&v.secs[0]), v.back.as_str()), (1, 3, ""));
        let v = week(&Front { best: cs(1), ..Default::default() });
        assert_eq!((free_in(&v.secs[0]), &v.secs[0].cells[0]), (2, &Cell::Clip(c("0"), 0)));
        let v = week(&Front { best: cs(3), ranked: true, fresh: cs(12), clips: 14, people: 9, games: vec![Game::default(); 9], ..Default::default() });
        assert_eq!(v.secs.iter().map(|s| s.k).collect::<Vec<_>>(), [Kind::Stage, Kind::Tiles, Kind::Grid]);
        assert_eq!((v.secs[1].tiles.len(), v.secs[2].cells.len(), free_in(&v.secs[2])), (4, 6, 0));
        assert_eq!(v.secs[0].cells[2], Cell::Clip(c("2"), 3));
        assert_eq!(v.sub, "14 new clips this week from 9 people");
        assert_eq!(week(&Front { clips: 1, people: 1, ..Default::default() }).sub, "1 new clip this week");
        assert_eq!(week(&Front { clips: 2, people: 1, ..Default::default() }).sub, "2 new clips this week from 1 person");
    }

    #[test]
    fn a_free_place_only_at_the_real_end() {
        let v = new(&Listing { clips: cs(4), more: true, ..Default::default() }, 0);
        assert_eq!(free_in(&v.secs[0]), 0);
        let v = new(&Listing { clips: cs(4), ..Default::default() }, 0);
        assert_eq!(free_in(v.secs.last().unwrap()), 1);
        assert_eq!(free_in(&new(&Listing::default(), 0).secs[0]), 1);
        assert_eq!(free_in(&new(&Listing { clips: cs(3), ..Default::default() }, 0).secs[0]), 0);
    }

    #[test]
    fn places_go_on_after_the_two_big_ones() {
        let v = top(&Listing { clips: cs(5), more: true, ..Default::default() }, 1);
        assert_eq!((v.secs[0].k, v.secs[0].cells.len(), v.secs[1].cells.len(), v.tab), (Kind::Pair, 2, 3, 1));
        assert_eq!(v.secs[1].cells[0], Cell::Clip(c("2"), 3));
        let v = top(&Listing { clips: cs(1), ..Default::default() }, 0);
        assert_eq!((v.secs.len(), free_in(&v.secs[0])), (1, 1));
        // a game's New has no places
        assert_eq!(game("Dota 2", &Listing { clips: cs(3), ..Default::default() }, 1).secs[0].cells[0], Cell::Clip(c("0"), 0));
    }

    #[test]
    fn following_signed_out_empty_and_full() {
        let k = |v: &View| v.secs.iter().map(|s| s.k).collect::<Vec<_>>();
        let m = Memory::default();
        assert_eq!(follow(None, false, &[], &m).secs[0].act, "signin");
        assert!(follow(None, true, &[], &m).secs.is_empty(), "still loading: nothing that jumps away a moment later");
        assert_eq!(k(&follow(Some(&Mine::default()), true, &[], &m)), [Kind::Note]);
        let mine = Mine { follows: vec![By::default()], feed: cs(5), more: vec![Who::default()], ..Default::default() };
        let v = follow(Some(&mine), true, &[], &m);
        assert_eq!((k(&v), v.secs[0].cells.len()), (vec![Kind::Person, Kind::People], 3));
    }

    #[test]
    fn games_page_headings_only_when_there_are_two_kinds() {
        let f = Front { games: vec![Game { name: "A".into(), ..Default::default() }, Game { name: "B".into(), ..Default::default() }], ..Default::default() };
        let t = |v: View| v.secs.into_iter().map(|s| s.title).collect::<Vec<_>>();
        assert_eq!(t(games(&f, &["a".into()], 0, "")), ["Games you clip", "Other games"]);
        assert_eq!(t(games(&f, &[], 0, "")), [""]);
        assert_eq!(t(games(&f, &[], 0, "zz")), ["No game with that name"]);
    }

    #[test]
    fn rows_and_pages_belong_together() {
        for w in [What::Week, What::New, What::Top, What::Follow, What::Games, What::Game("GTA V: x".into())] {
            assert_eq!(What::of_row(&w.row()), Some(w));
        }
        assert_eq!((What::of_row("game:"), What::of_row("x"), What::Clip("a".into()).row()), (None, None, String::new()));
    }
}
