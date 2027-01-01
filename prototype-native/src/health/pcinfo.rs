//! The "this PC" part of a sent log: hardware, graphics adapters and monitors, power, how Echo was installed, what it
//! records with, the ffmpeg it uses and how much it used of the PC so far. Many reports needed one more round of
//! questions (which graphics chip? on battery? which ffmpeg? which refresh rate?) - this answers them up front.
//! No names, paths in the home folder or serial numbers.

/// the whole block, one fact per line
pub fn summary() -> String {
    let mut o = String::new();
    let mut line = |k: &str, v: String| {
        let v = v.trim().to_string();
        if !v.is_empty() {
            o += &format!("{k}: {v}\n");
        }
    };
    line("Echo", format!("{} ({})", crate::lib_set::app_version(), install_kind()));
    let facts = decode(&crate::specs::q());
    let get = |k: &str| facts.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone()).unwrap_or_default();
    line("System", get("os") + &session());
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0);
    line("Processor", format!("{} ({cores} threads)", get("cpu")));
    line("Memory", format!("{} GB, {} free now", get("ram"), free_ram()));
    let g = get("gpu");
    let slow = if crate::specs::slow_graphics() { " - graphics built into the processor (Echo suggests lighter settings)" } else { "" };
    line("Graphics (main)", format!("{g}{slow}"));
    for a in adapters() {
        line("Graphics adapter", a);
    }
    line("Power", power());
    line("Recording", [get("res"), fps(&get("fps")), get("enc")].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(", "));
    // 4 Dec 2026: the setting above is what was asked for; these are what really gets recorded
    echo_core::recorder::log_flush();
    let log = std::fs::read_to_string(echo_core::recorder::log_path()).unwrap_or_default();
    line("Captured", last_capture(&log));
    line("Newest clip", newest_clip());
    line("Capture mode", crate::rec_core::rec().map(|r| r.mode.lock().map(|m| m.clone()).unwrap_or_default()).unwrap_or_default());
    line("Encoder", get("encn"));
    line("Sound", get("aud"));
    line("Encoder failures at start", get("encf"));
    line("Player decoding", get("pdec"));
    line("ffmpeg", ffmpeg());
    #[cfg(target_os = "linux")]
    line("gpu-screen-recorder", echo_core::gsrask::ask("gpu-screen-recorder", &["--version"], std::time::Duration::from_secs(10))
        .map(|s| s.out.lines().next().unwrap_or("").to_string()).unwrap_or_else(|no| format!("{no:?}"))); // NotStarted or Late
    let clips = crate::library::find_clips_dir();
    line("Clips folder", echo_core::recorder::free_space(&clips).map(|b| format!("{:.0} GB free", b as f64 / 1e9)).unwrap_or_default());
    let p = crate::perf::summary();
    if !p.is_empty() {
        o += &format!("Performance since the last report:\n{p}");
    }
    o
}

fn fps(f: &str) -> String {
    if f.is_empty() { String::new() } else { format!("{f} fps") }
}

/// "&a=1&b=x%20y" -> [(a, 1), (b, x y)]
fn decode(q: &str) -> Vec<(String, String)> {
    q.split('&')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| {
            let b = v.as_bytes();
            let mut out = Vec::with_capacity(b.len());
            let mut i = 0;
            while i < b.len() {
                match b[i] {
                    b'%' if i + 2 < b.len() => {
                        match std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()).ok_or(()) {
                            Ok(x) => {
                                out.push(x);
                                i += 3;
                                continue;
                            }
                            Err(_) => out.push(b'%'),
                        }
                    }
                    b'+' => out.push(b' '),
                    c => out.push(c),
                }
                i += 1;
            }
            (k.to_string(), String::from_utf8_lossy(&out).to_string())
        })
        .collect()
}

