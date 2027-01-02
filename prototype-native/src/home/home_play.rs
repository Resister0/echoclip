//! What Home's player does with the clip on show. A clip on this PC is loaded paused, so play starts at once. A clip
//! that's only in the cloud is left alone until play is pressed: loading it paused already downloads part of it, and
//! not everybody has free data (20 Dec 2026). Its still and bar look the same meanwhile.

#[derive(Debug, PartialEq)]
pub enum Next {
    Nothing,
    /// load the clip on show, paused
    Load,
    Close,
}

/// How it looks now. `on_pc` = the clip on show has a file here. `settled` = Home has been open a moment.
/// `open` / `inline` / `full` / `started` = the player: open, inside Home, fullscreen, started by the person.
/// `same` = it has the clip on show.
#[derive(Clone, Copy, Default)]
pub struct Now {
    pub shown: bool,
    pub on_pc: bool,
    pub settled: bool,
    pub open: bool,
    pub inline: bool,
    pub full: bool,
    pub started: bool,
    pub same: bool,
    /// Echo has been behind another window for a minute
    pub behind: bool,
    /// a trim, cuts or a highlight are set on it
    pub touched: bool,
}

pub fn next(n: Now) -> Next {
    // Left open behind a game, the paused clip kept mpv running (about 110 MB, and as much on the graphics card) and stood in the way of the
    // memory trim (24 Dec 2026). Its still looks the same, and it's loaded again when Echo comes back.
    if n.behind && !n.started && !n.touched && !n.full && (n.inline || !n.open) {
        return if n.open { Next::Close } else { Next::Nothing };
    }
    if !n.open {
        return if n.shown && n.on_pc && n.settled { Next::Load } else { Next::Nothing };
    }
    if !n.inline {
        return Next::Nothing;
    }
    // what the person started stays, also a clip that streams (13 Nov 2026: it was closed 400 ms after it opened)
    if n.shown && n.started {
        return Next::Nothing;
    }
    if n.shown && n.on_pc {
        return if n.same { Next::Nothing } else { Next::Load };
    }
    if n.full { Next::Nothing } else { Next::Close }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: Now = Now { shown: true, on_pc: true, settled: true, open: false, inline: false, full: false, started: false, same: false, behind: false, touched: false };

    #[test]
    fn a_cloud_clip_is_not_loaded_before_play() {
        assert_eq!(next(HOME), Next::Load);
        assert_eq!(next(Now { on_pc: false, ..HOME }), Next::Nothing);
        assert_eq!(next(Now { settled: false, ..HOME }), Next::Nothing);
        assert_eq!(next(Now { shown: false, ..HOME }), Next::Nothing);
    }

    #[test]
    fn paging_to_a_cloud_clip_lets_the_paused_one_go() {
        let loaded = Now { open: true, inline: true, ..HOME };
        assert_eq!(next(loaded), Next::Load);
        assert_eq!(next(Now { same: true, ..loaded }), Next::Nothing);
        assert_eq!(next(Now { on_pc: false, ..loaded }), Next::Close);
    }

    #[test]
    fn behind_a_game_the_paused_clip_goes() {
        let paused = Now { open: true, inline: true, same: true, ..HOME };
        assert_eq!(next(Now { behind: true, ..paused }), Next::Close);
        assert_eq!(next(Now { behind: true, ..HOME }), Next::Nothing);
        // what plays there stays (a second screen), so does the big player and fullscreen, and a trim somebody set without pressing play
        for kept in [Now { started: true, ..paused }, Now { touched: true, ..paused }, Now { full: true, ..paused }, Now { inline: false, ..paused }] {
            assert_eq!(next(Now { behind: true, ..kept }), Next::Nothing);
        }
    }

    #[test]
    fn what_was_started_stays() {
        let playing = Now { open: true, inline: true, started: true, same: true, ..HOME };
        for on_pc in [true, false] {
            for same in [true, false] {
                assert_eq!(next(Now { on_pc, same, ..playing }), Next::Nothing);
            }
        }
        // Home left: it's let go, but never out of fullscreen
        assert_eq!(next(Now { shown: false, ..playing }), Next::Close);
        assert_eq!(next(Now { shown: false, full: true, ..playing }), Next::Nothing);
        // the big player (opened from the library) isn't Home's
        assert_eq!(next(Now { inline: false, shown: false, ..playing }), Next::Nothing);
    }
}
