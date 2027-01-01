//! How a piece sounds when it plays faster or slower (1 Jan 2027, asked for by a player). As a rule its pitch stays, only the
//! tempo changes. With "Pitch follows the speed" it goes deep when it's slow and high when it's fast, like a record turned
//! by hand. The choice is kept on the piece (`extra["pitch"]`), so a cut, a copy and "Separate audio" take it along.
use crate::editor::{Aud, Editor, Sel};
use serde_json::{json, Map, Value};

const KEY: &str = "pitch";
/// a piece and the rows its sound went to have the same number here. The time and the speed don't tell: both can change afterwards,
/// and the same part of a clip can be in the edit twice.
const PAIR: &str = "pair";

/// the piece's pitch goes with its speed
pub fn follows(extra: &Map<String, Value>) -> bool { extra.get(KEY).and_then(|v| v.as_bool()) == Some(true) }

fn put(extra: &mut Map<String, Value>, on: bool) {
    if on { extra.insert(KEY.into(), json!(true)); } else { extra.remove(KEY); }
}

fn pair(extra: &Map<String, Value>) -> Option<u64> { extra.get(PAIR).and_then(|v| v.as_u64()) }

/// ffmpeg's filters for sound at `speed` (0.1 to 4)
pub fn sound(speed: f64, extra: &Map<String, Value>) -> String {
    if follows(extra) && (speed - 1.0).abs() > 0.001 {
        // the samples are read at another rate; a known one first, files come with 44.1 and 48 kHz
        return format!("aresample=48000,asetrate={},aresample=48000", (48000.0 * speed).round());
    }
    tempo(speed)
}

fn tempo(mut speed: f64) -> String {
    let mut v = Vec::new();
    while speed < 0.5 {
        v.push("atempo=0.5".to_string());
        speed /= 0.5;
    }
    while speed > 2.0 {
        v.push("atempo=2.0".to_string());
        speed /= 2.0;
    }
    v.push(format!("atempo={speed:.4}"));
    v.join(",")
}

/// the preview plays at `speed` from here on. Every change goes through this: the pitch of the piece before would stay, in the
/// player after the editor too.
pub fn to_mpv(m: &crate::mpv::Mpv, speed: f64, follow: bool) {
    m.set("audio-pitch-correction", if follow { "no" } else { "yes" });
    m.set("speed", &format!("{speed:.4}"));
}

/// the switch in the side panel; false = the key is another one
pub fn set(e: &mut Editor, key: &str, val: &str) -> bool {
    if key == KEY { e.set_pitch(val == "1"); }
    key == KEY
}

/// an undo while it plays: the piece goes on, with the speed and the pitch it has now
pub fn again(m: &crate::mpv::Mpv, e: &Editor) {
    // the piece that played can be gone with the undo: then the last one plays on, as in `tick`
    let at = e.cur.min(e.p.segs.len().saturating_sub(1));
    if let Some(s) = e.p.segs.get(at).filter(|s| !e.gap && !s.man()) { to_mpv(m, s.speed, follows(&s.extra)); }
}

impl Editor {
    /// the selected piece or layer has the switch on
    pub fn pitch_on(&self) -> bool {
        match self.sel {
            Some(Sel::Seg(i)) => self.p.segs.get(i).is_some_and(|s| follows(&s.extra)),
            Some(Sel::Ov(i)) => self.p.over.get(i).is_some_and(|o| follows(&o.extra)),
            _ => false,
        }
    }

    /// the sound of the piece `i` goes to rows of its own: what they take along
    pub fn carry(&mut self, i: usize, to: &mut Map<String, Value>) {
        let n = self.p.segs.iter().map(|s| &s.extra).chain(self.p.over.iter().map(|o| &o.extra)).chain(self.p.audio.iter().map(|a| &a.extra)).filter_map(pair).max().unwrap_or(0) + 1;
        let s = &mut self.p.segs[i];
        s.extra.insert(PAIR.into(), json!(n));
        to.insert(PAIR.into(), json!(n));
        put(to, follows(&s.extra));
    }

    /// the separated sound that came out of the piece `i`. A piece that was cut in two: the rows that have some of its part
    fn sound_of(&self, i: usize) -> Vec<usize> {
        let s = &self.p.segs[i];
        if !s.amute() { return vec![]; }
        let of = |a: &Aud| match (pair(&s.extra), pair(&a.extra)) {
            (Some(x), Some(y)) => x == y && a.start < s.end && a.end > s.start,
            // separated by an Echo that gave no numbers
            (None, None) => a.extra.get("src") == s.extra.get("src") && a.start > s.start - 0.02 && a.end < s.end + 0.02 && (a.speed - s.speed).abs() < 0.001,
            _ => false,
        };
        self.p.audio.iter().enumerate().filter(|(_, a)| of(a)).map(|(k, _)| k).collect()
    }

