//! Separate audio (U) on a piece from another file (Media, or pasted from another clip): its own sound goes on one
//! row that plays that file (the export reads its first sound track). It took rows from the main clip's tracks at
//! those times - unrelated sound (16 Dec 2026, bug hunt E4).

use crate::editor::{Aud, Editor};
use serde_json::json;

impl Editor {
    /// the piece `i` names `src`; Ok(note) / Err(why)
    pub(crate) fn detach_other(&mut self, i: usize, src: String) -> Result<String, String> {
        if !self.srcs.get(&src).is_some_and(|x| x.0) {
            return Err("This piece has no sound".into()); // a picture or a silent video: no row to make
        }
        self.push_hist();
        let s = self.p.segs[i].clone();
        self.p.segs[i].extra.insert("amute".into(), json!(true));
        let mut extra = serde_json::Map::new();
        extra.insert("src".into(), json!(src));
        self.carry(i, &mut extra); // ed_speed.rs
        self.p.audio.push(Aud { start: s.start, end: s.end, speed: s.speed, at: s.at, vol: 1.0, mute: false, track: 0, label: "Sound".into(), fi: 0.0, fo: 0.0, extra });
        Ok("Its sound is on a row of its own now".into())
    }

    /// The piece `i` gets the speed `sp`, and so does its separated sound while it still lies exactly under it: only the picture got
    /// faster, and the sound ran on under the next piece (23 Dec 2026). Sound that was moved, cut or changed by hand stays as it is.
    pub(crate) fn speed_with_sound(&mut self, i: usize, sp: f64) {
        let s = self.p.segs[i].clone();
        self.p.segs[i].speed = sp;
        if !s.amute() {
            return;
        }
        let near = |a: f64, b: f64| (a - b).abs() < 0.02;
        for a in self.p.audio.iter_mut().filter(|a| a.extra.get("src") == s.extra.get("src")) {
            if near(a.at, s.at) && near(a.start, s.start) && near(a.end, s.end) && near(a.speed, s.speed) {
                a.speed = sp;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::editor::{Aud, Editor, Seg, Sel};
    use serde_json::json;
    use std::path::PathBuf;

    fn ed() -> Editor {
        Editor::new(PathBuf::from("clip.mp4"), "clip".into(), 10.0, 1920, 1080)
    }

    /// 16 Dec 2026: U on a piece from another file keeps that file's sound (it took the main clip's tracks)
    #[test]
    fn detach_audio_keeps_the_pieces_source() {
        let mut e = ed();
        e.p.segs[0].extra.insert("src".into(), json!("/v/other.mp4"));
        e.sel = Some(Sel::Seg(0));
        assert!(e.detach_audio(7, &[-20.0; 7]).is_err(), "unknown / silent file: no row");
        e.srcs.insert("/v/other.mp4".into(), (true, 10.0));
        e.detach_audio(7, &[-20.0; 7]).unwrap();
        assert_eq!(e.p.audio.len(), 1);
        assert_eq!(e.p.audio[0].extra.get("src"), Some(&json!("/v/other.mp4")));
        assert_eq!(e.p.audio[0].track, 0);
    }

    #[test]
    fn a_faster_piece_takes_its_separated_sound_along() {
        let mut e = ed();
        e.p.segs = vec![Seg::new(0.0, 4.0, 0.0), Seg::new(4.0, 10.0, 4.0)];
        e.sel = Some(Sel::Seg(0));
        e.detach_audio(7, &[-20.0; 7]).unwrap();
        let rows = e.p.audio.len();
        e.p.audio[0].at = 0.5; // moved by hand: on its own
        e.set_speed(0, 2.0);
        assert_eq!((e.p.segs[0].speed, e.p.segs[1].at, e.p.audio[0].speed), (2.0, 2.0, 1.0));
        assert!(rows > 1 && e.p.audio[1..].iter().all(|a| a.speed == 2.0 && a.at == 0.0));
        e.set_speed(0, 1.0);
        assert!(e.p.audio.iter().all(|a| a.speed == 1.0));
    }

    /// 16 Dec 2026: a multi-delete that also takes a hidden piece's sound deletes the selected piece, not the one after
    #[test]
    fn delete_sel_with_an_empty_piece_removes_the_right_ones() {
        let mut e = Editor::new(PathBuf::from("clip.mp4"), "clip".into(), 40.0, 1920, 1080);
        let mut hidden = Seg::new(10.0, 20.0, 10.0);
        hidden.extra.insert("vhide".into(), json!(true));
        e.p.segs = vec![Seg::new(0.0, 10.0, 0.0), hidden, Seg::new(20.0, 30.0, 20.0), Seg::new(30.0, 40.0, 30.0)];
        e.p.audio = vec![Aud { start: 10.0, end: 20.0, speed: 1.0, at: 10.0, vol: 1.0, mute: false, track: 1, label: "Game".into(), fi: 0.0, fo: 0.0, extra: Default::default() }];
        e.msel = vec![Sel::Aud(0), Sel::Seg(2)];
        e.delete_sel(false).unwrap();
        let starts: Vec<f64> = e.p.segs.iter().map(|g| g.start).collect();
        assert_eq!(starts, vec![0.0, 30.0], "the selected piece (20-30) and the emptied hidden one go; 30-40 stays");
    }

    /// 20 Dec 2026: a 3 minute song on a 10 s video ended 170 s past the timeline, where nobody could grab its end
    #[test]
    fn an_added_song_ends_with_the_video() {
        let song = PathBuf::from("/m/song.mp3");
        let mut e = ed();
        e.t = 4.0;
        e.add_media(&song, true, false, 180.0).unwrap();
        assert_eq!((e.p.audio[0].at, e.p.audio[0].end), (4.0, 6.0));
        assert_eq!(e.srcs.get("/m/song.mp3").map(|x| x.1), Some(180.0), "the rest is still there for the right end");
        // a short sound keeps its whole length, and so does one added at the very end (nothing left to fit into)
        e.add_media(&song, true, false, 2.0).unwrap();
        e.t = 9.9;
        e.add_media(&song, true, false, 180.0).unwrap();
        assert_eq!((e.p.audio[1].end, e.p.audio[2].end), (2.0, 180.0));
    }
}
