//! Trim > Audio in the player: louder, quieter or off, for each sound of a clip (game, voice chat, browser, music, microphone), without
//! opening the editor (25 Dec 2026). The list itself is in pl_cuts.rs (`sound`). mpv plays the change at once (`lavfi-complex`, like the editor's preview); Save copy and Replace take it
//! along: the picture is copied and only the changed tracks are made anew. A muted voice is silent on its own track as well, not only in
//! the mix. Nothing changed = the clip's own mix, untouched.
use crate::mixfind::Made;
use std::path::Path;

/// one sound of the clip, in the order of the list
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub track: u32,
    pub name: String,
    /// 1 = as recorded, up to 2
    pub vol: f64,
    pub mute: bool,
    /// recorded on its own track only, the clip's mix doesn't have it: starts muted
    pub out: bool,
}
impl Row {
    fn new(track: u32, name: &str, out: bool) -> Row {
        Row { track, name: name.into(), vol: 1.0, mute: out, out }
    }
    fn changed(&self) -> bool {
        self.mute != self.out || (self.vol - 1.0).abs() > 0.001
    }
    fn loud(&self) -> f64 {
        if self.mute { 0.0 } else { self.vol }
    }
}

/// a clip's sounds as somebody set them
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mix {
    pub tracks: u32,
    pub rows: Vec<Row>,
    /// how the clip's own mix was made of them
    pub made: Made,
}
impl Mix {
    /// 7 tracks (6 in old clips): the programs and the microphone that can be heard; 3: game and microphone; else the sound as a whole
    pub fn of(tracks: u32, levels: &[f64], apps: &[String], made: Made) -> Mix {
        let row = |t: u32, n: &str| Row::new(t, n, made.out.contains(&t));
        let rows = match tracks {
            0 => vec![],
            _ if made.unsure => vec![Row::new(0, "Audio", false)],
            6.. => {
                let loud = |t: u32| t < tracks && levels.get(t as usize).is_none_or(|&l| l > -70.0);
                let mut r: Vec<Row> = crate::ed_tracks::app_rows(tracks, levels, apps).iter().map(|(t, n)| row(*t, n)).collect();
                if r.is_empty() {
                    r.push(Row::new(1, "Desktop", made.by_app));
                }
                if loud(2) {
                    r.push(row(2, "Mic"));
                }
                r
            }
            3 => vec![row(1, "Game"), row(2, "Mic")],
            _ => vec![Row::new(0, "Audio", false)],
        };
        Mix { tracks, rows, made }
    }
    pub fn changed(&self) -> bool {
        self.rows.iter().any(Row::changed)
    }
    fn programs(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(|r| r.track != 2)
    }
    /// The desktop track instead of the single programs: while none of them is changed, so sounds that are on none of their tracks
    /// (a notification) stay. Not when the clip's mix wasn't made of the desktop: it would bring in what was left out.
    fn from_desktop(&self) -> bool {
        self.tracks >= 6 && !self.made.by_app && self.programs().all(|r| !r.changed() && !r.out)
    }
    /// sounds of other programs aren't in the new mix
    pub fn leaves_others_out(&self) -> bool {
        self.tracks >= 6 && !self.made.by_app && self.changed() && !self.from_desktop() && !self.made.unsure && self.programs().all(|r| r.track != 1)
    }
    /// (track, volume) of everything in the new mix, each as loud as it was in the clip's own; `all` = the mix, else the desktop track:
    /// without the microphone and the programs on another output device, which it never had
    /// (what "Only the apps below" left out stays on it as recorded)
    fn parts(&self, all: bool) -> Vec<(u32, f64)> {
        let (whole, beside) = (self.from_desktop(), |t: u32| self.made.beside.contains(&t));
        let mut p: Vec<(u32, f64)> = if whole { vec![(1, 1.0)] } else { vec![] };
        let wanted = |r: &&Row| if r.track == 2 || beside(r.track) { all } else { !whole };
        let loud = |r: &Row| if !all && r.out && !r.changed() { 1.0 } else { r.loud() };
        p.extend(self.rows.iter().filter(wanted).map(|r| (r.track, loud(r) * self.made.of(r.track))));
        p.retain(|x| x.1 > 0.0);
        p
    }
    /// what the output track `k` is made of, None = as it is in the clip
    fn output(&self, k: u32) -> Option<Vec<(u32, f64)>> {
        if !self.changed() {
            return None;
        }
        if self.made.unsure || (self.tracks != 3 && self.tracks < 6) {
            // one row for all of it
            return Some(vec![(k, self.rows.first().map_or(1.0, Row::loud))]);
        }
        match self.rows.iter().find(|r| r.track == k) {
            Some(r) => r.changed().then(|| vec![(k, r.loud())]),
            None if k == 0 => Some(self.parts(true)),
            None if k == 1 && self.programs().any(Row::changed) => Some(self.parts(false)),
            None => None,
        }
    }
    /// for mpv: the new mix, "" = the clip's own
    pub fn preview(&self) -> String {
        self.output(0).map_or(String::new(), |p| sum(&p, |t| format!("[aid{}]", t + 1), "ao"))
    }
    /// ffmpeg's options behind `-i`: the picture and the unchanged tracks are copied, the names stay
    pub fn export(&self, codec: &str) -> Vec<String> {
        let (mut graph, mut maps): (Vec<String>, Vec<String>) = (vec![], vec!["-map".into(), "0:v:0".into(), "-c:v".into(), "copy".into()]);
        // a filter can read a track once only without a split, so each use names the file's track again
        for k in 0..self.tracks {
            match self.output(k) {
                Some(p) => {
                    let (made, late) = (format!("o{k}"), limited(&p));
                    graph.push(sum(&p, |t| format!("[0:a:{t}]"), if late { "late" } else { &made }).replace("late", &format!("late{k}")));
                    if late {
                        graph.push(format!("[late{k}]{IN_TIME}[{made}]"));
                    }
                    maps.extend(["-map".into(), format!("[o{k}]"), format!("-c:a:{k}"), codec.into(), format!("-b:a:{k}"), "192k".into()]);
                }
                None => maps.extend(["-map".into(), format!("0:a:{k}"), format!("-c:a:{k}"), "copy".into()]),
            }
            maps.extend([format!("-map_metadata:s:a:{k}"), format!("0:s:a:{k}"), format!("-disposition:a:{k}"), if k == 0 { "default" } else { "0" }.into()]);
        }
        [vec!["-filter_complex".to_string(), graph.join(";")], maps].concat()
    }
}

