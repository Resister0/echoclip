//! What a person's page does apart from its window (lib_profile.rs, mod page): what a press may ask for, the addresses it fetches, the
//! wall's order, and pictures made ready at the size they're shown.
use crate::pagelook as look;
use serde_json::Value;
use slint::Image;

pub const SITE: &str = "https://echoclip.link";

/// everything a press on the page can ask for
#[derive(Debug, PartialEq, Clone)]
pub enum Act {
    Close,
    Back,
    Web,
    Copy,
    Follow,
    Customise,
    /// name, bio and picture, in Settings
    Edit,
    Block,
    Report,
    Fans,
    FansClose,
    Song,
    More,
    Retry,
    Wall,
    Post(String),
    Clip(String),
    Profile(String),
    Game(String),
    Sort(&'static str),
    Link(String),
}

pub fn parse(what: &str, arg: &str) -> Option<Act> {
    let name = |s: &str| (3..=20).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_');
    Some(match what {
        "close" => Act::Close,
        "back" => Act::Back,
        "web" => Act::Web,
        "copy" => Act::Copy,
        "follow" => Act::Follow,
        "customise" => Act::Customise,
        "edit" => Act::Edit,
        "block" => Act::Block,
        "report" => Act::Report,
        "fans" => Act::Fans,
        "fans-x" => Act::FansClose,
        "song" => Act::Song,
        "more" => Act::More,
        "retry" => Act::Retry,
        "wall" => Act::Wall,
        "post" if !arg.trim().is_empty() => Act::Post(arg.trim().to_string()),
        "clip" if !arg.is_empty() && arg.bytes().all(|c| c.is_ascii_alphanumeric()) => Act::Clip(arg.into()),
        "profile" if name(arg) => Act::Profile(arg.into()),
        "game" => Act::Game(arg.into()),
        "sort" => Act::Sort(["new", "old", "likes", "views"].into_iter().find(|s| *s == arg)?),
        // the web, or a page of Echo's own site; nothing else is ever opened
        "link" if arg.starts_with("https://") => Act::Link(arg.into()),
        "page" if look::site_path(arg) => Act::Link(format!("{SITE}{arg}")),
        _ => return None,
    })
}

/// for the address: a game's name can hold anything
fn enc(s: &str) -> String {
    s.bytes().map(|c| if c.is_ascii_alphanumeric() || b"-_.".contains(&c) { (c as char).to_string() } else { format!("%{c:02X}") }).collect()
}
pub fn clips_path(u: &str, game: &str, sort: &str, page: u32) -> String {
    format!("/app/page?u={u}&v={}&part=clips&g={}&s={sort}&p={page}", look::KNOWS, enc(game))
}

/// a decoded picture on its way to the window's thread
pub enum Px {
    Rgb(slint::SharedPixelBuffer<slint::Rgb8Pixel>),
    Rgba(slint::SharedPixelBuffer<slint::Rgba8Pixel>),
}
impl Px {
    pub fn image(self) -> Image {
        match self {
            Px::Rgb(b) => Image::from_rgb8(b),
            Px::Rgba(b) => Image::from_rgba8(b),
        }
    }
}

/// at the size it's shown, blurred here once instead of on every frame. A picture that would unpack to something huge is refused.
pub fn decode(b: &[u8], most: u32, blur: f32) -> Option<Px> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(b)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(160 << 20);
    r.limits(limits);
    let mut i = r.decode().ok()?;
    if i.width().max(i.height()) > most {
        i = i.thumbnail(most, most);
    }
    if blur > 0.0 {
        i = i.fast_blur(blur * 0.4);
    }
    Some(if i.color().has_alpha() {
        let i = i.to_rgba8();
        Px::Rgba(slint::SharedPixelBuffer::clone_from_slice(i.as_raw(), i.width(), i.height()))
    } else {
        let i = i.to_rgb8();
        Px::Rgb(slint::SharedPixelBuffer::clone_from_slice(i.as_raw(), i.width(), i.height()))
    })
}

/// The server sends the newest first; an answer stands under what it answers, oldest first.
pub fn threads(all: &[Value]) -> Vec<(&Value, bool)> {
    let top = |c: &&Value| c["parent"].as_i64().unwrap_or(0) == 0;
    let mut out = vec![];
    for c in all.iter().filter(top) {
        out.push((c, false));
        out.extend(all.iter().rev().filter(|r| !top(r) && r["parent"] == c["id"]).map(|r| (r, true)));
    }
    out
}

