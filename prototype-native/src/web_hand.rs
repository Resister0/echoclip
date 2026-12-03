//! Opens an echoclip.link page already signed in: Echo asks the server for a one-time code (60 seconds, works once)
//! and opens the page with it after the "#"; the page turns it into the browser's own sign-in. Echo's token never
//! goes into the link. Not signed in, or the server can't be reached: the plain page opens instead.

use crate::rec_core::rec;
use serde_json::json;

const SITE: &str = "https://echoclip.link";

/// the address to open for `next`, from the server's answer, or the plain page when there's no usable answer
pub fn pick_url(next: &str, answer: Option<&serde_json::Value>) -> String {
    answer
        .and_then(|v| v.get("url"))
        .and_then(|u| u.as_str())
        .filter(|u| u.starts_with(&format!("{SITE}/auth/hand")) && u.contains("#c=") && !u.contains('&'))
        .map(str::to_string)
        .unwrap_or_else(|| format!("{SITE}{next}"))
}

/// `next` = a page of the site, like "/customize"
pub fn open(next: &'static str) {
    let Some(rc) = rec() else {
        crate::open_url(&pick_url(next, None));
        return;
    };
    let signed_in = !rc.settings().ec_token.is_empty();
    if !signed_in {
        crate::open_url(&pick_url(next, None));
        return;
    }
    crate::lib_net::bg(move || rc.ec_profile("POST", "/auth/hand", Some(json!({ "next": next }))), move |res| {
        crate::open_url(&pick_url(next, res.ok().as_ref()));
    });
}

#[cfg(test)]
mod tests {
    use super::pick_url;
    use serde_json::json;
    #[test]
    fn only_a_hand_link_of_the_site_is_opened() {
        let ok = json!({ "url": "https://echoclip.link/auth/hand#c=ab12" });
        assert_eq!(pick_url("/customize", Some(&ok)), "https://echoclip.link/auth/hand#c=ab12");
        // anything else from the answer is ignored: the plain page opens
        let odd = json!({ "url": "https://evil.example/auth/hand#c=ab12" });
        assert_eq!(pick_url("/customize", Some(&odd)), "https://echoclip.link/customize");
        assert_eq!(pick_url("/links", None), "https://echoclip.link/links");
    }
}
