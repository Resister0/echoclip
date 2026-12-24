//! Settings > Community under the switch: who finds me, who may write to me and who I blocked. They belong to the account, so the
//! server keeps them (`/my/settings`, the same as the website's Settings page) and Echo only shows and changes them. This file
//! holds the answer and makes the rows; copy.rs (mod privacy) asks and sends. Songs aren't here: in Echo one only plays after a press.
use serde_json::{json, Value};
use std::cell::RefCell;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Got {
    #[default]
    Nothing,
    Failed,
    /// signed in, but there is no profile to find or write to
    NoProfile,
    Mine(Box<Mine>),
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mine {
    /// the choices as the server names them: listed, counts, follows, clips, wall
    pub set: Value,
    /// @name and name
    pub blocked: Vec<(String, String)>,
}

/// one row of the page, turned into the settings' own rows there
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub kind: &'static str,
    pub key: String,
    pub label: String,
    pub sub: String,
    pub on: bool,
    pub value: String,
    pub btn: String,
    pub act: String,
}

thread_local! {
    static GOT: RefCell<Got> = const { RefCell::new(Got::Nothing) };
}
pub fn keep(g: Got) {
    GOT.with(|x| *x.borrow_mut() = g);
}
pub fn got() -> Got {
    GOT.with(|x| x.borrow().clone())
}

pub fn read(v: &Value) -> Got {
    if !v["profile"].is_object() {
        return Got::NoProfile;
    }
    let text = |x: &Value, n: usize| x.as_str().unwrap_or("").chars().take(n).collect::<String>();
    let blocked = v["blocks"].as_array().into_iter().flatten().take(500).map(|b| (text(&b["handle"], 40), text(&b["name"], 60))).filter(|b| !b.0.is_empty()).collect();
    Got::Mine(Box::new(Mine { set: v["profile"].clone(), blocked }))
}

pub const WHO: [(&str, &str); 3] = [("all", "Everyone"), ("follow", "People I follow"), ("off", "Nobody")];

/// Settings > Cloud > Share links: what the card of a link shows above the clip in Discord
pub const CARD: [(&str, &str); 3] = [("banner", "My banner"), ("colours", "My colours"), ("basic", "Basic")];
/// the account's choice; None = signed out, no profile, or a server that doesn't make such cards (then there's no row)
pub fn card(g: &Got) -> Option<String> {
    let Got::Mine(m) = g else { return None };
    m.set["card"].as_str().filter(|v| CARD.iter().any(|c| c.0 == *v)).map(String::from)
}

/// the parts of that card (cloud/src/linkcard.js), each with its switch
pub const PARTS: [(&str, &str); 6] = [("who", "Name and picture"), ("game", "Game"), ("time", "Length and fps"), ("about", "Description"), ("follow", "Follow button"), ("echo", "Get Echo button")];
/// what a choice does, in one line under it
pub fn said(card: &str) -> &'static str {
    match card {
        "banner" => "Your profile's banner above the clip. If you haven't uploaded one (Echo Premium), Echo makes it from your picture, name and colours.",
        "colours" => "Your colour as the stripe on the left, without a banner.",
        _ => "Only the title, your description and the clip, with your colour as the stripe on the left.",
    }
}
/// what Settings draws the card with
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    /// (key, label, "1" = on)
    pub parts: Vec<(String, String, String)>,
    pub name: String,
    pub tint: String,
    /// the very picture Discord gets on top: my banner, or the one the server draws with my name on it
    pub strip: String,
    /// my picture, or the one the card has for people without
    pub face: String,
    /// my name and picture stand under the strip, not on it
    pub under: bool,
}
/// None = the server doesn't know the switches
pub fn card_parts() -> Option<Card> {
    let Got::Mine(m) = got() else { return None };
    let (p, mine) = (m.set["parts"].as_object()?, &m.set["mine"]);
    let on = |k: &str| p.get(k).is_none_or(|v| v != false);
    let own = |k: &str| mine[k].as_str().filter(|s| s.starts_with('/')).unwrap_or("").to_string();
    let named = mine["named"] == true;
    Some(Card {
        parts: PARTS.iter().map(|(k, l)| (format!("co_part_{k}"), l.to_string(), if on(k) { "1" } else { "" }.to_string())).collect(),
        name: mine["name"].as_str().or(m.set["handle"].as_str()).unwrap_or("").chars().take(40).collect(),
        // the violet the card has until a colour is picked
        tint: mine["main"].as_str().filter(|c| *c != "#7c5cff").unwrap_or("#6a4cf5").to_string(),
        face: Some(own("face")).filter(|f| !f.is_empty()).unwrap_or_else(|| "/echo-card.png".into()),
        strip: own(if named && !on("who") { "bare" } else { "strip" }),
        under: !named && !own("strip").is_empty(),
    })
}

