//! How big Echo's watermark is (22 Dec 2026, Settings > Sharing > Watermark) and which one a finished copy or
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

/// The logo from its moving picture `file`, `wh` high and `m` from the corner, over the video [inl] -> [outl]. Its last picture is held for good
/// and the video says when it's over: ffmpeg went on until the logo stood still, so a clip of half a second came out as long as the
/// logo's movement (27 Dec 2026)
pub fn graph(file: &std::path::Path, inl: &str, outl: &str, wh: u32, m: u32) -> String {
    let (file, yuv) = (super::ff_path(file), super::TV_YUV);
    format!("movie='{file}':f=apng,format=rgba,scale=-1:{wh},tpad=stop=-1:stop_mode=clone[wmk{outl}];[{inl}][wmk{outl}]overlay=W-w-{m}:H-h-{m}:format=yuv420:shortest=1,{yuv}[{outl}]")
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

const DRAWN: &str = r"echo logo"; // r: not a text for the translations
const PLAIN: &str = r"no echo logo";

/// What an export or a montage says about itself in the file, so it's still known after a rename
pub fn note(logo: bool) -> [String; 2] {
    ["-metadata".into(), format!("comment={}", if logo { DRAWN } else { PLAIN })]
}

/// The logo is in this clip's picture already. The one place that says so: share links, copies, GIFs, montages and the editor ask here
/// before they draw one, else it stood there twice (a share link of an edit, 30 Dec 2026). A file from before the note, or one that is only
/// in a cloud, goes by its name. Read from the MP4's header: ffprobe took 80 ms, before each share and each copy that lay ready.
pub fn in_picture(clip: &std::path::Path) -> bool {
    match super::mp4box::comment(clip).as_deref() {
        Some(DRAWN) => true,
        Some(PLAIN) => false,
        _ => clip.file_stem().is_some_and(|n| named(&n.to_string_lossy())),
    }
}

/// Second of the clip its preview picture is from. The logo in an edit has moved in after 2.4 s: at 1 s it's an empty box
pub fn still_at(inside: bool, secs: Option<f64>) -> f64 {
    if inside && secs.is_some_and(|s| s > 2.8) { 2.5 } else { 1.0 }
}

/// "x (edit)", "x (edit 2)" and "Montage ..." (cloud/src/clipfacts.js `logoInside` has the same rule for older apps)
fn named(stem: &str) -> bool {
    let n = stem.to_lowercase();
    n.contains("(edit") || n.starts_with("montage ")
}

#[cfg(test)]
mod tests {
    use super::{height, in_picture, named, note, sig_with, still_at, tag};

    #[test]
    fn a_clip_knows_that_the_logo_is_in_it() {
        assert!(named("FiveM 2026-12-29 19-33-30 (edit)") && named("x (Edit 2) (trim)") && named("Montage 2026-12-29"));
        assert!(!named("FiveM 2026-12-29 19-33-30") && !named("x (trim)") && !named("my montage"));
        assert_eq!((still_at(false, Some(30.0)), still_at(true, Some(30.0)), still_at(true, Some(2.0)), still_at(true, None)), (1.0, 2.5, 1.0, 1.0));
        let d = std::env::temp_dir().join(format!("echo-wmnote-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let ff = |a: &[&str], out: &std::path::Path| std::process::Command::new("ffmpeg").args(["-v", "error", "-y"]).args(a).arg(out).status().is_ok_and(|s| s.success());
        let made = |name: &str, logo: Option<bool>| {
            let (f, n) = (d.join(name), logo.map(note));
            let mut a = vec!["-f", "lavfi", "-i", "color=black:s=64x64:r=10:d=1"];
            a.extend(n.iter().flatten().map(String::as_str));
            ff(&a, &f).then_some(f)
        };
        let Some(old) = made("a (edit).mp4", None) else { return eprintln!("no ffmpeg here - skipped") };
        let (renamed, off, plain) = (made("ace.mp4", Some(true)).unwrap(), made("b (edit).mp4", Some(false)).unwrap(), made("c.mp4", None).unwrap());
        let cut = d.join("cut.mp4");
        assert!(ff(&["-i", &renamed.to_string_lossy(), "-c", "copy"], &cut));
        let got = [&old, &renamed, &off, &plain, &cut, &d.join("gone (edit).mp4")].map(|f| in_picture(f));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(got, [true, true, false, false, true, true], "by its name, renamed, exported without, a plain clip, cut, only in a cloud");
    }

    #[test]
    fn the_usual_size_is_what_it_always_was() {
        assert_eq!(height(1080, 100, 20), 81);
        assert_eq!(height(1080, 0, 20), 81, "no setting = the usual size");
        assert_eq!(height(1080, 9999, 20), 81, "only the menu's values");
        assert_eq!((height(1080, 50, 20), height(1080, 150, 20)), (41, 122));
        assert_eq!((height(480, 50, 20), height(360, 50, 20)), (26, 26), "a small copy's logo stays readable");
        assert_eq!((height(270, 50, 20), height(270, 100, 20)), (20, 20), "and never gets bigger than the usual one");
    }

    /// Real ffmpeg (skipped without one): the clip keeps its pictures, the logo waits before it comes
    #[test]
    fn a_clip_shorter_than_the_logos_movement_keeps_its_length() {
        let d = std::env::temp_dir().join(format!("echo-wmark-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let wm = d.join("wm.png");
        std::fs::write(&wm, include_bytes!("../watermark_link.apng")).unwrap();
        // the size of each picture the graph gives, and how bright its brightest dot is on a black video
        let made = |secs: f32| {
            let g = format!("color=black:s=320x240:r=30:d={secs}[v];{};[o]scale=64:48,format=gray", super::graph(&wm, "v", "o", 124, 4));
            std::process::Command::new("ffmpeg").args(["-v", "error", "-filter_complex", &g, "-f", "rawvideo", "-"]).output()
        };
        let (short, long) = (made(0.5), made(3.0));
        let _ = std::fs::remove_dir_all(&d);
        let (Ok(short), Ok(long)) = (short, long) else { return eprintln!("no ffmpeg here - skipped") };
        let bright = |o: &[u8]| o.chunks(64 * 48).map(|p| *p.iter().max().unwrap()).collect::<Vec<u8>>();
        let (short, long) = (bright(&short.stdout), bright(&long.stdout));
        assert_eq!((short.len(), long.len()), (15, 90));
        assert!(long[..22].iter().all(|b| *b < 24), "nothing for 0.75 s: {long:?}");
        assert!(long[72..].iter().all(|b| *b > 180), "then it stands there to the end: {long:?}");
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
