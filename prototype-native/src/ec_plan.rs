//! Which kind of Echo Cloud plan the account has, from the server's /me answer (6 Dec 2026). A plan Echo gave by hand
//! has nothing to manage on Polar: its plan cards sell a plan instead of opening the subscription page.

/// the server's /me says the plan was given by hand; older servers don't say, then it counts as paid like before
pub fn is_gift(me: Option<&serde_json::Value>) -> bool {
    me.is_some_and(|v| v["gift"].as_bool() == Some(true))
}

/// the same for the account Echo is signed in to now
pub fn gift() -> bool {
    crate::cloud::ME.with(|m| is_gift(m.borrow().as_ref()))
}

#[cfg(test)]
mod tests {
    use super::is_gift;
    use serde_json::json;

    #[test]
    fn a_given_plan_is_only_a_gift_when_the_server_says_so() {
        assert!(is_gift(Some(&json!({ "paid": true, "gift": true }))));
        assert!(!is_gift(Some(&json!({ "paid": true }))));
        assert!(!is_gift(Some(&json!({ "paid": true, "gift": false }))));
        assert!(!is_gift(None));
    }
}
