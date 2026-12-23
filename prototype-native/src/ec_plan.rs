//! The Echo Cloud plans in Settings > Cloud: what a plan costs each way of paying, what a card's button does for this
//! account, and what to say once the payment is through. The same rules as on echoclip.link/pricing (cloud/site/buyplan.js
//! choice), so both buy the same thing. No window code in here; `plans` in cloud.rs draws it.
use serde_json::Value;

/// Where a card's button goes
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Go {
    /// nothing to buy here (a smaller plan than the one that's paid, or one Echo gave for good)
    None,
    /// Polar's checkout, by card
    Card,
    /// NOWPayments' page, with crypto
    Coin,
    /// the subscription's own page on Polar: change or cancel
    Polar,
}

/// "250 GB" / "1 TB" -> GB
fn plan_gb(plan: &str) -> u64 {
    let (n, unit) = plan.split_once(' ').unwrap_or(("", ""));
    let n: f64 = n.parse().unwrap_or(0.0);
    match unit {
        "TB" => (n * 1000.0) as u64,
        "GB" => n as u64,
        _ => 0,
    }
}

pub fn size(gb: u64) -> String {
    if gb >= 1000 { format!("{} TB", gb as f64 / 1000.0) } else { format!("{gb} GB") }
}

/// "€14.85", "€57" (no cents when there are none)
pub fn money(cents: i64, cur: &str) -> String {
    let c = cur.to_uppercase();
    let n = if cents % 100 == 0 { format!("{}", cents / 100) } else { format!("{:.2}", cents as f64 / 100.0) };
    match c.as_str() {
        "EUR" => format!("€{n}"),
        "USD" => format!("${n}"),
        "GBP" => format!("£{n}"),
        _ => format!("{n} {c}"),
    }
}

/// Who pays this account's plan now
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Payer {
    Nobody,
    Polar,
    Crypto,
    /// Echo gave it; true = without an end
    Gift(bool),
}

pub fn payer(me: Option<&Value>) -> Payer {
    let Some(v) = me else { return Payer::Nobody };
    let on = |k: &str| v[k].as_bool() == Some(true);
    if on("coin") {
        Payer::Crypto
    } else if on("gift") {
        Payer::Gift(v["until"].as_i64().unwrap_or(0) == 0)
    } else if on("paid") {
        Payer::Polar
    } else {
        Payer::Nobody
    }
}

/// This account has a plan to change or cancel on Polar's page. The size says nothing any more: invites add to the free
/// one (23 Dec 2026). `total` = the account's space, for a server that doesn't name the plan.
pub fn to_manage(total: u64) -> bool {
    crate::cloud::ME.with(|m| manages(m.borrow().as_ref(), total))
}
fn manages(me: Option<&Value>, total: u64) -> bool {
    match me.and_then(|v| v["plan"].as_str()) {
        Some(p) => p != "free" && matches!(payer(me), Payer::Polar | Payer::Nobody),
        None => total as f64 > 10.5e9,
    }
}

/// One card as the window shows it
#[derive(Clone, PartialEq, Debug)]
pub struct Card {
    pub gb: u64,
    pub size: String,
    /// who it's for, the same words as on /pricing
    pub about: &'static str,
    pub price: String,
    /// "a month", "a year", "for 3 months", "for a year"
    pub per: &'static str,
    /// a year's price per month ("" = the price is already for a month)
    pub monthly: String,
    pub mine: bool,
    pub go: Go,
    pub label: String,
    /// Polar's product
    pub id: String,
}

/// What the card of `gb` does. `coin_open` = crypto can be used by this account, `coin` = crypto is picked
pub fn choice(me: Option<&Value>, gb: u64, year: bool, coin: bool, coin_open: bool) -> (bool, Go, String) {
    let now = me.and_then(|v| v["plan"].as_str()).map(plan_gb).unwrap_or(0);
    let (mine, less) = (now == gb, gb < now);
    let buy = if coin && coin_open { Go::Coin } else { Go::Card };
    let sz = size(gb);
    let get = format!("Get {sz}");
    match payer(me) {
        // another checkout would be a second subscription
        Payer::Polar => (mine, Go::Polar, if mine { "Change or cancel".into() } else { format!("Switch to {sz}") }),
        // a card plan next to time paid with crypto would be paid twice
        Payer::Crypto if less || (mine && !coin_open) => (mine, Go::None, String::new()),
        Payer::Crypto if coin_open => (mine, Go::Coin, if !mine { get } else if year { "Add a year".into() } else { "Add 3 months".into() }),
        Payer::Gift(true) if mine || less => (mine, Go::None, String::new()),
        _ => (mine, buy, get),
    }
}

