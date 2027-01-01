//! The clips on a person's page take another order or show one game: a clip that stays slides to its new place, one that goes
//! fades out where it stood, one that comes fades in, like on the website. A clip keeps its row in the list the whole time, so
//! its picture and its card stay the same ones; only its place (`at`) and whether it's shown change.
use crate::PgClip;
use slint::SharedString;

/// rows of clips that aren't shown are kept for the way back, up to this many rows
pub const MOST: usize = 180;

/// does this clip still have its row (and with it its picture) after the next list? Over MOST only the shown ones do
pub fn keeps(rows: &[PgClip], id: &str) -> bool {
    rows.iter().any(|r| r.id == id && (r.shown || rows.len() <= MOST))
}

/// a list as it is, in its own order
pub fn lay(v: &mut [PgClip], from: usize) {
    for (i, c) in v.iter_mut().enumerate() {
        (c.at, c.shown, c.slide) = ((from + i) as i32, true, false);
    }
}

/// `rows` with the clips of `new` in the order of `new`: rows keep their order, clips that weren't there come at the end
pub fn turn(rows: &[PgClip], new: Vec<PgClip>) -> Vec<PgClip> {
    let mut left: Vec<Option<(usize, PgClip)>> = new.into_iter().enumerate().map(Some).collect();
    let mut out: Vec<PgClip> = rows
        .iter()
        .map(|r| {
            let to = left.iter_mut().find(|n| n.as_ref().is_some_and(|(_, c)| c.id == r.id)).and_then(Option::take);
            match to {
                // the picture it has stays; the words may be newer
                Some((at, c)) => PgClip { pic: r.pic, at: at as i32, shown: true, slide: r.shown, ..c },
                None => PgClip { shown: false, slide: false, ..r.clone() },
            }
        })
        .collect();
    out.extend(left.into_iter().flatten().map(|(at, c)| PgClip { at: at as i32, shown: true, slide: false, ..c }));
    out
}

/// The page's clips with the next page under them. A clip somebody posted meanwhile moves the last one of a page onto the next
/// one: it came twice, the second time with another clip's picture.
pub fn join(mut now: Vec<PgClip>, new: Vec<PgClip>) -> Vec<PgClip> {
    for c in new {
        if !now.iter().any(|n| n.id == c.id) {
            now.push(c);
        }
    }
    now
}

/// every clip of the page in one order, once the server sent them all: a game is then picked without asking it again
#[derive(Default)]
pub struct All {
    ids: Vec<SharedString>,
    sort: String,
    done: bool,
}
impl All {
    /// page `page` of the list with the clips of every game came
    pub fn heard(&mut self, page: u32, sort: &str, clips: &[PgClip], more: bool) {
        if page <= 1 {
            self.ids.clear();
        }
        for c in clips.iter().filter(|c| !self.ids.contains(&c.id)).collect::<Vec<_>>() {
            self.ids.push(c.id.clone());
        }
        (self.sort, self.done) = (sort.into(), !more);
    }
    pub fn forget(&mut self) {
        self.done = false;
    }
    /// the clips of `game` ("" = all) in `sort`, if they're all here
    pub fn of(&self, rows: &[PgClip], game: &str, sort: &str) -> Option<Vec<PgClip>> {
        if !self.done || self.sort != sort {
            return None;
        }
        let all: Option<Vec<&PgClip>> = self.ids.iter().map(|id| rows.iter().find(|r| r.id == *id)).collect();
        Some(all?.into_iter().filter(|c| game.is_empty() || c.game == game).cloned().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(id: &str, game: &str, pic: i32) -> PgClip {
        PgClip { id: id.into(), game: game.into(), pic, ..Default::default() }
    }
    fn say(v: &[PgClip]) -> Vec<String> {
        v.iter().map(|c| format!("{}{}{}{}", c.id, c.at, if c.shown { "" } else { "-" }, if c.slide { ">" } else { "" })).collect()
    }

    #[test]
    fn a_hidden_clip_keeps_its_picture_only_while_its_row_is_there() {
        let mut rows: Vec<PgClip> = (0..MOST as i32).map(|i| PgClip { shown: i != 0, ..c(&i.to_string(), "", i) }).collect();
        assert!(keeps(&rows, "0") && keeps(&rows, "1") && !keeps(&rows, "x"));
        rows.push(PgClip { shown: true, ..c("one more", "", 900) });
        assert!(!keeps(&rows, "0"), "its row goes with this list, so its picture is a new one");
        assert!(keeps(&rows, "1"));
    }

    #[test]
    fn a_clip_that_moved_to_the_next_page_comes_once() {
        let v = join(vec![c("a", "", 0), c("b", "", 1)], vec![c("b", "", 2), c("d", "", 2)]);
        assert_eq!(v.iter().map(|x| (x.id.to_string(), x.pic)).collect::<Vec<_>>(), [("a".into(), 0), ("b".into(), 1), ("d".into(), 2)]);
        let mut all = All::default();
        all.heard(1, "new", &v[..2], true);
        all.heard(2, "new", &v[1..], false);
        let rows: Vec<PgClip> = v.iter().map(|x| PgClip { shown: true, ..x.clone() }).collect();
        assert_eq!(all.of(&rows, "", "new").unwrap().len(), 3);
    }

    #[test]
    fn clips_slide_go_and_come_back() {
        let mut rows = vec![c("a", "FiveM", 0), c("b", "Minecraft", 1), c("d", "FiveM", 2)];
        lay(&mut rows, 0);
        let mut all = All::default();
        all.heard(1, "new", &rows, false);
        // one game: its clips move up, the other one stays where it was while it fades
        let one = turn(&rows, all.of(&rows, "FiveM", "new").unwrap());
        assert_eq!(say(&one), ["a0>", "b1-", "d1>"]);
        // the other game: nothing of it was shown, so it only fades in
        let two = turn(&one, all.of(&one, "Minecraft", "new").unwrap());
        assert_eq!(say(&two), ["a0-", "b0", "d1-"]);
        let back = turn(&two, all.of(&two, "", "new").unwrap());
        assert_eq!(say(&back), ["a0", "b1>", "d2"]);
        assert_eq!(back.iter().map(|c| c.pic).collect::<Vec<_>>(), [0, 1, 2], "the pictures stay");
    }

    #[test]
    fn another_order_from_the_server_keeps_the_rows() {
        let mut rows = vec![c("a", "", 0), c("b", "", 1)];
        lay(&mut rows, 0);
        let new = turn(&rows, vec![c("n", "", 7), c("b", "", 8), c("a", "", 9)]);
        assert_eq!(say(&new), ["a2>", "b1>", "n0"]);
        assert_eq!(new[1].pic, 1, "the picture that's here is not fetched again");
    }

    #[test]
    fn the_server_is_asked_when_not_every_clip_is_here() {
        let rows = vec![c("a", "", 0)];
        let mut all = All::default();
        assert!(all.of(&rows, "", "new").is_none());
        all.heard(1, "new", &rows, true);
        assert!(all.of(&rows, "", "new").is_none(), "more of them");
        all.heard(2, "new", &[c("b", "", 1)], false);
        assert!(all.of(&rows, "", "new").is_none(), "a clip whose row went");
        let rows = vec![c("a", "", 0), c("b", "", 1)];
        assert!(all.of(&rows, "", "new").is_some() && all.of(&rows, "", "likes").is_none(), "another order");
        all.forget();
        assert!(all.of(&rows, "", "new").is_none());
    }
}
