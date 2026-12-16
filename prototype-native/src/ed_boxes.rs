//! The export's box filters that both places need: where a box sits in pixels, and the blur boxes - which go on the
//! video before the zoom, as the preview blurs the decoded frames and then zooms. After the zoom at fixed spots, a
//! zoom moved a blurred name out of its box and it was readable in the export (16 Dec 2026, bug hunt E3). Layers on
//! top stay sharp, as in the preview.

use crate::editor::BoxFx;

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
