//! 29 Nov 2026: a hotkey's clip length can be any length, not only the list's (15s … 20m) - "Custom…" in
//! the top bar's and Settings' length lists asks for one. "90", "1:30", "1m30s", "1m 30s", "45s", "2m" all work; it's
//! kept within the replay buffer's 10 s - 30 min (Settings::buffer_seconds clamps the same way).
use crate::{AppWindow, S};
use slint::ComponentHandle;

pub const MIN: u64 = 10;
pub const MAX: u64 = 30 * 60;

/// "90" / "1:30" / "1m30s" / "1m 30s" / "1.5m" / "45 s" -> seconds (not clamped). None = can't read it.
pub fn parse(s: &str) -> Option<u64> {
    let t: String = s.trim().to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    if t.is_empty() {
        return None;
    }
    if let Some((m, sec)) = t.split_once(':') {
        let (m, sec): (u64, u64) = (m.parse().ok()?, sec.parse().ok()?);
        return (sec < 60).then_some(m * 60 + sec);
    }
    if let Ok(n) = t.parse::<u64>() {
        return Some(n);
    }
    // number + unit pairs: "1m30s", "2min", "45sec", "1.5m"
    let mut total = 0.0f64;
    let mut num = String::new();
    let mut unit = String::new();
    let mut any = false;
    let flush = |num: &mut String, unit: &mut String, total: &mut f64| -> Option<()> {
        let n: f64 = num.parse().ok()?;
        let k = match unit.as_str() {
            "s" | "sec" | "secs" | "second" | "seconds" => 1.0,
            "m" | "min" | "mins" | "minute" | "minutes" => 60.0,
            _ => return None,
        };
        *total += n * k;
        num.clear();
        unit.clear();
        Some(())
    };
    for c in t.chars() {
        if c.is_ascii_digit() || c == '.' || c == ',' {
            if !unit.is_empty() {
                flush(&mut num, &mut unit, &mut total)?;
                any = true;
            }
            num.push(if c == ',' { '.' } else { c });
        } else if c.is_alphabetic() {
            if num.is_empty() {
                return None;
            }
            unit.push(c);
        } else {
            return None;
        }
    }
    if !num.is_empty() {
        if unit.is_empty() {
            return None; // "1m30" - a number without a unit after a unit
        }
        flush(&mut num, &mut unit, &mut total)?;
        any = true;
    }
    any.then_some(total.round() as u64)
}

/// S.set("hk_secs:N", "custom") - the list's "Custom…": ask, then set it like a picked length. true = handled.
pub fn custom(a: &AppWindow, key: &str, val: &str) -> bool {
    if val != "custom" || !(key.starts_with("hk_secs:") || key.starts_with("voice_secs:")) {
        return false;
    }
    let key = key.to_string();
    crate::ask(
        a,
        "Custom clip length",
        "How much of what you just played this saves. Type 90, 1:30 or 1m 30s, for example. It can be from 10 seconds to 30 minutes.",
        &[("Cancel", "", ""), ("Save", "ok", "primary")],
        Some("1m 30s"),
        "ok",
        move |a, v, text| {
            if v != "ok" {
                return;
            }
            match parse(&text) {
                Some(s) => {
                    let c = s.clamp(MIN, MAX);
                    if c != s {
                        crate::toast(a, format!("Clip length set to {} (10 seconds to 30 minutes)", crate::library::fmt_len(c)));
                    }
                    a.global::<S>().invoke_set(key.into(), c.to_string().into());
                }
                None => crate::toast(a, "Couldn't read that length. Try 90, 1:30 or 1m 30s."),
            }
        },
    );
    true
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn lengths() {
        assert_eq!(parse("90"), Some(90));
        assert_eq!(parse("1:30"), Some(90));
        assert_eq!(parse("1m30s"), Some(90));
        assert_eq!(parse("1m 30s"), Some(90));
        assert_eq!(parse(" 2M "), Some(120));
        assert_eq!(parse("45s"), Some(45));
        assert_eq!(parse("1.5m"), Some(90));
        assert_eq!(parse("2 min 5 sec"), Some(125));
        assert_eq!(parse("1:75"), None);
        assert_eq!(parse("abc"), None);
        assert_eq!(parse("1m30"), None);
        assert_eq!(parse(""), None);
    }
}
