//! Keeps Echo's popup out of recordings on Windows, and looks whether that worked.
//!
//! Windows leaves a window out of every capture when it's marked (WDA_EXCLUDEFROMCAPTURE). Three things about that mark:
//! - before Windows 10 2004 (build 19041) the same mark paints the window black in the capture. There it isn't set.
//! - Windows 10 and the first Windows 11 forget it when a marked window is hidden and shown again: from then on the window is a solid black
//!   shape in the capture, although Windows still says it's marked. Echo's popup is hidden and shown for every message, so clips had a black
//!   box in the corner (24 Dec 2026, players' clips; the same in Electron's issue 29085 and others). Setting the same mark again
//!   does nothing; taken off and set again while the window is on screen it counts anew. Electron saw the fault up to build 22000, and
//!   22621 and newer without it, so only the older ones get this by themselves.
//! - newer ones get it as soon as Echo has seen a black popup in its own picture (`look`): while the popup is up, five small spots inside
//!   the card are all exactly 0,0,0 and its surroundings aren't, twice in a row, and the same spots aren't black once it's gone. A dark scene or
//!   the bars beside a 4:3 game are black around the card too, which says nothing (STANDARDS K7).

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

/// the server's switch (off:popup_mark): marked once when the window is made, as before, and nothing is looked at
pub static OFF: AtomicBool = AtomicBool::new(false);
/// a black popup was seen in the recording
static BLACK: AtomicBool = AtomicBool::new(false);
/// how often the popup was shown
static SHOWN: AtomicU32 = AtomicU32::new(0);
/// where the card is on the main monitor (left, top, right, bottom) while it's up
static CARD: Mutex<Option<[i32; 4]>> = Mutex::new(None);

/// Does a window's mark leave it out here? `build` 0 = not known
pub fn marks(build: u32) -> bool {
    build == 0 || build >= 19041
}

/// Does it have to be set anew each time the window is shown?
pub fn each_show(build: u32) -> bool {
    !OFF.load(Ordering::Relaxed) && marks(build) && (build < 22621 || BLACK.load(Ordering::Relaxed))
}

/// The popup is up at this place, or gone (None)
pub fn up(card: Option<[i32; 4]>) {
    let mut now = CARD.lock().unwrap_or_else(|e| e.into_inner());
    if card.is_some() && now.is_none() { SHOWN.fetch_add(1, Ordering::Relaxed); } // its place comes again when it has slid in
    *now = card;
}

/// Five spots inside the card and four around it, as the top left corners of 4x4 pixels. None = not wholly inside the picture
#[cfg_attr(not(windows), allow(dead_code))]
fn spots(card: [i32; 4], w: i32, h: i32) -> Option<[(i32, i32); 9]> {
    let [l, t, r, b] = card;
    let (dx, dy) = ((r - l) / 6, (b - t) / 4);
    let (mx, my) = ((l + r) / 2, (t + b) / 2);
    let all = [(mx, my), (l + dx, t + dy), (r - dx, t + dy), (l + dx, b - dy), (r - dx, b - dy), (l - 14, my), (mx, t - 12), (mx, b + 8), (r + 10, my)];
    (dx > 4 && dy > 4 && all.iter().all(|(x, y)| *x >= 0 && *y >= 0 && x + 4 <= w && y + 4 <= h)).then_some(all)
}

