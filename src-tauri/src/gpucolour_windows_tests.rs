//! Echo's own colours (gpucolour.rs) on a real driver, by hand or on GitHub's Windows, also under Wine with DXVK:
//! cargo test own_colours -- --ignored --nocapture --test-threads 1
//! What the driver makes of a picture is compared with Echo's drawing point by point, then the recorder's whole way from the screen.
use super::win::driver_takes_one_point;
use super::{Colours, FORCE, OFF};
use std::io::Read;
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use windows::core::Interface;
use windows::Win32::Foundation::{FILETIME, HMODULE, RECT, TRUE};
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

/// the graphics card, or Windows' own drawing in memory on a PC without one
fn device() -> Option<(ID3D11Device, ID3D11DeviceContext)> {
    for kind in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
        for video in [D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_CREATE_DEVICE_FLAG(0)] {
            let (mut d, mut c) = (None, None);
            // SAFETY: a device of the test's own.
            let made = unsafe { D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT | video, None, D3D11_SDK_VERSION, Some(&mut d), None, Some(&mut c)) };
            if let (Ok(()), Some(d), Some(c)) = (made, d, c) {
                println!("device: {}, video {}", if kind == D3D_DRIVER_TYPE_WARP { "in memory (WARP)" } else { "graphics card" }, video.0 != 0);
                return Some((d, c));
            }
        }
    }
    None
}

fn texture(d: &ID3D11Device, (w, h): (u32, u32), format: DXGI_FORMAT, bind: i32, data: Option<&[u32]>) -> ID3D11Texture2D {
    let back = bind == 0;
    let td = D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: format, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: if back { D3D11_USAGE_STAGING } else { D3D11_USAGE_DEFAULT }, BindFlags: bind as u32, CPUAccessFlags: if back { D3D11_CPU_ACCESS_READ.0 as u32 } else { 0 }, MiscFlags: 0 };
    let init = data.map(|p| D3D11_SUBRESOURCE_DATA { pSysMem: p.as_ptr() as *const _, SysMemPitch: w * 4, SysMemSlicePitch: 0 });
    let mut t = None;
    // SAFETY: `data` holds w x h points and outlives the call.
    unsafe { d.CreateTexture2D(&td, init.as_ref().map(|i| i as *const _), Some(&mut t)) }.unwrap();
    t.unwrap()
}
const DRAWN: i32 = D3D11_BIND_RENDER_TARGET.0;

/// the picture's brightness and colours, without the padding of its rows
fn read(d: &ID3D11Device, c: &ID3D11DeviceContext, t: &ID3D11Texture2D, (w, h): (u32, u32)) -> Vec<u8> {
    let back = texture(d, (w, h), DXGI_FORMAT_NV12, 0, None);
    let mut out = Vec::with_capacity((w * h * 3 / 2) as usize);
    // SAFETY: rows of the mapped texture, RowPitch apart, the colours below the brightness.
    unsafe {
        c.CopyResource(&back, t);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        c.Map(&back, 0, D3D11_MAP_READ, 0, Some(&mut m)).unwrap();
        for y in 0..(h * 3 / 2) as usize {
            out.extend_from_slice(std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), w as usize));
        }
        c.Unmap(&back, 0);
    }
    out
}

