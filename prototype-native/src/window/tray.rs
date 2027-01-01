//! Echo's tray icon + menu (Open Echo / Save clip / Start / stop recording / Pause / resume recording = privacy mode /
//! Quit; left click = open).
//! Windows: tray-icon (the crate Tauri used for Echo's tray; it lives on the UI thread, whose message loop winit
//! runs). Linux: ksni (StatusNotifierItem over D-Bus - KDE, GNOME with the AppIndicator extension).
//! Menu clicks go through rec_core's event queue / worker threads, never straight into the UI.
use crate::rec_core::{self, Ev};
use std::sync::atomic::{AtomicBool, Ordering};

static EXISTS: AtomicBool = AtomicBool::new(false);

pub fn exists() -> bool {
    EXISTS.load(Ordering::Relaxed)
}

/// Linux: the tray couldn't start yet and is tried again (the panel can start after Echo at login)
static WAITING: AtomicBool = AtomicBool::new(false);

/// a tray may still come: closing the window minimizes instead of quitting (else recording stopped at the first
/// close after a login where the panel was late, 16 Dec 2026, bug hunt A15). After the retries, closing quits as
/// before - with no tray there's no other way to quit.
pub fn waiting() -> bool {
    WAITING.load(Ordering::Relaxed)
}

/// what closing the window does: (to the tray, minimize)
pub fn on_close(close_to_tray: bool, tray: bool, waiting: bool) -> (bool, bool) {
    (close_to_tray && tray, close_to_tray && !tray && waiting)
}

/// What the tray icon says under the mouse: a new version first, then what the recorder does, the game, and why it doesn't
/// record. All of it was "Echo" (23 Dec 2026). Windows cuts at 127 letters, so the reason comes last.
fn tip_text(update: Option<&str>, state: &str, more: &str) -> String {
    let tr = crate::i18n::tr;
    let head = update.map_or("Echo".to_string(), |v| tr(&format!("Echo - update {v} ready")));
    let all = [head, tr(state), tr(more)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
    let mut room = 127;
    all.chars().take_while(|c| { room -= c.len_utf16() as i32; room >= 0 }).collect()
}

thread_local! {
    /// (the new version, the state, the game or the reason), and the text the icon has now
    static SAID: std::cell::RefCell<(Option<String>, String, String, String)> = const { std::cell::RefCell::new((None, String::new(), String::new(), String::new())) };
}
fn say(change: impl FnOnce(&mut (Option<String>, String, String, String))) {
    let new = SAID.with(|s| {
        let mut s = s.borrow_mut();
        change(&mut s);
        if !exists() {
            return None; // Linux: the panel may come later, the next look tells it
        }
        let t = tip_text(s.0.as_deref(), &s.1, &s.2);
        (s.3 != t).then(|| { s.3 = t.clone(); t })
    });
    let Some(t) = new else { return };
    #[cfg(windows)]
    TRAY.with(|x| if let Some(x) = x.borrow().as_ref() { let _ = x.set_tooltip(Some(&t)); });
    #[cfg(target_os = "linux")]
    linux::tip(t);
}
/// Once a second from the status card; the icon only hears of a change. UI thread.
pub fn state(state: &str, more: &str) {
    say(|s| { s.1 = state.into(); s.2 = more.into(); });
}

fn icon_rgba(size: u32) -> Option<(Vec<u8>, u32)> {
    let png = include_bytes!("../../../src-tauri/icons/icon.png");
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?;
    let img = img.resize_exact(size, size, image::imageops::FilterType::Triangle).to_rgba8();
    Some((img.into_raw(), size))
}

fn menu_action(id: &str) {
    match id {
        "open" => rec_core::push(Ev::Show),
        "save" => { std::thread::spawn(|| { let _ = rec_core::do_save(None); }); }
        "long" => { std::thread::spawn(|| { let _ = rec_core::do_session(); }); }
        "pause" => { std::thread::spawn(rec_core::do_privacy); }
        "quit" => rec_core::push(Ev::Quit),
        "update" => rec_core::push(Ev::Update),
        _ => {}
    }
}

#[cfg(windows)]
thread_local! {
    static TRAY: std::cell::RefCell<Option<tray_icon::TrayIcon>> = const { std::cell::RefCell::new(None) };
    static MENU: std::cell::RefCell<Option<(tray_icon::menu::Menu, Option<tray_icon::menu::MenuItem>)>> = const { std::cell::RefCell::new(None) };
}

/// An update is ready (setup.rs check_updates): people who keep Echo in the tray never see the sidebar card, so the
/// tray menu gets "Update to Echo X" on top + the tooltip says so (no popup over games). UI thread.
pub fn update_ready(version: &str) {
    #[cfg(windows)]
    {
        use tray_icon::menu::MenuItem;
        let label = format!("Update to Echo {version} (restarts Echo)");
        MENU.with(|m| {
            let mut m = m.borrow_mut();
            let Some((menu, item)) = m.as_mut() else { return };
            match item {
                Some(i) => i.set_text(&label),
                None => {
                    let i = MenuItem::with_id("update", &label, true, None);
                    if menu.insert(&i, 0).is_ok() {
                        *item = Some(i);
                    }
                }
            }
        });
    }
    #[cfg(target_os = "linux")]
    linux::update_ready(version);
    say(|s| s.0 = Some(version.to_string()));
}

/// 16 Dec 2026: the offer was taken back (setup::offer_gone) - the menu item and the tooltip go again.
pub fn update_gone() {
    #[cfg(windows)]
    {
        MENU.with(|m| {
            let mut m = m.borrow_mut();
            let Some((menu, item)) = m.as_mut() else { return };
            if let Some(i) = item.take() {
                let _ = menu.remove(&i);
            }
        });
    }
    #[cfg(target_os = "linux")]
    linux::update_gone();
    say(|s| s.0 = None);
}

/// UI thread, once.
pub fn start() {
    if std::env::var("ECHO_NO_TRAY").is_ok() {
        return;
    }
    #[cfg(windows)]
    {
        use tray_icon::menu::{Menu, MenuEvent, MenuItem};
        use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
        let menu = Menu::new();
        let rec_ok = rec_core::can_record();
        // in Echo's language (bug hunt 2 H4: always English; the packs have these texts)
        let tr = crate::i18n::tr;
        let items = [
            MenuItem::with_id("open", tr("Open Echo"), true, None),
            MenuItem::with_id("save", tr("Save clip"), rec_ok, None),
            MenuItem::with_id("long", tr("Start / stop recording"), rec_ok, None),
            MenuItem::with_id("pause", tr("Pause / resume recording"), rec_ok, None),
            MenuItem::with_id("quit", tr("Quit"), true, None),
        ];
        let _ = menu.append_items(&[&items[0], &items[1], &items[2], &items[3], &items[4]]);
        MenuEvent::set_event_handler(Some(|e: MenuEvent| menu_action(e.id.0.as_str())));
        TrayIconEvent::set_event_handler(Some(|e: TrayIconEvent| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                rec_core::push(Ev::Show);
            }
        }));
        MENU.with(|m| *m.borrow_mut() = Some((menu.clone(), None)));
        let mut b = TrayIconBuilder::new().with_tooltip("Echo").with_menu(Box::new(menu)).with_menu_on_left_click(false);
        if let Some((rgba, s)) = icon_rgba(32) {
            if let Ok(i) = tray_icon::Icon::from_rgba(rgba, s, s) {
                b = b.with_icon(i);
            }
        }
        match b.build() {
            Ok(t) => {
                TRAY.with(|x| *x.borrow_mut() = Some(t));
                EXISTS.store(true, Ordering::Relaxed);
            }
            Err(e) => echo_core::recorder::log_line(&format!("tray: {e}")),
        }
    }
    #[cfg(target_os = "linux")]
    linux::start();
}

