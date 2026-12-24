//! How loud each sound track of a clip is, for the editor (U = one row per track that has sound). Reading that took one or two rounds through
//! the whole clip per track, up to twelve, at every opening of the editor (24 Dec 2026). Now one round reads all tracks, and the answer stays next
//! to the clip's other files in .thumbs (<name>.edsound.json) with the clip's size and time, and counts only for that very file.

use crate::sheets::quiet_cmd;
use std::path::Path;
use std::process::Stdio;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sound {
    size: u64,
    time: u64,
    /// mean volume of each track in dB, -91 = silent
    pub levels: Vec<f64>,
    /// the app each track was recorded from, "" where the clip doesn't say
    pub apps: Vec<String>,
    /// the desktop track holds sound that is on none of the app tracks
    pub other: bool,
}

/// `kept` = the file in .thumbs
pub fn of(ff: &Path, clip: &Path, tracks: u32, kept: &Path) -> Sound {
    let (size, time) = stamp(clip);
    if let Some(s) = read(kept).filter(|s| fits(s, (size, time), tracks)) {
        return s;
    }
    let half = all_at_once(ff, clip, tracks);
    let read = half.as_ref().map_or_else(|| track_levels(ff, clip, tracks), |h| h.iter().map(|t| Some(mean(t))).collect());
    let levels: Vec<f64> = read.iter().map(|l| l.unwrap_or(-91.0)).collect();
    let other = other_sound(&levels, |t| half.as_ref().map_or_else(|| half_seconds(ff, clip, t), |h| h.get(t as usize).cloned()));
    let whole = read.iter().all(Option::is_some) && other.is_some();
    let s = Sound { size, time, apps: crate::edrender::track_apps(ff, clip), other: other.unwrap_or(false), levels };
    // A clip that changed meanwhile, or of which one track couldn't be read, is read again next time: kept, that track would stay "silent".
    if whole && size > 0 && stamp(clip) == (size, time) && s.apps.len() >= tracks as usize {
        let j = serde_json::json!({ "size": size, "time": time, "levels": s.levels, "apps": s.apps, "other": s.other });
        let _ = std::fs::write(kept, j.to_string());
    }
    s
}

fn read(kept: &Path) -> Option<Sound> {
    let j: serde_json::Value = serde_json::from_slice(&std::fs::read(kept).ok()?).ok()?;
    Some(Sound {
        size: j["size"].as_u64()?,
        time: j["time"].as_u64()?,
        levels: j["levels"].as_array()?.iter().map(|v| v.as_f64()).collect::<Option<_>>()?,
        apps: j["apps"].as_array()?.iter().map(|v| v.as_str().map(String::from)).collect::<Option<_>>()?,
        other: j["other"].as_bool()?,
    })
}

fn fits(s: &Sound, stamp: (u64, u64), tracks: u32) -> bool {
    stamp.0 > 0 && (s.size, s.time) == stamp && s.levels.len() == tracks as usize
}

fn stamp(clip: &Path) -> (u64, u64) {
    let Ok(m) = std::fs::metadata(clip) else { return (0, 0) };
    (m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64))
}

/// mean volume (dB) of every audio track (Echo's track_levels; -91 = silent, None = ffmpeg couldn't read it)
fn track_levels(ff: &Path, clip: &Path, tracks: u32) -> Vec<Option<f64>> {
    (0..tracks).map(|k| {
        let o = quiet_cmd(ff).args(["-hide_banner", "-nostats", "-i"]).arg(clip)
            .args(["-map", &format!("0:a:{k}"), "-af", "volumedetect", "-vn", "-sn", "-f", "null", "-"])
            .stdin(Stdio::null()).stdout(Stdio::null()).output().ok().filter(|o| o.status.success())?;
        Some(String::from_utf8_lossy(&o.stderr).lines().find_map(|l| l.split("mean_volume:").nth(1).and_then(|v| v.trim().trim_end_matches("dB").trim().parse::<f64>().ok())).filter(|l| l.is_finite()).unwrap_or(-91.0))
    }).collect()
}

const HALVES: &str = "aresample=48000,asetnsamples=24000,astats=metadata=1:reset=1:measure_perchannel=none:measure_overall=RMS_level,ametadata=mode=print:key=lavfi.astats.Overall.RMS_level:file=";

