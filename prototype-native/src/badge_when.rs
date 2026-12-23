//! The small date line in the box over a profile badge: the same rules as on the website (cloud/src/badges.js badgeHtml).
//! Premium says since when the plan runs, a badge given by hand the month it was given, Early the exact day the profile was made.

use chrono::Datelike;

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

/// The line the server sends with a badge: {} in its text is a date (at, day) or a number that's ready to show (n).
pub fn sent(w: &serde_json::Value) -> Option<String> {
    let text = w["text"].as_str()?;
    let fill = match (w["n"].as_str(), w["at"].as_i64()) {
        (Some(n), _) => n.to_string(),
        (_, Some(at)) if at > 0 => date(at, w["day"].as_bool().unwrap_or(false)),
        _ => return None,
    };
    Some(crate::i18n::tr(text).replace("{}", &fill))
}

/// "1 November 2026" or "November 2026" in Echo's language. In UTC like the website, so both show the same day
pub fn date(t: i64, with_day: bool) -> String {
    chrono::DateTime::from_timestamp(t, 0).map(|d| in_lang(&d, with_day)).unwrap_or_default()
}

/// "1 Nov 2026" next to other numbers, where the whole month is too long. A language with other month forms, or one that puts the
/// year first, keeps the whole date
pub fn short(t: i64) -> String {
    let Some(d) = chrono::DateTime::from_timestamp(t, 0) else { return String::new() };
    if crate::i18n::current() == "en" { d.format("%-d %b %Y").to_string() } else { in_lang(&d, true) }
}

/// 21 Dec 2026: "%B" is always English ("June 2026" in a Spanish library). The packs have the month names; this puts
/// them in the language's order with a capital first letter ("Junio 2026", "2026年6月", "2026. június").
pub fn in_lang<Tz: chrono::TimeZone>(d: &chrono::DateTime<Tz>, with_day: bool) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let lang = crate::i18n::current();
    let day = d.format("%-d").to_string();
    let month = with_day.then(|| of_the_month(&lang, d.month0() as usize)).flatten().map(str::to_string);
    let month = month.unwrap_or_else(|| crate::i18n::tr(&d.format("%B").to_string()));
    spell(&lang, &month, &d.format("%Y").to_string(), with_day.then_some(day.as_str()))
}

/// Next to a day these languages use another form of the month than on its own ("25 сентября", not "25 сентябрь")
fn of_the_month(lang: &str, month0: usize) -> Option<&'static str> {
    let all = match lang {
        "ru" => "января февраля марта апреля мая июня июля августа сентября октября ноября декабря",
        "uk" => "січня лютого березня квітня травня червня липня серпня вересня жовтня листопада грудня",
        "pl" => "stycznia lutego marca kwietnia maja czerwca lipca sierpnia września października listopada grudnia",
        "cs" => "ledna února března dubna května června července srpna září října listopadu prosince",
        _ => return None,
    };
    all.split(' ').nth(month0)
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
        ("de" | "da" | "no" | "fo" | "cs", Some(d)) => format!("{d}. {month} {year}"),
        ("es" | "pt", Some(d)) => format!("{d} de {month} de {year}"),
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
    fn the_server_s_own_line() {
        use super::sent;
        use serde_json::json;
        assert_eq!(sent(&json!({"text": "Here since {}", "at": 1_793_491_200, "day": true})).as_deref(), Some("Here since 1 November 2026"));
        assert_eq!(sent(&json!({"text": "{}", "at": 1_793_491_200})).as_deref(), Some("November 2026"));
        assert_eq!(sent(&json!({"text": "Best clip: {} likes", "n": "1,204"})).as_deref(), Some("Best clip: 1,204 likes"));
        for w in [json!(null), json!({}), json!({"text": "Given {}"}), json!({"text": "Given {}", "at": 0})] {
            assert_eq!(sent(&w), None);
        }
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
        assert_eq!(spell("de", "Juni", "2026", Some("1")), "1. Juni 2026");
        assert_eq!(spell("es", "junio", "2026", Some("1")), "1 de junio de 2026");
    }

    #[test]
    fn next_to_a_day_the_month_has_its_other_form() {
        use super::of_the_month;
        assert_eq!(of_the_month("ru", 8), Some("сентября"));
        assert_eq!(of_the_month("pl", 9), Some("października"));
        assert_eq!(of_the_month("en", 8), None);
        for l in ["ru", "uk", "pl", "cs"] {
            assert!(of_the_month(l, 11).is_some() && of_the_month(l, 12).is_none(), "{l}: twelve months");
        }
    }
}
