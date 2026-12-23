//! Buttons that go on and off - Like, Follow - pressed faster than the server answers: one request at a time for each, and
//! when it comes back the last wish goes out if it differs. Two at once could arrive the wrong way round, and then the app
//! said one thing and the website the other.
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Debug, PartialEq)]
pub enum After {
    /// the server has what the button shows
    Same,
    /// pressed again meanwhile: this goes out now
    Send(bool),
    /// the server said no: the button goes back to this
    Undo(bool),
}

/// for each button what is on its way, and what it should be in the end
#[derive(Default)]
pub struct Turns(HashMap<String, (bool, bool)>);

impl Turns {
    /// pressed. true = send it, false = one is on its way and this waits for it
    pub fn press(&mut self, key: &str, on: bool) -> bool {
        match self.0.get_mut(key) {
            Some(x) => {
                x.1 = on;
                false
            }
            None => {
                self.0.insert(key.into(), (on, on));
                true
            }
        }
    }
    pub fn back(&mut self, key: &str, ok: bool) -> After {
        match self.0.remove(key) {
            Some((sent, want)) if ok && sent != want => {
                self.0.insert(key.into(), (want, want));
                After::Send(want)
            }
            Some((sent, _)) if !ok => After::Undo(!sent),
            _ => After::Same,
        }
    }
    pub fn busy(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }
}

thread_local! {
    static T: RefCell<Turns> = RefCell::default();
}
pub fn press(key: &str, on: bool) -> bool {
    T.with(|t| t.borrow_mut().press(key, on))
}
pub fn back(key: &str, ok: bool) -> After {
    T.with(|t| t.borrow_mut().back(key, ok))
}
/// its answer is still on the way: what the server says about it meanwhile is from before the press
pub fn busy(key: &str) -> bool {
    T.with(|t| t.borrow().busy(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_press_is_what_the_server_ends_with() {
        let mut t = Turns::default();
        assert!(t.press("a", true));
        assert!(!t.press("a", false), "waits for the first answer");
        assert!(t.press("b", true), "another button doesn't");
        assert_eq!(t.back("a", true), After::Send(false));
        assert!(t.busy("a"));
        assert_eq!(t.back("a", true), After::Same);
        // on, off, on again: the server has it already
        assert!(t.press("a", true));
        t.press("a", false);
        t.press("a", true);
        assert_eq!(t.back("a", true), After::Same);
        assert!(!t.busy("a"));
    }

    #[test]
    fn a_no_puts_the_button_back() {
        let mut t = Turns::default();
        t.press("a", true);
        assert_eq!(t.back("a", false), After::Undo(false));
        assert_eq!(t.back("a", false), After::Same, "nothing was on its way");
    }
}
