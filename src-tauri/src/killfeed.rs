//! Valorant's kill list (top right), read from a small copy of the recorded picture: which rows are your own kills. The game
//! draws a yellow line along the top and the bottom of those rows only, with a small yellow arrow at the left; a
//! teammate's kill has no line, your death has the yellow at the right end, an assist has it round the small face only.
//! Nothing is read as text, so the game's language doesn't matter. Pictures in, moments out: no Windows in here.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// Copied off the graphics card by cornerprobe.rs, twice a second, only while someone wants it
pub struct Shot {
    /// when the picture was recorded (unix seconds)
    pub t: f64,
    /// luma, then chroma, `pitch` bytes a line
    pub px: Vec<u8>,
    pub pitch: usize,
    pub w: usize,
    pub h: usize,
}

static WANT: AtomicBool = AtomicBool::new(false);
static SHOT: Mutex<Option<Shot>> = Mutex::new(None);

/// Valorant is in front: copy the corner. Off drops the last picture too.
pub fn want(on: bool) {
    WANT.store(on, Ordering::Relaxed);
    if !on {
        SHOT.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
}

pub fn wanted() -> bool {
    WANT.load(Ordering::Relaxed)
}

/// from the recorder's thread: only the newest picture is kept
pub fn put(s: Shot) {
    if wanted() {
        *SHOT.lock().unwrap_or_else(|e| e.into_inner()) = Some(s);
    }
}

/// The newest picture's own kills; None = no new picture
pub fn take() -> Option<(f64, Vec<Row>)> {
    let s = SHOT.lock().unwrap_or_else(|e| e.into_inner()).take()?;
    let (l, c) = s.px.split_at_checked(s.pitch * s.h)?;
    Some((s.t, Corner::new(l, c, s.pitch, s.w, s.h)?.own_kills()))
}

/// The corner in heights of a 1080 picture: this wide (from the right edge) and this tall (from TOP down).
pub const W: usize = 860;
pub const H: usize = 400;
pub const TOP: usize = 60;

/// one own kill's row: its top line (0..H) and how sure it is (px with both lines)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub y: usize,
    pub lines: usize,
}

/// The corner at 1080 size, whatever the recording's size is
pub struct Corner {
    l: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
}

/// Where the corner is in a `w` x `h` picture: left, top, width, height (even numbers, as NV12 needs)
pub fn place(w: usize, h: usize) -> (usize, usize, usize, usize) {
    let s = |v: usize| (v * h / 1080) & !1;
    let cw = s(W).min(w & !1);
    ((w & !1) - cw, s(TOP), cw, s(H))
}

impl Corner {
    /// From an NV12 copy of the place above: `luma` and `chroma` with `pitch` bytes a line, `cw` x `ch` px
    pub fn new(luma: &[u8], chroma: &[u8], pitch: usize, cw: usize, ch: usize) -> Option<Corner> {
        if cw < 64 || ch < 64 || luma.len() < pitch * (ch - 1) + cw || chroma.len() < pitch * (ch / 2 - 1) + cw {
            return None;
        }
        let k = ch as f32 / H as f32;
        // a picture narrower than the corner (never in a game) leaves the left part black
        let gap = W as f32 - cw as f32 / k;
        let mut c = Corner { l: vec![0; W * H], u: vec![128; W * H], v: vec![128; W * H] };
        // where each px comes from: two neighbours and how much of the second
        let from = |i: usize, off: f32, n: usize| {
            let p = ((i as f32 + 0.5 - off) * k - 0.5).max(0.0);
            let a = (p as usize).min(n - 1);
            (a, (a + 1).min(n - 1), ((p - a as f32).clamp(0.0, 1.0) * 256.0) as u32)
        };
        let xs: Vec<_> = (0..W).map(|x| from(x, gap.max(0.0), cw)).collect();
        for y in 0..H {
            let (y0, y1, fy) = from(y, 0.0, ch);
            let (r0, r1) = (&luma[y0 * pitch..], &luma[y1 * pitch..]);
            let uv = &chroma[y0 / 2 * pitch..];
            for (x, &(x0, x1, fx)) in xs.iter().enumerate() {
                if (x as f32) < gap {
                    continue;
                }
                let mix = |r: &[u8]| r[x0] as u32 * (256 - fx) + r[x1] as u32 * fx;
                let i = y * W + x;
                c.l[i] = ((mix(r0) * (256 - fy) + mix(r1) * fy) >> 16) as u8;
                c.u[i] = uv[x0 & !1];
                c.v[i] = uv[(x0 & !1) + 1];
            }
        }
        Some(c)
    }

