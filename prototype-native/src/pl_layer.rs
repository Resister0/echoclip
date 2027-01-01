//! the editor's video layers (Echo's ed.over, PiP) in the preview. mpv plays only the main track, so each
//! layer's span is decoded once by ffmpeg into a small picture strip on disk (384..640 px wide, 15 pictures a second,
//! raw RGBA in %TEMP%\echo-proto-layers) and the picture for the playhead is handed to mpv as a bitmap overlay
//! (`overlay-add` ids 3..9, under the stickers). Low-res on purpose: it's a preview - the export uses the real video.
use crate::editor::{Editor, Ovl};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const FPS: f64 = 15.0;
const PW: u32 = 384;
const FIRST_ID: usize = 3;
const MAX_IDS: usize = 7;

#[derive(Clone)]
struct Strip {
    file: PathBuf,
    /// the video it was cut from and where in it (a strip of the same video stands in while a trim is dragged)
    src: PathBuf,
    start: f64,
    w: u32,
    h: u32,
    frames: usize,
}

/// one ffmpeg decode at a time. 17 Dec 2026 (bug hunt 2, E2): a layer's trim drag asked for a new strip on every mouse
/// move - dozens of ffmpeg processes and 70-300 MB files each in /tmp (RAM on Fedora / Nobara) froze the desktop.
static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

thread_local! {
    /// (file, start, end) -> strip (None = being made / failed)
    static STRIPS: RefCell<HashMap<String, Option<Strip>>> = RefCell::new(HashMap::new());
    static SHOWN: RefCell<HashMap<usize, (String, Vec<u8>)>> = RefCell::new(HashMap::new());
}

/// a layer up to this long is one strip, a longer one comes in pieces of its video
const WHOLE: f64 = 60.0;
const PIECE: f64 = 20.0;

/// The part of a layer's video that is made as one strip: all of a short layer. Of a long one the 20 s round the play head, counted in the video
/// and not in the layer, so a trim keeps them. A long layer was written whole first, 300 MB for each minute and nothing to see until it was
/// done (24 Dec 2026).
#[derive(Clone, Copy, PartialEq, Debug)]
struct Part {
    start: f64,
    end: f64,
    /// which piece, None = the whole layer
    n: Option<i64>,
}
fn part(o: &Ovl, into_layer: f64) -> Part {
    if o.end - o.start <= WHOLE {
        return Part { start: o.start, end: o.end, n: None };
    }
    let t = (o.start + into_layer.max(0.0) * o.speed).clamp(o.start, o.end - 0.05);
    piece((t / PIECE).floor() as i64)
}
fn piece(n: i64) -> Part {
    Part { start: n as f64 * PIECE, end: (n + 1) as f64 * PIECE, n: Some(n) }
}
/// what is kept for a layer: its strip, or the piece at the play head and the ones beside it
fn kept(o: &Ovl, into_layer: f64) -> Vec<Part> {
    let p = part(o, into_layer);
    match p.n {
        None => vec![p],
        Some(n) => [n, n + 1, n - 1].into_iter().filter(|k| *k >= 0).map(piece).filter(|x| x.start < o.end && x.end > o.start).collect(),
    }
}
fn key(file: &Path, p: Part) -> String {
    match p.n {
        None => format!("{}|{:.2}|{:.2}", file.display(), p.start, p.end),
        Some(n) => format!("{}|piece {n}", file.display()),
    }
}

fn dir() -> PathBuf {
    crate::sheets::big_temp("layers") // not in /tmp: a layer takes up to 300 MB, and that folder is memory on many Linux systems
}