/// installer / portable on Windows; AppImage / Flatpak / tar.gz / hand build on Linux
fn install_kind() -> String {
    if option_env!("ECHO_VERSION").is_none() {
        return "built by hand".into();
    }
    #[cfg(windows)]
    {
        if crate::setup::can_self_update() { "installed".into() } else { "portable".into() }
    }
    #[cfg(target_os = "linux")]
    {
        if echo_core::linuxutil::in_flatpak() {
            "Flatpak".into()
        } else if std::env::var_os("APPIMAGE").is_some() {
            "AppImage".into()
        } else {
            "tar.gz".into()
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    String::new()
}

/// ", Wayland, KDE" (Linux) - the desktop decides how the screen and the hotkeys can be read
fn session() -> String {
    #[cfg(target_os = "linux")]
    {
        let v = |k: &str| std::env::var(k).unwrap_or_default();
        let mut s = String::new();
        for x in [v("XDG_SESSION_TYPE"), v("XDG_CURRENT_DESKTOP")] {
            if !x.is_empty() {
                s += &format!(", {x}");
            }
        }
        s
    }
    #[cfg(not(target_os = "linux"))]
    String::new()
}

fn free_ram() -> String {
    #[cfg(target_os = "linux")]
    {
        let kb: f64 = std::fs::read_to_string("/proc/meminfo")
            .unwrap_or_default()
            .lines()
            .find(|l| l.starts_with("MemAvailable:"))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0);
        format!("{:.1} GB", kb / 1048576.0)
    }
    #[cfg(windows)]
    // SAFETY: a zeroed status struct with dwLength set.
    unsafe {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut m) == 0 {
            return String::new();
        }
        format!("{:.1} GB", m.ullAvailPhys as f64 / 1073741824.0)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    String::new()
}

/// every graphics adapter, its driver and the monitors on it (refresh rate, HDR). Laptops with two graphics chips and
/// a monitor on the other one were the hardest reports to read without this.
fn adapters() -> Vec<String> {
    #[cfg(windows)]
    {
        let mut v = echo_core::gpuinfo::adapters_text();
        // the graphics chip Windows was told to give Echo (Settings > System > Display > Graphics)
        if let Some(p) = gpu_preference() {
            v.push(format!("Windows graphics setting for Echo: {p}"));
        }
        v
    }
    #[cfg(target_os = "linux")]
    {
        linux_adapters()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    Vec::new()
}

#[cfg(windows)]
fn gpu_preference() -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let exe = std::env::current_exe().ok()?.to_string_lossy().to_string();
    let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (k, v) = (w(r"Software\Microsoft\DirectX\UserGpuPreferences"), w(&exe));
    let mut buf = [0u16; 256];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: NUL-terminated key and value names; size tells Windows the buffer's length in bytes.
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr() as *mut _, &mut size) };
    if r != 0 {
        return None;
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..n]);
    Some(match s.split(';').find_map(|p| p.strip_prefix("GpuPreference=")) {
        Some("1") => "power saving".into(),
        Some("2") => "high performance".into(),
        Some("0") => "let Windows decide".into(),
        _ => s,
    })
}

#[cfg(target_os = "linux")]
fn linux_adapters() -> Vec<String> {
    let rd = |p: String| std::fs::read_to_string(p).unwrap_or_default().trim().to_string();
    let Ok(dir) = std::fs::read_dir("/sys/class/drm") else { return Vec::new() };
    let mut names: Vec<String> = dir.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    names.sort();
    let mut out = Vec::new();
    for card in names.iter().filter(|n| n.starts_with("card") && !n.contains('-')) {
        let dev = format!("/sys/class/drm/{card}/device");
        let id = format!("{}:{}", rd(format!("{dev}/vendor")).trim_start_matches("0x"), rd(format!("{dev}/device")).trim_start_matches("0x"));
        let driver = std::fs::read_link(format!("{dev}/driver")).ok().and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_string())).unwrap_or_default();
        let name = crate::specs::pci_label(&id);
        let boot = if rd(format!("{dev}/boot_vga")) == "1" { ", main" } else { "" };
        let mut mons = Vec::new();
        for n in names.iter().filter(|n| n.starts_with(&format!("{card}-"))) {
            if rd(format!("/sys/class/drm/{n}/status")) != "connected" {
                continue;
            }
            let mode = rd(format!("/sys/class/drm/{n}/modes")).lines().next().unwrap_or("").to_string();
            mons.push(format!("{} {mode}", n.trim_start_matches(&format!("{card}-"))));
        }
        let mons = if mons.is_empty() { "no monitor".to_string() } else { mons.join(", ") };
        out.push(format!("{card} {name} [{id}], driver {driver}{boot} - {mons}"));
    }
    out
}

