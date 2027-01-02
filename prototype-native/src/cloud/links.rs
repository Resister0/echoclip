//! Whether a clip is shared: the one place that knows. The recorder writes the list (.thumbs/links.json); everything that
//! shows it - the Shared mark on cards, the cloud menu, the views, the posting window, the Community pages - asks here,
//! and `changed` draws all of it again. A link that ends anywhere (Echo, the website, a second PC) only has to leave the
//! list and call `changed`.

use serde_json::{Map, Value};
use std::collections::HashSet;
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    /// the clip's folder and name inside the clips folder
    pub rel: String,
    pub url: String,
    /// made by another cloud: Echo Cloud has nothing behind it
    pub own_cloud: bool,
    /// how many days it was made for, 0 = never ends
    pub days: u32,
}

fn norm(rel: &str) -> String {
    rel.replace('\\', "/").to_lowercase()
}

fn read(thumbs: &Path) -> Map<String, Value> {
    std::fs::read_to_string(thumbs.join("links.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// a link that was made for some days and ran out: the clip isn't shared any more
fn over(e: &Value, now: i64) -> bool {
    e["expires"].as_i64().is_some_and(|t| t > 0 && t <= now)
}
fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn find(m: &Map<String, Value>, want: impl Fn(&str, &Value) -> bool) -> Option<Link> {
    let (rel, e) = m.iter().find(|(k, e)| want(k, e))?;
    Some(Link {
        rel: rel.replace('\\', "/"),
        url: e["url"].as_str().unwrap_or("").into(),
        own_cloud: e["key"].as_str().is_none_or(|k| k.is_empty()),
        days: e["days"].as_u64().unwrap_or(0) as u32,
    })
}

/// every shared clip, for the cards: the library keeps this until the file changes
pub fn rels(thumbs: &Path) -> HashSet<String> {
    let now = now();
    read(thumbs).iter().filter(|(_, e)| !over(e, now)).map(|(k, _)| norm(k)).collect()
}

fn mine() -> Map<String, Value> {
    let now = now();
    let mut m = super::lib().map(|l| read(&l.thumbs_dir)).unwrap_or_default();
    m.retain(|_, e| !over(e, now));
    m
}

/// this clip's link, None = it isn't shared
pub fn of(rel: &str) -> Option<Link> {
    let want = norm(rel);
    find(&mine(), |k, _| norm(k) == want)
}

/// the clip behind a link
pub fn by_url(url: &str) -> Option<Link> {
    find(&mine(), |_, e| e["url"] == url)
}

/// What the share menu offers for the Community page: 0 = nothing (Community is off), 1 = post this clip, 2 = it's there already
pub fn post_row(rel: &str) -> i32 {
    if !crate::community::mode::shows("post") {
        return 0;
    }
    let id = crate::community::link_of(rel).and_then(|u| crate::community::id_of(&u).map(String::from));
    let there = id.is_some_and(|id| crate::community::state::with(|s| s.mine.as_ref().is_some_and(|m| m.posted.contains(&id))));
    if there { 2 } else { 1 }
}

/// Did a link that was made for some days run out since the last look? The file doesn't change then
pub fn ran_out() -> bool {
    thread_local!(static OVER: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });
    let Some(l) = super::lib() else { return false };
    let t = now();
    let n = read(&l.thumbs_dir).values().filter(|e| over(e, t)).count();
    let more = OVER.replace(n) < n;
    if more {
        l.links_again();
    }
    more
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_is_shared_as_long_as_its_link_is_on_the_list() {
        let m: Map<String, Value> = serde_json::from_value(serde_json::json!({
            "CS2\\Ace.mp4": { "url": "https://echoclip.link/s/aaaa1111", "key": "Echo/CS2/Ace.mp4", "days": 30 },
            "CS2/own.mp4": { "url": "https://drive.google.com/x", "key": "" },
        })).unwrap();
        let of = |rel: &str| find(&m, |k, _| norm(k) == norm(rel));
        assert_eq!(of("cs2/ace.mp4"), Some(Link { rel: "CS2/Ace.mp4".into(), url: "https://echoclip.link/s/aaaa1111".into(), own_cloud: false, days: 30 }));
        assert!(of("CS2/own.mp4").is_some_and(|l| l.own_cloud && l.days == 0));
        assert_eq!(of("CS2/other.mp4"), None);
    }

    #[test]
    fn a_link_that_ran_out_is_not_a_share() {
        let e = |t: i64| serde_json::json!({ "url": "https://echoclip.link/s/aaaa1111", "expires": t });
        assert!(over(&e(100), 100) && over(&e(99), 100));
        assert!(!over(&e(101), 100));
        assert!(!over(&e(0), 100), "never ends");
        assert!(!over(&serde_json::json!({ "url": "x" }), 100), "an entry from before it was written down");
    }

    #[test]
    fn nothing_else_reads_the_list_to_ask_whether_a_clip_is_shared() {
        // the still that goes to a share page and the history of Manage space need the raw entries, the others only look
        // whether the file changed; anybody else asks here
        let may = ["cloud/links.rs", "player/pl_actions.rs", "storage/cleanup.rs", "library/bgwork.rs", "library/library.rs", "library/lib_thumbs.rs"];
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut left = vec![src.clone()];
        while let Some(d) = left.pop() {
            for f in std::fs::read_dir(d).unwrap().flatten().map(|f| f.path()) {
                if f.is_dir() {
                    left.push(f);
                } else if f.extension().is_some_and(|x| x == "rs") {
                    let name = f.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
                    let code = std::fs::read_to_string(&f).unwrap();
                    let reads = code.lines().any(|l| !l.trim_start().starts_with("//") && l.contains("\"links.json\""));
                    assert!(!reads || may.contains(&name.as_str()), "{name} reads links.json: ask cloud::links instead");
                }
            }
        }
    }
}
