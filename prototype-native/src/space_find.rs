//! What the Storage window lists: the games on its left side with what each one takes, and which clips the picked game and the search leave
//! over. Plain lists in and out, so This PC, Echo Cloud and the clouds that are only looked at all work the same way.
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// the key of clips without a game: no folder can be called this
pub const NO_GAME: &str = "/";

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// the game's folder, NO_GAME = the clips without one
    pub key: String,
    pub size: u64,
    pub n: usize,
}

/// "FiveM/Heists" -> "FiveM", "" -> NO_GAME
pub fn group_of(game: &str) -> String {
    match game.split('/').next() {
        // ".share" and such are folders of Echo's own in a cloud
        Some(g) if !g.is_empty() && !g.starts_with('.') => g.to_string(),
        _ => NO_GAME.to_string(),
    }
}

/// every game with what its clips take, the biggest first
pub fn groups(clips: impl Iterator<Item = (String, u64)>) -> Vec<Group> {
    let mut per: HashMap<String, (u64, usize)> = HashMap::new();
    for (key, size) in clips {
        let g = per.entry(key).or_default();
        g.0 += size;
        g.1 += 1;
    }
    let mut v: Vec<Group> = per.into_iter().map(|(key, (size, n))| Group { key, size, n }).collect();
    v.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.key.cmp(&b.key)));
    v
}

/// what's typed in the search box, as the Library reads it: every word has to be there, in any order
pub struct Search(Vec<String>);

impl Search {
    pub fn new(typed: &str) -> Self {
        Search(typed.to_lowercase().split_whitespace().map(String::from).collect())
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// `text` in lower case
    pub fn finds(&self, text: &str) -> bool {
        self.0.iter().all(|w| text.contains(w.as_str()))
    }
}

/// Which of these clips ("FiveM/x.mp4") aren't on this PC any more? Echo Cloud's list says which ones are, but it can be older than a
/// clip that was just removed here - then the cloud has the only copy, and it must not go as "also on this PC".
pub fn missing_here<'a>(root: &Path, rels: impl Iterator<Item = &'a str>) -> HashSet<String> {
    rels.filter(|r| !root.join(r).is_file()).map(String::from).collect()
}

/// how the box for all of them looks with `on` of `n` clips ticked: 0 = empty, 1 = some, 2 = all
pub fn ticked(on: usize, n: usize) -> i32 {
    match on {
        0 => 0,
        on if on < n => 1,
        _ => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_with_the_biggest_first_and_sub_folders_counted_in() {
        let clips = [("FiveM/Heists", 5), ("Minecraft", 7), ("", 1), ("FiveM", 4), ("", 2)];
        let g = groups(clips.iter().map(|(g, s)| (group_of(g), *s)));
        let got: Vec<(&str, u64, usize)> = g.iter().map(|g| (g.key.as_str(), g.size, g.n)).collect();
        assert_eq!(got, [("FiveM", 9, 2), ("Minecraft", 7, 1), (NO_GAME, 3, 2)]);
        assert!(groups(std::iter::empty()).is_empty());
    }

    #[test]
    fn two_games_of_the_same_size_keep_their_places() {
        for _ in 0..20 {
            let g = groups(["b", "a", "c"].iter().map(|k| (k.to_string(), 5)));
            assert_eq!(g.iter().map(|g| g.key.as_str()).collect::<String>(), "abc");
        }
    }

    #[test]
    fn every_word_has_to_be_there() {
        let text = "last round on inferno counter-strike 2";
        assert!(Search::new("Inferno  LAST").finds(text));
        assert!(!Search::new("inferno mirage").finds(text));
        assert!(Search::new("   ").is_empty() && Search::new("  ").finds(text), "an empty box leaves everything");
    }

    #[test]
    fn a_clip_that_left_this_pc_is_noticed() {
        let root = std::env::temp_dir().join(format!("echo-space-{}", std::process::id()));
        std::fs::create_dir_all(root.join("FiveM")).unwrap();
        std::fs::write(root.join("FiveM/here.mp4"), b"x").unwrap();
        let gone = missing_here(&root, ["FiveM/here.mp4", "FiveM/gone.mp4", "FiveM"].into_iter());
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(gone, HashSet::from(["FiveM/gone.mp4".to_string(), "FiveM".to_string()]), "a folder of that name isn't the clip");
    }

    #[test]
    fn the_box_for_all_of_them() {
        assert_eq!((ticked(0, 0), ticked(0, 3), ticked(2, 3), ticked(3, 3)), (0, 0, 1, 2));
    }
}
