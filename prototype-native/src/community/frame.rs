//! One picture of a playing Community clip. Each one had new memory of its own, up to 8 MB filled with zeros first, 60 times a second. Now the
//! few that are on their way are used again as soon as the window has let go of them (24 Dec 2026).
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::sync::Arc;

#[derive(Clone)]
pub struct Frame(Arc<Pixels>);
struct Pixels {
    w: u32,
    h: u32,
    data: Vec<u8>,
}

impl Frame {
    pub fn new(w: u32, h: u32) -> Self {
        Self(Arc::new(Pixels { w, h, data: vec![0; w as usize * h as usize * 4] }))
    }
    pub fn width(&self) -> u32 {
        self.0.w
    }
    pub fn height(&self) -> u32 {
        self.0.h
    }
    pub fn as_bytes(&self) -> &[u8] {
        &self.0.data
    }
    /// as an ordinary picture (a copy), where the window has no texture of mine
    pub fn image(&self) -> Image {
        Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(self.as_bytes(), self.width(), self.height()))
    }
}

/// The pictures of one player: one is drawn, one waits, the window has one or two
#[derive(Default)]
pub struct Spare(Vec<Frame>);
const KEPT: usize = 4;

impl Spare {
    /// A picture of this size, filled by `draw` (it still holds an older picture); false = nothing came
    pub fn fill(&mut self, w: u32, h: u32, draw: impl FnOnce(&mut [u8]) -> bool) -> Option<Frame> {
        self.0.retain(|f| (f.width(), f.height()) == (w, h));
        let free = self.0.iter_mut().position(|f| Arc::get_mut(&mut f.0).is_some());
        let mut f = free.map_or_else(|| Frame::new(w, h), |i| self.0.swap_remove(i));
        // nobody else has it: checked above, or it's new
        let ok = Arc::get_mut(&mut f.0).is_some_and(|p| draw(&mut p.data));
        if self.0.len() < KEPT {
            self.0.push(f.clone());
        }
        ok.then_some(f)
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_somebody_still_shows_is_never_drawn_over() {
        let mut s = Spare::default();
        let one = |s: &mut Spare, n: u8| s.fill(2, 2, |b| { b.fill(n); true }).unwrap();
        let a = one(&mut s, 1);
        let b = one(&mut s, 2);
        assert_eq!((a.as_bytes()[0], b.as_bytes()[0]), (1, 2));
        let was = a.as_bytes().as_ptr();
        drop(a);
        let c = one(&mut s, 3);
        assert_eq!(c.as_bytes().as_ptr(), was, "the free one is used again");
        assert_eq!(b.as_bytes(), [2; 16]);
        // all of them held: a new one, and what's kept stays few
        let held: Vec<Frame> = (0..9).map(|n| one(&mut s, 10 + n)).collect();
        assert!(held.iter().enumerate().all(|(n, f)| f.as_bytes()[0] == 10 + n as u8));
        assert!(s.0.len() <= KEPT);
    }

    #[test]
    fn another_size_starts_over_and_a_failed_picture_is_none() {
        let mut s = Spare::default();
        assert!(s.fill(2, 2, |_| false).is_none());
        let f = s.fill(4, 2, |b| b.len() == 32).unwrap();
        assert_eq!((f.width(), f.height(), s.0.len()), (4, 2, 1));
    }
}
