//! Tests for Echo Clip It: the command matcher in 21 languages, the loudness VAD, test mode and the global buffers.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use super::listen::{frame16, level_db, Listen, Vad, MAX_FRAMES};
use super::test::{test_cancel, test_claim, test_report, test_report_from, test_take, test_tick, Test, GEN, TEST, TESTING};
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
    let langs = ["en", "es", "pt", "fr", "de", "it", "nl", "pl", "cs", "da", "no", "sv", "tr", "ru", "uk", "lt", "lv", "vi", "hu", "fo", "ja"];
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

/// Talk that merely mentions Echo / the clip never fires, in any of the 21 languages (each negative is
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
        ("ja", &["クリップの中の笑顔が変だよ。", "エコ、あのクリップ見て。", "エコ、クリップ"]),
    ];
    let langs = ["en", "es", "pt", "fr", "de", "it", "nl", "pl", "cs", "da", "no", "sv", "tr", "ru", "uk", "lt", "lv", "vi", "hu", "fo", "ja"];
    for &(src, items) in neg {
        for s in items {
            for lang in langs {
                assert!(!is_clip_command(s, lang), "should not match in {lang} (negative from {src}): {s}");
            }
        }
    }
}

fn sine(rate: u32, ms: usize, amp: f32) -> Vec<f32> {
    (0..(rate as usize * ms / 1000))
        .map(|i| (i as f32 * 2.0 * std::f32::consts::PI * 440.0 / rate as f32).sin() * amp)
        .collect()
}

#[test]
fn resamples_a_20ms_block_to_320_samples() {
    for rate in [48000u32, 44100, 32000, 16000] {
        let block = sine(rate, 20, 0.5);
        let f = frame16(&block, rate);
        assert_eq!(f.len(), 320, "rate {rate}");
        assert!(f.iter().any(|&s| s > 5000), "rate {rate}: loud enough ({:?})", &f[..8]);
    }
}

fn run(vad: &mut Vad, out: &mut Vec<Vec<i16>>, frame: &[i16], n: usize) {
    let db = level_db(frame);
    for _ in 0..n {
        if let Some(u) = vad.step(db, frame) {
            out.push(u);
        }
    }
}

#[test]
fn vad_finds_speech_between_silence_and_ignores_a_click() {
    let mut vad = Vad::default();
    let silence = vec![0i16; 320];
    let loud: Vec<i16> = (0..320)
        .map(|i| ((i as f32 * 2.0 * std::f32::consts::PI * 300.0 / 16000.0).sin() * 6000.0) as i16)
        .collect();
    let mut out = Vec::new();
    run(&mut vad, &mut out, &silence, 50); // 1 s room tone
    run(&mut vad, &mut out, &loud, 1); // a single click: not speech
    run(&mut vad, &mut out, &silence, 50);
    assert!(out.is_empty(), "a single loud frame is not speech");
    run(&mut vad, &mut out, &loud, 40); // 0.8 s "speech"
    run(&mut vad, &mut out, &silence, 40); // 0.8 s quiet
    assert_eq!(out.len(), 1, "one utterance");
    let frames = out[0].len() / 320;
    assert!((40..=60).contains(&frames), "the speech plus pre-roll, got {frames} frames");
}

#[test]
fn test_mode_hears_one_utterance_and_reports_it() {
    let arm = |heard: bool, secs: i64| {
        *TEST.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Test { deadline: Instant::now() + Duration::from_secs(secs.unsigned_abs()), heard, done: None });
        TESTING.store(true, Ordering::SeqCst);
    };
    // nothing said before the deadline: ends with an empty transcript
    arm(false, 5);
    test_tick();
    assert!(TESTING.load(Ordering::SeqCst), "still listening before the deadline");
    assert!(test_take().is_none());
    {
        let mut g = TEST.lock().unwrap();
        g.as_mut().unwrap().deadline = Instant::now() - Duration::from_millis(1);
    }
    test_tick();
    assert!(!TESTING.load(Ordering::SeqCst));
    assert_eq!(test_take(), Some(Ok(String::new())));
    assert!(test_take().is_none());

    // the first utterance is the test's; once it's on its way to whisper the deadline doesn't cut it off
    arm(false, 5);
    assert!(test_claim());
    assert!(!test_claim(), "a second utterance during the test is dropped");
    assert!(TESTING.load(Ordering::SeqCst));
    {
        let mut g = TEST.lock().unwrap();
        g.as_mut().unwrap().deadline = Instant::now() - Duration::from_millis(1);
    }
    test_tick();
    assert!(TESTING.load(Ordering::SeqCst), "waiting for whisper's answer");
    let gen = GEN.load(Ordering::SeqCst);
    assert!(!test_report_from(gen.wrapping_sub(1), Ok("from an older test")));
    assert!(TESTING.load(Ordering::SeqCst), "a stale answer doesn't end the test");
    assert!(test_report(Ok("Okay Echo, clip it.")));
    assert!(!test_report(Ok("echo clip that")), "only the first answer belongs to the test");
    let got = test_take().unwrap().unwrap();
    assert_eq!(got, "Okay Echo, clip it.");
    assert!(is_clip_command(&got, "en"));
    assert!(!TESTING.load(Ordering::SeqCst));
    assert!(test_take().is_none());

    // whisper's error comes back as the test's answer, not as a normal log line
    arm(false, 5);
    assert!(test_claim());
    assert!(test_report(Err::<&str, &str>("speech recognition failed - see the log")));
    assert_eq!(test_take(), Some(Err("speech recognition failed - see the log".into())));
    assert!(test_take().is_none());
    test_cancel();
}

