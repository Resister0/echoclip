//! Command matching: English ("echo clip it" / "echo clip that" / "echo clip this" in every language) and each
//! UI language's localized phrase.

use super::fold::fold_str;

/// Folded text split into lowercase words (punctuation and spacing drop out): "Echo, clip it!" -> ["echo", "clip", "it"].
pub(super) fn tokens(text: &str) -> Vec<String> {
    let f = fold_str(text);
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in f.chars() {
        if c.is_alphanumeric() {
            cur.push(c);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// English command words that may end "echo clip <end>" (whisper in other languages writes "clip that" as "klip
/// dat", "clip to", "клип that"...)
const EN_END: &[&str] = &["it", "that", "this", "to", "dat", "det", "id", "tat", "tad", "tis"];
/// "echo" as whisper hears it in any language
const EN_WAKE_EXACT: &[&str] = &[
    "echo", "eko", "ekko", "eco", "ecco", "eho", "ekho", "ego", "acho", "эко", "эхо", "еко", "ехо",
];
/// glued wake ("echoclipit", "ekoclipit"): split into wake + the rest
const EN_WAKE_PREFIX: &[&str] = &["echo", "eko", "ekko", "eco", "ecco", "eho", "эко", "еко"];

/// (is a clip verb, carries its object glued on: "clipit", "clipthat", "klippet", "клипет")
fn en_verb(tok: &str) -> (bool, bool) {
    if matches!(tok, "clip" | "clips" | "klip" | "klipp" | "клип") {
        return (true, false);
    }
    if let Some(r) = tok.strip_prefix("clipp") {
        if EN_END.contains(&r) || r == "et" {
            return (true, true);
        }
    }
    if let Some(r) = tok.strip_prefix("clip") {
        if EN_END.contains(&r) {
            return (true, true);
        }
    }
    if let Some(r) = tok.strip_prefix("klipp") {
        if EN_END.contains(&r) {
            return (true, true); // no bare "et": klippet is a Scandinavian noun
        }
    }
    if let Some(r) = tok.strip_prefix("klip") {
        if EN_END.contains(&r) {
            return (true, true);
        }
    }
    if let Some(r) = tok.strip_prefix("клип") {
        if EN_END.contains(&r) || r == "ет" || r == "ит" {
            return (true, true);
        }
    }
    (false, false)
}

/// The English command in any language: a wake word, up to two words in between ("echo go clip it", "echo oh no
/// clip that"), then a clip verb and optionally "it / that / this" (also glued: "echoclipit", "clipthat"). English
/// counts in every language, so a player with Echo in Spanish can still say "Echo clip it".
fn match_english(w: &[String]) -> Option<String> {
    let n = w.len();
    for i in 0..n {
        let tok = w[i].as_str();
        if EN_WAKE_EXACT.contains(&tok) {
            for gap in 0..3usize {
                let j = i + 1 + gap;
                if j >= n {
                    break;
                }
                let (is_v, fused) = en_verb(w[j].as_str());
                if !is_v {
                    continue;
                }
                if fused {
                    return Some(w[i..=j].join(" "));
                }
                if j + 1 < n && EN_END.contains(&w[j + 1].as_str()) {
                    return Some(w[i..=j + 1].join(" "));
                }
            }
        }
        for p in EN_WAKE_PREFIX {
            if tok.starts_with(p) && tok.len() > p.len() {
                let rest = &tok[p.len()..];
                let (is_v, fused) = en_verb(rest);
                if is_v {
                    if fused {
                        return Some(w[i].clone());
                    }
                    if i + 1 < n && EN_END.contains(&w[i + 1].as_str()) {
                        return Some(format!("{} {}", w[i], w[i + 1]));
                    }
                }
                break;
            }
        }
    }
    None
}

/// A word the way phrases are compared (phrases.rs): Echo's name and "clip" in every spelling whisper has for them are one word,
/// Japanese without its long vowels and small tsu
pub(super) fn plain_word(tok: &str) -> String {
    if EN_WAKE_EXACT.contains(&tok) {
        return "echo".into();
    }
    if en_verb(tok) == (true, false) {
        return "clip".into();
    }
    tok.chars().filter(|c| !matches!(c, 'ー' | 'っ')).collect()
}

/// One UI language's localized phrase: wake word(s), clip verb(s), object word(s) and optional articles (dets:
/// "save the clip" = det + clip noun) or filler words (fillers, at most two, between verb and object).
#[derive(Clone, Copy)]
struct Rule {
    wake: &'static [&'static str],
    wake_pairs: &'static [(&'static str, &'static str)],
    wake_prefixes: &'static [&'static str],
    verbs: &'static [&'static str],
    verbs_two: &'static [(&'static str, &'static str)],
    /// longest first, so "izveido" is tried before "izved"
    verb_prefixes: &'static [&'static str],
    /// how many letters a verb word may be heard wrong (5+ letters, same ending): "blipé" -> "clipe", "glipera" ->
    /// "clipea"; 0 = exact words only
    verb_fuzzy: u8,
    objects: &'static [&'static str],
    obj_prefixes: &'static [&'static str],
    obj_suffixes: &'static [&'static str],
    dets: &'static [&'static str],
    fillers: &'static [&'static str],
    clip_nouns: &'static [&'static str],
    object_first: bool,
}

