//! 9 Nov: Settings > Echo Profile editing = Echo's renderProfile (ui/index.html), all through
//! Echo's own Recorder::ec_profile / profile_avatar (echo-core): GET /profile/me, POST /profile (make / save),
//! /profile/avatar (picture, remove), /profile/pin, /profile/delete. Pictures (avatar, share thumbnails) are
//! fetched in the background and filled in when they arrive. UI: ui/lib_profile.slint (global Pf).
use crate::rec_core::rec;
use crate::{AppWindow, PfBadge, PfClip, PfSwatch};
use serde_json::{json, Value};
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

const PF_COLORS: [&str; 8] = ["#7c5cff", "#2fa8e0", "#2fbf86", "#f07a1a", "#e0609e", "#d0505a", "#ffd23f", "#8a96a8"];
const PAGE: &str = "https://echoclip.link/u/";

fn hex(s: &str) -> slint::Color {
    let h = s.trim_start_matches('#');
    let v = u32::from_str_radix(h, 16).unwrap_or(0x7c5cff);
    slint::Color::from_rgb_u8((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn signed_in() -> bool {
    crate::library::echo_settings()
        .and_then(|v| v.get("cloud_accounts").cloned())
        .and_then(|a| a.as_array().cloned())
        .is_some_and(|a| a.iter().any(|x| x["provider"] == "echocloud"))
}

thread_local! {
    /// pictures already fetched, by address (a new profile picture gets a new address)
    static PICS: RefCell<HashMap<String, Image>> = RefCell::new(HashMap::new());
    /// the last answer of the server: whose it is, when it came
    static LAST: RefCell<Option<(String, Instant, Value)>> = const { RefCell::new(None) };
    static ASKING: Cell<bool> = const { Cell::new(false) };
}
/// opening the page again asks the server only after this long
const FRESH: Duration = Duration::from_secs(60);

/// a picture that was fetched before
fn have(url: &str) -> Option<Image> {
    PICS.with(|p| p.borrow().get(url).cloned())
}

/// a picture from the internet (decoded on the worker thread), then handed to the UI as RGBA; only fetched once
fn fetch(url: String, done: impl FnOnce(Image) + 'static) {
    if url.is_empty() {
        return;
    }
    if let Some(img) = have(&url) {
        done(img);
        return;
    }
    let key = url.clone();
    crate::lib_net::bg(
        move || {
            let b = crate::lib_net::get_bytes(&url).ok()?;
            let i = image::load_from_memory(&b).ok()?.thumbnail(480, 480).to_rgba8();
            Some((i.width(), i.height(), i.into_raw()))
        },
        move |r| {
            if let Some((w, h, px)) = r {
                let img = Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&px, w, h));
                PICS.with(|p| {
                    let mut p = p.borrow_mut();
                    if p.len() >= 64 {
                        p.clear();
                    }
                    p.insert(key, img.clone());
                });
                done(img);
            }
        },
    );
}

/// the card picture of a clip on this PC: by the share's cloud key ("Echo/FiveM/Evidence/Evidence.mp4"), else by its
/// title when that is a clip's file name (the server's default title)
fn local_thumb(key: &str, title: &str) -> Option<Image> {
    let lib = crate::LIB.with(|l| l.borrow().clone())?;
    lib.thumb_img(local_idx(key, title)?)
}

/// the library's clip a share link plays (its cloud place, else a unique name) - "Open in the player"
fn local_idx(key: &str, title: &str) -> Option<usize> {
    let lib = crate::LIB.with(|l| l.borrow().clone())?;
    let by_key = key
        .strip_prefix("Echo/")
        .filter(|r| !r.is_empty())
        .and_then(|r| lib.index_of_path(&lib.root().join(r.replace('\\', "/"))));
    let idx = by_key.or_else(|| {
        if title.is_empty() {
            return None;
        }
        let hits: Vec<_> = lib.all().iter().filter(|c| c.path.file_stem().is_some_and(|s| s.to_string_lossy() == title)).map(|c| c.path.clone()).collect();
        // only when the name is unique - a wrong picture is worse than none
        if hits.len() == 1 {
            lib.index_of_path(&hits[0])
        } else {
            None
        }
    })?;
    Some(idx)
}

pub fn wire(app: &AppWindow) {
    let p = app.global::<crate::Pf>();
    p.set_swatches(ModelRc::new(VecModel::from(PF_COLORS.iter().map(|c| PfSwatch { hex: (*c).into(), c: hex(c) }).collect::<Vec<_>>())));
    // Echo: @name = lower case, a-z 0-9 _ only, max 20
    p.on_clean(|t| t.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(20).collect::<String>().into());
    // the rainbow "+" swatch: the same colour picker as Appearance, writing into this form (lib_color.rs "pf_color")
    let w = app.as_weak();
    p.on_pick_color(move |x, y| {
        if let Some(a) = w.upgrade() {
            a.global::<crate::Cp>().invoke_open_at("pf_color".into(), x, y);
        }
    });
    let w = app.as_weak();
    p.on_pick_color2(move |x, y| {
        if let Some(a) = w.upgrade() {
            a.global::<crate::Cp>().invoke_open_at("pf_color2".into(), x, y);
        }
    });
    crate::lib_profile_look::wire(app);
    // the same confirm box (type your email) as Settings > Cloud's Delete account…
    let w = app.as_weak();
    p.on_delete_account(move || {
        if let Some(a) = w.upgrade() {
            a.global::<crate::S>().invoke_act("ecdelete".into());
        }
    });
    let w = app.as_weak();
    p.on_act(move |what, arg| {
        if let Some(a) = w.upgrade() {
            act(&a, what.as_str(), arg.to_string());
        }
    });
}

/// Settings > Echo Profile opened (main.rs S.pick hook)
pub fn open(a: &AppWindow) {
    let me = account();
    let last = LAST.with(|l| l.borrow().as_ref().filter(|x| x.0 == me).map(|x| (x.1.elapsed() < FRESH, x.2.clone())));
    if let (true, Some((fresh, v))) = (signed_in(), last) {
        fill(a, &v, true); // what we have, at once (clips may have moved since)
        if fresh {
            return;
        }
    }
    if !ASKING.with(|x| x.get()) {
        ask(a, false, true);
    }
}

fn account() -> String {
    rec().map(|r| r.settings().ec_email).unwrap_or_default()
}

fn load(a: &AppWindow) {
    ask(a, true, false);
}

/// the page again after a pin, a new picture, Fill in setup, Unshare...: what's typed and not saved yet stays. 17 Dec
/// 2026 (bug hunt 2, P1): these reloaded the whole form - a typed bio went back to the saved one, the Save bar went.
fn refresh(a: &AppWindow) {
    ask(a, true, true);
}

/// ask the server. `all`: fill the page again too (after a save, a new picture, ...); else only when something
/// changed. `keep`: the form keeps what was typed (only a save, a new profile or a delete fills it from the server)
fn ask(a: &AppWindow, all: bool, keep: bool) {
    let p = a.global::<crate::Pf>();
    // ECHO_PROFILE_FROM=<file>: test hook - that JSON stands in for the server's /profile/me answer (no account needed)
    if let Some(v) = std::env::var("ECHO_PROFILE_FROM").ok().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        fill(a, &v, keep);
        return;
    }
    let Some(rc) = rec() else { return };
    if !signed_in() {
        LAST.with(|l| *l.borrow_mut() = None);
        p.set_state("out".into());
        return;
    }
    let me = account();
    let mine = LAST.with(|l| l.borrow().as_ref().is_some_and(|x| x.0 == me));
    if p.get_state() != "ready" || !mine {
        p.set_state("loading".into());
    }
    let w = a.as_weak();
    ASKING.with(|x| x.set(true));
    crate::lib_net::bg(move || rc.ec_profile("GET", "/profile/me", None), move |res| {
        ASKING.with(|x| x.set(false));
        let Some(a) = w.upgrade() else { return };
        let p = a.global::<crate::Pf>();
        let v = match res {
            Ok(v) => v,
            // no internet for a moment: the page we have stays
            Err(_) if !all && mine => return,
            Err(e) => {
                p.set_err(e.into());
                p.set_state("error".into());
                return;
            }
        };
        let same = !all && LAST.with(|l| l.borrow().as_ref().is_some_and(|x| x.0 == me && x.2 == v));
        LAST.with(|l| *l.borrow_mut() = Some((me, Instant::now(), v.clone())));
        if !same {
            fill(&a, &v, keep);
        }
    });
}