    /// the killer's side of a row: green-blue, not grey and not red
    fn teal(&self, i: usize) -> bool {
        self.v[i] < 121 && self.u[i] > 110 && self.l[i] > 60
    }

    fn yellow(&self, i: usize) -> bool {
        self.u[i] < 106 && (105..=150).contains(&self.v[i]) && self.l[i] > 140
    }

    /// Your own kills in the list, top to bottom
    pub fn own_kills(&self) -> Vec<Row> {
        /// how much brighter the line is than the row inside it: clear at the row's left, gone at its right end, so there
        /// has to be a clear piece, a piece over the teal where it's still there, and an end where it's half as strong
        /// or less. A bright wall behind a teammate's row is as bright at both ends.
        const CLEAR: i32 = 14;
        const THERE: i32 = 6;
        /// px that have the line above AND below
        const CLEAR_RUN: usize = 35;
        const TEAL_RUN: usize = 20;
        const END: usize = 24;
        /// yellow px at the row's left end (the arrow, the face's back): 225 and up in real matches, a teammate's face 88
        const YELLOW: usize = 150;
        const RED: usize = 12;
        let mut found: Vec<Row> = vec![];
        let mut over = Vec::with_capacity(W);
        // your own name is "Me" in the list, so your rows are short, and there are never many
        for y in 2..300 {
            for tall in [32, 33, 31] {
                let (mut n, mut teal, mut left, mut sum) = (0, 0, 0, 0);
                // px of the enemy's red to the left of the last teal: your side comes first when the kill is yours
                let (mut red, mut red_first) = (0, 0);
                over.clear();
                let at = |yy: usize, x: usize| self.l[yy * W + x] as i32;
                for x in 200..W - 60 {
                    let (a, b) = ((y + 5) * W + x, (y + tall - 5) * W + x);
                    let top = at(y, x).max(at(y + 1, x)) - self.l[a] as i32;
                    let low = at(y + tall, x).max(at(y + tall - 1, x)) - self.l[b] as i32;
                    let line = top.min(low);
                    let is_teal = self.teal(a) && self.teal(b);
                    if is_teal {
                        over.push(line);
                        red_first = red;
                    }
                    red += (n > 0 && self.v[a] > 165 && self.v[b] > 165) as usize;
                    if line < THERE {
                        continue;
                    }
                    if line >= CLEAR {
                        if n == 0 {
                            left = x;
                        }
                        n += 1;
                        sum += line;
                    }
                    teal += is_teal as usize;
                }
                if n < CLEAR_RUN || teal < TEAL_RUN || red_first > 12 {
                    continue;
                }
                let end = &over[over.len().saturating_sub(END)..];
                if end.iter().sum::<i32>() * 2 * n as i32 > sum * end.len() as i32 {
                    continue;
                }
                // the enemy's side, red through the whole height of the row
                let red = |x: &usize| [5, 10, 15, 20, tall - 5].iter().all(|k| self.v[(y + k) * W + x] > 155);
                if (560..W - 22).filter(red).count() < RED {
                    continue;
                }
                let end = left.saturating_sub(120)..left + 40;
                let yellow = (y..=y + tall).map(|yy| end.clone().filter(|x| self.yellow(yy * W + x)).count()).sum::<usize>();
                if yellow >= YELLOW {
                    found.push(Row { y, lines: n });
                }
            }
        }
        // rows are 38 px apart: closer ones are the same row again, or the weapons of two rows taken for its lines. The
        // clearest one stays
        found.sort_by_key(|r| std::cmp::Reverse(r.lines));
        let mut rows: Vec<Row> = vec![];
        for r in found {
            if rows.iter().all(|k| k.y.abs_diff(r.y) >= 30) {
                rows.push(r);
            }
        }
        rows.sort_by_key(|r| r.y);
        rows
    }
}

