//! A share link's name ("echoclip.link/s/trailer", Echo Premium). The list on this PC only knows the address a link was made with: a
//! name can be given, changed or taken off on the website or another PC at any time. So whoever copies a link asks here for its
//! address as it is now. The address with the link's own id always works, a name that was changed doesn't.

use super::*;

/// the part of an address before the id, and the id: ("https://echoclip.link/s/", "ab12cd34"). None = not a link of this server
fn parts<'a>(url: &'a str, api: &str) -> Option<(&'a str, &'a str)> {
    let id = url.strip_prefix(api)?.strip_prefix("/s/")?;
    ((6..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())).then(|| (&url[..url.len() - id.len()], id))
}

/// the address with this name; a name that couldn't stand in one leaves it as it is
fn with_name(url: &str, api: &str, name: &str) -> String {
    let ok = !name.is_empty() && name.len() <= 40 && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    parts(url, api).filter(|_| ok).map_or_else(|| url.to_string(), |(base, _)| format!("{base}{name}"))
}

/// what the server says about a link's name
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinkName {
    /// may this account name links
    pub premium: bool,
    /// what the link is called now, "" = it has no name
    pub name: String,
    /// about the name being typed: Some("") = free, Some(why) = it can't have it, None = nothing was asked
    pub no: Option<String>,
    pub taken: bool,
}

fn read(v: &serde_json::Value) -> LinkName {
    LinkName {
        premium: v["premium"] == true,
        name: v["name"].as_str().unwrap_or("").into(),
        no: v["free"].as_bool().map(|free| if free { String::new() } else { v["why"].as_str().unwrap_or("").into() }),
        taken: v["taken"] == true,
    }
}

/// Short: somebody waits for the copy. Nobody signed in, another cloud's link, an older server or no internet is an Err, never "it has no name"
fn ask(api: &str, token: &str, url: &str, want: &str) -> Result<LinkName, String> {
    if token.is_empty() { return Err(String::new()); }
    let id = if url.is_empty() { "" } else { parts(url, api).ok_or_else(String::new)?.1 };
    let h = vec![("authorization".to_string(), format!("Bearer {token}"))];
    let (code, body) = crate::net::request("GET", &format!("{api}/my/linkname?id={id}&name={}", url_part(want)), h, None, 5)?;
    if code != 200 { return Err(format!("Echo Cloud answered {code}")); }
    serde_json::from_str(&body).map(|v| read(&v)).map_err(|e| e.to_string())
}

fn address(api: &str, token: &str, url: &str) -> String {
    ask(api, token, url, "").map_or_else(|_| url.to_string(), |n| with_name(url, api, &n.name))
}

impl Recorder {
    /// What is this link called, and can it have the name `want` ("" = only the first)? url "" = a link that isn't made yet
    pub fn link_name(&self, url: &str, want: &str) -> Result<LinkName, String> {
        let cfg = self.settings();
        ask(&ec_api(&cfg), &cfg.ec_token, url, want)
    }

    /// the address to hand out for this link: with its name when it has one now
    pub fn link_address(&self, url: &str) -> String {
        let cfg = self.settings();
        address(&ec_api(&cfg), &cfg.ec_token, url)
    }

    /// Gives the link a name first ("" takes it off). Back comes the address to hand out, and why the name wasn't given
    pub fn name_link(&self, url: &str, name: &str) -> (String, Option<String>) {
        let cfg = self.settings();
        let api = ec_api(&cfg);
        let Some((_, id)) = parts(url, &api) else { return (url.to_string(), None) };
        match ec_call(&api, "POST", "/my/links", &cfg.ec_token, Some(serde_json::json!({ "id": id, "name": name }))) {
            Ok(_) => (with_name(url, &api, name), None),
            Err(e) => (self.link_address(url), Some(e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const API: &str = "https://echoclip.link";

    #[test]
    fn a_link_is_handed_out_with_the_name_it_has_now() {
        let url = "https://echoclip.link/s/ab12cd34";
        assert_eq!(with_name(url, API, "trailer"), "https://echoclip.link/s/trailer");
        for no in ["", "../x", "a b", "Trailer", "tr\nailer", &"a".repeat(41)] {
            assert_eq!(with_name(url, API, no), url, "{no:?}");
        }
        for other in ["https://drive.google.com/s/ab12cd34", "https://echoclip.link/a/ab12cd34", "https://echoclip.link.evil.com/s/ab12cd34", ""] {
            assert_eq!(with_name(other, API, "trailer"), other);
        }
    }

    #[test]
    fn what_the_server_says_about_a_name() {
        let r = |s: &str| read(&serde_json::from_str(s).unwrap());
        // the plan is over: no naming any more, but the name is still there and still copied
        assert_eq!(r(r#"{"premium":false,"name":"trailer"}"#), LinkName { name: "trailer".into(), ..Default::default() });
        assert_eq!(r(r#"{"premium":true,"name":"","want":"x-y","free":true,"taken":false,"why":""}"#).no, Some(String::new()));
        let t = r(r#"{"premium":true,"name":"a-b","want":"x-y","free":false,"taken":true,"why":"That name is taken. Pick another"}"#);
        assert_eq!((t.taken, t.no.as_deref()), (true, Some("That name is taken. Pick another")));
        assert_eq!(r("{}"), LinkName::default());
    }

    /// a small server that knows one link: the name was given on the website after Echo made the link
    #[test]
    fn a_name_given_on_the_website_is_in_the_copied_link() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let api = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for (c, name) in l.incoming().flatten().zip(["trailer", "", "second"]) {
                let mut c = c;
                let mut b = [0; 2048];
                let n = c.read(&mut b).unwrap_or(0);
                let asked = String::from_utf8_lossy(&b[..n]).starts_with("GET /my/linkname?id=ab12cd34&name= ");
                let body = if asked { format!("{{\"premium\":true,\"name\":\"{name}\"}}") } else { "{\"error\":\"x\"}".into() };
                let _ = write!(c, "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
            }
        });
        let now = |url: &str| address(&api, "t", url);
        let url = format!("{api}/s/ab12cd34");
        assert_eq!(now(&url), format!("{api}/s/trailer"));
        assert_eq!(now(&url), url, "taken off again");
        assert_eq!(now(&url), format!("{api}/s/second"), "and another one");
        // the server is gone: the address with the id works in any case
        assert_eq!(now(&url), url);
    }
}
