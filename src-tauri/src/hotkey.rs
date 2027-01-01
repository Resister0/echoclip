//! Medal-style global hotkeys: a low-level keyboard hook (WH_KEYBOARD_LL) sees every key
//! before games do, fires on the first press, works with F12, and never swallows keys. Mouse buttons (Mouse3-5) are
//! read by a small polling thread instead of a mouse hook (mouse_loop).

use std::sync::{Mutex, OnceLock};
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

struct Combo { ctrl: bool, alt: bool, shift: bool, win: bool, vk: usize, seconds: u32 }

static COMBOS: Mutex<Vec<Combo>> = Mutex::new(Vec::new());
static DOWN: Mutex<[bool; 256]> = Mutex::new([false; 256]);
/// last key-down time per key (ms tick), to tell autorepeat from a fresh press even if a key-up was missed
static LAST: Mutex<[u32; 256]> = Mutex::new([0; 256]);
/// last time a save fired (ms tick) - guards against double triggers
static FIRED: Mutex<Option<std::time::Instant>> = Mutex::new(None);
/// when the hook last saw any key (unix s) - a hook Windows removed (or an admin game in front) sees nothing
static LAST_KEY_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
fn unix_now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
/// seconds since the hook last saw a key
pub fn key_age() -> u64 { unix_now().saturating_sub(LAST_KEY_AT.load(std::sync::atomic::Ordering::Relaxed)) }
/// true (and remembers it) unless something fired in the last 0.4 s - the hook and Echo's own window can both
/// see the same key press
fn first_fire() -> bool {
    let mut f = FIRED.lock().unwrap_or_else(|e| e.into_inner());
    if f.map_or(false, |t| t.elapsed() < std::time::Duration::from_millis(400)) { return false; }
    *f = Some(std::time::Instant::now());
    true
}
/// A save key pressed while Echo's own window is in front (sent by the window, keys as in the settings).
/// 13 Nov 2026: the native Echo sends every key pressed in its window (ownkeys.rs), not only save keys: the hook
/// never fired while Echo was the foreground window. Every hotkey id goes through (Show / hide, bookmark, ...).
pub fn ui_press(keys: &str) {
    if paused() { return; }
    let ids = find_all(keys);
    if !ids.is_empty() && first_fire() {
        crate::recorder::log_line(&format!("hotkey: {keys} pressed in Echo's window"));
        run_all(ids);
    }
}
/// The registered hotkey (its id / seconds) for a combo text as Settings saves it ("Alt+F12"), if any.
pub fn find(keys: &str) -> Option<u32> {
    find_all(keys).first().copied()
}
/// every hotkey (id / seconds) set on a combo - one key may have several jobs (11 Dec 2026)
pub fn find_all(keys: &str) -> Vec<u32> {
    let want = parse(keys, 0);
    if want.vk == 0 { return vec![]; }
    COMBOS.lock().map(|c| c.iter()
        .filter(|c| c.vk == want.vk && c.ctrl == want.ctrl && c.alt == want.alt && c.shift == want.shift && c.win == want.win)
        .map(|c| c.seconds).collect()).unwrap_or_default()
}
fn parse(keys: &str, seconds: u32) -> Combo {
    let mut c = Combo { ctrl: false, alt: false, shift: false, win: false, vk: 0, seconds };
    for part in keys.split('+') {
        match part {
            "Control" | "Ctrl" => c.ctrl = true,
            "Alt" => c.alt = true,
            "Shift" => c.shift = true,
            "Super" | "Meta" => c.win = true,
            k => c.vk = vk_of(k).unwrap_or(0),
        }
    }
    c
}
/// push-to-talk keys (virtual-key codes, 0 = off): up to three since 8 Dec 2026 (a game's own voice chat and its radio,
/// or Discord's key) - the mic is open while any of them is held (PTT_DOWN = one bit per key)
static PTT: [std::sync::atomic::AtomicUsize; 3] = [const { std::sync::atomic::AtomicUsize::new(0) }; 3];
static PTT_DOWN: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
static CB: OnceLock<Box<dyn Fn(u32) + Send + Sync>> = OnceLock::new();

