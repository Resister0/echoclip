//! What a moderator can do about a clip, a comment or a person: the server's list with its forms (cloud/src/modmenu.js), the same one
//! as on the website, and the answer that goes back. Echo knows no action by name, so a new one there needs no update here.
use serde_json::{json, Map, Value};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Text,
    Check,
    Pick,
}

/// one question of a form, with what is answered so far
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub key: String,
    pub label: String,
    pub hint: String,
    pub kind: Kind,
    pub most: usize,
    /// answers to press instead of writing them
    pub quick: Vec<String>,
    /// value and words
    pub options: Vec<(String, String)>,
    pub text: String,
    pub on: bool,
    pub pick: usize,
}

impl Field {
    /// few and short: they fit next to each other
    pub fn in_a_row(&self) -> bool {
        self.options.len() <= 6 && self.options.iter().all(|o| o.1.chars().count() <= 8)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    pub title: String,
    pub text: String,
    pub button: String,
    pub fields: Vec<Field>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub danger: bool,
    /// a page of the website instead of something done here
    pub href: Option<String>,
    pub form: Option<Form>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Menu {
    pub suspended: bool,
    pub open: u64,
    pub reasons: String,
    pub items: Vec<Item>,
}

impl Menu {
    /// the line over the list, in English like everything the team reads
    pub fn note(&self) -> String {
        let mut out = String::from(if self.suspended { "Suspended. " } else { "" }); // English for everybody
        match self.open {
            0 => out += "No open reports.", // English for everybody
            1 => out += "1 open report: ", // English for everybody
            n => out += &format!("{n} open reports: "), // English for everybody
        }
        out + if self.open > 0 { &self.reasons } else { "" }
    }
}

fn text(v: &Value, most: usize) -> String {
    v.as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(most).collect()
}
fn list<T>(v: &Value, most: usize, f: impl Fn(&Value) -> Option<T>) -> Option<Vec<T>> {
    v.as_array().map_or(Some(vec![]), |l| l.iter().take(most).map(f).collect())
}

/// None = a kind of question this Echo doesn't know: its line is left out, or half an answer would go back
fn field(v: &Value) -> Option<Field> {
    let kind = match v["type"].as_str() {
        None => Kind::Text,
        Some("check") => Kind::Check,
        Some("select") => Kind::Pick,
        Some(_) => return None,
    };
    let options = list(&v["options"], 40, |o| Some((o[0].as_str()?.to_string(), text(&o[1], 80))))?;
    let key = text(&v["k"], 40);
    (!key.is_empty() && (kind != Kind::Pick || !options.is_empty())).then(|| Field {
        key, kind, options,
        label: text(&v["label"], 120),
        hint: text(&v["ph"], 120),
        most: v["max"].as_u64().unwrap_or(200).clamp(1, 1000) as usize,
        quick: list(&v["quick"], 12, |q| Some(text(q, 60))).unwrap_or_default(),
        text: text(&v["value"], 1000),
        on: v["on"] == true,
        pick: 0,
    })
}

fn item(v: &Value) -> Option<Item> {
    let form = match &v["form"] {
        Value::Null => None,
        f => Some(Form { title: text(&f["title"], 120), text: text(&f["text"], 400), button: text(&f["button"], 40), fields: list(&f["fields"], 60, field)? }),
    };
    // only pages of the website itself
    let href = v["href"].as_str().map(String::from);
    let fine = href.as_ref().is_none_or(|h| h.starts_with('/') && !h.starts_with("//") && !h.contains(char::is_whitespace));
    let (id, label) = (text(&v["id"], 40), text(&v["label"], 80));
    (fine && !id.is_empty() && !label.is_empty()).then(|| Item { id, label, icon: crate::lib_profile::icon_path(v["icon"].as_str().unwrap_or("")), danger: v["danger"] == true, href, form })
}

pub fn menu(v: &Value) -> Menu {
    Menu {
        suspended: v["suspended"] == true,
        open: v["open"].as_u64().unwrap_or(0),
        reasons: list(&v["reasons"], 12, |r| Some(text(r, 60))).unwrap_or_default().join(", "),
        items: v["items"].as_array().map(|l| l.iter().take(30).filter_map(item).collect()).unwrap_or_default(),
    }
}

/// the answers under their names, as the website's form sends them
pub fn answer(fields: &[Field]) -> Value {
    let one = |f: &Field| match f.kind {
        Kind::Text => json!(f.text.trim().chars().take(f.most).collect::<String>()),
        Kind::Check => json!(f.on),
        Kind::Pick => json!(f.options.get(f.pick).map_or("", |o| o.0.as_str())),
    };
    Value::Object(fields.iter().map(|f| (f.key.clone(), one(f))).collect::<Map<_, _>>())
}

/// what it's about, and where it was pressed: a comment under a clip or on a wall
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum At {
    Clip,
    Word,
    Wall,
    Person,
}
impl At {
    pub fn kind(self) -> &'static str {
        match self {
            At::Clip => "s",
            At::Word | At::Wall => "c",
            At::Person => "u",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Press {
    Open(At, String),
    /// a line of the list
    Item(usize),
    /// back from a form to the list
    Back,
    Close,
    Send,
    /// the page with all reports, in the browser
    Page,
    /// question n: the switch, option m, quick answer m
    Tick(usize),
    Pick(usize, usize),
    Quick(usize, usize),
}

pub fn parse(what: &str, arg: &str) -> Option<Press> {
    let id = || Some(arg.to_string()).filter(|s| !s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'));
    let two = || arg.split_once(' ').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
    Some(match what {
        "clip" => Press::Open(At::Clip, id()?),
        "word" => Press::Open(At::Word, id()?),
        "wall" => Press::Open(At::Wall, id()?),
        "person" => Press::Open(At::Person, id()?),
        "item" => Press::Item(arg.parse().ok()?),
        "back" => Press::Back,
        "close" => Press::Close,
        "send" => Press::Send,
        "page" => Press::Page,
        "tick" => Press::Tick(arg.parse().ok()?),
        "pick" => two().map(|(a, b)| Press::Pick(a, b))?,
        "quick" => two().map(|(a, b)| Press::Quick(a, b))?,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn suspend() -> Value {
        json!({ "id": "suspend", "label": "Suspend…", "icon": "M5 6l1 1", "danger": true, "form": { "title": "Suspend @kite", "text": "They can't share clips.", "button": "Suspend", "danger": true, "fields": [
            { "k": "days", "label": "For", "type": "select", "options": [["1", "1 day"], ["30", "30 days"]] },
            { "k": "why", "label": "Why", "ph": "Short and plain", "quick": ["Spam or scam"] },
            { "k": "hide", "type": "check", "label": "Hide all their links" }, { "k": "mail", "type": "check", "label": "Tell them by mail", "on": true }] } })
    }

    #[test]
    fn a_form_comes_back_as_the_website_sends_it() {
        let m = menu(&json!({ "open": 2, "reasons": ["Spam", "Other"], "items": [suspend()] }));
        assert_eq!((m.note().as_str(), m.items[0].danger), ("2 open reports: Spam, Other", true));
        assert_eq!(Menu { suspended: true, ..Default::default() }.note(), "Suspended. No open reports.");
        let mut f = m.items[0].form.clone().unwrap().fields;
        assert_eq!(answer(&f), json!({ "days": "1", "why": "", "hide": false, "mail": true }));
        f[0].pick = 1;
        f[1].text = "  Spam or scam ".into();
        f[2].on = true;
        assert_eq!(answer(&f), json!({ "days": "30", "why": "Spam or scam", "hide": true, "mail": true }));
        assert!(f[0].in_a_row());
        f[0].options[0].1 = "Moderator: also suspends".into();
        assert!(!f[0].in_a_row());
    }

    #[test]
    fn a_question_this_echo_doesnt_know_takes_its_line_away_and_only_that() {
        let mut new = suspend();
        new["form"]["fields"][0]["type"] = json!("calendar");
        let m = menu(&json!({ "items": [new, suspend(), { "id": "dismiss", "label": "Nothing wrong with it" }, { "label": "no id" }] }));
        assert_eq!(m.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["suspend", "dismiss"]);
        assert_eq!(m.items[1].form, None);
    }

    #[test]
    fn a_line_only_opens_pages_of_the_website() {
        let at = |h: &str| menu(&json!({ "items": [{ "id": "page", "label": "Moderation actions", "href": h }] })).items.len();
        assert_eq!([at("/mod?who=%40kite"), at("//evil.example"), at("https://evil.example"), at("/a b")], [1, 0, 0, 0]);
    }

    #[test]
    fn no_answer_is_an_empty_menu() {
        assert_eq!(menu(&Value::Null), Menu::default());
        assert_eq!(menu(&json!({ "error": "x", "items": "no" })), Menu::default());
    }

    #[test]
    fn only_known_words_and_clean_names() {
        assert_eq!(parse("word", "12"), Some(Press::Open(At::Word, "12".into())));
        assert_eq!(parse("quick", "1 3"), Some(Press::Quick(1, 3)));
        for (w, a) in [("clip", ""), ("person", "../x"), ("item", "x"), ("pick", "1"), ("quick", "a b"), ("nope", "")] {
            assert_eq!(parse(w, a), None, "{w} {a}");
        }
    }
}
