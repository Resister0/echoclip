//! Linux global hotkeys (Wayland has no key hooks for apps).
//! 1) evdev: read /dev/input/event* directly (user must be in the `input` group) - keys are set in Echo.
//! 2) X11 without /dev/input (the Flatpak on Xfce, Cinnamon, MATE): the X server's raw key events - keys set in Echo.
//! 3) fallback: XDG GlobalShortcuts portal (KDE asks once to confirm / lets you change the keys).
//!
//! Same API as hotkey.rs on Windows: set(), set_ptt_keys(), start(). Mouse buttons (Mouse3-5) work with evdev only.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

struct Combo { ctrl: bool, alt: bool, shift: bool, meta: bool, key: u16, seconds: u32, keys: String }

static COMBOS: Mutex<Vec<Combo>> = Mutex::new(Vec::new());
/// push-to-talk keys (evdev codes, 0 = off; up to three since 8 Dec 2026) and which are held (one bit each)
static PTT: [AtomicU16; 3] = [const { AtomicU16::new(0) }; 3];
static PTT_DOWN: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
static PTT_CODE: Mutex<Vec<String>> = Mutex::new(Vec::new());
static CB: OnceLock<Box<dyn Fn(u32) + Send + Sync>> = OnceLock::new();
static FIRED: Mutex<Option<Instant>> = Mutex::new(None);
static PORTAL: AtomicBool = AtomicBool::new(false);
/// the portal has the keyboard, and evdev still reads the mice / controllers it can open (mouse-button keys)
static EVDEV_TOO: AtomicBool = AtomicBool::new(false);
static PORTAL_DIRTY: AtomicBool = AtomicBool::new(false);
/// KDE shortcuts portal: our shortcut id -> Echo's key setting ("Alt+F10"), and Echo's key setting -> the key KDE
/// really uses ("" = none). KDE keeps the key from the first confirmation; changing it in Echo doesn't change it there.
static ID_KEYS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
static TRIGGERS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
/// the native app's Show / hide Echo action id (rec_core.rs SHOW)
const SHOW: u32 = u32::MAX - 3;
/// XDG activation token from the portal's last Activated signal for the Show / hide key, and when it came
static TOKEN: Mutex<Option<(String, Instant)>> = Mutex::new(None);

/// The activation token the KDE portal sent with the last Show / hide key press (taken once; None = evdev,
/// an older portal without tokens, or older than 5 s).
pub fn activation_token() -> Option<String> {
    let t = TOKEN.lock().unwrap_or_else(|e| e.into_inner()).take()?;
    (t.1.elapsed() < Duration::from_secs(5)).then_some(t.0)
}

/// The keys KDE really uses for Echo's settings (None = not using the KDE portal).
pub fn kde_keys() -> Option<HashMap<String, String>> {
    if !PORTAL.load(Ordering::Relaxed) { return None; }
    Some(TRIGGERS.lock().unwrap().clone().unwrap_or_default())
}

/// keys are read by their place on the keyboard (evdev), not by what the layout types (the portal) - Settings' key
/// capture saves the key's place then (16 Dec 2026)
pub fn by_place() -> bool {
    !PORTAL.load(Ordering::Relaxed)
}

/// mouse buttons work as keys although the portal has the keyboard (evdev reads the mice it can open)
pub fn mouse_read() -> bool {
    EVDEV_TOO.load(Ordering::Relaxed)
}

/// a(sa{sv}) from BindShortcuts' answer / ShortcutsChanged: remember each shortcut's trigger_description.
fn take_shortcuts(v: &dyn dbus::arg::RefArg) {
    let ids = ID_KEYS.lock().unwrap().clone().unwrap_or_default();
    let mut got: Vec<(String, String)> = Vec::new();
    let Some(items) = v.as_iter() else { return };
    for item in items {
        let Some(mut f) = item.as_iter() else { continue };
        let (Some(id), Some(dict)) = (f.next().and_then(|x| x.as_str().map(String::from)), f.next()) else { continue };
        let mut trig = String::new();
        if let Some(mut d) = dict.as_iter() {
            while let (Some(k), Some(val)) = (d.next(), d.next()) {
                if k.as_str() == Some("trigger_description") {
                    trig = val.as_str().map(String::from)
                        .or_else(|| val.as_iter().and_then(|mut i| i.next().and_then(|x| x.as_str().map(String::from))))
                        .unwrap_or_default();
                }
            }
        }
        if let Some(keys) = ids.get(&id) { got.push((keys.clone(), trig)); }
    }
    if got.is_empty() { return; }
    let mut t = TRIGGERS.lock().unwrap();
    let m = t.get_or_insert_with(HashMap::new);
    let before = m.clone();
    for (k, tr) in &got { m.insert(k.clone(), tr.clone()); }
    if *m != before {
        crate::recorder::log_line(&format!("hotkey: KDE uses {}", got.iter().map(|(k, tr)| format!("{} for '{k}'", if tr.is_empty() { "no key" } else { tr })).collect::<Vec<_>>().join(", ")));
    }
}

/// KeyboardEvent.code -> Linux evdev key code (linux/input-event-codes.h)
fn key_of(code: &str) -> Option<u16> {
    let letters = "QWERTYUIOPASDFGHJKLZXCVBNM";
    let lcodes = [16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 30, 31, 32, 33, 34, 35, 36, 37, 38, 44, 45, 46, 47, 48, 49, 50];
    if let Some(l) = code.strip_prefix("Key") {
        let i = letters.find(l)?;
        return if l.len() == 1 { Some(lcodes[i]) } else { None };
    }
    if let Some(d) = code.strip_prefix("Digit") {
        let n: u16 = d.parse().ok()?;
        return Some(if n == 0 { 11 } else { n + 1 });
    }
    if let Some(f) = code.strip_prefix('F') {
        if let Ok(n) = f.parse::<u16>() {
            return match n { 1..=10 => Some(58 + n), 11 => Some(87), 12 => Some(88), 13..=24 => Some(170 + n), _ => None };
        }
    }
    if let Some(d) = code.strip_prefix("Numpad") {
        if let Ok(n) = d.parse::<usize>() {
            return [82u16, 79, 80, 81, 75, 76, 77, 71, 72, 73].get(n).copied();
        }
    }
    Some(match code {
        "Escape" => 1, "Minus" => 12, "Equal" => 13, "Backspace" => 14, "Tab" => 15,
        "BracketLeft" => 26, "BracketRight" => 27, "Enter" => 28, "ControlLeft" => 29, "Semicolon" => 39,
        "Quote" => 40, "Backquote" => 41, "ShiftLeft" => 42, "Backslash" => 43, "Comma" => 51, "Period" => 52,
        "Slash" => 53, "ShiftRight" => 54, "NumpadMultiply" => 55, "AltLeft" => 56, "Space" => 57, "CapsLock" => 58,
        "ScrollLock" => 70, "NumpadSubtract" => 74, "NumpadAdd" => 78, "NumpadDecimal" => 83, "NumpadEnter" => 96,
        "ControlRight" => 97, "NumpadDivide" => 98, "PrintScreen" => 99, "AltRight" => 100, "Home" => 102,
        "ArrowUp" => 103, "PageUp" => 104, "ArrowLeft" => 105, "ArrowRight" => 106, "End" => 107,
        "ArrowDown" => 108, "PageDown" => 109, "Insert" => 110, "Delete" => 111, "Pause" => 119,
        "MetaLeft" => 125, "MetaRight" => 126, "ContextMenu" => 127, // KEY_COMPOSE: the Menu key (16 Dec 2026)
        // mouse buttons (10 Dec 2026): BTN_MIDDLE, BTN_SIDE, BTN_EXTRA - evdev only, the portal can't bind them
        "Mouse3" => 274, "Mouse4" => 275, "Mouse5" => 276,
        // generic modifiers as a push-to-talk key
        "Shift" => 42, "Control" => 29, "Alt" => 56,
        _ => return None,
    })
}

