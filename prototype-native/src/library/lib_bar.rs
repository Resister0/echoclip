//! The clips list's scrollbar (ui/listbar.slint): how high the rows above a place really are. A day band is 70 px, a card
//! row as high as its cards plus the gap, except the last one of a day. (The same sums as the rows' height in app.slint.)
use crate::GridRow;

const BAND: f32 = 70.0;

pub fn high(r: &GridRow, card: f32, gap: f32) -> f32 {
    if !r.header.is_empty() { BAND } else if r.last { card } else { card + gap }
}

/// the height of the first `n` rows
pub fn top(rows: impl Iterator<Item = GridRow>, n: usize, card: f32, gap: f32) -> f32 {
    rows.take(n).map(|r| high(&r, card, gap)).sum()
}

/// the row that is `p` px down
pub fn row_at(rows: impl Iterator<Item = GridRow>, p: f32, card: f32, gap: f32) -> usize {
    let (mut y, mut k) = (0.0, 0);
    for r in rows {
        y += high(&r, card, gap);
        if y > p { return k; }
        k += 1;
    }
    k.saturating_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<GridRow> {
        // two days: a band and two card rows, a band and one
        [("Today", false), ("", false), ("", true), ("Yesterday", false), ("", true)].iter().map(|(h, last)| GridRow { header: (*h).into(), last: *last, ..Default::default() }).collect()
    }

    #[test]
    fn the_bar_counts_real_heights() {
        let t = |n| top(rows().into_iter(), n, 240.0, 22.0);
        assert_eq!([t(0), t(1), t(2), t(3), t(4), t(5), t(9)], [0.0, 70.0, 332.0, 572.0, 642.0, 882.0, 882.0]);
    }

    #[test]
    fn a_place_finds_its_row_and_back() {
        for (p, k) in [(0.0, 0), (69.0, 0), (70.0, 1), (331.0, 1), (572.0, 3), (700.0, 4), (99999.0, 4)] {
            assert_eq!(row_at(rows().into_iter(), p, 240.0, 22.0), k, "{p}");
        }
        assert_eq!(row_at(std::iter::empty(), 5.0, 240.0, 22.0), 0);
    }
}
