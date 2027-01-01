//! The editor's blur boxes in the preview, drawn on the graphics card: a small mpv user shader (shrink, blur across,
//! blur down, place) with each box's place and strength written into it. Moving a box hands mpv a new copy of that small
//! shader, which it compiles and draws the paused frame with at once. The old way (lavfi gblur via `vf set`) built a
//! new filter graph and decoded the frame again for every spot, slower than a frame, so a dragged blur only showed
//! up where it was let go. The export still uses ffmpeg's gblur; the box is cut out the same way (`rect`).
//! Not with shader options (`//!PARAM` + glsl-shader-opts): the OpenGL renderer of mpv 0.41 (Fedora) and older
//! (the AppImage's own libmpv) doesn't know them. mpv keeps a shader file it has read by its path, so each copy
//! gets a new file name; the older files are deleted (mpv has read them by then).
//! Used when mpv draws on a real graphics card and for up to MAX boxes; else the filter as before. No graphics card
//! = Software mode, an OpenGL that draws on the processor (llvmpipe / softpipe / SwiftShader, e.g. in a VM) or, on
//! Windows, no PCI graphics adapter (only Microsoft's Basic Display / Render driver): the shader would run on the
//! processor there and be slower than the filter.
use crate::editor::BoxFx;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub const MAX: usize = 8;
/// a new shader at most this often while dragging (only its last small step is compiled again)
const EVERY: Duration = Duration::from_millis(2);

thread_local! {
    static GPU: Cell<bool> = const { Cell::new(false) };
    /// OpenGL draws on the processor (read once when the window's OpenGL starts)
    static SOFT_GL: Cell<bool> = const { Cell::new(false) };
    static NOW: RefCell<Shown> = RefCell::new(Shown::default());
}

#[derive(Default)]
struct Shown {
    /// the mpv it was handed to (its address), the shader text, the file number, when
    mpv: usize,
    src: String,
    n: u64,
    at: Option<Instant>,
}

/// set each frame by the player: mpv draws on the GPU (texture / window mode), so the shader can run
pub fn set_gpu(on: bool) {
    GPU.with(|g| g.set(on));
}

pub fn gpu() -> bool {
    GPU.with(|g| g.get()) && !SOFT_GL.with(|g| g.get())
}

/// the window's OpenGL driver name (GL_RENDERER)
pub fn set_renderer(name: &str) {
    SOFT_GL.with(|g| g.set(soft_renderer(name)));
}

/// an OpenGL / Direct3D driver that draws on the processor
pub fn soft_renderer(name: &str) -> bool {
    let n = name.to_lowercase();
    ["llvmpipe", "softpipe", "swrast", "swiftshader", "software rasterizer", "basic render", "gdi generic"].iter().any(|k| n.contains(k))
}

/// the box in clip pixels (x, y, w, h), exactly as the export's filter cuts it out
pub fn rect(b: &BoxFx, w: f64, h: f64) -> (i64, i64, i64, i64) {
    let bw = ((b.w.min(1.0) * w).round() as i64).max(4) / 2 * 2;
    let bh = ((b.h.min(1.0) * h).round() as i64).max(4) / 2 * 2;
    let bx = (((b.x - b.w / 2.0).max(0.0) * w).round() as i64).min(w as i64 - bw).max(0);
    let by = (((b.y - b.h / 2.0).max(0.0) * h).round() as i64).min(h as i64 - bh).max(0);
    (bx, by, bw, bh)
}

/// the shader is in mpv now
pub fn loaded() -> bool {
    NOW.with(|s| !s.borrow().src.is_empty())
}

