//! The pictures of the Community pages and its sidebar: each has a place that stays, is fetched when it comes near the window and
//! let go when it leaves, at most four at a time. The files are kept while Community is open, so going back to a page asks nothing.
use super::sheets;
use crate::page_acts::{decode, Px};
use crate::CoPic;
use slint::{Color, Model, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

const AT_ONCE: usize = 4;
/// what the fetched files may take together
const KEEP: usize = 12_000_000;
/// faces and game icons stay once they're here: many cards show the same one
const SMALL: u32 = 96;

struct Slot {
    path: String,
    /// not the icon itself but what sheets.rs draws from it
    sheet: bool,
    most: u32,
    blur: f32,
    /// it stands behind a page: how high the box is there (backdrop.rs), 0 = it doesn't
    high: u32,
    wanted: bool,
    busy: bool,
    tries: u8,
    /// asked for by a page before this one: it waits until this page has its own
    old: bool,
}

#[derive(Default)]
struct Store {
    slots: Vec<Slot>,
    place: HashMap<(String, u32, bool), i32>,
    model: Rc<VecModel<CoPic>>,
    files: HashMap<String, Arc<Vec<u8>>>,
    busy: usize,
    /// the window is hidden: nothing is fetched
    resting: bool,
    scale: f32,
}

thread_local! {
    static STORE: RefCell<Store> = RefCell::default();
}
fn with<T>(f: impl FnOnce(&mut Store) -> T) -> T {
    STORE.with(|s| f(&mut s.borrow_mut()))
}

/// the places the screens read, by number
pub fn places() -> Rc<VecModel<CoPic>> {
    with(|s| s.model.clone())
}
/// how many real pixels a point of the window has (1 to 2)
pub fn scale(sf: f32) {
    with(|s| s.scale = sf.clamp(1.0, 2.0));
}

/// the place of the picture at this path (-1 = none), made when it's new. Only paths on Echo's own server are taken.
pub fn at(path: &str, most: u32, blur: f32) -> i32 {
    if crate::pagelook::path(&path.into()).is_none() {
        return -1;
    }
    place(path, false, most, blur, 0)
}
/// the place of a clip's picture that stands behind a page, soft, in a box `high` px high
pub fn back(path: &str, high: u32) -> i32 {
    if crate::pagelook::path(&path.into()).is_none() {
        return -1;
    }
    place(path, false, 480, 26.0, high)
}
/// the place of what stands behind a game's name: the print on its card, or the light behind its `page`. A game without an icon
/// has them too, in grey.
pub fn sheet(icon: &str, page: bool) -> i32 {
    let icon = if crate::pagelook::path(&icon.into()).is_none() { "" } else { icon };
    place(icon, true, if page { sheets::LIGHT.0 } else { sheets::PRINT.0 as u32 }, 0.0, if page { 420 } else { 0 })
}
fn place(path: &str, sheet: bool, most: u32, blur: f32, high: u32) -> i32 {
    with(|s| {
        let key = (format!("{path}{}{}", if sheet { "#" } else { "" }, if high > 0 { format!("|{high}") } else { String::new() }), most, blur > 0.0);
        if let Some(i) = s.place.get(&key) {
            return *i;
        }
        let i = s.slots.len() as i32;
        s.slots.push(Slot { path: path.into(), sheet, most, blur, high, wanted: false, busy: false, tries: 0, old: false });
        s.model.push(CoPic::default());
        s.place.insert(key, i);
        i
    })
}

/// the picture at this place came near the window, or left it
pub fn want(i: i32, on: bool) {
    with(|s| {
        let Some(x) = s.slots.get_mut(i as usize) else { return };
        if on {
            x.wanted = true;
            x.old = false;
            x.tries = 0;
        } else if x.most > SMALL {
            x.wanted = false;
            s.model.set_row_data(i as usize, CoPic::default());
        }
    });
    pump();
}

/// another page opens: the big pictures of this one go, its files stay for the way back
pub fn turn() {
    with(|s| {
        s.slots.iter_mut().for_each(|x| x.old = true);
        for (i, x) in s.slots.iter_mut().enumerate().filter(|(_, x)| x.most > SMALL && x.wanted) {
            x.wanted = false;
            s.model.set_row_data(i, CoPic::default());
        }
    });
}

/// the window was hidden for a while: everything goes, `wake` brings back what is in sight
pub fn rest() {
    with(|s| {
        s.resting = true;
        s.files.clear();
        for i in 0..s.slots.len() {
            s.model.set_row_data(i, CoPic::default());
        }
    });
}
pub fn wake() {
    if with(|s| std::mem::take(&mut s.resting)) {
        again();
    }
}
/// the server answers (again): pictures that didn't come before get another chance
pub fn again() {
    with(|s| s.slots.iter_mut().for_each(|x| x.tries = 0));
    pump();
}

/// Community was switched off: nothing of it stays in memory
pub fn drop_all() {
    with(|s| {
        s.files = HashMap::new();
        for (i, x) in s.slots.iter_mut().enumerate() {
            x.wanted = false;
            s.model.set_row_data(i, CoPic::default());
        }
    });
}

/// the file behind a path when a page here has fetched it already: a profile opened from a card has its face at once
pub fn file(path: &str) -> Option<Arc<Vec<u8>>> {
    with(|s| s.files.get(path).cloned())
}

/// fetch the next ones that are in sight and not here yet
fn pump() {
    let sf = with(|s| s.scale.max(1.0));
    loop {
        let next = with(|s| {
            if s.busy >= AT_ONCE || s.resting {
                return None;
            }
            let open = |i: &usize| {
                let x = &s.slots[*i];
                x.wanted && !x.busy && x.tries < 2 && !s.model.row_data(*i).is_some_and(|p| p.has)
            };
            // this page's first: faces stay wanted, and after a rest every one ever seen came before the open page
            let i = (0..s.slots.len()).filter(open).min_by_key(|&i| s.slots[i].old)?;
            s.busy += 1;
            let x = &mut s.slots[i];
            x.busy = true;
            Some((i, x.path.clone(), x.most, x.blur, if x.path.is_empty() { Some(Arc::default()) } else { s.files.get(&x.path).cloned() }, x.sheet, x.high))
        });
        let Some((i, path, most, blur, have, sheet, high)) = next else { return };
        let url = format!("{}{path}", crate::lib_net::ec_api());
        let size = if blur > 0.0 { most } else { (most as f32 * sf) as u32 };
        let icon = path.starts_with("/g/");
        crate::lib_net::bg(
            move || {
                let bytes = match have {
                    Some(b) => b,
                    None => Arc::new(crate::lib_net::get_bytes(&url).ok()?),
                };
                if sheet {
                    return Some((behind(sheet_px(&bytes, most, sf), high), None, bytes));
                }
                let px = decode(&bytes, size, blur)?;
                let px = if icon { without_box(px) } else { px };
                let two = if icon { light(&px) } else { None };
                Some((behind(px, high), two, bytes))
            },
            move |r| {
                let failed = with(|s| {
                    s.busy = s.busy.saturating_sub(1);
                    s.slots[i].busy = r.is_none();
                    let Some((px, two, bytes)) = r else {
                        s.slots[i].tries += 1;
                        return true;
                    };
                    if s.resting {
                        return false;
                    }
                    if s.files.values().map(|b| b.len()).sum::<usize>() > KEEP {
                        s.files.clear();
                    }
                    if !path.is_empty() {
                        s.files.insert(path, bytes);
                    }
                    if s.slots[i].wanted {
                        let (la, lb) = two.unwrap_or_default();
                        s.model.set_row_data(i, CoPic { img: px.image(), has: true, lit: two.is_some(), a: la, b: lb });
                    }
                    false
                });
                // didn't come: the second try waits a moment, the internet may be back by then
                if failed {
                    slint::Timer::single_shot(Duration::from_secs(4), move || {
                        with(|s| s.slots[i].busy = false);
                        pump();
                    });
                }
                pump();
            },
        );
    }
}

fn dots(px: &Px) -> (Vec<sheets::Dot>, usize) {
    match px {
        Px::Rgb(b) => (b.as_slice().iter().map(|p| [p.r, p.g, p.b, 255]).collect(), b.width() as usize),
        Px::Rgba(b) => (b.as_slice().iter().map(|p| [p.r, p.g, p.b, p.a]).collect(), b.width() as usize),
    }
}
fn from_dots(d: &[sheets::Dot], w: u32) -> Px {
    let mut b = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(w, d.len() as u32 / w.max(1));
    b.make_mut_slice().iter_mut().zip(d).for_each(|(p, d)| *p = slint::Rgba8Pixel::new(d[0], d[1], d[2], d[3]));
    Px::Rgba(b)
}
/// see-through towards the edges when it stands behind a page
fn behind(px: Px, high: u32) -> Px {
    if high == 0 {
        return px;
    }
    let b = match px {
        Px::Rgba(b) => b,
        Px::Rgb(b) => {
            let mut to = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(b.width(), b.height());
            to.make_mut_slice().iter_mut().zip(b.as_slice()).for_each(|(t, f)| *t = slint::Rgba8Pixel { r: f.r, g: f.g, b: f.b, a: 255 });
            to
        }
    };
    Px::Rgba(super::backdrop::fade(b, high))
}

/// a game's icon without the black box some come with
fn without_box(px: Px) -> Px {
    let (mut d, w) = dots(&px);
    if sheets::cut(&mut d, w) { from_dots(&d, w as u32) } else { px }
}
/// what sheets.rs draws from the icon in this file
fn sheet_px(file: &[u8], most: u32, sf: f32) -> Px {
    let (icon, iw) = decode(file, 64, 0.0).map(|p| dots(&without_box(p))).unwrap_or_default();
    if most == sheets::LIGHT.0 {
        return from_dots(&sheets::light(&icon, iw), most);
    }
    let (d, w) = sheets::draw(&icon, iw, sf);
    from_dots(&d, w)
}

/// a game icon's two colours, for the light on its row
fn light(px: &Px) -> Option<(Color, Color)> {
    let (w, h) = match px {
        Px::Rgb(b) => (b.width(), b.height()),
        Px::Rgba(b) => (b.width(), b.height()),
    };
    crate::navlight::of_pixels(w as usize, h as usize, |i| match px {
        Px::Rgb(b) => {
            let p = b.as_slice()[i];
            [p.r, p.g, p.b, 255]
        }
        Px::Rgba(b) => {
            let p = b.as_slice()[i];
            [p.r, p.g, p.b, p.a]
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_has_one_place_and_only_echos_own_server_gets_one() {
        let a = at("/s/ab12cd34.jpg", 480, 0.0);
        assert!(a >= 0);
        assert_eq!(a, at("/s/ab12cd34.jpg", 480, 0.0));
        assert_ne!(a, at("/s/ab12cd34.jpg", 960, 0.0), "the big one is a picture of its own");
        for bad in ["", "https://example.com/x.jpg", "//example.com/x.jpg"] {
            assert_eq!(at(bad, 480, 0.0), -1, "{bad}");
        }
        let m = sheet("/g/ab12cd34.png", false);
        assert_ne!((m, m), (sheet("/g/ab12cd34.png", true), at("/g/ab12cd34.png", 480, 0.0)), "what is drawn from an icon is no picture of it");
        assert!(sheet("", false) > m, "a game without an icon has a card too");
        assert_eq!(a, at("/s/ab12cd34.jpg", 480, 0.0), "and none of it moved the others");
    }
}