impl Rule {
    const DEFAULT: Rule = Rule {
        wake: &[], wake_pairs: &[], wake_prefixes: &[], verbs: &[], verbs_two: &[], verb_prefixes: &[],
        verb_fuzzy: 0,
        objects: &[], obj_prefixes: &[], obj_suffixes: &[], dets: &[], fillers: &[],
        clip_nouns: &["clip", "klip"], object_first: false,
    };
}

static RULE_ES: Rule = Rule {
    wake: &["echo", "hecho", "eco", "eho", "ecco", "eclo"],
    wake_prefixes: &["echo", "eco"],
    verbs: &["clip", "clips", "clipe", "clipea", "clipei", "clipa", "cliper", "clipear", "clipar"],
    verb_prefixes: &["clip"],
    verb_fuzzy: 2,
    objects: &["eso", "esto", "ese", "esa", "aquel", "it", "that", "this"],
    dets: &["el", "la", "un", "una", "este", "ese", "aquel"],
    fillers: &["a", "al"],
    ..Rule::DEFAULT
};

static RULE_PT: Rule = Rule {
    wake: &["echo", "eco", "ecco", "eko"],
    wake_pairs: &[("e", "aku"), ("e", "acuo"), ("e", "aco"), ("e", "acu"), ("e", "co"), ("e", "ko")],
    wake_prefixes: &["echo", "eco"],
    verbs: &[
        "clip", "clips", "clipe", "clipei", "clipeia", "clipea", "salva", "salvo", "salve", "grava", "gravo", "grave",
    ],
    verb_prefixes: &["clip"],
    objects: &["isso", "isto", "it", "that", "this"],
    dets: &["o", "a", "os", "as", "um", "uma", "esse", "essa", "este", "esta"],
    fillers: &["ai", "a"],
    ..Rule::DEFAULT
};

static RULE_FR: Rule = Rule {
    wake: &["echo", "eco", "ecco"],
    wake_prefixes: &["echo", "eco"],
    verbs: &["clip", "clips", "enregistre", "enregistres", "sauvegarde", "sauvegardes"],
    verb_prefixes: &["clip"],
    objects: &["ca", "sa", "it", "that", "this"],
    dets: &["le", "la", "les", "un", "une", "ce", "cet", "cette", "mon", "ton"],
    ..Rule::DEFAULT
};

static RULE_DE: Rule = Rule {
    wake: &["echo", "eko", "ekko"],
    wake_prefixes: &["echo", "eko"],
    verbs: &["klipp", "klippt", "clipp", "mach", "mache", "speichere", "speicher", "clip", "clips"],
    verb_prefixes: &["clip"],
    objects: &["das", "it", "that", "this"],
    dets: &["der", "die", "das", "den", "dem", "ein", "eine", "einen", "einem", "einer"],
    ..Rule::DEFAULT
};

static RULE_IT: Rule = Rule {
    wake: &["ecco", "eco", "echo"],
    wake_prefixes: &["ecco", "eco", "echo"],
    verbs: &["clippa", "clip", "clips", "salva", "salvo", "salvi", "registra", "fai"],
    verb_prefixes: &["clip"],
    objects: &["questo", "questa", "it", "that", "this"],
    dets: &["il", "lo", "la", "i", "gli", "le", "un", "uno", "una", "quel", "quello", "quella"],
    ..Rule::DEFAULT
};

static RULE_NL: Rule = Rule {
    wake: &["ego", "echo", "eko", "eco", "ecco"],
    wake_prefixes: &["echo", "eko", "eco"],
    verbs: &["klip", "clip", "clips", "sla", "bewaard", "bewaar", "maak"],
    verb_prefixes: &["clip"],
    objects: &["dit", "dat", "die", "deze", "it", "that", "this"],
    dets: &["de", "het", "een", "die", "deze", "dit"],
    ..Rule::DEFAULT
};

static RULE_PL: Rule = Rule {
    wake: &["echo", "eho", "eko", "ekko"],
    wake_prefixes: &["echo", "eko"],
    verbs: &["zapisz", "nagraj", "klip", "clip", "klips", "clips"],
    verb_prefixes: &["klip", "clip"],
    objects: &["to", "tamto", "te", "it", "that", "this"],
    dets: &["ten", "ta", "te", "to", "jeden", "jedna"],
    ..Rule::DEFAULT
};