/// the driver's conversion, set up as gpucap.rs does it
fn by_driver(d: &ID3D11Device, c: &ID3D11DeviceContext, pic: &ID3D11Texture2D, from: (u32, u32), to: (u32, u32), at: RECT) -> Result<ID3D11Texture2D, String> {
    let (vd, vc): (ID3D11VideoDevice, ID3D11VideoContext) = (d.cast().map_err(|e| format!("{e}"))?, c.cast().map_err(|e| format!("{e}"))?);
    let rate = DXGI_RATIONAL { Numerator: 60, Denominator: 1 };
    let cd = D3D11_VIDEO_PROCESSOR_CONTENT_DESC { InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, InputFrameRate: rate, InputWidth: from.0, InputHeight: from.1,
        OutputFrameRate: rate, OutputWidth: to.0, OutputHeight: to.1, Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED };
    let out = texture(d, to, DXGI_FORMAT_NV12, DRAWN, None);
    // SAFETY: video objects of the test's own device; the input view is dropped once, after the call.
    unsafe {
        println!("the driver takes one point: {:?}", driver_takes_one_point(d, c, &vd, &vc));
        let en = vd.CreateVideoProcessorEnumerator(&cd).map_err(|e| format!("{e}"))?;
        let vp = vd.CreateVideoProcessor(&en, 0).map_err(|e| format!("{e}"))?;
        vc.VideoProcessorSetStreamAutoProcessingMode(&vp, 0, false);
        if let Ok(v1) = vc.cast::<ID3D11VideoContext1>() {
            v1.VideoProcessorSetStreamColorSpace1(&vp, 0, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
            v1.VideoProcessorSetOutputColorSpace1(&vp, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709);
        }
        let black = D3D11_VIDEO_COLOR { Anonymous: D3D11_VIDEO_COLOR_0 { YCbCr: D3D11_VIDEO_COLOR_YCbCrA { Y: 0.0625, Cb: 0.5, Cr: 0.5, A: 1.0 } } };
        vc.VideoProcessorSetOutputBackgroundColor(&vp, TRUE, &black);
        let all = RECT { left: 0, top: 0, right: from.0 as i32, bottom: from.1 as i32 };
        vc.VideoProcessorSetStreamSourceRect(&vp, 0, TRUE, Some(&all));
        vc.VideoProcessorSetStreamDestRect(&vp, 0, TRUE, Some(&at));
        let od = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC { ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D, Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 } } };
        let mut ov = None;
        vd.CreateVideoProcessorOutputView(&out, &en, &od, Some(&mut ov)).map_err(|e| format!("{e}"))?;
        let view = crate::gpucap::in_view(&vd, &en, pic)?;
        let mut st = [D3D11_VIDEO_PROCESSOR_STREAM { Enable: TRUE, pInputSurface: ManuallyDrop::new(Some(view)), ..Default::default() }];
        let done = vc.VideoProcessorBlt(&vp, &ov.unwrap(), 0, &st);
        ManuallyDrop::drop(&mut st[0].pInputSurface);
        done.map_err(|e| format!("{e}"))?;
    }
    Ok(out)
}

/// (average, biggest) difference of two rows of bytes
fn apart(a: &[u8], b: &[u8]) -> (f64, u8) {
    let d = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b));
    (d.clone().map(u64::from).sum::<u64>() as f64 / a.len().max(1) as f64, d.max().unwrap_or(0))
}

/// Soft colours over the whole range: there the driver and Echo have to agree, whatever the driver does with thin lines
fn soft_picture((w, h): (u32, u32)) -> Vec<u32> {
    let wave = |t: f32| (127.5 + 127.5 * t.sin()) as u32;
    (0..w * h).map(|i| {
        let (x, y) = ((i % w) as f32, (i / w) as f32);
        0xff00_0000 | wave(x / 97.0) << 16 | wave(y / 83.0 + 1.0) << 8 | wave((x + y) / 131.0 + 2.0)
    }).collect()
}

