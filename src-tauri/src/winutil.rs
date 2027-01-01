//! Small Windows helpers: which game is in front, and short feedback sounds
//! played from Rust (work while Clipper is hidden / a fullscreen game has focus).

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND, MAX_PATH};
use windows::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_SYNC};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId};

/// (exe file stem, window title) of the foreground window.
pub fn foreground_app() -> Option<(String, String)> {
    // SAFETY: Win32 window and process calls with buffers sized for them; the process handle is closed below.
    unsafe {
        let hwnd: HWND = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut title = [0u16; 256];
        let n = GetWindowTextW(hwnd, &mut title);
        let title = String::from_utf16_lossy(&title[..n.max(0) as usize]);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; MAX_PATH as usize * 2];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        if !ok {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let stem = std::path::Path::new(&path).file_stem()?.to_string_lossy().to_string();
        Some((stem, title))
    }
}

/// One sound after the other: a second PlaySound in the same program cuts the first one off.
static PLAYING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Play a mono 16-bit WAV held in memory; blocks, so call it from a worker thread.
pub fn play_wav(wav: &[u8]) {
    let _one = PLAYING.lock();
    // SAFETY: SND_MEMORY | SND_SYNC: Windows reads the wav bytes only while this call runs, and the slice outlives it.
    unsafe {
        let _ = PlaySoundW(PCWSTR(wav.as_ptr() as *const u16), None, SND_MEMORY | SND_SYNC | SND_NODEFAULT);
    }
}

/// True if another Clipper is already running (named mutex). The first instance keeps the mutex for its lifetime.
pub fn already_running() -> bool {
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    // SAFETY: a named mutex with a static name; the handle is kept on purpose until Echo exits.
    unsafe {
        match CreateMutexW(None, true, windows::core::w!("Local\\ClipperSingleInstance")) {
            Ok(h) => {
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    // an open handle keeps the name alive: asked again later, I would see only myself
                    let _ = windows::Win32::Foundation::CloseHandle(h);
                    return true;
                }
                let _ = h; // never closed: held until Clipper exits
                false
            }
            // 17 Dec 2026 (bug hunt 2, W2): an Echo running as administrator holds a mutex a normal start may not open -
            // that's "access denied", not "not running". It started a second Echo on the same replay buffer.
            Err(e) => e.code() == windows::Win32::Foundation::E_ACCESSDENIED,
        }
    }
}

/// Bring the running Clipper's window to the front (it may be hidden in the tray).
pub fn show_existing() {
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW};
    // SAFETY: window calls on a handle FindWindowW just returned; a stale one only makes them fail.
    unsafe {
        if let Ok(h) = FindWindowW(None, windows::core::w!("Echo")) {
            let _ = ShowWindow(h, SW_SHOW);
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE); // only un-minimise; keeps it maximised
            }
            let _ = SetForegroundWindow(h);
        }
    }
}

/// Seconds since the last keyboard/mouse input anywhere on the PC.
/// true when `pid` most likely runs as administrator and Echo doesn't: Windows then hides that window's keys
/// from Echo's keyboard hook. A token a normal program can't read counts as admin (or a protected process).
pub fn elevated_vs_echo(pid: u32) -> bool {
    use windows::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: process calls on handles opened here and closed below.
    unsafe {
        if token_elevated(GetCurrentProcess()) == Some(true) { return false; }
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let r = token_elevated(h);
        let _ = CloseHandle(h);
        r.unwrap_or(true)
    }
}

/// Echo itself runs as administrator
pub fn echo_elevated() -> bool {
    // SAFETY: the current-process pseudo handle never needs closing.
    unsafe { token_elevated(windows::Win32::System::Threading::GetCurrentProcess()) == Some(true) }
}

/// Explorer runs with fewer rights than administrator ones (as it does unless UAC is off or it's the built-in
/// Administrator account). Can't tell = no.
pub fn explorer_is_lower() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};
    // SAFETY: the shell's window is only asked for its process; the handle opened here is closed below.
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(GetShellWindow(), Some(&mut pid));
        if pid == 0 { return false; }
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let r = token_elevated(h);
        let _ = CloseHandle(h);
        r == Some(false)
    }
}

/// The signed-in user is an administrator whose rights UAC holds back (a split token): asking for admin rights starts
/// Echo as the SAME user. A standard user's prompt asks for another account's password, and Echo then ran as that
/// account - its settings, an empty library, its Videos (16 Dec 2026, bug hunt A8).
pub fn admin_held_back() -> bool {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Security::{GetTokenInformation, TokenElevationType, TokenElevationTypeLimited, TOKEN_ELEVATION_TYPE, TOKEN_QUERY};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    // SAFETY: the current-process pseudo handle; the token opened here is closed before returning.
    unsafe {
        let mut t = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).is_err() {
            return false;
        }
        let mut e = TOKEN_ELEVATION_TYPE::default();
        let mut n = 0u32;
        let r = GetTokenInformation(t, TokenElevationType, Some(&mut e as *mut TOKEN_ELEVATION_TYPE as *mut core::ffi::c_void),
            std::mem::size_of::<TOKEN_ELEVATION_TYPE>() as u32, &mut n);
        let _ = CloseHandle(t);
        r.is_ok() && e == TokenElevationTypeLimited
    }
}

/// The number Windows gave this sign-in. Another one after signing out, a restart, and a shutdown with fast startup (there the clock since
/// the start runs on)
pub fn logon_id() -> Option<u64> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Security::{GetTokenInformation, TokenStatistics, TOKEN_QUERY, TOKEN_STATISTICS};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    // SAFETY: the current-process pseudo handle; the token opened here is closed before returning.
    unsafe {
        let mut t = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).ok()?;
        let mut s = TOKEN_STATISTICS::default();
        let mut n = 0u32;
        let r = GetTokenInformation(t, TokenStatistics, Some(&mut s as *mut TOKEN_STATISTICS as *mut core::ffi::c_void),
            std::mem::size_of::<TOKEN_STATISTICS>() as u32, &mut n);
        let _ = CloseHandle(t);
        r.is_ok().then_some(((s.AuthenticationId.HighPart as u32 as u64) << 32) | s.AuthenticationId.LowPart as u64)
    }
}

// SAFETY: callers pass a process handle that stays open through the call; the token opened here is closed inside.
unsafe fn token_elevated(p: windows::Win32::Foundation::HANDLE) -> Option<bool> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows::Win32::System::Threading::OpenProcessToken;
    let mut t = HANDLE::default();
    OpenProcessToken(p, TOKEN_QUERY, &mut t).ok()?;
    let mut e = TOKEN_ELEVATION::default();
    let mut n = 0u32;
    let r = GetTokenInformation(t, TokenElevation, Some(&mut e as *mut TOKEN_ELEVATION as *mut core::ffi::c_void),
        std::mem::size_of::<TOKEN_ELEVATION>() as u32, &mut n);
    let _ = CloseHandle(t);
    r.ok()?;
    Some(e.TokenIsElevated != 0)
}

