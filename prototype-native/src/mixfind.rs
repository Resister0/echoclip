//! Which sounds of a clip are in its mix, the track that plays (25 Dec 2026, for Trim > Audio). Recorded with "Only the apps below", the mix
//! leaves some programs out, and a new mix must not bring them in. The recorder adds the very samples that are on the tracks, so the mix can
//! be taken apart: how much of each track is in it (least squares over the whole clip, at 4 kHz, which is enough and quick).
//! What doesn't add up (a video from the editor with music or other clips, whose sound is only in the mix) can't be made anew from the
//! tracks: `unsure`, and the list has one row for all of it.
use std::io::Read;
use std::path::Path;
use std::process::Stdio;

/// so much of a track at least, and it's in the mix (a slider at a quarter still is)
const PART: f64 = 0.15;
/// the share of a sound that may stay unexplained: of the programs in the mix, without the microphone. Measured with it, a loud voice
/// would hide any mistake about a quiet game
const LEFT: f64 = 0.1;
/// ... and so much of the whole mix, which the sound's compression leaves
const NOISE: f64 = 0.005;

/// How a clip's mix is made. Nothing in it = everything is in the mix as loud as on its track.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Made {
    /// "Only the apps below": added up from the programs' own tracks. The desktop track has sounds this mix never had
    pub by_app: bool,
    /// tracks with sound that aren't in the mix
    pub out: Vec<u32>,
    /// in the mix, but not on the desktop track: a program on another output device than the recorded one
    pub beside: Vec<u32>,
    /// tracks that are louder or quieter in the mix than by themselves ("Volume of its own track"), and how much
    pub loud: Vec<(u32, f64)>,
    /// the tracks don't explain the mix: it has sounds that are on none of them
    pub unsure: bool,
}
impl Made {
    fn unsure() -> Made {
        Made { unsure: true, ..Default::default() }
    }
    pub fn of(&self, track: u32) -> f64 {
        self.loud.iter().find(|x| x.0 == track).map_or(1.0, |x| x.1)
    }
}

/// Only clips with program tracks have a mix that differs from them.
pub fn made(ff: &Path, clip: &Path, tracks: u32) -> Made {
    if tracks < 6 {
        return Made::default();
    }
    products(ff, clip, tracks as usize).map_or_else(Made::unsure, |g| from(&g))
}

/// each track times each other one, added up over the clip
fn products(ff: &Path, clip: &Path, n: usize) -> Option<Vec<Vec<f64>>> {
    let each: String = (0..n).map(|t| format!("[0:a:{t}]aresample=4000,aformat=sample_fmts=s16:channel_layouts=mono[m{t}];")).collect();
    let ins: String = (0..n).map(|t| format!("[m{t}]")).collect();
    let mut run = crate::edrender::long_cmd(ff).args(["-v", "error", "-nostdin", "-i"]).arg(clip)
        .args(["-filter_complex", &format!("{each}{ins}amerge=inputs={n}[o]"), "-map", "[o]", "-f", "s16le", "-"])
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut out = std::io::BufReader::with_capacity(1 << 16, run.stdout.take()?);
    let (mut g, mut raw, mut v) = (vec![vec![0.0; n]; n], vec![0u8; n * 2], vec![0.0; n]);
    while out.read_exact(&mut raw).is_ok() {
        for (x, b) in v.iter_mut().zip(raw.as_chunks::<2>().0) {
            *x = i16::from_le_bytes(*b) as f64 / 32768.0;
        }
        for i in 0..n {
            if v[i] != 0.0 {
                for k in i..n {
                    g[i][k] += v[i] * v[k];
                }
            }
        }
    }
    let ok = run.wait().is_ok_and(|s| s.success());
    // only the upper half was counted, the lower one is the same
    ok.then(|| (0..n).map(|i| (0..n).map(|k| g[i.min(k)][i.max(k)]).collect()).collect())
}

