//! Settings: which pages there are, in which order, and the search through all of them. The rows come from settings_rec.rs, settings_clips.rs
//! and settings_echo.rs (Quality, Echo Profile, Community and the setup: settings.rs).
use super::*;

/// title, line under it, groups, note at the end
pub(super) type Page = (String, String, Vec<B>, String);

pub(super) fn bx(title: &str, rows: Vec<R>) -> B {
    bxb(title, "", "", rows)
}

/// a group with a button in its heading; without an action the button is only words ("8.30 GB")
pub(super) fn bxb(title: &str, btn: &str, act: &str, rows: Vec<R>) -> B {
    B { title: title.into(), btn: btn.into(), act: act.into(), rows }
}

/// greyed out, with the reason under the mouse
pub(super) fn dim(mut r: R, off: bool, why: &str) -> R {
    if off {
        (r.dep, r.why) = (true, why.into());
    }
    r
}

/// not on the page while it does nothing. The search still finds it, greyed out with the reason
pub(super) fn gone(mut r: R, off: bool, why: &str) -> R {
    r.gone |= off;
    dim(r, off, why)
}

/// id, name, heading above it ("" = same group), icon
pub const NAV: [(&str, &str, &str, &str); 14] = [
    ("hotkeys", "Hotkeys", "RECORDING", "M4 6h16a2 2 0 0 1 2 2v8a2 2 0 0 1 -2 2h-16a2 2 0 0 1 -2 -2v-8a2 2 0 0 1 2 -2z M6 10h.1M10 10h.1M14 10h.1M18 10h.1M7 14h10"),
    ("quality", "Quality", "", "M4 6h10M18 6h2M4 12h4M12 12h8M4 18h12M20 18h0 M14 6a2 2 0 1 0 4 0a2 2 0 1 0 -4 0z M8 12a2 2 0 1 0 4 0a2 2 0 1 0 -4 0z M16 18a2 2 0 1 0 4 0a2 2 0 1 0 -4 0z"),
    ("audio", "Audio", "", "M4 9v6h4l5 4V5L8 9z M16 9a4 4 0 0 1 0 6M19 6a8 8 0 0 1 0 12"),
    ("games", "Games", "", "M7 7h10a5 5 0 0 1 5 5v1a5 5 0 0 1 -5 5h-10a5 5 0 0 1 -5 -5v-1a5 5 0 0 1 5 -5z M7 11v3M5.5 12.5h3 M15.2 11.5a0.8 0.8 0 1 0 1.6 0a0.8 0.8 0 1 0 -1.6 0z M17.2 13.5a0.8 0.8 0 1 0 1.6 0a0.8 0.8 0 1 0 -1.6 0z"),
    ("auto", "Auto-clips", "", "M13 3L5 13.5h6L10 21l8-10.5h-6z"),
    ("storage", "Storage", "CLIPS", "M5 4h14a2 2 0 0 1 2 2v3a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-3a2 2 0 0 1 2 -2z M5 13h14a2 2 0 0 1 2 2v3a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-3a2 2 0 0 1 2 -2z M7 7.5h.1M7 16.5h.1"),
    ("sharing", "Sharing", "", "M12 15V4 M8 7.5L12 3.5l4 4 M5 12.5V18a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-5.5"),
    ("cloud", "Cloud", "", "M7 19a5 5 0 0 1-.7-9.95A6 6 0 0 1 18 9a4.5 4.5 0 0 1 0 10z"),
    ("profile", "Echo Profile", "ECHO", "M8 8a4 4 0 1 0 8 0a4 4 0 1 0 -8 0z M4 21a8 8 0 0 1 16 0"),
    ("community", "Community", "", "M9 11a3 3 0 1 0 0-6 3 3 0 0 0 0 6z M3.5 19a5.5 5.5 0 0 1 11 0 M16 5.3a3 3 0 0 1 0 5.5 M17.3 13.8a5.5 5.5 0 0 1 3.2 5.2"),
    ("appearance", "Appearance", "", "M12 3a9 9 0 1 0 0 18c1.1 0 1.6-.8 1.6-1.6 0-.5-.2-.8-.4-1.1-.3-.3-.4-.7-.4-1.1 0-.9.7-1.6 1.6-1.6H16a5 5 0 0 0 5-5C21 6.6 17 3 12 3z M6.5 11a1 1 0 1 0 2 0a1 1 0 1 0 -2 0z M9 7a1 1 0 1 0 2 0a1 1 0 1 0 -2 0z M13.5 7a1 1 0 1 0 2 0a1 1 0 1 0 -2 0z"),
    ("notify", "Notifications", "", "M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 1.5h-15z M10 20.5a2.2 2.2 0 0 0 4 0"),
    ("app", "App Settings", "", "M9 12a3 3 0 1 0 6 0a3 3 0 1 0 -6 0z M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1L7 17M17 7l2.1-2.1"),
    ("help", "Help", "", "M12 3a9 9 0 1 1 0 18 9 9 0 0 1 0-18z M9.6 9.6a2.45 2.45 0 1 1 3.5 2.2c-.8.4-1.1.9-1.1 1.7 M12 16.6h.1"),
];

