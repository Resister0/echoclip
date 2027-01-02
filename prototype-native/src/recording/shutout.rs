//! Echo may not write into the clips folder (Windows' ransomware protection, a folder of another account): the words for the window.
//! The recorder knows it from a write that was refused, and keeps such clips (echo_core::recorder::keptclips). Nothing is tried here, and
//! rec_core.rs draws it.

use echo_core::recorder::keptclips;

/// The status card as long as nothing could be written there: headline, second line, the whole reason. With it one popup when the
/// recorder's start found it out, before the first clip. It waits for the first setup to be closed (`setup` = it's open): the card is behind it.
pub fn card(setup: bool) -> Option<(&'static str, String, String)> {
    let why = Some(keptclips::blocked()).filter(|w| !w.is_empty())?;
    if !setup && keptclips::news() {
        crate::popup::show("Clips folder blocked", "Open Echo to see what to do", false, "");
    }
    Some(("Clips folder blocked", "Pick another folder".into(), why))
}

/// The popup's headline for a save that failed
pub fn headline(e: &str) -> &'static str {
    if keptclips::kept_at(e).is_some() { "Clip kept in another folder" } else { "Couldn't save clip" }
}

/// A clip that was kept can be looked at from the message. false = it's another error, for the usual message
pub fn note(e: &str) -> bool {
    let Some(p) = keptclips::kept_at(e) else { return false };
    crate::notes::say_act(crate::notes::Kind::Err, e.to_string(), "Show in folder", move || crate::folders::show_in_folder(&p));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_stands_as_long_as_the_folder_is_closed() {
        assert!(card(false).is_none());
        keptclips::set_blocked("why");
        assert!(card(true).is_some_and(|c| c.2 == "why"));
        keptclips::set_blocked("");
        assert!(card(false).is_none());
    }

    #[test]
    fn any_other_error_stays_the_usual_message() {
        for e in ["ffmpeg failed to join the clip", "Echo can't write into your clips folder. Pick another one in Settings > Storage"] {
            assert!(!note(e) && headline(e) == "Couldn't save clip", "{e}");
        }
    }
}
