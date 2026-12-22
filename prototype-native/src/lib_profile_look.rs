//! Settings > Echo Profile > YOUR PAGE (ui/lib_profile_page.slint, global Pp): shows the look from /profile/me and keeps
//! the changes until Save. The data and its rules are in profile_look.rs; saving goes with the profile's own Save
//! (lib_profile.rs "save"), and Discard puts back what was loaded.
use crate::profile_look::{Look, LookAct, MAX_LINKS, MAX_MOMENTS};
use crate::{AppWindow, PfClip, PpBox, PpField, PpLink, PpMoment, PpOpt};
use serde_json::Value;
use slint::{ComponentHandle, Image, Model, ModelRc, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    /// (what the server has, what the page shows now)
    static LOOK: RefCell<(Look, Look)> = RefCell::new(Default::default());
    /// the clips that can be shown, with their pictures as they arrive
    static CLIPS: RefCell<Option<Rc<VecModel<PfClip>>>> = const { RefCell::new(None) };
}

/// the server's setup fields: listed here so extract.py takes them into the language packs (the page shows them
/// through Tr.t)
#[allow(dead_code)]
const SETUP_NAMES: [&str; 7] = ["Graphics", "Processor", "Monitor", "Mouse", "Keyboard", "Headset", "Records"];

const BOX_NAMES: [(&str, &str); 5] = [("featured", "Featured clip"), ("games", "Top games"), ("numbers", "Numbers"), ("moments", "Best moments"), ("setup", "Setup")];

pub fn wire(app: &AppWindow) {
    let w = app.as_weak();
    app.global::<crate::Pp>().on_act(move |what, arg| {
        if let Some(a) = w.upgrade() {
            act(&a, what.as_str(), arg.as_str());
        }
    });
}

/// from the server's answer. `keep`: changes not saved yet stay. `clips`: the share links that can be shown.
pub fn fill(a: &AppWindow, me: &Value, keep: bool, clips: Vec<PfClip>) {
    let m = Rc::new(VecModel::from(clips));
    CLIPS.with(|c| *c.borrow_mut() = Some(m.clone()));
    a.global::<crate::Pp>().set_clips(m.into());
    let look = Look::from_me(me);
    LOOK.with(|l| {
        let mut l = l.borrow_mut();
        let dirty = !l.0.same_edits(&l.1);
        if !(keep && dirty) {
            *l = (look.clone(), look);
        }
    });
    let d = &me["discord"];
    let p = a.global::<crate::Pp>();
    p.set_discord_ready(d["ready"].as_bool().unwrap_or(false));
    let name = d["name"].as_str().unwrap_or("").to_string();
    p.set_discord_sub(if name.is_empty() {
        crate::i18n::tr("Link it, and Echo Premium gives you the Echo Premium role in the Echo Discord.")
    } else {
        crate::i18n::tr("Linked as {}. Echo Premium gives you the Echo Premium role in the Echo Discord.").replace("{}", &name)
    }.into());
    p.set_discord(name.into());
    p.set_ad_hidden(crate::library::echo_settings().is_some_and(|v| v["pf_ad_hidden"].as_bool().unwrap_or(false)));
    show(a);
}

/// a share link's picture arrived (lib_profile.rs fetches them)
pub fn thumb(id: &str, img: &Image) {
    CLIPS.with(|c| {
        let Some(m) = c.borrow().clone() else { return };
        for i in 0..m.row_count() {
            if let Some(mut row) = m.row_data(i) {
                if row.id == id {
                    row.thumb = img.clone();
                    row.has_thumb = true;
                    m.set_row_data(i, row);
                }
            }
        }
    });
}

fn opts(list: impl IntoIterator<Item = (String, String)>) -> ModelRc<PpOpt> {
    ModelRc::new(VecModel::from(list.into_iter().map(|(v, l)| PpOpt { value: v.into(), label: l.into() }).collect::<Vec<_>>()))
}

