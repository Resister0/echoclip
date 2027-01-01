//! The Echo Cloud plan of this account: who pays it, and what to say once a payment is through. Plans are looked at and bought on
//! echoclip.link/pricing. No window code in here; `plans` in cloud_live.rs opens the page and waits.
use serde_json::Value;

pub fn size(gb: u64) -> String {
    if gb >= 1000 { format!("{} TB", gb as f64 / 1000.0) } else { format!("{gb} GB") }
}

/// Who pays this account's plan now
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Payer {
    Nobody,
    Polar,
    /// Echo gave it; true = without an end
    Gift(bool),
}

pub fn payer(me: Option<&Value>) -> Payer {
    let Some(v) = me else { return Payer::Nobody };
    let on = |k: &str| v[k].as_bool() == Some(true);
    if on("gift") {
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

/// Every 10 s for ten minutes, then once a minute, for an hour: some people leave the payment page open for a while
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