/// The cards, smallest plan first. `plans` = the server's /plans
pub fn cards(plans: &Value, me: Option<&Value>, year: bool, coin: bool, coin_open: bool) -> Vec<Card> {
    let coin = coin_open && (coin || payer(me) == Payer::Crypto);
    let mut l: Vec<&Value> = plans.as_array().or_else(|| plans["plans"].as_array()).map(|a| a.iter().collect()).unwrap_or_default();
    l.retain(|p| p["interval"] == if year { "year" } else { "month" } && p["gb"].as_u64().is_some());
    l.sort_by_key(|p| p["gb"].as_u64());
    l.into_iter()
        .map(|p| {
            let (gb, cur) = (p["gb"].as_u64().unwrap_or(0), p["currency"].as_str().unwrap_or("eur"));
            let cents = (p["price"].as_f64().unwrap_or(0.0) * 100.0).round() as i64;
            let (mine, go, label) = choice(me, gb, year, coin, coin_open);
            // with crypto a month is paid three at a time, like the server counts it (coinMonths in coinpay.js)
            let sum = if coin && !year { cents * 3 } else { cents };
            Card {
                gb,
                size: size(gb),
                about: match gb { 0..=250 => "Room for a big clip library", 251..=999 => "For daily clippers", _ => "Keep (almost) everything" },
                price: money(sum, cur),
                per: match (coin, year) { (false, false) => "a month", (false, true) => "a year", (true, false) => "for 3 months", (true, true) => "for a year" },
                monthly: if year { money((cents as f64 / 12.0).round() as i64, cur) } else if coin { money(cents, cur) } else { String::new() },
                mine,
                go,
                label,
                id: p["id"].as_str().unwrap_or("").to_string(),
            }
        })
        .collect()
}

/// Somebody picked a plan signed out and is signed in now: what happens with it
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum After {
    Pay,
    /// their account pays already (or got this much from Echo): the cards show it, nothing is bought by itself
    HasPlan,
}

pub fn after_sign_in(card: Option<&Card>) -> After {
    match card {
        Some(c) if !c.mine && matches!(c.go, Go::Card | Go::Coin) => After::Pay,
        _ => After::HasPlan,
    }
}

/// How much less a year costs than 12 months, for the switch: the smallest saving of all sizes, so it's true for each
pub fn year_saves(plans: &Value) -> Option<i64> {
    let l = plans.as_array().or_else(|| plans["plans"].as_array())?;
    let price = |gb: &Value, iv: &str| l.iter().find(|p| &p["gb"] == gb && p["interval"] == iv).and_then(|p| p["price"].as_f64());
    l.iter().filter(|p| p["interval"] == "year").filter_map(|p| Some(((1.0 - p["price"].as_f64()? / (price(&p["gb"], "month")? * 12.0)) * 100.0).round() as i64)).min().filter(|n| *n > 0)
}

/// The line under the cards: who takes the payment and whether it renews
pub fn note(me: Option<&Value>, year: bool, coin: bool) -> &'static str {
    match (payer(me), coin, year) {
        (Payer::Polar, ..) => "You change or cancel your plan on Polar's page. Echo Cloud then updates your space by itself.",
        (_, true, true) => "You pay once on NOWPayments' page. The plan doesn't renew by itself. You buy from Echo itself instead of Polar.",
        (_, true, false) => "You pay for 3 months at once on NOWPayments' page. The plan doesn't renew by itself. You buy from Echo itself instead of Polar.",
        (_, false, true) => "Polar takes the payment. It renews every year until you cancel. Tax may be added, depending on your country.",
        (_, false, false) => "Polar takes the payment. It renews every month until you cancel. Tax may be added, depending on your country.",
    }
}