fn from(g: &[Vec<f64>]) -> Made {
    // silent all through: not in any mix, and nothing to leave out
    let loud = |t: usize| g[t][t] > g[0][0] * 1e-5;
    let apps: Vec<usize> = (3..g.len()).filter(|&t| loud(t)).collect();
    // how much of each is in the mix, and what they don't explain of it; None = too much
    let known = |cols: &[usize]| -> Option<(Vec<f64>, f64)> {
        let (s, left) = shares(g, 0, cols)?;
        let mic = cols.iter().position(|&t| t == 2).map_or(0.0, |i| s[i]);
        let rest = (g[0][0] - 2.0 * mic * g[0][2] + mic * mic * g[2][2]).max(0.0);
        (left < rest * LEFT + g[0][0] * NOISE).then_some((s, left))
    };
    // Another volume in the mix than on its own track. Small differences are only the sound's compression, and a track that lies a little
    // beside the others looks quieter than it is: then as much of it is left over as was found
    let other = |t: usize, x: f64, left: f64, of: usize| (x >= PART && (x - 1.0).abs() > 0.1 && left < x * x * g[t][t] * 0.25 + g[of][of] * NOISE).then(|| (t as u32, x.min(8.0)));
    // how much of each program the desktop track has
    let (desk, desk_left) = if loud(1) { shares(g, 1, &apps) } else { None }.unwrap_or_else(|| (vec![0.0; apps.len()], 0.0));
    let away: Vec<usize> = apps.iter().zip(&desk).filter(|(_, x)| **x < PART).map(|(t, _)| *t).collect();
    // surely not on the desktop: nothing as loud is left over there
    let off_desk = |t: usize| away.contains(&t) && desk_left < g[t][t] * 0.5;
    let mic_apps: Vec<usize> = [2].into_iter().filter(|&t| loud(t)).chain(apps.iter().copied()).collect();
    // "Everything on the PC": the desktop and the microphone are all of it, with the programs the desktop doesn't have
    let whole: Vec<usize> = [1, 2].into_iter().filter(|&t| loud(t)).chain(away.iter().copied()).collect();
    let all = known(&whole).filter(|(s, _)| !loud(1) || s[0] >= PART);
    if let Some((s, left)) = known(&mic_apps) {
        let by_app = all.as_ref().is_none_or(|a| {
            // the programs explain more than the desktop does, or one of them is neither on the desktop nor in the mix
            left + g[0][0] * NOISE * 0.2 < a.1 || mic_apps.iter().zip(&s).any(|(&t, x)| *x < PART && off_desk(t))
        });
        if by_app {
            let is = |want: bool| mic_apps.iter().zip(&s).filter(move |(_, x)| (**x >= PART) == want).map(|(t, _)| *t);
            return Made {
                by_app,
                out: is(false).map(|t| t as u32).collect(),
                beside: is(true).filter(|&t| off_desk(t)).map(|t| t as u32).collect(),
                loud: mic_apps.iter().zip(&s).filter_map(|(&t, &x)| other(t, x, left, 0)).collect(),
                unsure: false,
            };
        }
    }
    let Some((s, left)) = all else { return Made::unsure() };
    let part = |t: usize| whole.iter().position(|&x| x == t).map_or(0.0, |i| s[i]);
    // a program on the desktop: from that track, where no voice is in the way
    let on_desk = apps.iter().zip(&desk).filter_map(|(&t, &x)| other(t, x, desk_left, 1));
    Made {
        by_app: false,
        out: [2].into_iter().filter(|&t| loud(t) && part(t) < PART).map(|t| t as u32).collect(),
        beside: away.iter().filter(|&&t| part(t) >= PART).map(|&t| t as u32).collect(),
        loud: whole.iter().zip(&s).filter(|(t, _)| **t != 1).filter_map(|(&t, &x)| other(t, x, left, 0)).chain(on_desk).collect(),
        unsure: false,
    }
}

