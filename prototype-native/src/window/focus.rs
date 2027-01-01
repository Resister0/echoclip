//! 10 Nov: hand the keyboard back after a rename, overlay, dropdown or dialog closes.
//! Echo's key handlers sat on the document, so Ctrl+F / Ctrl+A / Esc / Space / Del kept working after any of those.
//! In Slint the focus stays on the hidden or destroyed item and every key is dropped until the next click.
use crate::navstep::{Place, Trail};
use crate::{AppWindow, Cc, Ch, Cm, Co, Dlg, Ecm, Ed, EdClips, Focus, Pg, Play, Po, SDrop, Shots, Su, Tour, S};
use slint::{ComponentHandle, Model};
use std::cell::RefCell;

thread_local! {
    static TRAIL: RefCell<Trail> = RefCell::default();
}

/// Home's clip was loaded without anybody asking for it: Home keeps its keys, or the Community page over it
pub fn home(a: &AppWindow) {
    // (the Storage window over it: it loads again when the small player there closes, maybe in the middle of a word typed in the search)
    if !a.global::<Ecm>().get_open() && a.global::<Co>().get_page().is_empty() {
        a.invoke_focus_library();
    }
}

/// Echo's player is "open" with the clip of the own Home, which lies hidden under a Community page
pub fn under_community(a: &AppWindow) -> bool {
    a.get_view() == "home" && !a.global::<Co>().get_page().is_empty() && a.global::<Play>().get_inline()
}

/// focus whatever is on top now: dialog, tour, editor, player, Settings, else the library / Home / Screenshots
pub fn back(a: &AppWindow) {
    if a.global::<Dlg>().get_open() {
        a.invoke_focus_dialog();
    } else if a.global::<Po>().get_step() > 0 {
        // this window takes the keys by itself when it opens; nothing behind it wakes up
    } else if a.global::<Ch>().get_open() {
        let g = a.global::<Ch>();
        g.set_take_keys(g.get_take_keys() + 1);
    } else if a.global::<Tour>().get_step() >= 0 {
        a.invoke_focus_tour();
    } else if a.global::<Su>().get_open() {
        // the setup wizard has no keys of its own (only hotkey capture, which focuses itself): don't wake the
        // library's keys behind it
    } else if a.global::<Ed>().get_open() {
        // the editor keeps the player "open" but hidden: check it first ("Leave editor?" → Cancel)
        a.invoke_focus_editor();
    } else if a.global::<Ecm>().get_open() {
        // the Storage window lies over everything below: its small player closes while somebody types in its search box, and the
        // letters must not reach the page behind (there K keeps and Delete deletes a clip)
        let e = a.global::<Ecm>();
        e.set_refocus(e.get_refocus() + 1);
    } else if a.get_player_open() && !under_community(a) {
        a.invoke_focus_player();
    } else if a.global::<Pg>().get_open() && (a.get_view() == "settings" || a.get_view() == "home" && !a.global::<Co>().get_page().is_empty()) {
        // a person's page lies over Settings, or is one of Community's: Esc, Space and the arrows are its own
        let g = a.global::<Pg>();
        g.set_take_keys(g.get_take_keys() + 1);
    } else if a.get_view() == "settings" {
        a.invoke_focus_settings();
    } else if a.get_view() == "home" && !a.global::<Co>().get_page().is_empty() {
        let g = a.global::<Co>();
        g.set_take_keys(g.get_take_keys() + 1);
    } else {
        a.invoke_focus_library();
    }
}