pub fn idle_seconds() -> u64 {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    // SAFETY: GetLastInputInfo fills a struct with its size set.
    unsafe {
        let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        if GetLastInputInfo(&mut li).as_bool() {
            (GetTickCount().wrapping_sub(li.dwTime) / 1000) as u64
        } else {
            0
        }
    }
}

/// Make a window a non-activating, always-on-top tool window (the in-game "clip saved" popup):
/// showing it never takes focus away from the game.
pub fn make_overlay(hwnd: isize) {
    use windows::Win32::UI::WindowsAndMessaging::*;
    // SAFETY: style calls on the overlay window Echo made; a stale handle only makes them fail.
    unsafe {
        let h = HWND(hwnd as *mut core::ffi::c_void);
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        // without WS_EX_APPWINDOW (winit sets it on every top-level window): APPWINDOW wins over TOOLWINDOW and
        // kept the native popup in Alt+Tab as "Echo popup" (10 Nov 2026). Hidden while the style changes:
        // Windows only re-reads it for the taskbar / Alt+Tab list when the window is shown again (the caller shows it).
        let _ = ShowWindow(h, SW_HIDE);
        let ex = (ex & !(WS_EX_APPWINDOW.0 as isize)) | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0) as isize;
        SetWindowLongPtrW(h, GWL_EXSTYLE, ex);
        // 17 Dec 2026: the "Saving clip" popup was in clips, and while it faded the capture drew it as a black box (its
        // see-through edges and fade only blend on screen). Left out of every screen capture now, Echo's own too - on
        // screen it's unchanged. popupmark.rs: which Windows can do it, and why some need it set anew at each show.
        if crate::popupmark::marks(windows_build()) {
            let _ = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE);
        }
    }
}

/// Windows' build number (19045 = the last Windows 10), 0 = not known
pub fn windows_build() -> u32 {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    static BUILD: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *BUILD.get_or_init(|| {
        let (mut text, mut n) = ([0u16; 32], 64u32);
        // SAFETY: a fixed key and name; Windows fills at most `n` bytes of `text`.
        let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, windows::core::w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"), windows::core::w!("CurrentBuildNumber"),
            RRF_RT_REG_SZ, None, Some(text.as_mut_ptr() as *mut core::ffi::c_void), Some(&mut n)) };
        if r.is_err() { return 0; }
        String::from_utf16_lossy(&text).trim_end_matches('\0').parse().unwrap_or(0)
    })
}

/// Width and height of the main monitor in pixels
pub fn main_monitor_size() -> (i32, i32) {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    // SAFETY: no pointers; only reads two numbers.
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

/// What Windows says the user is doing (SHQueryUserNotificationState as a number, see notifystate.rs; 0 = no answer)
pub fn notify_state() -> i32 {
    // SAFETY: no arguments; only reads what Windows reports.
    unsafe { windows::Win32::UI::Shell::SHQueryUserNotificationState().map(|q| q.0).unwrap_or(0) }
}

/// Show without activating (keeps the game focused), or hide.
pub fn overlay_visible(hwnd: isize, on: bool) {
    use windows::Win32::UI::WindowsAndMessaging::*;
    // SAFETY: window calls on the overlay window Echo made; a stale handle only makes them fail.
    unsafe {
        let h = HWND(hwnd as *mut core::ffi::c_void);
        if on {
            let hidden = !IsWindowVisible(h).as_bool();
            let _ = SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            // off and on again while it's on screen, and still fully see-through (popup.rs): the same mark twice does nothing
            if hidden && crate::popupmark::each_show(windows_build()) {
                let _ = SetWindowDisplayAffinity(h, WDA_NONE);
                if let Err(e) = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE) {
                    crate::recorder::log_later(&format!("popup: Windows doesn't leave it out of recordings ({e})"));
                }
            }
        } else {
            let _ = ShowWindow(h, SW_HIDE);
        }
    }
}

/// The foreground window handle (0 = none) and whether a window handle is still valid.
pub fn foreground_hwnd() -> isize {
    // SAFETY: no arguments; only reads the foreground window.
    unsafe { GetForegroundWindow().0 as isize }
}
pub fn window_alive(hwnd: isize) -> bool {
    // SAFETY: IsWindow only checks a handle; a stale or zero one answers false.
    unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindow(HWND(hwnd as _)).as_bool() }
}
/// Is the window minimized (an exclusive-fullscreen game after alt-tab)? Its size then reads as a tiny title bar.
pub fn is_minimized(hwnd: isize) -> bool {
    // SAFETY: IsIconic only reads the window's state; a stale or zero handle just answers false
    unsafe { windows::Win32::UI::WindowsAndMessaging::IsIconic(HWND(hwnd as _)).as_bool() }
}
pub fn window_pid(hwnd: isize) -> u32 {
    let mut pid = 0u32;
    // SAFETY: reads the window's process id; a stale handle leaves pid at 0.
    unsafe { GetWindowThreadProcessId(HWND(hwnd as _), Some(&mut pid)) };
    pid
}

/// (pid, exe file stem, window title) of the foreground window.
pub fn foreground_pid() -> Option<(u32, String, String)> {
    // SAFETY: Win32 window and process calls with buffers sized for them; the process handle is closed below.
    unsafe {
        let hwnd: HWND = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let (stem, title) = foreground_app()?;
        Some((pid, stem, title))
    }
}

/// (pid, parent pid, exe name) of each program
pub type Procs = std::sync::Arc<Vec<(u32, u32, String)>>;
/// `processes`, at most `ms` old: the sound loop takes a new one every 2 s, and the watch loop took another at the same time (24 Dec 2026)
pub fn processes_within(ms: u64) -> Procs {
    static LAST: std::sync::Mutex<Option<(std::time::Instant, Procs)>> = std::sync::Mutex::new(None);
    let mut l = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, p)) = l.as_ref().filter(|(t, _)| t.elapsed().as_millis() < ms as u128) {
        return p.clone();
    }
    let p = Procs::new(processes());
    *l = Some((std::time::Instant::now(), p.clone()));
    p
}