/// The limiter gives everything 5 ms late, 239 samples at 48 kHz: next to the untouched tracks the mix wouldn't add up any more, and
/// mixfind.rs couldn't tell what is in it. (Its own `latency` option isn't in every ffmpeg. The player plays without this.)
const IN_TIME: &str = "aresample=48000,atrim=start_sample=239,asetpts=PTS-239/SR/TB";
fn limited(parts: &[(u32, f64)]) -> bool {
    parts.iter().any(|p| p.1 > 1.001)
}

/// a filter that adds the parts up; louder than recorded gets a limiter, so nothing crackles
fn sum(parts: &[(u32, f64)], input: impl Fn(u32) -> String, name: &str) -> String {
    let Some(first) = parts.first() else { return format!("{}volume=0[{name}]", input(0)) };
    let end = if limited(parts) { ",alimiter=limit=0.97:level=0" } else { "" };
    if parts.len() == 1 {
        return format!("{}volume={:.3}{end}[{name}]", input(first.0), first.1);
    }
    let each: Vec<String> = parts.iter().map(|(t, v)| format!("{}volume={v:.3}[{name}p{t}]", input(*t))).collect();
    let ins: String = parts.iter().map(|(t, _)| format!("[{name}p{t}]")).collect();
    format!("{};{ins}amix=inputs={}:normalize=0:duration=longest{end}[{name}]", each.join(";"), parts.len())
}