/// hands mpv the shader for these boxes ("" = none). True when mpv should draw again - also when a change waits a
/// few ms (EVERY), so the next frame comes and sends it.
pub fn apply(m: &crate::mpv::Mpv, src: &str) -> bool {
    let addr = m as *const _ as usize;
    NOW.with(|s| {
        let mut s = s.borrow_mut();
        if s.mpv != addr {
            // another mpv (it was started again): it has no shader
            *s = Shown { mpv: addr, ..Default::default() };
        }
        if s.src == src {
            return false;
        }
        if s.at.is_some_and(|t| t.elapsed() < EVERY) {
            return true;
        }
        if src.is_empty() {
            m.set("glsl-shaders", "");
        } else {
            let n = s.n + 1;
            let Some(p) = file(n, src) else { return false };
            m.set("glsl-shaders", &p.to_string_lossy());
            s.n = n;
            if n >= 3 {
                let _ = std::fs::remove_file(dir().join(format!("blur-{}.glsl", n - 2)));
            }
        }
        s.src = src.to_string();
        s.at = Some(Instant::now());
        true
    })
}

/// the editor closed: the player shows the plain video again
pub fn off(m: &crate::mpv::Mpv) {
    if loaded() {
        m.set("glsl-shaders", "");
    }
    NOW.with(|s| *s.borrow_mut() = Shown::default());
    if let Ok(rd) = std::fs::read_dir(dir()) {
        for e in rd.flatten() {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn dir() -> PathBuf {
    echo_core::settings::data_dir().join("blur")
}

fn file(n: u64, src: &str) -> Option<PathBuf> {
    let d = dir();
    std::fs::create_dir_all(&d).ok()?;
    let p = d.join(format!("blur-{n}.glsl"));
    std::fs::write(&p, src).ok()?;
    Some(p)
}

/// the blur, in steps mpv keeps compiled while a box moves (they only depend on the strength): the frame shrunk
/// by `f` (each pixel the average of f x f), then a Gaussian across and down on the small copy (sigma / f = 6..12
/// pixels there, every pixel sampled - no dotted look at high strengths). Saved as EB<j>V.
fn blur_steps(j: usize, sg: f64) -> String {
    let f = (sg / 6.0).floor().max(1.0) as usize;
    let ss = sg / f as f64;
    let r = (3.0 * ss).ceil() as usize;
    let mut s = format!(
        "//!HOOK MAIN
//!BIND HOOKED
//!SAVE EB{j}D
//!WIDTH HOOKED.w {f} /
//!HEIGHT HOOKED.h {f} /
//!DESC Echo blur boxes (shrink {j})

vec4 hook() {{
    vec2 c = HOOKED_pos * HOOKED_size - vec2({h:.1});
    vec4 acc = vec4(0.0);
    for (int y = 0; y < {f}; y++)
        for (int x = 0; x < {f}; x++)
            acc += HOOKED_tex((c + vec2(float(x), float(y)) + 0.5) * HOOKED_pt);
    return acc / {n:.1};
}}

",
        h = f as f64 / 2.0,
        n = (f * f) as f64
    );
    for (axis, from, to, name) in [("x", format!("EB{j}D"), format!("EB{j}H"), "across"), ("y", format!("EB{j}H"), format!("EB{j}V"), "down")] {
        let d = if axis == "x" { "vec2(1.0, 0.0)" } else { "vec2(0.0, 1.0)" };
        s.push_str(&format!(
            "//!HOOK MAIN
//!BIND {from}
//!SAVE {to}
//!WIDTH {from}.w
//!HEIGHT {from}.h
//!DESC Echo blur boxes ({name} {j})

vec4 hook() {{
    vec4 acc = vec4(0.0);
    float ws = 0.0;
    for (int i = -{r}; i <= {r}; i++) {{
        float w = exp(-0.5 * float(i * i) / {v:.4});
        acc += w * {from}_tex({from}_pos + {d} * float(i) * {from}_pt);
        ws += w;
    }}
    return acc / ws;
}}

",
            v = ss * ss
        ));
    }
    s
}

/// the shader for the boxes showing now: (rect in clip pixels, strength) on a w x h clip; "" when there are none.
/// Boxes past MAX are left out (the caller uses the filter then). Only the last step (which box shows which blur)
/// holds the boxes' places, so moving one only compiles that small step again.
pub fn shader(boxes: &[((i64, i64, i64, i64), f64)], w: f64, h: f64) -> String {
    if boxes.is_empty() {
        return String::new();
    }
    let mut sigmas: Vec<f64> = vec![];
    let mut put = String::new();
    for &((x, y, bw, bh), sg) in boxes.iter().take(MAX) {
        let sg = (sg.clamp(1.0, 200.0) * 2.0).round() / 2.0;
        let j = match sigmas.iter().position(|&v| v == sg) {
            Some(j) => j,
            None => {
                sigmas.push(sg);
                sigmas.len() - 1
            }
        };
        let (l, t, r, b) = (x as f64 / w, y as f64 / h, (x + bw) as f64 / w, (y + bh) as f64 / h);
        put.push_str(&format!("    if (n.x >= {l:.6} && n.x < {r:.6} && n.y >= {t:.6} && n.y < {b:.6}) return EB{j}V_tex(n);\n"));
    }
    let mut s = String::from("// Echo's editor: blur boxes in the preview (made by Echo while editing)\n\n");
    for (j, &sg) in sigmas.iter().enumerate() {
        s.push_str(&blur_steps(j, sg));
    }
    s.push_str("//!HOOK MAIN\n//!BIND HOOKED\n");
    for j in 0..sigmas.len() {
        s.push_str(&format!("//!BIND EB{j}V\n"));
    }
    s.push_str("//!DESC Echo blur boxes (place)\n\nvec4 hook() {\n    vec2 n = HOOKED_pos;\n");
    s.push_str(&put);
    s.push_str("    return HOOKED_tex(n);\n}\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bx(x: f64, y: f64, w: f64, h: f64) -> BoxFx {
        BoxFx { start: 0.0, end: 1.0, x, y, w, h, kind: "blur".into(), color: String::new(), opacity: 1.0, blur: 20.0, extra: Default::default() }
    }

    #[test]
    fn rect_stays_inside_and_even() {
        assert_eq!(rect(&bx(0.5, 0.5, 0.25, 0.5), 1920.0, 1080.0), (720, 270, 480, 540));
        // half off the right edge: pushed back in
        let (x, _, w, _) = rect(&bx(1.0, 0.5, 0.25, 0.25), 1920.0, 1080.0);
        assert_eq!(x + w, 1920);
        assert_eq!(w % 2, 0);
    }

    #[test]
    fn shader_steps_and_places() {
        assert_eq!(shader(&[], 1920.0, 1080.0), "");
        let s = shader(&[((192, 108, 960, 540), 20.0)], 1920.0, 1080.0);
        // shrink, across, down, place
        assert_eq!(s.matches("//!HOOK MAIN").count(), 4);
        assert!(s.contains("//!WIDTH HOOKED.w 3 /") && s.contains("//!SAVE EB0V") && s.contains("//!BIND EB0V"));
        assert!(s.contains("if (n.x >= 0.100000 && n.x < 0.600000 && n.y >= 0.100000 && n.y < 0.600000) return EB0V_tex(n);"));
        assert!(!s.contains("PARAM"));
        // two boxes with the same strength share one blur; moving a box leaves the blur steps as they were
        let two = shader(&[((0, 0, 10, 10), 20.0), ((50, 50, 10, 10), 20.0)], 100.0, 100.0);
        assert_eq!(two.matches("//!HOOK MAIN").count(), 4);
        let moved = shader(&[((192, 116, 960, 540), 20.0)], 1920.0, 1080.0);
        let steps = |s: &str| s[..s.rfind("//!HOOK MAIN").unwrap()].to_string();
        assert_eq!(steps(&s), steps(&moved));
        // at most MAX boxes
        let many: Vec<_> = (0..MAX + 3).map(|i| ((0, 0, 10, 10), 1.0 + i as f64)).collect();
        assert_eq!(shader(&many, 100.0, 100.0).matches("return EB").count(), MAX);
    }

    #[test]
    fn software_drivers_are_found() {
        assert!(soft_renderer("llvmpipe (LLVM 19.1.7, 256 bits)"));
        assert!(soft_renderer("Microsoft Basic Render Driver"));
        assert!(soft_renderer("GDI Generic"));
        assert!(!soft_renderer("AMD Radeon RX 9070 XT (radeonsi, gfx1201, ACO, DRM 3.61)"));
        assert!(!soft_renderer("Mesa Intel(R) UHD Graphics 620 (KBL GT2)"));
    }
}