/// What the looks say, one after the other
#[derive(Default)]
#[cfg_attr(not(windows), allow(dead_code))]
struct Verdict {
    black: u32,
    fine: u32,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Verdict {
    /// `spots`: which of the nine are exactly black. `up` = the popup is on screen. Some(true) = it's black in the recording,
    /// Some(false) = it isn't.
    fn see(&mut self, spots: [bool; 9], up: bool) -> Option<bool> {
        let (inside, around) = spots.split_at(5);
        if around.iter().any(|b| *b) { // a dark scene
            if up { *self = Verdict::default(); }
            return None;
        }
        if !up {
            let proof = self.black >= 2 && inside.iter().all(|b| !b);
            *self = Verdict::default();
            return proof.then_some(true);
        }
        if inside.iter().all(|b| *b) {
            (self.black, self.fine) = (self.black + 1, 0);
        } else {
            (self.black, self.fine) = (0, self.fine + 1);
        }
        (self.fine >= 2).then_some(false)
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn seen(black: bool, build: u32) {
    static TOLD: AtomicU32 = AtomicU32::new(0);
    let renewed = each_show(build);
    let now = 1 + black as u32 * 2 + renewed as u32;
    if TOLD.swap(now, Ordering::Relaxed) != now {
        crate::recorder::log_later(&format!("popup: {} (Windows build {build}, shown {} time(s), mark set anew each time: {})",
            if black { "a BLACK box in the recording" } else { "not in the recording as a black box" }, SHOWN.load(Ordering::Relaxed), if renewed { "yes" } else { "no" }));
    }
    if black { BLACK.store(true, Ordering::Relaxed); }
}

#[cfg(windows)]
pub use card::look;

#[cfg(windows)]
mod card {
    use super::*;
    use std::cell::RefCell;
    use std::time::{Duration, Instant};
    use windows::core::Interface;
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dxgi::Common::*;

    struct Look {
        tex: ID3D11Texture2D,
        /// the graphics device it belongs to
        device: usize,
        /// width and height of the picture the spots were laid out for
        full: (u32, u32),
        since: Instant,
        card: [i32; 4],
        spots: [(i32, i32); 9],
        size: usize,
        /// a copy waits to be read; was the popup up then?
        copied: Option<bool>,
        next: Instant,
        gone: Option<Instant>,
        v: Verdict,
    }
    /// a popup is up for 5 s at most
    const LONGEST: Duration = Duration::from_secs(30);
    thread_local! { static LOOK: RefCell<Option<Look>> = const { RefCell::new(None) }; }

    /// The capture calls this for every picture. Without a popup it is one look at a value.
    pub fn look(device: &ID3D11Device, ctx: &ID3D11DeviceContext, frame: &ID3D11Texture2D) {
        let card = *CARD.lock().unwrap_or_else(|e| e.into_inner());
        LOOK.with(|l| {
            let mut l = l.borrow_mut();
            if card.is_none() && l.is_none() || OFF.load(Ordering::Relaxed) { return; }
            let id = device.as_raw() as usize;
            let mut d = D3D11_TEXTURE2D_DESC::default();
            // SAFETY: fills the description of a texture the capture keeps.
            unsafe { frame.GetDesc(&mut d) };
            // a game that changes the screen's resolution while the popup is up brings a smaller picture: the old spots would lie outside it
            if l.as_ref().is_none_or(|k| k.device != id || k.full != (d.Width, d.Height) || card.is_some_and(|c| c != k.card)) {
                *l = card.and_then(|c| Look::new(device, id, &d, c));
            }
            let Some(k) = l.as_mut() else { return };
            if k.since.elapsed() > LONGEST { up(None); } // no popup stays that long: its window went without a word
            if k.step(ctx, frame, card.is_some()) { *l = None; }
        });
    }

    #[cfg(test)]
    pub fn looking() -> bool { LOOK.with(|l| l.borrow().is_some()) }

    impl Look {
        fn new(device: &ID3D11Device, id: usize, d: &D3D11_TEXTURE2D_DESC, card: [i32; 4]) -> Option<Look> {
            let size = match d.Format {
                DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM => 4,
                DXGI_FORMAT_R16G16B16A16_FLOAT => 8,
                _ => return None,
            };
            let main = crate::winutil::main_monitor_size();
            // another monitor, or only the game's window: the card isn't in there
            if main != (d.Width as i32, d.Height as i32) { return None; }
            let spots = spots(card, main.0, main.1)?;
            let td = D3D11_TEXTURE2D_DESC { Width: 36, Height: 4, MipLevels: 1, ArraySize: 1, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, Format: d.Format };
            let mut t = None;
            // SAFETY: `td` describes a plain staging texture and lives through the call; `t` is checked.
            unsafe { device.CreateTexture2D(&td, None, Some(&mut t)) }.ok()?;
            // the card needs a moment to come up
            Some(Look { tex: t?, device: id, full: (d.Width, d.Height), since: Instant::now(), card, spots, size, copied: None, next: Instant::now() + Duration::from_millis(400), gone: None, v: Verdict::default() })
        }

        /// true = done with this popup
        fn step(&mut self, ctx: &ID3D11DeviceContext, frame: &ID3D11Texture2D, up: bool) -> bool {
            let now = Instant::now();
            if !up && self.gone.is_none() {
                // what was copied before says nothing about now
                (self.gone, self.copied, self.next) = (Some(now), None, now + Duration::from_millis(400));
            }
            if self.gone.is_some_and(|g| now - g > Duration::from_secs(2)) { return true; }
            if now < self.next { return false; }
            self.next = now + Duration::from_millis(300);
            if let Some(was_up) = self.copied.take() {
                match self.read(ctx).and_then(|b| self.v.see(b, was_up)) {
                    Some(black) => { seen(black, crate::winutil::windows_build()); return black || !up; }
                    None if !was_up => return true,
                    None => {}
                }
            }
            for (i, (x, y)) in self.spots.iter().enumerate() {
                let b = D3D11_BOX { left: *x as u32, top: *y as u32, front: 0, right: *x as u32 + 4, bottom: *y as u32 + 4, back: 1 };
                // SAFETY: both textures are of this device, and `spots` lie inside the frame (`device` and `full` are compared for each picture).
                unsafe { ctx.CopySubresourceRegion(&self.tex, 0, i as u32 * 4, 0, 0, frame, 0, Some(&b)) };
            }
            self.copied = Some(up);
            false
        }

        /// which of the spots are exactly black
        fn read(&self, ctx: &ID3D11DeviceContext) -> Option<[bool; 9]> {
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            // SAFETY: our own staging texture; without waiting, a card that isn't done yet is an error and this look is left out.
            unsafe { ctx.Map(&self.tex, 0, D3D11_MAP_READ, D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32, Some(&mut m)) }.ok()?;
            let (pitch, line) = (m.RowPitch as usize, 36 * self.size);
            // SAFETY: four mapped lines of RowPitch bytes, the last one read up to its own end; copied out before Unmap.
            let px = unsafe { std::slice::from_raw_parts(m.pData as *const u8, pitch * 3 + line) }.to_vec();
            // SAFETY: mapped above, and nothing points into it anymore.
            unsafe { ctx.Unmap(&self.tex, 0) };
            let color = self.size / 4 * 3; // red, green and blue; the fourth is how see-through it is
            Some(std::array::from_fn(|i| (0..16).all(|n| {
                let at = n / 4 * pitch + (i * 4 + n % 4) * self.size;
                px[at..at + color].iter().all(|b| *b == 0)
            })))
        }
    }
}

#[cfg(all(test, windows))]
#[path = "popupmark_windows_tests.rs"]
mod windows_tests;

#[cfg(test)]
mod tests {
    use super::*;

    const DARK: bool = true;
    const B: [bool; 9] = [DARK, DARK, DARK, DARK, DARK, false, false, false, false];
    const GAME: [bool; 9] = [false; 9];

    #[test]
    fn a_black_card_is_only_believed_when_it_goes_with_the_popup() {
        let run = |looks: &[([bool; 9], bool)]| { let mut v = Verdict::default(); looks.iter().filter_map(|(s, up)| v.see(*s, *up)).last() };
        assert_eq!(run(&[(B, true), (B, true), (GAME, false)]), Some(true));
        // still black without it: the game's own black corner
        assert_eq!(run(&[(B, true), (B, true), (B, false)]), None);
        assert_eq!(run(&[(B, true), (GAME, false)]), None, "one look isn't enough");
        assert_eq!(run(&[([DARK; 9], true), ([DARK; 9], true), (GAME, false)]), None, "a dark scene");
        let mut bars = GAME;
        bars[..6].fill(DARK); // the bar beside a 4:3 game goes on to the left of the card
        assert_eq!(run(&[(bars, true), (bars, true), (GAME, false)]), None);
        assert_eq!(run(&[(GAME, true), (GAME, true)]), Some(false));
        let mut part = B;
        part[2] = false; // a card with something in it
        assert_eq!(run(&[(part, true), (part, true), (GAME, false)]), Some(false));
    }

    #[test]
    fn which_windows_gets_what() {
        assert!(!marks(18363) && marks(19041) && marks(26100) && marks(0));
        assert!(!each_show(18363), "black by itself there");
        assert!([19044, 19045, 22000].iter().all(|b| each_show(*b)));
        assert!(!each_show(22631) && !each_show(26200), "works there, so nothing changes");
        seen(true, 22631);
        assert!(each_show(22631), "until a black one was seen");
        BLACK.store(false, Ordering::Relaxed);
    }

    #[test]
    fn the_spots_lie_inside_and_around_the_card() {
        let c = [1000, 34, 1330, 92]; // a 1366 px wide screen
        let s = spots(c, 1366, 768).unwrap();
        let inside = |(x, y): &(i32, i32)| *x >= c[0] && x + 4 <= c[2] && *y >= c[1] && y + 4 <= c[3];
        assert!(s[..5].iter().all(inside) && !s[5..].iter().any(inside));
        assert!(s[5..].iter().all(|(x, y)| x + 4 <= c[0] || *x >= c[2] || y + 4 <= c[1] || *y >= c[3]), "{s:?}");
        assert_eq!(spots(c, 1280, 720), None);
    }
}