/// All running processes: (pid, parent pid, lowercase exe file name like "discord.exe").
pub fn processes() -> Vec<(u32, u32, String)> {
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    let mut out = Vec::new();
    // SAFETY: a process snapshot with a dwSize-initialised entry; the snapshot is closed below.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            out.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase()));
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

/// 8 Dec 2026 (a player: "a way to record without the yellow border" - before, SetIsBorderRequired(false) failed
/// quietly). Ask Windows once for capture without the yellow border (GraphicsCaptureAccessKind::Borderless; a desktop app gets it
/// without a prompt). The answer is logged; refused or an older Windows = the border stays.
pub fn borderless_capture_access() {
    static ASKED: std::sync::Once = std::sync::Once::new();
    ASKED.call_once(|| {
        // 8 Dec 2026: asked on its own thread and waited for 1 s at most - nobody had seen Windows answer yet, and a
        // question that never came back must not keep recording from starting (the border just stays then)
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            use windows::Graphics::Capture::{GraphicsCaptureAccess, GraphicsCaptureAccessKind};
            let r = GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless).and_then(|op| op.get());
            match r {
                Ok(s) => crate::recorder::log_line(&format!("gpu: borderless capture: {s:?}")),
                Err(e) => crate::recorder::log_line(&format!("gpu: borderless capture: not available ({})", e.message())),
            }
            let _ = tx.send(());
        });
        if rx.recv_timeout(std::time::Duration::from_secs(1)).is_err() {
            crate::recorder::log_line("gpu: borderless capture: no answer from Windows in 1 s - recording with the border");
        }
    });
}

/// Programs with a window you can see or have minimised, for Settings > Games > Add a game: (pid, exe stem, title of
/// its biggest window), one per program.
pub fn open_windows() -> Vec<(u32, String, String)> {
    use std::collections::HashMap;
    use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowRect, IsIconic, IsWindowVisible};
    // SAFETY: called by EnumWindows with the LPARAM below, a pointer to the live `wins` Vec
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let v = &mut *(l.0 as *mut Vec<(isize, u32, i64)>);
        if IsWindowVisible(h).as_bool() {
            let mut r = RECT::default();
            let area = if GetWindowRect(h, &mut r).is_ok() { (r.right - r.left) as i64 * (r.bottom - r.top) as i64 } else { 0 };
            // a minimised window is tiny but counts (the game behind Echo's window)
            if area >= 320 * 240 || IsIconic(h).as_bool() {
                let mut pid = 0u32;
                GetWindowThreadProcessId(h, Some(&mut pid));
                v.push((h.0 as isize, pid, area.max(1)));
            }
        }
        BOOL(1)
    }
    let mut wins: Vec<(isize, u32, i64)> = Vec::new();
    // SAFETY: `each` only casts the LPARAM back to this Vec, which outlives the EnumWindows call
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut wins as *mut _ as isize));
    }
    let names: HashMap<u32, String> = processes().into_iter().map(|(p, _, n)| (p, n)).collect();
    let mut best: HashMap<u32, (i64, isize)> = HashMap::new();
    for (h, pid, area) in wins {
        let e = best.entry(pid).or_insert((0, h));
        if area > e.0 {
            *e = (area, h);
        }
    }
    let mut out = Vec::new();
    for (pid, (_, h)) in best {
        let Some(n) = names.get(&pid) else { continue };
        let mut title = [0u16; 256];
        // SAFETY: h came from EnumWindows just now; a window closed meanwhile only gives an empty title
        let len = unsafe { GetWindowTextW(HWND(h as _), &mut title) };
        let title = String::from_utf16_lossy(&title[..len.max(0) as usize]);
        if title.trim().is_empty() {
            continue; // tool windows and hidden helpers
        }
        let stem = n.strip_suffix(".exe").or_else(|| n.strip_suffix(".EXE")).unwrap_or(n).to_string();
        out.push((pid, stem, title));
    }
    out
}

/// VR (Quest Link / Air Link, SteamVR, Virtual Desktop): the game draws into the headset and the monitor
/// shows the desktop, but the game's own PC window shows the player's view (that's what Moments records).
/// When a VR runtime runs: the biggest visible window of a process that loaded a VR library.
/// Returns (pid, window, exe stem, window title). Cheap when no VR runtime runs (one process list).
pub fn vr_game() -> Option<(u32, isize, String, String)> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::Instant;
    use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowRect, IsIconic, IsWindowVisible};
    const RUNTIMES: &[&str] = &["vrserver.exe", "vrcompositor.exe", "ovrserver_x64.exe", "virtualdesktop.streamer.exe"];
    // runtimes, their helpers and launchers are never "the game"
    const SKIP: &[&str] = &["vrserver.exe", "vrcompositor.exe", "vrmonitor.exe", "vrdashboard.exe", "vrwebhelper.exe",
        "vrstartup.exe", "vrserverhelper.exe", "vrprismhost.exe", "ovrserver_x64.exe", "ovrserverhelper_x64.exe",
        "oculusclient.exe", "oculusdash.exe", "oculusmirror.exe", "ovrredir.exe", "virtualdesktop.streamer.exe",
        "virtualdesktop.server.exe", "steam.exe", "steamwebhelper.exe", "echo.exe", "explorer.exe"];
    let procs = processes_within(2500);
    if !procs.iter().any(|(_, _, n)| RUNTIMES.contains(&n.as_str())) {
        return None;
    }
    let names: HashMap<u32, String> = procs.iter().map(|(p, _, n)| (*p, n.clone())).collect();
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let v = &mut *(l.0 as *mut Vec<(isize, u32, i64)>);
        if IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() {
            let mut r = RECT::default();
            if GetWindowRect(h, &mut r).is_ok() {
                let area = (r.right - r.left) as i64 * (r.bottom - r.top) as i64;
                if area >= 320 * 240 {
                    let mut pid = 0u32;
                    GetWindowThreadProcessId(h, Some(&mut pid));
                    v.push((h.0 as isize, pid, area));
                }
            }
        }
        BOOL(1)
    }
    let mut wins: Vec<(isize, u32, i64)> = Vec::new();
    // SAFETY: the callback gets a pointer to `wins`, which outlives EnumWindows (it returns only after the last callback).
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut wins as *mut _ as isize));
    }
    // pid -> (uses VR, checked at, looks so far / None = it refused); recorder::vr_look_again says when to look again
    static CACHE: Mutex<Option<HashMap<u32, (bool, Instant, Option<u8>)>>> = Mutex::new(None);
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let cache = guard.get_or_insert_with(HashMap::new);
    cache.retain(|p, _| names.contains_key(p));
    let me = std::process::id();
    let mut best: Option<(i64, u32, isize)> = None;
    for (h, pid, area) in wins {
        if pid == me {
            continue;
        }
        let Some(n) = names.get(&pid) else { continue };
        if SKIP.contains(&n.as_str()) {
            continue;
        }
        let look = |n: u8| uses_vr(pid).map_or((false, Instant::now(), None), |u| (u, Instant::now(), Some(n)));
        let e = cache.entry(pid).or_insert_with(|| look(1));
        if crate::recorder::vr_look_again(e.0, e.2, e.1.elapsed().as_secs()) {
            *e = look(e.2.unwrap_or(0) + 1);
        }
        if e.0 && best.map_or(true, |b| area > b.0) {
            best = Some((area, pid, h));
        }
    }
    drop(guard);
    let (_, pid, h) = best?;
    let mut title = [0u16; 256];
    // SAFETY: GetWindowTextW writes at most title.len() characters.
    let n = unsafe { GetWindowTextW(HWND(h as _), &mut title) };
    let title = String::from_utf16_lossy(&title[..n.max(0) as usize]);
    let stem = names.get(&pid).map(|n| n.trim_end_matches(".exe").to_string()).unwrap_or_default();
    Some((pid, h, stem, title))
}

