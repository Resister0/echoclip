//! Windows: the graphics adapters and their monitors as text for a sent log (pcinfo.rs in the app). Laptops with two
//! graphics chips, monitors at 120 Hz+ and HDR were the reports that needed the most questions.
use crate::gpucap::wide;
use windows::core::Interface;
use windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIDevice, IDXGIFactory1, IDXGIOutput6};

/// One line per graphics adapter for a sent log: name, its own memory, driver version, the monitors it drives (size,
/// refresh rate, HDR). The first one is what Windows gives Echo by default - on a laptop with two graphics chips a
/// monitor on the other one is where Desktop Duplication fails.
pub fn adapters_text() -> Vec<String> {
    use windows::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};
    let mut v = Vec::new();
    // SAFETY: DXGI calls on a factory and adapters made here; DEVMODEW has its size set.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else { return v };
        let mut a = 0;
        while let Ok(adapter) = factory.EnumAdapters1(a) {
            a += 1;
            let Ok(d) = adapter.GetDesc1() else { continue };
            // the Basic Render Driver (software) is on every PC
            if d.VendorId == 0x1414 {
                continue;
            }
            let drv = adapter
                .CheckInterfaceSupport(&IDXGIDevice::IID)
                .map(|x| driver_version(x as u64))
                .unwrap_or_default();
            let mut mons = Vec::new();
            let mut o = 0;
            while let Ok(out) = adapter.EnumOutputs(o) {
                o += 1;
                let Ok(od) = out.GetDesc() else { continue };
                if !od.AttachedToDesktop.as_bool() {
                    continue;
                }
                let r = od.DesktopCoordinates;
                let mut dm: DEVMODEW = std::mem::zeroed();
                dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
                let hz = if EnumDisplaySettingsW(windows::core::PCWSTR(od.DeviceName.as_ptr()), ENUM_CURRENT_SETTINGS, &mut dm).as_bool() {
                    format!(" {} Hz", dm.dmDisplayFrequency)
                } else {
                    String::new()
                };
                let hdr = out
                    .cast::<IDXGIOutput6>()
                    .ok()
                    .and_then(|o6| o6.GetDesc1().ok())
                    .is_some_and(|d| d.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020);
                let main = if r.left == 0 && r.top == 0 { ", main" } else { "" };
                mons.push(format!("{} {}x{}{hz}{}{main}", wide(&od.DeviceName).trim_start_matches(r"\\.\"), r.right - r.left, r.bottom - r.top, if hdr { " HDR" } else { "" }));
            }
            let first = if a == 1 { " (Echo's default)" } else { "" };
            let mons = if mons.is_empty() { "no monitor".to_string() } else { mons.join(", ") };
            v.push(format!(
                "{}{first} [{:04x}:{:04x}], {} MB own memory, driver {drv} - {mons}",
                wide(&d.Description).trim(),
                d.VendorId,
                d.DeviceId,
                d.DedicatedVideoMemory / 1048576
            ));
        }
    }
    v
}

/// the driver's version number as Windows shows it in Device Manager: 32.0.15.6094
fn driver_version(x: u64) -> String {
    format!("{}.{}.{}.{}", x >> 48, (x >> 32) & 0xffff, (x >> 16) & 0xffff, x & 0xffff)
}

#[cfg(test)]
mod tests {
    #[test]
    fn driver_version_reads_like_device_manager() {
        let x = (32u64 << 48) | (15 << 16) | 6094;
        assert_eq!(super::driver_version(x), "32.0.15.6094");
    }
}