/// KeyboardEvent.code -> xkb key name for the portal's preferred trigger
fn xkb_of(code: &str) -> Option<String> {
    if let Some(l) = code.strip_prefix("Key") { return Some(l.to_lowercase()); }
    if let Some(d) = code.strip_prefix("Digit") { return Some(d.into()); }
    if code.starts_with('F') && code[1..].parse::<u16>().is_ok() { return Some(code.into()); }
    if let Some(d) = code.strip_prefix("Numpad") { if d.parse::<u8>().is_ok() { return Some(format!("KP_{d}")); } }
    Some(match code {
        "Space" => "space", "Insert" => "Insert", "Delete" => "Delete", "Home" => "Home", "End" => "End",
        "PageUp" => "Prior", "PageDown" => "Next", "PrintScreen" => "Print", "Pause" => "Pause",
        "ScrollLock" => "Scroll_Lock", "ArrowLeft" => "Left", "ArrowRight" => "Right", "ArrowUp" => "Up",
        "ArrowDown" => "Down", "Tab" => "Tab", "Enter" => "Return", "Backquote" => "grave", "Minus" => "minus",
        "Equal" => "equal", "CapsLock" => "Caps_Lock",
        // 12 Dec 2026: the numpad's other keys (the digits are above)
        "NumpadMultiply" => "KP_Multiply", "NumpadAdd" => "KP_Add", "NumpadSubtract" => "KP_Subtract",
        "NumpadDivide" => "KP_Divide", "NumpadDecimal" => "KP_Decimal", "NumpadEnter" => "KP_Enter",
        _ => return None,
    }.into())
}

fn trigger(keys: &str) -> Option<String> {
    let mut mods = Vec::new();
    let mut key = None;
    for p in keys.split('+') {
        match p {
            "Control" | "Ctrl" => mods.push("CTRL"),
            "Alt" => mods.push("ALT"),
            "Shift" => mods.push("SHIFT"),
            "Super" | "Meta" => mods.push("LOGO"),
            k => key = xkb_of(k),
        }
    }
    let k = key?;
    let mut s = mods.join("+");
    if !s.is_empty() { s.push('+'); }
    Some(s + &k)
}

/// Push-to-talk keys (single key names; the first three count, "" = none).
pub fn set_ptt_keys(codes: &[&str]) {
    let codes: Vec<String> = codes.iter().filter(|c| !c.is_empty()).take(3).map(|c| c.to_string()).collect();
    for (i, p) in PTT.iter().enumerate() {
        p.store(codes.get(i).and_then(|c| key_of(c)).unwrap_or(0), Ordering::Relaxed);
    }
    PTT_DOWN.store(0, Ordering::Relaxed);
    crate::recorder::PTT_HELD.store(false, Ordering::Relaxed);
    let mut p = PTT_CODE.lock().unwrap();
    if *p != codes { *p = codes; PORTAL_DIRTY.store(true, Ordering::Relaxed); }
}

/// the portal's id for push-to-talk key `i` ("ptt" for the first: KDE keeps the key it already has)
fn ptt_id(i: usize) -> String {
    if i == 0 { "ptt".into() } else { format!("ptt{}", i + 1) }
}

/// Replace the active hotkeys. Returns the ones that could not be parsed.
pub fn set(list: &[(String, u32)]) -> Vec<String> {
    let mut bad = Vec::new();
    let mut v = Vec::new();
    for (keys, seconds) in list {
        let mut c = Combo { ctrl: false, alt: false, shift: false, meta: false, key: 0, seconds: *seconds, keys: keys.clone() };
        for part in keys.split('+') {
            match part {
                "Control" | "Ctrl" => c.ctrl = true,
                "Alt" => c.alt = true,
                "Shift" => c.shift = true,
                "Super" | "Meta" => c.meta = true,
                k => c.key = key_of(k).unwrap_or(0),
            }
        }
        if c.key == 0 { bad.push(keys.clone()) } else { v.push(c) }
    }
    let mut cur = COMBOS.lock().unwrap();
    let changed = cur.len() != v.len() || cur.iter().zip(&v).any(|(a, b)| a.keys != b.keys || a.seconds != b.seconds);
    *cur = v;
    if changed { PORTAL_DIRTY.store(true, Ordering::Relaxed); }
    bad
}

/// one key press: every job set on that key (11 Dec 2026: a key can save a clip and take a screenshot), each on its
/// own thread
fn fire(ids: Vec<u32>) {
    if ids.is_empty() || paused() { return; }
    let mut f = FIRED.lock().unwrap_or_else(|e| e.into_inner());
    if f.map_or(true, |t| t.elapsed() > Duration::from_millis(400)) {
        *f = Some(Instant::now());
        for secs in ids {
            std::thread::spawn(move || if let Some(cb) = CB.get() { cb(secs) });
        }
    }
}

