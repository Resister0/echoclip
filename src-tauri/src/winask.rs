//! One window as the picture, when Windows says no. A child module of gpucap.rs.
//! Windows can refuse a window that is only just being made, or one it doesn't list in Alt+Tab (Windows 10). Echo asked once and then
//! recorded the whole monitor for as long as that window lived.

use super::*;

/// Asks for up to a second while the window is there. One that Windows takes at once costs nothing extra
pub(super) unsafe fn patient(device: &ID3D11Device, hwnd: isize, hdr: bool, cursor: bool) -> Result<(Source, u32, u32), String> { // SAFETY: callers pass a live device; Windows checks the window handle itself.
    let mut left = if crate::recorder::wholewin::OFF.load(Ordering::Relaxed) { 0 } else { 10 };
    loop {
        match window_source(device, hwnd, hdr, cursor) {
            Err(_) if left > 0 && crate::winutil::window_alive(hwnd) => {
                left -= 1;
                std::thread::sleep(Duration::from_millis(100));
            }
            r => {
                if r.is_err() { crate::recorder::wholewin::refused(hwnd) } else { crate::recorder::wholewin::taken() }
                return r;
            }
        }
    }
}

/// Windows would hand this window over now. Only the question: no capture starts, no border shows
pub fn takes(hwnd: isize) -> bool {
    use windows::Graphics::Capture::GraphicsCaptureItem;
    use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
    // SAFETY: Windows checks the window handle; the item is dropped here.
    unsafe {
        crate::winutil::window_alive(hwnd) && windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
            .and_then(|i| i.CreateForWindow::<_, GraphicsCaptureItem>(HWND(hwnd as _))).and_then(|i| i.Size()).is_ok_and(|s| s.Width > 1 && s.Height > 1)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_window_that_is_gone_is_not_handed_over() {
        assert!(!super::takes(0) && !super::takes(0x7fff_fff0));
    }
}
