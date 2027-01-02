//! Settings > Appearance > Clips per row: how many clips fit next to each other in this window. The Library's list (ui/app.slint `grid`) works
//! it out for itself; this says it at the setting, because a bigger Echo or a smaller window shows fewer than picked (25 Dec 2026).
use slint::ComponentHandle;

/// the narrowest card, the space between two, and what of the window isn't the list (sidebar, edges, scroll bar)
const CARD: f32 = 245.0;
const GAP: f32 = 22.0;
const REST: f32 = 264.0 + 56.0 + 8.0;

/// how many fit in a window this many points wide
fn fit(wide: f32) -> i32 {
    (((wide - REST + GAP) / (CARD + GAP)).floor() as i32).max(1)
}

/// the line under the setting
pub fn hint(picked: &str) -> String {
    let wide = crate::UI.with(|u| u.borrow().as_ref().and_then(|w| w.upgrade())).map(|a| a.window().size().width as f32 / a.window().scale_factor());
    say(picked, wide.filter(|w| *w > 0.0))
}
fn say(picked: &str, wide: Option<f32>) -> String {
    let n: i32 = picked.parse().unwrap_or(4);
    if wide.is_some_and(|w| fit(w) < n) {
        // no number: this text is made when the page is, not again on every resize
        return format!("{n} clips don't fit next to each other in this window. Make it bigger, or pick a smaller size for Echo above.");
    }
    if n == 4 { "The default. Fewer fit when the window is narrow.".into() } else { format!("Up to {n} clips across. Fewer fit when the window is narrow.") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_when_fewer_fit_than_picked() {
        assert_eq!((fit(1920.0), fit(1920.0 / 1.15), fit(1440.0), fit(1060.0), fit(200.0)), (6, 5, 4, 2, 1));
        assert!(say("6", Some(1670.0)).starts_with("6 clips don't fit"));
        assert!(say("5", Some(1670.0)).starts_with("Up to 5"));
        assert!(say("4", None).starts_with("The default"), "no window yet");
    }

    /// the list has its own copy of these numbers
    #[test]
    fn the_list_counts_the_same_way() {
        let s = include_str!("../../ui/app.slint");
        for x in ["property <length> avail: self.width - 56px - 8px;", "clamp(floor((self.avail + self.gap) / (245px + self.gap)), 1, Lib.cols-max)", "root.list-view ? 8px : 22px", "width: root.width - 264px;"] {
            assert!(s.contains(x), "{x}");
        }
    }
}
