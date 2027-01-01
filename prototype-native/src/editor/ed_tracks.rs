//! Editor export: the clip's separate sound tracks (desktop, mic, game, voice chat, browser, music) stay in the edit, each
//! cut, timed and crossfaded like the video, after the mix - the mix stays the first track, so players and Discord play
//! it as before. Rows split off with U go into their own track; a muted row stays silent there too, so a voice muted in
//! the editor isn't hidden in a track nobody hears. Only the plain export keeps them: YouTube / TikTok / Discord files
//! stay one track. 7 Dec 2026: the export kept only the mix, so an edit lost the tracks (GitHub #5).
//! For the tests: how many sound tracks an MP4 has, read from its box headers only.
#[cfg(test)]
use std::io::{Read, Seek, SeekFrom};
#[cfg(test)]
use std::path::Path;

const AF: &str = "aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo";

/// the kept tracks of one export (the clip's tracks 1..n), built next to the mix's graph with the same labels + "_t<n>"
pub struct Keep {
    n: u32,
    rows: Vec<(u32, String)>,
    pub g: Vec<String>,
}

impl Keep {
    /// n = the clip's sound tracks (0 or 1 = only the mix, nothing to keep)
    pub fn new(n: u32) -> Self {
        Keep { n, rows: vec![], g: vec![] }
    }
    fn each(&mut self, f: impl Fn(u32) -> String) {
        for t in 1..self.n {
            let l = f(t);
            self.g.push(l);
        }
    }
    /// silence `dur` long as `label` on every kept track
    pub fn sil(&mut self, label: &str, dur: f64) {
        self.each(|t| format!("anullsrc=r=48000:cl=stereo,atrim=duration={dur:.3},{AF}[{label}_t{t}]"));
    }
    /// a piece's sound: the clip's own track cut the same way (`chain` = the mix's filters after its input);
    /// a piece from another file (`clip` None) is silent there. `clip` = the input that reads the clip for this piece
    pub fn cut(&mut self, label: &str, clip: Option<usize>, chain: &str, dur: f64) {
        let Some(k) = clip else { return self.sil(label, dur) };
        self.each(|t| format!("[{k}:a:{t}]{chain}[{label}_t{t}]"));
    }
    pub fn xfade(&mut self, a: &str, b: &str, out: &str, td: f64) {
        self.each(|t| format!("[{a}_t{t}][{b}_t{t}]acrossfade=d={td:.3}:c1=tri:c2=tri[{out}_t{t}]"));
    }
    pub fn concat(&mut self, labels: &[&str]) {
        let n = labels.len();
        self.each(|t| format!("{}concat=n={n}:v=0:a=1[ac_t{t}]", labels.iter().map(|l| format!("[{l}_t{t}]")).collect::<String>()));
    }
    /// a row of the clip split off with U (`chain` = its filters after the input, its delay included)
    pub fn row(&mut self, track: u32, chain: String) {
        if track >= 1 && track < self.n {
            self.rows.push((track, chain));
        }
    }
    /// each kept track with its rows mixed in, at the edit's volume: [ao1] [ao2] ...
    pub fn finish(&mut self, volume: f64) {
        for t in 1..self.n {
            let rows: Vec<String> = self.rows.iter().filter(|r| r.0 == t).map(|r| r.1.clone()).collect();
            let mut ins = format!("[ac_t{t}]");
            for (i, c) in rows.iter().enumerate() {
                self.g.push(format!("[0:a:{t}]{c}[r{i}_t{t}]"));
                ins += &format!("[r{i}_t{t}]");
            }
            let mix = if rows.is_empty() { String::new() } else { format!("amix=inputs={}:normalize=0:duration=first,", rows.len() + 1) };
            self.g.push(format!("{ins}{mix}volume={volume:.3}[ao{t}]"));
        }
    }
}