/// what a changed row sends; None = not one of these rows. Switches come as "true" / "false"
pub fn body(key: &str, v: &str) -> Option<Value> {
    let k = key.strip_prefix("co_")?;
    if let (Some(part), Got::Mine(m)) = (k.strip_prefix("part_").filter(|p| PARTS.iter().any(|x| x.0 == *p)), got()) {
        // only this one: the list here can be older than what was changed on the website
        return m.set["parts"].is_object().then(|| json!({ "parts": { part: v == "true" } }));
    }
    match k {
        "listed" | "counts" | "follows" => Some(json!({ k: v == "true" })),
        "card" if CARD.iter().any(|c| c.0 == v) => Some(json!({ k: v })),
        "clips" | "wall" if WHO.iter().any(|w| w.0 == v) => Some(json!({ k: v })),
        _ => None,
    }
}

/// the change shows at once; the server's answer comes over it
pub fn put(m: &mut Mine, b: &Value) {
    for (k, v) in b.as_object().into_iter().flatten() {
        match v.as_object() {
            Some(some) => some.iter().for_each(|(p, on)| m.set[k][p] = on.clone()),
            None => m.set[k] = v.clone(),
        }
    }
}

/// the two boxes under the switch: privacy, and blocked people
pub fn rows(signed: bool, g: &Got) -> (Vec<Row>, Vec<Row>) {
    let info = |t: &str| vec![Row { kind: "info", label: t.into(), ..Default::default() }];
    let m = match g {
        _ if !signed => return (vec![Row { kind: "button", label: "Sign in to change these".into(), btn: "Sign in".into(), act: "co_signin".into(), ..Default::default() }], vec![]),
        Got::Nothing => return (info("Loading…"), vec![]),
        Got::Failed => return (vec![Row { kind: "button", label: "Couldn't reach Echo Cloud. Check your internet.".into(), btn: "Try again".into(), act: "co_load".into(), ..Default::default() }], vec![]),
        Got::NoProfile => return (vec![Row { kind: "button", label: "You don't have a profile, so nobody can find you or write to you.".into(), btn: "Make my profile".into(), act: "co_profile".into(), ..Default::default() }], vec![]),
        Got::Mine(m) => m,
    };
    let sw = |k: &str, label: &str, sub: &str| Row { kind: "switch", key: format!("co_{k}"), label: label.into(), sub: sub.into(), on: m.set[k] == true, ..Default::default() };
    let seg = |k: &str, label: &str, sub: &str| Row { kind: "seg", key: format!("co_{k}"), label: label.into(), sub: sub.into(), value: m.set[k].as_str().unwrap_or("all").into(), ..Default::default() };
    let privacy = vec![
        sw("listed", "Show me in Community search and the weekly top list", "When off, people need the link to find your page and search engines leave it out. Clips you post still show."),
        sw("counts", "Show followers and views on my page", ""),
        sw("follows", "Show me in follower lists", "Shows your name in the follower list of every page you follow. When off, you're only counted there."),
        seg("clips", "Who can comment on my clips", "Pick Nobody to turn off comments on every clip. You can also turn them off for one clip."),
        seg("wall", "Who can write on my wall", "The wall is the comments at the bottom of your page."),
    ];
    let mut out: Vec<Row> = m.blocked.iter().map(|(h, n)| Row { kind: "button", label: if n.is_empty() { format!("@{h}") } else { n.clone() }, sub: format!("@{h}"), btn: "Unblock".into(), act: format!("co_unblock:{h}"), ..Default::default() }).collect();
    if out.is_empty() {
        out = vec![Row { kind: "info", label: "Nobody".into(), sub: "To block someone, open the menu on their page or on their comment.".into(), ..Default::default() }];
    }
    (privacy, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer() -> Value {
        json!({ "me": { "email": "x" }, "profile": { "handle": "plain", "listed": true, "counts": false, "follows": false, "clips": "follow", "wall": "off" }, "blocks": [{ "handle": "kite", "name": "Kite" }, { "handle": "", "name": "?" }] })
    }

    #[test]
    fn the_answer_becomes_rows() {
        let g = read(&answer());
        let (p, b) = rows(true, &g);
        assert_eq!(p.iter().map(|r| (r.key.as_str(), r.on, r.value.as_str())).collect::<Vec<_>>(), [("co_listed", true, ""), ("co_counts", false, ""), ("co_follows", false, ""), ("co_clips", false, "follow"), ("co_wall", false, "off")]);
        assert_eq!(b.iter().map(|r| (r.label.as_str(), r.act.as_str())).collect::<Vec<_>>(), [("Kite", "co_unblock:kite")]);
    }

    #[test]
    fn nothing_to_change_without_an_account_or_a_profile() {
        assert_eq!(rows(false, &read(&answer())).0[0].act, "co_signin");
        assert_eq!(read(&json!({ "profile": null })), Got::NoProfile);
        assert_eq!(rows(true, &Got::NoProfile).0[0].act, "co_profile");
        assert_eq!(rows(true, &Got::Failed).0[0].act, "co_load");
        assert!(rows(true, &Got::Nothing).1.is_empty());
    }

    #[test]
    fn the_card_row_needs_a_server_that_makes_cards() {
        assert_eq!(card(&read(&answer())), None);
        for g in [Got::Nothing, Got::Failed, Got::NoProfile] {
            assert_eq!(card(&g), None);
        }
        let mut v = answer();
        v["profile"]["card"] = json!("colours");
        assert_eq!(card(&read(&v)).as_deref(), Some("colours"));
        v["profile"]["card"] = json!("something newer");
        assert_eq!(card(&read(&v)), None);
        assert!(body("co_card", "basic").is_some());
        assert_eq!((body("co_card", "banner"), body("co_card", "x")), (Some(json!({ "card": "banner" })), None));
    }

    #[test]
    fn a_part_of_the_card_keeps_the_others() {
        assert_eq!((card_parts(), body("co_part_game", "false")), (None, None));
        let mut v = answer();
        v["profile"]["parts"] = json!({ "who": true, "game": true, "time": false, "about": true, "follow": true, "echo": true });
        v["profile"]["mine"] = json!({ "name": "Nova", "main": "#e0457b" });
        keep(read(&v));
        let c = card_parts().unwrap();
        assert_eq!((c.strip.as_str(), c.under), ("", false), "a server without the pictures: Echo's own drawing");
        assert_eq!((c.parts.len(), c.parts[2].0.as_str(), c.parts[2].2.as_str(), c.parts[0].2.as_str()), (6, "co_part_time", "", "1"));
        assert_eq!((c.name.as_str(), c.tint.as_str(), c.face.as_str()), ("Nova", "#e0457b", "/echo-card.png"));
        // every picture of the card is an address Echo really loads
        let loads = |p: &str| crate::pagelook::path(&json!(p)).is_some();
        assert!(loads(&c.face) && !loads("/echo-card.png/x") && !loads("https://example.com/a.png"));
        let b = body("co_part_game", "false").unwrap();
        assert_eq!(b, json!({ "parts": { "game": false } }), "an older list here doesn't undo what the website changed");
        let Got::Mine(mut m) = got() else { panic!() };
        put(&mut m, &b);
        assert_eq!((&m.set["parts"]["game"], &m.set["parts"]["time"], &m.set["parts"]["who"]), (&json!(false), &json!(false), &json!(true)));
        v["profile"]["mine"]["strip"] = json!("/u/nova/strip.webp?v=1");
        keep(read(&v));
        let c = card_parts().unwrap();
        assert_eq!((c.strip.as_str(), c.under), ("/u/nova/strip.webp?v=1", true));
        // the one with the name on it, and the one without once the name is switched off
        v["profile"]["mine"] = json!({ "strip": "/u/nova/card.png?v=a", "named": true, "bare": "/glow/e0457b.png" });
        keep(read(&v));
        let c = card_parts().unwrap();
        assert_eq!((c.strip.as_str(), c.under), ("/u/nova/card.png?v=a", false));
        v["profile"]["parts"]["who"] = json!(false);
        keep(read(&v));
        let c = card_parts().unwrap();
        assert!(c.strip == "/glow/e0457b.png" && loads(&c.strip));
        assert_eq!(body("co_part_x", "true"), None);
        keep(Got::Nothing);
    }

    #[test]
    fn only_known_choices_are_sent() {
        assert_eq!(body("co_listed", "false"), Some(json!({ "listed": false })));
        assert_eq!(body("co_wall", "follow"), Some(json!({ "wall": "follow" })));
        for (k, v) in [("co_wall", "x"), ("co_me", "true"), ("community", "true"), ("listed", "true")] {
            assert_eq!(body(k, v), None, "{k}");
        }
        let Got::Mine(mut m) = read(&answer()) else { panic!() };
        put(&mut m, &json!({ "wall": "all" }));
        assert_eq!((m.set["wall"].as_str(), m.set["listed"].as_bool()), (Some("all"), Some(true)));
    }
}