/// the page from the server's answer. `keep`: the form keeps what was typed
fn fill(a: &AppWindow, v: &Value, keep: bool) {
    {
        let p = a.global::<crate::Pf>();
        let pr = &v["profile"];
        if pr.is_null() {
            p.set_state("new".into());
            return;
        }
        let keep = keep && p.get_state() == "ready";
        let s = |k: &str| pr[k].as_str().unwrap_or("").to_string();
        let (name, handle, color) = (s("name"), s("handle"), if s("color").is_empty() { "#7c5cff".into() } else { s("color") });
        p.set_saved_name(name.clone().into());
        p.set_saved_handle(handle.clone().into());
        p.set_saved_bio(s("bio").into());
        p.set_saved_color(color.clone().into());
        p.set_saved_color2(s("color2").into());
        p.set_saved_ring(pr["ring"].as_bool().unwrap_or(false));
        if !keep {
            p.set_name(name.clone().into());
            p.set_handle(handle.clone().into());
            p.set_bio(s("bio").into());
            p.set_color(color.clone().into());
            p.set_col(hex(&color));
            p.set_own(!PF_COLORS.iter().any(|c| c.eq_ignore_ascii_case(&color)));
            let second = s("color2");
            p.set_col2(if second.is_empty() { slint::Color::default() } else { hex(&second) });
            p.set_own2(!second.is_empty() && !PF_COLORS.iter().any(|c| c.eq_ignore_ascii_case(&second)));
            p.set_color2(second.into());
            p.set_ring(pr["ring"].as_bool().unwrap_or(false));
        }
        p.set_premium(v["premium"].as_bool().or(v["supporter"].as_bool()).unwrap_or(false));
        // the banner and the name follow the theme set on the website's Customise page
        let pro = p.get_premium();
        let hp = crate::profile_look::head_paint(&v["look"]["theme"], &color, if pro { pr["color2"].as_str().unwrap_or("") } else { "" });
        p.set_head1(hex(&hp.c1));
        p.set_head2(hex(&hp.c2));
        p.set_head2_a(hp.c2_alpha);
        p.set_name_n(hp.name.len() as i32);
        let stop = |i: usize| hp.name.get(i).map(|c| hex(c)).unwrap_or_default();
        p.set_name1(stop(0));
        p.set_name2(stop(1));
        p.set_name3(stop(2));
        p.set_name_angle(hp.angle);
        let ring = |i: usize| hex(&hp.ring[i].0).with_alpha(hp.ring[i].1);
        p.set_ring1(ring(0));
        p.set_ring2(ring(1));
        p.set_ring3(ring(2));
        p.set_ring_square(hp.square);
        p.set_badges(ModelRc::new(VecModel::from(
            pr["badges"].as_array().cloned().unwrap_or_default().iter()
                .map(|b| {
                    let t = |k: &str| b[k].as_str().unwrap_or("").to_string();
                    let n = |v: &Value| v.as_i64().unwrap_or(0);
                    let when = crate::badge_when::when(&t("id"), n(&b["at"]), n(&v["supporter_since"]), n(&pr["created"]))
                        .map(|(text, at, day)| crate::i18n::tr(text).replace("{}", &crate::badge_when::date(at, day)))
                        .unwrap_or_default();
                    PfBadge { name: crate::i18n::tr(&t("name")).into(), about: crate::i18n::tr(&t("about")).into(), when: when.into(), icon: icon_path(&t("icon")).into(), col: hex(&t("color")) }
                })
                .collect::<Vec<_>>(),
        )));
        p.set_since(match pr["created"].as_i64().unwrap_or(0) {
            0 => String::new(),
            t => chrono::DateTime::from_timestamp(t, 0).map(|d| crate::i18n::tr("here since {}").replace("{}", &crate::badge_when::in_lang(&d.with_timezone(&chrono::Local), false))).unwrap_or_default(),
        }.into());
        // a server without these numbers yet shows only the followers
        let mut numbers = vec![short(v["followers"].as_u64().unwrap_or(0))];
        for k in ["views", "clips"] {
            if let Some(n) = v[k].as_u64() { numbers.push(short(n)); }
        }
        p.set_numbers(ModelRc::new(VecModel::from(numbers.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())));
        p.set_letter(name.chars().next().or_else(|| handle.chars().next()).unwrap_or('?').to_uppercase().to_string().into());
        let n = v["followers"].as_u64().unwrap_or(0);
        p.set_followers(format!("{n} follower{}", if n == 1 { "" } else { "s" }).into());
        p.set_pin_max(v["pin_max"].as_i64().unwrap_or(6) as i32);
        // picture
        let av = s("avatar");
        if have(&av).is_none() {
            p.set_has_pic(false);
        }
        {
            let w = a.as_weak();
            fetch(av, move |img| {
                if let Some(a) = w.upgrade() {
                    let p = a.global::<crate::Pf>();
                    p.set_pic(img);
                    p.set_has_pic(true);
                }
            });
        }
        // share links: pinned = "On your page", the rest = "Your share links"; thumbnails arrive later
        let shares = v["shares"].as_array().cloned().unwrap_or_default();
        let clip = |x: &Value| PfClip {
            id: x["id"].as_str().unwrap_or("").into(),
            title: x["title"].as_str().unwrap_or("").into(),
            thumb: Image::default(),
            has_thumb: false,
            url: x["url"].as_str().unwrap_or("").into(),
            sub: link_sub(x).into(),
            rel: x["key"].as_str().unwrap_or("").strip_prefix("Echo/").unwrap_or("").into(),
            idx: local_idx(x["key"].as_str().unwrap_or(""), x["title"].as_str().unwrap_or("")).map_or(-1, |i| i as i32),
            views: crate::cloud::views_of(x["key"].as_str().unwrap_or("").strip_prefix("Echo/").unwrap_or("")) as i32,
            when: day_of(x["created"].as_i64().unwrap_or(0)).into(),
            ends: match x["expires"].as_i64().unwrap_or(0) {
                0 => crate::i18n::tr("Never"),
                t => day_of(t),
            }
            .into(),
            len: {
                let d = x["dur"].as_f64().unwrap_or(0.0).round() as u64;
                if d > 0 { format!("{}:{:02}", d / 60, d % 60) } else { String::new() }
            }
            .into(),
            tags: link_tags(x).into(),
            locked: x["password"].as_bool().unwrap_or(false) || !x["views_left"].is_null(),
        };
        // Your page: the links that can be featured or be a Best moment (no password, no view limit, not taken down)
        let showable: Vec<PfClip> = shares.iter().filter(|x| {
            !x["password"].as_bool().unwrap_or(false) && x["views_left"].is_null() && !x["hidden"].as_bool().unwrap_or(false) && x["kind"].as_str() != Some("image")
        }).map(|x| clip(x)).collect();
        crate::lib_profile_look::fill(a, v, keep, showable);
        let on: Vec<&Value> = shares.iter().filter(|x| x["pinned"].as_bool().unwrap_or(false)).collect();
        let off: Vec<&Value> = shares.iter().filter(|x| !x["pinned"].as_bool().unwrap_or(false)).collect();
        let on_m = Rc::new(VecModel::from(on.iter().map(|x| clip(x)).collect::<Vec<_>>()));
        let off_m = Rc::new(VecModel::from(off.iter().map(|x| clip(x)).collect::<Vec<_>>()));
        let (on_m_ui, off_m_ui) = (on_m.clone(), off_m.clone());
        for (list, model) in [(on, on_m), (off, off_m)] {
            for (i, x) in list.iter().enumerate() {
                let model = model.clone();
                // 10 Nov: a share link without a picture on the server (made on another PC / an older Echo)
                // shows the clip's own picture from this PC - found by its cloud key ("Echo/<path>") or its name
                let id = x["id"].as_str().unwrap_or("").to_string();
                if x["thumb"].as_str().unwrap_or("").is_empty() {
                    if let Some(img) = local_thumb(x["key"].as_str().unwrap_or(""), x["title"].as_str().unwrap_or("")) {
                        crate::lib_profile_look::thumb(&id, &img);
                        if let Some(mut c) = model.row_data(i) {
                            c.thumb = img;
                            c.has_thumb = true;
                            model.set_row_data(i, c);
                        }
                    }
                    continue;
                }
                fetch(x["thumb"].as_str().unwrap_or("").to_string(), move |img| {
                    crate::lib_profile_look::thumb(&id, &img);
                    if let Some(mut c) = model.row_data(i) {
                        c.thumb = img;
                        c.has_thumb = true;
                        model.set_row_data(i, c);
                    }
                });
            }
        }
        // handed over with the pictures we already have in it
        p.set_on_page(on_m_ui.into());
        p.set_links(off_m_ui.into());
        p.set_open_link(-1); // the list changed under it
        p.set_state("ready".into());
    }
}

