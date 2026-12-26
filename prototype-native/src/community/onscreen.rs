//! Brings the pictures of a playing Community clip onto the screen. Handed to Slint as an ordinary picture, each one got a texture of its own on the
//! graphics card: made, filled with nothing, filled with the picture and thrown away, 60 times a second. On a PC with an old NVIDIA card the
//! window stood still for about 0.1 s again and again while a clip played (24 Dec 2026).
//! Now a clip has one texture that stays and only gets new contents, like the player for the clips on the PC.
//! `put` keeps the newest picture, `draw` brings it to the card in the render hook (main.rs), where the window's OpenGL is at hand. Without
//! OpenGL, or with the server switch `off:clip_texture`, it goes the old way. No window here: hover_vid.rs `mod shown` hands the picture over.
use super::clipnote::Shown;
use super::play::{Frame, Made};
use glow::HasContext;
use slint::Image;
use std::cell::{Cell, RefCell};
use std::num::NonZeroU32;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place {
    /// a clip's own page
    Page,
    /// the picture under the mouse in a list
    Card,
}
pub const PLACES: [Place; 2] = [Place::Page, Place::Card];

#[derive(Default)]
struct Slot {
    new: Option<Frame>,
    /// what the texture shows: closing to the tray takes the texture away, and a paused clip makes no new picture
    last: Option<Frame>,
    tex: Option<(glow::NativeTexture, (u32, u32))>,
    /// the clip is closed: its texture goes the next time the window draws
    gone: bool,
    /// the window has the texture to draw. Closing a clip takes it out, and the next clip can be there before the window has drawn once
    up: bool,
}
impl Slot {
    /// the window's OpenGL is gone and the texture with it: the same picture goes into the next one
    fn lost(&mut self) {
        self.new = self.new.take().or_else(|| self.last.clone());
        (self.tex, self.gone, self.up) = (None, false, false);
    }
    /// a picture went into `tex`; true = the window has to be given that texture, false = it has it and only the contents are new
    fn filled(&mut self, b: Frame, tex: glow::NativeTexture, size: (u32, u32)) -> bool {
        let same = self.up && self.tex == Some((tex, size));
        (self.last, self.tex, self.up) = (Some(b), Some((tex, size)), true);
        !same
    }
    fn close(&mut self) {
        (self.new, self.last, self.gone, self.up) = (None, None, self.tex.is_some(), false);
    }
}

