//! The size Echo records at on Windows: the screen, shrunk to the chosen height, and never wider or taller than the
//! graphics card's encoder takes. H.264 stops at 4096 pixels on NVIDIA, AMD and Intel: a 5120x1440 monitor failed every
//! hardware mode and ended on the slow software encoder (an RTX 4090, Dec 2026). HEVC and AV1 go up to 8192.

use std::sync::Mutex;

/// size, chosen height, format
type Shape = ((u32, u32), u32, String);
/// (the last capture's, the one a running Record keeps)
static SHAPE: Mutex<(Option<Shape>, Option<Shape>)> = Mutex::new((None, None));

/// The recorder starts. While a Record runs (`record`) its pictures keep their size, also when the game's new window or the screen has
/// another one: the pieces are joined into one file without encoding them again, and that file has one size
#[cfg_attr(not(windows), allow(dead_code))]
pub fn starts(record: bool) {
    let mut s = SHAPE.lock().unwrap_or_else(|e| e.into_inner());
    s.1 = if record { s.1.take().or_else(|| s.0.clone()) } else { None };
}

/// The size a capture records at: `size`, or the running Record's when it was made with the same settings
#[cfg_attr(not(windows), allow(dead_code))]
pub fn same(size: (u32, u32), (target_h, codec): (u32, &str)) -> (u32, u32) {
    let mut s = SHAPE.lock().unwrap_or_else(|e| e.into_inner());
    let size = s.1.as_ref().filter(|k| k.1 == target_h && k.2 == codec).map_or(size, |k| k.0);
    s.0 = Some((size, target_h, codec.into()));
    size
}

/// The size a whole screen has to the eye: its own height, as wide as the monitor shows it. `shown` = what the graphics card
/// stretches the picture to, None when it doesn't. A screen that was in a game's stretched mode (1440x1080 on a 2560x1440
/// monitor) when the recorder started gave clips in the game's shape, with black bars in every player.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn as_shown((width, height): (u32, u32), shown: Option<(u32, u32)>, log: impl Fn(&str)) -> (u32, u32) {
    let Some((w, h)) = shown.filter(|s| s.0 > 0 && s.1 > 0) else { return (width, height) };
    let wide = ((height as u64 * w as u64 + h as u64 / 2) / h as u64) as u32;
    if wide != width {
        log(&format!("gpu: the screen is stretched ({width}x{height}) - recorded as wide as it's shown ({wide}x{height})"));
    }
    (wide, height)
}

/// The size the graphics card stretches this monitor's picture to. None = it doesn't: the monitor's own size, black bars, or
/// a monitor that stretches by itself, which Windows can't see. (By dhawal-ss.)
#[cfg(windows)]
pub fn stretched_to(monitor: &str) -> Option<(u32, u32)> {
    use windows::Win32::{Devices::Display::*, Foundation::ERROR_SUCCESS};
    unsafe { // SAFETY: the lists are as long as GetDisplayConfigBufferSizes says and outlive the calls; the union is read as what infoType says it is.
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) != ERROR_SUCCESS {
            return None;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None) != ERROR_SUCCESS {
            return None;
        }
        let path = paths.iter().take(np as usize).find(|p| {
            let mut name = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            name.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            name.header.size = std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            (name.header.adapterId, name.header.id) = (p.sourceInfo.adapterId, p.sourceInfo.id);
            DisplayConfigGetDeviceInfo(&mut name.header) == 0 && crate::gpucap::wide(&name.viewGdiDeviceName).eq_ignore_ascii_case(monitor)
        })?;
        if path.targetInfo.scaling != DISPLAYCONFIG_SCALING_STRETCHED {
            return None;
        }
        let mode = modes.get(path.targetInfo.Anonymous.modeInfoIdx as usize).filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_TARGET)?;
        let to = mode.Anonymous.targetMode.targetVideoSignalInfo.activeSize;
        // a monitor standing on its side: the signal lies, the desktop stands
        let turned = matches!(path.targetInfo.rotation, DISPLAYCONFIG_ROTATION_ROTATE90 | DISPLAYCONFIG_ROTATION_ROTATE270);
        Some(if turned { (to.cy, to.cx) } else { (to.cx, to.cy) })
    }
}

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
    use super::*;

    #[test]
    fn a_record_keeps_its_size_over_the_games_new_window() {
        starts(false);
        assert_eq!(same((1280, 720), (0, "h264")), (1280, 720));
        starts(true);
        assert_eq!(same((1920, 1080), (0, "h264")), (1280, 720), "full screen now");
        starts(true);
        assert_eq!(same((1600, 900), (0, "h264")), (1280, 720), "and a third one");
        assert_eq!(same((1280, 720), (720, "h264")), (1280, 720), "the processor's own height counts for itself");
        assert_eq!(same((1920, 1080), (0, "hevc")), (1920, 1080), "another format can't be joined anyway");
        starts(false);
        assert_eq!(same((1920, 1080), (0, "h264")), (1920, 1080), "the Record is over");
    }

    #[test]
    fn a_stretched_screen_is_as_wide_as_the_monitor_shows_it() {
        let said = std::cell::Cell::new(0);
        let log = |_: &str| said.set(said.get() + 1);
        assert_eq!(as_shown((1440, 1080), Some((2560, 1440)), log), (1920, 1080));
        assert_eq!(as_shown((1280, 1024), Some((1920, 1080)), log), (1820, 1024));
        assert_eq!(said.get(), 2);
        assert_eq!(as_shown((1440, 1080), None, log), (1440, 1080), "black bars, or the monitor's own size");
        assert_eq!(as_shown((1440, 1080), Some((0, 0)), log), (1440, 1080), "Windows didn't say");
        assert_eq!(as_shown((2560, 1440), Some((2560, 1440)), log), (2560, 1440));
        assert_eq!(said.get(), 2, "nothing to say when nothing is stretched");
        let (w, h) = as_shown((1920, 1324), Some((2560, 1440)), log);
        assert_eq!(out_size(w, h, 1080, "h264"), (1920, 1080), "shrunk too");
    }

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