/// KeyboardEvent.code name -> virtual-key code.
/// NumpadEnter's own slot: Windows gives it Enter's code (0x0D) with the extended-key flag, so game chat's Enter fired a
/// NumpadEnter hotkey (16 Dec 2026, bug hunt A10). 0x0E is a code Windows doesn't use.
const NUMPAD_ENTER: usize = 0x0E;

/// the hook's key slot: NumpadEnter apart from Enter
fn hook_vk(vk_code: u32, flags: u32) -> usize {
    let vk = (vk_code & 0xFF) as usize;
    if vk == 0x0D && flags & 0x01 != 0 { NUMPAD_ENTER } else { vk } // LLKHF_EXTENDED
}

fn vk_of(code: &str) -> Option<usize> {
    let c = code.as_bytes();
    Some(match code {
        _ if code.starts_with("Key") && c.len() == 4 => c[3] as usize,
        _ if code.starts_with("Digit") && c.len() == 6 => c[5] as usize,
        _ if code.starts_with("Numpad") && c.len() == 7 && c[6].is_ascii_digit() => 0x60 + (c[6] - b'0') as usize,
        _ if code.starts_with('F') && code[1..].parse::<usize>().map_or(false, |n| (1..=24).contains(&n)) =>
            0x6F + code[1..].parse::<usize>().unwrap(),
        "Space" => 0x20, "Insert" => 0x2D, "Delete" => 0x2E, "Home" => 0x24, "End" => 0x23,
        "PageUp" => 0x21, "PageDown" => 0x22, "PrintScreen" => 0x2C, "Pause" => 0x13, "ScrollLock" => 0x91,
        "ArrowLeft" => 0x25, "ArrowUp" => 0x26, "ArrowRight" => 0x27, "ArrowDown" => 0x28,
        "Backquote" => 0xC0, "Minus" => 0xBD, "Equal" => 0xBB, "BracketLeft" => 0xDB, "BracketRight" => 0xDD,
        "Backslash" => 0xDC, "Semicolon" => 0xBA, "Quote" => 0xDE, "Comma" => 0xBC, "Period" => 0xBE,
        "Slash" => 0xBF, "Tab" => 0x09, "Enter" => 0x0D, "Backspace" => 0x08,
        "CapsLock" => 0x14, "ShiftLeft" => 0xA0, "ShiftRight" => 0xA1, "ControlLeft" => 0xA2, "ControlRight" => 0xA3,
        "AltLeft" => 0xA4, "AltRight" => 0xA5, "NumpadDecimal" => 0x6E, "NumpadEnter" => NUMPAD_ENTER,
        // 16 Dec 2026 (bug hunt A12): capture gives these too - a Win / Menu push-to-talk key was never read
        "MetaLeft" => 0x5B, "MetaRight" => 0x5C, "ContextMenu" => 0x5D,
        "NumpadAdd" => 0x6B, "NumpadSubtract" => 0x6D, "NumpadMultiply" => 0x6A, "NumpadDivide" => 0x6F,
        "Mouse3" => 0x04, "Mouse4" => 0x05, "Mouse5" => 0x06,
        _ => return None,
    })
}

/// Settings' key capture (16 Dec 2026, bug hunt A3): the key at this scancode in the keyboard layout in use, by the name
/// whose code this hook will see - Windows gives a key its code by layout (the key labelled A on AZERTY is VK_A, the
/// Danish 8 is VK_8 whatever Shift makes of it). None = no name for it.
pub fn name_at(scancode: u32) -> Option<&'static str> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, MAPVK_VSC_TO_VK_EX};
    // SAFETY: a lookup in the keyboard layout, no pointers
    let vk = unsafe { MapVirtualKeyW(scancode, MAPVK_VSC_TO_VK_EX) } as usize;
    name_of_vk(vk)
}