#[test]
fn a_short_tap_does_not_reach_whisper() {
    let mut vad = Vad::default();
    let silence = vec![0i16; 320];
    let loud = vec![9000i16; 320];
    let mut out = Vec::new();
    run(&mut vad, &mut out, &silence, 50);
    run(&mut vad, &mut out, &loud, 2); // 40 ms: a click, a keyboard tap or a mouse button
    run(&mut vad, &mut out, &silence, 40);
    assert!(out.is_empty(), "a 40 ms tap is not speech");
    // and the next real utterance still comes through
    run(&mut vad, &mut out, &loud, 40);
    run(&mut vad, &mut out, &silence, 40);
    assert_eq!(out.len(), 1, "speech after the tap");
}

#[test]
fn vad_cuts_at_five_seconds() {
    let mut vad = Vad::default();
    let silence = vec![0i16; 320];
    let loud = vec![9000i16; 320];
    let mut out = Vec::new();
    run(&mut vad, &mut out, &silence, 30);
    run(&mut vad, &mut out, &loud, MAX_FRAMES + 10);
    assert_eq!(out.len(), 1, "a long loud stretch is sent at the 5 s cap");
    assert_eq!(out[0].len(), MAX_FRAMES * 320);
}

#[test]
fn buffers_reset_and_feed_is_gated_and_capped() {
    // this test owns the global voice buffers; no listener threads are started
    ON.store(false, Ordering::Relaxed);
    *LANG.lock().unwrap_or_else(|e| e.into_inner()) = String::new();
    *MIC_NAME.lock().unwrap_or_else(|e| e.into_inner()) = String::new();
    *LISTEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    INPUT.lock().unwrap_or_else(|e| e.into_inner()).clear();
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = None;
    RATE.store(0, Ordering::Relaxed);
    OWN_MIC_ON.store(false, Ordering::Relaxed);

    // feed is ignored while off or while the dedicated mic stream is live
    feed(&[0.5, 0.5], 16000, 2);
    assert!(INPUT.lock().unwrap_or_else(|e| e.into_inner()).is_empty());
    ON.store(true, Ordering::Relaxed);
    OWN_MIC_ON.store(true, Ordering::Relaxed);
    feed(&[0.5, 0.5], 16000, 2);
    assert!(INPUT.lock().unwrap_or_else(|e| e.into_inner()).is_empty());
    OWN_MIC_ON.store(false, Ordering::Relaxed);
    // stereo is mixed down to mono and trimmed to the last 4 s
    feed(&[0.25, 0.75, -0.5, -0.25], 16000, 2);
    assert_eq!(RATE.load(Ordering::Relaxed), 16000);
    assert_eq!(*INPUT.lock().unwrap_or_else(|e| e.into_inner()), vec![0.5, -0.375]);
    let long: Vec<f32> = (0..5000).map(|i| i as f32).collect();
    feed(&long, 1000, 1);
    let g = INPUT.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(g.len(), 4000);
    assert_eq!((g[0], g[g.len() - 1]), (1000.0, 4999.0));
    drop(g);

    // a changed language clears the worker, input samples and queued utterance
    ON.store(false, Ordering::Relaxed);
    *LISTEN.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(Listen { rate: 48000, pending: vec![0.1; 480], ..Default::default() });
    *INPUT.lock().unwrap_or_else(|e| e.into_inner()) = vec![0.2; 8];
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Pending { pcm: vec![1, 2], test: Some(3) });
    set_lang("es");
    assert_eq!(lang_now(), "es");
    assert!(INPUT.lock().unwrap_or_else(|e| e.into_inner()).is_empty());
    assert!(PENDING.lock().unwrap_or_else(|e| e.into_inner()).is_none());
    {
        let l = LISTEN.lock().unwrap_or_else(|e| e.into_inner());
        let s = l.as_ref().expect("fresh listen state");
        assert_eq!(s.rate, 0);
        assert!(s.pending.is_empty());
    }
    // turning the switch off clears them even when the language stays the same
    *LISTEN.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(Listen { rate: 48000, pending: vec![0.1; 480], ..Default::default() });
    *INPUT.lock().unwrap_or_else(|e| e.into_inner()) = vec![0.2; 8];
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Pending { pcm: vec![3], test: None });
    configure(false, "USB Mic", "es");
    assert_eq!(*MIC_NAME.lock().unwrap_or_else(|e| e.into_inner()), "USB Mic");
    assert!(INPUT.lock().unwrap_or_else(|e| e.into_inner()).is_empty());
    assert!(PENDING.lock().unwrap_or_else(|e| e.into_inner()).is_none());
    {
        let l = LISTEN.lock().unwrap_or_else(|e| e.into_inner());
        let s = l.as_ref().expect("fresh listen state");
        assert_eq!(s.rate, 0);
        assert!(s.pending.is_empty());
    }
    // another language changed through configure(false) also clears
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Pending { pcm: vec![4], test: None });
    configure(false, "USB Mic", "fr");
    assert_eq!(lang_now(), "fr");
    assert!(PENDING.lock().unwrap_or_else(|e| e.into_inner()).is_none());

    // leave globals as they started
    ON.store(false, Ordering::Relaxed);
    *LANG.lock().unwrap_or_else(|e| e.into_inner()) = String::new();
    *MIC_NAME.lock().unwrap_or_else(|e| e.into_inner()) = String::new();
    *LISTEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    INPUT.lock().unwrap_or_else(|e| e.into_inner()).clear();
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = None;
    RATE.store(0, Ordering::Relaxed);
}