/// The process loaded OpenVR / OpenXR / the Oculus runtime (= it's a VR app). None = it can't be looked at.
fn uses_vr(pid: u32) -> Option<bool> {
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, MODULEENTRY32W, TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32,
    };
    const LIBS: &[&str] = &["openvr_api.dll", "openxr_loader.dll", "libovrrt64_1.dll", "libovrrt32_1.dll", "vrclient_x64.dll", "vrclient.dll"];
    // SAFETY: a module snapshot with a dwSize-initialised entry; the snapshot is closed below.
    unsafe {
        // fails for protected (anti-cheat) processes -> not detected, fine
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid) else { return None };
        let mut e = MODULEENTRY32W { dwSize: std::mem::size_of::<MODULEENTRY32W>() as u32, ..Default::default() };
        let mut ok = Module32FirstW(snap, &mut e).is_ok();
        let mut found = false;
        while ok {
            let n = e.szModule.iter().position(|&c| c == 0).unwrap_or(e.szModule.len());
            if LIBS.contains(&String::from_utf16_lossy(&e.szModule[..n]).to_lowercase().as_str()) {
                found = true;
                break;
            }
            ok = Module32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
        Some(found)
    }
}

/// Per-app audio (process loopback, Windows 10 2004+): pushes the sound of `pid` and its child
/// processes into `push` as f32 interleaved at `rate`/`ch` until `stop` is set.
pub fn app_loopback(pid: u32, rate: u32, ch: u16, stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
                    mut push: impl FnMut(&[f32])) -> Result<(), String> {
    use wasapi::*;
    let _ = initialize_mta();
    let fmt = WaveFormat::new(32, 32, &SampleType::Float, rate as usize, ch as usize, None);
    let mut client = AudioClient::new_application_loopback_client(pid, true).map_err(|e| e.to_string())?;
    client
        .initialize_client(&fmt, &Direction::Capture, &StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 1_000_000 })
        .map_err(|e| e.to_string())?;
    read_events(&client, &stop, 200, &mut push)
}

/// 8 Dec 2026: the microphone opened as a voice-call stream (Windows' Communications category), the way Discord
/// opens it. A player's onboard mic (Windows 11 25H2) gave Echo's plain stream nothing but zeros while Discord heard
/// it; Windows runs a voice-call stream through another processing chain. Windows can turn everything else down while such
/// a stream is open ("Communications" in its sound settings). Windows 11 lets one stream ask for that not to happen, and
/// `calm` hears before the first sound whether it took it: Windows 10 has no such wish, so there a stream that is only
/// compared stays open for a short time (recorder/micwatch.rs). `name` = the device's name, "" = Windows' default
/// voice-call mic. Pushes f32 at `rate`/`ch` until `stop`.
pub fn mic_voice(name: &str, rate: u32, ch: u16, stop: &std::sync::atomic::AtomicBool, calm: impl FnOnce(bool), mut push: impl FnMut(&[f32])) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    use windows::core::HSTRING;
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    let e = |e: windows::core::Error| e.message().to_string();
    // the device's id through wasapi (it matches names the way cpal does), opened here with windows-rs
    let id = if name.is_empty() {
        None
    } else {
        let _ = wasapi::initialize_mta();
        let d = wasapi::DeviceCollection::new(&wasapi::Direction::Capture).and_then(|c| c.get_device_with_name(name)).map_err(|e| e.to_string())?;
        Some(d.get_id().map_err(|e| e.to_string())?)
    };
    // SAFETY: COM calls on this thread's own objects; the capture buffer is read only between GetBuffer and
    // ReleaseBuffer, for the frames GetBuffer reported, in the 32-bit float format asked for in Initialize
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(e)?;
        let dev = match &id {
            Some(id) => en.GetDevice(&HSTRING::from(id.as_str())).map_err(e)?,
            None => en.GetDefaultAudioEndpoint(eCapture, eCommunications).map_err(e)?,
        };
        let client: IAudioClient2 = dev.Activate(CLSCTX_ALL, None).map_err(e)?;
        let props = AudioClientProperties {
            cbSize: std::mem::size_of::<AudioClientProperties>() as u32,
            eCategory: AudioCategory_Communications,
            ..Default::default()
        };
        client.SetClientProperties(&props).map_err(e)?;
        let fmt = WAVEFORMATEX {
            wFormatTag: 3, // WAVE_FORMAT_IEEE_FLOAT
            nChannels: ch,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate * ch as u32 * 4,
            nBlockAlign: ch * 4,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 1_000_000, 0, &fmt, None).map_err(e)?;
        let ev = CreateEventW(None, false, false, None).map_err(e)?;
        client.SetEventHandle(ev).map_err(e)?;
        let cap: IAudioCaptureClient = client.GetService().map_err(e)?;
        calm(client.GetService::<IAudioClientDuckingControl>()
            .and_then(|d| d.SetDuckingOptionsForCurrentStream(AUDIO_DUCKING_OPTIONS_DO_NOT_DUCK_OTHER_STREAMS)).is_ok());
        client.Start().map_err(e)?;
        let mut samples: Vec<f32> = Vec::new();
        let res = 'run: loop {
            if stop.load(Ordering::Relaxed) {
                break Ok(());
            }
            let _ = WaitForSingleObject(ev, 200);
            loop {
                match cap.GetNextPacketSize() {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(x) => break 'run Err(e(x)),
                }
                let (mut p, mut frames, mut fl) = (std::ptr::null_mut::<u8>(), 0u32, 0u32);
                if let Err(x) = cap.GetBuffer(&mut p, &mut frames, &mut fl, None, None) {
                    break 'run Err(e(x));
                }
                let n = frames as usize * ch as usize;
                samples.clear();
                if fl & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null() {
                    samples.resize(n, 0.0);
                } else {
                    samples.extend_from_slice(std::slice::from_raw_parts(p as *const f32, n));
                }
                let _ = cap.ReleaseBuffer(frames);
                push(&samples);
            }
        };
        let _ = client.Stop();
        let _ = windows::Win32::Foundation::CloseHandle(ev);
        res
    }
}

