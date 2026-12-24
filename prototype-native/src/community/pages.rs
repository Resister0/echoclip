//! Each Community page as a plain list of parts, made from the lists in feed.rs. Two equal ones mean nothing changed, so the
//! screen isn't touched. The view (draw.rs) only turns them into Slint's values.
use super::feed::{all_games, blocks, day, days, By, Card, Front, Game, Memory, Mine, News, Talk, Who};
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
            What::Week => tr("Clips"),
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
    /// talked about, and next to it who clips (`sub` = what that list is called)
    Two,
    /// one followed person and their newest clips
    Person,
    /// people with a Follow button
    People,
    News,
    /// Activity's numbers on top: `tiles` = what is counted and how many
    Sums,
    /// three clips next to each other
    Trio,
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
    /// News: what came after this is marked as new
    pub seen: i64,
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
    /// see `Front::lately`
    pub lately: bool,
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
    if !v.len().is_multiple_of(3) || v.is_empty() {
        v.push(Cell::Free);
    }
    v
}
fn two(talk: &[Talk], who: &[Who], lately: bool) -> Option<Sec> {
    let sub = tr(if lately { "Clipping lately" } else { "Clipping this week" });
    (!talk.is_empty() || !who.is_empty()).then(|| Sec { k: Kind::Two, sub, talk: talk.to_vec(), who: who.to_vec(), ..Default::default() })
}

pub fn week(f: &Front) -> View {
    let mut best: Vec<Cell> = f.best.iter().enumerate().map(|(i, c)| Cell::Clip(c.clone(), if f.ranked { i as u32 + 1 } else { 0 })).collect();
    best.resize(3, Cell::Free);
    // the three best always say from when they are: the week, or in a quiet one the month or all time (the server picks)
    let from = match f.best_of.as_str() {
        _ if !f.ranked => String::new(),
        "month" => tr("Best this month"),
        "all" => tr("Best so far"),
        _ => tr("Best this week"),
    };
    let mut secs = vec![Sec { cells: best, title: from, ..Default::default() }];
    if !f.games.is_empty() {
        secs.push(Sec { tiles: f.games.iter().take(4).cloned().collect(), ..sec(Kind::Tiles, tr("Games")) });
    }
    if !f.fresh.is_empty() {
        secs.push(Sec { cells: free(plain(f.fresh.iter().take(6).cloned())), ..sec(Kind::Grid, tr("New")) });
    }
    secs.extend(two(&f.talk, &f.who, f.lately));
    let sub = match (f.clips, f.people) {
        (0, _) => tr("Clips other players chose to show everyone"),
        (1, _) => tr("1 new clip this week"),
        (n, 1) => tr("{} new clips this week from 1 person").replace("{}", &n.to_string()),
        (n, p) => tr("{} new clips this week from {} people").replacen("{}", &n.to_string(), 1).replacen("{}", &p.to_string(), 1),
    };
    View { title: tr("Community"), sub, back: f.best.first().map(|c| c.pic.clone()).unwrap_or_default(), secs, ..Default::default() }
}

fn day_names() -> [String; 4] {
    [tr("Today"), tr("Yesterday"), tr("Earlier this week"), tr("Earlier")]
}

