//! What stands where on the Community pages: the server's lists read into plain values, and the rules for the order. Which games
//! somebody clips or opens is only looked at here, on this PC; the server is never told.
use super::gamelist::key;
use serde_json::{json, Value};
use std::collections::HashMap;

const DAY: i64 = 86400;
/// games in the sidebar
pub const SIDE: usize = 5;
/// a game counts as "opened here" for this long after the last time
const FRESH: i64 = 30 * DAY;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct By {
    pub h: String,
    pub name: String,
    pub col: String,
    /// the one to three colours the name is written in
    pub ink: Vec<String>,
    pub pic: String,
    pub ring: Option<Ring>,
}

/// the frame somebody picked for their picture (Echo Premium)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ring {
    /// "ring", "square", "glow", "double", "dashed"
    pub kind: String,
    /// its colours round the picture at 0, 35, 70 and 85 % of a turn
    pub stops: Vec<String>,
    pub two: String,
    pub turn: bool,
}
pub fn ring(v: &Value) -> Option<Ring> {
    let kind = match v["kind"].as_str()? {
        "none" | "" => return None,
        k @ ("square" | "glow" | "double" | "dashed") => k,
        // one that a newer server knows: the plain ring is the nearest
        _ => "ring",
    };
    Some(Ring { kind: kind.into(), stops: list(&v["stops"], 5, |x| text(x, 9)), two: text(&v["c2"], 9), turn: v["turn"] == true })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub id: String,
    pub title: String,
    pub game: String,
    pub dur: f64,
    pub pic: String,
    pub views: u64,
    pub likes: u64,
    pub comments: u64,
    pub at: i64,
    pub by: By,
    /// the game's icon, where the answer has one
    pub icon: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Game {
    pub name: String,
    pub n: u64,
    pub people: u64,
    pub icon: String,
    pub pic: String,
    /// when its newest clips came, newest first
    pub at: Vec<i64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Talk {
    pub clip: Card,
    pub said: u64,
    pub last: i64,
    pub by: String,
    pub text: String,
}

/// somebody in a list: who clips this week, people to follow, who the search found
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Who {
    pub by: By,
    pub n: u64,
    pub likes: u64,
    pub games: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Front {
    pub clips: u64,
    pub people: u64,
    /// enough to see that the setup may ask about it
    pub ready: bool,
    /// the best have places (there are three of them)
    pub ranked: bool,
    /// what they are the best of: "week", "month" or "all". "" = a server that only knows the week
    pub best_of: String,
    pub best: Vec<Card>,
    pub fresh: Vec<Card>,
    /// when the newest clips came, newest first
    pub at: Vec<i64>,
    pub games: Vec<Game>,
    pub talk: Vec<Talk>,
    pub who: Vec<Who>,
    /// `who` are the people of the last months, not of this week
    pub lately: bool,
}

/// the signed-in person's part
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mine {
    pub me: Option<By>,
    pub age: bool,
    pub feed: Vec<Card>,
    pub follows: Vec<By>,
    pub more: Vec<Who>,
    pub blocked: Vec<String>,
    pub news: Vec<News>,
    /// the last 30 days in numbers: likes, comments, followers (None = a server that doesn't count them)
    pub month: Option<[u64; 3]>,
    /// my most watched clips of those days
    pub best: Vec<Card>,
    /// my clips that are on the page, by the id in their link
    pub posted: Vec<String>,
    /// on Echo's team: "mod" or "helper", and how many things are reported
    pub team: (String, u64),
    /// "Invite a friend" is on for this account
    pub invites: bool,
    /// ... and Echo may say so, once in the account's life
    pub invite_note: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct News {
    /// "comment", "answer", "wall", "likes" (a clip of mine), "cheers" (a comment of mine), "fan" (by name), "shy" (not in lists, only how many), "fans" (only how many)
    pub k: String,
    pub at: i64,
    pub by: By,
    pub text: String,
    pub n: u64,
    pub clip: String,
    pub title: String,
    pub pic: String,
}

fn text(v: &Value, most: usize) -> String {
    v.as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(most).collect()
}
fn list<T>(v: &Value, most: usize, f: impl Fn(&Value) -> T) -> Vec<T> {
    v.as_array().into_iter().flatten().take(most).map(f).collect()
}
fn n(v: &Value) -> u64 {
    v.as_u64().unwrap_or(0)
}
fn when(v: &Value) -> i64 {
    v.as_i64().unwrap_or(0)
}

pub fn by(v: &Value) -> By {
    By { h: text(&v["h"], 40), name: text(&v["name"], 60), col: text(&v["col"], 9), ink: list(&v["ink"], 3, |x| text(x, 9)), pic: text(&v["pic"], 200), ring: ring(&v["ring"]) }
}
pub fn card(v: &Value) -> Card {
    Card { id: text(&v["id"], 40), title: text(&v["title"], 200), game: text(&v["game"], 80), dur: v["dur"].as_f64().unwrap_or(0.0), pic: text(&v["pic"], 200), views: n(&v["views"]), likes: n(&v["likes"]), comments: n(&v["comments"]), at: when(&v["at"]), by: by(&v["by"]), icon: text(&v["icon"], 200) }
}
pub fn game(v: &Value) -> Game {
    Game { name: text(&v["name"], 80), n: n(&v["n"]), people: n(&v["people"]), icon: text(&v["icon"], 200), pic: text(&v["pic"], 200), at: list(&v["at"], 40, when) }
}
fn talk(v: &Value) -> Talk {
    Talk { clip: card(&v["clip"]), said: n(&v["said"]), last: when(&v["last"]), by: text(&v["word"]["by"], 60), text: text(&v["word"]["text"], 300) }
}
pub fn who(v: &Value) -> Who {
    Who { by: by(v), n: n(&v["n"]), likes: n(&v["likes"]), games: list(&v["games"], 3, |x| text(x, 80)) }
}
pub fn cards(v: &Value) -> Vec<Card> {
    list(v, 60, card)
}
pub fn talks(v: &Value) -> Vec<Talk> {
    list(v, 12, talk)
}
pub fn people(v: &Value) -> Vec<Who> {
    list(v, 60, who)
}

/// who makes clips: this week's people, or in a quiet week those of the last months (then true)
pub fn clippers(v: &Value) -> (Vec<Who>, bool) {
    let late = people(&v["lately"]);
    if late.is_empty() { (people(&v["who"]), false) } else { (late, true) }
}

/// None = the server doesn't know these lists yet, or sent something else
pub fn front(v: &Value) -> Option<Front> {
    v["games"].as_array()?;
    Some(Front {
        clips: n(&v["week"]["n"]),
        people: n(&v["week"]["people"]),
        ready: v["ready"] == true,
        ranked: v["ranked"] == true || (v["best_of"].is_string() && cards(&v["best"]).len() > 2),
        best_of: text(&v["best_of"], 10),
        best: cards(&v["best"]),
        fresh: cards(&v["fresh"]),
        at: list(&v["at"], 60, when),
        games: list(&v["games"], 500, game),
        talk: talks(&v["talk"]),
        who: clippers(v).0,
        lately: clippers(v).1,
    })
}

pub fn mine(v: &Value) -> Mine {
    let m = &v["month"];
    Mine {
        month: m["list"].is_array().then(|| [n(&m["likes"]), n(&m["comments"]), n(&m["fans"])]),
        best: cards(&m["best"]),
        me: v["me"].is_object().then(|| by(&v["me"])),
        age: v["age"] == true,
        feed: cards(&v["feed"]),
        follows: list(&v["follows"], 500, by),
        more: people(&v["more"]),
        blocked: list(&v["blocked"], 500, |x| text(x, 40)),
        posted: list(&v["posted"], 500, |x| text(x, 40)),
        team: (text(&v["mod"]["level"], 10), n(&v["mod"]["open"])),
        invites: v["invites"] == true,
        invite_note: v["invite_note"] == true,
        news: list(if m["list"].is_array() { &m["list"] } else { &v["news"] }, 120, |x| News { k: text(&x["k"], 10), at: when(&x["at"]), by: by(&x["by"]), text: text(&x["text"], 500), n: n(&x["n"]), clip: text(&x["clip"], 40), title: text(&x["title"], 200), pic: text(&x["pic"], 200) }),
    }
}

/// without the people I blocked: their clips, and what they said
pub fn without(mut f: Front, blocked: &[String]) -> Front {
    let ok = |h: &str| !blocked.iter().any(|b| b == h);
    f.best.retain(|c| ok(&c.by.h));
    f.fresh.retain(|c| ok(&c.by.h));
    f.talk.retain(|t| ok(&t.clip.by.h));
    f.who.retain(|w| ok(&w.by.h));
    f
}

/// What this PC remembers: when a list was last looked at, and how often a game's page was opened. Kept in native_ui.json.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Memory {
    /// "" = New, "@" = the people I follow, "!" = Activity, else a game
    pub seen: HashMap<String, i64>,
    pub opened: HashMap<String, (u64, i64)>,
}

impl Memory {
    pub fn read(v: &Value) -> Memory {
        let obj = |v: &Value| v.as_object().cloned().unwrap_or_default();
        Memory {
            seen: obj(&v["seen"]).into_iter().filter_map(|(k, t)| Some((k, t.as_i64()?))).collect(),
            opened: obj(&v["opened"]).into_iter().filter_map(|(k, x)| Some((k, (x[0].as_u64()?, x[1].as_i64()?)))).collect(),
        }
    }
    pub fn save(&self) -> Value {
        json!({ "seen": self.seen, "opened": self.opened })
    }
    /// looked at now: its count starts again at nothing
    pub fn look(&mut self, what: &str, now: i64) {
        self.seen.insert(what.into(), now);
    }
    /// a game's page was opened. One not opened for a month starts again, and it can't grow for ever
    pub fn open(&mut self, game: &str, now: i64) {
        self.opened.retain(|_, x| now - x.1 < FRESH);
        self.opened.entry(game.into()).or_insert((0, now)).0 += 1;
        self.opened.entry(game.into()).and_modify(|x| x.1 = now);
        self.look(game, now);
        if self.seen.len() > 300 {
            self.seen.retain(|k, t| k.len() < 2 || now - *t < FRESH);
        }
    }
    /// how many came since I last looked. Never looked: none, or the first day would shout with numbers
    pub fn news(&self, what: &str, at: &[i64]) -> usize {
        self.seen.get(what).map_or(0, |t| at.iter().filter(|a| *a > t).count())
    }
}

/// a number of new clips as the sidebar shows it; the lists it's counted from have an end
pub fn count(n: usize, most: usize) -> String {
    match n {
        0 => String::new(),
        n if n >= most => format!("{most}+"),
        n => n.to_string(),
    }
}

/// A game's row in the sidebar: popular = it only fills the list, nobody opened it here yet (the small flame)
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub game: Game,
    pub new: usize,
    pub popular: bool,
}

/// The five games in the sidebar: the ones opened most here in the last month, then the popular ones in the server's order.
/// Only games with public clips. A popular one that already stands there (`stay`, see in_place) isn't put out by another popular one: right
/// after the start the list from last time is replaced by the server's, and a game went while I looked at it (24 Dec 2026).
pub fn side(games: &[Game], m: &Memory, now: i64, stay: &[(String, bool)]) -> Vec<Row> {
    let mine = |g: &Game| m.opened.get(&g.name).filter(|x| now - x.1 < FRESH).copied();
    let mut own: Vec<&Game> = games.iter().filter(|g| mine(g).is_some()).collect();
    own.sort_by_key(|g| std::cmp::Reverse(mine(g)));
    let mut rest: Vec<&Game> = games.iter().filter(|g| mine(g).is_none()).collect();
    rest.sort_by_key(|g| !stay.iter().any(|s| s.0 == g.name));
    own.into_iter().chain(rest).take(SIDE).map(|g| Row { new: m.news(&g.name, &g.at), popular: mine(g).is_none(), game: g.clone() }).collect()
}

/// The rows as they already stand there (`stay`: name, with a flame or not), new ones at the end. A click never moves a game or takes
/// its flame: that happens on the way back to Home, which empties `stay`. With two games opened about as often every click made
/// them change places under the mouse.
pub fn in_place(mut rows: Vec<Row>, stay: &mut Vec<(String, bool)>) -> Vec<Row> {
    // nothing loaded yet or the games switched off: the order isn't forgotten over that
    if rows.is_empty() {
        return rows;
    }
    let at = |r: &Row| stay.iter().position(|n| n.0 == r.game.name);
    rows.sort_by_key(|r| at(r).unwrap_or(usize::MAX));
    for r in &mut rows {
        r.popular = at(r).map_or(r.popular, |i| stay[i].1);
    }
    *stay = rows.iter().map(|r| (r.game.name.clone(), r.popular)).collect();
    rows
}

/// The Games page: the ones I clip first (`mine` = the Library's game folders), then the others, busiest first or by name.
/// A folder on Windows can't have a colon, so "SCP Secret Laboratory" there is "SCP: Secret Laboratory" on the page.
pub fn all_games(games: &[Game], mine: &[String], by_name: bool, find: &str) -> (Vec<Game>, Vec<Game>) {
    let low = |s: &str| s.trim().to_lowercase();
    let (words, find, mine) = (key(find), low(find), mine.iter().map(|m| key(m)).filter(|m| !m.is_empty()).collect::<Vec<_>>());
    let found = |g: &&Game| low(&g.name).contains(&find) || (!words.is_empty() && key(&g.name).contains(&words));
    let (own, mut rest): (Vec<Game>, Vec<Game>) = games.iter().filter(found).cloned().partition(|g| mine.contains(&key(&g.name)));
    if by_name {
        rest.sort_by_key(|g| low(&g.name));
    }
    (own, rest)
}

/// 0 = today, 1 = yesterday, 2 = earlier this week, 3 = older. `today` = midnight, this PC's time.
pub fn day(at: i64, today: i64) -> usize {
    match today - at {
        d if d <= 0 => 0,
        d if d <= DAY => 1,
        d if d <= 6 * DAY => 2,
        _ => 3,
    }
}

/// New by day
pub fn days(cards: Vec<Card>, today: i64) -> Vec<(usize, Vec<Card>)> {
    let mut out: Vec<(usize, Vec<Card>)> = vec![];
    for c in cards {
        // two in a row by one person were pulled apart by the server, so the order inside a day isn't strictly by time
        let d = day(c.at, today);
        match out.iter_mut().find(|x| x.0 == d) {
            Some(x) => x.1.push(c),
            None => out.push((d, vec![c])),
        }
    }
    out.sort_by_key(|x| x.0);
    out
}

/// People you follow: one block per person with their three newest, whoever posted last first
pub fn blocks(feed: Vec<Card>) -> Vec<(By, Vec<Card>)> {
    let mut out: Vec<(By, Vec<Card>)> = vec![];
    for c in feed {
        match out.iter_mut().find(|x| x.0.h == c.by.h) {
            Some(x) if x.1.len() < 3 => x.1.push(c),
            Some(_) => {}
            None => out.push((c.by.clone(), vec![c])),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    // the Community pages' order, on made-up lists
    use super::*;

    const NOW: i64 = 1_800_000_000;
    fn g(name: &str, at: &[i64]) -> Game {
        Game { name: name.into(), at: at.to_vec(), ..Default::default() }
    }
    fn names(r: &[Row]) -> Vec<&str> {
        r.iter().map(|x| x.game.name.as_str()).collect()
    }
    fn c(id: &str, h: &str, at: i64) -> Card {
        Card { id: id.into(), at, by: By { h: h.into(), ..Default::default() }, ..Default::default() }
    }

    #[test]
    fn the_sidebar_starts_with_the_popular_games_and_fills_up_with_the_opened_ones() {
        let games: Vec<Game> = ["A", "B", "C", "D", "E", "F", "G"].iter().map(|n| g(n, &[NOW - 10])).collect();
        let mut m = Memory::default();
        let r = side(&games, &m, NOW, &[]);
        assert_eq!(names(&r), ["A", "B", "C", "D", "E"]);
        assert!(r.iter().all(|x| x.popular && x.new == 0), "never looked = no numbers on the first day");
        m.open("G", NOW - 100);
        m.open("C", NOW - 90);
        m.open("G", NOW - 80);
        let r = side(&games, &m, NOW, &[]);
        assert_eq!(names(&r), ["G", "C", "A", "B", "D"]);
        assert_eq!(r.iter().map(|x| x.popular).collect::<Vec<_>>(), [false, false, true, true, true]);
        assert_eq!((r[0].new, r[2].new), (1, 0));
        // a game without public clips anymore is gone, one not opened for a month is a popular one again
        assert_eq!(names(&side(&games[..2], &m, NOW, &[])), ["A", "B"]);
        assert!(side(&games, &m, NOW + 40 * DAY, &[]).iter().all(|x| x.popular));
        assert!(side(&[], &m, NOW, &[]).is_empty());
    }

    /// as draw.rs does it
    fn placed(games: &[Game], m: &Memory, stay: &mut Vec<(String, bool)>) -> Vec<Row> {
        in_place(side(games, m, NOW, stay), stay)
    }

    #[test]
    fn the_servers_list_puts_no_game_out_that_stands_there() {
        let l = |n: &[&str]| n.iter().map(|n| g(n, &[])).collect::<Vec<Game>>();
        let (mut m, mut stay) = (Memory::default(), vec![]);
        m.open("Roblox", NOW - 100);
        // the list from last time, then the server's with a new game in between
        placed(&l(&["Minecraft", "Roblox", "FiveM", "SCP", "RE4"]), &m, &mut stay);
        let new = l(&["Minecraft", "Roblox", "Rust", "FiveM", "SCP", "RE4"]);
        assert_eq!(names(&placed(&new, &m, &mut stay)), ["Roblox", "Minecraft", "FiveM", "SCP", "RE4"]);
        assert_eq!(names(&placed(&new, &m, &mut vec![])), ["Roblox", "Minecraft", "Rust", "FiveM", "SCP"], "back on Home");
        // a game that has no clips any more goes, and its place is free
        let gone = l(&["Minecraft", "Roblox", "Rust", "FiveM", "SCP"]);
        assert_eq!(names(&placed(&gone, &m, &mut stay)), ["Roblox", "Minecraft", "FiveM", "SCP", "Rust"]);
    }

    #[test]
    fn a_click_on_a_game_never_moves_the_games() {
        let games: Vec<Game> = ["A", "B", "C", "D", "E", "F"].iter().map(|n| g(n, &[])).collect();
        let (mut m, mut stay) = (Memory::default(), vec![]);
        for n in ["B", "A", "B"] {
            m.open(n, NOW - 100);
        }
        assert_eq!(names(&placed(&games, &m, &mut stay)), ["B", "A", "C", "D", "E"], "the start: opened most first");
        for (i, n) in ["A", "A", "C", "C", "C", "C"].iter().enumerate() {
            m.open(n, NOW - 50 + i as i64);
            let r = placed(&games, &m, &mut stay);
            assert_eq!(names(&r), ["B", "A", "C", "D", "E"]);
            assert!(r[2].popular, "the flame stays with it as long");
        }
        assert!(in_place(vec![], &mut stay).is_empty() && stay.len() == 5, "nothing loaded for a moment");
        // one from the Games page comes in at the end, the others stay
        m.open("F", NOW);
        assert_eq!(names(&placed(&games, &m, &mut stay)), ["B", "A", "C", "D", "F"]);
        let r = placed(&games, &m, &mut vec![]);
        assert_eq!(names(&r), ["C", "A", "B", "F", "D"], "back on Home: sorted anew");
        assert!(!r[0].popular);
    }

    #[test]
    fn a_frame_from_a_newer_server_is_a_plain_ring_and_none_is_none() {
        let of = |k: &str| ring(&serde_json::json!({ "kind": k, "stops": ["#ff0000", "#00ff00"], "c2": "#0000ff", "turn": true }));
        assert_eq!(of("square").unwrap(), Ring { kind: "square".into(), stops: vec!["#ff0000".into(), "#00ff00".into()], two: "#0000ff".into(), turn: true });
        assert_eq!(of("hexagon").unwrap().kind, "ring");
        assert!(of("none").is_none() && of("").is_none() && ring(&serde_json::Value::Null).is_none());
    }
    #[test]
    fn counts_since_the_last_look() {
        let mut m = Memory::default();
        let at = [NOW, NOW - 50, NOW - 500];
        assert_eq!(m.news("", &at), 0);
        m.look("", NOW - 100);
        assert_eq!(m.news("", &at), 2);
        m.look("", NOW);
        assert_eq!(m.news("", &at), 0);
        assert_eq!([count(0, 20), count(3, 20), count(20, 20)], ["", "3", "20+"]);
        // it survives the file, and a broken file is an empty memory
        m.open("Dota 2", NOW);
        m.open("Dota 2", NOW);
        assert_eq!(Memory::read(&m.save()), m);
        assert_eq!(m.opened["Dota 2"], (2, NOW));
        assert_eq!(Memory::read(&json!({ "seen": 3, "opened": { "x": "y", "z": [1] } })), Memory::default());
    }

    #[test]
    fn own_games_first_then_the_others() {
        let games = [g("Dota 2", &[]), g("Minecraft", &[]), g("Among Us", &[])];
        let mine = ["minecraft ".to_string(), "Mixed".to_string()];
        let n = |v: Vec<Game>| v.into_iter().map(|g| g.name).collect::<Vec<_>>();
        let (own, rest) = all_games(&games, &mine, false, "");
        assert_eq!((n(own), n(rest)), (vec!["Minecraft".into()], vec!["Dota 2".into(), "Among Us".to_string()]));
        let (own, rest) = all_games(&games, &[], true, "");
        assert_eq!((n(own), n(rest)), (vec![], vec!["Among Us".to_string(), "Dota 2".into(), "Minecraft".into()]));
        let (own, rest) = all_games(&games, &mine, false, " DOTA");
        assert_eq!((n(own), n(rest)), (vec![], vec!["Dota 2".to_string()]));
        let all: Vec<String> = games.iter().map(|g| g.name.clone()).collect();
        assert!(all_games(&games, &all, false, "").1.is_empty());
        // the folder's name without the colon, and a search that leaves it out
        let scp = [g("SCP: Secret Laboratory", &[]), g("Portal 2", &[])];
        let (own, rest) = all_games(&scp, &["SCP Secret Laboratory".into(), "Portal".into(), "???".into()], false, "");
        assert_eq!((n(own), n(rest)), (vec!["SCP: Secret Laboratory".into()], vec!["Portal 2".to_string()]));
        assert_eq!(n(all_games(&scp, &[], false, "scp secret").1), ["SCP: Secret Laboratory"]);
        assert!(all_games(&scp, &[], false, "??").1.is_empty());
    }

    #[test]
    fn new_clips_by_day() {
        let today = NOW - 3600;
        let l = vec![c("a", "x", NOW), c("b", "x", today), c("d", "x", today - DAY - 5), c("c", "y", today - 5), c("e", "y", today - 9 * DAY)];
        let d: Vec<(usize, Vec<String>)> = days(l, today).into_iter().map(|(k, v)| (k, v.into_iter().map(|c| c.id).collect())).collect();
        assert_eq!(d, [(0, vec!["a".into(), "b".into()]), (1, vec!["c".into()]), (2, vec!["d".into()]), (3, vec!["e".to_string()])]);
        assert!(days(vec![], today).is_empty());
    }

    #[test]
    fn one_block_per_followed_person() {
        let b = blocks(vec![c("1", "kite", 9), c("2", "nova", 8), c("3", "kite", 7), c("4", "kite", 6), c("5", "kite", 5)]);
        assert_eq!(b.iter().map(|x| (x.0.h.as_str(), x.1.len())).collect::<Vec<_>>(), [("kite", 3), ("nova", 1)]);
    }

    #[test]
    fn blocked_people_are_in_no_list() {
        let v = json!({ "games": [], "best": [{ "id": "1", "by": { "h": "bad" } }, { "id": "2", "by": { "h": "ok" } }], "fresh": [{ "id": "3", "by": { "h": "bad" } }],
            "talk": [{ "clip": { "id": "4", "by": { "h": "bad" } }, "said": 2 }], "who": [{ "h": "bad" }, { "h": "ok" }] });
        let f = without(front(&v).unwrap(), &["bad".into()]);
        assert_eq!((f.best.len(), f.fresh.len(), f.talk.len(), f.who.len()), (1, 0, 0, 1));
        assert!(!f.lately && !f.ranked && f.best_of.is_empty(), "a server that only knows the week");
        let three = json!([{ "id": "1" }, { "id": "2" }, { "id": "3" }]);
        let f = front(&json!({ "games": [], "best": three, "best_of": "month", "who": [], "lately": [{ "h": "ok" }] })).unwrap();
        assert!(f.ranked && f.lately && f.best_of == "month" && f.who.len() == 1);
    }

    #[test]
    fn a_server_without_these_lists_is_no_answer() {
        assert_eq!(front(&json!({ "error": "x" })), None);
        assert_eq!(front(&Value::Null), None);
        let f = front(&json!({ "games": [{ "name": "A\u{7}", "n": -3, "at": [5, "x"] }], "week": { "n": 4 } })).unwrap();
        assert_eq!((f.games[0].name.as_str(), f.games[0].n, f.games[0].at.clone(), f.clips), ("A", 0, vec![5, 0], 4));
        assert_eq!(mine(&json!({})), Mine::default());
    }
}