thread_local! {
    static SLOTS: RefCell<[Slot; 2]> = RefCell::default();
    /// this window draws without a texture of mine
    static OLD_WAY: Cell<bool> = const { Cell::new(false) };
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
    static DRAWING: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// the newest picture; the one before that wasn't drawn yet is dropped. An answer = the old way: show this one now
pub fn put(p: Place, b: Frame) -> Option<Image> {
    if OLD_WAY.get() || crate::crashmark::off("clip_texture") {
        // the switch can come and go while a clip plays: my texture isn't what the window shows then
        SLOTS.with(|s| s.borrow_mut()[p as usize].up = false);
        return Some(b.image());
    }
    SLOTS.with(|s| {
        let s = &mut s.borrow_mut()[p as usize];
        (s.new, s.gone) = (Some(b), false);
    });
    None
}

/// a new clip starts: the log gets one line about how it plays (clipnote.rs says which ones)
pub fn begins() {
    SHOWN.with(|s| *s.borrow_mut() = Some(Shown::default()));
}
/// what the player's side knows about the clip on its page
pub fn made(m: &Made, playing: bool) {
    let line = SHOWN.with(|s| s.borrow_mut().as_mut().and_then(|x| x.line(m, playing, Instant::now(), super::pcload::now)));
    if let Some(l) = line {
        SHOWN.with(|s| *s.borrow_mut() = None);
        l.iter().for_each(|l| crate::lib_net::log_line(l));
    }
}

/// the clip is closed; true = its texture goes with the next drawing
pub fn clear(p: Place) -> bool {
    if p == Place::Page {
        SHOWN.with(|s| *s.borrow_mut() = None);
    }
    SLOTS.with(|s| {
        let s = &mut s.borrow_mut()[p as usize];
        s.close();
        s.gone
    })
}

/// before the window draws, with its OpenGL context current. `show` puts a picture where the window draws it; without one the
/// picture there has new contents, which Slint can't see by itself
pub fn draw(gl: Option<&glow::Context>, show: impl Fn(Place, Option<Image>)) {
    DRAWING.set(Some(Instant::now()));
    for p in PLACES {
        let (new, gone) = SLOTS.with(|s| {
            let s = &mut s.borrow_mut()[p as usize];
            let gone = if std::mem::take(&mut s.gone) { s.tex.take() } else { None };
            (s.new.take(), gone)
        });
        if let (Some(gl), Some((t, _))) = (gl, gone) {
            // SAFETY: the window's OpenGL context is current in the render hook; the texture was taken out of its slot, so it goes once.
            unsafe { gl.delete_texture(t) };
        }
        let Some(b) = new else { continue };
        let (t0, size) = (Instant::now(), (b.width(), b.height()));
        let old = SLOTS.with(|s| s.borrow()[p as usize].tex);
        let kept = old.filter(|t| t.1 == size).map(|t| t.0);
        // SAFETY: the window's OpenGL context is current in the render hook; `b` holds width x height x 4 bytes; `kept` is a live texture of that size.
        let made = gl.and_then(|gl| unsafe {
            let rest = crate::engine::bare(gl);
            let tex = fill(gl, kept, size, b.as_bytes());
            crate::engine::put_back(gl, rest);
            Some((gl, tex?))
        });
        let Some((gl, tex)) = made else {
            OLD_WAY.set(true);
            crate::lib_net::log_line("community: no texture for the clip - each picture goes the old way");
            show(p, Some(b.image()));
            continue;
        };
        let whole = SLOTS.with(|s| s.borrow_mut()[p as usize].filled(b, tex, size));
        // SAFETY: `tex` is the live texture filled above at this size; it is deleted only after another picture (or none) took its place.
        show(p, whole.then(|| unsafe { slint::BorrowedOpenGLTextureBuilder::new_gl_2d_rgba_texture(tex.0, [size.0, size.1].into()).build() }));
        if let (None, Some((t, _))) = (kept, old) {
            // SAFETY: as above; nothing shows the texture of the old size any more.
            unsafe { gl.delete_texture(t) };
        }
        if p == Place::Page {
            SHOWN.with(|s| if let Some(x) = s.borrow_mut().as_mut() { x.sent(t0.elapsed()) });
        }
    }
}

/// after the window has drawn
pub fn drawn() {
    if let Some(t) = DRAWING.take() {
        SHOWN.with(|s| if let Some(x) = s.borrow_mut().as_mut() { x.drew(t, Instant::now()) });
    }
}

/// the window's OpenGL context goes, and every texture with it
pub fn lost() {
    SLOTS.with(|s| s.borrow_mut().iter_mut().for_each(Slot::lost));
}

/// `px` into `kept`, or into a new texture; None = the card has none to give
// SAFETY: callers run it with the window's OpenGL context current and `px` holding size.0 x size.1 x 4 bytes.
unsafe fn fill(gl: &glow::Context, kept: Option<glow::NativeTexture>, size: (u32, u32), px: &[u8]) -> Option<glow::NativeTexture> {
    let (w, h) = (size.0 as i32, size.1 as i32);
    let before = gl.get_parameter_i32(glow::TEXTURE_BINDING_2D);
    let tex = kept.or_else(|| gl.create_texture().ok())?;
    gl.bind_texture(glow::TEXTURE_2D, Some(tex));
    gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
    if kept.is_none() {
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(px)));
        for (k, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
        }
    } else {
        gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, w, h, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(px)));
    }
    gl.bind_texture(glow::TEXTURE_2D, NonZeroU32::new(before as u32).map(glow::NativeTexture));
    Some(tex)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tex() -> Option<(glow::NativeTexture, (u32, u32))> {
        NonZeroU32::new(5).map(|n| (glow::NativeTexture(n), (64, 36)))
    }

    #[test]
    fn a_paused_clip_is_still_there_after_the_tray() {
        let mut s = Slot { last: Some(Frame::new(64, 36)), tex: tex(), ..Default::default() };
        s.lost();
        assert!(s.new.is_some() && s.tex.is_none() && !s.gone, "its last picture goes into the next texture");
        // one that waited to be drawn is newer
        let mut s = Slot { new: Some(Frame::new(32, 18)), last: Some(Frame::new(64, 36)), tex: tex(), ..Default::default() };
        s.lost();
        assert_eq!(s.new.map(|b| b.width()), Some(32));
    }

    #[test]
    fn the_next_clip_is_shown_also_when_nothing_was_drawn_in_between() {
        let (b, Some((t, size))) = (|| Frame::new(64, 36), tex()) else { panic!() };
        let mut s = Slot::default();
        assert!(s.filled(b(), t, size), "the first picture");
        assert!(!s.filled(b(), t, size), "only new contents");
        // closed, and the next clip's picture is there before the window drew: the texture is still the same one
        s.close();
        (s.new, s.gone) = (Some(b()), false);
        assert!(s.filled(b(), t, size), "the window was told to show nothing");
        s.lost();
        assert!(s.filled(b(), t, size), "a new window");
    }

    #[test]
    fn a_closed_clip_leaves_nothing_behind() {
        let mut s = Slot { new: Some(Frame::new(64, 36)), last: Some(Frame::new(64, 36)), tex: tex(), gone: false, up: true };
        s.close();
        assert!(s.new.is_none() && s.last.is_none() && s.gone, "the texture goes with the next drawing");
        s.lost();
        assert!(s.new.is_none() && s.tex.is_none() && !s.gone, "a texture that went with its window isn't deleted again");
    }
}
