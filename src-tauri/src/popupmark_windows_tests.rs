//! Does the popup stay out of recordings? Asked on a real Windows with a real desktop (GitHub's, ci/public-build.yml), since only the desktop's
//! own drawing can say it: a green window, a white one on top of it that is marked like Echo's popup, and what a capture sees in its place.

use super::*;
use windows::core::{w, Interface};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// the card's place, all of it on the smallest screen a runner has
const AT: [i32; 4] = [300, 200, 620, 280];

unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: hands every message on as it came.
    unsafe { DefWindowProcW(h, m, w, l) }
}

fn window(class: windows::core::PCWSTR, color: u32, at: [i32; 4]) -> isize {
    // SAFETY: a test's own class and window; the class lives as long as the program.
    unsafe {
        let c = WNDCLASSW { lpfnWndProc: Some(plain), hbrBackground: CreateSolidBrush(COLORREF(color)), lpszClassName: class, ..Default::default() };
        RegisterClassW(&c);
        let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class, w!("Echo test"), WS_POPUP, at[0], at[1], at[2] - at[0], at[3] - at[1], None, None, None, None);
        h.expect("a window").0 as isize
    }
}

/// lets the windows draw themselves for `ms`
fn wait(ms: u64) {
    let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    while std::time::Instant::now() < end {
        let mut m = MSG::default();
        // SAFETY: this thread's own messages.
        unsafe { while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); } }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// The middle of the card as the old screen copy sees it (red, green, blue)
fn copied() -> [u8; 3] {
    // SAFETY: the screen's picture into a bitmap of this test, one pixel read, all of it given back.
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, 8, 8);
        let old = SelectObject(mem, bmp);
        BitBlt(mem, 0, 0, 8, 8, screen, (AT[0] + AT[2]) / 2, (AT[1] + AT[3]) / 2, SRCCOPY | CAPTUREBLT).expect("a copy of the screen");
        let c = GetPixel(mem, 4, 4).0;
        SelectObject(mem, old);
        let _ = (DeleteObject(bmp), DeleteDC(mem), ReleaseDC(None, screen));
        [c as u8, (c >> 8) as u8, (c >> 16) as u8]
    }
}

/// The same with the way Echo records (desktop duplication); None = this PC doesn't have it
struct Dup(ID3D11Device, ID3D11DeviceContext, IDXGIOutput1);
impl Dup {
    fn new() -> Option<Dup> {
        // SAFETY: a device and an output of this test's own; every result is checked.
        unsafe {
            let f: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
            for a in 0.. {
                let a = f.EnumAdapters1(a).ok()?;
                let Ok(o) = a.EnumOutputs(0) else { continue };
                let (mut d, mut c) = (None, None);
                D3D11CreateDevice(&a, D3D_DRIVER_TYPE_UNKNOWN, None, D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d), None, Some(&mut c)).ok()?;
                return Some(Dup(d?, c?, o.cast().ok()?));
            }
            None
        }
    }
    fn picture(&self) -> Result<[u8; 3], String> {
        let e = |e: windows::core::Error| e.to_string();
        // SAFETY: everything is made, read and given back here; the read stays inside the mapped 1x1 picture.
        unsafe {
            let dup = self.2.DuplicateOutput(&self.0).map_err(e)?;
            for _ in 0..20 {
                let (mut info, mut res) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
                if dup.AcquireNextFrame(200, &mut info, &mut res).is_err() { continue; }
                let Some(res) = res.filter(|_| info.LastPresentTime != 0) else { let _ = dup.ReleaseFrame(); continue };
                let t: ID3D11Texture2D = res.cast().map_err(e)?;
                let d = D3D11_TEXTURE2D_DESC { Width: 1, Height: 1, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0 };
                let mut mine = None;
                self.0.CreateTexture2D(&d, None, Some(&mut mine)).map_err(e)?;
                let mine = mine.ok_or("no texture")?;
                let (x, y) = (((AT[0] + AT[2]) / 2) as u32, ((AT[1] + AT[3]) / 2) as u32);
                self.1.CopySubresourceRegion(&mine, 0, 0, 0, 0, &t, 0, Some(&D3D11_BOX { left: x, top: y, front: 0, right: x + 1, bottom: y + 1, back: 1 }));
                let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                self.1.Map(&mine, 0, D3D11_MAP_READ, 0, Some(&mut m)).map_err(e)?;
                let b = std::slice::from_raw_parts(m.pData as *const u8, 4).to_vec();
                self.1.Unmap(&mine, 0);
                let _ = dup.ReleaseFrame();
                return Ok([b[2], b[1], b[0]]);
            }
            Err("no picture came".into())
        }
    }
}

const GREEN: [u8; 3] = [0, 200, 0];