/// Which of the rows are new. Rows only move up and new ones come in at the bottom, so a row that was there is at the same
/// height or higher on the next look.
#[derive(Default)]
pub struct Feed {
    rows: Vec<Seen>,
    /// how long the last rows were there, seconds
    lives: Vec<f64>,
    /// when the list was looked at last
    looked: f64,
}

struct Seen {
    y: usize,
    first: f64,
    last: f64,
    told: bool,
}

/// a row covered for a moment (a flash, a bright wall behind it) is still the same one
const HOLD: f64 = 3.0;

impl Feed {
    /// The game shows every row equally long. How long is learned from the rows themselves (the middle one, so a covered or a
    /// doubled one doesn't count), after five of them.
    fn life(&self) -> Option<f64> {
        let mut v = self.lives.clone();
        v.sort_by(f64::total_cmp);
        (v.len() >= 5).then(|| v[v.len() / 2])
    }
    /// The list at `t` (seconds) -> when each new kill came in. A kill counts from its second look on, with the time of
    /// the first.
    pub fn look(&mut self, t: f64, now: &[Row]) -> Vec<f64> {
        let life = self.life();
        let lives = &mut self.lives;
        self.rows.retain(|r| {
            // missing on the last look with its time up: gone. A new kill in the same place within HOLD was taken for it
            let up = life.is_some_and(|l| r.last < self.looked && r.last - r.first >= l - 0.75);
            let stay = t - r.last <= HOLD && !up;
            if !stay && r.told {
                lives.push(r.last - r.first);
            }
            stay
        });
        if self.lives.len() > 15 {
            self.lives.remove(0);
        }
        self.looked = t;
        // the oldest row's time is up and there are fewer rows than before: it's the one that left, and the others moved up. The
        // next one was taken for it, and came back as a new kill after being covered for a moment
        while self.rows.len() > now.len() && !now.is_empty() && life.is_some_and(|l| t - self.rows[0].first >= l + 0.25) {
            let r = self.rows.remove(0);
            if r.told {
                self.lives.push(r.last - r.first);
            }
        }
        let mut new = vec![];
        let mut from = 0;
        for r in now {
            // the rows keep their order, so the search goes on behind the last match
            match self.rows[from..].iter().position(|o| r.y <= o.y + 4) {
                Some(i) => {
                    let o = &mut self.rows[from + i];
                    (o.y, o.last) = (r.y, t);
                    if !o.told {
                        o.told = true;
                        new.push(o.first);
                    }
                    from += i + 1;
                }
                None => {
                    self.rows.push(Seen { y: r.y, first: t, last: t, told: false });
                    from = self.rows.len();
                }
            }
        }
        // one look only = not a row
        self.rows.retain(|r| r.told || r.last == t);
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a row as the game draws it, in RGB, at 1080 size: own = your kill, `red` = the enemy's side is the killer's
    struct Pic {
        px: Vec<[u8; 3]>,
    }

    const TEAL: [u8; 3] = [95, 165, 145];
    const RED: [u8; 3] = [235, 93, 90];
    const YELLOW: [u8; 3] = [225, 238, 138];

    impl Pic {
        fn new(back: [u8; 3]) -> Pic {
            Pic { px: vec![back; W * H] }
        }
        fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, c: [u8; 3]) {
            for yy in y..y + h {
                self.px[yy * W + x..yy * W + x + w].fill(c);
            }
        }
        fn row(&mut self, y: usize, own: bool, killer: [u8; 3], victim: [u8; 3]) {
            let (l, m, r) = (W - 363, W - 163, W - 21);
            self.fill(l, y, m - l, 34, killer);
            self.fill(m, y, r - m, 34, victim);
            // faces, a weapon and a name
            self.fill(l + 4, y + 2, 50, 30, [150, 110, 160]);
            self.fill(r - 56, y, 56, 34, [120, 90, 80]);
            self.fill(l + 70, y + 13, 30, 9, [250, 250, 250]);
            self.fill(l + 112, y + 10, 46, 14, [250, 250, 250]);
            if own {
                self.fill(l - 10, y + 10, 10, 14, YELLOW);
                self.fill(l, y, 4, 34, YELLOW);
                for x in 0..m - l {
                    // full at the left, gone where the other side starts
                    let k = 1.0 - x as f32 / (m - l) as f32;
                    let c = std::array::from_fn(|i| (killer[i] as f32 + k * (YELLOW[i] as f32 - killer[i] as f32)) as u8);
                    self.fill(l + x, y, 1, 2, c);
                    self.fill(l + x, y + 32, 1, 2, c);
                }
            }
        }
        /// as the recorder has it: NV12 at `h` lines
        fn nv12(&self, h: usize) -> Corner {
            let (_, _, cw, ch) = place(h * 16 / 9, h);
            let k = ch as f32 / H as f32;
            let at = |x: usize, y: usize| self.px[((y as f32 / k) as usize).min(H - 1) * W + ((x as f32 / k) as usize).min(W - 1)].map(|v| v as f32);
            let y709 = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            let pitch = cw + 32;
            let (mut l, mut uv) = (vec![0u8; pitch * ch], vec![128u8; pitch * ch / 2]);
            for y in 0..ch {
                for x in 0..cw {
                    let c = at(x, y);
                    l[y * pitch + x] = (16.0 + 0.859 * y709(c)) as u8;
                    if x % 2 == 0 && y % 2 == 0 {
                        uv[y / 2 * pitch + x] = (128.0 + 0.878 * (c[2] - y709(c)) / 1.8556) as u8;
                        uv[y / 2 * pitch + x + 1] = (128.0 + 0.878 * (c[0] - y709(c)) / 1.5748) as u8;
                    }
                }
            }
            Corner::new(&l, &uv, pitch, cw, ch).unwrap()
        }
        fn ys(&self, h: usize) -> Vec<usize> {
            self.nv12(h).own_kills().iter().map(|r| r.y).collect()
        }
    }