/// 950, 1.2k, 34k, 1.5M
fn short(n: u64) -> String {
    let one = |x: f64, u: &str| format!("{x:.1}").trim_end_matches(".0").to_string() + u;
    match n {
        0..=999 => n.to_string(),
        1000..=9999 => one((n / 100) as f64 / 10.0, "k"),
        10_000..=999_999 => format!("{}k", n / 1000),
        _ => one((n / 100_000) as f64 / 10.0, "M"),
    }
}

/// Only what a drawing is made of: the server's path goes into the window as it is.
fn icon_path(d: &str) -> String {
    if d.len() < 600 && d.chars().all(|c| c.is_ascii_digit() || " .,-MmLlHhVvCcSsQqTtAaZz".contains(c)) { d.into() } else { String::new() }
}

/// a call without a body, then a toast and the profile again (Your page: Unlink Discord)
pub fn call_then_reload(a: &AppWindow, path: &'static str, done: &'static str) {
    call(a, "POST", path, json!({}), move |a, _| crate::toast(a, done));
}

/// one profile call on a worker thread; ok = toast (if any) + reload
fn call(a: &AppWindow, method: &'static str, path: &'static str, body: Value, ok: impl FnOnce(&AppWindow, &Value) + 'static) {
    let Some(rc) = rec() else { return };
    let w = a.as_weak();
    crate::lib_net::bg(move || rc.ec_profile(method, path, Some(body)), move |res| {
        let Some(a) = w.upgrade() else { return };
        match res {
            Ok(v) => {
                ok(&a, &v);
                refresh(&a);
            }
            Err(e) => crate::toast(&a, e),
        }
    });
}