/// How much of each of these tracks is in track `of`, and how much of it (its energy) they don't explain. None = can't be told
fn shares(g: &[Vec<f64>], of: usize, cols: &[usize]) -> Option<(Vec<f64>, f64)> {
    let n = cols.len();
    if n == 0 || g[of][of] <= 0.0 {
        return None;
    }
    let mut a: Vec<Vec<f64>> = cols.iter().map(|&r| cols.iter().map(|&c| g[r][c] + if r == c { g[r][r] * 1e-6 } else { 0.0 }).chain([g[r][of]]).collect()).collect();
    for i in 0..n {
        let p = (i..n).max_by(|&x, &y| a[x][i].abs().total_cmp(&a[y][i].abs()))?;
        a.swap(i, p);
        let row = a[i].clone();
        if row[i].abs() < 1e-12 {
            return None;
        }
        for (r, other) in a.iter_mut().enumerate() {
            if r != i {
                let f = other[i] / row[i];
                other.iter_mut().zip(&row).for_each(|(x, y)| *x -= f * y);
            }
        }
    }
    let s: Vec<f64> = (0..n).map(|i| a[i][n] / a[i][i]).collect();
    let left = g[of][of] - cols.iter().zip(&s).map(|(&t, x)| g[t][of] * x).sum::<f64>();
    Some((s, left.max(0.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a stand-in for sound: noise that is the same for the same number
    fn noise(seed: u32, len: usize) -> Vec<f64> {
        let mut x = seed.wrapping_mul(2_654_435_761) | 1;
        (0..len).map(|_| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x as f64 / u32::MAX as f64 - 0.5 }).collect()
    }
    fn plus(parts: &[(&[f64], f64)]) -> Vec<f64> {
        (0..parts[0].0.len()).map(|i| parts.iter().map(|(p, v)| p[i] * v).sum()).collect()
    }
    fn g(t: &[Vec<f64>]) -> Vec<Vec<f64>> {
        t.iter().map(|a| t.iter().map(|b| a.iter().zip(b).map(|(x, y)| x * y).sum()).collect()).collect()
    }

    #[test]
    fn a_program_that_is_not_in_the_mix_is_found() {
        let n: Vec<Vec<f64>> = (1..=6).map(|s| noise(s, 8000)).collect();
        let (mic, game, voice, web, music) = (&n[0], &n[1], &n[2], &n[3], &n[4]);
        let desk = plus(&[(game, 1.0), (voice, 1.0), (web, 1.0), (music, 1.0)]);
        let clip = |mix: Vec<f64>| g(&[mix, desk.clone(), mic.clone(), game.clone(), voice.clone(), web.clone(), music.clone()]);
        let out = |g: Vec<Vec<f64>>| from(&g).out;
        assert_eq!(out(clip(plus(&[(&desk, 1.0), (mic, 1.0)]))), [0u32; 0], "everything on the PC");
        assert_eq!(out(clip(plus(&[(game, 1.0), (voice, 0.3), (mic, 1.0)]))), [5, 6], "a quiet voice is still in it");
        assert_eq!(out(clip(plus(&[(game, 1.0), (voice, 1.0)]))), [2, 5, 6], "nor is the microphone");
        assert_eq!(out(clip(desk.clone())), [2], "everything but the microphone");
        // the program's track lies a little beside the mix, and something else is in it: no guess
        assert_eq!(from(&clip(plus(&[(&n[5], 1.0), (game, 1.0)]))), Made::unsure());
        // two clips in one video: the second one's sound is only in the mix
        let half = |v: &[f64], first: bool| -> Vec<f64> { v.iter().enumerate().map(|(i, x)| if (i < 4000) == first { *x } else { 0.0 }).collect() };
        let all = plus(&[(&desk, 1.0), (mic, 1.0)]);
        let one = |v: &[f64]| half(v, true);
        let mix = plus(&[(&one(&all), 1.0), (&half(&n[5], false), 2.0)]);
        assert!(from(&g(&[mix, one(&desk), one(mic), one(game), one(voice), one(web), one(music)])).unsure);
        // only the game was heard: the others are silent, not left out
        let still = vec![0.0; 8000];
        assert_eq!(out(g(&[game.clone(), game.clone(), still.clone(), game.clone(), still.clone(), still.clone(), still.clone()])), [0u32; 0]);
    }
    #[test]
    fn a_program_on_another_device_and_one_at_another_volume_are_found() {
        let n: Vec<Vec<f64>> = (1..=6).map(|s| noise(s, 8000)).collect();
        let (mic, game, voice, web) = (&n[0], &n[1], &n[2], &n[3]);
        let still = vec![0.0; 8000];
        // the voices go to a headset, the recorder adds them to the mix when it saves
        let desk = plus(&[(game, 1.0), (web, 1.0)]);
        let m = from(&g(&[plus(&[(&desk, 1.0), (mic, 1.0), (voice, 1.0)]), desk.clone(), mic.clone(), game.clone(), voice.clone(), web.clone(), still.clone()]));
        assert_eq!(m, Made { beside: vec![4], ..Default::default() });
        // ... and quiet ones as well
        let m = from(&g(&[plus(&[(&desk, 1.0), (mic, 1.0), (voice, 0.2)]), desk.clone(), mic.clone(), game.clone(), voice.clone(), web.clone(), still.clone()]));
        assert_eq!((m.beside.clone(), (m.of(4) * 10.0).round()), (vec![4], 2.0));
        // nothing but the voices
        let m = from(&g(&[plus(&[(voice, 1.0), (mic, 1.0)]), still.clone(), mic.clone(), still.clone(), voice.clone(), still.clone(), still.clone()]));
        assert_eq!(m, Made { beside: vec![4], ..Default::default() });
        // the voices' own track at 40 %: in the mix they are two and a half times as loud
        let desk = plus(&[(game, 1.0), (voice, 1.0)]);
        let low = plus(&[(voice, 0.4)]);
        let m = from(&g(&[plus(&[(&desk, 1.0), (mic, 1.0)]), desk.clone(), mic.clone(), game.clone(), low, still.clone(), still.clone()]));
        assert_eq!((m.beside.len(), m.out.len(), m.loud.len(), (m.of(4) * 10.0).round(), m.of(3)), (0, 0, 1, 25.0, 1.0));
        // a program's track that lies beside the desktop's by a few samples: it is on the desktop, nothing is added
        let late: Vec<f64> = game.iter().cycle().skip(7).take(8000).copied().collect();
        let m = from(&g(&[plus(&[(game, 1.0), (mic, 1.0)]), game.clone(), mic.clone(), late, still.clone(), still.clone(), still]));
        assert_eq!(m, Made::default());
    }
    #[test]
    fn a_loud_microphone_hides_no_mistake() {
        let n: Vec<Vec<f64>> = (1..=6).map(|s| noise(s, 8000)).collect();
        let (mic, game, voice, web) = (plus(&[(&n[0], 4.0)]), &n[1], &n[2], &n[3]);
        let still = vec![0.0; 8000];
        // the game's own track lies beside the desktop's by some hundredths of a second: only partly the same, and that isn't its volume
        for alike in [0.4, 0.8, 0.9] {
            let beside = plus(&[(game, alike), (&n[4], f64::sqrt(1.0 - alike * alike))]);
            let desk = plus(&[(game, 1.0), (voice, 1.0)]);
            let m = from(&g(&[plus(&[(&desk, 1.0), (&mic, 1.0)]), desk.clone(), mic.clone(), beside, voice.clone(), still.clone(), still.clone()]));
            assert_eq!(m, Made::default(), "{alike}");
        }
        // "Only the apps below" without the browser: it isn't in the mix, however loud the voice is
        for v in [1.0, 2.0, 4.0] {
            let (mic, desk) = (plus(&[(&n[0], v)]), plus(&[(game, 1.0), (web, 0.95)]));
            let m = from(&g(&[plus(&[(game, 1.0), (&mic, 1.0)]), desk, mic, game.clone(), still.clone(), plus(&[(web, 0.95)]), still.clone()]));
            assert_eq!(m, Made { by_app: true, out: vec![5], ..Default::default() }, "{v}");
        }
        // the voices' track at 40 %, next to the loud microphone
        let desk = plus(&[(game, 1.0), (voice, 1.0)]);
        let m = from(&g(&[plus(&[(&desk, 1.0), (&mic, 1.0)]), desk.clone(), mic, game.clone(), plus(&[(voice, 0.4)]), still.clone(), still]));
        assert_eq!((m.out.len(), m.beside.len(), m.loud.len(), (m.of(4) * 10.0).round()), (0, 0, 1, 25.0));
    }
    #[test]
    fn a_mix_of_single_programs_is_told_from_the_desktops() {
        let n: Vec<Vec<f64>> = (1..=6).map(|s| noise(s, 8000)).collect();
        let (mic, game, voice, web, other) = (&n[0], &n[1], &n[2], &n[3], &n[4]);
        let still = vec![0.0; 8000];
        // a program without a track of its own is on the desktop and not in the mix
        for v in [0.7, 0.2] {
            let m = from(&g(&[plus(&[(game, 1.0), (mic, 1.0)]), plus(&[(game, 1.0), (other, v)]), mic.clone(), game.clone(), still.clone(), still.clone(), still.clone()]));
            assert_eq!(m, Made { by_app: true, ..Default::default() }, "{v}");
        }
        // only the microphone is in it
        let m = from(&g(&[mic.clone(), other.clone(), mic.clone(), still.clone(), still.clone(), still.clone(), still.clone()]));
        assert_eq!(m, Made { by_app: true, ..Default::default() });
        // the voices and a browser on a headset, the browser left out
        let m = from(&g(&[plus(&[(game, 1.0), (voice, 1.0), (mic, 1.0)]), game.clone(), mic.clone(), game.clone(), voice.clone(), web.clone(), still.clone()]));
        assert_eq!(m, Made { by_app: true, out: vec![5], beside: vec![4], ..Default::default() });
        // a very quiet browser next to a loud microphone
        let (loud, quiet) = (plus(&[(mic, 3.0)]), plus(&[(web, 0.3)]));
        let m = from(&g(&[plus(&[(game, 1.0), (&loud, 1.0)]), plus(&[(game, 1.0), (&quiet, 1.0)]), loud, game.clone(), still.clone(), quiet, still.clone()]));
        assert_eq!(m, Made { by_app: true, out: vec![5], ..Default::default() });
        // quiet voices whose track lies beside the desktop's, under a loud game: nothing is known about their volume
        let (loud, beside) = (plus(&[(game, 3.2)]), plus(&[(voice, 0.5), (other, 0.866)]));
        let desk = plus(&[(&loud, 1.0), (voice, 1.0)]);
        let m = from(&g(&[plus(&[(&desk, 1.0), (mic, 1.0)]), desk.clone(), mic.clone(), loud, beside, still.clone(), still]));
        assert_eq!(m, Made::default());
    }
}