/// `half_seconds` of every track in one round. Each track writes a small file in a folder of its own, with short names: a path in a filter needs
/// escaping. None = it didn't work, then each track is read by itself as before.
fn all_at_once(ff: &Path, clip: &Path, tracks: u32) -> Option<Vec<Vec<f64>>> {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("echo-edsound-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).ok()?;
    let mut c = quiet_cmd(ff);
    c.current_dir(&dir).args(["-hide_banner", "-nostats", "-loglevel", "error", "-i"]).arg(std::path::absolute(clip).ok()?).args(["-vn", "-sn"]);
    for k in 0..tracks {
        c.args(["-map", &format!("0:a:{k}"), &format!("-filter:a:{k}"), &format!("{HALVES}{k}.txt")]);
    }
    let ok = c.args(["-f", "null", "-"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    let r = ok.then(|| (0..tracks).map(|k| std::fs::read_to_string(dir.join(format!("{k}.txt"))).ok().map(|t| powers(&t))).collect()).flatten();
    let _ = std::fs::remove_dir_all(&dir);
    r
}

fn powers(said: &str) -> Vec<f64> {
    said.lines().filter_map(|l| l.split_once("RMS_level="))
        .map(|(_, v)| v.trim().parse::<f64>().ok().filter(|x| x.is_finite()).map_or(0.0, |x| 10f64.powf(x / 10.0))).collect()
}
/// the mean volume (dB) those half seconds make, -91 = silent like ffmpeg's volumedetect says it
fn mean(halves: &[f64]) -> f64 {
    let p = halves.iter().sum::<f64>() / halves.len().max(1) as f64;
    if p > 0.0 { (10.0 * p.log10()).max(-91.0) } else { -91.0 }
}

/// Loudness (power) of one audio track, one number per half second; None = ffmpeg couldn't read it.
fn half_seconds(ff: &Path, clip: &Path, track: u32) -> Option<Vec<f64>> {
    let o = quiet_cmd(ff).args(["-hide_banner", "-nostats", "-loglevel", "error", "-i"]).arg(clip)
        .args(["-map", &format!("0:a:{track}"), "-vn", "-sn", "-af", &format!("{HALVES}-"), "-f", "null", "-"])
        .stdin(Stdio::null()).stderr(Stdio::null()).output().ok().filter(|o| o.status.success())?;
    Some(powers(&String::from_utf8_lossy(&o.stdout)))
}

/// Does the desktop track (1) hold sound that is on none of the app tracks (3-6), e.g. a notification or an app Echo
/// doesn't know? At least a second in all where it is clearly louder than those together. None = a track couldn't be read.
fn other_sound(levels: &[f64], halves: impl Fn(u32) -> Option<Vec<f64>>) -> Option<bool> {
    if levels.len() < 7 || levels[1] <= -70.0 {
        return Some(false);
    }
    let apps = (3..7).filter(|&t| levels[t as usize] > -70.0).map(&halves).collect::<Option<Vec<_>>>()?;
    Some(crate::edrender::louder_parts(&halves(1)?, &apps) >= 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_is_only_listened_to_once() {
        let Some(ff) = crate::sheets::ffmpeg() else { return };
        let dir = std::env::temp_dir().join(format!("echo-edsound-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (clip, kept) = (dir.join("a.mp4"), dir.join("a.edsound.json"));
        let make = |tone: &str| crate::edrender::hidden_cmd(&ff)
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", tone, "-f", "lavfi", "-i", "anullsrc=d=2", "-map", "0", "-map", "1", "-c:a", "aac"]).arg(&clip).status().unwrap().success();
        assert!(make("sine=d=2"));
        let a = of(&ff, &clip, 2, &kept);
        assert!(a.levels[0] > -40.0 && a.levels[1] < -70.0, "{a:?}");
        // no ffmpeg this time: the answer is the kept one
        assert_eq!(of(Path::new("/nowhere/ffmpeg"), &clip, 2, &kept), a);
        // another file under the same name, or another number of tracks: measured again
        assert!(make("anullsrc=d=3"));
        assert!(of(&ff, &clip, 2, &kept).levels[0] < -70.0);
        assert_eq!(of(&ff, &clip, 1, &kept).levels.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The only limit is -70 dB: both ways have to say the same about each track, also about the quiet ones round that limit.
    #[test]
    fn one_round_says_the_same_as_one_for_each_track() {
        let Some(ff) = crate::sheets::ffmpeg() else { return };
        let dir = std::env::temp_dir().join(format!("echo-edsound-one-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // an apostrophe and a comma in the name: nothing of the path may reach a filter
        let clip = dir.join("it's, a clip.mkv");
        let mut c = crate::edrender::hidden_cmd(&ff);
        c.args(["-v", "error", "-y"]);
        let sounds = ["sine=f=300:d=7.3,volume=-10dB", "sine=f=500:d=7.3,volume=-46dB", "sine=f=500:d=7.3,volume=-53dB", "anullsrc=d=7.3", "sine=f=90:d=2,apad=whole_dur=7.3"];
        for s in sounds {
            c.args(["-f", "lavfi", "-i", s]);
        }
        for k in 0..sounds.len() {
            c.args(["-map", &k.to_string()]);
        }
        assert!(c.args(["-c:a", "pcm_s16le"]).arg(&clip).status().unwrap().success());
        let n = sounds.len() as u32;
        let (one, each) = (all_at_once(&ff, &clip, n).expect("one round"), track_levels(&ff, &clip, n));
        for (k, (h, e)) in one.iter().zip(&each).enumerate() {
            let (a, b) = (mean(h), e.unwrap());
            assert!((a - b).abs() < 1.0 && (a > -70.0) == (b > -70.0), "track {k}: {a:.1} and {b:.1} dB");
            assert_eq!(h, &half_seconds(&ff, &clip, k as u32).unwrap());
        }
        assert!(all_at_once(&ff, &clip, n + 1).is_none(), "a track that isn't there");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_track_that_could_not_be_read_is_not_kept_as_silent() {
        let Some(ff) = crate::sheets::ffmpeg() else { return };
        let dir = std::env::temp_dir().join(format!("echo-edsound-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (clip, kept) = (dir.join("a.mp4"), dir.join("a.edsound.json"));
        assert!(crate::edrender::hidden_cmd(&ff).args(["-v", "error", "-y", "-f", "lavfi", "-i", "sine=d=2", "-c:a", "aac"]).arg(&clip).status().unwrap().success());
        // the clip has one track: the second one can't be read
        assert_eq!(track_levels(&ff, &clip, 2)[1], None);
        assert_eq!(of(&ff, &clip, 2, &kept).levels[1], -91.0);
        assert!(!kept.exists());
        assert!(half_seconds(&ff, &clip, 0).is_some_and(|h| h.len() >= 4) && half_seconds(&ff, &clip, 1).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
