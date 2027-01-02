//! The icon of a game Steam installed on this PC, for a folder Echo never saw a game run for: clips brought in from another app, folders made
//! by hand. Steam keeps a small picture of every game in its library; the folder's name says which one.
use std::path::{Path, PathBuf};

/// `"name"		"Lies of P"` in one of Steam's text files
fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|l| {
        let mut p = l.split('"').skip(1).step_by(2);
        (p.next()? == key).then(|| p.next())?
    })
}

/// the installed game called `key` (gamepic::key), by its name or the name of its folder
fn app(libs: &[PathBuf], key: &str) -> Option<u64> {
    let files = libs.iter().filter_map(|l| std::fs::read_dir(l).ok()).flatten().flatten().map(|e| e.path());
    files.filter(|p| p.extension().is_some_and(|x| x == "acf")).find_map(|p| {
        let t = std::fs::read_to_string(p).ok()?;
        ["name", "installdir"].iter().any(|k| value(&t, k).is_some_and(|n| crate::gamepic::key(n) == key)).then(|| value(&t, "appid")?.parse().ok())?
    })
}

/// Steam's picture: librarycache/<id>/<40 letters and digits>.jpg, or <id>_icon.jpg from an older Steam
fn picture(root: &Path, id: u64) -> Option<PathBuf> {
    let at = root.join("appcache").join("librarycache");
    let icon = |p: &PathBuf| p.file_name().and_then(|n| n.to_str()?.strip_suffix(".jpg")).is_some_and(|n| n.len() == 40 && n.bytes().all(|b| b.is_ascii_hexdigit()));
    let old = at.join(format!("{id}_icon.jpg"));
    std::fs::read_dir(at.join(id.to_string())).into_iter().flatten().flatten().map(|e| e.path()).find(icon).or_else(|| old.is_file().then_some(old))
}

/// its icon as a PNG. Reads files: not on the window's thread
pub fn find(key: &str) -> Option<Vec<u8>> {
    find_in(&crate::autoclip::steam_roots(), &crate::autoclip::steam_libs(), key)
}
fn find_in(roots: &[PathBuf], libs: &[PathBuf], key: &str) -> Option<Vec<u8>> {
    if key.is_empty() {
        return None;
    }
    let id = app(libs, key)?;
    let i = image::open(roots.iter().find_map(|r| picture(r, id))?).ok()?;
    let mut png = std::io::Cursor::new(vec![]);
    i.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_finds_the_game_steam_installed() {
        let d = std::env::temp_dir().join(format!("echo-steampic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (lib, cache) = (d.join("steamapps"), d.join("appcache/librarycache"));
        std::fs::create_dir_all(&lib).unwrap();
        let acf = |id: u64, name: &str, dir: &str| std::fs::write(lib.join(format!("appmanifest_{id}.acf")), format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"name\"\t\t\"{name}\"\n\t\"installdir\"\t\t\"{dir}\"\n}}\n")).unwrap();
        acf(1, "Marvel's Spider-Man 2", "Marvels SM2");
        acf(2, "VRChat", "VRChat");
        acf(3, "No picture", "No picture");
        let pic = image::RgbImage::from_pixel(32, 32, image::Rgb([200, 10, 10]));
        std::fs::create_dir_all(cache.join("1")).unwrap();
        pic.save(cache.join("1").join("header.jpg")).unwrap();
        pic.save(cache.join("1").join(format!("{}.jpg", "a1".repeat(20)))).unwrap();
        pic.save(cache.join("2_icon.jpg")).unwrap();
        let (roots, libs) = ([d.clone()], [lib.clone()]);
        let has = |f: &str| find_in(&roots, &libs, &crate::gamepic::key(f)).is_some_and(|b| b.starts_with(b"\x89PNG"));
        assert!(has("Marvels Spider-Man 2") && has("VR Chat") && has("marvels sm2"));
        assert!(!has("Marvels Spider-Man") && !has("No picture") && !has("!!!"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