    /// the switch, one undo step. A piece's separated sound goes with it wherever it was moved: its row has no switch of its own.
    pub fn set_pitch(&mut self, on: bool) {
        let Some(sel) = self.sel.filter(|s| matches!(s, Sel::Seg(_) | Sel::Ov(_))) else { return };
        self.push_hist();
        match sel {
            Sel::Seg(i) if i < self.p.segs.len() => {
                put(&mut self.p.segs[i].extra, on);
                for k in self.sound_of(i) { put(&mut self.p.audio[k].extra, on); }
            }
            Sel::Ov(i) if i < self.p.over.len() => put(&mut self.p.over[i].extra, on),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ed() -> Editor {
        let mut e = Editor::new("/c/a.mp4".into(), "a".into(), 10.0, 1920, 1080);
        e.sel = Some(Sel::Seg(0));
        e
    }

    #[test]
    fn the_filters() {
        let (mut on, off) = (Map::new(), Map::new());
        put(&mut on, true);
        assert_eq!(sound(0.25, &off), "atempo=0.5,atempo=0.5000");
        assert_eq!(sound(2.0, &off), "atempo=2.0000");
        assert_eq!(sound(4.0, &off), "atempo=2.0,atempo=2.0000");
        assert_eq!(sound(1.0, &on), "atempo=1.0000", "nothing to change at the normal speed");
        assert_eq!(sound(1.5, &on), "aresample=48000,asetrate=72000,aresample=48000");
    }

    #[test]
    fn the_switch_is_one_step_and_goes_along_with_a_cut() {
        let mut e = ed();
        e.set_speed(0, 2.0);
        let n = e.hist.len();
        e.set_pitch(true);
        assert!(e.pitch_on() && e.hist.len() == n + 1);
        e.t = 2.0;
        e.split().unwrap();
        assert!(e.p.segs.len() == 2 && e.p.segs.iter().all(|s| follows(&s.extra)));
        assert_eq!(crate::editor::Proj::from_state(&e.p.state_json(), 10.0), e.p);
        e.undo();
        e.undo();
        assert!(!follows(&e.p.segs[0].extra));
    }

    #[test]
    fn separated_sound_has_it_too() {
        let mut e = ed();
        e.set_speed(0, 0.5);
        e.set_pitch(true);
        e.detach_audio(7, &[-20.0; 7]).unwrap();
        assert!(e.p.audio.len() > 1 && e.p.audio.iter().all(|a| follows(&a.extra)), "made after the switch");
        e.sel = Some(Sel::Seg(0));
        e.p.audio[0].at = 1.0; // moved by hand
        e.p.audio[1].start = 2.0; // and one cut
        let mut other = e.p.audio[0].clone();
        other.extra.insert(PAIR.into(), json!(99));
        e.p.audio.push(other); // not this piece's
        e.set_pitch(false);
        let n = e.p.audio.len() - 1;
        assert!(e.p.audio[..n].iter().all(|a| !follows(&a.extra)) && follows(&e.p.audio[n].extra));
    }

    /// the preview plays the piece and the export its rows: both have to have the switch
    #[test]
    fn a_trimmed_piece_still_knows_its_sound() {
        let mut e = ed();
        e.set_speed(0, 0.5);
        e.detach_audio(7, &[-20.0; 7]).unwrap();
        e.p.segs[0].end = 8.0;
        e.sel = Some(Sel::Seg(0));
        e.p.audio[0].speed = 1.0;
        e.set_pitch(true);
        assert!(e.p.audio.iter().all(|a| follows(&a.extra)));
    }

    #[test]
    fn the_same_part_twice_has_two_sounds() {
        let mut e = ed();
        e.tracks = 7;
        e.detach_audio(7, &[-20.0; 7]).unwrap();
        let n = e.p.audio.len();
        e.sel = Some(Sel::Seg(0));
        let c = e.copy_sel();
        e.paste_copied(&c, 10.0);
        e.sel = Some(Sel::Seg(1));
        e.detach_audio(7, &[-20.0; 7]).unwrap();
        e.sel = Some(Sel::Seg(1));
        e.set_pitch(true);
        assert!(!follows(&e.p.segs[0].extra) && e.p.audio[..n].iter().all(|a| !follows(&a.extra)));
        assert!(e.p.audio.len() > n && e.p.audio[n..].iter().all(|a| follows(&a.extra)));
    }
}