/// What a payment changed: more or less space, or the same plan for longer
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Change {
    Space { now: u64, more: bool },
    Longer { until: i64 },
}

/// (space, end) before and now, from /me
pub fn change(before: (u64, i64), now: (u64, i64)) -> Option<Change> {
    if now.0 != before.0 {
        Some(Change::Space { now: now.0, more: now.0 > before.0 })
    } else if now.1 > before.1 {
        Some(Change::Longer { until: now.1 })
    } else {
        None
    }
}

pub fn marks(me: &Value) -> Option<(u64, i64)> {
    Some((me["quota"].as_u64()?, me["until"].as_i64().unwrap_or(0)))
}

/// What to do on the nth look (one every 10 s) for a payment to come through
#[derive(Debug, PartialEq)]
pub enum Ask {
    Now,
    Skip,
    Stop,
}

/// Every 10 s for ten minutes, then once a minute, for an hour: a crypto payment has to be confirmed first
pub fn ask(n: u32) -> Ask {
    match n {
        0..=60 => Ask::Now,
        61..=360 if n.is_multiple_of(6) => Ask::Now,
        61..=360 => Ask::Skip,
        _ => Ask::Stop,
    }
}

/// what Echo says once the payment is through
pub fn paid_text(c: &Change) -> String {
    match c {
        Change::Space { now, more: true } => format!("Echo Cloud upgraded to {}", size(now / 1_000_000_000)),
        Change::Space { now, .. } => format!("Echo Cloud is now {}", size(now / 1_000_000_000)),
        Change::Longer { until } => format!("Paid. Your plan runs until {}", crate::badge_when::date(*until, true)),
    }
}