#[test]
#[ignore]
fn own_colours_agree_with_the_driver() {
    let Some((d, c)) = device() else { panic!("no device") };
    let own = Colours::new(&d).expect("the colour plane can be drawn on");
    for (what, from, to, at) in [
        ("as it is", (2560, 1440), (2560, 1440), [0, 0, 2560, 1440]),
        ("made smaller", (2560, 1440), (1920, 1080), [0, 0, 1920, 1080]),
        ("made bigger", (1280, 720), (1920, 1080), [0, 0, 1920, 1080]),
        ("stretched", (1440, 1080), (1920, 1080), [0, 0, 1920, 1080]),
        ("black bars", (1440, 1080), (1920, 1080), [240, 0, 1680, 1080]),
        ("odd size", (1365, 767), (1366, 768), [0, 0, 1366, 768]),
    ] {
        let at = RECT { left: at[0], top: at[1], right: at[2], bottom: at[3] };
        let pic = texture(&d, from, DXGI_FORMAT_B8G8R8A8_UNORM, DRAWN | D3D11_BIND_SHADER_RESOURCE.0, Some(&soft_picture(from)));
        let out = match by_driver(&d, &c, &pic, from, to, at) {
            Ok(t) => t,
            // no driver to compare with: Echo's drawing alone, in an empty video picture
            Err(err) => { println!("{what}: this PC has no video conversion ({err})"); texture(&d, to, DXGI_FORMAT_NV12, DRAWN, None) }
        };
        let before = read(&d, &c, &out, to);
        own.try_draw(&c, &pic, &out, at).unwrap();
        let after = read(&d, &c, &out, to);
        let light = (to.0 * to.1) as usize;
        // the colours worked out by hand, every 32 points
        let src = soft_picture(from);
        let (mut own_off, mut driver_off) = (0, 0);
        for y in (at.top + 32..at.bottom - 32).step_by(32) {
            for x in (at.left + 32..at.right - 32).step_by(32) {
                let (sx, sy) = ((x - at.left) * from.0 as i32 / (at.right - at.left), (y - at.top) * from.1 as i32 / (at.bottom - at.top));
                let p = src[(sy * from.0 as i32 + sx) as usize];
                let rgb = [(p >> 16 & 255) as f32 / 255.0, (p >> 8 & 255) as f32 / 255.0, (p & 255) as f32 / 255.0];
                let i = light + (y / 2 * to.0 as i32 + x) as usize;
                for (n, k) in [super::U, super::V].iter().enumerate() {
                    let want = ((k[0] * rgb[0] + k[1] * rgb[1] + k[2] * rgb[2] + k[3]) * 255.0).round() as u8;
                    own_off = own_off.max(want.abs_diff(after[i + n]));
                    driver_off = driver_off.max(want.abs_diff(before[i + n]));
                }
            }
        }
        let (mean, most) = apart(&before[light..], &after[light..]);
        println!("{what}: from the colours by hand: Echo {own_off}, the driver {driver_off} at most; the two {mean:.2} apart on average, {most} at most");
        assert_eq!(apart(&before[..light], &after[..light]).1, 0, "{what}: the brightness stays the driver's");
        assert!(own_off <= 6, "{what}: the right colours at the right place");
        // DXVK (Wine) writes red, green and blue into the video as they are: nothing to compare with
        if driver_off > 40 {
            println!("  NOT COMPARED with a driver: there is none, or it doesn't turn colours into video");
        } else {
            assert!(mean < 1.5 && most <= 10, "{what}: the same colours at the same place as the driver's");
        }
        if at.left > 0 {
            for y in 0..(to.1 / 2) as usize {
                let row = light + y * to.0 as usize;
                for bar in [row..row + at.left as usize, row + at.right as usize..row + to.0 as usize] {
                    assert_eq!(before[bar.clone()], after[bar], "{what}: the bars stay as they are, row {y}");
                }
            }
        }
    }
}

/// one picture of the recorder's way from the screen, as ffmpeg gets it
fn recorded(name: &str, target_h: u32) -> Result<((u32, u32), Vec<u8>), String> {
    let path = format!(r"\\.\pipe\echo_colours_{}_{name}", std::process::id());
    let pipe = crate::gpucap::create_pipe(&path)?;
    let stop = Arc::new(AtomicBool::new(false));
    let (tell, size) = std::sync::mpsc::channel();
    let o = crate::gpucap::Opts { fps: 30, bitrate_mbps: 10, gop: 60, target_h, monitor: String::new(), codec: "h264".into(), window: 0, smart_bitrate: true, smart_quality: 72,
        rc: Default::default(), cursor: true, stretch: true, timed: false };
    let s = stop.clone();
    let t = std::thread::spawn(move || crate::gpucap::run_raw(pipe, s, o, tell, |l| println!("  {l}")));
    let (w, h) = size.recv_timeout(std::time::Duration::from_secs(20)).map_err(|e| format!("{e}"))??;
    let mut f = std::fs::File::open(&path).map_err(|e| format!("{e}"))?;
    let mut pic = vec![0u8; (w * h * 3 / 2) as usize];
    for _ in 0..8 { f.read_exact(&mut pic).map_err(|e| format!("{e}"))?; }
    stop.store(true, Ordering::Relaxed);
    drop(f);
    let _ = t.join();
    Ok(((w, h), pic))
}