fn name_of_vk(vk: usize) -> Option<&'static str> {
    (vk != 0).then_some(())?;
    crate::hotkey_names::CAPTURABLE.iter().copied().find(|n| vk_of(n) == Some(vk))
}

/// Push-to-talk keys (single KeyboardEvent.code names; the first three count, "" = none).
pub fn set_ptt_keys(codes: &[&str]) {
    use std::sync::atomic::Ordering::Relaxed;
    for (i, p) in PTT.iter().enumerate() {
        p.store(codes.get(i).and_then(|c| vk_of(c)).unwrap_or(0), Relaxed);
    }
    PTT_DOWN.store(0, Relaxed);
    crate::recorder::PTT_HELD.store(false, Relaxed);
}

/// Replace the active hotkeys. Returns the ones that could not be parsed.
pub fn set(list: &[(String, u32)]) -> Vec<String> {
    let mut bad = Vec::new();
    let mut v = Vec::new();
    for (keys, seconds) in list {
        let c = parse(keys, *seconds);
        if c.vk == 0 { bad.push(keys.clone()) } else { v.push(c) }
    }
    *COMBOS.lock().unwrap() = v;
    bad
}

/// a key or mouse button went down with these modifiers: runs its hotkeys, if any are set (never blocks: the keyboard
/// hook calls it). 11 Dec 2026: one key can have several jobs (a clip and a screenshot) - each runs on its own thread.
/// true = the press is one of Echo's hotkeys (keys on clips leaves it out)
fn run_combo(vk: usize, ctrl: bool, alt: bool, shift: bool, win: bool) -> bool {
    let held = crate::hotmatch::mods(ctrl, alt, shift, win);
    if let Ok(c) = COMBOS.try_lock() {
        let set = on_key(&c, vk);
        drop(c);
        return run_set(&set, vk, held);
    }
    // somebody reads or changes the list this very moment: the press waits on a thread of its own, it was lost before
    std::thread::spawn(move || {
        let set = on_key(&COMBOS.lock().unwrap_or_else(|e| e.into_inner()), vk);
        run_set(&set, vk, held);
    });
    false
}

/// the hotkeys on one key: their modifiers and what they do
fn on_key(c: &[Combo], vk: usize) -> Vec<(u8, u32)> {
    c.iter().filter(|c| c.vk == vk).map(|c| (crate::hotmatch::mods(c.ctrl, c.alt, c.shift, c.win), c.seconds)).collect()
}
fn run_set(set: &[(u8, u32)], vk: usize, held: u8) -> bool {
    if set.is_empty() { return false; }
    // Tab, Enter, Esc, Space, F4: Windows' own keys with Alt
    let (ids, more) = crate::hotmatch::on_press(set, held, matches!(vk, 0x09 | 0x0D | NUMPAD_ENTER | 0x1B | 0x20 | 0x73));
    if ids.is_empty() { return false; }
    if !paused() && first_fire() {
        run_all(ids);
        if more { std::thread::spawn(|| crate::recorder::log_line("hotkey: pressed with another modifier held (Shift, Ctrl or Alt), it counts in a game")); }
    }
    true
}

/// every job of one key press, each on its own thread (a clip save takes a moment, a screenshot must not wait for it)
fn run_all(ids: Vec<u32>) {
    for secs in ids {
        std::thread::spawn(move || if let Some(cb) = CB.get() { cb(secs) });
    }
}