/// The capture loop of app_loopback and mic_voice: waits for Windows' event, hands every packet to `push` as f32
/// (a packet marked silent as zeros) until `stop` is set.
fn read_events(client: &wasapi::AudioClient, stop: &std::sync::atomic::AtomicBool, wait_ms: u32, push: &mut impl FnMut(&[f32])) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    let ev = client.set_get_eventhandle().map_err(|e| e.to_string())?;
    let cap = client.get_audiocaptureclient().map_err(|e| e.to_string())?;
    client.start_stream().map_err(|e| e.to_string())?;
    let mut bytes: std::collections::VecDeque<u8> = std::collections::VecDeque::new();
    let mut samples: Vec<f32> = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        let _ = ev.wait_for_event(wait_ms); // no event while the app is silent - that's fine
        loop {
            match cap.get_next_packet_size() {
                Ok(Some(n)) if n > 0 => {}
                Ok(_) => break,
                Err(e) => {
                    let _ = client.stop_stream();
                    return Err(e.to_string());
                }
            }
            bytes.clear();
            let info = cap.read_from_device_to_deque(&mut bytes).map_err(|e| e.to_string())?;
            samples.clear();
            if info.flags.silent {
                samples.resize(bytes.len() / 4, 0.0);
            } else {
                let (a, b) = bytes.as_slices();
                let mut all = Vec::with_capacity(a.len() + b.len());
                all.extend_from_slice(a);
                all.extend_from_slice(b);
                samples.extend(all.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])));
            }
            push(&samples);
        }
    }
    let _ = client.stop_stream();
    Ok(())
}

/// 18 Nov 2026: every audio session PLAYING right now on any output device: (process id, on the default output
/// device = the one Echo records as "desktop"). None = COM failed. One pass over the devices, no per-app work.
/// Sebas: Discord set to his headset while Windows' default was FxSound - Discord was on its own track but
/// missing from the mix the player plays.
/// `rec` = the output device desktop sound is recorded from ("" = the default, recorder/outdev.rs): `true` = plays there
pub fn audio_sessions(rec: &str) -> Option<Vec<(u32, bool)>> {
    let def = match device_id(rec) { Some(id) => id, None => default_render_id()? };
    Some(playing_sessions()?.into_iter().map(|(pid, id)| (pid, id == def)).collect())
}

/// 15 Dec 2026: the processes playing on the output device named `dev` right now (recorder/gamevoice.rs).
/// None = COM failed or no device by that name.
pub fn sessions_on(dev: &str) -> Option<Vec<u32>> {
    let id = device_id(dev)?;
    Some(playing_sessions()?.into_iter().filter(|(_, d)| *d == id).map(|(pid, _)| pid).collect())
}

/// the id of the output device with this name ("" or not found = None)
fn device_id(name: &str) -> Option<String> {
    (!name.is_empty()).then(|| wasapi::DeviceCollection::new(&wasapi::Direction::Render).and_then(|c| c.get_device_with_name(name)).ok().and_then(|d| d.get_id().ok())).flatten()
}

/// id of Windows' default output device
fn default_render_id() -> Option<String> {
    use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED};
    // SAFETY: COM calls on objects made here; the id string from GetId is freed once with CoTaskMemFree.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let p = en.GetDefaultAudioEndpoint(eRender, eConsole).ok()?.GetId().ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

/// What the microphone `name` is connected with, and whether it's part of the same device as Windows' default speakers
/// (recorder/handsfree.rs). None = Windows doesn't say.
pub fn mic_bus(name: &str) -> Option<crate::recorder::handsfree::Mic> {
    use windows::core::{GUID, HSTRING};
    use windows::Win32::Media::Audio::{eConsole, eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ};
    use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
    use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
    // DEVPKEY_Device_EnumeratorName and DEVPKEY_Device_ContainerId
    const BUS: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 24 };
    const DEVICE: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c), pid: 2 };
    let id = wasapi::DeviceCollection::new(&wasapi::Direction::Capture).and_then(|c| c.get_device_with_name(name)).ok()?.get_id().ok()?;
    // SAFETY: COM calls on objects made here; each string from PropVariantToStringAlloc is freed once with CoTaskMemFree.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let of = |d: &IMMDevice, key: &PROPERTYKEY| -> Option<String> {
            let p = PropVariantToStringAlloc(&d.OpenPropertyStore(STGM_READ).ok()?.GetValue(key).ok()?).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            s
        };
        let mic = en.GetDevice(&HSTRING::from(id.as_str())).ok()?;
        let sound = en.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        Some(crate::recorder::handsfree::Mic { bus: of(&mic, &BUS)?, mic_in: of(&mic, &DEVICE).unwrap_or_default(), sound_in: of(&sound, &DEVICE).unwrap_or_default() })
    }
}

/// (process id, output device id) of every audio session playing right now. None = COM failed.
fn playing_sessions() -> Option<Vec<(u32, String)>> {
    use windows::core::Interface;
    use windows::Win32::Media::Audio::{
        AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
        eRender, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED};
    // SAFETY: COM audio calls on objects made here; the id string from GetId is freed once with CoTaskMemFree.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let id_of = |d: &IMMDevice| -> Option<String> {
            let p = d.GetId().ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            s
        };
        let coll = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).ok()?;
        let mut v = Vec::new();
        for i in 0..coll.GetCount().unwrap_or(0) {
            let Ok(dev) = coll.Item(i) else { continue };
            let Some(id) = id_of(&dev) else { continue };
            let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
            let Ok(list) = mgr.GetSessionEnumerator() else { continue };
            for j in 0..list.GetCount().unwrap_or(0) {
                let Ok(ctl) = list.GetSession(j) else { continue };
                if ctl.GetState().ok() != Some(AudioSessionStateActive) {
                    continue;
                }
                let Ok(c2) = ctl.cast::<IAudioSessionControl2>() else { continue };
                if let Ok(pid) = c2.GetProcessId() {
                    v.push((pid, id.clone()));
                }
            }
        }
        Some(v)
    }
}

/// 29 Nov 2026: process ids with an ACTIVE capture session (using a microphone right now) on any input device - for
/// "Games + voice calls". None = COM failed.
pub fn capture_session_pids() -> Option<Vec<u32>> {
    use windows::core::Interface;
    use windows::Win32::Media::Audio::{
        eCapture, AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator,
        DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
    // SAFETY: COM audio calls on objects made here.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let coll = en.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE).ok()?;
        let mut v = Vec::new();
        for i in 0..coll.GetCount().unwrap_or(0) {
            let Ok(dev) = coll.Item(i) else { continue };
            let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
            let Ok(list) = mgr.GetSessionEnumerator() else { continue };
            for j in 0..list.GetCount().unwrap_or(0) {
                let Ok(ctl) = list.GetSession(j) else { continue };
                if ctl.GetState().ok() != Some(AudioSessionStateActive) {
                    continue;
                }
                let Ok(c2) = ctl.cast::<IAudioSessionControl2>() else { continue };
                if let Ok(pid) = c2.GetProcessId() {
                    v.push(pid);
                }
            }
        }
        Some(v)
    }
}

