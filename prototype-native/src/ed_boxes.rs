//! The export's box filters that both places need: where a box sits in pixels, and the blur boxes - which go on the
//! video before the zoom, as the preview blurs the decoded frames and then zooms. After the zoom at fixed spots, a
//! zoom moved a blurred name out of its box and it was readable in the export (16 Dec 2026, bug hunt E3). Layers on
//! top stay sharp, as in the preview. `Over` = those layers, colour boxes and stickers.

use crate::editor::{BoxFx, Editor, Ovl};

/// a box's spot in full-frame pixels (even sizes, inside the frame): (w, h, x, y)
pub fn spot(b: &BoxFx, w: u32, h: u32) -> (u32, u32, u32, u32) {
    let bw = (((b.w.min(1.0) * w as f64).round() as u32).max(4) / 2 * 2).min(w);
    let bh = (((b.h.min(1.0) * h as f64).round() as u32).max(4) / 2 * 2).min(h);
    let bx = (((b.x - b.w / 2.0).max(0.0) * w as f64).round() as u32).min(w - bw);
    let by = (((b.y - b.h / 2.0).max(0.0) * h as f64).round() as u32).min(h - bh);
    (bw, bh, bx, by)
}

/// the blur boxes onto `last` (the joined video, before the zoom); `last` becomes the blurred one
pub fn blurs(g: &mut Vec<String>, boxes: &[BoxFx], w: u32, h: u32, last: &mut String) {
    for (i, b) in boxes.iter().filter(|b| b.kind == "blur" && b.end - b.start >= 0.05 && b.w > 0.0 && b.h > 0.0).enumerate() {
        let (bw, bh, bx, by) = spot(b, w, h);
        let en = format!("enable='between(t,{:.3},{:.3})'", b.start.max(0.0), b.end);
        let sg = b.blur.clamp(1.0, 200.0);
        g.push(format!("[{last}]split[bm{i}][bs{i}]"));
        g.push(format!("[bs{i}]crop={bw}:{bh}:{bx}:{by},gblur=sigma={sg:.1}:steps=3[bb{i}]"));
        g.push(format!("[bm{i}][bb{i}]overlay=x={bx}:y={by}:{en}[bl{i}]"));
        *last = format!("bl{i}");
    }
}

/// what lies on top of the video: the layers, then the colour boxes and stickers. `tag` goes into the labels, so the same
/// can be drawn a second time on the webcam's own video (ed_cam.rs).
pub struct Over<'a> {
    pub e: &'a Editor,
    pub w: u32,
    pub h: u32,
    pub files: &'a [String],
    pub sticks: &'a [&'a BoxFx],
    /// where ffmpeg starts reading the clip (its times count from there)
    pub seek: f64,
    /// layers that read their file for themselves
    pub reads: &'a crate::ed_inputs::Reads,
}

impl Over<'_> {
    pub fn draw(&self, g: &mut Vec<String>, last: &mut String, tag: &str) {
        let Over { e, w, h, files, sticks, seek, reads } = *self;
        // video layers (Echo's overlay graph): each piece timed to its spot, scaled to `scale` of the width, centred
        // at x / y; higher rows on top. Other files are sized from the clip's width.
        let mut ovs: Vec<(usize, &Ovl)> = e.p.over.iter().enumerate().filter(|(_, o)| crate::ed_inputs::drawn(o)).collect();
        ovs.sort_by_key(|(_, o)| o.row);
        let inp = |f: Option<&str>| f.and_then(|f| files.iter().position(|x| x == f)).map(|k| k + 1).unwrap_or(0);
        for (i, (nr, o)) in ovs.iter().enumerate() {
            let sp = o.speed.clamp(0.1, 4.0);
            let len = (o.end - o.start) / sp;
            let k = inp(o.src());
            let n = reads.over(*nr, k);
            let sc = if k > 0 { format!("scale={w}*{:.4}:-2", o.scale.clamp(0.05, 1.0)) } else if e.stretched() {
                // the clip as a layer is stretched like the clip
                let part = |x: u32| ((x as f64 * o.scale.clamp(0.05, 1.0) / 2.0).round() as u32 * 2).max(2);
                format!("scale={}:{}", part(w), part(h))
            } else { format!("scale=iw*{:.4}:-2", o.scale.clamp(0.05, 1.0)) };
            g.push(format!("[{n}:v]trim=start={:.3}:end={:.3},setpts=(PTS-STARTPTS)/{sp:.4}+{:.3}/TB,{sc},setsar=1[ov{tag}{i}]", reads.at(n, o.start, seek), reads.at(n, o.end, seek), o.at.max(0.0)));
            g.push(format!(
                "[{last}][ov{tag}{i}]overlay=x=main_w*{:.4}-overlay_w/2:y=main_h*{:.4}-overlay_h/2:eof_action=pass:enable='between(t,{:.3},{:.3})'[vo{tag}{i}]",
                o.x, o.y, o.at.max(0.0), o.at.max(0.0) + len));
            *last = format!("vo{tag}{i}");
        }
        // colour boxes and stickers (full-frame coordinates, so before the 9:16 crop; blur boxes: above, before the zoom)
        for (i, b) in e.p.boxes.iter().filter(|b| (b.kind == "color" || (b.kind == "image" && sticks.iter().any(|s| std::ptr::eq(*s, *b)))) && b.end - b.start >= 0.05 && b.w > 0.0 && b.h > 0.0).enumerate() {
            let (bw, bh, bx, by) = spot(b, w, h);
            let en = format!("enable='between(t,{:.3},{:.3})'", b.start.max(0.0), b.end);
            if b.kind == "image" {
                let k = 1 + files.len() + sticks.iter().position(|s| std::ptr::eq(*s, b)).unwrap_or(0);
                g.push(format!("[{k}:v]scale={bw}:{bh}:flags=lanczos,format=rgba,colorchannelmixer=aa={:.2}[im{tag}{i}]", b.opacity.clamp(0.0, 1.0)));
                g.push(format!("[{last}][im{tag}{i}]overlay=x={bx}:y={by}:eof_action=pass:{en}[bx{tag}{i}]"));
            } else {
                let col: String = b.color.chars().filter(|c| c.is_ascii_hexdigit()).take(6).collect();
                let col = if col.len() == 6 { col } else { "000000".into() };
                g.push(format!("[{last}]drawbox=x={bx}:y={by}:w={bw}:h={bh}:color=0x{col}@{:.2}:t=fill:{en}[bx{tag}{i}]", b.opacity.clamp(0.0, 1.0)));
            }
            *last = format!("bx{tag}{i}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_blurs_before_zoom() {
        let b = BoxFx::from_json(&serde_json::json!({"kind": "blur", "start": 1.0, "end": 3.0, "x": 0.5, "y": 0.5, "w": 0.25, "h": 0.2, "blur": 20.0}));
        let (mut g, mut last) = (vec![], "vc".to_string());
        blurs(&mut g, &[b], 1920, 1080, &mut last);
        assert_eq!(last, "bl0", "the zoom reads the blurred video");
        assert_eq!(g[0], "[vc]split[bm0][bs0]");
        assert!(g[1].starts_with("[bs0]crop=480:216:720:432,gblur"), "{}", g[1]);
        let colour = BoxFx::from_json(&serde_json::json!({"kind": "color", "start": 0.0, "end": 2.0, "x": 0.5, "y": 0.5, "w": 0.1, "h": 0.1}));
        let mut g2 = vec![];
        blurs(&mut g2, &[colour], 1920, 1080, &mut last);
        assert!(g2.is_empty(), "colour boxes stay after the layers");
    }
}