/// push-to-talk: key / button `vk` went down or up
fn ptt_event(vk: usize, down: bool) {
    for (i, p) in PTT.iter().enumerate() {
        let p = p.load(std::sync::atomic::Ordering::Relaxed);
        // the hook reports left/right modifier codes; generic Shift/Ctrl/Alt match either side
        if p != 0 && (vk == p || matches!((p, vk), (0x10, 0xA0 | 0xA1) | (0x11, 0xA2 | 0xA3) | (0x12, 0xA4 | 0xA5))) {
            let held = crate::recorder::ptt_bit(&PTT_DOWN, i, down);
            crate::recorder::PTT_HELD.store(held, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// the mouse buttons Echo can use: middle (Mouse3) and the two side buttons (Mouse4 = back, Mouse5 = forward)
const MOUSE_VKS: [usize; 3] = [0x04, 0x05, 0x06];

/// a mouse button is a hotkey or push-to-talk key now
fn mouse_wanted() -> bool {
    let ptt = PTT.iter().any(|p| MOUSE_VKS.contains(&p.load(std::sync::atomic::Ordering::Relaxed)));
    ptt || COMBOS.lock().map_or(false, |c| c.iter().any(|c| MOUSE_VKS.contains(&c.vk)))
}

/// 10 Dec 2026: mouse buttons as clip keys and push-to-talk. No mouse hook: a low-level mouse
/// hook is called on every mouse move, and Windows holds the mouse back while Echo answers - in a game that is lag.
/// This thread reads the three buttons' state every 10 ms instead (a click lasts 50 ms and more), and only while a
/// mouse button is set; otherwise it looks once a second whether one is.
fn mouse_loop() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT};
    // 21 Dec 2026: keys on clips also wants left and right (the first two); they're only read while it's on and a game
    // is in front, and never run a hotkey
    const ALL: [usize; 5] = [0x01, 0x02, 0x04, 0x05, 0x06];
    let mut was = [false; 5];
    loop {
        let trail = crate::keytrail::wanted();
        let hot = mouse_wanted();
        if !hot && !trail {
            was = [false; 5];
            std::thread::sleep(std::time::Duration::from_secs(1));
            continue;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        // SAFETY: GetAsyncKeyState only reads the global key state
        let held = |v: u16| unsafe { (GetAsyncKeyState(v as i32) as u16 & 0x8000) != 0 };
        for (i, vk) in ALL.iter().enumerate() {
            let down = held(*vk as u16);
            if down == was[i] { continue; }
            was[i] = down;
            let mut fired = false;
            if hot && MOUSE_VKS.contains(vk) {
                ptt_event(*vk, down);
                if down {
                    fired = run_combo(*vk, held(VK_CONTROL.0), held(VK_MENU.0), held(VK_SHIFT.0), held(VK_LWIN.0) || held(VK_RWIN.0));
                }
            }
            if trail { crate::keytrail::note(|g| crate::keytrail::win_kind(*vk, g), down, fired); }
        }
    }
}

/// push-to-talk keys on the keyboard whose key-up the hook never got (pttwatch.rs); the mouse buttons are read by mouse_loop
fn ptt_loop() {
    use std::sync::atomic::Ordering::Relaxed;
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    let mut w: [crate::pttwatch::Watch; 3] = Default::default();
    loop {
        std::thread::sleep(std::time::Duration::from_millis(500));
        for (i, p) in PTT.iter().enumerate() {
            let vk = p.load(Relaxed);
            let held = vk != 0 && !MOUSE_VKS.contains(&vk) && PTT_DOWN.load(Relaxed) & (1 << i) != 0;
            let real = if vk == NUMPAD_ENTER { 0x0D } else { vk };
            // SAFETY: GetAsyncKeyState only reads the global key state
            let down = held && unsafe { GetAsyncKeyState(real as i32) as u16 & 0x8000 != 0 };
            if w[i].look(held, down) {
                ptt_event(vk, false);
                crate::recorder::log_line("hotkey: push-to-talk let go (Windows didn't pass the key-up on)");
            }
        }
    }
}

/// when the hook last saw each key go down (`Second` in hotmatch.rs), and the hook's thread, for a new hook at once
static SEEN: [std::sync::atomic::AtomicU64; 256] = [const { std::sync::atomic::AtomicU64::new(0) }; 256];
static HOOK_THREAD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
fn ms() -> u64 {
    static T0: OnceLock<std::time::Instant> = OnceLock::new();
    T0.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 60_000
}

/// Windows quietly drops a keyboard hook that once answered too slowly, and the save key was dead for up to 80 s (the watchdog in
/// `start`). While a game is in front this reads the hotkeys' own keys next to the hook: a press the hook didn't get runs from here, and
/// the hook is put in again. Only the keys that are set, nothing else. An administrator's game hides its keys from this too.
fn backup_loop() {
    use std::sync::atomic::Ordering::Relaxed;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT};
    // SAFETY: GetAsyncKeyState only reads the global key state
    let held = |v: u16| unsafe { GetAsyncKeyState(v as i32) as u16 & 0x8000 != 0 };
    let mut keys: Vec<(usize, crate::hotmatch::Second)> = vec![];
    let mut read = 0u32;
    loop {
        if crate::hotmatch::BACKUP_OFF.load(Relaxed) || !crate::hotmatch::in_game() {
            keys.clear();
            read = 0;
            std::thread::sleep(std::time::Duration::from_millis(500));
            continue;
        }
        // the list again every 2 s
        if read % 80 == 0 {
            let mut now: Vec<usize> = COMBOS.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|c| c.vk).filter(|v| *v != NUMPAD_ENTER && !MOUSE_VKS.contains(v)).collect();
            now.sort_unstable();
            now.dedup();
            if !now.iter().eq(keys.iter().map(|k| &k.0)) { keys = now.into_iter().map(|v| (v, Default::default())).collect(); }
        }
        read = read.wrapping_add(1);
        for (vk, s) in &mut keys {
            // Windows' key state has one code for Enter and NumpadEnter, the hook notes them apart
            if *vk == 0x0D { continue; }
            if !s.look(held(*vk as u16), SEEN[*vk & 0xFF].load(Relaxed), ms()) { continue; }
            run_combo(*vk, held(VK_CONTROL.0), held(VK_MENU.0), held(VK_SHIFT.0), held(VK_LWIN.0) || held(VK_RWIN.0));
            // SAFETY: a message without pointers to the hook's own thread; a thread that is gone makes it fail
            let _ = unsafe { PostThreadMessageW(HOOK_THREAD.load(Relaxed), WM_APP, WPARAM(0), LPARAM(0)) };
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
}

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        LAST_KEY_AT.store(unix_now(), std::sync::atomic::Ordering::Relaxed);
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        let vk = hook_vk(k.vkCode, k.flags.0);
        let msg = w.0 as u32;
        let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
        if down { SEEN[vk & 0xFF].store(ms(), std::sync::atomic::Ordering::Relaxed); }
        if down || up { ptt_event(vk, down); }
        if let (Ok(mut d), Ok(mut last)) = (DOWN.try_lock(), LAST.try_lock()) {
            let now = k.time;
            // autorepeat = key already down and seen again within ~1s; anything older means we missed a key-up
            let repeat = d[vk] && now.wrapping_sub(last[vk]) < 1100;
            if down { d[vk] = true; last[vk] = now; }
            if up { d[vk] = false; }
            if down && !repeat {
                // modifiers straight from Windows (tracked state can go stale when keys are released in another app)
                use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT};
                let held = |v: u16| (GetAsyncKeyState(v as i32) as u16 & 0x8000) != 0;
                let ctrl = held(VK_CONTROL.0);
                let alt = held(VK_MENU.0) || msg == WM_SYSKEYDOWN && k.flags.0 & 0x20 != 0;
                let shift = held(VK_SHIFT.0);
                let win = held(VK_LWIN.0) || held(VK_RWIN.0);
                let fired = run_combo(vk, ctrl, alt, shift, win);
                crate::keytrail::note(|g| crate::keytrail::win_kind(vk, g), true, fired);
            } else if up {
                crate::keytrail::note(|g| crate::keytrail::win_kind(vk, g), false, false);
            }
        }
    }
    CallNextHookEx(None, code, w, l)
}

