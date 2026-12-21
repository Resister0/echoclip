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

/// "1 November 2026" or "November 2026". In UTC like the website, so both show the same day
pub fn date(t: i64, with_day: bool) -> String {
    chrono::DateTime::from_timestamp(t, 0).map(|d| d.format(if with_day { "%-d %B %Y" } else { "%B %Y" }).to_string()).unwrap_or_default()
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
}
