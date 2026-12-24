//! Windows: push-to-talk whose key-up never arrived. The keyboard hook hears nothing while a UAC question, the lock screen or a
//! program run as administrator is in front: let go there and the microphone stayed open until the next press. Windows' own
//! key state says whether it's still down. It's believed only once it has shown this press as down: a program that remaps
//! keys can hide one from it for good, and then the microphone would close in the middle of a sentence. Tests run everywhere.

#[derive(Default)]
pub struct Watch {
    seen: bool,
    up: u32,
}

impl Watch {
    /// Twice a second for one key: `held` = Echo thinks it's down, `down` = Windows' state. true = the key-up was missed, let go
    pub fn look(&mut self, held: bool, down: bool) -> bool {
        if !held {
            *self = Watch::default();
            return false;
        }
        if down {
            (self.seen, self.up) = (true, 0);
            return false;
        }
        self.up += self.seen as u32;
        self.up >= 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missed_key_up_closes_the_microphone() {
        let mut w = Watch::default();
        assert!(!w.look(false, false));
        assert!(!w.look(true, true));
        assert!(!w.look(true, false), "one look can be wrong");
        assert!(w.look(true, false));
        assert!(!w.look(false, false) && !w.look(true, false), "the next press starts over");
    }

    #[test]
    fn a_key_windows_never_shows_stays_open_until_its_key_up() {
        let mut w = Watch::default();
        assert!((0..50).all(|_| !w.look(true, false)));
    }
}
