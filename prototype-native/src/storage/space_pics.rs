//! The pictures in the Storage window: only for the rows in sight and a few around them, and the ones far away are let go again. A picture for
//! each of 5,000 clips would be about 215 MB (24 Dec 2026). One place for both lists: This PC (Echo's .thumbs) and Echo Cloud (the same file if
//! the clip is here, else fetched once like Echo's cloud_thumb).
use slint::{Rgb8Pixel, SharedPixelBuffer};
use std::path::Path;

/// rows above and below the ones in sight that get theirs too
const MORE: usize = 6;
/// further away than this = the picture is let go
const FAR: usize = 150;

/// the rows that should have a picture, of `all`
pub fn wanted((first, n): (usize, usize), all: usize) -> std::ops::Range<usize> {
    first.saturating_sub(MORE).min(all)..(first + n + MORE).min(all)
}
pub fn far(i: usize, (first, n): (usize, usize)) -> bool {
    i + FAR < first || i > first + n + FAR
}

/// a picture as small as the row shows it
pub fn small(file: &Path) -> Option<SharedPixelBuffer<Rgb8Pixel>> {
    let img = image::open(file).ok()?.thumbnail(160, 90).to_rgb8();
    Some(SharedPixelBuffer::clone_from_slice(img.as_raw(), img.width(), img.height()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_rows_in_sight_get_pictures() {
        assert_eq!(wanted((0, 10), 5000), 0..16);
        assert_eq!(wanted((400, 10), 5000), 394..416);
        assert_eq!(wanted((4995, 10), 5000), 4989..5000);
        assert!(wanted((400, 10), 3).is_empty(), "a shorter list came while it was scrolled down");
        assert!(wanted((0, 0), 0).is_empty());
    }

    #[test]
    fn pictures_far_away_go() {
        assert!(!far(0, (100, 10)) && far(0, (151, 10)));
        assert!(!far(260, (100, 10)) && far(261, (100, 10)));
    }
}
