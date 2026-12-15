//! Linux global hotkeys (Wayland has no key hooks for apps).
//! 1) evdev: read /dev/input/event* directly (user must be in the `input` group) - keys are set in Echo.
//! 2) fallback: XDG GlobalShortcuts portal (KDE asks once to confirm / lets you change the keys).
//! Same API as hotkey.rs on Windows: set(), set_ptt(), start(). Mouse buttons (Mouse3-5) work with evdev only.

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
        "MetaLeft" => 125, "MetaRight" => 126,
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

pub fn set_ptt(code: &str) {
    set_ptt_keys(&[code]);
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
    let readable = std::fs::read_dir("/dev/input").ok().map_or(0, |rd| rd.flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("event"))
        .filter(|e| std::fs::File::open(e.path()).is_ok()).count());
    if readable > 0 {
        crate::recorder::log_line(&format!("hotkey: evdev ({readable} input devices)"));
        std::thread::spawn(evdev_loop);
    } else {
        crate::recorder::log_line("hotkey: no access to /dev/input (not in the 'input' group) - using the KDE shortcuts portal");
        PORTAL.store(true, Ordering::Relaxed);
        std::thread::spawn(|| {
            // the same failure every 5 s filled a log with one line (GNOME, 8 Dec 2026): each new one is written once
            let mut last = String::new();
            loop {
                if let Err(e) = portal_loop() { portal_failed(e, &mut last); }
                std::thread::sleep(Duration::from_secs(5));
            }
        });
    }
}

/// The portal gave an error: no shortcut dialog is open, so the Flatpak's recording has nothing to wait for. Cinnamon,
/// MATE and Xfce have no GlobalShortcuts at all, and Echo stayed on "Starting…" for ever there (14 Dec 2026).
fn portal_failed(e: String, last: &mut String) {
    if e != *last { crate::recorder::log_line(&format!("hotkey: portal: {e}")); }
    *last = e;
    crate::linuxutil::set_shortcuts_settled("no shortcut dialog on this desktop");
}

// ---------------- evdev ----------------

/// shared key state across all keyboards (modifier on one device, key on another)
static DOWN: Mutex<[bool; 768]> = Mutex::new([false; 768]);

fn evdev_loop() {
    let mut open: HashMap<std::path::PathBuf, ()> = HashMap::new();
    loop {
        if let Ok(rd) = std::fs::read_dir("/dev/input") {
            for e in rd.flatten() {
                let p = e.path();
                if !e.file_name().to_string_lossy().starts_with("event") || open.contains_key(&p) { continue; }
                if let Ok(f) = std::fs::File::open(&p) {
                    open.insert(p.clone(), ());
                    std::thread::spawn(move || read_dev(f));
                }
            }
        }
        // new devices (a keyboard plugged in later); dead ones are retried
        std::thread::sleep(Duration::from_secs(3));
        open.retain(|p, _| p.exists());
    }
}

fn read_dev(mut f: std::fs::File) {
    use std::io::Read;
    let mut b = [0u8; 24 * 64]; // struct input_event = 24 bytes on 64-bit
    loop {
        let n = match f.read(&mut b) { Ok(0) | Err(_) => return, Ok(n) => n };
        for ev in b[..n].chunks_exact(24) {
            let typ = u16::from_ne_bytes([ev[16], ev[17]]);
            let code = u16::from_ne_bytes([ev[18], ev[19]]);
            let val = i32::from_ne_bytes([ev[20], ev[21], ev[22], ev[23]]);
            if typ != 1 || code as usize >= 768 { continue; } // EV_KEY only
            key_event(mouse_alias(code), val);
        }
    }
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
    if val != 1 || was { return; }
    let ctrl = d[29] || d[97];
    let alt = d[56] || d[100];
    let shift = d[42] || d[54];
    let meta = d[125] || d[126];
    drop(d);
    if let Ok(c) = COMBOS.lock() {
        let ids: Vec<u32> = c.iter().filter(|c| c.key == code && c.ctrl == ctrl && c.alt == alt && c.shift == shift && c.meta == meta).map(|c| c.seconds).collect();
        drop(c);
        fire(ids);
    }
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
    let mut bound_at: Option<Instant> = None;
    let mut n = 0u32;
    PORTAL_DIRTY.store(true, Ordering::Relaxed);
    let mut session: Option<dbus::Path<'static>> = None;
    loop {
        if PORTAL_DIRTY.swap(false, Ordering::Relaxed) {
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
            let map = portal_groups(&combos);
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
            crate::recorder::log_line("hotkey: shortcuts sent to the KDE portal (confirm them in the KDE dialog)");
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
        super::portal_failed(e.into(), &mut last);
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
        assert_eq!(super::key_of("Mouse5"), Some(276));
        assert_eq!(super::mouse_alias(278), 275);
        assert_eq!(super::mouse_alias(277), 276);
        assert_eq!(super::mouse_alias(30), 30);
        assert!(super::is_mouse("Alt+Mouse4"));
        assert!(!super::is_mouse("Alt+F10"));
        assert_eq!(super::trigger("Mouse4"), None);
    }
}
