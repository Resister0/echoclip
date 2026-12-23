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
        crate::i18n::tr("Link your Discord to get the Echo Premium role in the Echo Discord. You need Echo Premium for it.")
    } else {
        crate::i18n::tr("Linked as {}. With Echo Premium you get the Echo Premium role in the Echo Discord.").replace("{}", &name)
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
            crate::i18n::tr("None yet. You make them on the website from your clips or your own pictures.")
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

/// The wall at the bottom of a person's page: the comments people leave there. It's the same box as under a clip
/// (ui/community_talk.slint) with the same rules (community/clip.rs); only the address and the page's colours differ.
pub mod wall {
    use crate::community::clip::{chat_of, door, is_answer, parse, Chat, Press, Stop};
    use crate::community::clip_draw;
    use crate::i18n::tr;
    use crate::{AppWindow, CcSaid, Wl};
    use serde_json::{json, Value};
    use slint::{ComponentHandle, VecModel};
    use std::cell::RefCell;
    use std::rc::Rc;

    const SITE: &str = "https://echoclip.link";

    #[derive(Default)]
    struct Wall {
        /// whose wall
        u: String,
        /// goes up with every page: an answer for the one before is dropped
        gen: u64,
        chat: Option<Chat>,
        /// people whose words I don't want to see, blocked just now
        blocked: Vec<String>,
        answer: i64,
        by_likes: bool,
        rows: Rc<VecModel<CcSaid>>,
    }
    thread_local! {
        static WALL: RefCell<Wall> = RefCell::default();
    }
    fn with<T>(f: impl FnOnce(&mut Wall) -> T) -> T {
        WALL.with(|w| f(&mut w.borrow_mut()))
    }
    fn token() -> String {
        crate::rec_core::rec().map(|r| r.settings().ec_token).unwrap_or_default()
    }

    pub fn wire(a: &AppWindow) {
        let g = a.global::<Wl>();
        g.set_said(with(|w| w.rows.clone()).into());
        let w = a.as_weak();
        g.on_act(move |what, arg| {
            if let (Some(a), Some(x)) = (w.upgrade(), parse(&what, &arg)) {
                press(&a, x);
            }
        });
    }

    /// the page closed, or another one opens
    pub fn shut(a: &AppWindow) {
        with(|w| *w = Wall { gen: w.gen + 1, rows: w.rows.clone(), ..Default::default() });
        with(|w| w.rows.clone()).set_vec(vec![]);
        let g = a.global::<Wl>();
        for f in [Wl::set_state, Wl::set_off, Wl::set_why, Wl::set_count, Wl::set_answer, Wl::set_draft, Wl::set_reply] {
            f(&g, "".into());
        }
        g.set_sending(false);
    }

    /// asks for the comments of `u`'s wall. What stands there stays until the answer is here
    pub fn load(a: &AppWindow, u: &str) {
        if with(|w| w.u != u) {
            shut(a);
            with(|w| w.u = u.into());
        }
        let g = a.global::<Wl>();
        if g.get_state() != "ready" {
            g.set_state("loading".into());
        }
        let gen = with(|w| w.gen);
        crate::lib_net::call_ui(a, "GET", &format!("/u/{u}/wall"), token(), None, move |a, r| {
            if with(|w| w.gen != gen) {
                return;
            }
            match r {
                Ok(v) => {
                    with(|w| w.chat = Some(chat_of(&v)));
                    a.global::<Wl>().set_state("ready".into());
                    draw(a);
                }
                // the comments that are there stay; only an empty wall says that it didn't work
                Err(_) if a.global::<Wl>().get_state() == "ready" => {}
                Err(_) => a.global::<Wl>().set_state("error".into()),
            }
        });
    }

    fn draw(a: &AppWindow) {
        let signed = !token().is_empty();
        let g = a.global::<Wl>();
        with(|w| {
            let Some(c) = &w.chat else { return };
            g.set_off(if c.talk { String::new() } else { tr("The wall is closed.") }.into());
            g.set_signed(signed);
            let door = door(signed, c);
            g.set_door(door.into());
            g.set_can_write(door.is_empty());
            g.set_why(match (door, &c.stop) {
                ("signin", _) => tr("Sign in to write on the wall"),
                ("profile", _) => tr("Make a profile to write on the wall"),
                ("said", Stop::Said(s)) => tr(s),
                _ => tr("Only people {} follows can write here.").replace("{}", &format!("@{}", w.u)),
            }.into());
            g.set_count(clip_draw::count(c).into());
            g.set_likes_first(w.by_likes);
            crate::community::draw::sync(&w.rows, clip_draw::said(c, signed, &w.blocked, w.by_likes));
        });
    }

    /// sends something of mine; the questions the server may have first (a profile, 13 or older) are the same as under a clip
    fn write(a: &AppWindow, path: String, body: Value, done: impl FnOnce(&AppWindow, bool) + 'static) {
        let gen = with(|w| w.gen);
        // a comment that wasn't taken says why under its words
        let loud = !path.ends_with("/wall");
        let answer = is_answer(&body);
        crate::home_inbox::clip::write_then(a, path, body, loud, move |a, r| if with(|w| w.gen == gen) {
            a.global::<Wl>().set_fail(if loud { String::new() } else { r.as_ref().err().map(|e| tr(e)).unwrap_or_default() }.into());
            done(a, r.is_ok())
        }, move |a| {
            sent(a, answer);
            again(a);
        });
    }
    /// the words are on the wall now: their field is empty again, the other one keeps what's in it
    fn sent(a: &AppWindow, answer: Option<bool>) {
        let g = a.global::<Wl>();
        match answer {
            Some(true) => {
                with(|w| w.answer = 0);
                g.set_answer("".into());
                g.set_reply("".into());
            }
            Some(false) => g.set_draft("".into()),
            None => {}
        }
    }
    pub fn again(a: &AppWindow) {
        let u = with(|w| w.u.clone());
        if !u.is_empty() {
            load(a, &u);
        }
    }

    fn press(a: &AppWindow, x: Press) {
        let g = a.global::<Wl>();
        match x {
            Press::Order => {
                with(|w| w.by_likes = !w.by_likes);
                draw(a);
            }
            Press::LikeWord(n) => {
                let on = with(|w| w.chat.as_ref().and_then(|c| c.word(n)).is_some_and(|s| !s.liked));
                // it shows at once, and goes back when the server says no
                flip(a, n, on);
                if !token().is_empty() && crate::community::turns::press(&n.to_string(), on) {
                    crate::home_inbox::clip::send_word(n, on, a, flip, again);
                } else if token().is_empty() {
                    flip(a, n, !on);
                    crate::copy::home::sign_in(a);
                }
            }
            Press::Answer(n) => {
                g.set_fail("".into());
                if !g.get_can_write() {
                    return crate::copy::home::sign_in(a);
                }
                let (shut, who) = with(|w| {
                    w.answer = if w.answer == n { 0 } else { n };
                    (w.answer == 0, w.chat.as_ref().and_then(|c| c.word(n)).map(|s| s.by.name.clone()).unwrap_or_default())
                });
                g.set_reply("".into());
                g.set_answer_hint(tr("Answer {}").replace("{}", &who).into());
                g.set_answer(if shut { String::new() } else { n.to_string() }.into());
                if shut {
                    crate::focus::back(a);
                }
            }
            Press::Say(t) => say(a, t, 0),
            Press::Reply(t) => say(a, t, with(|w| w.answer)),
            Press::Delete(n) => {
                let mine = with(|w| w.chat.as_ref().and_then(|c| c.word(n)).is_some_and(|s| s.mine));
                crate::confirm_box(a, "Delete this comment?", if mine { "It's gone for everybody, answers to it too." } else { "The comment is gone for everybody, answers to it too." }, "Delete", move |a| {
                    write(a, format!("/c/{n}/remove"), json!({}), |a, ok| if ok { again(a) });
                });
            }
            Press::Block(h) => {
                let title = tr("Block {}?").replace("{}", &format!("@{h}"));
                crate::confirm_box(a, &title, "They can't like or comment on your clips or your wall anymore and stop following you. You can undo it on their profile page.", "Block", move |a| {
                    write(a, "/block".into(), json!({ "handle": h.clone(), "on": true }), move |a, ok| {
                        if ok {
                            crate::home_inbox::people::blocked(a, &h, true);
                            with(|w| w.blocked.push(h));
                            draw(a);
                        }
                    });
                });
            }
            Press::Report(n) if n > 0 => crate::open_url(&format!("{SITE}/report?c={n}")),
            // the rest is about a clip and its player
            _ => {}
        }
    }

    fn flip(a: &AppWindow, n: i64, on: bool) {
        with(|w| if let Some(c) = w.chat.as_mut() { c.like_word(n, on) });
        draw(a);
    }

    fn say(a: &AppWindow, text: String, parent: i64) {
        let g = a.global::<Wl>();
        if g.get_sending() {
            return;
        }
        g.set_sending(true);
        let u = with(|w| w.u.clone());
        write(a, format!("/u/{u}/wall"), json!({ "text": text, "parent": parent }), move |a, ok| {
            let g = a.global::<Wl>();
            g.set_sending(false);
            if !ok {
                return;
            }
            sent(a, Some(parent > 0));
            crate::focus::back(a);
            again(a);
        });
    }
}

/// Hands the small card about a person to the screen (ui/person_tip.slint). It shows at once with what the list already knows;
/// the words, numbers and the picture at its top come from GET /u/<name>/card, which is no visit to their page.
pub mod card {
    use crate::community::hover::{read, split, Card, Kept};
    use crate::community::pics;
    use crate::{AppWindow, PcTip};
    use slint::ComponentHandle;
    use std::cell::RefCell;

    thread_local! {
        static KEPT: RefCell<Kept> = RefCell::default();
    }

    pub fn wire(a: &AppWindow) {
        let w = a.as_weak();
        a.global::<PcTip>().on_ask(move |h| {
            let Some(a) = w.upgrade() else { return };
            let have = KEPT.with(|k| k.borrow().get(&h));
            show(&a, &h, have.clone().flatten());
            if have.is_some() || h.is_empty() || !h.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                return;
            }
            let who = h.to_string();
            crate::lib_net::call_ui(&a, "GET", &format!("/u/{h}/card"), String::new(), None, move |a, r| {
                // without an answer the card stays as it is and is asked for again the next time
                if let Ok(v) = r {
                    let c = read(&v);
                    KEPT.with(|k| k.borrow_mut().put(&who, c.clone()));
                    show(a, &who, c);
                }
            });
        });
    }

    fn show(a: &AppWindow, h: &str, c: Option<Card>) {
        let g = a.global::<PcTip>();
        if g.get_by().h != h {
            return;
        }
        let by = g.get_by();
        let known = c.is_some();
        let c = c.unwrap_or_default();
        let col = |s: &str, d| crate::community::draw::col(s).unwrap_or(d);
        g.set_a(col(&c.a, by.col));
        g.set_b(col(&c.b, slint::Color::from_rgb_u8(0x1e, 0x1e, 0x23)));
        g.set_top_pic(if c.top.is_empty() { -1 } else { pics::at(&c.top, 480, 0.0) });
        g.set_bio(c.bio.into());
        let (n, word) = c.fans.map(|n| split(n, "{} follower", "{} followers")).unwrap_or_default();
        g.set_fans_n(n.into());
        g.set_fans(word.into());
        let (n, word) = c.clips.map(|n| split(n, "{} public clip", "{} public clips")).unwrap_or_default();
        g.set_clips_n(n.into());
        g.set_clips(word.into());
        g.set_known(known);
    }
}