/// A comment's extras: the clip it carries (title, id), and a line under it: its clip is gone, or a moderator took the
/// comment down (the server sends that one to its writer only)
pub fn said(c: &Value) -> (String, String, String) {
    let k = &c["clip"];
    let id = k["id"].as_str().filter(|i| i.len() < 40 && !i.is_empty() && i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')).unwrap_or("");
    let title: String = if id.is_empty() { String::new() } else { k["title"].as_str().unwrap_or("Clip").chars().filter(|c| !c.is_control()).take(120).collect() };
    let note = match c["hidden"].as_str() {
        Some(why) => crate::i18n::tr("Taken down by a moderator: {}. Only you see this.").replace("{}", &why.chars().filter(|c| !c.is_control()).take(200).collect::<String>()),
        None if k["gone"] == true => crate::i18n::tr("The clip that was here isn't public anymore."),
        None => String::new(),
    };
    (title, id.to_string(), note)
}

/// the server's time (seconds) as a time here; one that can't be is 1970, not a crash
pub fn at(v: &Value) -> std::time::SystemTime {
    let s = v.as_u64().filter(|s| *s < 100_000_000_000).unwrap_or(0);
    std::time::UNIX_EPOCH + std::time::Duration::from_secs(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_only_does_known_things() {
        assert_eq!(parse("close", ""), Some(Act::Close));
        assert_eq!(parse("clip", "abc123"), Some(Act::Clip("abc123".into())));
        assert_eq!(parse("profile", "mira_x"), Some(Act::Profile("mira_x".into())));
        assert_eq!(parse("sort", "likes"), Some(Act::Sort("likes")));
        assert_eq!(parse("page", "/pricing"), Some(Act::Link("https://echoclip.link/pricing".into())));
        assert_eq!(parse("link", "https://twitch.tv/x"), Some(Act::Link("https://twitch.tv/x".into())));
        for (w, x) in [("link", "file:///etc/passwd"), ("link", "http://x.y"), ("page", "//x.y"), ("clip", "../x"), ("clip", ""), ("profile", "A B"), ("sort", "size"), ("post", "  "), ("run", "x")] {
            assert_eq!(parse(w, x), None, "{w} {x}");
        }
    }

    #[test]
    fn a_game_s_name_is_safe_in_the_address() {
        assert_eq!(clips_path("mira", "Tom & Jerry: 2?", "new", 3), "/app/page?u=mira&v=1&part=clips&g=Tom%20%26%20Jerry%3A%202%3F&s=new&p=3");
    }

    #[test]
    fn answers_stand_under_what_they_answer() {
        let all: Vec<Value> = serde_json::from_str(r#"[{"id":5,"parent":0},{"id":4,"parent":1},{"id":3,"parent":1},{"id":2,"parent":99},{"id":1,"parent":null}]"#).unwrap();
        assert_eq!(threads(&all).iter().map(|(c, r)| (c["id"].as_i64().unwrap(), *r)).collect::<Vec<_>>(), [(5, false), (1, false), (3, true), (4, true)]);
    }

    #[test]
    fn pictures_come_at_the_size_they_are_shown() {
        let png = |w, h| {
            let mut b = std::io::Cursor::new(vec![]);
            image::RgbImage::from_pixel(w, h, image::Rgb([200, 40, 90])).write_to(&mut b, image::ImageFormat::Png).unwrap();
            b.into_inner()
        };
        let size = |p: Option<Px>| match p {
            Some(Px::Rgb(b)) => (b.width(), b.height()),
            Some(Px::Rgba(b)) => (b.width(), b.height()),
            None => (0, 0),
        };
        assert_eq!(size(decode(&png(1920, 1080), 480, 0.0)), (480, 270));
        assert_eq!(size(decode(&png(100, 50), 480, 8.0)), (100, 50));
        assert_eq!(size(decode(&png(9000, 10), 480, 0.0)), (0, 0));
        assert_eq!(size(decode(b"<html>", 480, 0.0)), (0, 0));
    }

    #[test]
    fn a_comments_extras() {
        let v = |s: &str| serde_json::from_str::<Value>(s).unwrap();
        assert_eq!(said(&v(r#"{"text":"hi"}"#)), Default::default());
        assert_eq!(said(&v(r#"{"text":"","clip":{"id":"ab-12","title":"Ace"}}"#)), ("Ace".into(), "ab-12".into(), String::new()));
        assert!(said(&v(r#"{"clip":{"gone":true}}"#)).2.contains("isn't public"));
        assert!(said(&v(r#"{"text":"x","hidden":"Spam"}"#)).2.contains("Spam"));
        // an id that isn't one never reaches an address
        assert_eq!(said(&v(r#"{"clip":{"id":"../../x","title":"no"}}"#)).1, "");
    }
    #[test]
    fn odd_times_dont_crash() {
        for t in ["null", "-5", "18446744073709551615", "1766361600000", "\"x\""] {
            assert_eq!(at(&serde_json::from_str(t).unwrap()), std::time::UNIX_EPOCH, "{t}");
        }
        assert_eq!(at(&Value::from(1_766_361_600u64)).duration_since(std::time::UNIX_EPOCH).unwrap().as_secs(), 1_766_361_600);
    }
}
