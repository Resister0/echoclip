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
    Some(crate::i18n::tr_with(text, &fill))
}

/// "1 November 2026" or "November 2026" in Echo's language. In UTC like the website, so both show the same day
pub fn date(t: i64, with_day: bool) -> String {
    chrono::DateTime::from_timestamp(t, 0).map(|d| in_lang(&d, with_day)).unwrap_or_default()
}

/// "1 Nov 2026" next to other numbers, where the whole month is too long
pub fn short(t: i64) -> String {
    chrono::DateTime::from_timestamp(t, 0).map(|d| brief(&d, true)).unwrap_or_default()
}

/// The same short date for this PC's clock: "1 Nov 2026", or "1 Nov" without the year. 23 Dec 2026: the cards, the player and the share
/// links wrote it with "%b", which is English in every language
pub fn brief<Tz: chrono::TimeZone>(d: &chrono::DateTime<Tz>, with_year: bool) -> String
where
    Tz::Offset: std::fmt::Display,
{
    spell_short(&crate::i18n::current(), d.day(), d.month0() as usize, with_year.then(|| d.year()))
}

/// `brief` for a unix time on this PC's clock
pub fn brief_at(t: i64, with_year: bool) -> String {
    chrono::DateTime::from_timestamp(t, 0).map(|d| brief(&d.with_timezone(&chrono::Local), with_year)).unwrap_or_default()
}

/// "5 January 2027" on this PC's clock, inside a sentence (a short month ends in a full stop in many languages)
pub fn long_at(t: i64) -> String {
    chrono::DateTime::from_timestamp(t, 0).map(|d| in_lang(&d.with_timezone(&chrono::Local), true)).unwrap_or_default()
}

/// the short months as each language writes them next to a day (Unicode CLDR)
fn spell_short(lang: &str, day: u32, month0: usize, year: Option<i32>) -> String {
    let all = match lang {
        "da" => "jan. feb. mar. apr. maj jun. jul. aug. sep. okt. nov. dec.", // English for everybody
        "no" => "jan. feb. mars apr. mai juni juli aug. sep. okt. nov. des.", // English for everybody
        "sv" => "jan. feb. mars apr. maj juni juli aug. sep. okt. nov. dec.", // English for everybody
        "fo" => "jan. feb. mar. apr. mai jun. jul. aug. sep. okt. nov. des.", // English for everybody
        "de" => "Jan. Feb. März Apr. Mai Juni Juli Aug. Sept. Okt. Nov. Dez.", // English for everybody
        "nl" => "jan feb mrt apr mei jun jul aug sep okt nov dec", // English for everybody
        "fr" => "janv. févr. mars avr. mai juin juil. août sept. oct. nov. déc.", // English for everybody
        "es" => "ene feb mar abr may jun jul ago sept oct nov dic", // English for everybody
        "it" => "gen feb mar apr mag giu lug ago set ott nov dic", // English for everybody
        "pt" => "jan. fev. mar. abr. mai. jun. jul. ago. set. out. nov. dez.", // English for everybody
        "ro" => "ian. feb. mar. apr. mai iun. iul. aug. sept. oct. nov. dec.", // English for everybody
        "pl" => "sty lut mar kwi maj cze lip sie wrz paź lis gru", // English for everybody
        "cs" => "led úno bře dub kvě čvn čvc srp zář říj lis pro", // English for everybody
        "hu" => "jan. febr. márc. ápr. máj. jún. júl. aug. szept. okt. nov. dec.", // English for everybody
        "lv" => "janv. febr. marts apr. maijs jūn. jūl. aug. sept. okt. nov. dec.", // English for everybody
        "ru" => "янв. февр. мар. апр. мая июн. июл. авг. сент. окт. нояб. дек.", // English for everybody
        "uk" => "січ. лют. бер. квіт. трав. черв. лип. серп. вер. жовт. лист. груд.", // English for everybody
        "ar" => "يناير فبراير مارس أبريل مايو يونيو يوليو أغسطس سبتمبر أكتوبر نوفمبر ديسمبر", // English for everybody
        "tr" => "Oca Şub Mar Nis May Haz Tem Ağu Eyl Eki Kas Ara", // English for everybody
        _ => "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec", // English for everybody
    };
    let m = all.split(' ').nth(month0).unwrap_or_default();
    let y = year.map(|y| y.to_string()).unwrap_or_default();
    let s = match lang {
        "ja" if year.is_some() => format!("{y}年{}月{day}日", month0 + 1),
        "ja" => format!("{}月{day}日", month0 + 1),
        "hu" => format!("{y}. {m} {day}."),
        "lt" => format!("{y}-{:02}-{day:02}", month0 + 1),
        "vi" => format!("{day} thg {} {y}", month0 + 1), // English for everybody
        "da" | "no" | "fo" | "de" | "cs" | "lv" => format!("{day}. {m} {y}"),
        _ => format!("{day} {m} {y}"),
    };
    s.trim_start_matches(['.', '-', ' ']).trim_end().to_string()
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
    let month = month.unwrap_or_else(|| crate::i18n_ar::plain(&crate::i18n::tr(&d.format("%B").to_string())));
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
    fn a_short_date_in_each_language() {
        use super::spell_short as d;
        for (lang, long, short) in [
            ("en", "30 Nov 2026", "30 Nov"), ("da", "30. nov. 2026", "30. nov."), ("de", "30. Nov. 2026", "30. Nov."), ("es", "30 nov 2026", "30 nov"),
            ("ru", "30 нояб. 2026", "30 нояб."), ("hu", "2026. nov. 30.", "nov. 30."), ("ja", "2026年11月30日", "11月30日"), ("lt", "2026-11-30", "11-30"),
            ("vi", "30 thg 11 2026", "30 thg 11"),
        ] {
            assert_eq!((d(lang, 30, 10, Some(2026)), d(lang, 30, 10, None)), (long.to_string(), short.to_string()), "{lang}");
        }
        // a pack that has month names but no short ones here would show English again
        for (code, _) in crate::i18n::LANGS {
            let own: std::collections::HashSet<String> = (0..12).map(|m| d(code, 1, m, None)).collect();
            assert_eq!(own.len(), 12, "{code} has twelve months");
            assert!(["en", "ja", "lt", "vi"].contains(code) || d(code, 1, 0, None) != d("en", 1, 0, None) || d(code, 1, 4, None) != d("en", 1, 4, None), "{code} has no short months");
        }
    }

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