/// "plugged in", "on battery, 54 %", "battery saver on" - laptops record slower on battery
fn power() -> String {
    #[cfg(windows)]
    // SAFETY: a zeroed status struct Windows fills.
    unsafe {
        use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        let mut s: SYSTEM_POWER_STATUS = std::mem::zeroed();
        if GetSystemPowerStatus(&mut s) == 0 {
            return String::new();
        }
        if s.BatteryFlag & 128 != 0 {
            return "desktop (no battery)".into();
        }
        let mut o = match s.ACLineStatus {
            0 => format!("on battery, {} %", s.BatteryLifePercent),
            1 => format!("plugged in, battery {} %", s.BatteryLifePercent),
            _ => "unknown".into(),
        };
        if s.SystemStatusFlag == 1 {
            o += ", battery saver on";
        }
        o
    }
    #[cfg(target_os = "linux")]
    {
        let rd = |p: String| std::fs::read_to_string(p).unwrap_or_default().trim().to_string();
        let mut bat = None;
        let mut mains = None;
        if let Ok(d) = std::fs::read_dir("/sys/class/power_supply") {
            for e in d.flatten() {
                let p = e.path().to_string_lossy().to_string();
                match rd(format!("{p}/type")).as_str() {
                    "Battery" if rd(format!("{p}/scope")) != "Device" => bat = Some((rd(format!("{p}/status")), rd(format!("{p}/capacity")))),
                    "Mains" => mains = Some(rd(format!("{p}/online")) == "1"),
                    _ => {}
                }
            }
        }
        let mut o = match (bat, mains) {
            (None, _) => "desktop (no battery)".to_string(),
            (Some((st, cap)), m) => {
                let on_bat = m == Some(false) || st == "Discharging";
                format!("{}, battery {cap} %", if on_bat { "on battery" } else { "plugged in" })
            }
        };
        // the power profile (power-profiles-daemon / the firmware's) and the processor's speed setting
        let prof = rd("/sys/firmware/acpi/platform_profile".into());
        if !prof.is_empty() {
            o += &format!(", profile {prof}");
        }
        let gov = rd("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor".into());
        if !gov.is_empty() {
            o += &format!(", CPU governor {gov}");
        }
        o
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    String::new()
}

/// the ffmpeg Echo records and saves with, and its version (some system ffmpeg builds miss options)
fn ffmpeg() -> String {
    let Some(p) = crate::sheets::ffmpeg() else { return "not found".into() };
    let v = first_line(&p.to_string_lossy(), &["-hide_banner", "-version"]);
    let v = v.split(" Copyright").next().unwrap_or("").trim().to_string();
    // its own copy or the system's - never the home folder's path
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_default();
    let place = if !home.is_empty() && p.starts_with(&home) { "Echo's copy".to_string() } else { p.to_string_lossy().to_string() };
    format!("{v} ({place})")
}

/// "2560x1440 -> 1920x1080 @144fps" from the recorder log's newest "capturing" line (Windows; "" when there is none)
fn last_capture(log: &str) -> String {
    log.lines()
        .rev()
        .find_map(|l| l.split_once("gpu: capturing ").map(|(_, r)| r.split(" (").next().unwrap_or(r).trim().to_string()))
        .unwrap_or_default()
}

/// size and frame rate of the newest clip in the clips folder (and its game folders): "1920x1080, 60 fps"
fn newest_clip() -> String {
    let dir = crate::library::find_clips_dir();
    let mut best: Option<(std::time::SystemTime, std::path::PathBuf)> = None;
    let mut look = |d: &std::path::Path| {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mp4")) {
                if let Ok(t) = e.metadata().and_then(|m| m.modified()) {
                    if best.as_ref().map_or(true, |(b, _)| t > *b) {
                        best = Some((t, p));
                    }
                }
            }
        }
    };
    look(&dir);
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            look(&e.path());
        }
    }
    let (Some((_, clip)), Some(ff)) = (best, crate::sheets::ffmpeg()) else { return String::new() };
    let (w, h, _, _) = crate::edrender::probe(&ff, &clip);
    if w == 0 {
        return String::new();
    }
    let fps = crate::edrender::probe_fps(&ff, &clip);
    let base = if fps > 0 { format!("{w}x{h}, {fps} fps") } else { format!("{w}x{h}") };
    // how evenly the frames come: a clip that plays in jerks shows it here without sending the file
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut c = std::process::Command::new(&ff);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    match echo_core::framesteps::clip_timing(c, &clip, 20) {
        Some(t) => format!("{base}; {t}"),
        None => base,
    }
}

fn first_line(exe: &str, args: &[&str]) -> String {
    let mut c = std::process::Command::new(exe);
    c.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c.output().ok().map(|o| String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("").to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_newest_capture_line() {
        let log = "gpu: capturing 2560x1440 -> 2560x1440 @60fps (zero-copy)\nsomething else\ngpu: capturing 3440x1440 -> 2580x1080 @144fps (read back for ffmpeg's encoder)\nsaved\n";
        assert_eq!(super::last_capture(log), "3440x1440 -> 2580x1080 @144fps");
        assert_eq!(super::last_capture("nothing here"), "");
    }

    #[test]
    fn decodes_the_specs_query() {
        let d = super::decode("&cpu=AMD%20Ryzen%207&fps=60&enc=AV1+hw&bad=%zz");
        assert_eq!(d[0], ("cpu".to_string(), "AMD Ryzen 7".to_string()));
        assert_eq!(d[1].1, "60");
        assert_eq!(d[2].1, "AV1 hw");
        assert_eq!(d[3].1, "%zz");
    }
}
