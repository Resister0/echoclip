//! Timeline pictures for pieces from another file (Media, a video dropped on the timeline, a piece pasted from
//! another clip). The strip's pictures are cut from the open clip's sheet (edui.rs build_tiles), so these pieces
//! stayed blank. Each other file gets its own 60-picture sheet (sheets.rs, the same maker and cache as a clip's),
//! cut into small tiles once on a worker; a piece then draws its own file's tiles (editor.slint `pics`).
use slint::{Image, ModelRc, Rgb8Pixel, SharedPixelBuffer, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;

enum State {
    Making,
    Ready(ModelRc<Image>, f32),
    Failed,
}

thread_local! {
    static PICS: RefCell<HashMap<String, State>> = RefCell::new(HashMap::new());
    /// bumped when the editor closes: a sheet that finishes after that is dropped
    static GEN: Cell<u64> = const { Cell::new(0) };
}

/// the 60 pictures of a 10x6 sheet as small images, 144 px tall in the sheet's own shape (the strip is 64 px: sharp
/// up to 225 %). Also used for the open clip's own strip.
pub fn cut(sheet: &image::RgbImage, tw: u32, th: u32) -> Vec<SharedPixelBuffer<Rgb8Pixel>> {
    let (tw, th) = (tw.max(1), th.max(1));
    let (oh, ow) = (144u32, ((144 * tw) as f32 / th as f32).round().max(1.0) as u32);
    let mut tiles = Vec::with_capacity(60);
    for f in 0..60u32 {
        let (x, y) = ((f % 10) * tw, (f / 10) * th);
        if x + tw > sheet.width() || y + th > sheet.height() {
            break;
        }
        let t = image::imageops::crop_imm(sheet, x, y, tw, th).to_image();
        let t = image::imageops::resize(&t, ow, oh, image::imageops::FilterType::Triangle);
        tiles.push(SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(t.as_raw(), ow, oh));
    }
    tiles
}

/// a file's pictures and the length its sheet covers; empty until they're made (asked for here the first time).
/// `dur` = the length the editor knows (0 = ffmpeg reads it).
pub fn pics(src: &str, dur: f64) -> (ModelRc<Image>, f32) {
    let known = PICS.with(|p| match p.borrow().get(src) {
        Some(State::Ready(m, d)) => Some((m.clone(), *d)),
        Some(_) => Some((ModelRc::default(), 0.0)),
        None => None,
    });
    if let Some(r) = known {
        return r;
    }
    PICS.with(|p| p.borrow_mut().insert(src.to_string(), State::Making));
    let gen = GEN.with(|g| g.get());
    let (key, file) = (src.to_string(), PathBuf::from(src));
    std::thread::spawn(move || {
        let d = if dur > 0.0 { dur } else { crate::sheets::probe_dur(&file) };
        let done = crate::sheets::load_any(&file, d);
        let tiles = match done.px {
            Some(px) if d > 0.0 => image::RgbImage::from_raw(px.width(), px.height(), px.as_bytes().to_vec()).map(|s| cut(&s, done.tw, done.th)),
            _ => None,
        };
        let _ = slint::invoke_from_event_loop(move || {
            if GEN.with(|g| g.get()) != gen {
                return;
            }
            let st = match tiles {
                Some(t) if !t.is_empty() => {
                    let imgs: Vec<Image> = t.into_iter().map(Image::from_rgb8).collect();
                    State::Ready(ModelRc::new(VecModel::from(imgs)), d as f32)
                }
                _ => State::Failed,
            };
            PICS.with(|p| p.borrow_mut().insert(key, st));
            crate::UI.with(|u| {
                if let Some(a) = u.borrow().as_ref().and_then(|w| w.upgrade()) {
                    crate::edui::repush(&a);
                }
            });
        });
    });
    (ModelRc::default(), 0.0)
}

/// the editor closed: its pictures go with it
pub fn clear() {
    GEN.with(|g| g.set(g.get() + 1));
    PICS.with(|p| p.borrow_mut().clear());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 15 Dec 2026 report: a video dropped on the timeline had no pictures. Its sheet's 60 frames come out in order
    /// (frame 11 = row 1, column 1) and in the sheet's shape.
    #[test]
    fn a_dropped_videos_sheet_is_cut_in_order() {
        let (tw, th) = (32u32, 18u32);
        let sheet = image::RgbImage::from_fn(tw * 10, th * 6, |x, y| image::Rgb([(x / tw) as u8 * 20, (y / th) as u8 * 40, 0]));
        let t = cut(&sheet, tw, th);
        assert_eq!(t.len(), 60);
        assert_eq!((t[0].width(), t[0].height()), (256, 144));
        let px = |i: usize| { let b = t[i].as_bytes(); (b[0], b[1]) };
        assert_eq!(px(0), (0, 0));
        assert_eq!(px(11), (20, 40));
        assert_eq!(px(59), (180, 200));
    }

    /// a video outside the clips folder gets no .thumbs folder next to it; one inside uses the library's sheet
    #[test]
    fn a_sheet_goes_to_the_clips_thumbs_or_the_cache() {
        let root = std::env::temp_dir().join(format!("echo-srcpics-{}", std::process::id()));
        let clips = root.join("clips");
        std::fs::create_dir_all(clips.join(".thumbs")).unwrap();
        std::fs::create_dir_all(clips.join("CS2")).unwrap();
        std::fs::create_dir_all(root.join("Downloads")).unwrap();
        let inside = crate::sheets::any_sheet_path(&clips.join("CS2").join("Clip 1.mp4"));
        assert_eq!(inside, clips.join(".thumbs").join("Clip 1.scrub.jpg"));
        let outside = crate::sheets::any_sheet_path(&root.join("Downloads").join("film.mp4"));
        assert!(!outside.starts_with(&root), "{}", outside.display());
        assert!(!root.join("Downloads").join(".thumbs").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
