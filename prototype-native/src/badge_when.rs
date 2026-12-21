//! The small date line in the box over a profile badge: the same rules as on the website (cloud/src/badges.js badgeHtml).
//! Premium says since when the plan runs, a badge given by hand the month it was given, Early the exact day the profile was made.

/// -> (text with {} for the date, unix time, with the day)
pub fn when(id: &str, at: i64, premium_since: i64, created: i64) -> Option<(&'static str, i64, bool)> {
    if id.contains("premium") && premium_since > 0 {
        Some(("Since {}", premium_since, false))
    } else if at > 0 {
        Some(("Given {}", at, false))
    } else if id == "early" && created > 0 {
        Some(("Here since {}", created, true))
    } else {
        None
    }
}

/// "1 November 2026" or "November 2026" in Echo's language. In UTC like the website, so both show the same day
pub fn date(t: i64, with_day: bool) -> String {
    chrono::DateTime::from_timestamp(t, 0).map(|d| in_lang(&d, with_day)).unwrap_or_default()
}

/// 21 Dec 2026: "%B" is always English ("June 2026" in a Spanish library). The packs have the month names; this puts
/// them in the language's order with a capital first letter ("Junio 2026", "2026年6月", "2026. június").
pub fn in_lang<Tz: chrono::TimeZone>(d: &chrono::DateTime<Tz>, with_day: bool) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let month = crate::i18n::tr(&d.format("%B").to_string());
    let day = d.format("%-d").to_string();
    spell(&crate::i18n::current(), &month, &d.format("%Y").to_string(), with_day.then_some(day.as_str()))
}

/// the order and the capital letter, apart from the clock so it can be tested
fn spell(lang: &str, month: &str, year: &str, day: Option<&str>) -> String {
    let cap = |s: &str| {
        let mut c = s.chars();
        c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
    };
    match (lang, day) {
        ("ja", None) => format!("{year}年{month}"),
        ("ja", Some(d)) => format!("{year}年{month}{d}日"),
        ("hu", None) => format!("{year}. {month}"),
        ("hu", Some(d)) => format!("{year}. {month} {d}."),
        (_, None) => format!("{} {year}", cap(month)),
        (_, Some(d)) => format!("{d} {month} {year}"),
    }
}

#[cfg(test)]
mod tests {
    use super::{date, when};

    #[test]
    fn each_badge_says_its_own_date() {
        assert_eq!(when("premium", 0, 10, 5), Some(("Since {}", 10, false)));
        assert_eq!(when("early_premium", 7, 10, 5), Some(("Since {}", 10, false)));
        assert_eq!(when("tester", 7, 10, 5), Some(("Given {}", 7, false)));
        assert_eq!(when("early", 0, 10, 5), Some(("Here since {}", 5, true)));
        assert_eq!(when("early", 0, 0, 0), None);
        assert_eq!(when("years", 0, 10, 5), None);
        // a plan whose start isn't known says nothing instead of 1970
        assert_eq!(when("premium", 0, 0, 5), None);
    }

    #[test]
    fn dates_are_the_website_s() {
        assert_eq!(date(1_793_491_200, true), "1 November 2026");
        assert_eq!(date(1_793_491_200, false), "November 2026");
    }

    #[test]
    fn a_month_heading_is_in_the_language_s_own_order() {
        use super::spell;
        assert_eq!(spell("es", "junio", "2026", None), "Junio 2026");
        assert_eq!(spell("ru", "июнь", "2026", None), "Июнь 2026");
        assert_eq!(spell("ja", "6月", "2026", None), "2026年6月");
        assert_eq!(spell("hu", "június", "2026", None), "2026. június");
        assert_eq!(spell("en", "June", "2026", Some("1")), "1 June 2026");
        assert_eq!(spell("ja", "6月", "2026", Some("1")), "2026年6月1日");
    }
}
