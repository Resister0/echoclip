//! Which of Slint's drawing engines draws Echo. Every build has femtovg (OpenGL). A build with `--features skia` has Skia next to
//! it, for sharper text on screens with few pixels a letter. Skia only over OpenGL: the player hands mpv's
//! picture over as an OpenGL texture, and Slint's own first choice for Skia is another graphics system there.
//! ECHO_RENDERER=femtovg / skia picks one for a comparison.
//! The sharper letters are Skia's colour smoothing (ClearType), which Slint doesn't use by itself: ci/skia-letters.patch.

use glow::HasContext;

const FEMTOVG: &str = "femtovg";
const SKIA: &str = "skia-opengl";

/// `asked` = ECHO_RENDERER, `built` = Skia is in this build, `off` = switched off on the server, or Skia didn't
/// start on this PC (engback.rs). None = as Slint decides,
/// which is what every build without Skia always did
fn pick(asked: Option<&str>, built: bool, off: bool) -> Option<&'static str> {
    match (built, asked) {
        (false, _) => None,
        (true, Some("femtovg")) => Some(FEMTOVG),
        (true, Some("skia")) => Some(SKIA),
        (true, _) => Some(if off { FEMTOVG } else { SKIA }),
    }
}

fn name() -> Option<&'static str> {
    let asked = std::env::var("ECHO_RENDERER").ok();
    pick(asked.as_deref(), cfg!(feature = "skia"), crate::crashmark::off("skia") || !crate::engback::may_try())
}

/// Letters smoothed in colour? Only when the system does it for every other program too (red first): on a screen
/// that is turned or has its colours in another order they'd get coloured edges. ECHO_LETTERS=colour / grey for a comparison.
/// `system` = what this PC's own setting says (Windows: ClearType, Linux: fontconfig), None = it doesn't say
fn coloured(asked: Option<&str>, system: Option<bool>) -> bool {
    match asked {
        Some("colour") => true,
        Some("grey") => false,
        _ => system.unwrap_or(false),
    }
}