/// ffmpeg output options for the kept tracks: [ao1].. after the mix, their names ("Voice chat: Discord") copied from
/// the clip, only the mix plays by default
pub fn map_args(n: u32) -> Vec<String> {
    if n < 2 {
        return vec![];
    }
    let mut a: Vec<String> = ["-map_metadata:s:a:0", "0:s:a:0", "-disposition:a:0", "default"].map(String::from).to_vec();
    for t in 1..n {
        a.extend(["-map".into(), format!("[ao{t}]"), format!("-map_metadata:s:a:{t}"), format!("0:s:a:{t}"), format!("-disposition:a:{t}"), "0".into()]);
    }
    a
}

/// The names of a clip's sound tracks ("Mix", "Voice chat: Discord"), "" where it has none. "SoundHandler" is what ffmpeg writes by itself.
pub fn names(ff: &std::path::Path, clip: &std::path::Path) -> Vec<String> {
    crate::edrender::hidden_cmd(&crate::edrender::ffprobe(ff))
        .args(["-v", "error", "-select_streams", "a", "-show_entries", "stream=index:stream_tags=handler_name", "-of", "csv=p=0"]).arg(clip)
        .stdin(std::process::Stdio::null()).output()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().map(|l| l.split_once(',').map_or("", |x| x.1).trim().trim_matches('"')).map(|n| if n == "SoundHandler" { String::new() } else { n.into() }).collect())
        .unwrap_or_default()
}

/// Each track's name has two places in an .mp4, and ffmpeg takes only one along when it writes a clip anew: Echo and ffprobe still found
/// it, VLC and video editors showed "Track 1" to "Track 7" after a trim (26 Dec 2026). These options write the other one again.
pub fn titles(ff: &std::path::Path, src: &std::path::Path) -> Vec<String> {
    names(ff, src).iter().enumerate().filter(|(_, n)| !n.is_empty()).flat_map(|(t, n)| [format!("-metadata:s:a:{t}"), format!("title={n}")]).collect()
}

impl crate::editor::Editor {
    /// how many of the clip's sound tracks an export keeps (0 = only the mix): the plain export of a clip with several
    pub fn kept_tracks(&self, preset: &str, has_audio: bool) -> u32 {
        if matches!(preset, "" | "over") && has_audio && !self.p.mute && self.tracks > 1 {
            self.tracks
        } else {
            0
        }
    }
}

/// how many sound tracks an MP4 has, from its box headers (a few small reads, the media itself is skipped).
/// None = not an MP4 this can read.
#[cfg(test)]
pub fn sound_tracks(path: &Path) -> Option<u32> {
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let moov = kids(&mut f, 0, len).into_iter().find(|b| &b.0 == b"moov")?;
    let mut n = 0;
    for trak in kids(&mut f, moov.1, moov.2).into_iter().filter(|b| &b.0 == b"trak") {
        let Some(mdia) = kids(&mut f, trak.1, trak.2).into_iter().find(|b| &b.0 == b"mdia") else { continue };
        let Some(hdlr) = kids(&mut f, mdia.1, mdia.2).into_iter().find(|b| &b.0 == b"hdlr") else { continue };
        // hdlr: version + flags, pre_defined, then the handler type
        let mut ty = [0u8; 4];
        if f.seek(SeekFrom::Start(hdlr.1 + 8)).is_ok() && f.read_exact(&mut ty).is_ok() && &ty == b"soun" {
            n += 1;
        }
    }
    Some(n)
}

/// the boxes between `from` and `to`: (type, where its contents start, where it ends)
#[cfg(test)]
fn kids(f: &mut std::fs::File, from: u64, to: u64) -> Vec<([u8; 4], u64, u64)> {
    let mut out = vec![];
    let mut at = from;
    while at + 8 <= to && out.len() < 4096 {
        let mut h = [0u8; 16];
        if f.seek(SeekFrom::Start(at)).is_err() || f.read_exact(&mut h[..8]).is_err() {
            break;
        }
        let ty = [h[4], h[5], h[6], h[7]];
        let (size, head) = match u32::from_be_bytes([h[0], h[1], h[2], h[3]]) {
            0 => (to - at, 8),
            1 => {
                if f.read_exact(&mut h[8..16]).is_err() {
                    break;
                }
                (u64::from_be_bytes([h[8], h[9], h[10], h[11], h[12], h[13], h[14], h[15]]), 16)
            }
            s => (s as u64, 8),
        };
        if size < head || at + size > to {
            break;
        }
        out.push((ty, at + head, at + size));
        at += size;
    }
    out
}

