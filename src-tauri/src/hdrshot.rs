// Screenshots on an HDR monitor (Windows, 19 Dec 2026, Discord wish "HDR support for screenshots"). The plain screen
// grab (ffmpeg ddagrab in 8 bit) comes out washed out on HDR, while the recorder already turns the HDR picture into a
// right-looking SDR one for clips (gpucap.rs HdrConv). So while the recorder runs on an HDR monitor, a screenshot asks
// it for that converted frame: `ask` sets the wish, the capture loop sees `wanted`, copies its frame back from the
// graphics card and hands it over with `give`. The PNG is written in recorder/media.rs. Tests run everywhere.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// the recorder runs on an HDR monitor with the converter working (set by gpucap, cleared when it stops)
pub static ACTIVE: AtomicBool = AtomicBool::new(false);
static WANT: AtomicBool = AtomicBool::new(false);
/// a frame: width, height, BGRA rows without padding
pub type Frame = (u32, u32, Vec<u8>);
static SLOT: Mutex<Option<Frame>> = Mutex::new(None);
static READY: Condvar = Condvar::new();

/// the capture loop: does a screenshot wait for a frame?
pub fn wanted() -> bool {
    WANT.load(Ordering::Relaxed)
}

/// the capture loop hands over the frame it copied back
pub fn give(f: Frame) {
    if !WANT.swap(false, Ordering::Relaxed) {
        return; // nobody waits any more (timed out)
    }
    if let Ok(mut s) = SLOT.lock() {
        *s = Some(f);
        READY.notify_all();
    }
}

/// a screenshot: the recorder's next converted frame, or None after `wait` (recorder stopped, no new picture)
pub fn ask(wait: Duration) -> Option<Frame> {
    if !ACTIVE.load(Ordering::Relaxed) {
        return None;
    }
    let mut s = SLOT.lock().ok()?;
    *s = None;
    WANT.store(true, Ordering::Relaxed);
    let end = Instant::now() + wait;
    while s.is_none() {
        let Some(left) = end.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) else { break };
        s = match READY.wait_timeout(s, left) {
            Ok((g, _)) => g,
            Err(_) => {
                WANT.store(false, Ordering::Relaxed);
                return None;
            }
        };
    }
    WANT.store(false, Ordering::Relaxed);
    s.take().filter(|(w, h, px)| *w > 0 && *h > 0 && px.len() == (*w as usize) * (*h as usize) * 4)
}

/// The capture loop on an HDR monitor, each frame: hand the frame over when a screenshot waits.
/// SAFETY: as read_back.
#[cfg(windows)]
pub unsafe fn serve(
    device: &windows::Win32::Graphics::Direct3D11::ID3D11Device,
    ctx: &windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext,
    bgra: &windows::Win32::Graphics::Direct3D11::ID3D11Texture2D,
    width: u32,
    height: u32,
    log: fn(&str),
) {
    if !wanted() {
        return;
    }
    match read_back(device, ctx, bgra, width, height) {
        Ok(f) => give(f),
        Err(err) => log(&format!("gpu: HDR screenshot failed ({err}) - the plain grab is used")),
    }
}

/// Copy the converted SDR frame (`bgra`, B8G8R8A8) back from the graphics card. Rare, so it may wait for the card.
/// SAFETY: callers pass a live device, its context and a texture made on that device.
#[cfg(windows)]
pub unsafe fn read_back(
    device: &windows::Win32::Graphics::Direct3D11::ID3D11Device,
    ctx: &windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext,
    bgra: &windows::Win32::Graphics::Direct3D11::ID3D11Texture2D,
    width: u32,
    height: u32,
) -> Result<Frame, String> {
    use windows::Win32::Graphics::Direct3D11::*;
    let mut d = D3D11_TEXTURE2D_DESC::default();
    bgra.GetDesc(&mut d);
    d.Usage = D3D11_USAGE_STAGING;
    d.BindFlags = 0;
    d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
    d.MiscFlags = 0;
    let mut t = None;
    device.CreateTexture2D(&d, None, Some(&mut t)).map_err(|e| format!("CreateTexture2D: {e}"))?;
    let t = t.ok_or("no texture")?;
    ctx.CopyResource(&t, bgra);
    let mut m = D3D11_MAPPED_SUBRESOURCE::default();
    ctx.Map(&t, 0, D3D11_MAP_READ, 0, Some(&mut m)).map_err(|e| format!("Map: {e}"))?;
    let (w, h) = (width.min(d.Width) as usize, height.min(d.Height) as usize);
    let mut px = vec![0u8; w * h * 4];
    // each row read stays inside the mapped texture (RowPitch >= its width * 4)
    for (y, row) in px.chunks_exact_mut(w * 4).enumerate() {
        std::ptr::copy_nonoverlapping((m.pData as *const u8).add(y * m.RowPitch as usize), row.as_mut_ptr(), w * 4);
    }
    ctx.Unmap(&t, 0);
    Ok((w as u32, h as u32, px))
}

#[cfg(test)]
mod tests {
    use super::*;

    // one test for the whole hand-off: the statics are shared, so parallel tests would race each other
    #[test]
    fn a_screenshot_gets_the_recorders_frame_or_gives_up() {
        ACTIVE.store(false, Ordering::Relaxed);
        assert!(ask(Duration::from_millis(50)).is_none(), "no HDR recorder: the plain grab is used");
        give((2, 1, vec![0; 8]));
        assert!(!wanted(), "a frame nobody asked for is dropped");

        ACTIVE.store(true, Ordering::Relaxed);
        assert!(ask(Duration::from_millis(80)).is_none(), "the recorder gave nothing in time");
        assert!(!wanted(), "a timed-out wish is taken back");

        let h = std::thread::spawn(|| {
            while !wanted() {
                std::thread::sleep(Duration::from_millis(2));
            }
            give((2, 1, vec![9; 8]));
        });
        assert_eq!(ask(Duration::from_secs(2)), Some((2, 1, vec![9; 8])));
        h.join().unwrap();

        let h = std::thread::spawn(|| {
            while !wanted() {
                std::thread::sleep(Duration::from_millis(2));
            }
            give((2, 1, vec![0; 3])); // a short frame
        });
        assert!(ask(Duration::from_secs(2)).is_none(), "a frame of the wrong size isn't saved");
        h.join().unwrap();
        ACTIVE.store(false, Ordering::Relaxed);
    }
}
