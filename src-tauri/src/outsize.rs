//! The size Echo records at on Windows: the screen, shrunk to the chosen height, and never wider or taller than the
//! graphics card's encoder takes. H.264 stops at 4096 pixels on NVIDIA, AMD and Intel: a 5120x1440 monitor failed every
//! hardware mode and ended on the slow software encoder (an RTX 4090, Dec 2026). HEVC and AV1 go up to 8192.

/// (width, height) to record at, both even. `target_h` 0 = the screen's own height.
pub fn out_size(width: u32, height: u32, target_h: u32, codec: &str) -> (u32, u32) {
    let (mut w, mut h) = if target_h == 0 || target_h >= height {
        (width, height)
    } else {
        ((width as u64 * target_h as u64 / height.max(1) as u64) as u32, target_h)
    };
    let most = if codec == "hevc" || codec == "av1" { 8192 } else { 4096 };
    if w > most || h > most {
        // shrink both sides by the same amount, so the picture keeps its shape
        let (sw, sh) = (w as u64, h as u64);
        if sw >= sh {
            h = (sh * most as u64 / sw) as u32;
            w = most;
        } else {
            w = (sw * most as u64 / sh) as u32;
            h = most;
        }
    }
    (w & !1, h & !1)
}

#[cfg(test)]
mod tests {
    use super::out_size;

    #[test]
    fn sizes() {
        assert_eq!(out_size(1920, 1080, 0, "h264"), (1920, 1080));
        assert_eq!(out_size(2560, 1440, 1080, "h264"), (1920, 1080));
        assert_eq!(out_size(1921, 1081, 0, "h264"), (1920, 1080), "even");
        assert_eq!(out_size(5120, 1440, 0, "h264"), (4096, 1152), "too wide for H.264");
        assert_eq!(out_size(5120, 1440, 0, "hevc"), (5120, 1440));
        assert_eq!(out_size(5120, 1440, 1080, "h264"), (3840, 1080), "already fits");
        assert_eq!(out_size(7680, 2160, 0, "av1"), (7680, 2160));
        assert_eq!(out_size(1440, 5120, 0, "h264"), (1152, 4096), "a monitor standing on its side");
    }
}
