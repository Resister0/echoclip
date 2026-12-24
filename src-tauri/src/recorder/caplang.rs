//! Which language captions are written in. "Auto" lets whisper guess once per clip, out of a hundred, and noisy or short speech
//! ended up as Norwegian, Hawaiian or Korean (measured on 15 clips, 23 Dec 2026: clear voices were right every time, the wrong
//! guesses were 20-60 % sure). A guess that isn't sure now has to fit the person: the languages of Echo and of their system, and
//! English. How sure whisper is of its *words* is no help: Hawaiian nonsense got 0.96, the right English 0.85.

/// whisper's guess, from what it prints: "auto-detected language: da (p = 0.412345)"
pub(super) fn heard(stderr: &str) -> Option<(String, f64)> {
    let rest = stderr.split(r"auto-detected language: ").nth(1)?;
    let (code, rest) = rest.split_once(" (p = ")?;
    Some((code.trim().into(), rest.split(')').next()?.trim().parse().ok()?))
}

/// every language whisper can write; it stops at any other code
const KNOWN: &str = " en zh de es ru ko fr ja pt tr pl ca nl ar sv it id hi fi vi he uk el ms cs ro da hu ta no th ur hr bg lt la mi ml cy sk te fa lv bn sr az sl kn et mk br eu is hy ne mn bs kk sq sw gl mr pa si km sn yo so af oc ka be tg sd gu am yi lo uz fo ht ps tk nn mt sa lb my bo tl mg as tt haw ln ha ba jw su yue "; // English for everybody

/// what whisper takes noise and music for; hardly anyone speaks them in a game
const ODD: [&str; 14] = ["nn", "haw", "la", "cy", "jw", "mi", "sn", "yo", "br", "bo", "sa", "ln", "km", "su"];
/// languages whisper takes for each other
const NEAR: [&[&str]; 5] = [&["da", "no", "nn", "sv", "fo", "is"], &["de", "nl", "af", "lb", "yi"], &["es", "pt", "gl", "ca", "it", "ro"], &["cs", "sk", "pl", "sl", "hr", "sr", "bs"], &["ru", "uk", "be", "bg"]];

/// The language to write again in, None = the guess stays. `home` = the languages of Echo and of the system.
pub(super) fn instead(guess: &str, sure: f64, home: &[String]) -> Option<String> {
    let home: Vec<&String> = home.iter().filter(|h| !h.is_empty() && KNOWN.contains(&format!(" {h} "))).collect();
    let mine = |l: &str| l == "en" || home.iter().any(|h| *h == l);
    if mine(guess) || sure >= if ODD.contains(&guess) { 0.9 } else { 0.6 } {
        return None;
    }
    let near = NEAR.iter().find(|g| g.contains(&guess)).and_then(|g| home.iter().find(|h| g.contains(&h.as_str())));
    Some(near.or(home.iter().find(|h| **h != "en")).map_or_else(|| "en".into(), |h| h.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unsure_guess_has_to_fit_the_person() {
        let said = "whisper_full_with_state: auto-detected language: nn (p = 0.302614)\n\nmain: processing";
        assert_eq!(heard(said), Some(("nn".into(), 0.302614)));
        assert_eq!(heard("nothing"), None);
        let home = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let to = |g, p, h: &[&str]| instead(g, p, &home(h));
        // Echo and the system in English
        assert_eq!(to("nn", 0.3, &["en"]).as_deref(), Some("en"));
        assert_eq!(to("haw", 0.81, &["en"]).as_deref(), Some("en"));
        assert_eq!(to("sv", 0.45, &["en"]).as_deref(), Some("en"));
        // a clear voice in another language keeps it, also when Echo is in English
        assert_eq!((to("sv", 0.97, &["en"]), to("ko", 0.88, &["en"])), (None, None));
        // a Dane: unsure Norwegian is Danish; unsure English stays, that's common in games
        assert_eq!(to("no", 0.4, &["en", "da"]).as_deref(), Some("da"));
        assert_eq!((to("en", 0.25, &["da"]), to("da", 0.3, &["en", "da"])), (None, None));
        // a system language Echo has no pack for counts as well, one whisper doesn't know can't be picked
        assert_eq!((to("fi", 0.55, &["en", "fi"]), to("haw", 0.5, &["en", "xx"]).as_deref()), (None, Some("en")));
        // something far off goes to the person's own language
        assert_eq!(to("haw", 0.5, &["de", "de"]).as_deref(), Some("de"));
    }

    /// The whole way on real clips (copies!): CAPTION_CLIPS=<folder>, CLIPPER_WHISPER_CLI and CLIPPER_WHISPER_MODEL set. The
    /// languages stand in the log; here only how many words came out, never the words.
    #[test]
    #[ignore = "needs clips and a speech model"]
    fn captions_of_real_clips() {
        let dir = std::env::var("CAPTION_CLIPS").unwrap();
        let rec = crate::recorder::Recorder::new(crate::settings::Settings { clips_dir: dir.clone(), ..Default::default() });
        for f in std::fs::read_dir(dir).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "mp4")) {
            let n = rec.transcribe_in(&f.path().to_string_lossy(), "base", "auto", &["en".into()]).map(|w| w.len());
            println!("clip of {} MB: {n:?} words", f.metadata().map_or(0, |m| m.len() / 1_000_000));
        }
    }
}