/// Full exe path of a process.
pub fn exe_path(pid: u32) -> Option<String> {
    // SAFETY: the handle is opened and closed here; len tells Windows the buffer's size and comes back as the length.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; MAX_PATH as usize * 2];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// The exe's version info says it is Echo (ProductName "Echo", set by prototype-native/build.rs) -, 11 Nov 2026:
/// a copy of Echo under another file name (a test copy, a renamed portable exe) was taken for a game when maximised.
pub fn exe_is_echo(exe: &str) -> bool {
    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    let w: Vec<u16> = exe.encode_utf16().chain(std::iter::once(0)).collect();
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    // SAFETY: buf is the size GetFileVersionInfoSizeW asked for; VerQueryValueW points inside buf, and each slice keeps to the length it gave.
    unsafe {
        let n = GetFileVersionInfoSizeW(PCWSTR(w.as_ptr()), None);
        if n == 0 {
            return false;
        }
        let mut buf = vec![0u8; n as usize];
        if GetFileVersionInfoW(PCWSTR(w.as_ptr()), 0, n, buf.as_mut_ptr() as *mut _).is_err() {
            return false;
        }
        let (mut p, mut len): (*mut std::ffi::c_void, u32) = (std::ptr::null_mut(), 0);
        let q = wide("\\VarFileInfo\\Translation");
        let mut langs: Vec<(u16, u16)> = vec![];
        if VerQueryValueW(buf.as_ptr() as *const _, PCWSTR(q.as_ptr()), &mut p, &mut len).as_bool() && !p.is_null() {
            let words = std::slice::from_raw_parts(p as *const u16, (len / 2) as usize);
            langs = words.chunks_exact(2).map(|c| (c[0], c[1])).collect();
        }
        if langs.is_empty() {
            langs.push((0x0409, 0x04b0));
        }
        for (l, c) in langs {
            let key = wide(&format!("\\StringFileInfo\\{l:04x}{c:04x}\\ProductName"));
            if VerQueryValueW(buf.as_ptr() as *const _, PCWSTR(key.as_ptr()), &mut p, &mut len).as_bool() && !p.is_null() && len > 0 {
                let s = String::from_utf16_lossy(std::slice::from_raw_parts(p as *const u16, len as usize));
                if s.trim_end_matches('\0').trim() == "Echo" {
                    return true;
                }
            }
        }
        false
    }
}

/// Is this process still running?
pub fn pid_alive(pid: u32) -> bool {
    use windows::Win32::System::Threading::GetExitCodeProcess;
    // SAFETY: a handle opened and closed here.
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code).is_ok();
        let _ = CloseHandle(h);
        ok && code == 259 // STILL_ACTIVE
    }
}

/// Play a .wav file (custom sounds); blocks, so call it from a worker thread.
pub fn play_file(path: &str) {
    use windows::Win32::Media::Audio::SND_FILENAME;
    let w: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let _one = PLAYING.lock();
    // SAFETY: the path is NUL-terminated and lives through the synchronous call.
    unsafe {
        let _ = PlaySoundW(PCWSTR(w.as_ptr()), None, SND_FILENAME | SND_SYNC | SND_NODEFAULT);
    }
}

/// Free bytes on the drive that holds `dir` (0 if unknown).
pub fn disk_free(dir: &str) -> u64 {
    let w: Vec<u16> = dir.encode_utf16().chain(std::iter::once(0)).collect();
    let mut free = 0u64;
    // SAFETY: the path is NUL-terminated and lives through the call.
    unsafe {
        let _ = windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(PCWSTR(w.as_ptr()), Some(&mut free), None, None);
    }
    free
}

/// Size of a window in pixels (0,0 if it's gone).
pub fn window_size(hwnd: isize) -> (i32, i32) {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    // SAFETY: GetWindowRect on a handle checked for 0; a stale one only fails.
    unsafe {
        let mut r = RECT::default();
        if hwnd == 0 || GetWindowRect(HWND(hwnd as *mut core::ffi::c_void), &mut r).is_err() {
            return (0, 0);
        }
        (r.right - r.left, r.bottom - r.top)
    }
}

/// A monitor-sized window counts as a game's full screen only when it is not a normal maximised desktop window.
/// Maximised apps cover a monitor that has no taskbar (1 Jan 2027: on the second screen, Cursor filled the
/// monitor and Echo wrote it into games.json under the window title "Grok Build").
pub fn looks_like_game_fullscreen(covers_monitor: bool, zoomed: bool, caption: bool) -> bool {
    covers_monitor && !zoomed && !caption
}

/// Does the foreground window look like a fullscreen or borderless game?
/// Covering the monitor is not enough: a maximised desktop window does that on a screen with no taskbar.
pub fn foreground_fullscreen() -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, GetWindowRect, IsZoomed, GWL_STYLE, WS_CAPTION};
    // SAFETY: window and monitor calls with structs Windows fills in.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return false;
        }
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_err() {
            return false;
        }
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(mon, &mut mi).as_bool() {
            return false;
        }
        let m = mi.rcMonitor;
        let covers = r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom;
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        looks_like_game_fullscreen(covers, IsZoomed(hwnd).as_bool(), style & WS_CAPTION.0 != 0)
    }
}

/// Second launch -> ask the running Echo to show itself (through Tauri, so its window state stays right).
/// Returns false if no Echo is listening (older version): then fall back to show_existing().
pub fn signal_show() -> bool {
    use windows::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};
    // SAFETY: an event opened by name and closed here.
    unsafe {
        match OpenEventW(EVENT_MODIFY_STATE, false, windows::core::w!("Local\\EchoShowWindow")) {
            Ok(h) => {
                let ok = SetEvent(h).is_ok();
                let _ = windows::Win32::Foundation::CloseHandle(h);
                ok
            }
            Err(_) => false,
        }
    }
}

/// Running Echo: call `cb` whenever another launch asks to show the window.
pub fn listen_show(cb: impl Fn() + Send + 'static) {
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};
    // SAFETY: the event lives as long as this thread, which only waits on it.
    std::thread::spawn(move || unsafe {
        let Ok(h) = CreateEventW(None, false, false, windows::core::w!("Local\\EchoShowWindow")) else { return };
        loop {
            if WaitForSingleObject(h, INFINITE) != windows::Win32::Foundation::WAIT_OBJECT_0 {
                return;
            }
            cb();
        }
    });
}