static RULE_CS: Rule = Rule {
    wake: &["echo", "echou", "jeho", "hecho", "eho", "eko", "ekko"],
    wake_prefixes: &["echo", "eko"],
    verbs: &["uloz", "ulos"],
    verb_prefixes: &["uloz", "ulos"],
    objects: &["to", "tohle", "klip", "klipp", "it", "that", "this", "dat"],
    obj_prefixes: &["to", "tento", "klip", "klipp"],
    dets: &["ten", "tenhle", "ta", "tu", "to", "tohle", "tento", "tuto"],
    ..Rule::DEFAULT
};

static RULE_DA: Rule = Rule {
    wake: &["ego", "echo", "eko", "ekko", "eku"],
    wake_prefixes: &["echo", "eko"],
    verbs: &["klip", "clip", "optag", "optage", "optager"],
    verbs_two: &[("op", "til")],
    verb_prefixes: &["clip"],
    objects: &["det", "dig", "dette"],
    dets: &["et", "en", "det", "den", "de", "dette", "denne"],
    fillers: &["i"],
    ..Rule::DEFAULT
};

static RULE_NO: Rule = Rule {
    wake: &["echo", "eko", "ekko", "akku", "akkur", "akkurat"],
    wake_prefixes: &["echo", "eko", "ekko"],
    verbs: &["lagre", "lag", "ta", "tar"],
    objects: &["klippet", "dette", "datte", "det", "denne"],
    obj_suffixes: &["klippet", "clipet"],
    dets: &["et", "en", "dette", "denne", "det", "den"],
    fillers: &["opp", "op"],
    ..Rule::DEFAULT
};

static RULE_SV: Rule = Rule {
    wake: &["echo", "eko", "ekko"],
    wake_prefixes: &["echo", "eko"],
    verbs: &["spara", "spela", "gor", "klipp", "klip", "clip"],
    objects: &["klippet", "det", "detta", "den", "it", "that", "this"],
    dets: &["ett", "en", "det", "den", "detta"],
    fillers: &["in"],
    ..Rule::DEFAULT
};

static RULE_TR: Rule = Rule {
    wake: &["eko", "ekko", "echo", "ekork"],
    wake_prefixes: &["echo", "eko"],
    verbs: &["kaydet", "kayded"],
    objects: &["clip", "klip", "kilibi", "klibi", "bunu", "sunu", "klipp"],
    obj_prefixes: &["klip", "clip", "klib", "kil", "kli", "bun", "sun"],
    object_first: true,
    ..Rule::DEFAULT
};

static RULE_RU: Rule = Rule {
    wake: &["эхо", "эха", "эко"],
    verbs: &["сохраняи", "сохрани", "запиши", "сделаи"],
    objects: &["это"],
    dets: &["этот", "эту", "это", "эти"],
    clip_nouns: &["clip", "klip", "клип", "кліп"],
    ..Rule::DEFAULT
};

static RULE_UK: Rule = Rule {
    wake: &["ехо", "эхо", "еко"],
    verbs: &["запиши", "збережи", "зроби", "зборожи"],
    objects: &["це"],
    dets: &["цеи", "цю", "це", "ци"],
    clip_nouns: &["clip", "klip", "клип", "кліп"],
    ..Rule::DEFAULT
};

static RULE_LT: Rule = Rule {
    wake: &["eho", "echo", "acho", "eko"],
    wake_prefixes: &["echo", "eho"],
    verbs: &["issaugok", "isaugok", "saugok", "klip", "clip"],
    verbs_two: &[("is", "saugok")],
    objects: &["tai", "is"],
    ..Rule::DEFAULT
};

static RULE_LV: Rule = Rule {
    wake: &["eho", "peko", "eco", "echo", "eko"],
    wake_prefixes: &["echo", "eko"],
    verbs: &["uznem", "izvedo", "izveido", "saglaba", "ieraksti", "ierak"],
    verb_prefixes: &["izveido", "saglaba", "uznem", "izved", "ierak"],
    objects: &["tu", "to", "klipu"],
    ..Rule::DEFAULT
};

static RULE_VI: Rule = Rule {
    wake: &["ekko", "ego", "ecco", "echo", "eco"],
    wake_prefixes: &["echo", "eco"],
    verbs: &["luu", "quay", "giu", "tao"],
    objects: &["nay", "lai"],
    ..Rule::DEFAULT
};

static RULE_HU: Rule = Rule {
    wake: &["ekho", "eko", "ekko", "echo", "ekor", "erko"],
    wake_prefixes: &["echo", "eko"],
    verbs: &["menzdel", "mentsdel", "mentsd", "vagt", "vagd"],
    objects: &["ezt", "azt", "kieszt"],
    dets: &["a", "az"],
    fillers: &["el", "ki"],
    ..Rule::DEFAULT
};

