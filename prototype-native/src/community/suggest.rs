//! What drops down under the Community search box while somebody types: a few games, people and clips, like on the website.
//! It's the same answer the results page uses, so Enter shows that page at once. No window here; home_inbox.rs (suggest) shows it.
use super::feed::{Card, Game, Who};
use super::pages::Listing;

/// fewer letters than this find everything and nothing
pub const LEAST: usize = 2;

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    /// "Games", "People", "Clips"
    Head(&'static str),
    Game(Game),
    Person(Who),
    Clip(Card),
    /// everything there is for these words
    All(String),
    None(String),
}

/// the words that are asked for, or None while there are too few letters
pub fn words(typed: &str) -> Option<String> {
    let q: String = typed.trim().chars().take(60).collect();
    (q.chars().count() >= LEAST).then_some(q)
}

pub fn rows(q: &str, l: &Listing, blocked: &[String]) -> Vec<Row> {
    let seen = |h: &str| !blocked.iter().any(|b| b == h);
    let games: Vec<Row> = l.games.iter().take(3).cloned().map(Row::Game).collect();
    let who: Vec<Row> = l.who.iter().filter(|w| seen(&w.by.h)).take(4).cloned().map(Row::Person).collect();
    let clips: Vec<Row> = l.clips.iter().filter(|c| seen(&c.by.h)).take(4).cloned().map(Row::Clip).collect();
    let mut out = vec![];
    for (head, mut part) in [("Games", games), ("People", who), ("Clips", clips)] {
        if !part.is_empty() {
            out.push(Row::Head(head));
            out.append(&mut part);
        }
    }
    out.push(if out.is_empty() { Row::None(q.into()) } else { Row::All(q.into()) });
    out
}

impl Row {
    fn opens(&self) -> bool {
        !matches!(self, Row::Head(_) | Row::None(_))
    }
}
/// where an arrow key goes from row `on` (None = still in the search box): the next one that opens something, round the end
pub fn step(rows: &[Row], on: Option<usize>, down: bool) -> Option<usize> {
    let can: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].opens()).collect();
    match (on, down) {
        (Some(o), true) => can.iter().find(|&&i| i > o).or(can.first()),
        (Some(o), false) => can.iter().rev().find(|&&i| i < o).or(can.last()),
        (None, true) => can.first(),
        (None, false) => can.last(),
    }
    .copied()
}

#[cfg(test)]
mod tests {
    use super::super::feed::By;
    use super::*;

    fn who(h: &str) -> Who {
        Who { by: By { h: h.into(), ..Default::default() }, ..Default::default() }
    }

    #[test]
    fn a_few_of_each_and_then_everything() {
        let l = Listing { games: vec![Game::default(); 8], who: vec![who("nova"); 9], clips: vec![Card::default(); 20], ..Default::default() };
        let r = rows("ace", &l, &[]);
        assert_eq!(r.len(), 3 + 3 + 4 + 4 + 1);
        assert_eq!((&r[0], &r[4], &r[9]), (&Row::Head("Games"), &Row::Head("People"), &Row::Head("Clips")));
        assert_eq!(r.last(), Some(&Row::All("ace".into())));
    }

    #[test]
    fn a_part_without_anything_has_no_heading_and_blocked_people_stay_out() {
        let l = Listing { who: vec![who("kite"), who("nova")], ..Default::default() };
        assert_eq!(rows("k", &l, &["kite".into()]), [Row::Head("People"), Row::Person(who("nova")), Row::All("k".into())]);
        assert_eq!(rows("zz", &l, &["kite".into(), "nova".into()]), [Row::None("zz".into())]);
    }

    #[test]
    fn the_arrow_keys_skip_the_headings_and_go_round() {
        let r = [Row::Head("Games"), Row::Game(Game::default()), Row::Head("People"), Row::Person(who("a")), Row::All("x".into())];
        let down: Vec<_> = std::iter::successors(step(&r, None, true), |&i| step(&r, Some(i), true)).take(4).collect();
        assert_eq!(down, [1, 3, 4, 1]);
        assert_eq!((step(&r, None, false), step(&r, Some(3), false), step(&r, Some(1), false)), (Some(4), Some(1), Some(4)));
        assert_eq!(step(&[Row::None("x".into())], None, true), None);
    }

    #[test]
    fn one_letter_asks_nothing() {
        assert_eq!((words(" a "), words(" ac "), words("")), (None, Some("ac".into()), None));
    }
}
