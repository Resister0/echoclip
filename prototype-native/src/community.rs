//! "Post to the Community page": a clip with an Echo Cloud link goes on echoclip.link/clips from its cloud menu, where
//! everyone can find it. It's always the person's own click and asks first; a link alone never makes a clip public.
//! The server wants a profile (the name next to the clip) and a yes to "13 or older"; both are asked for when they're
//! missing. A note says once, after the second share link, that this exists. This file decides; the boxes are in copy.rs.

pub mod acts;
pub mod clip;
pub mod clip_draw;
pub mod draw;
pub mod feed;
pub mod mode;
pub mod pages;
pub mod pics;
pub mod play;
pub mod choice;
pub mod post;
pub mod privacy;
pub mod state;

#[derive(Debug, PartialEq)]
pub enum Answer {
    Shown,
    NeedsProfile,
    NeedsAge,
    No(String),
}

/// the id in an Echo Cloud link ("https://echoclip.link/s/ab12cd34" -> "ab12cd34"); None for another cloud's link
pub fn id_of(url: &str) -> Option<&str> {
    let id = url.split_once("/s/")?.1.split(['?', '#', '.', '/']).next()?;
    ((6..=20).contains(&id.len()) && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())).then_some(id)
}

/// what the server's answer asks for next
pub fn read(code: u16, body: &str) -> Answer {
    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    match (v["need"].as_str(), v["error"].as_str()) {
        (Some("profile"), _) => Answer::NeedsProfile,
        (Some("age"), _) => Answer::NeedsAge,
        (_, Some(e)) => Answer::No(e.to_string()),
        _ if code < 300 && v["public"] == true => Answer::Shown,
        _ => Answer::No(format!("Echo Cloud answered {code}")),
    }
}

/// the note about this comes with the second link: the first one has its own notes. (what to keep, show it now)
pub fn hint_step(links_made: u64) -> (u64, bool) {
    ((links_made + 1).min(2), links_made == 1)
}

/// what Post sends. was = the title in the box when it opened: only a changed one goes along, and an empty description never
/// takes away one that was written on the site
pub fn post_body(id: &str, was: &str, title: &str, about: &str) -> serde_json::Value {
    let (title, about) = (title.trim(), about.trim());
    let mut b = serde_json::json!({ "id": id, "public": true });
    if !title.is_empty() && title != was {
        b["title"] = title.into();
    }
    if !about.is_empty() {
        b["about"] = about.into();
    }
    b
}

fn links() -> Option<serde_json::Map<String, serde_json::Value>> {
    let l = crate::LIB.with(|l| l.borrow().clone())?;
    serde_json::from_str(&std::fs::read_to_string(l.thumbs_dir.join("links.json")).ok()?).ok()
}

/// the clip behind a share link: its folder and name inside the clips folder
pub fn rel_by(url: &str) -> Option<String> {
    Some(links()?.iter().find(|(_, e)| e["url"] == url)?.0.replace('\\', "/"))
}

/// the name of the clip behind a share link
pub fn name_of(url: &str) -> Option<String> {
    let rel = rel_by(url)?;
    Some(std::path::Path::new(&rel).file_stem()?.to_string_lossy().to_string())
}

/// the address of this clip's share link, when Echo Cloud made it
pub fn link_of(rel: &str) -> Option<String> {
    let m = links()?;
    let want = rel.replace('\\', "/").to_lowercase();
    let e = m.iter().find(|(k, _)| k.replace('\\', "/").to_lowercase() == want)?.1;
    e["key"].as_str().filter(|k| !k.is_empty())?;
    let url = e["url"].as_str()?;
    id_of(url)?;
    Some(url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_echo_cloud_links_have_an_id() {
        assert_eq!(id_of("https://echoclip.link/s/ab12cd34"), Some("ab12cd34"));
        assert_eq!(id_of("https://echoclip.link/s/ab12cd34.mp4?x=1"), Some("ab12cd34"));
        for no in ["https://drive.google.com/file/d/1AbC/view", "https://echoclip.link/s/", "https://www.dropbox.com/s/Ab12Cd34/x.mp4", ""] {
            assert_eq!(id_of(no), None, "{no}");
        }
    }

    #[test]
    fn the_answer_says_what_comes_next() {
        assert_eq!(read(200, r#"{"ok":true,"public":true}"#), Answer::Shown);
        assert_eq!(read(403, r#"{"error":"Make a profile first","need":"profile"}"#), Answer::NeedsProfile);
        assert_eq!(read(403, r#"{"error":"x","need":"age"}"#), Answer::NeedsAge);
        assert_eq!(read(404, r#"{"error":"That link is gone"}"#), Answer::No("That link is gone".into()));
        assert_eq!(read(502, "<html>"), Answer::No("Echo Cloud answered 502".into()));
        // a clip that didn't go public is never reported as shown
        assert_eq!(read(200, r#"{"ok":true,"public":false}"#), Answer::No("Echo Cloud answered 200".into()));
    }

    #[test]
    fn posting_sends_only_what_was_typed() {
        assert_eq!(post_body("ab12cd34", "Ace", "Ace", " "), serde_json::json!({"id": "ab12cd34", "public": true}));
        assert_eq!(post_body("ab12cd34", "Ace", " The bridge ", "It held\n"), serde_json::json!({"id": "ab12cd34", "public": true, "title": "The bridge", "about": "It held"}));
        assert_eq!(post_body("ab12cd34", "Ace", "", "x"), serde_json::json!({"id": "ab12cd34", "public": true, "about": "x"}));
    }

    #[test]
    fn the_note_comes_once_with_the_second_link() {
        assert_eq!(hint_step(0), (1, false));
        assert_eq!(hint_step(1), (2, true));
        assert_eq!(hint_step(2), (2, false));
    }
}