/// Install the hook on its own thread (needs a message loop). Call once.
pub fn start(cb: Box<dyn Fn(u32) + Send + Sync>) {
    let _ = CB.set(cb);
    LAST_KEY_AT.store(unix_now(), std::sync::atomic::Ordering::Relaxed);
    std::thread::spawn(mouse_loop);
    std::thread::spawn(ptt_loop);
    std::thread::spawn(backup_loop);
    // SAFETY: the hook proc only reads the event Windows hands it and passes every key on; this thread runs the message loop the hook needs.
    std::thread::spawn(|| unsafe {
        // refused (a PC out of resources while signing in): tried again, or Echo had no keys until it was restarted
        let mut said = false;
        let mut hk = loop {
            match SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) {
                Ok(h) => break h,
                Err(e) => {
                    if !std::mem::replace(&mut said, true) { crate::recorder::log_line(&format!("hotkey: failed to install keyboard hook ({e}) - trying again every 10 s")); }
                    std::thread::sleep(std::time::Duration::from_secs(10));
                }
            }
        };
        if said { crate::recorder::log_line("hotkey: the keyboard hook is in now"); }
        // watchdog, every 20 s: Windows quietly removes a keyboard hook after a hard stall. Someone is using
        // the PC but the hook saw no key for a minute -> put a fresh one in (a few microseconds of work)
        let _ = SetTimer(None, 0, 20_000, None);
        HOOK_THREAD.store(windows::Win32::System::Threading::GetCurrentThreadId(), std::sync::atomic::Ordering::Relaxed);
        let mut logged: Option<std::time::Instant> = None;
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let missed = msg.message == WM_APP; // backup_loop saw a press that never came here
            if missed || msg.message == WM_TIMER {
                if missed || key_age() > 60 && crate::winutil::idle_seconds() < 20 {
                    if let Ok(n) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) {
                        let _ = UnhookWindowsHookEx(hk);
                        hk = n;
                        if logged.map_or(true, |t| t.elapsed().as_secs() > 3600) {
                            logged = Some(std::time::Instant::now());
                            crate::recorder::log_line(if missed { "hotkey: Windows had dropped the keyboard hook, the press counted anyway - hook renewed" } else { "hotkey: no keys seen for a minute while the PC is in use - keyboard hook renewed" });
                        }
                    }
                }
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}

/// While Echo's settings wait for a new key combo, hotkeys must not fire (else picking an
/// existing save key saves a clip). Auto-expires after 20 s in case the UI never says "done".
static PAUSED_AT: Mutex<Option<std::time::Instant>> = Mutex::new(None);
pub fn pause(on: bool) {
    *PAUSED_AT.lock().unwrap_or_else(|e| e.into_inner()) = on.then(std::time::Instant::now);
}
fn paused() -> bool {
    PAUSED_AT.lock().map_or(false, |p| p.map_or(false, |t| t.elapsed() < std::time::Duration::from_secs(20)))
}

#[cfg(test)]
mod key_tests {
    use super::{hook_vk, vk_of};

    #[test]
    fn numpad_enter_and_enter_are_two_keys() {
        assert_ne!(vk_of("NumpadEnter"), vk_of("Enter"));
        assert_eq!(Some(hook_vk(0x0D, 0x01)), vk_of("NumpadEnter"));
        assert_eq!(Some(hook_vk(0x0D, 0x00)), vk_of("Enter"));
        assert_eq!(super::name_of_vk(0x38), Some("Digit8"));
        assert_eq!(super::name_of_vk(0x41), Some("KeyA"));
    }

    /// every name the key capture (prototype-native settings.rs combo) can give has a key code here
    #[test]
    fn every_capturable_key_has_a_code() {
        for k in crate::hotkey_names::CAPTURABLE {
            assert!(vk_of(k).is_some(), "{k}");
        }
    }
}