fn act(a: &AppWindow, what: &str, arg: String) {
    let p = a.global::<crate::Pf>();
    match what {
        "retry" => load(a),
        "make" => {
            let color = crate::library::echo_settings().and_then(|v| v["theme_accent"].as_str().map(String::from)).filter(|c| c.starts_with('#')).unwrap_or_else(|| "#7c5cff".into());
            call(a, "POST", "/profile", json!({ "handle": p.get_handle().as_str(), "name": p.get_name().as_str(), "bio": "", "color": color }), |a, _| {
                crate::toast(a, "Profile made - add a picture and pin some clips")
            });
        }
        // the profile and Your page in one go: the profile first (a taken @name stops it there)
        "save" => {
            let Some(rc) = rec() else { return };
            let prof = p.get_dirty().then(|| json!({ "handle": p.get_handle().as_str(), "name": p.get_name().as_str(), "bio": p.get_bio().as_str(), "color": p.get_color().as_str(), "color2": p.get_color2().as_str(), "ring": p.get_ring() }));
            let look = crate::lib_profile_look::save_body();
            let w = a.as_weak();
            crate::lib_net::bg(
                move || -> Result<(), String> {
                    if let Some(b) = prof {
                        rc.ec_profile("POST", "/profile", Some(b))?;
                    }
                    if let Some(b) = look {
                        rc.ec_profile("POST", "/profile/look", Some(b))?;
                    }
                    Ok(())
                },
                move |res| {
                    let Some(a) = w.upgrade() else { return };
                    match res {
                        Ok(()) => {
                            crate::lib_profile_look::saved();
                            crate::toast(&a, "Profile saved");
                            load(&a);
                        }
                        Err(e) => crate::toast(&a, e),
                    }
                },
            );
        }
        // back to what's saved (the page keeps it in its saved-* values)
        "discard" => {
            crate::lib_profile_look::discard(a);
            p.set_name(p.get_saved_name());
            p.set_handle(p.get_saved_handle());
            p.set_bio(p.get_saved_bio());
            let (c1, c2) = (p.get_saved_color().to_string(), p.get_saved_color2().to_string());
            p.set_col(hex(&c1));
            p.set_own(!PF_COLORS.iter().any(|c| c.eq_ignore_ascii_case(&c1)));
            p.set_color(c1.into());
            p.set_col2(if c2.is_empty() { slint::Color::default() } else { hex(&c2) });
            p.set_own2(!c2.is_empty() && !PF_COLORS.iter().any(|c| c.eq_ignore_ascii_case(&c2)));
            p.set_color2(c2.into());
            p.set_ring(p.get_saved_ring());
        }
        "pic" => {
            let w = a.as_weak();
            crate::lib_pick::pick_file_ui("Pick a picture", "Pictures", &["png", "jpg", "jpeg", "gif", "webp", "bmp"], move |path| {
                let (Some(a), Some(rc)) = (w.upgrade(), rec()) else { return };
                crate::toast(&a, "Uploading your picture…");
                let w = a.as_weak();
                crate::lib_net::bg(move || rc.profile_avatar(&path.to_string_lossy()), move |res| {
                    let Some(a) = w.upgrade() else { return };
                    match res {
                        Ok(_) => {
                            crate::toast(&a, "Picture updated");
                            refresh(&a);
                        }
                        Err(e) => crate::toast(&a, e),
                    }
                });
            });
        }
        "pic-x" => call(a, "POST", "/profile/avatar", json!({ "remove": true }), |_, _| {}),
        "view" => crate::open_url(&format!("{PAGE}{}", p.get_saved_handle())),
        // names, passwords, view limits and the Community page are set on the website
        "links" => crate::web_hand::open("/links"),
        // featured clip, boxes, background, banner and moving picture are set on the website too
        "customize" => crate::web_hand::open("/customize"),
        // the Setup box: the website can't see the processor or how Echo records, Echo can
        "setup" => {
            let (cpu, gpu, records) = crate::specs::setup_names();
            call(a, "POST", "/profile/look", json!({ "setup_add": { "cpu": cpu, "gpu": gpu, "records": records } }), |a, _| {
                crate::toast(a, "Setup filled in from this PC")
            });
        }
        // the open link's "Open in the player": the clip in the big player (Library)
        "play" => {
            if let Ok(i) = arg.parse::<usize>() {
                a.set_view("library".into());
                crate::cloud_live::play_idx(i);
            }
        }
        "unshare" => {
            let w = a.as_weak();
            crate::cloud::unshare_rel(a, arg, move |_, ok| {
                if let Some(a) = w.upgrade() {
                    if ok {
                        a.global::<crate::Pf>().set_open_link(-1);
                        refresh(&a);
                    }
                }
            });
        }
        "web" => crate::open_url(&arg),
        "copy" => match crate::lib_net::copy_text(&arg) {
            Ok(()) => crate::toast(a, "Link copied"),
            Err(e) => crate::toast(a, e),
        },
        "pin" | "unpin" => call(a, "POST", "/profile/pin", json!({ "id": arg, "on": what == "pin" }), |_, _| {}),
        "delete" => crate::confirm_box(a, "Delete your profile?", "Your page, picture, pins and follows are removed. Clips and share links stay.", "Delete profile", |a| {
            call(a, "POST", "/profile/delete", json!({}), |a, _| crate::toast(a, "Profile deleted"));
        }),
        _ => {}
    }
}