/// The whole way: the screen as the recorder takes it, with the driver's colours and with Echo's
#[test]
#[ignore]
fn own_colours_in_a_recording_of_the_screen() {
    println!("stretched: {:?}", crate::outsize::stretched_to(r"\\.\DISPLAY1"));
    for target in [0, 720] {
        FORCE.store(false, Ordering::Relaxed);
        let (size, plain) = match recorded(&format!("a{target}"), target) {
            Ok(x) => x,
            Err(err) => return println!("NOT LOOKED AT: no recording here ({err})"),
        };
        FORCE.store(true, Ordering::Relaxed);
        let (size2, own) = recorded(&format!("b{target}"), target).unwrap();
        OFF.store(true, Ordering::Relaxed);
        let (_, off) = recorded(&format!("c{target}"), target).unwrap();
        OFF.store(false, Ordering::Relaxed);
        FORCE.store(false, Ordering::Relaxed);
        assert_eq!(size, size2);
        let light = (size.0 * size.1) as usize;
        let seen = plain[light..].iter().filter(|v| v.abs_diff(128) > 8).count();
        let (a, b) = (apart(&plain[light..], &own[light..]), apart(&plain[light..], &off[light..]));
        println!("{size:?}: {seen} coloured points on the screen; Echo's colours {:.3} apart (most {}), switched off {:.3}", a.0, a.1, b.0);
        assert!(a.0 < 2.0 && b.0 < 0.5, "the same screen in the same colours");
    }
}

/// What the own colours cost, with and without, and that the line that came out jagged has soft edges
#[test]
#[ignore]
fn own_colours_live() {
    let Some((d, c)) = device() else { panic!("no device") };
    let (w, h) = (2560u32, 1440u32);
    let whole = RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 };
    let cpu = || {
        let mut t = [FILETIME::default(); 4];
        let [a, b, k, u] = &mut t;
        // SAFETY: four times Windows fills in.
        unsafe { GetProcessTimes(GetCurrentProcess(), a, b, k, u) }.unwrap();
        let ms = |f: &FILETIME| (((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64) as f64 / 10_000.0;
        ms(k) + ms(u)
    };
    // the line of the game: red on blue, two down for one to the side
    let line: Vec<u32> = (0..w * h).map(|i| { let (x, y) = (i % w, i / w); if (x + y / 2) % 200 < 10 { 0xffac_004a } else { 0xff21_68d8 } }).collect();
    let pic = texture(&d, (w, h), DXGI_FORMAT_B8G8R8A8_UNORM, DRAWN | D3D11_BIND_SHADER_RESOURCE.0, Some(&line));
    let out = texture(&d, (w, h), DXGI_FORMAT_NV12, DRAWN, None);
    let other = texture(&d, (w, h), DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_SHADER_RESOURCE.0, None);
    let own = Colours::new(&d).unwrap();
    own.try_draw(&c, &pic, &out, whole).unwrap();
    let row = &read(&d, &c, &out, (w, h))[((h + 300) * w) as usize..][..w as usize];
    let v: Vec<u8> = row.iter().skip(1).step_by(2).copied().collect();
    let (lo, hi) = (*v.iter().min().unwrap(), *v.iter().max().unwrap());
    let soft = v.iter().filter(|&&x| x > lo + 10 && x < hi - 10).count();
    println!("red part {lo} to {hi}, {soft} mixed points in {} lines", w / 200);
    assert!(hi > lo + 60 && soft > 0, "the line is there, with soft edges");
    // 60 pictures a second for 10 s, with and without
    for on in [false, true, false, true] {
        let (c0, t0) = (cpu(), std::time::Instant::now());
        for n in 0..600u32 {
            // SAFETY: two textures of the same size and kind.
            unsafe { c.CopyResource(&other, &pic); } // the card has work for each picture either way
            if on { own.try_draw(&c, &pic, &out, whole).unwrap(); }
            // SAFETY: the test's own context.
            unsafe { c.Flush(); }
            std::thread::sleep((std::time::Duration::from_micros(16_667) * n).saturating_sub(t0.elapsed()));
        }
        read(&d, &c, &out, (w, h));
        let took = t0.elapsed().as_secs_f64() * 1000.0;
        println!("own colours {}: {:.3} % of one core", if on { "on " } else { "off" }, (cpu() - c0) / took * 100.0);
    }
}