/// The mouse's back button on something that lies over the page: it closes like with Esc. true = there was something
fn shut(a: &AppWindow) -> bool {
    let (dlg, post, play) = (a.global::<Dlg>(), a.global::<Po>(), a.global::<Play>());
    if dlg.get_open() {
        // words that were typed stay
        if !dlg.get_input() || dlg.get_text().is_empty() && dlg.get_text2().is_empty() {
            dlg.invoke_answer("".into());
        }
    } else if a.global::<SDrop>().get_open() {
        a.global::<SDrop>().set_open(false);
    } else if a.global::<Cm>().get_open() {
        a.global::<Cm>().set_open(false);
    } else if a.global::<crate::EdShape>().get_open() {
        a.global::<crate::EdShape>().set_open(false);
        back(a);
    } else if a.global::<Ch>().get_open() || a.global::<Su>().get_pick_open() || a.global::<Tour>().get_step() >= 0 {
        // a question, or the tour: nothing to go back to
    } else if a.global::<Su>().get_open() {
        let su = a.global::<Su>();
        su.set_step((su.get_step() - 1).max(0));
        su.set_tops(su.get_tops() + 1); // the page before opens at its top
    } else if post.get_step() > 0 {
        post.invoke_act(if post.get_step() == 2 && !post.get_only_words() { "back" } else { "close" }.into(), 0);
    } else if a.global::<Shots>().get_view_open() {
        a.global::<Shots>().set_view_open(false);
        back(a);
    } else if a.global::<Ed>().get_open() {
        if a.global::<EdClips>().get_open() {
            a.global::<EdClips>().invoke_close();
        } else {
            a.global::<Ed>().invoke_act("back".into());
        }
    } else if a.global::<Ecm>().get_open() {
        a.global::<Ecm>().set_open(false);
        back(a);
    } else if play.get_full() {
        play.invoke_toggle_full();
    } else if a.global::<Cc>().get_full() {
        a.global::<Cc>().invoke_act("full".into(), "".into());
    } else if a.get_player_open() && !play.get_inline() {
        let clip = crate::cloud_live::open_clip();
        play.invoke_close();
        TRAIL.with(|t| t.borrow_mut().clip = clip);
    } else if a.global::<Pg>().get_open() && !a.global::<Pg>().get_fans_state().is_empty() {
        a.global::<Pg>().invoke_act("fans-x".into(), "".into());
    } else if a.global::<Pg>().get_open() && a.get_view() == "settings" {
        a.global::<Pg>().invoke_act("back".into(), "".into());
    } else {
        return false;
    }
    true
}

/// The mouse's back and forward buttons, like in a browser: what lies over the page closes first, then the pages that were
/// open before, in Home, Community, the library's lists, Screenshots and Settings
pub fn step(a: &AppWindow, to_last: bool) {
    if to_last && shut(a) {
        return;
    }
    let over = a.global::<Dlg>().get_open() || a.global::<Ed>().get_open() || a.global::<Su>().get_open() || a.global::<Po>().get_step() > 0 || a.global::<Ch>().get_open();
    if over || a.get_player_open() && !a.global::<Play>().get_inline() {
        return;
    }
    if !to_last {
        // the clip that back closed
        if let Some(i) = TRAIL.with(|t| t.borrow_mut().clip.take()) {
            return crate::cloud_live::play_idx(i);
        }
    }
    let Some(to) = TRAIL.with(|t| t.borrow_mut().step(to_last, |p| there(a, p))) else { return };
    go(a, to);
}

/// the page that is open now
pub fn here() -> Place {
    TRAIL.with(|t| t.borrow().here())
}

/// can this page still be opened? (a folder may be gone, Community switched off)
pub fn there(a: &AppWindow, p: &Place) -> bool {
    match p {
        Place::Page(_) => a.global::<Co>().get_on(),
        Place::Clips(f) => a.get_nav().iter().any(|n| n.id == f.as_str()),
        _ => true,
    }
}

/// opens it, as a click in the sidebar does
pub fn go(a: &AppWindow, to: Place) {
    match to {
        Place::Home => a.invoke_page("Home".into()),
        Place::Page(p) => crate::copy::home::again(a, &p),
        Place::Clips(f) => a.invoke_pick_filter(f.into()),
        Place::Shots => a.invoke_pick_filter("shots".into()),
        Place::Editor => a.invoke_page("Editor".into()),
        Place::Settings(sec) => {
            a.invoke_page("Settings".into());
            a.global::<S>().invoke_pick(sec.into());
        }
    }
    back(a);
}

/// `Focus.back()` from the .slint close paths (rename boxes, screenshot viewer, Settings dropdown, filter search)
pub fn setup(app: &AppWindow) {
    let w = app.as_weak();
    app.global::<Focus>().on_back(move || {
        if let Some(a) = w.upgrade() {
            back(&a);
        }
    });
    let w = app.as_weak();
    app.global::<Focus>().on_moved(move |view, arg| {
        TRAIL.with(|t| t.borrow_mut().moved(Place::of(&view, &arg)));
        // a Community page isn't there any more: its clip or song is silent at once, not at the next look (once a second)
        let Some(a) = w.upgrade() else { return };
        if view != "home" {
            crate::copy::home::close(&a);
        }
        if view != "editor" {
            crate::lib_cards::ed_home::away(&a);
        }
    });
}