pub fn new(l: &Listing, today: i64) -> View {
    let names = day_names();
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

/// `others` = all games there are: a page with too few people for a list of who clips ends with a few of those
pub fn game(name: &str, l: &Listing, tab: usize, others: &[Game]) -> View {
    let g = l.game.clone().unwrap_or(Game { name: name.into(), ..Default::default() });
    let mut secs = if tab == 0 { places(l) } else { vec![Sec { cells: if l.more { plain(l.clips.clone()) } else { free(plain(l.clips.clone())) }, ..sec(Kind::Grid, String::new()) }] };
    secs.extend(two(&l.talk, &l.who, l.lately));
    let more: Vec<Game> = others.iter().filter(|o| o.name != g.name).take(4).cloned().collect();
    if l.who.is_empty() && !l.more && !more.is_empty() {
        secs.push(Sec { tiles: more, ..sec(Kind::Tiles, tr("Other games")) });
    }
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

/// Activity: what happened on my clips and my page. tab 1 = what was written, 2 = likes, 3 = followers; `seen` = when it was
/// looked at before this time, `today` = midnight
pub fn news(m: Option<&Mine>, signed: bool, tab: usize, seen: i64, today: i64) -> View {
    let head = |secs| View { title: tr("Activity"), sub: tr("The last 30 days on your clips and your page"), secs, ..Default::default() };
    if !signed {
        return head(vec![note("Sign in to see it", "It's your free Echo account. Watching clips works without it.", "signin", "Sign in")]);
    }
    let Some(m) = m else { return head(vec![]) };
    if m.news.is_empty() {
        return head(vec![note("Nothing new yet", "When somebody likes or comments on a clip of yours, or follows you, it's here.", "post", "Post a clip")]);
    }
    let mut secs = vec![];
    if let (Some([likes, comments, fans]), 0) = (m.month, tab) {
        let sum = |name: &str, n| Game { name: name.into(), n, ..Default::default() };
        secs.push(Sec { tiles: vec![sum("Likes", likes), sum("Comments", comments), sum("Followers", fans)], ..sec(Kind::Sums, String::new()) });
    }
    let on = |n: &&News| tab == 0 || tab == match n.k.as_str() { "likes" | "cheers" => 2, "fan" | "shy" | "fans" => 3, _ => 1 };
    for (d, name) in day_names().into_iter().enumerate() {
        let of: Vec<News> = m.news.iter().filter(on).filter(|n| day(n.at, today) == d).cloned().collect();
        if !of.is_empty() {
            secs.push(Sec { news: of, seen, ..sec(Kind::News, name) });
        }
    }
    if secs.is_empty() {
        secs.push(match tab {
            1 => note("No comments in the last 30 days", "", "", ""),
            2 => note("No likes in the last 30 days", "", "", ""),
            _ => note("No new followers in the last 30 days", "", "", ""),
        });
    }
    if tab == 0 && !m.best.is_empty() {
        secs.push(Sec { cells: plain(m.best.clone()), ..sec(Kind::Trio, tr("Your most watched clips")) });
    }
    View { tabs: vec![tr("All"), tr("Comments"), tr("Likes"), tr("Followers")], tab, ..head(secs) }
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
    fn activity_by_day_and_by_kind() {
        let (today, day) = (1_000_000_i64, 86_400);
        let n = |k: &str, at: i64| News { k: k.into(), at, ..Default::default() };
        let mut m = Mine { month: Some([4, 2, 1]), best: cs(2), news: vec![n("likes", today + 5), n("comment", today + 1), n("fan", today - 10), n("cheers", today - 20 * day)], ..Default::default() };
        let kinds = |v: &View| v.secs.iter().map(|s| (s.k, s.news.len())).collect::<Vec<_>>();
        let v = news(Some(&m), true, 0, today, today);
        assert_eq!(kinds(&v), [(Kind::Sums, 0), (Kind::News, 2), (Kind::News, 1), (Kind::News, 1), (Kind::Trio, 0)]);
        assert_eq!((v.tabs.len(), v.secs[1].title.as_str(), v.secs[1].seen), (4, "Today", today));
        for (tab, n) in [(1, 1), (2, 2), (3, 1)] {
            let v = news(Some(&m), true, tab, 0, today);
            assert_eq!(v.secs.iter().map(|s| s.news.len()).sum::<usize>(), n, "tab {tab}");
        }
        // an older server: the list, without numbers
        m = Mine { month: None, best: vec![], ..m };
        assert_eq!(kinds(&news(Some(&m), true, 0, 0, today)).len(), 3);
        // nothing at all, nothing of one kind, signed out
        m.news.retain(|n| n.k != "fan");
        assert_eq!(kinds(&news(Some(&m), true, 3, 0, today)), [(Kind::Note, 0)]);
        assert_eq!(news(Some(&Mine::default()), true, 0, 0, today).tabs.len(), 0);
        assert_eq!(news(None, false, 0, 0, today).secs[0].act, "signin");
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
        assert_eq!(v.secs[0].title, "Best this week");
        // a quiet week: the best of the month or of all time, with their places, and the heading says so
        for (of, says) in [("month", "Best this month"), ("all", "Best so far")] {
            let v = week(&Front { best: cs(3), ranked: true, best_of: of.into(), who: vec![Who::default()], lately: true, ..Default::default() });
            assert_eq!((v.secs[0].title.as_str(), v.secs[1].sub.as_str(), &v.secs[0].cells[0]), (says, "Clipping lately", &Cell::Clip(c("0"), 1)));
        }
        assert_eq!(week(&Front { best: cs(2), best_of: "all".into(), ..Default::default() }).secs[0].title, "", "two clips have no places");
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
        assert_eq!(game("Dota 2", &Listing { clips: cs(3), ..Default::default() }, 1, &[]).secs[0].cells[0], Cell::Clip(c("0"), 0));
        // few people: the other games end the page, never this one again
        let all: Vec<Game> = ["Dota 2", "A", "B", "C", "D", "E"].map(|n| Game { name: n.into(), ..Default::default() }).into();
        let end = |l: Listing| game("Dota 2", &l, 0, &all).secs.last().map(|s| (s.k, s.tiles.iter().map(|g| g.name.clone()).collect::<Vec<_>>())).unwrap();
        assert_eq!(end(Listing { clips: cs(1), ..Default::default() }), (Kind::Tiles, ["A", "B", "C", "D"].map(String::from).to_vec()));
        assert_eq!(end(Listing { clips: cs(1), who: vec![Who::default(); 3], ..Default::default() }).0, Kind::Two);
        assert_ne!(end(Listing { clips: cs(5), more: true, ..Default::default() }).0, Kind::Tiles, "more clips come here");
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