// ---------- native replacements for the old PowerShell / reg.exe calls ----------
// (PowerShell one-liners that kill processes, elevate and edit the registry look like malware to
// antivirus heuristics; these do the same through normal Windows functions.)

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Move a file to the Recycle Bin (no dialogs). true = gone.
pub fn recycle(path: &str) -> bool {
    // 16 Dec 2026: never a quiet delete for good (recyclebin.rs; delete_clip says why first)
    if crate::recyclebin::bin_refuses(std::path::Path::new(path)).is_some() {
        return false;
    }
    use windows::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE, SHFILEOPSTRUCTW};
    // pFrom must end with two NULs
    // (and it takes no "/", which a clips folder typed as D:/Clips has)
    let mut from: Vec<u16> = path.replace('/', "\\").encode_utf16().collect();
    from.extend([0, 0]);
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16,
        ..Default::default()
    };
    // SAFETY: the path list in `op` is double-NUL-terminated and lives through the call.
    let r = unsafe { SHFileOperationW(&mut op) };
    r == 0 && !op.fAnyOperationsAborted.as_bool() && !std::path::Path::new(path).exists()
}

/// Put data on the clipboard (several formats at once). Retries a few times if another app holds it.
fn set_clipboard(items: Vec<(u32, Vec<u8>)>) -> bool {
    use windows::Win32::Foundation::{HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    // SAFETY: each block is locked, filled with exactly data.len() bytes and unlocked before the clipboard owns it; the clipboard is closed once.
    unsafe {
        let mut opened = false;
        for _ in 0..10 {
            if OpenClipboard(HWND::default()).is_ok() {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        if !opened {
            return false;
        }
        let _ = EmptyClipboard();
        let mut ok = true;
        for (fmt, data) in items {
            let Ok(h): Result<HGLOBAL, _> = GlobalAlloc(GMEM_MOVEABLE, data.len()) else { ok = false; continue };
            let p = GlobalLock(h) as *mut u8;
            if p.is_null() {
                ok = false;
                continue;
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            let _ = GlobalUnlock(h);
            ok &= SetClipboardData(fmt, HANDLE(h.0)).is_ok();
        }
        let _ = CloseClipboard();
        ok
    }
}

/// Copy files to the clipboard like Explorer's Ctrl+C (paste into Discord, folders…).
pub fn clipboard_files(paths: &[&str]) -> bool {
    use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
    use windows::Win32::System::Ole::CF_HDROP;
    // DROPFILES header (20 bytes): offset of the file list, pt x/y, fNC, fWide = 1; then NUL-separated
    // UTF-16 paths ending with an extra NUL
    let mut d: Vec<u8> = Vec::new();
    d.extend(20u32.to_le_bytes());
    d.extend(0i32.to_le_bytes());
    d.extend(0i32.to_le_bytes());
    d.extend(0u32.to_le_bytes());
    d.extend(1u32.to_le_bytes());
    for p in paths {
        for c in p.encode_utf16().chain(std::iter::once(0)) {
            d.extend(c.to_le_bytes());
        }
    }
    d.extend(0u16.to_le_bytes());
    // SAFETY: the format name is NUL-terminated and lives through the call.
    let effect = unsafe { RegisterClipboardFormatW(PCWSTR(wide("Preferred DropEffect").as_ptr())) };
    set_clipboard(vec![(CF_HDROP.0 as u32, d), (effect, 1u32.to_le_bytes().to_vec())]) // 1 = copy
}

/// Put text on the clipboard.
pub fn clipboard_text(text: &str) -> bool {
    use windows::Win32::System::Ole::CF_UNICODETEXT;
    let d: Vec<u8> = text.encode_utf16().chain(std::iter::once(0)).flat_map(|c| c.to_le_bytes()).collect();
    set_clipboard(vec![(CF_UNICODETEXT.0 as u32, d)])
}

/// Open a link in the default browser the normal Windows way (ShellExecute "open"), instead of
/// starting rundll32 - antivirus heuristics treat rundll32 launches from unsigned apps as suspicious.
pub fn open_url(url: &str) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let (verb, file) = (wide("open"), wide(url));
    // SAFETY: every string is NUL-terminated and lives through the call.
    let h = unsafe { ShellExecuteW(HWND::default(), PCWSTR(verb.as_ptr()), PCWSTR(file.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    h.0 as isize > 32
}

/// Start a program with admin rights (Windows shows its permission prompt).
/// wait = true: waits and returns the exit code; false: returns Some(0) once it started. None = declined / failed.
pub fn run_elevated(exe: &str, args: &str, wait: bool) -> Option<i32> {
    elevated(exe, args, wait, false)
}

/// Echo itself with admin rights, its window shown: SW_HIDE in the start info hid the new Echo's first window too
/// (16 Dec 2026, bug hunt A9)
pub fn run_elevated_shown(exe: &str, args: &str) -> Option<i32> {
    elevated(exe, args, false, true)
}

fn elevated(exe: &str, args: &str, wait: bool, show: bool) -> Option<i32> {
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};
    let (verb, file, params) = (wide("runas"), wide(exe), wide(args));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: if show { SW_SHOWNORMAL.0 } else { SW_HIDE.0 },
        ..Default::default()
    };
    // SAFETY: `info` and its strings live through the call; the process handle is closed below.
    unsafe {
        ShellExecuteExW(&mut info).ok()?;
        if info.hProcess.is_invalid() {
            return Some(0);
        }
        let mut code = 0u32;
        if wait {
            WaitForSingleObject(info.hProcess, INFINITE);
            let _ = GetExitCodeProcess(info.hProcess, &mut code);
        }
        let _ = CloseHandle(info.hProcess);
        Some(code as i32)
    }
}

/// Windows Security's "Controlled folder access" (ransomware protection) is on: it blocks programs it doesn't know -
/// Echo's ffmpeg - from writing into Videos, Documents and Pictures (16 Dec 2026, bug hunt R20).
/// The switch a company's policy sets, and the one of this PC; what they mean together: recorder/joinwhy.rs.
pub fn folder_protection() -> (Option<u32>, Option<u32>) {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD};
    let name = wide("EnableControlledFolderAccess");
    let read = |key: &str| {
        let key = wide(key);
        let mut v = 0u32;
        let mut n = 4u32;
        // SAFETY: a DWORD read into `v`, whose size `n` says; the strings live through the call.
        let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as *mut core::ffi::c_void), Some(&mut n)) };
        r.is_ok().then_some(v)
    };
    (read(r"SOFTWARE\Policies\Microsoft\Windows Defender\Windows Defender Exploit Guard\Controlled Folder Access"),
        read(r"SOFTWARE\Microsoft\Windows Defender\Windows Defender Exploit Guard\Controlled Folder Access"))
}

/// What stands in HKCU\...\Run under this name; None = nothing there. One that can't be read as text comes back empty, so it's written anew.
fn run_entry(name: &str) -> Option<String> {
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let (sub, name) = (wide(r"Software\Microsoft\Windows\CurrentVersion\Run"), wide(name));
    let mut text = [0u16; 2048];
    let mut n = std::mem::size_of_val(&text) as u32;
    // SAFETY: Windows writes at most `n` bytes into `text`, which is that long; the strings live through the call.
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), PCWSTR(name.as_ptr()), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr() as *mut core::ffi::c_void), Some(&mut n)) };
    if r == ERROR_FILE_NOT_FOUND {
        return None;
    }
    let end = if r.is_ok() { text.iter().position(|&c| c == 0).unwrap_or(0) } else { 0 };
    Some(String::from_utf16_lossy(&text[..end]))
}

