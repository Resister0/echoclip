//! Where the emoji stand in a line of text. Echo's text drawing leaves a gap for a colour emoji, so ui/emoji.slint lays a small
//! picture over each gap; this says which gaps there are. No window here.

/// one emoji: the text before it, the text up to and with it (the difference is the gap), and the sign to draw
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub before: String,
    pub upto: String,
    pub sign: char,
    /// where its line may start, when the text goes on over several lines: one for every word up to its own
    pub starts: Vec<Start>,
}

/// a word a line can start with: the text through the word before it, through this word, and from this word to the emoji
#[derive(Clone, Debug, PartialEq)]
pub struct Start {
    pub prev: String,
    pub thru: String,
    pub rest: String,
}

/// no line on screen holds more words than this
const WORDS: usize = 40;

/// `at` = the emoji's place in `c`
fn starts(c: &[char], at: usize) -> Vec<Start> {
    let firsts: Vec<usize> = (0..=at).filter(|&i| !c[i].is_whitespace() && (i == 0 || c[i - 1].is_whitespace())).collect();
    let part = |a: usize, b: usize| c[a..b].iter().collect::<String>();
    let word_end = |i: usize| (i..c.len()).find(|&k| c[k].is_whitespace()).unwrap_or(c.len());
    firsts.iter().skip(firsts.len().saturating_sub(WORDS)).map(|&i| Start { prev: part(0, i).trim_end().into(), thru: part(0, word_end(i)), rest: part(i, at) }).collect()
}

/// more than this in one line isn't a title any more
const MOST: usize = 12;

/// signs that are colour pictures without being asked for it; the others around them (a tick, a star outline) are plain text
const COLOUR: &str = "⌚⌛⏩⏪⏫⏬⏰⏳☔☕♿⚓⚡⚪⚫⚽⚾⛄⛅⛎⛔⛪⛲⛳⛵⛺⛽✅✊✋✨❌❎❓❔❕❗➕➖➗➰➿⬛⬜⭐⭕";

fn tone(c: char) -> bool {
    ('\u{1f3fb}'..='\u{1f3ff}').contains(&c)
}
fn picture(c: char, next: Option<&char>) -> bool {
    match c {
        // two of these make a flag, which the font only has as a pair
        '\u{1f1e6}'..='\u{1f1ff}' => false,
        '\u{1f000}'..='\u{1faff}' => !tone(c),
        '\u{2190}'..='\u{2bff}' => COLOUR.contains(c) || next == Some(&'\u{fe0f}'),
        _ => false,
    }
}

pub fn find(text: &str) -> Vec<Spot> {
    if text.is_ascii() {
        return vec![];
    }
    let c: Vec<char> = text.chars().collect();
    let (mut out, mut i) = (vec![], 0);
    while i < c.len() && out.len() < MOST {
        if !picture(c[i], c.get(i + 1)) {
            i += 1;
            continue;
        }
        // what belongs to it: a skin colour, "as a picture", and the ones joined on (a family, a job)
        let mut end = i + 1;
        while end < c.len() {
            if c[end] == '\u{fe0f}' || tone(c[end]) {
                end += 1;
            } else if c[end] == '\u{200d}' && end + 1 < c.len() {
                end += 2;
            } else {
                break;
            }
        }
        out.push(Spot { before: c[..i].iter().collect(), upto: c[..end].iter().collect(), sign: c[i], starts: starts(&c, i) });
        i = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::find;

    #[test]
    fn every_colour_picture_in_a_title_is_found() {
        let f = |s: &str| find(s).into_iter().map(|x| (x.before, x.upto, x.sign)).collect::<Vec<_>>();
        assert_eq!(f("Ou shi 😭 (edit)"), [("Ou shi ".into(), "Ou shi 😭".into(), '😭')]);
        assert_eq!(f("🔥🔥").len(), 2);
        // a heart asked for as a picture, a thumb with a skin colour, a family: one picture each
        assert_eq!(f("❤\u{fe0f}!").len(), 1);
        assert_eq!(f("👍🏽 ok"), [("".into(), "👍🏽".into(), '👍')]);
        assert_eq!(f("👨\u{200d}👩\u{200d}👧 x").len(), 1);
        assert_eq!(find(&"😂".repeat(80)).len(), 12);
    }

    #[test]
    fn a_line_can_start_with_every_word_up_to_the_emoji() {
        let s = &find("last one 💀 no way")[0].starts;
        let got: Vec<_> = s.iter().map(|x| (x.prev.as_str(), x.thru.as_str(), x.rest.as_str())).collect();
        assert_eq!(got, [("", "last", "last one "), ("last", "last one", "one "), ("last one", "last one 💀", "")]);
        // glued to a word: the whole word goes to the next line together
        let s = &find("so good🔥🔥 ok")[1].starts;
        assert_eq!((s.len(), s[1].thru.as_str(), s[1].rest.as_str()), (2, "so good🔥🔥", "good🔥"));
        assert_eq!(find(&("a ".repeat(200) + "🔥"))[0].starts.len(), 40);
    }

    #[test]
    fn plain_text_stays_text() {
        for s in ["Ace", "5 ✓ done", "★ 1v4", "Größe → 2", "日本語のタイトル", "🇩🇰"] {
            assert!(find(s).is_empty(), "{s}");
        }
    }
}