/// Echo's language changed (i18n::apply): the menu's texts follow at once. The Windows menu is built once at start, so
/// it kept the old language until Echo was restarted (21 Dec 2026). UI thread.
pub fn relang() {
    #[cfg(windows)]
    MENU.with(|m| {
        let m = m.borrow();
        let Some((menu, _)) = m.as_ref() else { return };
        for kind in menu.items() {
            let Some(i) = kind.as_menuitem() else { continue };
            let english = match i.id().0.as_str() {
                "open" => "Open Echo",
                "save" => "Save clip",
                "long" => "Start / stop recording",
                "pause" => "Pause / resume recording",
                "quit" => "Quit",
                _ => continue,
            };
            i.set_text(crate::i18n::tr(english));
        }
    });
    #[cfg(target_os = "linux")]
    linux::relang();
}

pub fn stop() {
    #[cfg(windows)]
    {
        TRAY.with(|x| x.borrow_mut().take());
        MENU.with(|x| x.borrow_mut().take());
    }
    #[cfg(target_os = "linux")]
    linux::stop();
    EXISTS.store(false, Ordering::Relaxed);
    SAID.with(|s| s.borrow_mut().3.clear()); // a new icon starts with "Echo"
}

#[cfg(target_os = "linux")]
mod linux {
    use ksni::blocking::TrayMethods;
    use std::sync::Mutex;

    struct EchoTray {
        icon: Vec<ksni::Icon>,
        rec_ok: bool,
        /// "Update to Echo X" ready (like the Windows tray)
        update: Option<String>,
        tip: String,
    }
    static HANDLE: Mutex<Option<ksni::blocking::Handle<EchoTray>>> = Mutex::new(None);

