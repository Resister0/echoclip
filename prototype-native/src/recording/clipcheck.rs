//! The first clip after an update is looked at once: is there a picture, sound, are both about as long, can the first seconds be shown?
//! Three faults that spoiled clips reached players in December and were found only when somebody wrote (23 Dec 2026). A save that fails
//! says so already (errsend.rs); this is for one that ends well with something wrong in it. Once per version, at low priority; what it
//! finds goes into the log and as one line to echoclip.link with the other serious errors, never the clip's name. off:clip_check stops it.
use serde_json::json;
use std::path::Path;

const DONE: &str = "clip_checked"; // native_ui.json: the version whose first clip was looked at

/// What is wrong, in fixed words so equal faults count as one. `sound` = each sound track's length
fn judge(picture: Option<f64>, sound: &[f64], shown: usize) -> Option<&'static str> {
    let Some(v) = picture else { return Some(r"first clip of this version: no picture in it") };
    let Some(a) = sound.iter().copied().reduce(f64::max) else { return Some(r"first clip of this version: no sound track in it") };
    if v > 0.0 && a > 0.0 && (v - a).abs() > 2.0 {
        return Some(if v < a { r"first clip of this version: the picture is shorter than the sound" } else { r"first clip of this version: the sound is shorter than the picture" });
    }
    (v > 1.0 && shown < 10).then_some(r"first clip of this version: the picture can't be shown")
}

/// ffprobe's "video,12.3" / "audio,12.3" lines
fn lengths(out: &str) -> (Option<f64>, Vec<f64>) {
    let (mut v, mut a) = (None, vec![]);
    for l in out.lines() {
        let mut p = l.trim().split(',');
        let (kind, secs) = (p.next().unwrap_or(""), p.next().and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0));
        match kind {
            "video" if v.is_none() => v = Some(secs),
            "audio" => a.push(secs),
            _ => {}
        }
    }
    (v, a)
}

fn quiet(exe: &Path) -> std::process::Command {
    #[allow(unused_mut)]
    let mut c = crate::edrender::hidden_cmd(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000 | 0x0000_4000); // no window, below-normal priority
    }
    #[cfg(target_os = "linux")]
    echo_core::linuxutil::background(&mut c);
    c
}

/// a clip was saved (window's thread; the look runs on its own)
pub fn saved(path: &str) {
    let ver = crate::lib_set::app_version();
    if path.is_empty() || crate::lib_fx::ui_get(DONE).as_str() == Some(ver.as_str()) || crate::crashmark::off("clip_check") {
        return;
    }
    crate::lib_fx::ui_set(DONE, json!(ver));
    let Some(ff) = crate::sheets::ffmpeg() else { return };
    let clip = std::path::PathBuf::from(path);
    std::thread::spawn(move || {
        // its card picture and the like come first
        std::thread::sleep(std::time::Duration::from_secs(10));
        let probe = quiet(&crate::edrender::ffprobe(&ff)).args(["-v", "error", "-show_entries", "stream=codec_type,duration", "-of", "csv=p=0"]).arg(&clip).output();
        let Some(probe) = probe.ok().filter(|o| o.status.success()) else { return }; // moved or deleted meanwhile
        let (v, a) = lengths(&String::from_utf8_lossy(&probe.stdout));
        let shown = quiet(&ff).args(["-nostdin", "-hide_banner", "-loglevel", "error", "-t", "2", "-i"]).arg(&clip).args(["-map", "0:v:0", "-f", "framecrc", "-"]).output()
            .map_or(0, |o| String::from_utf8_lossy(&o.stdout).lines().filter(|l| l.starts_with("0,")).count());
        if !clip.exists() {
            return;
        }
        match judge(v, &a, shown) {
            None => echo_core::recorder::log_line(&format!("first clip of {ver}: looked at, fine ({:.1} s, {} sound tracks)", v.unwrap_or(0.0), a.len())),
            Some(why) => {
                echo_core::recorder::log_line(&format!("{why} (picture {v:?} s, sound {a:?} s, {shown} pictures shown)"));
                crate::errsend::tell("save", why);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_good_clip_is_fine_and_a_spoiled_one_is_named() {
        let (v, a) = lengths("video,30.016\naudio,30.02\naudio,30.02\n");
        assert_eq!((v, a.len()), (Some(30.016), 2));
        assert_eq!(judge(v, &a, 120), None);
        assert!(judge(None, &a, 0).unwrap().contains("no picture"));
        assert!(judge(v, &[], 120).unwrap().contains("no sound"));
        assert!(judge(Some(4.0), &a, 120).unwrap().contains("picture is shorter"));
        assert!(judge(v, &[12.0], 120).unwrap().contains("sound is shorter"));
        assert!(judge(v, &a, 0).unwrap().contains("can't be shown"));
        // a length ffprobe doesn't know is no fault, nor a clip of a moment
        assert_eq!(judge(Some(0.0), &a, 50), None);
        assert_eq!(judge(Some(0.5), &[0.4], 3), None);
    }
}