/// everything on the page from the look as it is now
fn show(a: &AppWindow) {
    let p = a.global::<crate::Pp>();
    let titles: Vec<(String, String)> = CLIPS.with(|c| c.borrow().as_ref().map(|m| m.iter().map(|x| (x.id.to_string(), x.title.to_string())).collect()).unwrap_or_default());
    let title = |id: &str| titles.iter().find(|t| t.0 == id).map(|t| t.1.clone()).unwrap_or_else(|| crate::i18n::tr("A clip that's gone"));
    LOOK.with(|l| {
        let (saved, now) = &*l.borrow();
        p.set_featured(now.featured.clone().into());
        p.set_boxes(ModelRc::new(VecModel::from(
            now.boxes().iter().map(|k| PpBox {
                key: k.into(),
                name: BOX_NAMES.iter().find(|b| b.0 == k).map_or(k.as_str(), |b| b.1).into(),
                on: !now.off.contains(k),
            }).collect::<Vec<_>>(),
        )));
        p.set_grad(now.grad);
        p.set_ring(now.ringstyle.clone().into());
        p.set_sites(opts(now.sites.clone()));
        p.set_link_max(MAX_LINKS as i32);
        p.set_links(ModelRc::new(VecModel::from(
            now.links.iter().map(|(k, v)| PpLink {
                site: k.into(),
                site_name: now.sites.iter().find(|s| &s.0 == k).map(|s| s.1.clone()).unwrap_or_default().into(),
                name: v.into(),
            }).collect::<Vec<_>>(),
        )));
        let mut moments: Vec<PpMoment> = now.moments.iter().map(|(id, w)| PpMoment { clip: id.into(), clip_name: if id.is_empty() { Default::default() } else { title(id).into() }, word: w.into() }).collect();
        while moments.len() < MAX_MOMENTS {
            moments.push(PpMoment { clip: "".into(), clip_name: "".into(), word: now.labels.first().cloned().unwrap_or_default().into() });
        }
        p.set_moments(ModelRc::new(VecModel::from(moments)));
        p.set_clip_opts(opts(std::iter::once((String::new(), crate::i18n::tr("No clip"))).chain(titles.iter().cloned())));
        // the words show in English on the page, so here too
        p.set_words(opts(now.labels.iter().map(|w| (w.clone(), w.clone()))));
        p.set_setup(ModelRc::new(VecModel::from(
            now.fields.iter().map(|(k, n)| PpField { key: k.into(), name: n.into(), value: now.setup.iter().find(|f| &f.0 == k).map(|f| f.1.clone()).unwrap_or_default().into() }).collect::<Vec<_>>(),
        )));
        let set: Vec<String> = [(now.has_bg, "Background"), (now.has_banner, "Banner"), (now.has_av, "Moving picture")].iter().filter(|x| x.0).map(|x| crate::i18n::tr(x.1)).collect();
        p.set_media(if set.is_empty() {
            crate::i18n::tr("None yet. They're made on the website, from your clips or your own pictures.")
        } else {
            crate::i18n::tr("On your page: {}").replace("{}", &set.join(", "))
        }.into());
        p.set_dirty(!saved.same_edits(now));
    });
}

fn act(a: &AppWindow, what: &str, arg: &str) {
    match what {
        "media" => crate::web_hand::open("/customize"),
        "plans" => crate::open_url("https://echoclip.link/pricing"),
        // the website links it (Discord's own sign-in page), signed in by Echo's one-time code
        "discord" => crate::web_hand::open("/customize?discord=go"),
        "discord-x" => crate::lib_profile::call_then_reload(a, "/discord/unlink", "Discord unlinked"),
        // the Echo Premium note: closed stays closed, until a Premium control is clicked
        "ad-x" | "premium-only" => {
            let hide = what == "ad-x";
            a.global::<crate::Pp>().set_ad_hidden(hide);
            if let Err(e) = crate::settings::Store::load().write(&[("pf_ad_hidden", serde_json::json!(hide))]) {
                crate::toast(a, e);
            }
        }
        "setup-fill" => a.global::<crate::Pf>().invoke_act("setup".into(), "".into()),
        _ => {
            let Some(x) = LookAct::parse(what, arg) else { return };
            // typing: the boxes keep their text and the cursor; only the save bar needs to know
            let typing = matches!(x, LookAct::LinkName(..) | LookAct::Setup(..));
            let changed = LOOK.with(|l| l.borrow_mut().1.apply(&x));
            if !changed {
                return;
            }
            if typing {
                LOOK.with(|l| {
                    let (s, n) = &*l.borrow();
                    a.global::<crate::Pp>().set_dirty(!s.same_edits(n));
                });
            } else {
                show(a);
            }
        }
    }
}

/// the body of POST /profile/look when something here changed
pub fn save_body() -> Option<Value> {
    LOOK.with(|l| {
        let (s, n) = &*l.borrow();
        (!s.same_edits(n)).then(|| n.save_body(n.pro))
    })
}

/// Discard: back to what the server has
pub fn discard(a: &AppWindow) {
    LOOK.with(|l| {
        let mut l = l.borrow_mut();
        l.1 = l.0.clone();
    });
    show(a);
}

/// after a save the server's answer comes again; until then the page counts as saved
pub fn saved() {
    LOOK.with(|l| {
        let mut l = l.borrow_mut();
        l.0 = l.1.clone();
    });
}