/// The programs that can be heard in a clip with a track for each: (track, the app's name when the clip knows it - "Discord" -, else what
/// kind of sound it is). For U in the editor and Trim > Audio in the player. Levels unknown = every track counts.
pub fn app_rows(tracks: u32, levels: &[f64], apps: &[String]) -> Vec<(u32, String)> {
    let loud = |t: u32| t < tracks && levels.get(t as usize).is_none_or(|&l| l > -70.0);
    [(3, "Game"), (4, "Voice chat"), (5, "Browser"), (6, "Music")].into_iter().filter(|(t, _)| loud(*t))
        .map(|(t, l)| (t, apps.get(t as usize).filter(|a| !a.is_empty()).cloned().unwrap_or_else(|| l.into()))).collect()
}

/// How many rows U (Separate audio) would give this clip, the same way `Editor::detach_audio` picks them: game, voice
/// chat, browser and music when they have sound, else desktop; plus the mic when it has sound. None below 2 - then
/// there's nothing to hint at. Levels unknown (not measured yet) count as sound.
pub fn split_rows(tracks: u32, levels: &[f64]) -> Option<u32> {
    let loud = |t: u32| t < tracks && levels.get(t as usize).map_or(true, |&l| l > -70.0);
    let n = if tracks >= 6 {
        let apps = (3..=6).filter(|&t| loud(t)).count() as u32;
        apps.max(1) + loud(2) as u32
    } else if tracks == 3 {
        2
    } else {
        (1..tracks).filter(|&t| loud(t)).count() as u32
    };
    (n >= 2).then_some(n)
}