/// HKCU\...\Run entry: Some(command) sets it, None removes it. What is right already stays untouched: until 24 Dec 2026 every changed
/// setting, also the bitrate, wrote Echo's own start entry anew, which is no work a program should do without need.
pub fn set_run_entry(name: &str, command: Option<&str>) -> bool {
    if run_entry(name).as_deref() == command {
        return true;
    }
    use windows::Win32::System::Registry::{RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ};
    // SAFETY: registry calls with NUL-terminated strings; the key is closed below.
    unsafe {
        let mut key = HKEY::default();
        let sub = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), 0, KEY_SET_VALUE, &mut key).is_err() {
            return false;
        }
        let n = wide(name);
        let ok = match command {
            Some(c) => {
                let data: Vec<u8> = wide(c).iter().flat_map(|w| w.to_le_bytes()).collect();
                RegSetValueExW(key, PCWSTR(n.as_ptr()), 0, REG_SZ, Some(&data)).is_ok()
            }
            None => {
                let _ = RegDeleteValueW(key, PCWSTR(n.as_ptr()));
                true
            }
        };
        let _ = RegCloseKey(key);
        ok
    }
}

fn kill_pid(pid: u32) {
    use windows::Win32::System::Threading::{TerminateProcess, PROCESS_TERMINATE};
    // SAFETY: a handle opened and closed here.
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
            let _ = TerminateProcess(h, 1);
            let _ = CloseHandle(h);
        }
    }
}

/// Stops helper programs (ffmpeg.exe, rclone.exe…) left running by an earlier Echo that crashed or was
/// killed: their parent is gone, or is another Echo / Clipper process. Only those `ours` says are Echo's (its path).
pub fn kill_orphans(names: &[&str], ours: &dyn Fn(&str) -> bool) {
    let me = std::process::id();
    let all = processes();
    for (pid, parent, name) in &all {
        if !names.contains(&name.as_str()) || *parent == me || !exe_path(*pid).is_some_and(|p| ours(&p)) {
            continue;
        }
        let parent_name = all.iter().find(|p| p.0 == *parent).map(|p| p.2.as_str());
        let orphan = match parent_name {
            None => true,
            Some(n) => (n == "echo.exe" || n == "clipper.exe") && *parent != me,
        };
        if orphan || !pid_alive(*parent) {
            kill_pid(*pid);
        }
    }
}

/// An exe's icon as `size`x`size` BGRA pixels (top row first).
pub fn exe_icon_bgra(exe: &str, size: i32) -> Option<Vec<u8>> {
    use windows::Win32::Graphics::Gdi::{DeleteObject, GetDC, GetDIBits, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS};
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, PrivateExtractIconsW, HICON, ICONINFO};
    let mut name = [0u16; 260];
    for (i, c) in exe.encode_utf16().take(259).enumerate() {
        name[i] = c;
    }
    // SAFETY: the icon and bitmaps come from Windows and are deleted below; px is size*size*4 bytes, what GetDIBits writes for a 32-bit size*size picture.
    unsafe {
        let mut icons = [HICON::default()];
        let n = PrivateExtractIconsW(&name, 0, size, size, Some(&mut icons), None, 0);
        if n == 0 || n == u32::MAX || icons[0].is_invalid() {
            return None;
        }
        let mut ii = ICONINFO::default();
        let got = GetIconInfo(icons[0], &mut ii).is_ok();
        let mut px = vec![0u8; (size * size * 4) as usize];
        let mut ok = false;
        if got && !ii.hbmColor.is_invalid() {
            let mut bi = BITMAPINFO::default();
            bi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            };
            let dc = GetDC(HWND::default());
            ok = GetDIBits(dc, ii.hbmColor, 0, size as u32, Some(px.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS) > 0;
            ReleaseDC(HWND::default(), dc);
            // old-style icons have no alpha: make them opaque
            if ok && px.chunks(4).all(|p| p[3] == 0) {
                px.chunks_mut(4).for_each(|p| p[3] = 255);
            }
        }
        if got {
            let _ = DeleteObject(ii.hbmColor);
            let _ = DeleteObject(ii.hbmMask);
        }
        let _ = DestroyIcon(icons[0]);
        ok.then_some(px)
    }
}

#[cfg(test)]
mod fullscreen_tests {
    #[test]
    fn a_maximised_window_that_fills_a_monitor_is_not_a_game() {
        assert!(!super::looks_like_game_fullscreen(true, true, true), "maximised desktop app");
        assert!(!super::looks_like_game_fullscreen(true, false, true), "a window with a title bar");
        assert!(!super::looks_like_game_fullscreen(false, false, false));
        assert!(super::looks_like_game_fullscreen(true, false, false), "borderless or exclusive fullscreen");
    }
}

#[cfg(all(test, windows))]
mod run_tests {
    use super::*;

    /// when anything in the Run list was written last
    fn written() -> u64 {
        use windows::Win32::Foundation::FILETIME;
        use windows::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, RegQueryInfoKeyW, HKEY, HKEY_CURRENT_USER, KEY_READ};
        let sub = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let (mut key, mut t) = (HKEY::default(), FILETIME::default());
        // SAFETY: a key opened, asked for its time and closed here.
        unsafe {
            assert!(RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), 0, KEY_READ, &mut key).is_ok());
            assert!(RegQueryInfoKeyW(key, windows::core::PWSTR::null(), None, None, None, None, None, None, None, None, None, Some(&mut t)).is_ok());
            let _ = RegCloseKey(key);
        }
        (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
    }

    /// a changed setting that has nothing to do with the start leaves the start entry alone (it writes into the real list: by hand, under Wine)
    #[test]
    #[ignore]
    fn a_start_entry_that_is_right_is_not_written_again() {
        let (name, one, two) = ("Echo test entry", r#""C:\Echo ä\EchoClip.exe" --autostart"#, r#""D:\Echo\EchoClip.exe" --autostart"#);
        let wait = || std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(set_run_entry(name, Some(one)) && run_entry(name).as_deref() == Some(one));
        let t = written();
        wait();
        assert!(set_run_entry(name, Some(one)) && set_run_entry("Echo test nothing", None));
        assert_eq!(written(), t, "nothing was written");
        assert!(set_run_entry(name, Some(two)) && run_entry(name).as_deref() == Some(two) && written() > t, "another place is written");
        wait();
        assert!(set_run_entry(name, None) && run_entry(name).is_none());
    }
}