/// `src` with the new sound into `out`
fn remake(ff: &Path, src: &Path, mix: &Mix, out: &Path, tick: &dyn Fn(f64)) -> Result<(), String> {
    let kind = out.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut tail = mix.export(if kind == "webm" { "libopus" } else { "aac" });
    if matches!(kind.as_str(), "mp4" | "mov" | "m4v") {
        tail.extend(["-movflags".into(), "+faststart".into()]);
    }
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    let made = crate::pl_actions::run_ff_prog(ff, &[], src, &tail, out, tick).and_then(|()| {
        // ffmpeg also ends well when the drive stopped giving it the file half way, and Replace then writes over the whole one
        let len = |p: &Path| crate::pl_media::duration(ff, p);
        if cut_short(len(src), len(out)) {
            echo_core::recorder::log_line("trim: the clip with its new sound came out shorter than it was, thrown away");
            Err("ffmpeg failed".to_string())
        } else {
            Ok(())
        }
    });
    made.inspect_err(|_| {
        let _ = std::fs::remove_file(out);
    })
}

/// the new file ends more than 2 s before the old one, or can't be read
fn cut_short(old: Option<f64>, new: Option<f64>) -> bool {
    old.is_some_and(|o| new.is_none_or(|n| n + 2.0 < o))
}