    #[test]
    fn only_your_own_kills_count() {
        for back in [[60, 68, 70], [150, 60, 40], [25, 20, 50], [215, 220, 225], [120, 150, 90]] {
            let mut p = Pic::new(back);
            p.row(36, false, TEAL, RED); // a teammate's kill
            p.row(75, true, TEAL, RED); // yours
            p.row(113, true, RED, TEAL); // your death
            p.row(152, false, RED, TEAL); // a teammate's death
            p.row(190, false, TEAL, RED); // a teammate whose face is mostly yellow
            p.fill(W - 359, 192, 50, 30, YELLOW);
            for h in [720, 1080, 1440, 2160] {
                let y = p.ys(h);
                assert!(y.len() == 1 && y[0].abs_diff(75) <= 2, "{back:?} at {h}: {y:?}");
            }
        }
    }

    #[test]
    fn several_at_once_and_none() {
        let mut p = Pic::new([60, 68, 70]);
        assert_eq!(p.ys(1080), Vec::<usize>::new());
        p.row(36, true, TEAL, RED);
        p.row(75, true, TEAL, RED);
        p.row(113, false, TEAL, RED);
        p.row(152, true, TEAL, RED);
        let y = p.ys(1080);
        assert!(y.len() == 3 && [36, 75, 152].iter().zip(&y).all(|(a, b): (&usize, &usize)| a.abs_diff(*b) <= 2), "{y:?} {:?}", p.nv12(1080).own_kills());
        // a graph's box over a teal wall, with something yellow beside it: two lines, but no enemy
        let mut p = Pic::new([95, 150, 110]);
        p.fill(400, 90, 240, 2, [250, 250, 250]);
        p.fill(400, 122, 240, 2, [250, 250, 250]);
        p.fill(380, 92, 18, 30, YELLOW);
        assert!(p.ys(1080).is_empty());
        // a yellow wall or a teal one is no row
        assert!(Pic::new(YELLOW).ys(1080).is_empty() && Pic::new(TEAL).ys(1080).is_empty());
    }

