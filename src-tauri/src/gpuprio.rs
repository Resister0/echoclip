//! Asks Windows to run Echo's graphics work ahead of the game's. A game that keeps the graphics card full (4K on an RTX
//! 5080, Dec 2026) made Echo's copy and encode wait behind its frames for seconds: 29-48 of 60 frames a second, pauses up
//! to 8 s, choppy clips and "GPU busy". OBS does the same for the same reason, in the same order (process class first),
//! and leaves Intel graphics alone. Windows may refuse either without administrator rights; the log says what it
//! allowed. Done once per process.

/// the Echo that records the second monitor stays behind the game and the first one (recorder/secondcap.rs)
pub static LOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg_attr(not(windows), allow(dead_code))]
/// the log line for what Windows said: `class` = the class that worked (None = none did), `thread` = the device's result
pub fn text(class: Option<&str>, thread_ok: bool) -> String {
    format!("gpu: priority - process {}, device {}",
        class.map_or("stays normal (Windows refused)".to_string(), str::to_string),
        if thread_ok { "raised" } else { "unchanged" })
}

#[cfg(windows)]
pub fn raise(device: &windows::Win32::Graphics::Direct3D11::ID3D11Device, vendor: u32, log: fn(&str)) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows::core::Interface;
    #[link(name = "gdi32")]
    extern "system" {
        fn D3DKMTSetProcessSchedulingPriorityClass(process: windows::Win32::Foundation::HANDLE, class: i32) -> i32;
    }
    if vendor == 0x8086 || LOW.load(Ordering::Relaxed) {
        return; // Intel: OBS skips it too
    }
    static DONE: AtomicBool = AtomicBool::new(false);
    static CLASS: std::sync::OnceLock<Option<&'static str>> = std::sync::OnceLock::new();
    // 4 = high, 3 = above normal (5 = realtime is never asked for: it can starve the game)
    let class = *CLASS.get_or_init(|| {
        // SAFETY: the current-process pseudo handle never needs closing.
        let me = unsafe { windows::Win32::System::Threading::GetCurrentProcess() };
        // SAFETY: asks the graphics scheduler for a priority class for this process only.
        [(4, "high"), (3, "above normal")].into_iter().find(|&(c, _)| unsafe { D3DKMTSetProcessSchedulingPriorityClass(me, c) } >= 0).map(|x| x.1)
    });
    // SAFETY: a cast and a priority call on the live device passed in.
    let thread_ok = unsafe { device.cast::<windows::Win32::Graphics::Dxgi::IDXGIDevice>().and_then(|d| d.SetGPUThreadPriority(7)).is_ok() };
    if !DONE.swap(true, Ordering::Relaxed) {
        log(&text(class, thread_ok));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn says_what_windows_allowed() {
        assert_eq!(super::text(Some("high"), true), "gpu: priority - process high, device raised");
        assert_eq!(super::text(None, false), "gpu: priority - process stays normal (Windows refused), device unchanged");
    }
}