    impl ksni::Tray for EchoTray {
        fn id(&self) -> String {
            "link.echoclip.Echo".into()
        }
        fn title(&self) -> String {
            "Echo".into()
        }
        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            self.icon.clone()
        }
        fn tool_tip(&self) -> ksni::ToolTip {
            let (title, description) = self.tip.split_once('\n').unwrap_or((self.tip.as_str(), ""));
            ksni::ToolTip { title: title.into(), description: description.into(), ..Default::default() }
        }
        fn activate(&mut self, _x: i32, _y: i32) {
            super::menu_action("open");
        }
        fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
            use ksni::menu::StandardItem;
            // in Echo's language (bug hunt 2 H4)
            let item = |label: &str, id: &'static str, enabled: bool| -> ksni::MenuItem<Self> {
                StandardItem { label: crate::i18n::tr(label), enabled, activate: Box::new(move |_: &mut Self| super::menu_action(id)), ..Default::default() }.into()
            };
            let mut m = Vec::new();
            if let Some(v) = &self.update {
                m.push(item(&format!("Update to Echo {v} (restarts Echo)"), "update", true));
            }
            m.extend([
                item("Open Echo", "open", true),
                item("Save clip", "save", self.rec_ok),
                item("Start / stop recording", "long", self.rec_ok),
                item("Pause / resume recording", "pause", self.rec_ok),
                ksni::MenuItem::Separator,
                item("Quit", "quit", true),
            ]);
            m
        }
    }

    pub fn start() {
        let Err(e) = try_start() else { return };
        echo_core::recorder::log_line(&format!("tray: {e} - trying again for a minute"));
        super::WAITING.store(true, std::sync::atomic::Ordering::Relaxed);
        std::thread::spawn(|| {
            for _ in 0..12 {
                std::thread::sleep(std::time::Duration::from_secs(5));
                if try_start().is_ok() {
                    echo_core::recorder::log_line("tray: there now");
                    break;
                }
            }
            super::WAITING.store(false, std::sync::atomic::Ordering::Relaxed);
        });
    }

    fn try_start() -> Result<(), String> {
        let icon = super::icon_rgba(64)
            .map(|(rgba, s)| {
                // RGBA -> ARGB32 (network byte order)
                let mut data = Vec::with_capacity(rgba.len());
                for p in rgba.chunks_exact(4) {
                    data.extend_from_slice(&[p[3], p[0], p[1], p[2]]);
                }
                vec![ksni::Icon { width: s as i32, height: s as i32, data }]
            })
            .unwrap_or_default();
        let t = EchoTray { icon, rec_ok: crate::rec_core::can_record(), update: None, tip: "Echo".into() };
        // Flatpak can't own the name without a permission: the version without a bus name works everywhere
        let r = if echo_core::linuxutil::in_flatpak() { t.disable_dbus_name(true).spawn() } else { t.spawn() };
        let h = r.map_err(|e| e.to_string())?;
        *HANDLE.lock().unwrap_or_else(|e| e.into_inner()) = Some(h);
        super::EXISTS.store(true, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }
    /// "Update to Echo X (restarts Echo)" on top of the menu + the tooltip (the tray redraws its menu itself)
    pub fn update_ready(version: &str) {
        let v = version.to_string();
        if let Some(h) = HANDLE.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            h.update(move |t: &mut EchoTray| t.update = Some(v));
        }
    }
    pub fn update_gone() {
        if let Some(h) = HANDLE.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            h.update(|t: &mut EchoTray| t.update = None);
        }
    }
    pub fn tip(text: String) {
        if let Some(h) = HANDLE.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            h.update(move |t: &mut EchoTray| t.tip = text);
        }
    }
    /// the menu is asked for again, so its texts come out in the new language
    pub fn relang() {
        if let Some(h) = HANDLE.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            h.update(|_: &mut EchoTray| {});
        }
    }
    pub fn stop() {
        if let Some(h) = HANDLE.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = h.shutdown().wait();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_icon_says_what_the_recorder_does() {
        let t = super::tip_text;
        assert_eq!(t(None, "", ""), "Echo");
        assert_eq!(t(None, "Recording", "Minecraft"), "Echo\nRecording\nMinecraft");
        assert_eq!(t(Some("2.0.63"), "Not recording", ""), "Echo - update 2.0.63 ready\nNot recording");
        let long = t(None, "Recorder didn't start", &"\u{1f3ae}".repeat(100));
        assert!(long.starts_with("Echo\nRecorder didn't start\n") && long.encode_utf16().count() <= 127, "Windows' own limit");
    }

    #[test]
    fn close_without_a_tray_minimizes() {
        assert_eq!(super::on_close(true, false, true), (false, true), "the tray may still come");
        assert_eq!(super::on_close(true, false, false), (false, false), "no tray for good: quit, as before");
        assert_eq!(super::on_close(true, true, false), (true, false));
        assert_eq!(super::on_close(false, false, true), (false, false), "close to tray off: quit");
    }
}
