//! An open clip as the pieces its page draws (ui/community_clip.slint): the clips next to it and the comments. No window here;
//! copy.rs hands the result over.
use super::clip::{threads, Chat, Side, Watch};
use super::draw::{ago, by, cell};
use super::feed::Card;
use super::pages::Cell;
use super::pics;
use crate::i18n::tr;
use crate::pagelook::{counted, length};
use crate::{CcMini, CcSaid, CoClip};

pub fn mini(c: &Card) -> CcMini {
    let mut x: CoClip = cell(&Cell::Clip(c.clone(), 0), 240, false, false);
    x.views = format!("{} · {}", x.views, ago(c.at)).into();
    CcMini { c: x, icon: pics::at(&c.icon, 24, 0.0) }
}

/// "More from Nova", "More Minecraft", "Popular on Echo"
pub fn heading(s: &Side, w: &Watch) -> String {
    let c = w.full.as_ref().map(|f| f.card.clone()).unwrap_or_default();
    let name = if c.by.name.is_empty() { &c.by.h } else { &c.by.name };
    match s.k.as_str() {
        "mine" => tr("More from {}").replace("{}", name),
        "game" => tr("More {}").replace("{}", &c.game),
        _ => tr("Popular on Echo"),
    }
}

/// `blocked` = people whose words I don't want to see
pub fn said(c: &Chat, signed: bool, blocked: &[String], by_likes: bool) -> Vec<CcSaid> {
    let shown: Vec<_> = c.said.iter().filter(|s| !blocked.contains(&s.by.h)).cloned().collect();
    threads(&shown, by_likes)
        .into_iter()
        .map(|(s, reply)| {
            let k = s.clip.clone().unwrap_or_default();
            let note = if !s.hidden.is_empty() {
                tr("A moderator hid this comment. Only you see it.")
            } else if s.clip.is_some() && k.id.is_empty() {
                tr("A clip that isn't public any more")
            } else {
                String::new()
            };
            CcSaid {
                id: s.id.to_string().into(),
                by: by(&s.by),
                text: s.text.clone().into(),
                when: ago(s.at).into(),
                likes: if s.likes > 0 { s.likes.to_string() } else { String::new() }.into(),
                liked: s.liked,
                reply,
                bare: !s.hidden.is_empty(),
                note: note.into(),
                can_delete: signed && (s.mine || c.owner),
                can_block: signed && c.owner && !s.mine,
                can_report: !s.mine,
                owner: s.owner,
                marks: crate::lib_badges::row(&s.marks),
                clip: if k.title.is_empty() { tr("Clip") } else { k.title }.into(),
                clip_pic: if k.id.is_empty() { -1 } else { pics::at(&k.pic, 320, 0.0) },
                clip_dur: length(k.dur).into(),
                clip_sub: [k.by, k.game].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ").into(),
                clip_id: k.id.into(),
            }
        })
        .collect()
}

/// how many comments there are, without the hidden ones
pub fn count(c: &Chat) -> String {
    match c.said.iter().filter(|s| s.hidden.is_empty()).count() {
        0 => String::new(),
        n => n.to_string(),
    }
}

/// "412 views · 2 days ago"
pub fn stats(c: &Card) -> String {
    format!("{} · {}", counted(c.views, "{} view", "{} views"), ago(c.at))
}

#[cfg(test)]
mod tests {
    use super::super::clip::Said;
    use super::super::feed::By;
    use super::*;

    #[test]
    fn whose_comment_may_be_deleted_blocked_and_reported() {
        let s = |id, h: &str, mine| Said { id, mine, at: id, by: By { h: h.into(), ..Default::default() }, ..Default::default() };
        let mut c = Chat { said: vec![s(1, "nova", false), s(2, "me", true), s(3, "bad", false)], ..Default::default() };
        let v = said(&c, true, &["bad".into()], false);
        assert_eq!(v.iter().map(|x| (x.by.h.to_string(), x.can_delete, x.can_block, x.can_report)).collect::<Vec<_>>(), [("me".into(), true, false, false), ("nova".into(), false, false, true)]);
        c.owner = true;
        assert!(said(&c, true, &[], false)[0].can_block, "on my clip I can block somebody");
        assert!(said(&c, false, &[], false).iter().all(|x| !x.can_delete && !x.can_block));
    }

    #[test]
    fn a_hidden_comment_is_not_counted() {
        let c = Chat { said: vec![Said { id: 1, hidden: "spam".into(), ..Default::default() }, Said { id: 2, ..Default::default() }], ..Default::default() };
        assert_eq!(count(&c), "1");
        assert!(said(&c, false, &[], false).iter().any(|x| x.bare));
        assert_eq!(count(&Chat::default()), "");
    }
}
