//! The games that drop down under the Game box when a clip is posted: my own games first (the newest played on top), then the
//! ones people post on the Community page. Anything else can still be typed. No window here; pl_actions.rs (mod gamepick) shows it.
use super::feed::Game;

/// rows that fit above the box
pub const MOST: usize = 5;

#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub name: String,
    /// my own folder of that game, "" = one I have no clips of
    pub mine: String,
    /// its icon on the Community page
    pub icon: String,
    /// its clips there
    pub n: u64,
}

/// "SCP: Secret Laboratory" and the folder "SCP Secret Laboratory" are one game
pub(super) fn key(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// `typed` = the words in the box since it was entered, "" = nothing yet: then `now`, the game it has, is left out
pub fn rows(typed: &str, now: &str, mine: &[String], there: &[Game]) -> Vec<Pick> {
    let (q, now) = (key(typed), key(now));
    let mut out: Vec<(String, Pick)> = vec![];
    for m in mine {
        out.push((key(m), Pick { name: m.clone(), mine: m.clone(), icon: String::new(), n: 0 }));
    }
    for g in there {
        let k = key(&g.name);
        match out.iter_mut().find(|x| x.0 == k) {
            // the page's own spelling: the clip lands with the others of that game
            Some((_, p)) => (p.name, p.icon, p.n) = (g.name.clone(), g.icon.clone(), g.n),
            None => out.push((k, Pick { name: g.name.clone(), mine: String::new(), icon: g.icon.clone(), n: g.n })),
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|(k, p)| !k.is_empty() && k.contains(&q) && !(q.is_empty() && *k == now) && p.name != typed.trim() && seen.insert(k.clone()));
    out.truncate(MOST);
    out.into_iter().map(|x| x.1).collect()
}

/// where an arrow key goes from row `on` (-1 = still in the box), round the end
pub fn step(rows: usize, on: i32, down: bool) -> i32 {
    match (rows as i32, on, down) {
        (0, ..) => -1,
        (n, o, true) => (o + 1).rem_euclid(n),
        (n, o, false) if o <= 0 => n - 1,
        (_, o, false) => o - 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn there() -> Vec<Game> {
        ["Minecraft", "SCP: Secret Laboratory", "Rust", "Roblox"].iter().map(|n| Game { name: n.to_string(), n: 3, icon: "/g/a.png".into(), ..Default::default() }).collect()
    }
    fn names(v: Vec<Pick>) -> Vec<String> {
        v.into_iter().map(|p| p.name).collect()
    }

    #[test]
    fn my_own_games_come_first_and_the_one_it_has_is_left_out() {
        let mine = ["Rust".to_string(), "Dota 2".into()];
        assert_eq!(names(rows("", "Rust", &mine, &there())), ["Dota 2", "Minecraft", "SCP: Secret Laboratory", "Roblox"]);
    }

    #[test]
    fn a_game_with_two_spellings_is_one_row_named_like_the_page() {
        let r = rows("scp s", "", &["SCP Secret Laboratory".into()], &there());
        assert_eq!(r, [Pick { name: "SCP: Secret Laboratory".into(), mine: "SCP Secret Laboratory".into(), icon: "/g/a.png".into(), n: 3 }]);
    }

    #[test]
    fn what_is_typed_in_full_needs_no_row_and_other_scripts_are_found() {
        assert!(rows("Rust", "", &[], &there()).is_empty());
        assert_eq!(names(rows("rust", "", &[], &there())), ["Rust"], "another spelling of it does");
        assert_eq!(names(rows("原", "", &["原神".into()], &there())), ["原神"]);
        assert_eq!(rows("", "", &(0..20).map(|i| format!("Game {i}")).collect::<Vec<_>>(), &there()).len(), MOST);
    }

    #[test]
    fn the_arrows_go_round() {
        assert_eq!([step(3, -1, true), step(3, 2, true), step(3, -1, false), step(3, 0, false), step(3, 2, false), step(0, -1, true)], [0, 0, 2, 2, 1, -1]);
    }
}
