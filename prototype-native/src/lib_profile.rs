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

pub fn hex(s: &str) -> slint::Color {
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
pub fn fetch(url: String, done: impl FnOnce(Image) + 'static) {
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
        let (since, made) = (v["supporter_since"].as_i64().unwrap_or(0), pr["created"].as_i64().unwrap_or(0));
        let (marks, pics): (Vec<_>, Vec<_>) = pr["badges"].as_array().into_iter().flatten().map(|b| crate::lib_badges::of(b, since, made)).unzip();
        let marks = Rc::new(VecModel::from(marks));
        p.set_badges(marks.clone().into());
        // a badge with a picture of its own shows its icon until that is here
        for (i, url) in pics.into_iter().enumerate() {
            let marks = marks.clone();
            fetch(url.unwrap_or_default(), move |img| {
                if let Some(b) = marks.row_data(i) { marks.set_row_data(i, PfBadge { pic: img, has_pic: true, ..b }); }
            });
        }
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
pub fn short(n: u64) -> String {
    let one = |x: f64, u: &str| format!("{x:.1}").trim_end_matches(".0").to_string() + u;
    match n {
        0..=999 => n.to_string(),
        1000..=9999 => one((n / 100) as f64 / 10.0, "k"),
        10_000..=999_999 => format!("{}k", n / 1000),
        _ => one((n / 100_000) as f64 / 10.0, "M"),
    }
}

/// Only what a drawing is made of: the server's path goes into the window as it is.
pub fn icon_path(d: &str) -> String {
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
        // the page itself inside Echo; the address next to it opens the website's
        "view" => page::open(a, &p.get_saved_handle()),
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

/// A person's page inside Echo: fetches the server's list (GET /app/page), hands it to ui/page_view.slint through
/// pagelook.rs, and does what a press on the page asks for. Pictures come only while they're near the window and are let go
/// again further away; everything goes when the page closes, so with no page open this costs nothing.
pub mod page {
    use crate::pagelook::{self as look, Icons, Pics};
    use crate::page_acts::{at, clips_path, decode, parse, said, threads, Act, SITE};
    use crate::page_vid::{self, Moving};
    use crate::{AppWindow, Pf, Pg, PgClip, PgPic, PgSaid, S};
    use serde_json::{json, Value};
    use slint::{ComponentHandle, Image, Model, ModelRc, VecModel};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;
    use std::sync::Arc;
    use std::time::Duration;

    /// pictures fetched at the same time
    const AT_ONCE: usize = 4;
    /// what the fetched files may take together; over it they're fetched again when they come back into sight
    const KEEP: usize = 12_000_000;
    /// game icons and small faces stay once they're here: every card of a game shows the same icon, so one that scrolls
    /// away mustn't take it from the others
    const SMALL: u32 = 72;
    /// a page's list is 2 to 8 KB; anything this big isn't one
    const LIST_MAX: usize = 400_000;

    struct Slot {
        path: String,
        most: u32,
        wanted: bool,
        busy: bool,
        tries: u8,
    }

    struct Page {
        /// goes up with every page: an answer for an older one is dropped
        gen: u64,
        u: String,
        before: Vec<String>,
        slots: Vec<Slot>,
        pics: Rc<VecModel<PgPic>>,
        files: HashMap<String, Arc<Vec<u8>>>,
        busy: usize,
        icons: Icons,
        clips: Rc<VecModel<PgClip>>,
        /// the slots the clip list's pictures have, to let them go when another game is picked
        clip_slots: Vec<i32>,
        asked: u32,
        /// the follower list's and the wall's places: a new list lets the old one's pictures go
        fan_slots: Vec<i32>,
        wall_slots: Vec<i32>,
        /// the game and order the clips on screen were asked with
        shown: (String, String),
        /// the window was hidden for a while: the pictures went, they come back with the window
        resting: bool,
        /// a comment is on its way: a second press sends nothing
        posting: bool,
        fans: u64,
        back: Option<Moving>,
        face: Option<Moving>,
        playing: Option<Moving>,
        blur: (i32, f32),
        song: (String, String),
        mpv: Option<crate::mpv::Mpv>,
        _tick: slint::Timer,
    }

    thread_local! {
        static PAGE: RefCell<Option<Page>> = const { RefCell::new(None) };
        static NEXT: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
        /// the last lists the server sent (2 to 8 KB each), so a page that was open before shows at once
        static LISTS: RefCell<Vec<(String, Value)>> = const { RefCell::new(vec![]) };
        /// whose list is on its way
        static ASKED: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
    }
    fn with<T>(f: impl FnOnce(&mut Page) -> T) -> Option<T> {
        PAGE.with(|p| p.borrow_mut().as_mut().map(f))
    }
    /// the same page is still open
    fn still(gen: u64) -> bool {
        with(|p| p.gen == gen) == Some(true)
    }
    fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
        ModelRc::new(VecModel::from(v))
    }
    fn token() -> String {
        crate::rec_core::rec().map(|r| r.settings().ec_token).unwrap_or_default()
    }

    pub fn wire(app: &AppWindow) {
        from_env(app);
        let g = app.global::<Pg>();
        let w = app.as_weak();
        g.on_act(move |what, arg| {
            if let (Some(a), Some(x)) = (w.upgrade(), parse(&what, &arg)) {
                act(&a, x);
            }
        });
        let w = app.as_weak();
        g.on_want(move |i, on| {
            // after this frame: the page is being laid out right now
            let w = w.clone();
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(a) = w.upgrade() {
                    want(&a, i, on);
                }
            });
        });
    }

    /// test hook: ECHO_PERSON=<name> opens that page 2 s after start (with ECHO_PAGE=settings:profile), ECHO_PERSON_Y=<px>
    /// scrolls it down 3 s later
    fn from_env(app: &AppWindow) {
        let Ok(u) = std::env::var("ECHO_PERSON") else { return };
        let w = app.as_weak();
        slint::Timer::single_shot(Duration::from_secs(2), move || {
            let Some(a) = w.upgrade() else { return };
            open(&a, &u);
            let w = a.as_weak();
            slint::Timer::single_shot(Duration::from_secs(3), move || {
                if let (Some(a), Some(y)) = (w.upgrade(), std::env::var("ECHO_PERSON_Y").ok().and_then(|y| y.parse().ok())) {
                    a.global::<Pg>().set_go_to(y);
                }
            });
        });
    }

    /// the page is one of Community's, over Home: the way back and what opens from it are Community's too
    fn over_home(a: &AppWindow) -> bool {
        a.get_view() == "home" && !a.global::<crate::Co>().get_page().is_empty()
    }
    pub fn over(a: &AppWindow, u: &str) {
        show(a, u, vec![]);
        a.global::<Pg>().set_back(true);
    }

    /// show @u's page, over Settings > Echo Profile, or in Community when that is on
    pub fn open(a: &AppWindow, u: &str) {
        if crate::community::mode::shows("link") {
            return crate::copy::home::person(a, u);
        }
        let before = with(|p| {
            let mut b = std::mem::take(&mut p.before);
            if p.u != u {
                b.push(p.u.clone());
            }
            b
        })
        .unwrap_or_default();
        show(a, u, before);
    }

    fn show(a: &AppWindow, u: &str, before: Vec<String>) {
        let gen = lay(a, u, before);
        load(a, gen, u);
    }

    /// an empty page for @u, open
    fn lay(a: &AppWindow, u: &str, before: Vec<String>) -> u64 {
        page_vid::end();
        let gen = NEXT.with(|n| n.replace(n.get() + 1));
        let tick = slint::Timer::default();
        let w = a.as_weak();
        tick.start(slint::TimerMode::Repeated, Duration::from_millis(500), move || {
            if let Some(a) = w.upgrade() {
                beat(&a);
            }
        });
        let g = a.global::<Pg>();
        empty(a);
        g.set_back(!before.is_empty());
        g.set_handle(u.into());
        g.set_mine(a.global::<Pf>().get_saved_handle() == u);
        g.set_edit(crate::community::mode::shows("prof"));
        g.set_signed_in(!token().is_empty());
        g.set_live(crate::hover_vid::may_play(a));
        let (pics, clips) = (Rc::new(VecModel::default()), Rc::new(VecModel::default()));
        g.set_pics(pics.clone().into());
        g.set_clips(clips.clone().into());
        let page = Page { gen, u: u.into(), before, slots: vec![], pics, files: HashMap::new(), busy: 0, icons: Icons::new(), clips, clip_slots: vec![], asked: 1, fan_slots: vec![], wall_slots: vec![], shown: (String::new(), "new".into()), resting: false, posting: false, fans: 0, back: None, face: None, playing: None, blur: (-1, 0.0), song: Default::default(), mpv: None, _tick: tick };
        // dropped outside the borrow: a song that still plays stops here
        let old = PAGE.with(|p| p.borrow_mut().replace(page));
        drop(old);
        g.set_open(true);
        gen
    }

    /// the mouse is on the way to @u's page: its list is asked for already
    pub fn warm(a: &AppWindow, u: &str) {
        if !LISTS.with(|l| l.borrow().iter().any(|(h, _)| h == u)) {
            ask(a, u);
        }
    }

    fn ask(a: &AppWindow, u: &str) {
        if ASKED.with(|x| x.borrow().iter().any(|h| h == u)) {
            return;
        }
        ASKED.with(|x| x.borrow_mut().push(u.into()));
        let (w, u) = (a.as_weak(), u.to_string());
        let path = format!("/app/page?u={u}&v={}", look::KNOWS);
        crate::lib_net::bg(move || get(&path), move |r| {
            ASKED.with(|x| x.borrow_mut().retain(|h| *h != u));
            if let Some(a) = w.upgrade() {
                got(&a, &u, r);
            }
        });
    }

    /// @u's list came. A page that shows its last list already is drawn again only when more than a number changed
    fn got(a: &AppWindow, u: &str, r: Result<Value, String>) {
        let open = with(|p| (p.u == u).then_some(p.gen)).flatten();
        let ready = a.global::<Pg>().get_state() == "ready";
        match r {
            Ok(v) if v["look"].is_object() && v["parts"].is_array() => {
                let old = LISTS.with(|l| {
                    let mut l = l.borrow_mut();
                    let old = l.iter().position(|(h, _)| h == u).map(|i| l.remove(i).1);
                    l.push((u.into(), v.clone()));
                    if l.len() > 8 {
                        l.remove(0);
                    }
                    old
                });
                let Some(gen) = open else { return };
                if !ready {
                    fill(a, gen, &v);
                } else if old.is_none_or(|o| look::steady(&o) != look::steady(&v)) {
                    let (before, files) = with(|p| (std::mem::take(&mut p.before), std::mem::take(&mut p.files))).unwrap_or_default();
                    let g = a.global::<Pg>();
                    let (back, mine, follows, blocked) = (g.get_back(), g.get_mine(), g.get_follows(), g.get_blocked());
                    let gen = lay(a, u, before);
                    with(|p| p.files = files);
                    g.set_back(back);
                    g.set_mine(mine);
                    g.set_follows(follows);
                    g.set_blocked(blocked);
                    fill(a, gen, &v);
                }
            }
            _ if open.is_none() => {}
            // a server without this list yet: its own page does it
            Ok(_) => {
                close(a);
                crate::open_url(&format!("{SITE}/u/{u}"));
            }
            // no connection: the page that was here is better than none
            Err(e) if ready && e.starts_with("Couldn't reach") => {}
            Err(e) => {
                LISTS.with(|l| l.borrow_mut().retain(|(h, _)| h != u));
                let g = a.global::<Pg>();
                g.set_err(crate::i18n::tr(&e).into());
                g.set_state("error".into());
            }
        }
    }

    fn load(a: &AppWindow, gen: u64, u: &str) {
        match LISTS.with(|l| l.borrow().iter().find(|(h, _)| h == u).map(|x| x.1.clone())) {
            Some(v) => fill(a, gen, &v),
            None => a.global::<Pg>().set_state("loading".into()),
        }
        ask(a, u);
        let t = token();
        if !t.is_empty() {
            // for the page, not for this drawing of it: an edited page is drawn again before the answer is here
            let of = u.to_string();
            crate::lib_net::call_ui(a, "GET", &format!("/account?u={u}"), t, None, move |a, r| {
                let (Some(true), Ok(v)) = (with(|p| p.u == of), r) else { return };
                let g = a.global::<Pg>();
                g.set_mine(v["handle"].as_str().is_some_and(|h| g.get_handle() == h));
                g.set_follows(v["follows"] == true);
                g.set_blocked(v["blocked"] == true);
            });
        }
    }

    /// one open question to the server, without the account: a page looks the same to everybody. An answer that isn't JSON is Null
    fn get(path: &str) -> Result<Value, String> {
        let (code, t) = crate::lib_net::request("GET", &format!("{}{path}", crate::lib_net::ec_api()), vec![], None, 20).map_err(|_| "Couldn't reach Echo Cloud - check your internet".to_string())?;
        if t.len() > LIST_MAX {
            return Err("Couldn't open this page.".into());
        }
        let v: Value = serde_json::from_str(&t).unwrap_or(Value::Null);
        match v["error"].as_str() {
            Some("Nobody has that @name") => Err("Nobody has that @name".into()),
            Some(e) => Err(e.into()),
            None if code >= 500 => Err("Couldn't open this page.".into()),
            None => Ok(v),
        }
    }

    fn fill(a: &AppWindow, gen: u64, v: &Value) {
        let g = a.global::<Pg>();
        let parts = v["parts"].as_array().cloned().unwrap_or_default();
        let of = |k: &str| parts.iter().find(|p| p["k"] == k).cloned().unwrap_or(Value::Null);
        let (h, c) = (of("head"), of("clips"));
        let mut pics = Pics::default();
        let l = look::look(&v["look"], &v["sizes"], &mut pics);
        let (games, icons) = look::games(&c, &mut pics);
        let face = pics.add(&h["avatar"], 256);
        // a moving picture without a still keeps an empty place for its frames
        let face = if face < 0 && look::path(&h["moving"]).is_some() { pics.empty() } else { face };
        let (bands, newer) = look::bands(&v["parts"], &v["look"], &mut pics, &icons);
        let from = pics.list.len();
        let clips: Vec<PgClip> = c["clips"].as_array().map(|x| x.iter().take(60).map(|x| look::clip(x, None, &mut pics, &icons)).collect()).unwrap_or_default();
        let song = &h["song"];
        let (file, link) = (look::path(&song["file"]).unwrap_or_default(), song["url"].as_str().filter(|u| u.starts_with("https://")).unwrap_or("").to_string());
        let sf = a.window().scale_factor();
        let blur = v["look"]["page"]["blur"].as_f64().unwrap_or(0.0).clamp(0.0, 40.0) as f32;
        let api = crate::lib_net::ec_api();
        let even = |x: f32| ((x / 2.0) as u32 * 2).max(16);
        with(|p| {
            p.clip_slots = (from as i32..pics.list.len() as i32).collect();
            add_slots(p, pics);
            p.icons = icons;
            p.clips.set_vec(clips);
            p.fans = h["counts"]["followers"].as_u64().unwrap_or(0);
            p.blur = (l.pic, blur);
            // a blurred background is small: nobody sees the difference and it costs a quarter
            p.back = look::path(&v["look"]["page"]["video"]).map(|u| Moving { url: format!("{api}{u}"), size: if blur > 0.0 { (480, 270) } else { (960, 540) }, blur: blur * 0.4, slot: l.pic });
            p.face = look::path(&h["moving"]).map(|u| Moving { url: format!("{api}{u}"), size: (even(118.0 * sf), even(118.0 * sf)), blur: 0.0, slot: face });
            p.song = (file.clone(), link.clone());
        });
        let name: String = h["name"].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(40).collect();
        let made = h["since"].as_i64().unwrap_or(0);
        g.set_avatar(face);
        g.set_letter(name.chars().next().unwrap_or('?').to_uppercase().to_string().into());
        g.set_low(look::low(&name));
        g.set_name(name.into());
        g.set_bio(h["bio"].as_str().unwrap_or("").chars().filter(|c| !c.is_control() || *c == '\n').take(400).collect::<String>().into());
        g.set_since(crate::i18n::tr("here since {}").replace("{}", &crate::badge_when::date(made, true)).into());
        badges(&g, &h, made);
        g.set_counts(h["counts"].is_object());
        let n = |k: &str| crate::lib_profile::short(h["counts"][k].as_u64().unwrap_or(0));
        g.set_views(n("views").into());
        g.set_clips_n(n("clips").into());
        g.set_fans(n("followers").into());
        g.set_links(model(look::links(&h)));
        let site = match song["site"].as_str().unwrap_or("") {
            "spotify" => "Spotify",
            "soundcloud" => "SoundCloud",
            "youtube" => "YouTube",
            _ => "",
        };
        let title: String = song["title"].as_str().unwrap_or("").chars().take(60).collect();
        g.set_song(if file.is_empty() && link.is_empty() { String::new() } else if title.is_empty() { crate::i18n::tr("Song") } else { title }.into());
        // a song without a name is called "Song" already
        let named = !song["title"].as_str().unwrap_or("").is_empty();
        g.set_song_sub(if file.is_empty() { crate::i18n::tr("Opens {}").replace("{}", site) } else if named { crate::i18n::tr("Song") } else { String::new() }.into());
        g.set_games(model(games));
        g.set_more(c["more"] == true);
        g.set_newer(newer || v["more"].as_u64().unwrap_or(0) > 0);
        let once = [l.banner, l.pic, face];
        g.set_look(l);
        g.set_bands(model(bands));
        g.set_state("ready".into());
        // drawn again, these keep their place in the list, so the screen sees nothing new and doesn't ask for them
        once.into_iter().filter(|i| *i >= 0).for_each(|i| want(a, i, true));
        if parts.iter().any(|p| p["k"] == "wall") {
            wall(a, gen);
        }
    }

    fn badges(g: &Pg, h: &Value, made: i64) {
        let since = h["premiumSince"].as_i64().unwrap_or(0);
        let (marks, urls): (Vec<_>, Vec<_>) = h["badges"].as_array().into_iter().flatten().take(12).map(|b| crate::lib_badges::of(b, since, made)).unzip();
        let marks = Rc::new(VecModel::from(marks));
        g.set_badges(marks.clone().into());
        for (i, url) in urls.into_iter().enumerate() {
            let marks = marks.clone();
            crate::lib_profile::fetch(url.unwrap_or_default(), move |img| {
                if let Some(b) = marks.row_data(i) {
                    marks.set_row_data(i, crate::PfBadge { pic: img, has_pic: true, ..b });
                }
            });
        }
    }

    // ---------- pictures ----------
    fn add_slots(p: &mut Page, pics: Pics) {
        for (path, most) in pics.list.into_iter().skip(p.slots.len()) {
            p.slots.push(Slot { path, most, wanted: false, busy: false, tries: 0 });
            p.pics.push(PgPic::default());
        }
    }

    fn want(a: &AppWindow, i: i32, on: bool) {
        with(|p| {
            let Some(s) = p.slots.get_mut(i as usize) else { return };
            if !on && s.most <= SMALL && !s.path.is_empty() {
                return;
            }
            s.wanted = on;
            if on {
                s.tries = 0;
            } else {
                p.pics.set_row_data(i as usize, PgPic::default());
            }
        });
        pump(a);
    }

    /// these places are done with (their list went away)
    fn let_go(p: &mut Page, slots: Vec<i32>) {
        for i in slots {
            p.slots[i as usize].wanted = false;
            p.pics.set_row_data(i as usize, PgPic::default());
        }
    }

    /// fetch the next ones that are in sight and not here yet
    fn pump(a: &AppWindow) {
        let sf = a.window().scale_factor().clamp(1.0, 2.0);
        loop {
            let next = with(|p| {
                if p.busy >= AT_ONCE {
                    return None;
                }
                let i = (0..p.slots.len()).find(|&i| {
                    let s = &p.slots[i];
                    s.wanted && !s.busy && s.tries < 2 && !s.path.is_empty() && !p.pics.row_data(i).is_some_and(|x| x.has)
                })?;
                p.busy += 1;
                p.slots[i].busy = true;
                let blur = if p.blur.0 == i as i32 { p.blur.1 } else { 0.0 };
                Some((p.gen, i, p.slots[i].path.clone(), p.slots[i].most, p.files.get(&p.slots[i].path).cloned(), blur))
            })
            .flatten();
            let Some((gen, i, path, most, have, blur)) = next else { return };
            let url = format!("{}{path}", crate::lib_net::ec_api());
            let most = if most >= 960 { most } else { (most as f32 * sf) as u32 };
            let w = a.as_weak();
            crate::lib_net::bg(
                move || {
                    let bytes = match have {
                        Some(b) => b,
                        None => Arc::new(crate::lib_net::get_bytes(&url).ok()?),
                    };
                    Some((decode(&bytes, most, blur)?, bytes))
                },
                move |r| {
                    let Some(a) = w.upgrade().filter(|_| still(gen)) else { return };
                    with(|p| {
                        p.busy = p.busy.saturating_sub(1);
                        p.slots[i].busy = r.is_none();
                        match r {
                            Some((px, bytes)) => {
                                if p.files.values().map(|b| b.len()).sum::<usize>() > KEEP {
                                    p.files.clear();
                                }
                                p.files.insert(path, bytes);
                                // scrolled away meanwhile: the file is kept, the picture isn't. A moving one is already playing
                                if p.slots[i].wanted && !p.pics.row_data(i).is_some_and(|x| x.has) {
                                    p.pics.set_row_data(i, PgPic { img: px.image(), has: true });
                                }
                            }
                            None => p.slots[i].tries += 1,
                        }
                    });
                    // didn't come: the second try waits a moment, the internet may be back by then
                    if with(|p| p.slots[i].busy) == Some(true) {
                        let w = a.as_weak();
                        slint::Timer::single_shot(Duration::from_secs(4), move || {
                            if let Some(a) = w.upgrade().filter(|_| still(gen)) {
                                with(|p| p.slots[i].busy = false);
                                pump(&a);
                            }
                        });
                    }
                    pump(&a);
                },
            );
        }
    }

    fn frame(i: i32, img: Image) {
        with(|p| {
            if p.slots.get(i as usize).is_some_and(|s| s.wanted) {
                p.pics.set_row_data(i as usize, PgPic { img, has: true });
            }
        });
    }

    /// twice a second while a page is open: gone from the screen = closed, behind another window = nothing moves
    fn beat(a: &AppWindow) {
        if !over_home(a) && (a.get_view() != "settings" || a.global::<S>().get_sec() != "profile") {
            close(a);
            return;
        }
        let g = a.global::<Pg>();
        let live = crate::hover_vid::may_play(a) && a.global::<crate::T>().get_motion();
        if g.get_live() != live {
            g.set_live(live);
        }
        if g.get_state() != "ready" {
            return;
        }
        // back on screen, in front or not: the pictures rest() let go come again
        if with(|p| p.resting) == Some(true) && a.window().is_visible() && !a.window().is_minimized() {
            with(|p| p.resting = false);
            pump(a);
        }
        let job = with(|p| {
            let seen = |p: &Page, m: &Option<Moving>| m.as_ref().and_then(|m| p.slots.get(m.slot as usize)).is_some_and(|s| s.wanted);
            let next = if live { page_vid::pick(p.back.clone(), seen(p, &p.back), p.face.clone(), seen(p, &p.face)) } else { None };
            if next == p.playing {
                return None;
            }
            p.playing = next.clone();
            Some(next)
        })
        .flatten();
        match job {
            Some(Some(m)) => {
                let (w, i) = (a.as_weak(), m.slot);
                page_vid::start(m, move |f| {
                    let _ = w.upgrade_in_event_loop(move |_| {
                        if let Some(img) = f.take() {
                            frame(i, img);
                        }
                    });
                });
            }
            Some(None) => page_vid::stop(),
            None => {}
        }
        let over = with(|p| {
            let m = p.mpv.as_ref()?;
            m.drain_events();
            (m.get("idle-active").as_deref() == Some("yes")).then(|| p.mpv.take())
        })
        .flatten();
        if over.is_some() {
            g.set_song_on(false);
        }
    }

    // ---------- closing ----------
    /// the page's values back to nothing, so nothing of the last one shows and nothing is held
    fn empty(a: &AppWindow) {
        let g = a.global::<Pg>();
        g.set_state("".into());
        g.set_bands(model(vec![]));
        g.set_clips(model(vec![]));
        g.set_games(model(vec![]));
        g.set_links(model(vec![]));
        g.set_badges(model(vec![]));
        g.set_pics(model(vec![]));
        g.set_wall(model(vec![]));
        g.set_people(model(vec![]));
        for f in [Pg::set_game, Pg::set_song, Pg::set_wall_state, Pg::set_wall_text, Pg::set_wall_hint, Pg::set_fans_state, Pg::set_fans_note, Pg::set_name, Pg::set_bio, Pg::set_err] {
            f(&g, "".into());
        }
        g.set_sort("new".into());
        for f in [Pg::set_more, Pg::set_busy, Pg::set_newer, Pg::set_follows, Pg::set_blocked, Pg::set_song_on, Pg::set_wall_can] {
            f(&g, false);
        }
        g.set_avatar(-1);
    }

    /// the window is hidden for a while: the pictures and their files go, the page stays where it is and a song plays on
    pub fn rest() {
        let was = with(|p| {
            p.files.clear();
            p.playing = None;
            for i in 0..p.slots.len() {
                p.pics.set_row_data(i, PgPic::default());
            }
            p.resting = true;
        });
        if was.is_some() {
            page_vid::end();
        }
    }

    /// Echo quits: the song's player ends before the window goes, and the moving picture's file is gone for sure
    pub fn quit(a: &AppWindow) {
        close(a);
        page_vid::end_now();
    }

    pub fn close(a: &AppWindow) {
        let old = PAGE.with(|p| p.borrow_mut().take());
        if old.is_none() {
            return;
        }
        drop(old);
        page_vid::end();
        a.global::<Pg>().set_open(false);
        empty(a);
    }

    /// closed by a press: Settings gets the keys back, or they'd be dropped until the next click
    fn close_back(a: &AppWindow) {
        close(a);
        crate::focus::back(a);
    }

    // ---------- presses ----------
    fn act(a: &AppWindow, x: Act) {
        let g = a.global::<Pg>();
        let Some((gen, u)) = with(|p| (p.gen, p.u.clone())) else { return };
        match x {
            Act::Close | Act::Back if over_home(a) => crate::copy::home::back(a),
            Act::Close => close_back(a),
            Act::Back => match with(|p| (p.before.pop(), std::mem::take(&mut p.before))) {
                Some((Some(last), rest)) => show(a, &last, rest),
                _ => close_back(a),
            },
            Act::Web => crate::open_url(&format!("{SITE}/u/{u}")),
            Act::Copy => match crate::lib_net::copy_text(&format!("{SITE}/u/{u}")) {
                Ok(()) => crate::toast(a, "Link copied"),
                Err(e) => crate::toast(a, e),
            },
            Act::Customise => crate::web_hand::open("/customize"),
            Act::Edit => (close(a), crate::cloud::open_settings_at(a, "profile")).1,
            Act::Report => crate::open_url(&format!("{SITE}/report?u={u}")),
            Act::Clip(id) if over_home(a) => crate::copy::home::clip(a, id),
            Act::Clip(id) => crate::open_url(&format!("{SITE}/s/{id}")),
            Act::Link(l) => crate::open_url(&l),
            Act::Profile(p) => open(a, &p),
            Act::Retry => load(a, gen, &u),
            Act::Follow => follow(a, gen, &u),
            Act::Block => block(a, gen, &u),
            Act::Fans => fans(a, gen, &u),
            Act::FansClose => {
                g.set_fans_state("".into());
                g.set_people(model(vec![]));
                with(|p| {
                    let old = std::mem::take(&mut p.fan_slots);
                    let_go(p, old);
                });
            }
            Act::Song => song(a),
            Act::Wall => wall(a, gen),
            Act::Post(t) => post(a, gen, &u, t),
            Act::Game(name) => {
                g.set_game(name.into());
                clips(a, gen, &u, 1);
            }
            Act::Sort(s) => {
                g.set_sort(s.into());
                clips(a, gen, &u, 1);
            }
            // pressed twice: the first answer isn't here yet
            Act::More if g.get_busy() => {}
            Act::More => {
                let next = with(|p| p.asked + 1).unwrap_or(2);
                clips(a, gen, &u, next);
            }
        }
    }

    /// the clips of a game, in an order, or the next sixty
    fn clips(a: &AppWindow, gen: u64, u: &str, page: u32) {
        let g = a.global::<Pg>();
        g.set_busy(true);
        let (game, sort) = (g.get_game().to_string(), g.get_sort().to_string());
        let path = clips_path(u, &game, &sort, page);
        let w = a.as_weak();
        crate::lib_net::bg(move || get(&path), move |r| {
            let Some(a) = w.upgrade().filter(|_| still(gen)) else { return };
            let g = a.global::<Pg>();
            // another game or order was picked while this one was on its way
            if g.get_game() != game.as_str() || g.get_sort() != sort.as_str() {
                return;
            }
            g.set_busy(false);
            let c = r.and_then(|v| v["parts"].as_array().and_then(|p| p.iter().find(|p| p["k"] == "clips")).cloned().ok_or("Couldn't open this page.".into()));
            let c = match c {
                Ok(c) => c,
                Err(e) => {
                    // the old clips stay, so their game and order are the picked ones again ("More" goes on from them)
                    if let Some((game, sort)) = with(|p| p.shown.clone()) {
                        g.set_game(game.into());
                        g.set_sort(sort.into());
                    }
                    crate::toast(&a, crate::i18n::tr(&e));
                    return;
                }
            };
            with(|p| {
                // places go on from the ones the page has: a picture's place never changes hands
                let mut pics = Pics { list: vec![(String::new(), 0); p.slots.len()] };
                let from = pics.list.len() as i32;
                let new: Vec<PgClip> = c["clips"].as_array().map(|x| x.iter().take(60).map(|x| look::clip(x, None, &mut pics, &p.icons)).collect()).unwrap_or_default();
                if page == 1 {
                    let old = std::mem::take(&mut p.clip_slots);
                    let_go(p, old);
                    p.clips.set_vec(vec![]);
                }
                p.clip_slots.extend(from..pics.list.len() as i32);
                add_slots(p, pics);
                p.clips.extend(new);
                p.asked = page;
                p.shown = (game, sort);
            });
            g.set_more(c["more"] == true);
        });
    }

    fn need_account(a: &AppWindow) -> Option<String> {
        let t = token();
        if t.is_empty() {
            crate::toast(a, "Sign in to Echo Cloud first (Settings → Cloud)");
            return None;
        }
        Some(t)
    }

    fn follow(a: &AppWindow, gen: u64, u: &str) {
        let Some(t) = need_account(a) else { return };
        let set = |a: &AppWindow, on: bool| {
            let n = with(|p| {
                p.fans = if on { p.fans + 1 } else { p.fans.saturating_sub(1) };
                p.fans
            });
            let g = a.global::<Pg>();
            g.set_follows(on);
            g.set_fans(crate::lib_profile::short(n.unwrap_or(0)).into());
        };
        let on = !a.global::<Pg>().get_follows();
        // shown at once, taken back when the server says no
        set(a, on);
        crate::lib_net::call_ui(a, "POST", "/follow", t, Some(json!({ "handle": u, "on": on })), move |a, r| {
            if let (true, Err(e)) = (still(gen), r) {
                set(a, !on);
                crate::toast(a, crate::i18n::tr(&e));
            }
        });
    }

    fn block(a: &AppWindow, gen: u64, u: &str) {
        let Some(t) = need_account(a) else { return };
        let on = !a.global::<Pg>().get_blocked();
        let u2 = u.to_string();
        let send = move |a: &AppWindow| {
            crate::lib_net::call_ui(a, "POST", "/block", t, Some(json!({ "handle": u2, "on": on })), move |a, r| {
                if !still(gen) {
                    return;
                }
                match r {
                    Ok(_) => {
                        let g = a.global::<Pg>();
                        g.set_blocked(on);
                        if on {
                            g.set_follows(false);
                        }
                    }
                    Err(e) => crate::toast(a, crate::i18n::tr(&e)),
                }
            });
        };
        if on {
            let title = crate::i18n::tr("Block {}?").replace("{}", &format!("@{u}"));
            crate::confirm_box(a, &title, "They can't like or comment on your clips or your wall anymore and stop following you. You can undo it here.", "Block", send);
        } else {
            send(a);
        }
    }

    fn fans(a: &AppWindow, gen: u64, u: &str) {
        let g = a.global::<Pg>();
        g.set_people(model(vec![]));
        g.set_fans_note("".into());
        g.set_fans_state("loading".into());
        let path = format!("/u/{u}/followers");
        let w = a.as_weak();
        crate::lib_net::bg(move || get(&path), move |r| {
            let Some(a) = w.upgrade().filter(|_| still(gen)) else { return };
            let g = a.global::<Pg>();
            if g.get_fans_state() != "loading" {
                return;
            }
            match r {
                Ok(v) => {
                    let list = v["people"].as_array().cloned().unwrap_or_default();
                    let people = with(|p| {
                        let mut pics = Pics { list: vec![(String::new(), 0); p.slots.len()] };
                        let from = pics.list.len() as i32;
                        let out: Vec<_> = list.iter().take(300).map(|x| person(x, &mut pics)).collect();
                        let old = std::mem::replace(&mut p.fan_slots, (from..pics.list.len() as i32).collect());
                        let_go(p, old);
                        add_slots(p, pics);
                        out
                    })
                    .unwrap_or_default();
                    let hidden = v["hidden"].as_u64().unwrap_or(0);
                    g.set_fans_note(match (people.is_empty(), hidden) {
                        (true, 0) => crate::i18n::tr("Nobody follows this page yet."),
                        (true, _) => crate::i18n::tr("Their followers chose not to be shown."),
                        (false, 0) => String::new(),
                        (false, n) => crate::i18n::tr("and {} more").replace("{}", &n.to_string()),
                    }.into());
                    g.set_people(model(people));
                }
                Err(e) => g.set_fans_note(crate::i18n::tr(&e).into()),
            }
            g.set_fans_state("ready".into());
        });
    }

    fn person(x: &Value, pics: &mut Pics) -> crate::PgPerson {
        let name = x["name"].as_str().unwrap_or("");
        crate::PgPerson {
            handle: x["handle"].as_str().unwrap_or("").into(),
            letter: name.chars().next().unwrap_or('?').to_uppercase().to_string().into(),
            name: name.into(),
            pic: pics.add(&x["avatar"], 72),
            col: look::color(&x["color"]),
        }
    }

    // ---------- the wall ----------
    fn wall(a: &AppWindow, gen: u64) {
        let Some(u) = with(|p| p.u.clone()) else { return };
        let g = a.global::<Pg>();
        if g.get_wall_state() != "ready" {
            g.set_wall_state("loading".into());
        }
        let t = token();
        let signed = !t.is_empty();
        crate::lib_net::call_ui(a, "GET", &format!("/u/{u}/wall"), t, None, move |a, r| {
            if !still(gen) {
                return;
            }
            let g = a.global::<Pg>();
            let Ok(v) = r else {
                g.set_wall_state("error".into());
                return;
            };
            let all = v["comments"].as_array().cloned().unwrap_or_default();
            let list = with(|p| {
                let mut pics = Pics { list: vec![(String::new(), 0); p.slots.len()] };
                let from = pics.list.len() as i32;
                let out: Vec<PgSaid> = threads(&all).into_iter().take(200).map(|(c, reply)| {
                    let by = person(&c["by"], &mut pics);
                    let (clip, clip_id, note) = said(c);
                    PgSaid { id: c["id"].to_string().into(), handle: by.handle, name: by.name, text: c["text"].as_str().unwrap_or("").into(), when: crate::i18n::tr(&crate::library::ago(at(&c["at"]))).into(), pic: by.pic, letter: by.letter, col: by.col, reply, clip: clip.into(), clip_id: clip_id.into(), note: note.into() }
                }).collect();
                let old = std::mem::replace(&mut p.wall_slots, (from..pics.list.len() as i32).collect());
                let_go(p, old);
                add_slots(p, pics);
                out
            });
            g.set_wall(model(list.unwrap_or_default()));
            let can = v["can"] == true;
            g.set_wall_can(can);
            g.set_wall_hint(if can {
                String::new()
            } else if !signed {
                crate::i18n::tr("Sign in to Echo Cloud to write here.")
            } else {
                crate::i18n::tr("Only people {} follows can write here.").replace("{}", &format!("@{u}"))
            }.into());
            g.set_wall_state("ready".into());
        });
    }

    fn post(a: &AppWindow, gen: u64, u: &str, text: String) {
        let Some(t) = need_account(a) else { return };
        if with(|p| std::mem::replace(&mut p.posting, true)) != Some(false) {
            return;
        }
        let path = format!("/u/{u}/wall");
        let u = u.to_string();
        crate::lib_net::call_ui(a, "POST", &path, t.clone(), Some(json!({ "text": text.clone() })), move |a, r| {
            if !still(gen) {
                return;
            }
            with(|p| p.posting = false);
            match r {
                Ok(_) => {
                    a.global::<Pg>().set_wall_text("".into());
                    wall(a, gen);
                }
                // asked once, before the first comment; the server keeps the answer
                Err(e) if e.contains("or older?") => {
                    crate::confirm_box(a, &crate::i18n::tr(&e), "It's asked once, before your first comment.", "Yes, I am", move |a| {
                        crate::lib_net::call_ui(a, "POST", "/my/age", t, Some(json!({})), move |a, r| {
                            match r {
                                Ok(_) if still(gen) => post(a, gen, &u, text),
                                Ok(_) => {}
                                Err(e) => crate::toast(a, crate::i18n::tr(&e)),
                            }
                        });
                    });
                }
                Err(e) => crate::toast(a, crate::i18n::tr(&e)),
            }
        });
    }

    /// The person's own song plays here, and only after a press; one on Spotify, YouTube or SoundCloud opens there.
    fn song(a: &AppWindow) {
        let g = a.global::<Pg>();
        let Some((file, link)) = with(|p| p.song.clone()) else { return };
        if file.is_empty() {
            crate::open_url(&link);
            return;
        }
        if let Some(on) = with(|p| p.mpv.as_ref().map(|m| {
            let pause = m.get("pause").as_deref() != Some("yes");
            m.set("pause", if pause { "yes" } else { "no" });
            !pause
        })).flatten() {
            g.set_song_on(on);
            return;
        }
        let Ok(m) = crate::mpv::Mpv::new("no", None) else { return };
        m.set("vid", "no");
        // Echo's players stop on the last frame; here the end is the end, so beat() sees it and the button plays again
        m.set("keep-open", "no");
        m.set("volume", "50");
        m.command(&["loadfile", &format!("{}{file}", crate::lib_net::ec_api())]);
        with(|p| p.mpv = Some(m));
        g.set_song_on(true);
    }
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
