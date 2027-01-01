//! Do new people keep Echo, and do clips save? Three totals that go along with the anonymous numbers of the update check
//! (cloud/src/dayone.js adds them up, the privacy page lists them): whether Echo starts with the PC, how many clips were saved and how
//! many couldn't be, and once per install that a clip was saved on a later day than the setup. No date and no game is sent, and nothing at all
//! while "Send anonymous performance numbers" is off.
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

static OK: AtomicU32 = AtomicU32::new(0);
static BAD: AtomicU32 = AtomicU32::new(0);
/// native_ui.json: the day of the first setup, until a clip was saved on a later one / that this happened and wasn't sent yet
const SINCE: &str = "new_since";
const AGAIN: &str = "new_again";

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// the first setup is finished. Whoever had Echo before has no such day and counts in nothing about new people
pub fn begin() {
    crate::lib_fx::ui_set(SINCE, json!(today()));
}

/// a save ended (a try in the setup isn't one)
pub fn saved(ok: bool) {
    (if ok { &OK } else { &BAD }).fetch_add(1, Relaxed);
    if ok && later(crate::lib_fx::ui_get(SINCE).as_str(), &today()) {
        crate::lib_fx::ui_set(AGAIN, json!(true));
        crate::lib_fx::ui_set(SINCE, Value::Null);
    }
}
/// written year first, so the text compares like the date. A clock set back counts nothing
fn later(since: Option<&str>, today: &str) -> bool {
    since.is_some_and(|s| s.len() == 10 && s < today)
}

/// what one check says; it only counts as told once the server answered
pub struct Said {
    pub q: String,
    ok: u32,
    bad: u32,
    again: bool,
}

/// for the address of an update check that has a `?` already. `first` = this one carries the "new install" mark
pub fn take(first: bool) -> Said {
    if !crate::perf::enabled() {
        return Said { q: String::new(), ok: 0, bad: 0, again: false };
    }
    let cfg = crate::library::echo_settings().unwrap_or_default();
    let is = |k: &str| cfg.get(k).and_then(Value::as_bool) == Some(true);
    let boot = is("setup_done").then(|| is(crate::pcstart::KEY) && (is("run_as_admin") || !crate::pcstart::blocked()));
    let (ok, bad, again) = (OK.swap(0, Relaxed), BAD.swap(0, Relaxed), crate::lib_fx::ui_get(AGAIN) == true);
    Said { q: words(first, boot, again, ok, bad), ok, bad, again }
}

fn words(first: bool, boot: Option<bool>, again: bool, ok: u32, bad: u32) -> String {
    let mut q = String::new();
    if first {
        q += "&nd=1";
    }
    if let Some(b) = boot {
        q += if b { "&boot=1" } else { "&boot=0" };
    }
    if again {
        q += "&again=1";
    }
    if ok + bad > 0 {
        q += &format!("&cs={ok},{bad}");
    }
    q
}

impl Said {
    /// the server answered (or not: then the next check says it)
    pub fn told(self, yes: bool) {
        if !yes {
            OK.fetch_add(self.ok, Relaxed);
            BAD.fetch_add(self.bad, Relaxed);
        } else if self.again {
            crate::lib_fx::ui_set(AGAIN, Value::Null);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_later_day_counts() {
        assert!(later(Some("2026-12-24"), "2026-12-25") && later(Some("2026-12-31"), "2027-01-01"));
        assert!(!later(Some("2026-12-24"), "2026-12-24") && !later(Some("2026-12-24"), "2026-12-23"));
        assert!(!later(None, "2026-12-25") && !later(Some(""), "2026-12-25"), "had Echo before");
    }

    #[test]
    fn what_a_check_says() {
        assert_eq!(words(true, None, false, 0, 0), "&nd=1");
        assert_eq!(words(false, Some(true), true, 12, 1), "&boot=1&again=1&cs=12,1");
        assert_eq!(words(false, Some(false), false, 0, 0), "&boot=0");
    }

    #[test]
    fn numbers_of_a_check_that_failed_come_again() {
        Said { q: String::new(), ok: 3, bad: 1, again: false }.told(false);
        assert!(OK.load(Relaxed) >= 3 && BAD.load(Relaxed) >= 1);
        Said { q: String::new(), ok: 3, bad: 1, again: false }.told(true);
    }
}