/// a share link's line under its name: "Shared 24 Nov · 0:48 · never expires" (the server sends seconds)
/// what's set on echoclip.link/links: "my-ace · Password · 3 views left · On the Community page"
fn link_tags(x: &Value) -> String {
    let mut t: Vec<String> = vec![];
    if let Some(n) = x["name"].as_str().filter(|n| !n.is_empty()) { t.push(n.to_string()); }
    if x["password"].as_bool().unwrap_or(false) { t.push(crate::i18n::tr("Password")); }
    if let Some(n) = x["views_left"].as_u64() {
        t.push(if n == 1 { crate::i18n::tr("1 view left") } else { crate::i18n::tr("{} views left").replace("{}", &n.to_string()) });
    }
    match x["public"].as_i64().unwrap_or(0) {
        1 => t.push(crate::i18n::tr("On the Community page")),
        -1 => t.push(crate::i18n::tr("Taken off the Community page")),
        _ => {}
    }
    t.join(" · ")
}

fn link_sub(x: &Value) -> String {
    let day = |t: i64| chrono::DateTime::from_timestamp(t, 0).map(|d| d.with_timezone(&chrono::Local).format("%-d %b").to_string()).unwrap_or_default();
    let mut parts = vec![];
    let created = x["created"].as_i64().unwrap_or(0);
    if created > 0 {
        parts.push(format!("{} {}", crate::i18n::tr("Shared"), day(created)));
    }
    let dur = x["dur"].as_f64().unwrap_or(0.0).round() as u64;
    if dur > 0 {
        parts.push(format!("{}:{:02}", dur / 60, dur % 60));
    }
    let exp = x["expires"].as_i64().unwrap_or(0);
    parts.push(if exp > 0 { format!("{} {}", crate::i18n::tr("expires"), day(exp)) } else { crate::i18n::tr("never expires") });
    parts.join(" · ")
}

fn day_of(t: i64) -> String {
    if t <= 0 {
        return String::new();
    }
    chrono::DateTime::from_timestamp(t, 0).map(|d| d.with_timezone(&chrono::Local).format("%-d %b").to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers_stay_short() {
        for (n, t) in [(0, "0"), (999, "999"), (1000, "1k"), (1234, "1.2k"), (9999, "9.9k"), (10_500, "10k"), (1_550_000, "1.5M")] { assert_eq!(short(n), t); }
    }
    #[test]
    fn only_drawings() {
        assert_eq!(icon_path("M5 12.5l4.5 4.5L19 7.5"), "M5 12.5l4.5 4.5L19 7.5");
        assert_eq!(icon_path("M4 <script>"), "");
    }
}