// "Echo, salvează clipul" / "Echo, înregistrează asta" (22 Dec 2026)
static RULE_RO: Rule = Rule {
    wake: &["echo", "eco", "eko", "ecou"],
    wake_prefixes: &["echo", "eko"],
    verbs: &["salveaza", "salveza", "salvez", "inregistreaza", "clip"],
    verb_prefixes: &["salveaza", "clip"],
    objects: &["asta", "acesta", "aceasta", "it", "that", "this"],
    dets: &["un", "acest"],
    ..Rule::DEFAULT
};

static RULE_FO: Rule = Rule {
    wake: &["echo", "eko", "ekko"],
    wake_prefixes: &["echo", "eko"],
    verbs: &["goym", "klipp", "clip"],
    verb_prefixes: &["klipp", "clip"],
    objects: &["tad", "hetta", "klippid"],
    ..Rule::DEFAULT
};

// 28 Dec 2026: "إيكو، احفظ المقطع". Whisper writes the hamza or leaves it out, and spells an English "clip it" with Arabic letters
static RULE_AR: Rule = Rule {
    wake: &["echo", "eko", "إيكو", "ايكو", "أيكو", "إكو", "اكو", "أكو", "إيكوا", "ايكوا"],
    wake_prefixes: &["echo", "eko"],
    verbs: &["احفظ", "إحفظ", "أحفظ", "احفض", "سجل", "سجّل", "كليب", "clip"],
    verb_prefixes: &["كليب", "clip"],
    objects: &["المقطع", "مقطع", "هذا", "هاذا", "هذه", "ذلك", "الكليب", "كليب", "إت", "ات", "ايت", "إيت", "ذات", "زات", "ذيس", "it", "that", "this"],
    ..Rule::DEFAULT
};

fn rule_for(lang: &str) -> Option<&'static Rule> {
    Some(match lang {
        "es" => &RULE_ES,
        "pt" => &RULE_PT,
        "fr" => &RULE_FR,
        "de" => &RULE_DE,
        "it" => &RULE_IT,
        "nl" => &RULE_NL,
        "pl" => &RULE_PL,
        "cs" => &RULE_CS,
        "da" => &RULE_DA,
        "no" => &RULE_NO,
        "sv" => &RULE_SV,
        "tr" => &RULE_TR,
        "ru" => &RULE_RU,
        "uk" => &RULE_UK,
        "lt" => &RULE_LT,
        "lv" => &RULE_LV,
        "vi" => &RULE_VI,
        "hu" => &RULE_HU,
        "fo" => &RULE_FO,
        "ro" => &RULE_RO,
        "ar" => &RULE_AR,
        _ => return None,
    })
}

fn is_clip_noun(tok: &str, rule: &Rule) -> bool {
    rule.clip_nouns.iter().any(|p| tok.starts_with(p))
}

fn obj_token_ok(tok: &str, rule: &Rule) -> bool {
    rule.objects.contains(&tok)
        || rule.obj_prefixes.iter().any(|p| tok.starts_with(p))
        || rule.obj_suffixes.iter().any(|s| tok.ends_with(s))
        || is_clip_noun(tok, rule)
}

/// the object word(s) at `seq[p]`: 2 = article + clip noun ("el clip", "o clipe"), 1 = object word, 0 = none
fn obj_at(seq: &[&str], p: usize, rule: &Rule) -> usize {
    if p >= seq.len() {
        return 0;
    }
    let tok = seq[p];
    if rule.dets.contains(&tok) && p + 1 < seq.len() && is_clip_noun(seq[p + 1], rule) {
        return 2;
    }
    if obj_token_ok(tok, rule) {
        1
    } else {
        0
    }
}

/// Whether `a` and `b` are at most `max` single-letter edits apart (insert, delete, replace): whisper hears "clipea"
/// as "glipera" / "glepea" and "clipe" as "blipé" / "clave" (19 Dec 2026).
pub(super) fn edit_close(a: &str, b: &str, max: usize) -> bool {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > max {
        return false;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1];
        let mut row_min = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let v = (prev[j] + if ca == cb { 0 } else { 1 }).min(prev[j + 1] + 1).min(cur[j] + 1);
            cur.push(v);
            row_min = row_min.min(v);
        }
        if row_min > max {
            return false;
        }
        prev = cur;
    }
    prev[b.len()] <= max
}

/// (tokens used, object already glued onto the verb) at `seq[p]`: "optag" = 1, "op til" = 2, "izveidoklipu" = 1 + glued
fn verb_at(seq: &[&str], p: usize, rule: &Rule) -> (usize, bool) {
    if p >= seq.len() {
        return (0, false);
    }
    let tok = seq[p];
    if p + 1 < seq.len() && rule.verbs_two.iter().any(|&(a, b)| a == tok && b == seq[p + 1]) {
        return (2, false);
    }
    if rule.verbs.contains(&tok) {
        return (1, false);
    }
    for pre in rule.verb_prefixes {
        if tok.starts_with(pre) && tok.len() > pre.len() {
            let rest = &tok[pre.len()..];
            if obj_token_ok(rest, rule) {
                return (1, true);
            }
        }
    }
    // a misheard verb word: 5+ letters, at most one letter more or less, keeping the same verb ending (so English
    // "clipped" is not "clipea")
    if rule.verb_fuzzy > 0 {
        let n = tok.chars().count();
        let last = tok.chars().last();
        if n >= 5 && rule.verbs.iter().any(|v| {
            v.chars().count() >= 5 && v.chars().count().abs_diff(n) <= 1 && v.chars().last() == last
                && edit_close(tok, v, rule.verb_fuzzy as usize)
        }) {
            return (1, false);
        }
    }
    (0, false)
}