/// Save copy / Replace: `trim` writes the part that stays into the file it's given. With a changed sound that is a file in between
/// (none when the whole clip stays), and the sound is made from it.
pub fn save(ff: &Path, src: &Path, whole: bool, mix: Option<&Mix>, out: &Path, trim: &dyn Fn(&Path) -> Result<(), String>, len: f64, tick: &dyn Fn(f64)) -> Result<(), String> {
    let Some(mix) = mix.filter(|m| m.changed()) else { return trim(out) };
    let part = |t: f64| if len > 0.0 { tick((t / len).min(1.0)) };
    if whole {
        if let Some(d) = out.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        return remake(ff, src, mix, out, &part);
    }
    let mut name = out.file_stem().unwrap_or_default().to_os_string();
    name.push(".sound.");
    name.push(out.extension().unwrap_or_default());
    let mid = out.with_file_name(name);
    let r = trim(&mid).and_then(|_| remake(ff, &mid, mix, out, &part));
    let _ = std::fs::remove_file(&mid);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    const LOUD: [f64; 7] = [-20.0; 7];

    fn clip7() -> Mix {
        Mix::of(7, &LOUD, &["", "", "", "", "Discord", "", ""].map(String::from), Made::default())
    }

    #[test]
    fn a_clip_has_a_row_for_each_sound_that_can_be_heard() {
        let names = |m: &Mix| m.rows.iter().map(|r| (r.track, r.name.clone(), r.mute)).collect::<Vec<_>>();
        let s = |x: &str| x.to_string();
        assert_eq!(names(&clip7()), [(3, s("Game"), false), (4, s("Discord"), false), (5, s("Browser"), false), (6, s("Music"), false), (2, s("Mic"), false)]);
        let quiet = [-20.0, -20.0, -90.0, -20.0, -90.0, -90.0, -90.0];
        assert_eq!(names(&Mix::of(7, &quiet, &[], Made::default())), [(3, s("Game"), false)]);
        // no program was heard by itself: the desktop as one
        assert_eq!(names(&Mix::of(7, &[-20.0, -20.0, -30.0, -90.0, -90.0, -90.0, -90.0], &[], Made::default())), [(1, s("Desktop"), false), (2, s("Mic"), false)]);
        // music that isn't in the clip starts muted, and that is no change
        let m = Mix::of(7, &LOUD, &[], Made { out: vec![6], ..Default::default() });
        assert!(m.rows[3].mute && !m.changed() && m.preview().is_empty());
        assert_eq!(names(&Mix::of(3, &[], &[], Made::default())), [(1, s("Game"), false), (2, s("Mic"), false)]);
        assert_eq!(names(&Mix::of(1, &[], &[], Made::default())), [(0, s("Audio"), false)]);
        assert!(Mix::of(0, &[], &[], Made::default()).rows.is_empty());
    }

    #[test]
    fn a_clip_that_was_read_only_in_part_replaces_nothing() {
        assert!(cut_short(Some(30.0), Some(12.0)) && cut_short(Some(30.0), None));
        assert!(!cut_short(Some(30.0), Some(29.5)) && !cut_short(Some(30.0), Some(30.1)) && !cut_short(None, Some(5.0)), "a length nobody knows stops nothing");
    }

    #[test]
    fn only_what_was_changed_is_made_anew() {
        let names = |m: &Mix| m.rows.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
        let mut m = clip7();
        assert!(m.output(0).is_none() && m.preview().is_empty());
        // the microphone alone: the desktop stays whole, with everything that has no track
        m.rows[4].vol = 0.5;
        assert_eq!(m.output(0), Some(vec![(1, 1.0), (2, 0.5)]));
        assert_eq!((m.output(1), m.output(2), m.output(4)), (None, Some(vec![(2, 0.5)]), None));
        assert!(!m.leaves_others_out());
        // the voices off: they are in none of the tracks any more
        m.rows[1].mute = true;
        assert_eq!(m.output(0), Some(vec![(3, 1.0), (5, 1.0), (6, 1.0), (2, 0.5)]));
        assert_eq!((m.output(1), m.output(4)), (Some(vec![(3, 1.0), (5, 1.0), (6, 1.0)]), Some(vec![(4, 0.0)])));
        assert!(m.leaves_others_out());
        assert_eq!(m.preview(), "[aid4]volume=1.000[aop3];[aid6]volume=1.000[aop5];[aid7]volume=1.000[aop6];[aid3]volume=0.500[aop2];[aop3][aop5][aop6][aop2]amix=inputs=4:normalize=0:duration=longest[ao]");
        // all of it off
        m.rows.iter_mut().for_each(|r| r.mute = true);
        assert_eq!(m.preview(), "[aid1]volume=0[ao]");
        // music that wasn't in the clip stays out while something else changes, and comes in when it's switched on
        let mut m = Mix::of(7, &LOUD, &[], Made { out: vec![6], ..Default::default() });
        m.rows[4].vol = 2.0;
        assert_eq!(m.output(0), Some(vec![(3, 1.0), (4, 1.0), (5, 1.0), (2, 2.0)]));
        assert_eq!(m.output(6), None);
        m.rows[3].mute = false;
        assert!(m.output(0).unwrap().contains(&(6, 1.0)));
        // the voices went to a headset: a quieter microphone alone keeps them, and the desktop track never gets them
        let mut m = Mix::of(7, &LOUD, &[], Made { beside: vec![4], loud: vec![(4, 2.5)], ..Default::default() });
        m.rows[4].vol = 0.5;
        assert_eq!((m.output(0), m.output(1)), (Some(vec![(1, 1.0), (4, 2.5), (2, 0.5)]), None));
        m.rows[0].vol = 0.5;
        assert_eq!(m.output(0), Some(vec![(3, 0.5), (4, 2.5), (5, 1.0), (6, 1.0), (2, 0.5)]));
        assert_eq!(m.output(1), Some(vec![(3, 0.5), (5, 1.0), (6, 1.0)]));
        // made of the single programs: a quieter microphone brings nothing of the desktop in, and the desktop track stays as it is
        let mut m = Mix::of(7, &LOUD, &[], Made { by_app: true, out: vec![6], ..Default::default() });
        m.rows[4].vol = 0.5;
        assert_eq!((m.output(0), m.output(1), m.leaves_others_out()), (Some(vec![(3, 1.0), (4, 1.0), (5, 1.0), (2, 0.5)]), None, false));
        // ... nor when only the microphone was in it
        let mut m = Mix::of(7, &[-20.0, -20.0, -20.0, -90.0, -90.0, -90.0, -90.0], &[], Made { by_app: true, ..Default::default() });
        assert!(m.rows[0].mute && !m.changed());
        m.rows[1].vol = 0.5;
        assert_eq!((m.output(0), m.output(1)), (Some(vec![(2, 0.5)]), None));
        // the desktop track keeps what the mix never had
        let mut m = Mix::of(7, &LOUD, &[], Made { by_app: true, out: vec![6], ..Default::default() });
        m.rows[0].vol = 0.5;
        assert_eq!(m.output(1), Some(vec![(3, 0.5), (4, 1.0), (5, 1.0), (6, 1.0)]));
        // a video with sounds that are on none of its tracks: all of it as one
        let mut m = Mix::of(7, &LOUD, &[], Made { unsure: true, ..Default::default() });
        assert_eq!(names(&m), ["Audio"]);
        m.rows[0].vol = 0.5;
        assert_eq!((m.output(0), m.output(1), m.output(4)), (Some(vec![(0, 0.5)]), Some(vec![(1, 0.5)]), Some(vec![(4, 0.5)])));
        assert!(!m.leaves_others_out());
        // a clip with one track
        let mut m = Mix::of(1, &[], &[], Made::default());
        m.rows[0].vol = 0.25;
        assert_eq!(m.preview(), "[aid1]volume=0.250[ao]");
    }

    const HZ: [u32; 5] = [100, 200, 400, 800, 1600]; // mic, game, voice, browser, music (mixfind.rs hears up to 2 kHz)

    /// how loud (dB) one tone is in a track
    fn tone(clip: &Path, track: u32, hz: u32) -> f64 {
        let o = Command::new("ffmpeg").args(["-hide_banner", "-nostats", "-i"]).arg(clip)
            .args(["-map", &format!("0:a:{track}"), "-af", &format!("bandpass=f={hz}:width_type=h:w=40,bandpass=f={hz}:width_type=h:w=40,volumedetect"), "-f", "null", "-"]).output().unwrap();
        String::from_utf8_lossy(&o.stderr).lines().find_map(|l| l.split("mean_volume:").nth(1)?.trim().trim_end_matches(" dB").parse().ok()).unwrap_or(-91.0)
    }
    /// when the sound of a track begins (it is silent before)
    fn begins(clip: &Path, track: u32) -> f64 {
        let o = Command::new("ffmpeg").args(["-hide_banner", "-nostats", "-i"]).arg(clip)
            .args(["-map", &format!("0:a:{track}"), "-af", "silencedetect=noise=-45dB:d=0.3", "-f", "null", "-"]).output().unwrap();
        String::from_utf8_lossy(&o.stderr).lines().find_map(|l| l.split("silence_end:").nth(1)?.split_whitespace().next()?.parse().ok()).unwrap()
    }

    #[test]
    fn a_muted_voice_is_gone_from_every_track_and_the_rest_stays_in_time() {
        let ff = Path::new("ffmpeg");
        let dir = std::env::temp_dir().join(format!("echo-pltracks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("it's a clip.mp4");
        // ten seconds, each sound from 4 s on
        let one = |i: usize| format!("sine=f={}:r=48000:d=10,volume='if(lt(t,4),0,1)':eval=frame,asplit=3", HZ[i]);
        let mut g: Vec<String> = (0..5).map(|i| format!("{}[a{i}][b{i}][c{i}]", one(i))).collect();
        g.push("[a0][a1][a2][a3][a4]amix=inputs=5:normalize=0[mix]".into());
        g.push("[b1][b2][b3][b4]amix=inputs=4:normalize=0[desk]".into());
        g.push("[b0]anullsink".into());
        let mut c = Command::new(ff);
        c.args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=30:d=10", "-filter_complex", &g.join(";"), "-map", "0:v", "-map", "[mix]", "-map", "[desk]"]);
        (0..5).for_each(|i| { c.args(["-map", &format!("[c{i}]")]); });
        c.args(["-metadata:s:a:4", "handler_name=Voice chat: Discord", "-c:v", "libx264", "-g", "60", "-c:a", "aac", "-shortest"]).arg(&clip);
        if !c.status().is_ok_and(|s| s.success()) {
            eprintln!("no ffmpeg here - skipped");
            return;
        }
        let s = crate::ed_sound::of(ff, &clip, 7, &dir.join("x.json"));
        let missing = |c: &Path| crate::mixfind::made(ff, c, 7);
        let mut mix = Mix::of(7, &s.levels, &s.apps, missing(&clip));
        assert_eq!(mix.rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Game", "Discord", "Browser", "Music", "Mic"], "{s:?}");
        assert_eq!(missing(&clip), Made::default(), "all of them are in the mix");
        mix.rows[1].mute = true; // Discord off
        mix.rows[0].vol = 0.5; // the game 6 dB down

        let quiet = |_: f64| {};
        let trim = |to: &Path| crate::pl_actions::encode_trim(ff, &clip, 2.5, 9.0, false, &[(2.5, 9.0)], false, 10.0, to, &quiet);
        let (plain, new, all) = (dir.join("plain.mp4"), dir.join("new.mp4"), dir.join("all.mp4"));
        save(ff, &clip, false, None, &plain, &trim, 6.5, &quiet).unwrap();
        save(ff, &clip, false, Some(&mix), &new, &trim, 6.5, &quiet).unwrap();
        save(ff, &clip, true, Some(&mix), &all, &|_| panic!("the whole clip needs no trim"), 10.0, &quiet).unwrap();
        assert_eq!(std::fs::read_dir(&dir).unwrap().flatten().filter(|f| f.file_name().to_string_lossy().contains(".sound.")).count(), 0, "the file in between is gone");
        for (was, now) in [(&plain, &new), (&clip, &all)] {
            for t in [0, 1, 4] {
                assert!(tone(now, t, HZ[2]) < tone(was, t, HZ[2]) - 40.0, "the voice is still in track {t}: {}", tone(now, t, HZ[2]));
            }
            for t in [0, 1, 3] {
                let d = tone(now, t, HZ[1]) - tone(was, t, HZ[1]);
                assert!((d + 6.0).abs() < 0.7, "the game in track {t}: {d} dB");
            }
            for (t, hz) in [(0, HZ[0]), (0, HZ[4]), (2, HZ[0]), (5, HZ[3]), (6, HZ[4])] {
                let d = tone(now, t, hz) - tone(was, t, hz);
                assert!(d.abs() < 0.7, "{hz} Hz in track {t} changed by {d} dB");
            }
            for t in [0, 1, 2, 3, 6] {
                let (a, b) = (begins(was, t), begins(now, t));
                assert!((a - b).abs() < 0.03, "track {t} begins at {b}, was {a}");
            }
            assert_eq!(crate::edrender::probe(ff, now).3, 7);
            assert_eq!(crate::edrender::track_apps(ff, now)[4], "Discord");
            // the picture is the same, copied
            let pics = |c: &Path| Command::new(ff).args(["-v", "error", "-i"]).arg(c).args(["-map", "0:v", "-f", "framemd5", "-"]).output().unwrap().stdout;
            assert!(pics(was) == pics(now), "the pictures or their times changed");
        }
        // a louder microphone: the new clip can be taken apart like the old one
        let mut loud = Mix::of(7, &s.levels, &s.apps, missing(&clip));
        loud.rows[4].vol = 1.5;
        save(ff, &clip, true, Some(&loud), &new, &|_| Ok(()), 10.0, &quiet).unwrap();
        assert_eq!(missing(&new), Made::default(), "the limiter's delay");
        assert!((begins(&clip, 0) - begins(&new, 0)).abs() < 0.002);
        // recorded without the music in the mix: it's found out and starts muted
        let less = dir.join("less.mp4");
        let ok = Command::new(ff).args(["-v", "error", "-y", "-i"]).arg(&clip)
            .args(["-filter_complex", "[0:a:3][0:a:4]amix=inputs=2:normalize=0[m]", "-map", "0:v", "-map", "[m]", "-map", "0:a:1", "-map", "0:a:2", "-map", "0:a:3", "-map", "0:a:4", "-map", "0:a:5", "-map", "0:a:6", "-c:v", "copy", "-c:a", "aac"]).arg(&less).status().unwrap().success();
        assert!(ok);
        assert_eq!(missing(&less).out, [2, 5, 6]);
        let mut loud = Mix::of(7, &s.levels, &s.apps, missing(&less));
        loud.rows[0].vol = 1.5;
        save(ff, &less, true, Some(&loud), &new, &|_| Ok(()), 10.0, &quiet).unwrap();
        assert_eq!(missing(&new).out, [2, 5, 6], "what was left out stays left out after a louder game");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