/// The edit for ffmpeg. Windows takes 32,767 characters for a whole command, and an edit with a hundred cuts is longer than
/// that: the export failed at once, with every encoder. A long one goes into a file (`-/filter_complex` came with ffmpeg 7,
/// and the option before it is on its way out).
pub fn graph_args(graph: &str, file: &std::path::Path, major: u32) -> Vec<String> {
    if graph.len() > 16_000 && std::fs::write(file, graph).is_ok() {
        let how = if major == 0 || major >= 7 { "-/filter_complex" } else { "-filter_complex_script" };
        return vec![how.into(), file.to_string_lossy().into()];
    }
    vec!["-filter_complex".into(), graph.into()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hint_counts_the_rows_u_would_give() {
        // 7 tracks: game + voice chat + mic have sound, browser + music silent
        assert_eq!(split_rows(7, &[-20.0, -20.0, -30.0, -25.0, -40.0, -90.0, -90.0]), Some(3));
        // nothing per app: desktop + mic
        assert_eq!(split_rows(7, &[-20.0, -20.0, -30.0, -90.0, -90.0, -90.0, -90.0]), Some(2));
        // no mic either: one row, nothing to hint at
        assert_eq!(split_rows(7, &[-20.0, -20.0, -90.0, -90.0, -90.0, -90.0, -90.0]), None);
        // not measured yet: every track counts
        assert_eq!(split_rows(7, &[]), Some(5));
        // Per-app tracks off: game + mic; an edit with only the mix: nothing
        assert_eq!(split_rows(3, &[]), Some(2));
        assert_eq!(split_rows(1, &[]), None);
    }

    #[test]
    fn each_kept_track_is_cut_like_the_mix_and_another_files_piece_is_silent_there() {
        let mut k = Keep::new(3);
        k.cut("a0", Some(0), "atrim=start=1.000:end=2.000", 1.0);
        k.cut("a1", None, "atrim=start=0.000:end=2.000", 2.0);
        k.xfade("a0", "a1", "xa1", 0.5);
        k.concat(&["xa1"]);
        k.finish(1.0);
        let g = k.g.join(";");
        assert!(g.contains("[0:a:1]atrim=start=1.000:end=2.000[a0_t1]") && g.contains("[0:a:2]atrim=start=1.000:end=2.000[a0_t2]"), "{g}");
        assert!(g.contains("anullsrc=r=48000:cl=stereo,atrim=duration=2.000") && g.contains("[a1_t2]"), "{g}");
        assert!(!g.contains("[1:a"), "another file's tracks are never read: {g}");
        assert!(g.contains("[a0_t1][a1_t1]acrossfade=d=0.500") && g.contains("[xa1_t2]concat=n=1:v=0:a=1[ac_t2]"), "{g}");
        assert!(g.contains("[ac_t1]volume=1.000[ao1]") && g.contains("[ac_t2]volume=1.000[ao2]"), "{g}");
        assert!(!g.contains("[0:a:0]") && !g.contains("ao3"), "the mix and tracks the clip doesn't have stay out: {g}");
    }

    #[test]
    fn a_split_row_goes_into_its_own_track_only() {
        let mut k = Keep::new(7);
        k.row(4, "atrim=start=0:end=3,adelay=500:all=1".into());
        k.row(0, "x".into()); // the mix row: not a kept track
        k.row(9, "x".into()); // a track the clip doesn't have
        k.concat(&["a0"]);
        k.finish(0.8);
        let g = k.g.join(";");
        assert!(g.contains("[0:a:4]atrim=start=0:end=3,adelay=500:all=1[r0_t4]"), "{g}");
        assert!(g.contains("[ac_t4][r0_t4]amix=inputs=2:normalize=0:duration=first,volume=0.800[ao4]"), "{g}");
        assert!(g.contains("[ac_t3]volume=0.800[ao3]") && !g.contains("[0:a:9]") && !g.contains("r0_t0"), "{g}");
    }

    #[test]
    fn only_a_clip_with_several_tracks_maps_them_and_the_mix_plays_first() {
        assert!(map_args(0).is_empty() && map_args(1).is_empty());
        let a = map_args(3).join(" ");
        assert_eq!(a, "-map_metadata:s:a:0 0:s:a:0 -disposition:a:0 default -map [ao1] -map_metadata:s:a:1 0:s:a:1 -disposition:a:1 0 -map [ao2] -map_metadata:s:a:2 0:s:a:2 -disposition:a:2 0");
    }

    fn mp4_box(ty: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut b = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        b.extend_from_slice(ty);
        b.extend_from_slice(body);
        b
    }
    fn trak(handler: &[u8; 4]) -> Vec<u8> {
        let hdlr = mp4_box(b"hdlr", &[&[0u8; 8][..], handler, &[0u8; 13]].concat());
        mp4_box(b"trak", &[mp4_box(b"tkhd", &[0; 20]), mp4_box(b"mdia", &[mp4_box(b"mdhd", &[0; 24]), hdlr].concat())].concat())
    }

    #[test]
    fn sound_tracks_are_counted_from_the_box_headers() {
        // a big media box with a 64-bit size first (the recorder's clips), then the track list
        let mut mdat = 1u32.to_be_bytes().to_vec();
        mdat.extend_from_slice(b"mdat");
        mdat.extend_from_slice(&(16u64 + 100).to_be_bytes());
        mdat.extend_from_slice(&[0; 100]);
        let moov = mp4_box(b"moov", &[mp4_box(b"mvhd", &[0; 100]), trak(b"vide"), trak(b"soun"), trak(b"soun"), trak(b"soun")].concat());
        let f = std::env::temp_dir().join(format!("echo-tracks-{}.mp4", std::process::id()));
        std::fs::write(&f, [mp4_box(b"ftyp", b"isom0000"), mdat, moov].concat()).unwrap();
        assert_eq!(sound_tracks(&f), Some(3));
        std::fs::write(&f, b"not an mp4 at all").unwrap();
        assert_eq!(sound_tracks(&f), None);
        let _ = std::fs::remove_file(&f);
    }
}