pub fn start(cb: Box<dyn Fn(u32) + Send + Sync>) {
    let _ = CB.set(cb);
    // only a device with letter keys counts: a user outside the 'input' group may still read a game controller or a
    // mouse (logind gives the seat those), and Echo then listened there and never heard a key all session (15 Dec 2026)
    let devices: Vec<(Device, bool)> = std::fs::read_dir("/dev/input").into_iter().flatten().flatten().filter_map(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        name.starts_with("event").then(|| (device(&name), std::fs::File::open(e.path()).is_ok()))
    }).collect();
    let mut readable = devices.iter().filter(|d| d.1 && d.0 != Device::Token).count();
    let mut keyboards = keyboards(&devices);
    // test hook: ECHO_NO_EVDEV=1 acts as a PC without /dev/input (the Flatpak)
    if std::env::var_os("ECHO_NO_EVDEV").is_some() {
        (readable, keyboards) = (0, 0);
    }
    if keyboards > 0 {
        crate::recorder::log_line(&format!("hotkey: evdev ({readable} input devices, {keyboards} with letter keys)"));
        std::thread::spawn(evdev_loop);
        // no shortcut dialog comes: the Flatpak's recording waits for it otherwise (linuxutil::flatpak_may_record)
        crate::linuxutil::set_shortcuts_settled("keys read from /dev/input, no shortcut dialog");
        return;
    }
    if !crate::linuxutil::x11_session() || X11_OFF.load(Ordering::Relaxed) {
        portal_start(readable);
        return;
    }
    // the portal's answer can take a moment while the desktop starts: asked on a thread of its own
    std::thread::spawn(move || {
        if !use_x11_keys(true, false, portal_has_shortcuts()) {
            crate::recorder::log_line("hotkey: X11, and the portal has shortcuts - using the portal");
            return portal_start(readable);
        }
        match x11_open() {
            Ok(c) => {
                crate::recorder::log_line("hotkey: X11 (the X server's raw key events; no /dev/input, no shortcuts portal)");
                crate::linuxutil::set_shortcuts_settled("keys read from X11, no shortcut dialog");
                x11_loop(c);
            }
            Err(e) => {
                crate::recorder::log_line(&format!("hotkey: X11 keys not available ({e}) - trying the shortcuts portal"));
                portal_start(readable);
            }
        }
    });
}