/// The moderation window (ui/mod_box.slint) for people on Echo's team: asks the server what they may do about something, shows its
/// forms and sends the answer. Which lines there are and who may use them is decided there; here nothing is allowed or refused.
pub mod team {
    use crate::community::moderate::{answer, menu, parse, At, Field, Item, Kind, Press};
    use crate::i18n::tr;
    use crate::{AppWindow, Md, MdField, MdItem};
    use serde_json::json;
    use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
    use std::cell::RefCell;

    #[derive(Default)]
    struct Now {
        /// one more with every opening: an answer about the thing before is dropped
        gen: u64,
        about: Option<(At, String)>,
        items: Vec<Item>,
        /// the open form's line, and its questions
        line: usize,
        fields: Vec<Field>,
    }
    thread_local! {
        static NOW: RefCell<Now> = RefCell::default();
    }
    fn with<T>(f: impl FnOnce(&mut Now) -> T) -> T {
        NOW.with(|n| f(&mut n.borrow_mut()))
    }
    fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
        ModelRc::new(VecModel::from(v))
    }

    pub fn wire(a: &AppWindow) {
        let w = a.as_weak();
        a.global::<Md>().on_act(move |what, arg| {
            if let (Some(a), Some(x)) = (w.upgrade(), parse(&what, &arg)) {
                press(&a, x);
            }
        });
    }

    /// what the server says about me: "" = not on the team, the rows and the window are gone
    pub fn role(a: &AppWindow, level: &str, reports: u64) {
        let g = a.global::<Md>();
        if g.get_on() && level.is_empty() {
            close(a);
        }
        g.set_on(!level.is_empty());
        g.set_reports(if reports > 0 { reports.to_string() } else { String::new() }.into());
    }

    fn close(a: &AppWindow) {
        with(|n| *n = Now { gen: n.gen + 1, ..Default::default() });
        let g = a.global::<Md>();
        g.set_step(0);
        g.set_items(model(vec![]));
        g.set_fields(model(vec![]));
        crate::focus::back(a);
    }

    fn press(a: &AppWindow, x: Press) {
        let g = a.global::<Md>();
        match x {
            Press::Open(at, id) => open(a, at, id),
            Press::Close => close(a),
            Press::Back => {
                g.set_err("".into());
                g.set_step(1);
            }
            Press::Page => crate::open_url(&format!("{}/mod", crate::copy::home::SITE)),
            Press::Item(i) => {
                let Some(it) = with(|n| n.items.get(i).cloned()) else { return };
                if let Some(h) = it.href {
                    close(a);
                    return crate::open_url(&format!("{}{h}", crate::copy::home::SITE));
                }
                g.set_err("".into());
                with(|n| (n.line, n.fields) = (i, it.form.as_ref().map(|f| f.fields.clone()).unwrap_or_default()));
                let Some(f) = it.form else { return send(a) };
                g.set_title(f.title.into());
                g.set_text(f.text.into());
                g.set_button(f.button.into());
                g.set_red(it.danger);
                g.set_fields(model(with(|n| n.fields.iter().map(row).collect())));
                g.set_step(2);
            }
            Press::Tick(i) => change(a, i, |f, r| {
                f.on = !f.on;
                r.on = f.on;
            }),
            Press::Pick(i, m) => change(a, i, |f, r| {
                f.pick = m.min(f.options.len().saturating_sub(1));
                r.pick = f.pick as i32;
            }),
            Press::Quick(i, m) => change(a, i, |f, r| r.text = f.quick.get(m).map(SharedString::from).unwrap_or_default()),
            Press::Send => send(a),
        }
    }

    fn row(f: &Field) -> MdField {
        let kind = match f.kind { Kind::Text => 0, Kind::Check => 1, Kind::Pick if f.in_a_row() => 2, Kind::Pick => 3 };
        MdField {
            kind,
            label: f.label.clone().into(),
            hint: f.hint.clone().into(),
            most: f.most as i32,
            quick: model(f.quick.iter().map(SharedString::from).collect()),
            options: model(f.options.iter().map(|o| SharedString::from(&o.1)).collect()),
            text: f.text.clone().into(),
            on: f.on,
            pick: f.pick as i32,
        }
    }
    /// one question, in what's kept and in its row; what was typed lives in the row
    fn change(a: &AppWindow, i: usize, f: impl FnOnce(&mut Field, &mut MdField)) {
        let rows = a.global::<Md>().get_fields();
        let Some(mut r) = rows.row_data(i) else { return };
        with(|n| if let Some(x) = n.fields.get_mut(i) { f(x, &mut r) });
        rows.set_row_data(i, r);
    }

    fn open(a: &AppWindow, at: At, id: String) {
        close(a);
        let gen = with(|n| {
            n.about = Some((at, id.clone()));
            n.gen
        });
        let g = a.global::<Md>();
        g.set_err("".into());
        g.set_note("".into());
        g.set_bad(false);
        g.set_sending(false);
        g.set_loading(true);
        g.set_step(1);
        let path = format!("/mod/menu?kind={}&target={id}", at.kind());
        crate::lib_net::call_ui(a, "GET", &path, crate::copy::home::token(), None, move |a, r| {
            if with(|n| n.gen != gen) {
                return;
            }
            let g = a.global::<Md>();
            g.set_loading(false);
            let m = match r {
                Ok(v) => menu(&v),
                Err(e) => return g.set_err(tr(&e).into()),
            };
            g.set_note(m.note().into());
            g.set_bad(m.suspended);
            g.set_items(model(m.items.iter().map(|i| MdItem { label: i.label.clone().into(), icon: i.icon.clone().into(), red: i.danger, web: i.href.is_some() }).collect()));
            with(|n| n.items = m.items);
        });
    }

    fn send(a: &AppWindow) {
        let g = a.global::<Md>();
        if g.get_sending() {
            return;
        }
        let rows = g.get_fields();
        let Some((gen, (at, id), act, v)) = with(|n| {
            for (f, r) in n.fields.iter_mut().zip(rows.iter()) {
                f.text = r.text.to_string();
            }
            Some((n.gen, n.about.clone()?, n.items.get(n.line)?.id.clone(), answer(&n.fields)))
        }) else { return };
        g.set_sending(true);
        g.set_err("".into());
        let body = json!({ "kind": at.kind(), "target": id, "act": act, "v": v });
        crate::lib_net::call_ui(a, "POST", "/mod/do", crate::copy::home::token(), Some(body), move |a, r| {
            // done or not, it's about a window that may be closed by now: the page behind it is new either way
            let here = with(|n| n.gen == gen);
            if here {
                a.global::<Md>().set_sending(false);
            }
            match r {
                Ok(v) => {
                    if here {
                        close(a);
                    }
                    crate::toast(a, "Saved");
                    match at {
                        At::Clip => crate::home_inbox::clip::moderated(a, &id, v["gone"] == true || v["off"] == true),
                        At::Word => crate::home_inbox::clip::moderated(a, "", false),
                        At::Wall => super::wall::again(a),
                        At::Person => crate::lib_profile::page::moderated(a, &id),
                    }
                }
                Err(e) if here => a.global::<Md>().set_err(tr(&e).into()),
                Err(e) => crate::toast(a, tr(&e)),
            }
        });
    }
}
