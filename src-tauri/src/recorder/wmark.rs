//! How big Echo's watermark is (22 Dec 2026, Settings > Clips & Storage > Watermark size) and which one a finished copy or
//! link has. `watermark_graph` (recorder.rs) draws it into exports, copies, montages and GIFs; share pages lay it over the
//! video in the same size (cloud/site/player.js), and the preview picture gets it from `share_preview`.

/// the sizes in the menu, in per cent of the usual one
pub const SIZES: [u32; 5] = [50, 75, 100, 125, 150];

/// anything that isn't in the menu (an older or hand-written settings file) = the usual size
pub fn size(pct: u32) -> u32 {
    if SIZES.contains(&pct) { pct } else { 100 }
}

/// under this many pixels the web address in the logo can't be read any more
const READABLE: u32 = 26;

/// The logo's height in a picture `h` pixels high: 7.5 % of it at 100, never under `least`. A smaller size stops at
/// READABLE, or at the usual size where that is lower still.
pub fn height(h: u32, pct: u32, least: u32) -> u32 {
    let at = |p: u32| (h as f64 * 0.075 * p as f64 / 100.0).round() as u32;
    at(size(pct)).max(at(100).min(READABLE)).max(least)
}

/// Style and size as one word for a link or a copy, so either one changing makes it again. The usual size is the plain
/// style: links made before the size existed stay good.
pub fn tag(style: &str, pct: u32) -> String {
    let style = match style { "off" => return "off".into(), "echo" => "echo", _ => "link" };
    if size(pct) == 100 { style.into() } else { format!("{style}@{}", size(pct)) }
}

/// A cached copy's signature with its watermark. The default one adds nothing, so those copies aren't made again.
pub fn sig_with(sig: String, tag: &str) -> String {
    if tag == "link" { sig } else { format!("{sig}|w{tag}") }
}

#[cfg(test)]
mod tests {
    use super::{height, sig_with, tag};

    #[test]
    fn the_usual_size_is_what_it_always_was() {
        assert_eq!(height(1080, 100, 20), 81);
        assert_eq!(height(1080, 0, 20), 81, "no setting = the usual size");
        assert_eq!(height(1080, 9999, 20), 81, "only the menu's values");
        assert_eq!((height(1080, 50, 20), height(1080, 150, 20)), (41, 122));
        assert_eq!((height(480, 50, 20), height(360, 50, 20)), (26, 26), "a small copy's logo stays readable");
        assert_eq!((height(270, 50, 20), height(270, 100, 20)), (20, 20), "and never gets bigger than the usual one");
    }

    #[test]
    fn a_link_is_made_again_when_style_or_size_changes() {
        assert_eq!((tag("link", 100).as_str(), tag("kimbo", 0).as_str(), tag("echo", 100).as_str()), ("link", "link", "echo"));
        assert_eq!((tag("link", 150).as_str(), tag("echo", 50).as_str()), ("link@150", "echo@50"));
        assert_eq!(tag("off", 150), "off", "no logo has no size");
    }

    #[test]
    fn a_copy_with_the_logo_isnt_handed_out_after_switching_it_off() {
        let s = |t: &str| sig_with("clip-1".into(), t);
        assert_eq!(s("link"), "clip-1", "copies made before stay good");
        assert_ne!(s("off"), s("link"));
        assert_ne!(s("link@150"), s("link"));
    }
}
