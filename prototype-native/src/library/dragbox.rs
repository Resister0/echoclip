//! Dragging over an empty spot of the clips list pulls up a box, and every clip it touches is picked (ui/dragbox.slint draws it).
//! What was picked before stays: the box only adds, and gives back what it added when it gets smaller again.
use std::collections::HashSet;

/// one row of the list: how high it is with the gap under it, its first clip, how many, and how many "Saving clip…" cards stand before them
#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub high: f32,
    pub first: usize,
    pub n: usize,
    pub saving: usize,
}

/// a card's width and height, and the gap between two
#[derive(Clone, Copy)]
pub struct Card {
    pub w: f32,
    pub h: f32,
    pub gap: f32,
}

/// The clips (their place in the list) a box from `a` to `b` touches. Both count from the top left of the first row, however far it is scrolled
pub fn touched(rows: impl Iterator<Item = Row>, a: (f32, f32), b: (f32, f32), c: Card) -> Vec<usize> {
    let (left, right) = (a.0.min(b.0), a.0.max(b.0));
    let (top, bottom) = (a.1.min(b.1), a.1.max(b.1));
    let (mut y, mut out) = (0.0, vec![]);
    for r in rows {
        if y > bottom {
            break;
        }
        if y + c.h >= top {
            out.extend((0..r.n).filter(|k| {
                let x = (r.saving + k) as f32 * (c.w + c.gap);
                x <= right && x + c.w >= left
            }).map(|k| r.first + k));
        }
        y += r.high;
    }
    out
}

/// the clips the box that is being pulled has picked
#[derive(Default)]
pub struct Pulled(HashSet<usize>);

impl Pulled {
    /// the box touches these now: what is picked (`true`) or let go (`false`) for it; `picked` is changed the same way
    pub fn now(&mut self, touched: &HashSet<usize>, picked: &mut HashSet<usize>) -> Vec<(usize, bool)> {
        let off: Vec<usize> = self.0.difference(touched).copied().collect();
        let on: Vec<usize> = touched.iter().filter(|i| !picked.contains(i)).copied().collect();
        for i in &off {
            self.0.remove(i);
            picked.remove(i);
        }
        for i in &on {
            self.0.insert(*i);
            picked.insert(*i);
        }
        off.into_iter().map(|i| (i, false)).chain(on.into_iter().map(|i| (i, true))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: Card = Card { w: 100.0, h: 80.0, gap: 20.0 };

    /// a day with a row of three and one of two, then a day whose row starts with a clip being saved
    fn rows() -> impl Iterator<Item = Row> {
        let band = Row { high: 70.0, first: 0, n: 0, saving: 0 };
        [band, Row { high: 100.0, first: 0, n: 3, saving: 0 }, Row { high: 80.0, first: 3, n: 2, saving: 0 }, band, Row { high: 80.0, first: 5, n: 2, saving: 1 }].into_iter()
    }

    #[test]
    fn a_box_picks_the_cards_it_touches_from_any_corner() {
        // the second and third card of the first row, a corner of each is enough
        assert_eq!(touched(rows(), (210.0, 60.0), (250.0, 75.0), C), [1, 2]);
        assert_eq!(touched(rows(), (250.0, 75.0), (210.0, 60.0), C), [1, 2]);
        // down over both rows, only the first column
        assert_eq!(touched(rows(), (-10.0, 100.0), (30.0, 200.0), C), [0, 3]);
        // in the gap between two cards, on a day's band and under the last row there is nothing
        assert!(touched(rows(), (105.0, 80.0), (115.0, 140.0), C).is_empty());
        assert!(touched(rows(), (0.0, 5.0), (300.0, 60.0), C).is_empty());
        assert!(touched(rows(), (0.0, 420.0), (300.0, 900.0), C).is_empty());
        // everything
        assert_eq!(touched(rows(), (-20.0, 0.0), (900.0, 900.0), C), [0, 1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn a_clip_being_saved_takes_a_place_but_is_not_picked() {
        assert!(touched(rows(), (0.0, 330.0), (90.0, 390.0), C).is_empty());
        assert_eq!(touched(rows(), (0.0, 330.0), (130.0, 390.0), C), [5]);
    }

    #[test]
    fn a_smaller_box_gives_back_its_own_and_keeps_what_was_picked_before() {
        let set = |v: &[usize]| v.iter().copied().collect::<HashSet<_>>();
        let (mut picked, mut p) = (set(&[1, 9]), Pulled::default());
        let mut did = p.now(&set(&[0, 1, 2]), &mut picked);
        did.sort();
        assert_eq!((did, &picked), (vec![(0, true), (2, true)], &set(&[0, 1, 2, 9])));
        // the same box again changes nothing
        assert!(p.now(&set(&[0, 1, 2]), &mut picked).is_empty());
        assert_eq!(p.now(&set(&[0]), &mut picked), [(2, false)]);
        assert_eq!(picked, set(&[0, 1, 9]));
        p.now(&set(&[]), &mut picked);
        assert_eq!(picked, set(&[1, 9]));
    }
}
