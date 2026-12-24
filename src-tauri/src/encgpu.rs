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

/// The ffmpeg modes whose maker has no card among `present`: their encoders can't open. None of the three makers there = a list I can't
/// go by (Windows gave no answer, a virtual machine), then nothing is left out. All adapters count, not only the monitor's, so a laptop
/// with two chips keeps both.
pub fn absent(present: &[u32]) -> Vec<&'static str> {
    const MAKERS: [u32; 3] = [0x1002, 0x10DE, 0x8086];
    if !MAKERS.iter().any(|m| present.contains(m)) {
        return vec![];
    }
    MAKERS.iter().filter(|m| !present.contains(m)).filter_map(|m| mode_of(*m)).collect()
}

/// Do these ffmpeg options name an encoder whose maker has no card in this PC? An editor export and an import tried NVIDIA's first on
/// every PC, a failed ffmpeg start each time. The cards are looked up at every call: one that was plugged in since counts.
pub fn no_card(venc: &[&str]) -> bool {
    encoder_mode(venc).is_some_and(|m| absent(&makers_now()).contains(&m))
}
fn encoder_mode(venc: &[&str]) -> Option<&'static str> {
    let maker = [("_amf", 0x1002), ("_nvenc", 0x10DE), ("_qsv", 0x8086)].into_iter().find(|(end, _)| venc.iter().any(|a| a.ends_with(end)))?;
    mode_of(maker.1)
}

/// Encoders that can't work on this PC, so an export, a copy or an import doesn't try them: each one tried in vain cost an ffmpeg start and
/// decoding. Windows: no card of that maker. Linux: AMF and Quick Sync are Windows-only here, and NVENC needs NVIDIA's libcuda.
pub fn cant_work(venc: &[&str]) -> bool {
    if cfg!(windows) {
        return no_card(venc);
    }
    left_out(venc, cuda)
}
fn left_out(venc: &[&str], cuda: impl Fn() -> bool) -> bool {
    venc.iter().any(|a| a.ends_with("_amf") || a.ends_with("_qsv") || (a.ends_with("_nvenc") && !cuda()))
}
/// NVIDIA's library loads, by its name and from wherever the system has it, as ffmpeg does it. Four fixed places missed a Flatpak, where it
/// comes with the driver's own extension, and NVENC was left out there. Looked at once: a driver isn't installed while Echo runs.
#[cfg(target_os = "linux")]
pub fn cuda() -> bool {
    static CUDA: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // SAFETY: the same library ffmpeg and the driver's other programs load; loading it only runs its own set-up code, nothing in it is called
    *CUDA.get_or_init(|| unsafe { libloading::Library::new("libcuda.so.1") }.is_ok())
}
#[cfg(not(target_os = "linux"))]
pub fn cuda() -> bool {
    cfg!(windows)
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
    static CARDS: std::sync::OnceLock<Vec<(u32, String)>> = std::sync::OnceLock::new();
    CARDS.get_or_init(read_cards).clone()
}
/// Their makers as they are right now: a card that is missing for a moment (its driver is being updated) is only left out of one start
#[cfg(windows)]
pub fn makers_now() -> Vec<u32> {
    read_cards().into_iter().map(|c| c.0).collect()
}
#[cfg(windows)]
fn read_cards() -> Vec<(u32, String)> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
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
/// not known here: nothing is left out
#[cfg(not(windows))]
pub fn makers_now() -> Vec<u32> {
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
    fn only_encoders_with_a_card_are_tried() {
        assert_eq!(absent(&[0x8086]), ["cpu", "cpu-nvenc"], "Intel graphics alone");
        assert_eq!(absent(&[0x1002, 0x10DE]), ["cpu-qsv"]);
        assert_eq!(absent(&[0x10DE, 0x8086, 0x10DE]), ["cpu"]);
        assert!(absent(&[0x1002, 0x10DE, 0x8086]).is_empty());
        assert!(absent(&[]).is_empty() && absent(&[0x15AD]).is_empty(), "no answer, or a virtual machine: everything is tried");
    }

    #[test]
    fn an_encoder_belongs_to_its_makers_card() {
        let nvenc = encoder_mode(&["-c:v", "h264_nvenc", "-preset", "p5"]).unwrap();
        assert!(absent(&[0x1002]).contains(&nvenc), "an AMD card alone");
        assert!(!absent(&[0x1002, 0x10DE]).contains(&nvenc), "a laptop with both keeps it");
        assert!(!absent(&[]).contains(&nvenc), "no answer from Windows");
        assert_eq!(encoder_mode(&["-c:v", "h264_amf", "-quality", "quality"]), Some("cpu"));
        assert_eq!(encoder_mode(&["-c:v", "av1_qsv"]), Some("cpu-qsv"));
        assert_eq!(encoder_mode(&["-c:v", "libx264"]), None);
        assert!(!no_card(&["-c", "copy"]) && !no_card(&["-c:v", "libx264"]), "the processor needs no card");
    }

    #[test]
    fn on_linux_nvenc_is_tried_only_with_nvidias_library() {
        let (nvenc, there, gone) = (["-c:v", "h264_nvenc", "-preset", "p5"], || true, || false);
        assert!(left_out(&nvenc, gone) && !left_out(&nvenc, there));
        assert!(left_out(&["-c:v", "h264_amf"], there) && left_out(&["-c:v", "h264_qsv"], there));
        assert!(!left_out(&["-c:v", "libx264"], gone) && !left_out(&["-c:v", "h264_vaapi"], gone) && !left_out(&["-c", "copy"], gone));
    }

    #[test]
    fn lists_auto_then_one_entry_per_maker() {
        let o = options(&[(0x1002, "AMD Radeon(TM) Graphics".into()), (0x10DE, "NVIDIA GeForce RTX 5060 Ti".into()), (0x10DE, "NVIDIA second".into())]);
        assert_eq!(o.len(), 3);
        assert_eq!(o[0].0, "");
        assert_eq!(o[2], ("10de".to_string(), "NVIDIA GeForce RTX 5060 Ti - NVENC".to_string()));
    }
}