#[cfg(windows)]
fn system_letters() -> Option<bool> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, FE_FONTSMOOTHINGORIENTATIONRGB, SPI_GETCLEARTYPE, SPI_GETFONTSMOOTHING, SPI_GETFONTSMOOTHINGORIENTATION};
    let ask = |what: u32| {
        let mut v = 0u32;
        // SAFETY: each of these three writes one 4-byte value into v, which outlives the call.
        let ok = unsafe { SystemParametersInfoW(what, 0, (&mut v as *mut u32).cast(), 0) };
        (ok != 0).then_some(v)
    };
    Some(ask(SPI_GETFONTSMOOTHING)? != 0 && ask(SPI_GETCLEARTYPE)? != 0 && ask(SPI_GETFONTSMOOTHINGORIENTATION)? == FE_FONTSMOOTHINGORIENTATIONRGB)
}
/// Linux: what the desktop's font settings hand to every program through fontconfig. A PC without fc-match, or one that takes longer
/// than half a second for it, gets grey letters: Echo's start doesn't wait for this
#[cfg(not(windows))]
fn system_letters() -> Option<bool> {
    use std::process::{Command, Stdio};
    let mut c = Command::new("fc-match").args(["-f", "%{antialias} %{rgba}", "sans"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    for _ in 0..50 {
        if c.try_wait().ok()?.is_some() {
            let mut said = String::new();
            std::io::Read::read_to_string(&mut c.stdout.take()?, &mut said).ok()?;
            return red_first(&said);
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let _ = c.kill();
    let _ = c.wait();
    None
}

/// fontconfig's answer, "True 1": are letters smoothed at all, and the order of the colours on the screen (0 = not known, 1 = red first,
/// 2 = blue first, 3 and 4 = one above the other, 5 = no colours)
#[cfg(not(windows))]
fn red_first(said: &str) -> Option<bool> {
    let (smooth, order) = said.trim().split_once(' ')?;
    Some(smooth == "True" && order == "1")
}

/// first thing in main(), before a window or another thread is there: which engine, and how it draws letters
pub fn choose() -> Option<&'static str> {
    let n = name();
    if skia() {
        let asked = std::env::var("ECHO_LETTERS").ok();
        std::env::set_var("ECHO_COLOURED_LETTERS", if coloured(asked.as_deref(), system_letters()) { "1" } else { "0" });
    }
    n
}

/// is Skia drawing this window? (asked once: neither the switch nor the variable moves a window that is already open)
pub fn skia() -> bool {
    static S: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *S.get_or_init(|| name() == Some(SKIA))
}

/// how many texture places mpv may use for one picture (its planes, the scaler's tables, dither)
const UNITS: u32 = 16;

/// What Skia remembers of OpenGL's settings beyond the ones main.rs `keep_gl_state` puts back. femtovg sets these again before
/// it draws; Skia trusts that nobody touched them, so after mpv it would mix colours wrongly, draw with mpv's textures or cut a
/// part of the window to the video's rectangle.
pub struct Rest {
    blend: [i32; 6],
    clear: [f32; 4],
    scissor: [i32; 4],
    mask: [i32; 4],
    unpack: [i32; 2],
    unpack_buf: i32,
    units: Vec<(i32, i32)>,
}

const BLEND: [u32; 6] = [
    glow::BLEND_SRC_RGB, glow::BLEND_DST_RGB, glow::BLEND_SRC_ALPHA, glow::BLEND_DST_ALPHA, glow::BLEND_EQUATION_RGB, glow::BLEND_EQUATION_ALPHA,
];
const UNPACK: [u32; 2] = [glow::UNPACK_ALIGNMENT, glow::UNPACK_ROW_LENGTH];

/// sampler objects and pixel buffers came with OpenGL 3.3 and OpenGL ES 3.0; an old graphics card gets a smaller context
fn modern(major: u32, minor: u32, es: bool) -> bool {
    if es { major >= 3 } else { (major, minor) >= (3, 3) }
}
fn has_samplers(gl: &glow::Context) -> bool {
    let v = gl.version();
    modern(v.major, v.minor, v.is_embedded)
}

/// None = femtovg draws, nothing more to keep
unsafe fn keep(gl: &glow::Context) -> Option<Rest> { // SAFETY: called with Slint's OpenGL context current; it only reads settings and leaves the active texture as it was.
    if !skia() {
        return None;
    }
    let new = has_samplers(gl);
    let active = gl.get_parameter_i32(glow::ACTIVE_TEXTURE);
    let units = (0..UNITS)
        .map(|u| {
            gl.active_texture(glow::TEXTURE0 + u);
            (gl.get_parameter_i32(glow::TEXTURE_BINDING_2D), if new { gl.get_parameter_i32(glow::SAMPLER_BINDING) } else { 0 })
        })
        .collect();
    gl.active_texture(active as u32);
    let mut clear = [0f32; 4];
    gl.get_parameter_f32_slice(glow::COLOR_CLEAR_VALUE, &mut clear);
    let (mut scissor, mut mask) = ([0i32; 4], [1i32; 4]);
    gl.get_parameter_i32_slice(glow::SCISSOR_BOX, &mut scissor);
    gl.get_parameter_i32_slice(glow::COLOR_WRITEMASK, &mut mask);
    Some(Rest {
        blend: BLEND.map(|p| gl.get_parameter_i32(p)),
        clear,
        scissor,
        mask,
        unpack: UNPACK.map(|p| if new || p == glow::UNPACK_ALIGNMENT { gl.get_parameter_i32(p) } else { 0 }),
        unpack_buf: if new { gl.get_parameter_i32(glow::PIXEL_UNPACK_BUFFER_BINDING) } else { 0 },
        units,
    })
}

/// before mpv draws: keeps Skia's settings and takes off what is in mpv's way, which expects OpenGL as it is at the start. A
/// sampler Skia left in a texture place would win over the smoothing mpv sets on its own textures.
pub unsafe fn bare(gl: &glow::Context) -> Option<Rest> { // SAFETY: the same context as in `keep`; taking something off a place is always allowed.
    let r = keep(gl);
    if r.is_some() && has_samplers(gl) {
        for u in 0..UNITS {
            gl.bind_sampler(u, None);
        }
        gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, None);
        gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
    }
    r
}

/// mpv's start, in Slint's render hook: it makes textures too, but has to see the context as Slint leaves it
pub fn around<R>(gl: Option<&glow::Context>, f: impl FnOnce() -> R) -> R {
    // SAFETY: gl is only there inside the render hook, where Slint's OpenGL context is current.
    let rest = gl.and_then(|g| unsafe { keep(g) });
    let r = f();
    if let Some(g) = gl {
        // SAFETY: as above, and f leaves the same context current.
        unsafe { put_back(g, rest) };
    }
    r
}

/// the framebuffer in use becomes black. The colour is put back: Skia takes its own for still set, and the next time the window
/// is cleared it would be black
pub unsafe fn clear_black(gl: &glow::Context) { // SAFETY: called with Slint's OpenGL context current and a framebuffer bound.
    let mut c = [0f32; 4];
    gl.get_parameter_f32_slice(glow::COLOR_CLEAR_VALUE, &mut c);
    gl.clear_color(0.0, 0.0, 0.0, 1.0);
    gl.clear(glow::COLOR_BUFFER_BIT);
    gl.clear_color(c[0], c[1], c[2], c[3]);
}

pub unsafe fn put_back(gl: &glow::Context, r: Option<Rest>) { // SAFETY: the same context as in `keep`; everything bound here was bound a moment ago.
    use std::num::NonZeroU32;
    let Some(r) = r else { return };
    let new = has_samplers(gl);
    let active = gl.get_parameter_i32(glow::ACTIVE_TEXTURE);
    for (u, (tex, sampler)) in (0..UNITS).zip(r.units) {
        gl.active_texture(glow::TEXTURE0 + u);
        gl.bind_texture(glow::TEXTURE_2D, NonZeroU32::new(tex as u32).map(glow::NativeTexture));
        if new {
            gl.bind_sampler(u, NonZeroU32::new(sampler as u32).map(glow::NativeSampler));
        }
    }
    gl.active_texture(active as u32);
    let b = r.blend.map(|v| v as u32);
    gl.blend_func_separate(b[0], b[1], b[2], b[3]);
    gl.blend_equation_separate(b[4], b[5]);
    gl.clear_color(r.clear[0], r.clear[1], r.clear[2], r.clear[3]);
    gl.scissor(r.scissor[0], r.scissor[1], r.scissor[2], r.scissor[3]);
    let m = r.mask.map(|v| v != 0);
    gl.color_mask(m[0], m[1], m[2], m[3]);
    gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, r.unpack[0]);
    if new {
        gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, r.unpack[1]);
        gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, NonZeroU32::new(r.unpack_buf as u32).map(glow::NativeBuffer));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_without_skia_starts_as_before() {
        for asked in [None, Some("skia"), Some("femtovg")] {
            assert_eq!(pick(asked, false, false), None);
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn fontconfig_says_whether_letters_get_colours() {
        assert_eq!(red_first("True 1"), Some(true));
        for no in ["True 0", "True 2", "True 3", "True 5", "False 1"] {
            assert_eq!(red_first(no), Some(false), "{no}");
        }
        assert_eq!((red_first(""), red_first("True ")), (None, None), "it doesn't say");
    }

    #[test]
    fn coloured_letters_only_where_the_system_has_them() {
        assert!(coloured(None, Some(true)));
        // switched off or another order of colours, and a system that doesn't say
        assert!(!coloured(None, Some(false)));
        assert!(!coloured(None, None));
        assert!(coloured(Some("colour"), None));
        assert!(!coloured(Some("grey"), Some(true)));
    }

    #[test]
    fn old_graphics_cards_are_not_asked_for_samplers() {
        assert!(modern(3, 3, false) && modern(4, 6, false) && modern(3, 0, true));
        // asking for a function the context doesn't have would end Echo
        assert!(!modern(2, 1, false) && !modern(3, 2, false) && !modern(2, 0, true));
    }

    #[test]
    fn skia_until_the_switch_or_the_person_says_no() {
        assert_eq!(pick(None, true, false), Some(SKIA));
        assert_eq!(pick(None, true, true), Some(FEMTOVG));
        assert_eq!(pick(Some("femtovg"), true, false), Some(FEMTOVG));
        // a comparison asked for by hand wins over the switch
        assert_eq!(pick(Some("skia"), true, true), Some(SKIA));
        assert_eq!(pick(Some("nonsense"), true, false), Some(SKIA));
    }
}