/// the layer's picture strip, made in the background the first time it's asked for. While a layer is dragged
/// (`may_start` false) or another strip is being made, a strip of the same video stands in.
fn strip(file: &Path, o: Part, may_start: bool) -> Option<Strip> {
    let k = key(file, o);
    let have = STRIPS.with(|s| s.borrow().get(&k).cloned());
    if let Some(Some(v)) = have {
        return Some(v);
    }
    let busy = BUSY.load(std::sync::atomic::Ordering::Relaxed);
    if have.is_some() || !may_start || busy {
        return stand_in(file, o.start);
    }
    let ff = crate::sheets::ffmpeg()?;
    STRIPS.with(|s| s.borrow_mut().insert(k.clone(), None));
    BUSY.store(true, std::sync::atomic::Ordering::Relaxed);
    let src = file.to_path_buf();
    let (file, start, len, piece) = (file.to_path_buf(), o.start, (o.end - o.start).max(0.05), o.n.is_some());
    std::thread::spawn(move || {
        let (w0, h0, _, _) = crate::edrender::probe(&ff, &file);
        let (w0, h0) = (w0.max(16), h0.max(16));
        // sharper for short layers: up to 640 px wide while the strip stays under ~300 MB, never under 384 px
        let frames = (len * FPS).ceil().max(1.0);
        let pw = ((300e6 / (frames * 4.0 * h0 as f64 / w0 as f64)).sqrt() as u32).clamp(PW, if piece { PW } else { 640 }) / 2 * 2;
        let (w, h) = (pw, ((pw as f64 * h0 as f64 / w0 as f64 / 2.0).round() as u32 * 2).max(2));
        let _ = std::fs::create_dir_all(dir());
        let mut hsh: u64 = 0xcbf29ce484222325;
        for b in k.bytes() {
            hsh = (hsh ^ b as u64).wrapping_mul(0x100000001b3);
        }
        let out = dir().join(format!("{hsh:016x}.rgba"));
        let ok = crate::sheets::quiet_cmd(&ff)
            .args(["-v", "error", "-y", "-ss", &format!("{start:.3}"), "-t", &format!("{len:.3}"), "-i"])
            .arg(&file)
            .args(["-an", "-vf", &format!("fps={FPS},scale={w}:{h}:flags=bilinear,format=rgba"), "-f", "rawvideo"])
            .arg(&out)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        let frames = std::fs::metadata(&out).map(|m| m.len() as usize / (w * h * 4) as usize).unwrap_or(0);
        let r = (ok && frames > 0).then_some(Strip { file: out, src, start, w, h, frames });
        let _ = slint::invoke_from_event_loop(move || {
            STRIPS.with(|s| s.borrow_mut().insert(k, r));
            BUSY.store(false, std::sync::atomic::Ordering::Relaxed);
            // a paused editor draws no frames by itself: one more so the layer shows up
            crate::UI.with(|u| {
                if let Some(a) = u.borrow().as_ref().and_then(|w| w.upgrade()) {
                    slint::ComponentHandle::window(&a).request_redraw();
                }
            });
        });
    });
    None
}

/// a ready strip of the same video, the one starting nearest to `start`
fn stand_in(file: &Path, start: f64) -> Option<Strip> {
    STRIPS.with(|s| {
        s.borrow().values().flatten().filter(|v| v.src == file)
            .min_by(|a, b| (a.start - start).abs().total_cmp(&(b.start - start).abs())).cloned()
    })
}

/// strips no layer uses any more go, with their files (not while a layer is dragged or a strip is being made: the
/// stand-in is still on screen then)
fn prune(e: &Editor) {
    let used: std::collections::HashSet<String> = e.p.over.iter()
        .flat_map(|o| {
            let file = o.src().map(PathBuf::from).unwrap_or_else(|| e.clip.clone());
            kept(o, e.t - o.at).into_iter().map(move |p| key(&file, p))
        }).collect();
    STRIPS.with(|s| {
        s.borrow_mut().retain(|k, v| {
            let keep = used.contains(k) || v.is_none();
            if !keep {
                if let Some(v) = v {
                    let _ = std::fs::remove_file(&v.file);
                }
            }
            keep
        })
    });
}

/// the strip's picture for a time in the layer: counted from where the strip starts, which differs for a stand-in
fn frame_at(st: &Strip, o: &Ovl, into_layer: f64) -> usize {
    let s = (o.start - st.start + into_layer * o.speed) * FPS;
    (s.max(0.0) as usize).min(st.frames.saturating_sub(1))
}

/// width / height of a layer's picture (the clip's shape until its strip is known)
pub fn aspect(e: &Editor, o: &Ovl) -> f64 {
    if o.src().is_none() && e.stretched() { return e.ratio(); }
    let file = o.src().map(PathBuf::from).unwrap_or_else(|| e.clip.clone());
    STRIPS.with(|s| s.borrow().get(&key(&file, part(o, e.t - o.at))).cloned().flatten()).or_else(|| stand_in(&file, o.start)).map(|s| s.w as f64 / s.h.max(1) as f64)
        .unwrap_or(e.ratio())
}