/// a wake at `w[i]`: (words it takes, rest of a glued wake such as "echoclipit" -> "clipit")
fn wake_at<'a>(w: &'a [String], i: usize, rule: &Rule) -> Option<(usize, Option<&'a str>)> {
    let tok = w[i].as_str();
    if i + 1 < w.len() && rule.wake_pairs.iter().any(|&(a, b)| a == tok && b == w[i + 1].as_str()) {
        return Some((2, None));
    }
    if rule.wake.contains(&tok) {
        return Some((1, None));
    }
    for p in rule.wake_prefixes {
        if tok.starts_with(p) && tok.len() > p.len() {
            return Some((1, Some(&tok[p.len()..])));
        }
    }
    None
}

/// tokens used by "verb [up to two fillers] object" (or "object [fillers] verb" in Turkish) at the start of `seq`, or 0
fn command(seq: &[&str], rule: &Rule) -> usize {
    let (vc, fused) = verb_at(seq, 0, rule);
    if vc > 0 {
        if fused {
            return vc;
        }
        let mut p = vc;
        let mut skipped = 0;
        while p < seq.len() && skipped < 2 && rule.fillers.contains(&seq[p]) {
            p += 1;
            skipped += 1;
        }
        let olen = obj_at(seq, p, rule);
        if olen > 0 {
            return p + olen;
        }
    }
    if rule.object_first {
        let olen = obj_at(seq, 0, rule);
        if olen > 0 {
            let mut p = olen;
            let mut skipped = 0;
            while p < seq.len() && skipped < 2 && rule.fillers.contains(&seq[p]) {
                p += 1;
                skipped += 1;
            }
            let (vc, _) = verb_at(seq, p, rule);
            if vc > 0 {
                return p + vc;
            }
        }
    }
    0
}

fn match_lang(w: &[String], rule: &Rule) -> Option<String> {
    let n = w.len();
    for i in 0..n {
        let Some((wake_len, synth)) = wake_at(w, i, rule) else { continue };
        if let Some(s) = synth {
            // the rest of the glued wake counts as the wake word; the words after it follow as usual
            let mut seq: Vec<&str> = Vec::with_capacity(n - i);
            seq.push(s);
            seq.extend(w[i + 1..].iter().map(String::as_str));
            let consumed = command(&seq, rule);
            if consumed > 0 {
                return Some(w[i..=i + consumed - 1].join(" "));
            }
        } else {
            let seq: Vec<&str> = w[i + wake_len..].iter().map(String::as_str).collect();
            let consumed = command(&seq, rule);
            if consumed > 0 {
                return Some(w[i..=i + wake_len + consumed - 1].join(" "));
            }
        }
    }
    None
}

const JA_ACTIONS: &[&str] = &[
    "くりぷして", "くりぷしろ", "くりぷせよ", "くりぷと", "くりぷいと",
    "ほぞんして", "ほぞんしろ", "ほぞんせよ",
    "保存して", "保存しろ", "保存せよ",
    "clipit", "clipthat", "clipthis",
];

/// Japanese text folded and squeezed: punctuation, ー and small っ dropped, so エコー、クリップして -> えこくりぷして
fn ja_compact(text: &str) -> String {
    let f = fold_str(text);
    let mut out = String::new();
    for c in f.chars() {
        if c == 'ー' || c == 'っ' {
            continue;
        }
        if c.is_alphanumeric() {
            out.push(c);
        }
    }
    out
}

/// "えこ" / "えっこ" + an action ("くりぷして", "ほぞんして", "保存して", "clipit"...) within four spare characters
fn match_ja(text: &str) -> Option<String> {
    let c = ja_compact(text);
    for wake in ["えこ", "えっこ"] {
        if !c.starts_with(wake) {
            continue;
        }
        let mut rest = &c[wake.len()..];
        if rest.starts_with('う') || rest.starts_with('ー') {
            if let Some(ch) = rest.chars().next() {
                rest = &rest[ch.len_utf8()..];
            }
        }
        for act in JA_ACTIONS {
            if rest.ends_with(act) && rest.chars().count() - act.chars().count() <= 4 {
                return Some(c.clone());
            }
        }
    }
    None
}

