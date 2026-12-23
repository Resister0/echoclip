//! A menu that closes fades out in 0.11 s instead of being gone at once. A closed menu isn't drawn any more, so Echo keeps the
//! last picture of the open one (only its own piece of the window, read back after the frame) and fades that over what's there
//! now. The clicks, the keys and the focus are long past the menu by then: nothing waits for the picture.
//! The logic; over.rs asks Slint and OpenGL. Two kinds of menu: Slint's popups (asked before each frame) and menus that are part of a page, which say so with
//! `Closing` (ui/motion.slint). Nothing is read or kept while no menu is open or Animations are off.
use std::time::Instant;

/// a piece of the window in physical px, from the top left: x, y, width, height
pub type Area = (i32, i32, i32, i32);

/// room for a menu's shadow
const ROOM: f32 = 44.0;
/// a video behind an open menu draws 60 frames a second: the picture needs only some of them
pub const EVERY_MS: u128 = 80;
/// so long every frame counts: the menu itself is still fading in
const OPENING_MS: u128 = 400;

/// how long the way out takes. ECHO_FADE_MS = slower, so a test can take a picture on the way
fn out_ms() -> f32 {
    static MS: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *MS.get_or_init(|| std::env::var("ECHO_FADE_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(110.0))
}

/// The open menu's last picture, and the way out of a closed one
#[derive(Default)]
pub struct Kept {
    /// the menu's piece and the window's size at that moment
    at: Option<(Area, (u32, u32))>,
    /// as OpenGL gives it: the lowest row first
    pub rgba: Vec<u8>,
    opened: Option<Instant>,
    read: Option<Instant>,
    out: Option<Instant>,
}

/// what the next frame shows of the closed menu
#[derive(Debug, PartialEq)]
pub enum Next {
    /// nothing to do
    Rest,
    /// a menu came while the one before was on its way out: its picture goes
    Drop,
    /// this picture (RGBA, upright) starts to fade, at this place
    Start(Area, Vec<u8>),
    /// so much of it is left (0 = over)
    Left(f32),
}

impl Kept {
    /// Before a frame: `open` = a menu is open now, `win` = the window's size, `moves` = animations are on
    pub fn before(&mut self, open: bool, win: (u32, u32), moves: bool) -> Next {
        if open {
            return if self.out.take().is_some() { Next::Drop } else { Next::Rest };
        }
        if let Some((r, was)) = self.at.take() {
            let rgba = std::mem::take(&mut self.rgba);
            (self.opened, self.read) = (None, None);
            // in a window of another size the picture belongs nowhere
            if moves && was == win && rgba.len() == bytes(r) {
                self.out = Some(Instant::now());
                return Next::Start(r, upright(&rgba, r.2 as usize));
            }
        }
        let Some(t) = self.out else { return Next::Rest };
        let l = left(t.elapsed().as_secs_f32() * 1000.0);
        if l <= 0.0 {
            self.out = None;
        }
        Next::Left(l)
    }

    /// After a frame with a menu at `r`: does it need a new picture? Then `rgba` has the room for it.
    pub fn wants(&mut self, r: Area, win: (u32, u32)) -> bool {
        let opened = *self.opened.get_or_insert_with(Instant::now);
        let fresh = self.read.is_some_and(|t| t.elapsed().as_millis() < EVERY_MS);
        if self.at == Some((r, win)) && opened.elapsed().as_millis() > OPENING_MS && fresh {
            return false;
        }
        self.rgba.resize(bytes(r), 0);
        self.at = Some((r, win));
        self.read = Some(Instant::now());
        true
    }

    /// no menu to keep a picture of
    pub fn forget(&mut self) {
        self.at = None;
    }
}

fn bytes(r: Area) -> usize {
    (r.2 * r.3 * 4) as usize
}

/// the menu's piece with its shadow, cut at the window's edges
pub fn piece(x: f32, y: f32, w: f32, h: f32, sf: f32, win: (u32, u32)) -> Option<Area> {
    let x0 = (((x - ROOM) * sf).floor() as i32).max(0);
    let y0 = (((y - ROOM) * sf).floor() as i32).max(0);
    let x1 = (((x + w + ROOM) * sf).ceil() as i32).min(win.0 as i32);
    let y1 = (((y + h + ROOM) * sf).ceil() as i32).min(win.1 as i32);
    (w > 1.0 && h > 1.0 && x1 > x0 && y1 > y0).then_some((x0, y0, x1 - x0, y1 - y0))
}

/// how much of the picture is left after `ms`: quick at first, like the menu came
fn left(ms: f32) -> f32 {
    let t = (ms / out_ms()).clamp(0.0, 1.0);
    (1.0 - t) * (1.0 - t)
}

/// OpenGL's rows go from the bottom up; the picture is solid
fn upright(rgba: &[u8], w: usize) -> Vec<u8> {
    rgba.chunks_exact(w.max(1) * 4).rev().flat_map(|r| r.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2], 255])).collect()
}