/// What a page or a row was called before 26 Dec 2026, so the search still finds it by that name: page or key -> old names.
const WAS: [(&str, &[&str]); 14] = [
    ("hotkeys", &["Capture Hotkeys"]),
    ("storage", &["Clips & Storage"]),
    ("app_tracks", &["Per-app tracks"]),
    ("mix_mode", &["Mix contains"]),
    ("desktop_volume", &["Desktop audio"]),
    ("mic_volume", &["Microphone"]),
    ("cleanup_days", &["Auto-delete old clips"]),
    ("cloud_upload", &["Upload automatically"]),
    ("link_days", &["Share links expire"]),
    ("ui_scale", &["How big Echo looks"]),
    ("watermark_style", &["Watermark"]),
    ("watermark_size", &["Watermark size"]),
    ("share_watermark", &["Watermark on share links"]),
    ("auto_popup", &["Notice in the corner"]),
];

fn was(id: &str) -> &'static [&'static str] {
    WAS.iter().find(|w| w.0 == id).map_or(&[], |w| w.1)
}

/// English here; ui/settings.slint shows them through Tr.t, so a language switch changes them at once
pub fn nav() -> ModelRc<SNav> {
    let mut list = NAV.to_vec();
    // with Community on, my profile opens from my picture in the top bar; the page is still there, from "Edit profile" and the search
    if let Some(i) = list.iter().position(|n| n.0 == "profile").filter(|_| crate::community::mode::shows("prof")) {
        list[i + 1].2 = list[i].2;
        list.remove(i);
    }
    let v: Vec<SNav> = list.iter().enumerate().map(|(i, (id, label, head, icon))| SNav { rows: 1 + list[i + 1..].iter().take_while(|n| n.2.is_empty()).count() as i32, id: (*id).into(), label: (*label).into(), head: (*head).into(), icon: (*icon).into() }).collect();
    ModelRc::new(VecModel::from(v))
}

impl Store {
    /// one page with everything on it, also what isn't shown right now (`gone`)
    pub(super) fn section(&self, sec: &str) -> Page {
        match sec {
            "hotkeys" => self.hotkeys_page(),
            "audio" => self.audio_page(),
            "games" => self.games_page(),
            "auto" => self.auto_page(),
            "storage" => self.storage_page(),
            "sharing" => self.sharing_page(),
            "cloud" => self.cloud_page(),
            "appearance" => self.appearance_page(),
            "notify" => self.notify_page(),
            "help" => self.help_page(),
            "setup" | "quality" | "profile" | "community" => self.section_here(sec),
            _ => self.app_page(),
        }
    }

    /// one section's boxes ready for Slint (the setup dialog draws section "setup" with these)
    pub fn boxes_of(&self, sec: &str) -> Vec<PBox> {
        to_boxes(self.section(sec).2)
    }
    /// the boxes' titles as written in the code (boxes_of gives them translated and in capitals)
    pub fn titles_of(&self, sec: &str) -> Vec<String> {
        self.section(sec).2.into_iter().map(|b| b.title).collect()
    }

    /// what the page shows now: (title, intro, boxes, note). With a search: matching rows of every page.
    pub fn page(&self) -> (String, String, Vec<PBox>, String) {
        let q = self.query.trim().to_lowercase();
        if q.is_empty() {
            let (t, i, mut boxes, n) = self.section(&self.sec);
            for b in &mut boxes {
                b.rows.retain(|r| !r.gone);
            }
            boxes.retain(|b| !b.rows.is_empty());
            return (t, i, to_boxes(boxes), n);
        }
        let mut out = vec![];
        let mut seen = std::collections::HashSet::new();
        for (id, label, _, _) in NAV {
            let hit = |x: &str| crate::i18n::finds(x, &q);
            let page_hit = hit(label) || was(id).iter().any(|w| hit(w));
            for b in self.section(id).2 {
                let box_hit = page_hit || hit(&b.title);
                let rows: Vec<R> = b
                    .rows
                    .into_iter()
                    .filter(|r| box_hit || hit(&r.label) || hit(&r.sub) || r.opts.iter().any(|o| hit(&o.1)) || was(&r.key).iter().any(|w| hit(w)))
                    // push-to-talk is on two pages
                    .filter(|r| r.kind != "hotkey" || seen.insert(r.key.clone()))
                    .collect();
                if !rows.is_empty() {
                    // the path line in the picked language too ("AUTO-CLIPS · GAMES" stayed English)
                    let title = if b.title.is_empty() { crate::i18n::tr(label) } else { format!("{} · {}", crate::i18n::tr(label), crate::i18n::tr(&b.title)) };
                    out.push(B { title, btn: b.btn, act: b.act, rows });
                }
            }
        }
        let n = out.iter().map(|b| b.rows.len()).sum::<usize>();
        let intro = if n == 0 { format!("Nothing found for \"{}\".", self.query.trim()) } else { format!("{n} setting{} found", if n == 1 { "" } else { "s" }) };
        ("Search".into(), intro, to_boxes(out), String::new())
    }
}

#[cfg(test)]
#[path = "settings_order_tests.rs"]
pub(super) mod tests;