    /// what a real match showed every 1.5 s: rows come in, move up while others leave, and go
    #[test]
    fn each_kill_is_told_once() {
        let mut f = Feed::default();
        let r = |ys: &[usize]| ys.iter().map(|y| Row { y: *y, lines: 80 }).collect::<Vec<_>>();
        let looks: [(f64, &[usize], &[f64]); 14] = [
            (0.0, &[75], &[]),
            (0.5, &[75], &[0.0]),
            (2.0, &[36], &[]),
            // a second one under it
            (3.0, &[36, 74], &[]),
            (3.5, &[36, 74], &[3.0]),
            // the first leaves, the second moves up
            (5.0, &[36], &[]),
            // covered for two looks, still the same
            (5.5, &[], &[]),
            (7.0, &[36], &[]),
            // gone; a new one in the same place later is a new kill
            (11.0, &[36], &[]),
            (11.5, &[36], &[11.0]),
            // seen on one look only: nothing
            (12.0, &[36, 152], &[]),
            (12.5, &[36], &[]),
            // two at the same moment
            (13.0, &[36, 75, 113], &[]),
            (13.5, &[36, 75, 113], &[13.0, 13.0]),
        ];
        for (t, ys, want) in looks {
            assert_eq!(f.look(t, &r(ys)), want, "at {t}");
        }
    }

    /// The first row leaves, the second moves up and is covered for a moment: still two kills, also once it's known how long rows stay
    #[test]
    fn a_row_that_moved_up_is_not_a_new_kill() {
        let mut f = Feed { lives: vec![6.5; 6], ..Default::default() };
        let r = |ys: &[usize]| ys.iter().map(|y| Row { y: *y, lines: 80 }).collect::<Vec<_>>();
        let mut kills = vec![];
        for i in 0..24 {
            let t = i as f64 * 0.5;
            let ys: &[usize] = match t {
                t if t < 5.0 => &[36],
                t if t < 7.0 => &[36, 74],
                10.0 => &[],
                t if t < 11.5 => &[36],
                _ => &[],
            };
            kills.extend(f.look(t, &r(ys)));
        }
        assert_eq!(kills, [0.0, 5.0]);
    }

    /// Kills in the same place one after the other: once it's known how long a row stays, the next one isn't taken for the old
    #[test]
    fn a_kill_soon_after_the_last_row_left() {
        let mut f = Feed::default();
        let row = [Row { y: 36, lines: 80 }];
        let mut kills = 0;
        // a row stays 5 s; `gap` seconds later the next kill
        let mut kill = |f: &mut Feed, t: &mut f64, gap: f64| {
            let start = *t;
            while *t < start + 5.0 {
                kills += f.look(*t, &row).len();
                *t += 0.5;
            }
            while *t < start + 5.0 + gap {
                kills += f.look(*t, &[]).len();
                *t += 0.5;
            }
            kills
        };
        let mut t = 0.0;
        for n in 1..=6 {
            assert_eq!(kill(&mut f, &mut t, 6.0), n);
        }
        assert_eq!(kill(&mut f, &mut t, 1.5), 7);
        assert_eq!(kill(&mut f, &mut t, 1.0), 8, "this one was missed");
        // covered in the middle of its time: still the same one
        let c = t;
        while t < c + 5.0 {
            let there = !(c + 2.0..c + 3.5).contains(&t);
            assert_eq!(f.look(t, if there { &row } else { &[] }).len(), usize::from(t == c + 0.5), "at {}", t - c);
            t += 0.5;
        }
    }

    #[test]
    fn a_picture_is_only_kept_while_its_wanted() {
        let shot = || Shot { t: 5.0, px: vec![16; 860 * 600], pitch: 860, w: 860, h: 400 };
        put(shot());
        assert!(take().is_none());
        want(true);
        put(shot());
        assert_eq!(take(), Some((5.0, vec![])));
        assert!(take().is_none(), "each picture once");
        put(shot());
        want(false);
        assert!(take().is_none());
        want(true);
        put(Shot { px: vec![0; 10], ..shot() });
        assert!(take().is_none(), "a copy that's too short");
        want(false);
    }

    #[test]
    fn odd_pictures_dont_crash() {
        assert!(Corner::new(&[], &[], 0, 0, 0).is_none());
        assert!(Corner::new(&[0; 100], &[0; 50], 640, 640, 400).is_none());
        assert_eq!(place(1920, 1080), (1060, 60, 860, 400));
        let (x, y, w, h) = place(1281, 721);
        assert!(x % 2 == 0 && y % 2 == 0 && w % 2 == 0 && h % 2 == 0 && x + w <= 1281);
        // a tall phone-like recording: the corner is wider than the picture
        let (_, _, w, h) = place(608, 1080);
        assert!(Corner::new(&vec![16; w * h], &vec![128; w * h / 2], w, w, h).unwrap().own_kills().is_empty());
    }
}
