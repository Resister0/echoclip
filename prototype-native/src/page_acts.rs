//! What a person's page does apart from its window (lib_profile.rs, mod page): what a press may ask for, the addresses it fetches, the
//! wall's order, and pictures made ready at the size they're shown.
pub mod flow; // the clips slide when another game or order is picked

use crate::pagelook as look;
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
    /// how loud songs are, 0 to 100; true = the mouse let go, so it's kept
    Volume(u32, bool),
    /// to a place in the song, 0 to 1
    SongTo(f32),
    More,
    Retry,
    Wall,
    /// "@name", copied by a press on it
    At(String),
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
        "at" if arg.strip_prefix('@').is_some_and(name) => Act::At(arg.into()),
        "follow" => Act::Follow,
        "customise" => Act::Customise,
        "edit" => Act::Edit,
        "block" => Act::Block,
        "report" => Act::Report,
        "fans" => Act::Fans,
        "fans-x" => Act::FansClose,
        "song" => Act::Song,
        "vol" | "vol-set" => Act::Volume(arg.parse().ok().filter(|v| *v <= 100)?, what == "vol-set"),
        "song-to" => Act::SongTo(arg.parse().ok().filter(|v| (0.0..=1.0).contains(v))?),
        "more" => Act::More,
        "retry" => Act::Retry,
        "wall" => Act::Wall,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_only_does_known_things() {
        assert_eq!(parse("close", ""), Some(Act::Close));
        assert_eq!(parse("clip", "abc123"), Some(Act::Clip("abc123".into())));
        assert_eq!(parse("profile", "mira_x"), Some(Act::Profile("mira_x".into())));
        assert_eq!((parse("vol", "40"), parse("vol-set", "0")), (Some(Act::Volume(40, false)), Some(Act::Volume(0, true))));
        assert_eq!((parse("vol", "101"), parse("vol", "-1"), parse("vol-set", "")), (None, None, None));
        assert_eq!((parse("at", "@mira_x"), parse("at", "mira_x"), parse("at", "@A B")), (Some(Act::At("@mira_x".into())), None, None));
        assert_eq!(parse("sort", "likes"), Some(Act::Sort("likes")));
        assert_eq!(parse("page", "/pricing"), Some(Act::Link("https://echoclip.link/pricing".into())));
        assert_eq!(parse("link", "https://twitch.tv/x"), Some(Act::Link("https://twitch.tv/x".into())));
        assert_eq!((parse("song-to", "0.5"), parse("song-to", "1.1"), parse("song-to", "NaN")), (Some(Act::SongTo(0.5)), None, None));
        for (w, x) in [("link", "file:///etc/passwd"), ("link", "http://x.y"), ("page", "//x.y"), ("clip", "../x"), ("clip", ""), ("profile", "A B"), ("sort", "size"), ("post", "x"), ("run", "x")] {
            assert_eq!(parse(w, x), None, "{w} {x}");
        }
    }

    #[test]
    fn a_game_s_name_is_safe_in_the_address() {
        assert_eq!(clips_path("mira", "Tom & Jerry: 2?", "new", 3), "/app/page?u=mira&v=1&part=clips&g=Tom%20%26%20Jerry%3A%202%3F&s=new&p=3");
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

}