/// The clip command in what was said, if any. English ("echo clip it" / "echo clip that" / "echo clip this",
/// "echoclipit"...) counts in every language; otherwise `lang` picks the localized phrase (the caller passes the
/// code already normalized by recorder::voice_lang; any unknown code still accepts English, as the prototype does).
/// Returns the matched words joined, so logging it never logs the rest of what was said.
pub fn clip_command(text: &str, lang: &str) -> Option<String> {
    let w = tokens(text);
    let en = match_english(&w);
    if lang == "en" {
        if en.is_some() {
            return en;
        }
        if text.chars().any(|c| ('\u{3040}'..='\u{30ff}').contains(&c)) {
            return match_ja(text);
        }
        return None;
    }
    if en.is_some() {
        return en;
    }
    if lang == "ja" {
        return match_ja(text);
    }
    let rule = rule_for(lang)?;
    match_lang(&w, rule)
}

/// Does this text say the clip command (English in any language, or `lang`'s localized phrase)?
pub fn is_clip_command(text: &str, lang: &str) -> bool {
    clip_command(text, lang).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hears_the_clip_command() {
        for s in [
            "Echo clip it", "echo clip that", "Echo, clip this!", "ECHO CLIP IT.", "Echo go clip it",
            "echo oh no clip that", "echoclipit", "EchoClip that", "echoclip this", "Echo clipthat",
            "echo clipit", "Okay Echo, clip it.", "echo clips that",
        ] {
            assert!(is_clip_command(s, "en"), "should match: {s}");
        }
        for s in [
            "", "echo", "echo clip", "clip it", "echo clip them", "echo one two three clip it",
            "echo clicked it", "echo clipped it", "please clip that", "the echo clipped it",
        ] {
            assert!(!is_clip_command(s, "en"), "should not match: {s}");
        }
        assert_eq!(clip_command("Okay, Echo, go clip that now!", "en").as_deref(), Some("echo go clip that"));
        assert_eq!(clip_command("EchoClipIt", "en").as_deref(), Some("echoclipit"));
        // a language with no rule yet only takes the English command
        assert!(is_clip_command("Echo clip it", "xx"));
        assert!(!is_clip_command("hola", "xx"));
    }

    /// Every phrase whisper heard in the 19 Dec 2026 probes fires in its own language; the English phrase
    /// (and what whisper makes of it in each language) fires in all 21 languages.
    #[test]
    fn hears_localized_commands_in_their_language() {
        let pos: &[(&str, &[&str])] = &[
            ("es", &["hecho, clipe a eso.", "He hecho, clipé a esto.", "Eco, clip that.", "ecoclipit",
                 "¡Eco! ¡Clipea eso!", "Eco, clipé eso.", "Eco clipeso.", "Eco, clipé a eso.", "Echo, blipé a eso.",
                 "ecó clipa eso.", "eclo clipe eso.", "eclo cliper eso.", "Eco, glipera eso.", "¡Eco! ¡Clipa eso!",
                 "¡Eco, clave a eso!", "¡Eco! ¡Glepea eso!"]),
            ("pt", &["É aku, clipei aí isso!", "É acuo, salvo o clipe!", "Éco, salve esse clipe!", "Echo Clip It.",
                 "Echo. Clip that."]),
            ("fr", &["Eco Clipsa.", "Eco, enregistre le clip.", "Écho, sauvegarde le clip.", "Echo Clippet.",
                 "Echo, clip that."]),
            ("de", &["ECHO klippt das!", "Echo, mach einen Clip!", "Echo Clipit", "Echo, Clip that.",
                 "Echo, clipp das.", "Echo, clipp das"]),
            ("it", &["Ecco, clippa questo!", "Ecco, salva il clip.", "ecco, registra questo", "Ecco, fai un clip",
                 "ecco clip it", "ecco, clip that"]),
            ("nl", &["Ego, klip dit!", "Ego, sla de clip op.", "Ego bewaard dit!", "Echo Clip It.", "Echo, klip dat!"]),
            ("pl", &["Echo zapisz klip.", "Echo, nagraj to!", "Eho, nagraj klipp.", "Ekoklipit", "Eko, klip to."]),
            ("cs", &["Echo, ulošto.", "Jeho ulošklipp.", "Echo, uloš klip.", "Jeho uloštou.", "Echou, uloš tohle.",
                 "Jeho uloštentoklip.", "Hej, hecho, ulošto.", "Jeho uloš tohne.", "Echo Clipit.", "Eko, klip dát."]),
            ("da", &["Ego, klip det her.", "Ego, klip dig her.", "Ego, optage i klipp.", "Ego, op til et klipp.",
                 "Ego, op til det her klipp.", "Ego, klip det her.", "Ego, klip dig her.", "Ego, optage i klipp.",
                 "Ego, op til et klipp.", "Ego, op til det her klipp.", "Echo Clippet.", "Ego, klip dat!",
                 "Echo cliptis."]),
            ("no", &["Eko, lagre klippet.", "Ekko, ta opp dette.", "Akku lag reklippet.", "Akkurat ta opp dette.",
                 "Akkurat ta op datte.", "Eko, lagre klippet.", "Ekko, ta opp dette.", "Akku lag reklippet.",
                 "Akkurat ta opp dette.", "Akkurat ta op datte.", "Echo Clipit.", "Eko, klip det!",
                 "Echo clip this."]),
            ("sv", &["Echo. Spara klippet.", "Eko gör ett klipp.", "Echo. Spela in klippet.", "Echo Clippet.",
                 "Eko, klipp det."]),
            ("tr", &["Eko clip kaydet.", "Ekko kaydet şunu.", "Ekork kilibi kaydet.", "Ekko, bunu kaydet.",
                 "Eko, klip that.", "Eko Clipit."]),
            ("ru", &["Эхо, сохраняй клип!", "Эха, запиши это.", "Эхо, запиши клип.", "Эха, сделай клип!",
                 "Эко клипет.", "Эко, клип that!"]),
            ("uk", &["Ехо, запиши це.", "Ехо, збережи це.", "ехо, зборожи кліп.", "Эхо, зроби кліп.", "EkoClipit.",
                 "Eko, clip that."]),
            ("lt", &["Eho, iš saugok klipa.", "Eho, iš saugok tai.", "Eko clipit.", "Eko, klip that.", "Eko klip įs."]),
            ("lv", &["Peko uzņem klipu?", "Ečo uzņem klipu.", "Ećo saglaba klipu.", "Eho izvedo klipu!",
                 "Ečo izveidoklipu.", "Eko Clipit.", "Eko, klip tād.", "Eko kliptis!", "Echo, izveido klipu.",
                 "Echo, izveido klipu"]),
            ("vi", &["Ekko, lưu clip này!", "Ego, quay clip này!", "Echo Clip It.", "Ecco, clip that."]),
            ("hu", &["Ekho, menzdel a klipet.", "Ekho, vágt ki ezt.", "Eko, vágt kieszt!", "Eko Clipit.",
                 "Eko, kliptát."]),
            ("fo", &["Echo, goym klippið.", "Echo, klipp tað.", "Eko Clipit.", "Echo, clip that.", "Echo clip this.",
                 "Echo, goym klippið.", "Echo, klipp tað."]),
            ("ro", &["Echo, salvează clipul.", "Eco, salvează asta!", "Echo, înregistrează asta.", "Ecou, salvează clipul",
                 "Echo, salvează un clip.", "Eko clip it."]),
            ("ar", &["إيكو، احفظ المقطع.", "ايكو احفظ هذا", "أيكو، احفظ هذا المقطع!", "Echo، احفظ المقطع.", "إيكو سجل المقطع", "ايكو كليب إت", "Eko clip it."]),
            ("ja", &["エコー、クリップして", "エコー、保存して。", "えこう、今のをクリップして", "エコークリプト。", "エコ、clip that."]),
        ];
        for &(lang, items) in pos {
            for s in items {
                assert!(is_clip_command(s, lang), "should match in {lang}: {s}");
            }
        }
        let en_pos: &[&str] = &["Echo clip it", "echo clip that", "Echo, clip this!", "ECHO CLIP IT.", "Echo go clip it",
             "echo oh no clip that", "echoclipit", "EchoClip that", "echoclip this", "Echo clipthat", "echo clipit",
             "Okay Echo, clip it.", "echo clips that", "EchoClipIt", "Echo Clip It!", "Echo. Clip this.",
             "Echo, clip it.", "Echo, clip that."];
        let langs = ["en", "es", "pt", "fr", "de", "it", "nl", "pl", "cs", "da", "no", "sv", "tr", "ru", "uk", "lt", "lv", "vi", "hu", "fo", "ro", "ar", "ja"];
        for s in en_pos {
            for lang in langs {
                assert!(is_clip_command(s, lang), "English should match in {lang}: {s}");
            }
        }
        // the English phrase decoded with -l <lang> / tiny.en
        let decoded: &[(&str, &[&str])] = &[
            ("es", &["ecoclipit", "Eco, clip that.", "Echo Clip It."]),
            ("pt", &["Echo Clip It.", "Echo. Clip that."]),
            ("fr", &["Echo Clippet.", "Echo, clip that."]),
            ("de", &["Echo Clipit", "Echo, Clip that."]),
            ("it", &["ecco clip it", "ecco, clip that"]),
            ("nl", &["Echo Clip It.", "Echo, klip dat!"]),
            ("pl", &["Ekoklipit", "Eko, klip to."]),
            ("cs", &["Echo Clipit.", "Eko, klip dát."]),
            ("tr", &["Eko Clipit.", "Eko, klip that."]),
            ("sv", &["Echo Clippet.", "Eko, klipp det."]),
            ("uk", &["EkoClipit.", "Eko, clip that."]),
            ("vi", &["Echo Clip It.", "Ecco, clip that."]),
            ("hu", &["Eko Clipit.", "Eko, kliptát."]),
            ("ru", &["Эко клипет.", "Эко, клип that!"]),
            ("ja", &["エコークリプト。", "エコ、clip that."]),
        ];
        for &(lang, items) in decoded {
            for s in items {
                assert!(is_clip_command(s, lang), "English decoded should match in {lang}: {s}");
            }
        }
    }

    /// Talk that merely mentions Echo / the clip never fires, in any of the 23 languages (each negative is
    /// checked against its own language and every other one).
    #[test]
    fn ignores_other_talk_in_every_language() {
        let neg: &[(&str, &[&str])] = &[
            ("en", &["", "echo", "echo clip", "clip it", "echo clip them", "echo one two three clip it",
                 "echo clicked it", "echo clipped it", "please clip that", "the echo clipped it"]),
            ("es", &["El eco del clip está muy fuerte.", "He hecho mira ese clip.", "hecho a funclo.",
                 "He hecho guarda el clip.",
                 "de que saqué mi propio launch, que en ese momento no era público, todos empezaron a sacar",
                 "que vias como en la disco. Esto lo puedes instalar de las vigas, todo directo y adiós.",
                 "de esa mi contenido, pues la youtube donde su mi nuevo video dice mi...",
                 "No te creo. Inténtalo tu misma. Va a saber.", "Deviste usar tu poder alpha para echarlo.",
                 "Se te cayó el bastón. Aquí tienes.", "¡Vamos a hacer un poco de fuerza!"]),
            ("pt", &["O éco do clipe ficou estranho.", "Éco, olha esse clipe.", "E aí, Echo? Drava isso!"]),
            ("fr", &["l'écot du clip est bizarre.", "Ecoute, regarde ce clip.", "ECO Faire Clip."]),
            ("de", &["Das Echo im Klip ist komisch.", "Echo, show dir den Kripp an!", "Also, nimm das auf."]),
            ("it", &["L'ecco del clip estrano.", "ecco, guarda quel clip"]),
            ("nl", &["De ego in de clip is raar.", "Ego, kijk naar die klip.", "Ego, maak een klik."]),
            ("pl", &["Echo w klipie brzmi dziwnie.", "Echo, zobacz ten klipp.", "Eho, skli pójto!"]),
            ("cs", &["Eko v klipu zní děvně.", "Jeho ostříhýto.", "Chodělý klip.", "Chou podívej na ten klip.",
                 "Gloš ten klip."]),
            ("da", &["Ekoet i klippet lyder underligt.", "Ikke uglipte.", "Ikke ugen klippet.", "Ego, se de klippe.",
                 "Ikke, så i klip er det."]),
            ("no", &["Echo i klippet høres rett ut.", "Akkur, se på det clipet.", "Eko, klitte."]),
            ("sv", &["Ekot i klippet låter konstigt.", "Echo. Titta på det klippet.", "Eko klippteja."]),
            ("tr", &["Filip teki yankı garip.", "Eko, Şuki libe bak.", "Eko Kulipav.", "Ekor, kilibi kaydet."]),
            ("ru", &["Эхо в клипе звучит странно.", "Эхо. Посмотри этот клип."]),
            ("uk", &["Ехо в кліпі звучить дивно.", "Эхо, подивись цей кліп."]),
            ("lt", &["Eho klipsę skambakistai.", "Eho, po žurekii ta klipa.", "Acho padarik klippa.",
                 "Acho yra šik klipe."]),
            ("lv", &["Eho klipa izklausās dīvaini.", "Peihau paskati esu stoklipu.", "Peeko suglbak lipo."]),
            ("vi", &["Tiếng vang trong clip nghe lạ.", "Echo, xem clip đó đi."]),
            ("hu", &["A klipben az echó furán hangzik.", "Echo, nézd meg azt a klipet.", "Eköz, képpet menszsd el.",
                 "Érkó menj de lesz!"]),
            ("ro", &["Ecoul din clip sună ciudat.", "Echo, uită-te la clipul ăla.", "Am salvat clipul ieri.",
                 "Echo, șterge clipul."]),
            ("ar", &["الإيكو في المقطع غريب.", "إيكو، شوف هذا المقطع.", "حفظت المقطع أمس.", "إيكو، احذف المقطع.", "احفظ المقطع"]),
            ("ja", &["クリップの中の笑顔が変だよ。", "エコ、あのクリップ見て。", "エコ、クリップ"]),
        ];
        let langs = ["en", "es", "pt", "fr", "de", "it", "nl", "pl", "cs", "da", "no", "sv", "tr", "ru", "uk", "lt", "lv", "vi", "hu", "fo", "ro", "ar", "ja"];
        for &(src, items) in neg {
            for s in items {
                for lang in langs {
                    assert!(!is_clip_command(s, lang), "should not match in {lang} (negative from {src}): {s}");
                }
            }
        }
    }
}