/// keys through the GlobalShortcuts portal (the last way): `readable` = input devices evdev can still open (mice)
fn portal_start(readable: usize) {
    crate::recorder::log_line("hotkey: no access to /dev/input (not in the 'input' group) - using the KDE shortcuts portal");
    PORTAL.store(true, Ordering::Relaxed);
    // a mouse it can still read keeps its buttons as keys, as before (the portal binds keyboard keys only)
    if readable > 0 {
        crate::recorder::log_line(&format!("hotkey: evdev too, for mouse buttons ({readable} devices without letter keys)"));
        EVDEV_TOO.store(true, Ordering::Relaxed);
        std::thread::spawn(evdev_loop);
    }
    std::thread::spawn(|| {
        // the same failure every 5 s filled a log with one line (GNOME, 8 Dec 2026): each new one is written once
        let mut last = String::new();
        loop {
            if let Err(e) = portal_loop() { portal_failed(e, &mut last); }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

/// this desktop has no shortcuts for apps at all (GNOME before 48, sway, ...): Echo's keys can't work without the input group
static NONE_HERE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn no_shortcuts() -> bool {
    NONE_HERE.load(std::sync::atomic::Ordering::Relaxed)
}

/// The portal gave an error: no shortcut dialog is open, so the Flatpak's recording has nothing to wait for. Cinnamon,
/// MATE and Xfce have no GlobalShortcuts at all, and Echo stayed on "Starting…" for ever there (14 Dec 2026).
fn portal_failed(e: String, last: &mut String) {
    if ["No such interface", "DBus.Error.UnknownInterface", "DBus.Error.UnknownMethod"].iter().any(|w| e.contains(w)) { NONE_HERE.store(true, std::sync::atomic::Ordering::Relaxed); } // English for everybody
    if e != *last { crate::recorder::log_line(&format!("hotkey: portal: {e}")); }
    *last = e;
    crate::linuxutil::set_shortcuts_settled("no shortcut dialog on this desktop");
}

/// what an input device is for the hotkeys
#[derive(Clone, Copy, PartialEq, Debug)]
enum Device {
    Keyboard,
    /// letter keys and mouse buttons in one: a wireless keyboard with a touchpad, or a mouse that only says it has letters
    Both,
    /// a security key (YubiKey): it types one-time passwords, so it says it's a keyboard
    Token,
    Other,
}

/// `vendor` as in sysfs, `marked` = udev calls it a security key
fn device_of(caps: &str, vendor: &str, marked: bool) -> Device {
    const YUBICO: &str = "1050";
    if marked || vendor.trim() == YUBICO { return Device::Token; }
    match (has_letter_keys(caps), has_key(caps, 272)) { // 272 = BTN_LEFT
        (true, false) => Device::Keyboard,
        (true, true) => Device::Both,
        _ => Device::Other,
    }
}

/// /dev/input/`name`: sysfs and udev's notes can be read for a device that can't be opened too
fn device(name: &str) -> Device {
    let read = |f: &str| std::fs::read_to_string(format!("/sys/class/input/{name}/{f}")).unwrap_or_default();
    let notes = std::fs::read_to_string(format!("/run/udev/data/c{}", read("dev").trim())).unwrap_or_default();
    device_of(&read("device/capabilities/key"), &read("device/id/vendor"), notes.lines().any(|l| l == "E:ID_SECURITY_TOKEN=1"))
}

/// How many of the devices Echo can open are keyboards (`.1` = it can). A desktop gives its user the security key, and some mice, but not
/// the keyboard: Echo then listened to those and never heard a key. So a security key never counts, and one that is both only as
/// long as no real keyboard is closed to Echo.
fn keyboards(devices: &[(Device, bool)]) -> usize {
    let n = |d: Device, open: bool| devices.iter().filter(|x| **x == (d, open)).count();
    let real = n(Device::Keyboard, true);
    if real == 0 && n(Device::Keyboard, false) > 0 { 0 } else { real + n(Device::Both, true) }
}

/// a device's key bitmap from sysfs (".../capabilities/key": hex words, the last one = keys 0-63) has A, Z and Space
fn has_letter_keys(caps: &str) -> bool {
    [30, 44, 57].iter().all(|&k| has_key(caps, k)) // KEY_A, KEY_Z, KEY_SPACE
}
fn has_key(caps: &str, k: usize) -> bool {
    caps.split_whitespace().rev().nth(k / 64).is_some_and(|w| u64::from_str_radix(w, 16).unwrap_or(0) >> (k % 64) & 1 == 1)
}

// ---------------- evdev ----------------

/// shared key state across all keyboards (modifier on one device, key on another)
static DOWN: Mutex<[bool; 768]> = Mutex::new([false; 768]);

fn evdev_loop() {
    // the devices a reader has open: a reader that ends (unplugged, a KVM switch, resume) takes its path out, so the
    // same /dev/input/eventN is opened again when it comes back - it stayed "open" and was never read again while the
    // file was back within the 3 s (16 Dec 2026, bug hunt A6)
    let open: std::sync::Arc<Mutex<std::collections::HashSet<std::path::PathBuf>>> = Default::default();
    loop {
        if let Ok(rd) = std::fs::read_dir("/dev/input") {
            for e in rd.flatten() {
                let p = e.path();
                if !e.file_name().to_string_lossy().starts_with("event") || open.lock().unwrap_or_else(|e| e.into_inner()).contains(&p) { continue; }
                if let Ok(f) = std::fs::File::open(&p) {
                    // a security key's one-time passwords are none of Echo's business. Its path isn't noted: a keyboard may get it next
                    if device(&e.file_name().to_string_lossy()) == Device::Token { continue; }
                    open.lock().unwrap_or_else(|e| e.into_inner()).insert(p.clone());
                    let open = open.clone();
                    std::thread::spawn(move || reader(f, &p, &open));
                }
            }
        }
        // new devices (a keyboard plugged in later); dead ones are retried
        std::thread::sleep(Duration::from_secs(3));
        open.lock().unwrap_or_else(|e| e.into_inner()).retain(|p| p.exists());
    }
}

/// one device's reader thread: reads until the device goes, then frees its path
fn reader(f: std::fs::File, p: &std::path::Path, open: &Mutex<std::collections::HashSet<std::path::PathBuf>>) {
    read_dev(f);
    open.lock().unwrap_or_else(|e| e.into_inner()).remove(p);
}

fn read_dev(mut f: std::fs::File) {
    use std::io::Read;
    let mut b = [0u8; 24 * 64]; // struct input_event = 24 bytes on 64-bit
    // keys this device holds down: let go when it goes or drops events - a key held when the reader died stayed "down"
    // and blocked every combo with it (16 Dec 2026)
    let mut held: Vec<u16> = Vec::new();
    let release = |held: &mut Vec<u16>| for code in held.drain(..) { key_event(code, 0) };
    loop {
        let n = match f.read(&mut b) { Ok(0) | Err(_) => break, Ok(n) => n };
        for ev in b[..n].chunks_exact(24) {
            let typ = u16::from_ne_bytes([ev[16], ev[17]]);
            let code = u16::from_ne_bytes([ev[18], ev[19]]);
            let val = i32::from_ne_bytes([ev[20], ev[21], ev[22], ev[23]]);
            if typ == 0 && code == 3 { release(&mut held); continue; } // SYN_DROPPED: what's down is unknown now
            if typ != 1 || code as usize >= 768 { continue; } // EV_KEY only
            let code = mouse_alias(code);
            match val {
                1 if !held.contains(&code) => held.push(code),
                0 => held.retain(|&c| c != code),
                _ => {}
            }
            key_event(code, val);
        }
    }
    release(&mut held);
}

/// some mice send their side buttons as BTN_BACK / BTN_FORWARD instead of BTN_SIDE / BTN_EXTRA: the same Mouse4 / Mouse5
fn mouse_alias(code: u16) -> u16 {
    match code { 278 => 275, 277 => 276, c => c }
}

/// a mouse button can't be a hotkey through the portal (no key in xkb): such keys stay out of its list
fn is_mouse(keys: &str) -> bool {
    keys.split('+').any(|k| matches!(k, "Mouse3" | "Mouse4" | "Mouse5"))
}

fn key_event(code: u16, val: i32) {
    // val: 1 down, 0 up, 2 autorepeat
    for (i, p) in PTT.iter().enumerate() {
        let p = p.load(Ordering::Relaxed);
        let pair = |a: u16, b: u16| (code == a || code == b) && (p == a || p == b);
        if p != 0 && (code == p || pair(42, 54) || pair(29, 97) || pair(56, 100)) && (val == 0 || val == 1) {
            crate::recorder::PTT_HELD.store(crate::recorder::ptt_bit(&PTT_DOWN, i, val == 1), Ordering::Relaxed);
        }
    }
    let Ok(mut d) = DOWN.lock() else { return };
    let was = d[code as usize];
    if val == 1 { d[code as usize] = true; }
    if val == 0 { d[code as usize] = false; }
    if val != 1 || was {
        drop(d);
        if val == 0 { crate::keytrail::note(|g| crate::keytrail::linux_kind(code, g), false, false); }
        return;
    }
    let ctrl = d[29] || d[97];
    let alt = d[56] || d[100];
    let shift = d[42] || d[54];
    let meta = d[125] || d[126];
    drop(d);
    if let Ok(c) = COMBOS.lock() {
        use crate::hotmatch::{mods, on_press};
        let set: Vec<(u8, u32)> = c.iter().filter(|c| c.key == code).map(|c| (mods(c.ctrl, c.alt, c.shift, c.meta), c.seconds)).collect();
        drop(c);
        // Esc, Tab, Enter, Space, F4: the desktop's own keys with Alt
        let ids = if set.is_empty() { vec![] } else { on_press(&set, mods(ctrl, alt, shift, meta), matches!(code, 1 | 15 | 28 | 57 | 62 | 96)).0 };
        let hot = !ids.is_empty();
        fire(ids);
        crate::keytrail::note(|g| crate::keytrail::linux_kind(code, g), true, hot);
    }
}

// ---------------- X11: XInput2 raw events ----------------

/// server switch off:x11_keys (rec_core.rs sets it): X11 desktops without /dev/input go to the portal again
pub static X11_OFF: AtomicBool = AtomicBool::new(false);

/// STANDARDS K7: the X server's keys only on proof - an X11 session (`x11`), not switched off, and a portal WITHOUT
/// GlobalShortcuts (Xfce, Cinnamon, MATE: the interface isn't there, or no portal at all). KDE and GNOME on X11 whose
/// portal has shortcuts keep it (the keys people confirmed there stay); Wayland and evdev never get here.
fn use_x11_keys(x11: bool, off: bool, portal_shortcuts: bool) -> bool {
    x11 && !off && !portal_shortcuts
}

/// does the desktop's portal offer GlobalShortcuts? (its "version" property answers)
fn portal_has_shortcuts() -> bool {
    use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;
    let Ok(conn) = dbus::blocking::Connection::new_session() else { return false };
    let p = conn.with_proxy("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", Duration::from_secs(20));
    p.get::<u32>("org.freedesktop.portal.GlobalShortcuts", "version").is_ok()
}

/// 16 Dec 2026: Xfce, Cinnamon and MATE have no shortcuts portal and the Flatpak can't read /dev/input, so Echo heard
/// no key there at all (a Void Linux Xfce PC). XInput2's raw events on the root window bring every key press and
/// mouse button from the X server without taking it from the game (a key grab would), also while a fullscreen game
/// holds the keyboard (XInput 2.1+). X key codes are evdev's + 8, so key_event matches them as it does evdev's.
fn x11_open() -> Result<x11rb::rust_connection::RustConnection, String> {
    use x11rb::connection::Connection as _;
    use x11rb::protocol::xinput::{self, ConnectionExt as _};
    let (c, screen) = x11rb::connect(None).map_err(|e| e.to_string())?;
    let root = c.setup().roots.get(screen).ok_or("no screen")?.root;
    let v = c.xinput_xi_query_version(2, 2).map_err(|e| e.to_string())?.reply().map_err(|e| e.to_string())?;
    if (v.major_version, v.minor_version) < (2, 1) {
        return Err(format!("XInput {}.{}, 2.1 needed", v.major_version, v.minor_version));
    }
    let mask = xinput::XIEventMask::RAW_KEY_PRESS | xinput::XIEventMask::RAW_KEY_RELEASE
        | xinput::XIEventMask::RAW_BUTTON_PRESS | xinput::XIEventMask::RAW_BUTTON_RELEASE;
    // device 1 = every master device (XIAllMasterDevices): all keyboards and mice as one
    c.xinput_xi_select_events(root, &[xinput::EventMask { deviceid: 1, mask: vec![mask] }])
        .map_err(|e| e.to_string())?.check().map_err(|e| e.to_string())?;
    c.flush().map_err(|e| e.to_string())?;
    Ok(c)
}

fn x11_loop(c: x11rb::rust_connection::RustConnection) {
    use x11rb::connection::Connection as _;
    use x11rb::protocol::Event;
    let mut c = c;
    loop {
        match c.wait_for_event() {
            Ok(Event::XinputRawKeyPress(e)) => x11_key(e.detail, 1),
            Ok(Event::XinputRawKeyRelease(e)) => x11_key(e.detail, 0),
            Ok(Event::XinputRawButtonPress(e)) => { if let Some(k) = x11_button(e.detail) { key_event(k, 1) } }
            Ok(Event::XinputRawButtonRelease(e)) => { if let Some(k) = x11_button(e.detail) { key_event(k, 0) } }
            Ok(_) => {}
            // the X server went (the desktop restarts): connect again, else wait and try again
            Err(e) => {
                crate::recorder::log_line(&format!("hotkey: X11 connection lost ({e}) - connecting again"));
                loop {
                    std::thread::sleep(Duration::from_secs(3));
                    if let Ok(n) = x11_open() { c = n; break; }
                }
            }
        }
    }
}

/// an X key code (evdev's + 8) as a press (1) or release (0)
fn x11_key(detail: u32, val: i32) {
    static FIRST: std::sync::Once = std::sync::Once::new();
    FIRST.call_once(|| crate::recorder::log_line("hotkey: X11 keys are coming in"));
    if let Some(code) = detail.checked_sub(8).filter(|c| *c < 768) {
        key_event(code as u16, val);
    }
}

/// X mouse buttons as Echo's mouse keys: 2 middle = Mouse3, 8 back = Mouse4, 9 forward = Mouse5 (4-7 are the wheel)
fn x11_button(b: u32) -> Option<u16> {
    match b { 2 => Some(274), 8 => Some(275), 9 => Some(276), _ => None }
}

// ---------------- XDG GlobalShortcuts portal ----------------

/// the portal asked who Echo is: the next try registers link.echoclip.Echo first
static NEED_APP_ID: AtomicBool = AtomicBool::new(false);

/// GNOME's refusal for an app without an id (and not any other failure)
fn needs_app_id(err: &str) -> bool {
    let e = err.to_lowercase();
    e.contains("app id") || e.contains("app_id") || e.contains("application id")
}

fn portal_loop() -> Result<(), String> {
    use dbus::arg::{PropMap, RefArg, Variant};
    use dbus::blocking::Connection;
    use dbus::message::MatchRule;
    // Flatpak first start: no shortcut dialog on top of the Welcome screen
    while !crate::linuxutil::portals_open() { std::thread::sleep(Duration::from_millis(500)); }
    let conn = Connection::new_session().map_err(|e| e.to_string())?;
    // GNOME's portal answers "An app id is required" to an app that didn't say who it is (an AppImage, a tar.gz):
    // only then Echo names itself with the id of its menu entry, before any other portal call on this connection.
    // KDE takes Echo without it, and its saved keys stay where they are (STANDARDS K7). 8 Dec 2026, Ubuntu 26.10.
    if NEED_APP_ID.load(Ordering::Relaxed) {
        let reg = conn.with_proxy("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", Duration::from_secs(10));
        let r: Result<(), _> = reg.method_call("org.freedesktop.host.portal.Registry", "Register", ("link.echoclip.Echo", PropMap::new()));
        crate::recorder::log_line(&match r {
            Ok(()) => "hotkey: portal: Echo named itself link.echoclip.Echo (the desktop asked for an app id)".to_string(),
            Err(e) => format!("hotkey: portal: couldn't name Echo for the portal: {e}"),
        });
    }
    let sender = conn.unique_name().trim_start_matches(':').replace('.', "_");
    let proxy = conn.with_proxy("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", Duration::from_secs(30));
    let iface = "org.freedesktop.portal.GlobalShortcuts";
    // Activated / Deactivated signals carry (session, shortcut id, timestamp, options)
    let ids: std::sync::Arc<Mutex<HashMap<String, Vec<u32>>>> = Default::default();
    for (sig, down) in [("Activated", true), ("Deactivated", false)] {
        let ids = ids.clone();
        conn.add_match(MatchRule::new_signal(iface, sig), move |_: (), _, msg| {
            if let (Some(_), Some(id)) = msg.get2::<dbus::Path, String>() {
                // the Show / hide Echo key: the portal may hand over an XDG activation token, so KWin lets the
                // window come to the front (focus stealing prevention) - the native app takes it (activation_token())
                if id == "show" && down {
                    let (_, _, _, o) = msg.get4::<dbus::Path, String, u64, PropMap>();
                    let tok = o.as_ref().and_then(|o| o.get("activation_token")).and_then(|v| v.0.as_str().map(String::from));
                    *TOKEN.lock().unwrap_or_else(|e| e.into_inner()) = tok.filter(|t| !t.is_empty()).map(|t| (t, Instant::now()));
                }
                if let Some(i) = (0..3).find(|i| ptt_id(*i) == id) {
                    crate::recorder::PTT_HELD.store(crate::recorder::ptt_bit(&PTT_DOWN, i, down), Ordering::Relaxed);
                } else if down {
                    let jobs = ids.lock().unwrap().get(&id).cloned().unwrap_or_default();
                    fire(jobs);
                }
            }
            true
        }).map_err(|e| e.to_string())?;
    }
    // the answer to our BindShortcuts dialog (OK or Cancel): the screen-share dialog may come next
    let me = format!("echo{}_", std::process::id());
    conn.add_match(MatchRule::new_signal("org.freedesktop.portal.Request", "Response"), move |_: (), _, msg| {
        if msg.path().map_or(false, |p| { let p = p.to_string(); p.contains(&me) && p.ends_with('b') }) {
            // the answer lists the keys KDE really uses (you may have picked others, or none)
            if let (_, Some(res)) = msg.get2::<u32, PropMap>() {
                if let Some(v) = res.get("shortcuts") { take_shortcuts(&v.0); }
            }
            crate::linuxutil::set_shortcuts_settled("shortcut dialog answered");
        }
        true
    }).map_err(|e| e.to_string())?;
    // keys changed in KDE's System Settings while Echo runs
    conn.add_match(MatchRule::new_signal(iface, "ShortcutsChanged"), move |_: (), _, msg| {
        let mut it = msg.iter_init();
        it.next();
        if let Some(v) = it.get_refarg() { take_shortcuts(&*v); }
        true
    }).map_err(|e| e.to_string())?;
    // 16 Dec 2026 (bug hunt A13): the desktop closed Echo's session, or the portal restarted (a crash, an update) - the
    // keys stopped until Echo restarted. Closed for the session in use binds again; a new portal starts over.
    let current: std::sync::Arc<Mutex<String>> = Default::default();
    let restarted: std::sync::Arc<AtomicBool> = Default::default();
    {
        let current = current.clone();
        conn.add_match(MatchRule::new_signal("org.freedesktop.portal.Session", "Closed"), move |_: (), _, msg| {
            let path = msg.path().map(|p| p.to_string()).unwrap_or_default();
            if closed_is_mine(&path, &current.lock().unwrap_or_else(|e| e.into_inner())) {
                crate::recorder::log_line("hotkey: portal: the desktop closed Echo's shortcut session - binding again");
                PORTAL_DIRTY.store(true, Ordering::Relaxed);
            }
            true
        }).map_err(|e| e.to_string())?;
        let restarted = restarted.clone();
        // gone, then a new owner: a restart (a new owner alone is the portal starting on Echo's first call)
        let mut went = false;
        conn.add_match(MatchRule::new_signal("org.freedesktop.DBus", "NameOwnerChanged"), move |_: (), _, msg| {
            if let (Some(name), Some(old), Some(new)) = msg.get3::<String, String, String>() {
                if name == "org.freedesktop.portal.Desktop" {
                    went |= !old.is_empty() && new.is_empty();
                    if went && !new.is_empty() {
                        restarted.store(true, Ordering::Relaxed);
                    }
                }
            }
            true
        }).map_err(|e| e.to_string())?;
    }
    let mut bound_at: Option<Instant> = None;
    let mut n = 0u32;
    PORTAL_DIRTY.store(true, Ordering::Relaxed);
    let mut session: Option<dbus::Path<'static>> = None;
    loop {
        if restarted.load(Ordering::Relaxed) {
            ptt_session_over();
            return Err("the portal started again - binding the keys again".into());
        }
        if PORTAL_DIRTY.swap(false, Ordering::Relaxed) {
            ptt_session_over();
            // a session's shortcuts can only be bound once: close it and make a new one
            if let Some(s) = session.take() {
                let sp = conn.with_proxy("org.freedesktop.portal.Desktop", s, Duration::from_secs(5));
                let _: Result<(), _> = sp.method_call("org.freedesktop.portal.Session", "Close", ());
            }
            n += 1;
            let tok = format!("echo{}_{n}", std::process::id());
            let mut opt = PropMap::new();
            opt.insert("handle_token".into(), Variant(Box::new(format!("{tok}r")) as Box<dyn RefArg>));
            opt.insert("session_handle_token".into(), Variant(Box::new(tok.clone()) as Box<dyn RefArg>));
            let _: (dbus::Path,) = proxy.method_call(iface, "CreateSession", (opt,)).map_err(|e| {
                let e = e.to_string();
                if needs_app_id(&e) { NEED_APP_ID.store(true, Ordering::Relaxed); }
                e
            })?;
            let sp = dbus::Path::from(format!("/org/freedesktop/portal/desktop/session/{sender}/{tok}"));
            std::thread::sleep(Duration::from_millis(300));
            let mut list: Vec<(String, PropMap)> = Vec::new();
            let mut idk: HashMap<String, String> = HashMap::new();
            let combos: Vec<(String, u32)> = COMBOS.lock().unwrap().iter().map(|c| (c.keys.clone(), c.seconds)).collect();
            let mut map = portal_groups(&combos);
            let ids_file = crate::settings::data_dir().join("portal-ids.json");
            let mut saved: HashMap<String, String> = std::fs::read_to_string(&ids_file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            if keep_ids(&mut map, &mut saved) {
                let _ = std::fs::write(&ids_file, serde_json::to_string(&saved).unwrap_or_default());
            }
            for (id, keys, jobs) in &map {
                let what: Vec<String> = jobs.iter().map(|s| match *s { 0 => "Screenshot".to_string(), s if s == u32::MAX => "Bookmark".into(),
                    SHOW => "Show / hide Echo".into(),
                    s if s == u32::MAX - 4 => "Privacy (pause + empty the buffer)".into(),
                    s if s > 100_000 => "Echo action".into(), s => format!("Save last {s} s") }).collect();
                let mut m = PropMap::new();
                m.insert("description".into(), Variant(Box::new(format!("Echo: {}", what.join(" + "))) as Box<dyn RefArg>));
                if let Some(t) = trigger(keys) { m.insert("preferred_trigger".into(), Variant(Box::new(t) as Box<dyn RefArg>)); }
                idk.insert(id.clone(), keys.clone());
                list.push((id.clone(), m));
            }
            let map: HashMap<String, Vec<u32>> = map.into_iter().map(|(id, _, jobs)| (id, jobs)).collect();
            for (i, ptt) in PTT_CODE.lock().unwrap().clone().into_iter().enumerate() {
                if is_mouse(&ptt) { continue; }
                let mut m = PropMap::new();
                let what = if i == 0 { "Echo: push to talk".to_string() } else { format!("Echo: push to talk ({})", i + 1) };
                m.insert("description".into(), Variant(Box::new(what) as Box<dyn RefArg>));
                if let Some(t) = trigger(&ptt) { m.insert("preferred_trigger".into(), Variant(Box::new(t) as Box<dyn RefArg>)); }
                list.push((ptt_id(i), m));
                idk.insert(ptt_id(i), ptt);
            }
            *ID_KEYS.lock().unwrap() = Some(idk);
            *ids.lock().unwrap() = map;
            let mut opt = PropMap::new();
            opt.insert("handle_token".into(), Variant(Box::new(format!("{tok}b")) as Box<dyn RefArg>));
            let _: (dbus::Path,) = proxy.method_call(iface, "BindShortcuts", (sp.clone(), list, "", opt)).map_err(|e| e.to_string())?;
            NONE_HERE.store(false, std::sync::atomic::Ordering::Relaxed); // it wasn't up yet at login
            crate::recorder::log_line("hotkey: shortcuts sent to the KDE portal (confirm them in the KDE dialog)");
            *current.lock().unwrap_or_else(|e| e.into_inner()) = sp.to_string();
            session = Some(sp);
            bound_at.get_or_insert_with(Instant::now);
        }
        // no answer (dialog ignored / portal without one): don't hold recording back forever
        if bound_at.is_some_and(|t| t.elapsed() > Duration::from_secs(90)) { crate::linuxutil::set_shortcuts_settled("no answer to the shortcut dialog"); }
        conn.process(Duration::from_millis(500)).map_err(|e| e.to_string())?;
    }
}

/// The portal's shortcuts: (id, keys, jobs). KDE takes a key for one shortcut only, so a key with several jobs (11 Dec
/// 2026) is ONE shortcut that runs them all, under the id of its first job ("k<index>" in the list, or "show" when one
/// of them is Show / hide Echo, which keeps its id so KDE keeps its key). Mouse buttons can't be portal keys.
fn portal_groups(combos: &[(String, u32)]) -> Vec<(String, String, Vec<u32>)> {
    let mut out: Vec<(String, String, Vec<u32>)> = Vec::new();
    for (i, (keys, secs)) in combos.iter().enumerate() {
        if is_mouse(keys) { continue; }
        if let Some(g) = out.iter_mut().find(|g| g.1 == *keys) {
            g.2.push(*secs);
            if *secs == SHOW { g.0 = "show".into(); }
            continue;
        }
        let id = if *secs == SHOW { "show".to_string() } else { format!("k{i}") };
        out.push((id, keys.clone(), vec![*secs]));
    }
    out
}

/// The portal's session ends: a push-to-talk key that is down now never says that it was let go, and the microphone stayed open until the
/// next press (K7 check, 23 Dec 2026; Windows has pttwatch.rs for the same)
fn ptt_session_over() {
    if PTT_DOWN.swap(0, Ordering::Relaxed) != 0 {
        crate::recorder::PTT_HELD.store(false, Ordering::Relaxed);
        crate::recorder::log_line("hotkey: portal: push-to-talk let go, the shortcut session ended while the key was down");
    }
}

/// a Session.Closed signal is for the session in use (not one Echo closed itself to bind again)
fn closed_is_mine(closed: &str, current: &str) -> bool {
    !current.is_empty() && closed == current
}

/// Each key keeps the shortcut id it got the first time (saved in portal-ids.json, never taken back): the ids were list
/// places, and KDE keeps the key it stored per id - deleting the first row moved every other key to another job (Alt+F10
/// saved 3 min, 16 Dec 2026, bug hunt A7). A key seen for the first time keeps its place's id (so a setup from before
/// keeps every id it had); one whose place's id is taken gets a new number. "show" stays "show".
fn keep_ids(groups: &mut [(String, String, Vec<u32>)], saved: &mut HashMap<String, String>) -> bool {
    let mut changed = false;
    for g in groups.iter_mut() {
        if g.0 == "show" {
            continue;
        }
        if let Some(id) = saved.get(&g.1) {
            g.0 = id.clone();
            continue;
        }
        if saved.values().any(|v| *v == g.0) {
            let n = saved.values().filter_map(|v| v.strip_prefix('k')?.parse::<u32>().ok()).max().map_or(0, |m| m + 1);
            g.0 = format!("k{n}");
        }
        saved.insert(g.1.clone(), g.0.clone());
        changed = true;
    }
    changed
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
mod tests {
    #[test]
    fn portal_closed_rebinds() {
        let cur = "/org/freedesktop/portal/desktop/session/1_42/echo99_2";
        assert!(super::closed_is_mine(cur, cur));
        assert!(!super::closed_is_mine("/org/freedesktop/portal/desktop/session/1_42/echo99_1", cur), "the one Echo closed itself");
        assert!(!super::closed_is_mine(cur, ""), "nothing bound yet");
    }

    #[test]
    fn a_session_that_ends_closes_the_microphone() {
        use std::sync::atomic::Ordering::Relaxed;
        let held = |i, down| crate::recorder::PTT_HELD.store(crate::recorder::ptt_bit(&super::PTT_DOWN, i, down), Relaxed);
        held(0, true);
        held(1, true);
        super::ptt_session_over();
        assert!(!crate::recorder::PTT_HELD.load(Relaxed));
        // the next press and its end count as always
        held(0, true);
        assert!(crate::recorder::PTT_HELD.load(Relaxed));
        held(0, false);
        assert!(!crate::recorder::PTT_HELD.load(Relaxed));
        super::ptt_session_over();
    }

    #[test]
    fn portal_ids_do_not_shift_when_a_row_goes() {
        let c = |v: &[(&str, u32)]| v.iter().map(|(k, s)| (k.to_string(), *s)).collect::<Vec<_>>();
        let mut saved = std::collections::HashMap::new();
        let mut g = super::portal_groups(&c(&[("Alt+F9", 30), ("Alt+F10", 180), ("Alt+F11", 0)]));
        assert!(super::keep_ids(&mut g, &mut saved));
        let ids: Vec<&str> = g.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(ids, ["k0", "k1", "k2"], "a setup from before keeps its ids");
        // the first row goes, a new key comes at the end
        let mut g = super::portal_groups(&c(&[("Alt+F10", 180), ("Alt+F11", 0), ("Alt+F8", 60)]));
        super::keep_ids(&mut g, &mut saved);
        let got: Vec<(&str, &str)> = g.iter().map(|x| (x.0.as_str(), x.1.as_str())).collect();
        assert_eq!(got, [("k1", "Alt+F10"), ("k2", "Alt+F11"), ("k3", "Alt+F8")]);
        assert!(!super::keep_ids(&mut g, &mut saved), "nothing new to save");
    }

    #[test]
    fn a_dead_reader_frees_its_path() {
        // a device that sends KEY_F24 down and then goes: its path is free again and the key isn't left down
        let d = std::env::temp_dir().join(format!("echo-evdev-{}", std::process::id()));
        let mut ev = vec![0u8; 24];
        ev[16..18].copy_from_slice(&1u16.to_ne_bytes());
        ev[18..20].copy_from_slice(&194u16.to_ne_bytes());
        ev[20..24].copy_from_slice(&1i32.to_ne_bytes());
        std::fs::write(&d, &ev).unwrap();
        let open: std::sync::Mutex<std::collections::HashSet<std::path::PathBuf>> = std::sync::Mutex::new([d.clone()].into());
        super::reader(std::fs::File::open(&d).unwrap(), &d, &open);
        assert!(open.lock().unwrap().is_empty(), "opened again when it comes back");
        assert!(!super::DOWN.lock().unwrap()[194], "its key let go");
        let _ = std::fs::remove_file(&d);
    }

    /// 16 Dec 2026: every name the key capture can give has an evdev code (the Menu key had none)
    #[test]
    fn every_capturable_key_has_a_code() {
        for k in crate::hotkey_names::CAPTURABLE {
            assert!(super::key_of(k).is_some(), "{k}");
        }
    }
    #[test]
    fn evdev_needs_a_keyboard() {
        // read from this PC's sysfs: a keyboard, its mouse part, a power button, a sound jack
        assert!(super::has_letter_keys("1000000000007 ff980000000007ff febeffdfffefffff fffffffffffffffe"));
        assert!(!super::has_letter_keys("1f0000 0 0 0 0"));
        assert!(!super::has_letter_keys("8000 10000000000000 0"));
        assert!(!super::has_letter_keys("0"));
        assert!(!super::has_letter_keys(""));
        // a game controller: buttons (BTN_SOUTH ... 0x130-0x13e) only
        assert!(!super::has_letter_keys("7fdb000000000000 0 0 0 0"));
    }
    #[test]
    fn a_security_key_or_a_mouse_is_no_keyboard() {
        use super::{device_of, keyboards, Device::*};
        // read from sysfs: a keyboard, and a mouse whose receiver says it has every key
        let board = "1000000000007 ff980000000007ff febeffdfffefffff fffffffffffffffe";
        let mouse = "3f00733fff 0 0 483ffff17aff32d bfd4444600000000 ffff0001 130ff38b17d007 ffe77bfad9415fed fdbeffdf77cfffff fffffffffffffffe";
        assert_eq!(device_of(board, "31e3\n", false), Keyboard);
        assert_eq!(device_of(mouse, "046d\n", false), Both);
        assert_eq!(device_of("1f0000 0 0 0 0", "31e3\n", false), Other);
        // a security key says it has a keyboard's keys
        assert_eq!(device_of(board, "1050\n", false), Token);
        assert_eq!(device_of(board, "20a0\n", true), Token);

        assert_eq!(keyboards(&[(Token, true), (Keyboard, false)]), 0, "the desktop's shortcuts then");
        assert_eq!(keyboards(&[(Token, true)]), 0);
        assert_eq!(keyboards(&[(Both, true), (Keyboard, false)]), 0, "only the mouse is open");
        // everybody else stays where they were
        assert_eq!(keyboards(&[(Both, true), (Other, true)]), 1, "a keyboard with a touchpad, the only one");
        assert_eq!(keyboards(&[(Both, true), (Keyboard, true), (Token, true)]), 2);
        assert_eq!(keyboards(&[(Keyboard, true), (Keyboard, false)]), 1, "one keyboard is open, a laptop's own isn't");
        assert_eq!(keyboards(&[(Other, true), (Other, false)]), 0);
    }
    #[test]
    fn only_the_app_id_refusal_registers() {
        assert!(super::needs_app_id("An app id is required"));
        assert!(super::needs_app_id("org.freedesktop.DBus.Error.AccessDenied: Application ID not specified"));
        assert!(!super::needs_app_id("org.freedesktop.DBus.Error.ServiceUnknown: The name is not activatable"));
        assert!(!super::needs_app_id("Timeout was reached"));
    }

    #[test]
    fn a_desktop_without_shortcuts_does_not_hold_recording_back() {
        assert!(!crate::linuxutil::shortcuts_settled());
        let mut last = String::new();
        let e = "No such interface “org.freedesktop.portal.GlobalShortcuts” on object at path /org/freedesktop/portal/desktop";
        super::portal_failed("a timeout".into(), &mut last);
        assert!(!super::no_shortcuts());
        super::portal_failed(e.into(), &mut last);
        assert!(super::no_shortcuts());
        assert!(crate::linuxutil::shortcuts_settled());
        assert_eq!(last, e);
    }

    #[test]
    fn numpad_keys_have_portal_names() {
        assert_eq!(super::xkb_of("NumpadMultiply").as_deref(), Some("KP_Multiply"));
        assert_eq!(super::xkb_of("Numpad7").as_deref(), Some("KP_7"));
        assert_eq!(super::xkb_of("NumpadEnter").as_deref(), Some("KP_Enter"));
    }

    #[test]
    fn shared_keys_are_one_portal_shortcut() {
        let combos = vec![("Alt+F10".to_string(), 30), ("Alt+F11".to_string(), 180), ("Alt+F10".to_string(), 0), ("Mouse4".to_string(), 60), ("Mouse4".to_string(), 0)];
        let g = super::portal_groups(&combos);
        assert_eq!(g, vec![("k0".to_string(), "Alt+F10".to_string(), vec![30, 0]), ("k1".to_string(), "Alt+F11".to_string(), vec![180])]);
        // Show / hide keeps its id when it shares a key
        let g = super::portal_groups(&[("Alt+F12".to_string(), 30), ("Alt+F12".to_string(), super::SHOW)]);
        assert_eq!(g[0].0, "show");
        assert_eq!(g[0].2, vec![30, super::SHOW]);
    }

    #[test]
    fn mouse_buttons_are_keys() {
        assert_eq!(super::key_of("Mouse4"), Some(275));
        // X11's raw events: key codes are evdev's + 8, mouse buttons 2 / 8 / 9 are Mouse3-5, the wheel is no key
        assert_eq!(super::x11_button(8), super::key_of("Mouse4"));
        assert_eq!(super::x11_button(2), super::key_of("Mouse3"));
        assert_eq!(super::x11_button(4), None);
        // the X server's keys: only an X11 desktop whose portal has no shortcuts (Xfce), never KDE / GNOME with them
        assert!(super::use_x11_keys(true, false, false));
        assert!(!super::use_x11_keys(true, false, true), "KDE / GNOME on X11 keep the portal");
        assert!(!super::use_x11_keys(false, false, false), "Wayland");
        assert!(!super::use_x11_keys(true, true, false), "server switch off:x11_keys");
        assert_eq!(super::key_of("Mouse5"), Some(276));
        assert_eq!(super::mouse_alias(278), 275);
        assert_eq!(super::mouse_alias(277), 276);
        assert_eq!(super::mouse_alias(30), 30);
        assert!(super::is_mouse("Alt+Mouse4"));
        assert!(!super::is_mouse("Alt+F10"));
        assert_eq!(super::trigger("Mouse4"), None);
    }
}