pub fn crosses(a: Area, b: Area) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_piece_has_the_shadow_and_stays_in_the_window() {
        assert_eq!(piece(100.0, 100.0, 200.0, 50.0, 1.0, (1000, 800)), Some((56, 56, 288, 138)));
        assert_eq!(piece(10.0, 0.0, 200.0, 50.0, 2.0, (300, 90)), Some((0, 0, 300, 90)));
        assert_eq!(piece(10.0, 10.0, 0.0, 50.0, 1.0, (300, 90)), None);
        assert_eq!(piece(500.0, 10.0, 50.0, 50.0, 1.0, (300, 90)), None);
    }

    #[test]
    fn it_fades_in_a_tenth_of_a_second_and_ends() {
        assert_eq!(left(0.0), 1.0);
        assert!(left(55.0) < 0.3 && left(55.0) > 0.2);
        assert_eq!((left(110.0), left(5000.0)), (0.0, 0.0));
    }

    #[test]
    fn the_picture_is_turned_upright_and_solid() {
        // two rows of one pixel, the lower one first
        let p = upright(&[1, 2, 3, 0, 9, 8, 7, 0], 1);
        assert_eq!(p, [9, 8, 7, 255, 1, 2, 3, 255]);
    }

    #[test]
    fn over_the_video_or_next_to_it() {
        assert!(crosses((0, 0, 10, 10), (5, 5, 10, 10)));
        assert!(!crosses((0, 0, 10, 10), (10, 0, 10, 10)));
    }

    const WIN: (u32, u32) = (100, 80);

    #[test]
    fn a_closed_menu_starts_fades_and_ends() {
        let mut k = Kept::default();
        assert_eq!(k.before(false, WIN, true), Next::Rest);
        assert_eq!(k.before(true, WIN, true), Next::Rest);
        assert!(k.wants((1, 2, 3, 4), WIN));
        let Next::Start(r, px) = k.before(false, WIN, true) else { panic!("no start") };
        assert_eq!((r, px.len(), k.rgba.len()), ((1, 2, 3, 4), 48, 0));
        assert!(matches!(k.before(false, WIN, true), Next::Left(l) if l > 0.0));
        std::thread::sleep(std::time::Duration::from_millis(130));
        assert_eq!(k.before(false, WIN, true), Next::Left(0.0));
        assert_eq!(k.before(false, WIN, true), Next::Rest);
    }

    #[test]
    fn no_picture_without_animations_or_in_another_window_size() {
        for (win, moves) in [(WIN, false), ((200, 80), true)] {
            let mut k = Kept::default();
            k.wants((0, 0, 2, 2), WIN);
            assert_eq!(k.before(false, win, moves), Next::Rest);
        }
    }

    #[test]
    fn the_next_menu_takes_the_old_picture_away() {
        let mut k = Kept::default();
        k.wants((0, 0, 2, 2), WIN);
        assert!(matches!(k.before(false, WIN, true), Next::Start(..)));
        assert_eq!(k.before(true, WIN, true), Next::Drop);
        assert_eq!(k.before(true, WIN, true), Next::Rest);
    }

    #[test]
    fn a_video_behind_an_open_menu_doesnt_read_every_frame() {
        let mut k = Kept::default();
        assert!(k.wants((0, 0, 2, 2), WIN) && k.wants((0, 0, 2, 2), WIN), "every frame while it opens");
        k.opened = Instant::now().checked_sub(std::time::Duration::from_secs(1));
        assert!(!k.wants((0, 0, 2, 2), WIN));
        assert!(k.wants((0, 0, 2, 3), WIN), "it grew");
    }
}