fn read_frame(s: &Strip, k: usize) -> Option<Vec<u8>> {
    let sz = (s.w * s.h * 4) as usize;
    let mut f = std::fs::File::open(&s.file).ok()?;
    f.seek(SeekFrom::Start((k.min(s.frames - 1) * sz) as u64)).ok()?;
    let mut b = vec![0u8; sz];
    f.read_exact(&mut b).ok()?;
    Some(b)
}

/// every frame the editor is open: the layers showing at the playhead go to mpv (higher rows on top)
pub fn overlay(e: &Editor, m: &crate::mpv::Mpv) {
    let dragging = matches!(e.drag, Some(crate::editor::Drag::Layer { .. }));
    if !dragging && !BUSY.load(std::sync::atomic::Ordering::Relaxed) {
        prune(e);
    }
    // slot: key, x, y, width and height on the video, the cut, the pictures, which one
    type Shown = (String, i32, i32, u32, u32, crate::ed_cam::Cut, Strip, usize);
    let mut want: HashMap<usize, Shown> = HashMap::new();
    let mut order: Vec<usize> = (0..e.p.over.len()).collect();
    order.sort_by_key(|&i| e.p.over[i].row);
    let mut n = 0;
    for i in order {
        let o = &e.p.over[i];
        if e.t < o.at || e.t >= o.at + o.len() || n >= MAX_IDS {
            continue;
        }
        let file = o.src().map(PathBuf::from).unwrap_or_else(|| e.clip.clone());
        let parts = kept(o, e.t - o.at);
        let now = strip(&file, parts[0], !dragging);
        // the next piece is made while this one plays
        if parts.len() > 1 && !dragging && !BUSY.load(std::sync::atomic::Ordering::Relaxed) {
            strip(&file, parts[1], true);
        }
        let Some(st) = now else { continue };
        let fi = frame_at(&st, o, e.t - o.at);
        // with the webcam on top of the 9:16 also in the finished picture beside the clip (ed_cam.rs)
        for (x, y, w, h, cut) in e.places(e.layer_rect(o)).into_iter().filter_map(|p| crate::ed_cam::cut(p, 8192)) {
            let k = format!("{}|{fi}|{x},{y},{w}x{h}|{cut:?}", st.file.display());
            if n < MAX_IDS {
                want.insert(FIRST_ID + n, (k, x, y, w, h, cut, st.clone(), fi));
                n += 1;
            }
        }
    }
    SHOWN.with(|s| {
        let mut s = s.borrow_mut();
        let gone: Vec<usize> = s.keys().filter(|k| !want.contains_key(k)).copied().collect();
        for id in gone {
            crate::edui::ov(m, &["overlay-remove", &id.to_string()]);
            s.remove(&id);
        }
        for (id, (k, x, y, w, h, (cx, cy, vw, vh), st, fi)) in want {
            if s.get(&id).is_some_and(|v| v.0 == k) {
                continue;
            }
            let Some(raw) = read_frame(&st, fi) else { continue };
            let Some(src) = tiny_skia::Pixmap::from_vec(raw, tiny_skia::IntSize::from_wh(st.w, st.h).unwrap()) else { continue };
            let Some(mut pm) = tiny_skia::Pixmap::new(vw, vh) else { continue };
            let tr = tiny_skia::Transform::from_scale(w as f32 / st.w as f32, h as f32 / st.h as f32).post_translate(-(cx as f32), -(cy as f32));
            pm.draw_pixmap(0, 0, src.as_ref(), &tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() }, tr, None);
            let mut buf = pm.take();
            for p in buf.chunks_exact_mut(4) {
                p.swap(0, 2);
            }
            let addr = buf.as_ptr() as usize;
            crate::edui::ov(m, &["overlay-add", &id.to_string(), &(x + cx as i32).to_string(), &(y + cy as i32).to_string(), &format!("&{addr}"), "0", "bgra", &vw.to_string(), &vh.to_string(), &(vw * 4).to_string()]);
            s.insert(id, (k, buf));
        }
    });
}

