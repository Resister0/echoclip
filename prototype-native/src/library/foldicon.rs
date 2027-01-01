//! Which picture a folder of the library has: one somebody picked for it (right-click > Change icon…), else its game's.
//! Whatever shows a folder asks here. A folder that is renamed, merged or deleted says so to `moved` and `gone`, and its picture goes along.
//! Picked pictures stay on this PC, in icons/own: the account and the website only ever get a game's icon (`local`), and a picture of one's own
//! doesn't make a folder a game.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// pictures that can be picked
pub const KINDS: &[&str] = &["png", "jpg", "jpeg", "webp", "ico"];
/// sharp at 20 points on every screen, small enough to load at once
const SIZE: u32 = 128;

/// icons/own: the pictures, and list.json (folder -> its file)
struct Own {
    dir: PathBuf,
    list: BTreeMap<String, String>,
}

/// "FiveM/Heists" lies in "fivem": what comes after it, "" for the folder itself
fn under<'a>(folder: &'a str, of: &str) -> Option<&'a str> {
    let head = folder.get(..of.len())?;
    let rest = &folder[of.len()..];
    (head.to_lowercase() == of.to_lowercase() && (rest.is_empty() || rest.starts_with('/'))).then(|| rest.trim_start_matches('/'))
}

impl Own {
    fn open(dir: PathBuf) -> Own {
        let list = std::fs::read(dir.join("list.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Own { dir, list }
    }
    fn save(&self) -> Result<(), String> {
        let tmp = self.dir.join("list.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&self.list).unwrap_or_default()).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, self.dir.join("list.json")).map_err(|e| e.to_string())
    }
    fn key(&self, folder: &str) -> Option<String> {
        self.list.keys().find(|k| k.to_lowercase() == folder.to_lowercase()).cloned()
    }
    fn file(&self, folder: &str) -> Option<PathBuf> {
        self.list.get(&self.key(folder)?).map(|f| self.dir.join(f))
    }
    fn drop_key(&mut self, key: &str) {
        if let Some(f) = self.list.remove(key) {
            let _ = std::fs::remove_file(self.dir.join(f));
        }
    }
    /// a new file name each time: what is on screen was loaded by its name
    fn set(&mut self, folder: &str, png: &[u8]) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let name = format!("{:x}.png", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos());
        std::fs::write(self.dir.join(&name), png).map_err(|e| e.to_string())?;
        if let Some(k) = self.key(folder) {
            self.drop_key(&k);
        }
        self.list.insert(folder.to_string(), name);
        self.save()
    }
    /// `merged`: `to` was there before and keeps what it shows ("Memes" put into "Valorant" doesn't change Valorant). A sub-folder brings its
    /// picture along unless there is one at the new place
    fn moved(&mut self, from: &str, to: &str, merged: bool) -> bool {
        let old: Vec<String> = self.list.keys().filter(|k| under(k, from).is_some()).cloned().collect();
        for k in &old {
            let rest = under(k, from).unwrap_or_default();
            let new = [to, rest].iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join("/");
            let there = self.key(&new).filter(|n| !old.contains(n));
            if let Some(n) = there.as_ref().filter(|_| !merged) {
                // no folder had the new name, so this is left from one whose last clip was deleted
                self.drop_key(n);
            }
            if merged && (rest.is_empty() || there.is_some()) {
                self.drop_key(k);
            } else if let Some(f) = self.list.remove(k) {
                self.list.insert(new, f);
            }
        }
        !old.is_empty()
    }
    fn gone(&mut self, folder: &str) -> bool {
        let old: Vec<String> = self.list.keys().filter(|k| under(k, folder).is_some()).cloned().collect();
        old.iter().for_each(|k| self.drop_key(k));
        !old.is_empty()
    }
}

fn icons() -> PathBuf {
    crate::settings::path().parent().map(|p| p.join("icons")).unwrap_or_default()
}

fn own<T>(f: impl FnOnce(&mut Own) -> T) -> T {
    static OWN: Mutex<Option<Own>> = Mutex::new(None);
    f(OWN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(|| Own::open(icons().join("own"))))
}
fn kept(changed: bool, o: &Own) {
    if let Err(e) = if changed { o.save() } else { Ok(()) } {
        echo_core::recorder::log_line(&format!("folder icons: the list wasn't saved: {e}"));
    }
}

/// the picture somebody picked for this folder
pub fn file(folder: &str) -> Option<PathBuf> {
    own(|o| o.file(folder))
}
/// takes a picture for a folder. Reads and shrinks it: not on the window's thread
pub fn set(folder: &str, picture: &Path) -> Result<(), String> {
    let png = small(picture).ok_or("That picture can't be read")?;
    own(|o| o.set(folder, &png))
}
/// takes a folder's own picture away: its game's comes back
pub fn clear(folder: &str) {
    own(|o| {
        let had = o.key(folder).map(|k| o.drop_key(&k)).is_some();
        kept(had, o)
    })
}
/// a folder was renamed or moved, or `merged` into another one ("" = the main folder)
pub fn moved(from: &str, to: &str, merged: bool) {
    own(|o| {
        let had = o.moved(from, to, merged);
        kept(had, o)
    })
}
/// a folder was deleted
pub fn gone(folder: &str) {
    own(|o| {
        let had = o.gone(folder);
        kept(had, o)
    })
}

/// A square PNG. A picture with see-through parts is kept whole, any other one is cut to its middle: a wide photo would be a thin line.
fn small(picture: &Path) -> Option<Vec<u8>> {
    use image::{imageops::FilterType, DynamicImage, GenericImageView, ImageDecoder, ImageReader};
    let mut from = ImageReader::open(picture).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    // the whole picture is in memory for a moment, next to a game: a photo of 108 megapixels is let in, a poster isn't
    if from.total_bytes() > 400 << 20 {
        return None;
    }
    let turned = from.orientation().ok(); // photos from a phone
    let mut i = DynamicImage::from_decoder(from).ok()?;
    if let Some(t) = turned {
        i.apply_orientation(t);
    }
    let i = if i.width().max(i.height()) > 2048 { i.thumbnail(2048, 2048) } else { i };
    let i = DynamicImage::ImageRgba8(i.to_rgba8());
    let clear = i.pixels().any(|(_, _, p)| p.0[3] < 250);
    let side = if clear { i.width().max(i.height()) } else { i.width().min(i.height()) };
    let mut square = image::RgbaImage::new(side, side);
    let mid = |n: u32| (i64::from(side) - i64::from(n)) / 2;
    image::imageops::replace(&mut square, &i, mid(i.width()), mid(i.height()));
    let square = DynamicImage::ImageRgba8(square);
    let square = if side > SIZE { square.resize_exact(SIZE, SIZE, FilterType::Lanczos3) } else { square };
    let mut png = std::io::Cursor::new(vec![]);
    square.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

/// This PC's icons of a folder's game: <its name>.png, then those of games whose new clips go to this folder (settings.json folder_alias)
pub fn exact(folder: &str, alias: &BTreeMap<String, String>) -> Vec<PathBuf> {
    let safe = |s: &str| s.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' }).collect::<String>();
    let mut names = vec![folder.to_string()];
    names.extend(alias.iter().filter(|(_, v)| v.eq_ignore_ascii_case(folder)).map(|(k, _)| k.clone()));
    names.into_iter().map(|n| icons().join(format!("{}.png", safe(&n)))).collect()
}
/// the names among `seen` that are this folder's game written another way: a folder made by hand is called "VR Chat", the game "VRChat"
fn alike<'a>(folder: &str, seen: impl Iterator<Item = &'a String>) -> Vec<String> {
    if !folder.chars().any(char::is_alphanumeric) {
        return vec![];
    }
    seen.filter(|g| *g != folder && echo_core::recorder::same_game(g, folder)).cloned().collect()
}
fn seen_alike(folder: &str) -> Vec<PathBuf> {
    let seen = crate::library::json_cached(&crate::settings::path().with_file_name("games.json"));
    let names = seen.as_ref().and_then(|v| v.as_object()).map(|m| alike(folder, m.keys())).unwrap_or_default();
    names.iter().flat_map(|n| exact(n, &BTreeMap::new())).collect()
}
/// where else a game's icon can be, the best first: a game seen here under a name written another way, the account's (game_sync), the website's or Steam's (gamepic)
pub fn others(folder: &str) -> Vec<PathBuf> {
    seen_alike(folder).into_iter().chain([crate::game_sync::icon_file(folder), crate::gamepic::icon_file(folder)]).collect()
}
/// this PC's icon of the folder's game (the one Echo sends to the account)
pub fn local(folder: &str, alias: &BTreeMap<String, String>) -> Option<PathBuf> {
    exact(folder, alias).into_iter().chain(seen_alike(folder)).find(|p| p.is_file())
}
/// the icon of the folder's game, wherever it is from
pub fn of_game(folder: &str) -> Option<PathBuf> {
    exact(folder, &crate::library::folder_alias()).into_iter().chain(others(folder)).find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);
    impl Tmp {
        fn new(n: &str) -> Tmp {
            let d = std::env::temp_dir().join(format!("echo-foldicon-{n}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Tmp(d)
        }
        fn pictures(&self) -> usize {
            std::fs::read_dir(self.0.join("own")).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "png")).count()
        }
        fn open(&self) -> Own {
            Own::open(self.0.join("own"))
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn read(o: &Own, folder: &str) -> Option<Vec<u8>> {
        o.file(folder).and_then(|p| std::fs::read(p).ok())
    }

    #[test]
    fn a_folder_keeps_its_picture_through_a_rename_and_a_restart() {
        let t = Tmp::new("rename");
        let mut o = t.open();
        for (f, p) in [("Lies of P", "a"), ("Memes", "b"), ("Memes/Best", "c"), ("Memes 2", "d")] {
            o.set(f, p.as_bytes()).unwrap();
        }
        assert!(o.moved("memes", "Funny", false) && !o.moved("Nothing", "X", false));
        o.save().unwrap();
        let mut o = t.open();
        assert_eq!((read(&o, "funny"), read(&o, "Funny/Best"), read(&o, "Memes")), (Some(b"b".to_vec()), Some(b"c".to_vec()), None));
        assert_eq!((read(&o, "Memes 2"), read(&o, "Lies of P")), (Some(b"d".to_vec()), Some(b"a".to_vec())), "another folder's name only starts the same");
        // the picture of a folder that is gone doesn't win over the one that comes
        assert!(o.moved("Lies of P", "Memes 2", false) && read(&o, "Memes 2").as_deref() == Some(b"a") && t.pictures() == 3);
        // only other capitals
        assert!(o.moved("Funny", "FUNNY", false) && read(&o, "Funny").is_some() && t.pictures() == 3);
    }

    #[test]
    fn a_merge_leaves_the_other_folder_as_it_is_and_no_files_behind() {
        let t = Tmp::new("merge");
        let mut o = t.open();
        for (f, p) in [("A", "a"), ("A/x", "ax"), ("A/y", "ay"), ("B", "b"), ("B/x", "bx")] {
            o.set(f, p.as_bytes()).unwrap();
        }
        o.moved("A", "B", true);
        assert_eq!((read(&o, "B"), read(&o, "B/x"), read(&o, "B/y")), (Some(b"b".to_vec()), Some(b"bx".to_vec()), Some(b"ay".to_vec())));
        assert_eq!(t.pictures(), 3);
        // one that shows its game's icon goes on showing it
        o.set("Memes", b"m").unwrap();
        o.moved("Memes", "Valorant", true);
        assert_eq!((read(&o, "Valorant"), t.pictures()), (None, 3));
        // into the main folder: its sub-folders become top folders, it has none itself
        o.moved("B", "", true);
        assert_eq!((read(&o, "x"), read(&o, "y"), o.list.len(), t.pictures()), (Some(b"bx".to_vec()), Some(b"ay".to_vec()), 2, 2));
        assert!(o.gone("X") && !o.gone("X") && t.pictures() == 1);
        // another picture for the same folder takes the old one away
        o.set("Y", b"new").unwrap();
        assert_eq!((read(&o, "y"), t.pictures()), (Some(b"new".to_vec()), 1));
    }

    #[test]
    fn a_picture_becomes_a_small_square() {
        let t = Tmp::new("small");
        let at = |n: &str| t.0.join(n);
        let back = |p: &Path| image::load_from_memory(&small(p).unwrap()).unwrap().to_rgba8();
        // a wide photo: its middle
        let mut wide = image::RgbImage::from_pixel(600, 200, image::Rgb([255, 0, 0]));
        (200..400).for_each(|x| (0..200).for_each(|y| wide.put_pixel(x, y, image::Rgb([0, 0, 255]))));
        wide.save(at("wide.png")).unwrap();
        let i = back(&at("wide.png"));
        assert_eq!((i.dimensions(), i.get_pixel(64, 64).0, i.get_pixel(3, 64).0), ((128, 128), [0, 0, 255, 255], [0, 0, 255, 255]));
        // a wide logo with nothing around it: whole
        let mut logo = image::RgbaImage::new(400, 200);
        (0..400).for_each(|x| (50..150).for_each(|y| logo.put_pixel(x, y, image::Rgba([0, 255, 0, 255]))));
        logo.save(at("logo.webp")).unwrap();
        let i = back(&at("logo.webp"));
        assert_eq!((i.dimensions(), i.get_pixel(2, 64).0, i.get_pixel(64, 5).0[3]), ((128, 128), [0, 255, 0, 255], 0));
        // a big one, and a long banner that would need a square of its long side
        image::RgbaImage::from_pixel(9000, 60, image::Rgba([1, 2, 3, 120])).save(at("banner.png")).unwrap();
        assert_eq!(back(&at("banner.png")).dimensions(), (128, 128));
        // an icon file; a small one stays as it is
        image::RgbaImage::from_pixel(32, 32, image::Rgba([9, 8, 7, 255])).save(at("i.ico")).unwrap();
        assert_eq!(back(&at("i.ico")).dimensions(), (32, 32));
        // the ending says nothing: what is in the file counts
        std::fs::copy(at("wide.png"), at("wide.jpg")).unwrap();
        assert!(small(&at("wide.jpg")).is_some());
        std::fs::write(at("no.png"), b"text").unwrap();
        assert!(small(&at("no.png")).is_none() && small(&at("missing.png")).is_none());
    }

    #[test]
    fn a_folder_made_by_hand_finds_its_game() {
        let seen = ["VRChat", "VR Chat", "Valorant", "???"].map(String::from);
        assert_eq!(alike("VR Chat", seen.iter()), ["VRChat"]);
        assert_eq!(alike("Valorant", seen.iter()), Vec::<String>::new());
        assert_eq!(alike("!!!", seen.iter()), Vec::<String>::new());
    }
}