/// ECHO_PLANS_FROM=<file>: test hook - { "plans": [...], "me": {...} (none = signed out), "coin": true } stands in for the server
pub fn test_answer() -> Option<(Value, Option<Value>, bool)> {
    let t = std::fs::read_to_string(std::env::var("ECHO_PLANS_FROM").ok()?).ok()?;
    let v: Value = serde_json::from_str(&t).ok()?;
    Some((v["plans"].clone(), v.get("me").filter(|m| !m.is_null()).cloned(), v["coin"] == true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn plans() -> Value {
        json!([
            { "id": "y250", "gb": 250, "interval": "year", "price": 49.5, "currency": "eur" },
            { "id": "m1000", "gb": 1000, "interval": "month", "price": 19.0, "currency": "eur" },
            { "id": "m250", "gb": 250, "interval": "month", "price": 4.95, "currency": "eur" },
            { "id": "y1000", "gb": 1000, "interval": "year", "price": 190.0, "currency": "eur" },
        ])
    }

    #[test]
    fn a_plan_picked_signed_out_is_only_paid_by_an_account_without_one() {
        let after = |me: Value| after_sign_in(cards(&plans(), Some(&me), false, false, true).iter().find(|c| c.gb == 250));
        // signed out every card can be picked
        assert!(cards(&plans(), None, false, false, true).iter().all(|c| c.go == Go::Card && c.label.starts_with("Get ")));
        assert_eq!(after(json!({ "plan": "free" })), After::Pay);
        for me in [
            json!({ "plan": "250 GB", "paid": true }),
            json!({ "plan": "1 TB", "paid": true }),
            json!({ "plan": "250 GB", "paid": true, "gift": true, "coin": true, "until": 1900000000 }),
            json!({ "plan": "250 GB", "paid": true, "gift": true, "until": 0 }),
        ] {
            assert_eq!(after(me.clone()), After::HasPlan, "{me}");
        }
        assert_eq!(after_sign_in(None), After::HasPlan);
    }

    #[test]
    fn prices_for_each_way_of_paying() {
        let p = |year, coin| cards(&plans(), None, year, coin, true).into_iter().map(|c| (c.size, c.price, c.per, c.monthly, c.id)).collect::<Vec<_>>();
        let t = |a: &str, b: &str, c: &'static str, d: &str, e: &str| (a.to_string(), b.to_string(), c, d.to_string(), e.to_string());
        assert_eq!(p(false, false), [t("250 GB", "€4.95", "a month", "", "m250"), t("1 TB", "€19", "a month", "", "m1000")]);
        assert_eq!(p(true, false), [t("250 GB", "€49.50", "a year", "€4.13", "y250"), t("1 TB", "€190", "a year", "€15.83", "y1000")]);
        assert_eq!(p(false, true), [t("250 GB", "€14.85", "for 3 months", "€4.95", "m250"), t("1 TB", "€57", "for 3 months", "€19", "m1000")]);
        // crypto picked, but not open for this account: the card's price and button
        let c = &cards(&plans(), None, false, true, false)[0];
        assert_eq!((c.price.as_str(), c.go), ("€4.95", Go::Card));
        assert_eq!(year_saves(&plans()), Some(17));
        assert!(cards(&Value::Null, None, true, true, true).is_empty());
    }

    #[test]
    fn nobody_pays_twice() {
        let go = |me: Value, gb, coin, open| { choice(Some(&me), gb, false, coin, open) };
        let polar = json!({ "plan": "250 GB", "paid": true });
        assert_eq!(go(polar.clone(), 250, true, true), (true, Go::Polar, "Change or cancel".to_string()));
        assert_eq!(go(polar, 1000, false, true), (false, Go::Polar, "Switch to 1 TB".to_string()));
        let coin = json!({ "plan": "500 GB", "paid": true, "gift": true, "coin": true, "until": 99 });
        assert_eq!(go(coin.clone(), 500, false, true), (true, Go::Coin, "Add 3 months".to_string()));
        assert_eq!(go(coin.clone(), 1000, false, true), (false, Go::Coin, "Get 1 TB".to_string()));
        assert_eq!(go(coin.clone(), 250, true, true), (false, Go::None, "".to_string()));
        assert_eq!(go(coin, 500, true, false), (true, Go::None, "".to_string()));
        let gift = json!({ "plan": "1 TB", "paid": true, "gift": true });
        assert_eq!(go(gift, 250, false, true), (false, Go::None, "".to_string()));
        let gift_ends = json!({ "plan": "1 TB", "paid": true, "gift": true, "until": 99 });
        assert_eq!(go(gift_ends, 1000, false, true), (true, Go::Card, "Get 1 TB".to_string()));
        assert_eq!(go(json!({ "plan": "Free" }), 250, true, true), (false, Go::Coin, "Get 250 GB".to_string()));
    }

    #[test]
    fn more_time_counts_as_paid_too() {
        assert_eq!(change((10, 0), (250, 0)), Some(Change::Space { now: 250, more: true }));
        assert_eq!(change((250, 5), (250, 9)), Some(Change::Longer { until: 9 }));
        assert_eq!(change((250, 5), (250, 5)), None);
        // a subscription that was cancelled meanwhile has an end now; that's a message for the cards, not a payment
        assert_eq!(change((250, 9), (250, 5)), None);
    }

    #[test]
    fn a_payment_is_looked_for_an_hour_and_less_often_later() {
        assert_eq!((ask(1), ask(60), ask(61), ask(66), ask(360), ask(361)), (Ask::Now, Ask::Now, Ask::Skip, Ask::Now, Ask::Now, Ask::Stop));
        // 60 looks in the first ten minutes, 50 in the fifty after
        assert_eq!((1..=360).filter(|n| ask(*n) == Ask::Now).count(), 110);
    }

    #[test]
    fn space_from_invites_is_no_plan() {
        assert!(!manages(Some(&json!({ "plan": "free", "paid": false })), 16_000_000_000), "10 GB from the start and six friends");
        assert!(manages(Some(&json!({ "plan": "250 GB", "paid": true })), 250_000_000_000));
        assert!(!manages(Some(&json!({ "plan": "250 GB", "paid": true, "gift": true })), 250_000_000_000));
        assert!(manages(None, 100_000_000_000) && !manages(None, 10_000_000_000));
    }

    #[test]
    fn the_message_says_what_changed() {
        assert_eq!(paid_text(&Change::Space { now: 250_000_000_000, more: true }), "Echo Cloud upgraded to 250 GB");
        assert_eq!(paid_text(&Change::Longer { until: 1_793_491_200 }), "Paid. Your plan runs until 1 November 2026");
    }
}