/// editor closed: layer pictures off the video, their strips deleted
/// a fresh mpv has none of the layer pictures: they're sent again (the strips stay)
pub fn forget_shown() {
    SHOWN.with(|s| s.borrow_mut().clear());
}
pub fn clear(m: Option<&crate::mpv::Mpv>) {
    SHOWN.with(|s| {
        let mut s = s.borrow_mut();
        if let Some(m) = m {
            for id in s.keys() {
                crate::edui::ov(m, &["overlay-remove", &id.to_string()]);
            }
        }
        s.clear();
    });
    STRIPS.with(|s| s.borrow_mut().clear());
    // the whole folder: strips left behind by an app that was killed go too
    let _ = std::fs::remove_dir_all(dir());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ovl(start: f64, end: f64) -> Ovl {
        let mut o = Ovl::from_json(&serde_json::json!({"start": start, "end": end, "speed": 1.0, "at": 0.0}));
        o.extra.insert("src".into(), serde_json::json!("/v/song.mp4"));
        o
    }

    #[test]
    fn a_layer_trim_drag_starts_one_strip() {
        let f = Path::new("/v/song.mp4");
        STRIPS.with(|s| s.borrow_mut().insert(key(f, part(&ovl(2.0, 8.0), 0.0)),
            Some(Strip { file: "/tmp/x.rgba".into(), src: f.into(), start: 2.0, w: 4, h: 4, frames: 90 })));
        // 50 mouse moves of the left handle while dragging: no new strip is asked for, the old one stands in
        for i in 0..50 {
            let o = ovl(2.0 + i as f64 * 0.01, 8.0);
            let st = strip(f, part(&o, 0.0), false).expect("the strip of the same video stands in");
            assert_eq!(st.start, 2.0);
        }
        assert_eq!(STRIPS.with(|s| s.borrow().len()), 1);
        assert!(!BUSY.load(std::sync::atomic::Ordering::Relaxed));
    }

    #[test]
    fn a_long_layer_comes_in_pieces_round_the_play_head() {
        let o = ovl(5.0, 605.0);
        assert_eq!(part(&ovl(5.0, 65.0), 30.0), Part { start: 5.0, end: 65.0, n: None }, "a minute is one strip, as before");
        assert_eq!((part(&o, 0.0).n, part(&o, 14.9).n, part(&o, 15.1).n), (Some(0), Some(0), Some(1)));
        assert_eq!(part(&o, 9999.0).n, Some(30), "after its end: the last piece");
        // the picture is the right one inside its piece: 100 s in the video = the first of piece 5
        let st = Strip { file: "x".into(), src: "/v/a.mp4".into(), start: piece(5).start, w: 4, h: 4, frames: 300 };
        assert_eq!((frame_at(&st, &o, 95.0), frame_at(&st, &o, 96.0)), (0, 15));
        // three at most are kept, and a trim changes none of them
        let ns = |o: &Ovl, t| kept(o, t).iter().map(|p| p.n.unwrap()).collect::<Vec<_>>();
        assert_eq!((ns(&o, 95.0), ns(&o, 0.0), ns(&o, 600.0)), (vec![5, 6, 4], vec![0, 1], vec![30, 29]));
        assert_eq!(key(Path::new("/v"), part(&o, 95.0)), key(Path::new("/v"), part(&ovl(10.0, 605.0), 90.0)));
        // twice as fast: 10 s of the layer are 20 s of its video
        let mut fast = ovl(0.0, 600.0);
        fast.speed = 2.0;
        assert_eq!(part(&fast, 10.0).n, Some(1));
    }

    #[test]
    fn a_stand_in_shows_the_right_moment() {
        let st = Strip { file: "/tmp/x.rgba".into(), src: "/v/a.mp4".into(), start: 2.0, w: 4, h: 4, frames: 90 };
        // the layer now starts 1 s later in the video: 1 s into it = 2 s into the old strip
        assert_eq!(frame_at(&st, &ovl(3.0, 8.0), 1.0), 30);
        assert_eq!(frame_at(&st, &ovl(1.0, 8.0), 0.0), 0, "before the strip: its first picture");
        assert_eq!(frame_at(&st, &ovl(2.0, 8.0), 100.0), 89, "after it: its last");
    }
}
