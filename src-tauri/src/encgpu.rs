//! Settings > Quality > Recording GPU (Windows). Auto = the graphics card the monitor is on, with its own encoder (the
//! fastest way: the picture never leaves the card). Picking another card - an NVIDIA card next to the processor's Radeon
//! graphics, say - records with that card's encoder through ffmpeg: the screen is still captured where the monitor is
//! and handed over through memory. The setting keeps the card's maker ("10de"), so it survives driver updates; a card
//! that isn't there any more falls back to Auto (the log says so). Asked for on GitHub (issue #2, Dec 2026).

/// what the recorder does with the setting: start with this ffmpeg mode (and the zero-copy one after it), or as before
#[derive(Debug, PartialEq)]
pub enum Plan {
    Auto,
    First(&'static str),
}

/// the ffmpeg mode that uses a maker's encoder (capture.rs: "cpu" = AMD AMF, "cpu-nvenc", "cpu-qsv")
pub fn mode_of(vendor: u32) -> Option<&'static str> {
    match vendor {
        0x1002 => Some("cpu"),
        0x10DE => Some("cpu-nvenc"),
        0x8086 => Some("cpu-qsv"),
        _ => None,
    }
}

pub fn encoder_name(vendor: u32) -> &'static str {
    match vendor {
        0x1002 => "AMD encoder",
        0x10DE => "NVENC",
        0x8086 => "Quick Sync",
        _ => "",
    }
}

/// the setting ("" or a maker like "10de"), the monitor's card and the cards there are -> what to do
pub fn plan(setting: &str, monitor_vendor: u32, present: &[u32]) -> Plan {
    let Ok(want) = u32::from_str_radix(setting.trim(), 16) else { return Plan::Auto };
    if want == monitor_vendor || !present.contains(&want) {
        return Plan::Auto;
    }
    mode_of(want).map_or(Plan::Auto, Plan::First)
}

/// the settings list: ("", "Auto ...") first, then ("10de", "NVIDIA GeForce RTX 5060 Ti - NVENC") per maker
pub fn options(cards: &[(u32, String)]) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Auto (recommended): the monitor's graphics card".to_string())];
    for (vendor, name) in cards {
        if mode_of(*vendor).is_some() && !v.iter().any(|(k, _)| *k == format!("{vendor:04x}")) {
            v.push((format!("{vendor:04x}"), format!("{name} - {}", encoder_name(*vendor))));
        }
    }
    v
}

/// the graphics cards Windows has (maker, name), without the software one; read once
#[cfg(windows)]
pub fn cards() -> Vec<(u32, String)> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
    static CARDS: std::sync::OnceLock<Vec<(u32, String)>> = std::sync::OnceLock::new();
    CARDS.get_or_init(|| {
        let mut v = Vec::new();
        // SAFETY: DXGI calls on a factory and adapters made here.
        unsafe {
            let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return v };
            let mut i = 0;
            while let Ok(a) = f.EnumAdapters1(i) {
                i += 1;
                if let Ok(d) = a.GetDesc1() {
                    if d.VendorId != 0x1414 {
                        v.push((d.VendorId, crate::gpucap::wide(&d.Description).trim().to_string()));
                    }
                }
            }
        }
        v
    }).clone()
}
/// AMD's encoder in ffmpeg opens on Windows' first graphics card unless it's given one - next to an NVIDIA card that's the
/// wrong one. The DXGI number of the AMD card for "-init_hw_device d3d11va=amf:<n>", when the setting picked AMD.
#[cfg(windows)]
pub fn amf_device(setting: &str) -> Option<u32> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
    if setting.trim() != "1002" {
        return None;
    }
    // SAFETY: DXGI calls on a factory and adapters made here.
    unsafe {
        let f = CreateDXGIFactory1::<IDXGIFactory1>().ok()?;
        (0..16).find(|&i| f.EnumAdapters1(i).ok().and_then(|a| a.GetDesc1().ok()).is_some_and(|d| d.VendorId == 0x1002))
    }
}

#[cfg(not(windows))]
pub fn cards() -> Vec<(u32, String)> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_card_starts_with_its_own_encoder() {
        let both = [0x1002, 0x10DE];
        assert_eq!(plan("", 0x1002, &both), Plan::Auto);
        assert_eq!(plan("10de", 0x1002, &both), Plan::First("cpu-nvenc"));
        assert_eq!(plan("1002", 0x10DE, &both), Plan::First("cpu"));
        // the monitor's own card, or a card that's gone: as before
        assert_eq!(plan("10de", 0x10DE, &both), Plan::Auto);
        assert_eq!(plan("8086", 0x10DE, &both), Plan::Auto);
        assert_eq!(plan("junk", 0x10DE, &both), Plan::Auto);
    }

    #[test]
    fn lists_auto_then_one_entry_per_maker() {
        let o = options(&[(0x1002, "AMD Radeon(TM) Graphics".into()), (0x10DE, "NVIDIA GeForce RTX 5060 Ti".into()), (0x10DE, "NVIDIA second".into())]);
        assert_eq!(o.len(), 3);
        assert_eq!(o[0].0, "");
        assert_eq!(o[2], ("10de".to_string(), "NVIDIA GeForce RTX 5060 Ti - NVENC".to_string()));
    }
}