/// Shown and hidden four times, the way the popup is for each message: what the captures see each time
fn shows(dup: &Option<Dup>) -> Vec<(String, [u8; 3])> {
    let h = window(w!("EchoTestCard"), 0xFFFFFF, AT);
    crate::winutil::make_overlay(h);
    let mut seen = vec![];
    for n in 1..=4 {
        crate::winutil::overlay_visible(h, true);
        wait(350);
        seen.push((format!("show {n}, screen copy"), copied()));
        if let Some(d) = dup {
            match d.picture() { Ok(c) => seen.push((format!("show {n}, as recorded"), c)), Err(e) => println!("  as recorded: {e}") }
        }
        crate::winutil::overlay_visible(h, false);
        wait(150);
    }
    // SAFETY: this test's own window.
    unsafe { let _ = DestroyWindow(HWND(h as *mut _)); }
    seen
}

/// Needs a desktop and nobody at the PC: cargo test the_popup_stays_out -- --ignored --nocapture
#[test]
#[ignore]
fn the_popup_stays_out_of_recordings_every_time() {
    let _one = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    println!("Windows build {}, screen {:?}", crate::winutil::windows_build(), crate::winutil::main_monitor_size());
    let back = window(w!("EchoTestBack"), u32::from_le_bytes([GREEN[0], GREEN[1], GREEN[2], 0]), [200, 100, 720, 380]);
    // SAFETY: this test's own window.
    unsafe { let _ = ShowWindow(HWND(back as *mut _), SW_SHOWNOACTIVATE); }
    wait(400);
    assert_eq!(copied(), GREEN, "the capture sees the window behind it");
    let dup = Dup::new();
    if dup.is_none() { println!("NOT LOOKED AT the way Echo records: no such device here"); }
    // without a mark the card is in the picture, or this test would prove nothing
    let bare = window(w!("EchoTestCard"), 0xFFFFFF, AT);
    // SAFETY: as above.
    unsafe { let _ = ShowWindow(HWND(bare as *mut _), SW_SHOWNOACTIVATE); }
    wait(350);
    assert_eq!(copied(), [255, 255, 255], "a card without the mark is seen");
    // SAFETY: as above.
    unsafe { let _ = DestroyWindow(HWND(bare as *mut _)); }
    OFF.store(true, Ordering::Relaxed);
    println!("marked once, as it was:");
    let was = shows(&dup);
    for (what, c) in &was { println!("  {what}: {c:?}{}", if *c == [0, 0, 0] { "  BLACK" } else { "" }); }
    println!("the old way was black {} of {} times", was.iter().filter(|x| x.1 == [0, 0, 0]).count(), was.len());
    OFF.store(false, Ordering::Relaxed);
    println!("as it is now:");
    let now = shows(&dup);
    for (what, c) in &now { println!("  {what}: {c:?}"); }
    println!("looked at the way Echo records: {} of 4", now.iter().filter(|x| x.0.ends_with("recorded")).count());
    for (what, c) in &now { assert_eq!(*c, GREEN, "{what}"); }
    // and on a Windows where it's only done after a black one was seen
    BLACK.store(true, Ordering::Relaxed);
    let after = shows(&dup);
    BLACK.store(false, Ordering::Relaxed);
    for (what, c) in &after { assert_eq!(*c, GREEN, "set anew: {what}"); }
}

/// the tests that change what the others look at
static ALONE: Mutex<()> = Mutex::new(());

/// A game that makes the screen smaller while the popup is up: the old spots aren't read in the new picture
#[test]
fn a_smaller_picture_gets_no_old_spots() {
    let _one = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let (w, h) = crate::winutil::main_monitor_size();
    let (mut d, mut c) = (None, None);
    // SAFETY: a drawing device in memory, no graphics card needed.
    let made = unsafe { D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, None, D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d), None, Some(&mut c)) };
    let (Ok(()), Some(d), Some(c)) = (made, d, c) else { return println!("no drawing device here") };
    if w < 700 || h < 400 { return println!("no screen here"); }
    let picture = |w: i32, h: i32| {
        let td = D3D11_TEXTURE2D_DESC { Width: w as u32, Height: h as u32, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32, CPUAccessFlags: 0, MiscFlags: 0 };
        let mut t = None;
        // SAFETY: a texture of the test's own device.
        unsafe { d.CreateTexture2D(&td, None, Some(&mut t)) }.unwrap();
        t.unwrap()
    };
    up(Some([w - 340, 34, w - 20, 92]));
    look(&d, &c, &picture(w, h));
    assert!(card::looking(), "the popup is looked for");
    look(&d, &c, &picture(w / 2, h / 2));
    assert!(!card::looking(), "the picture has another size now");
    up(None);
}
