//! Recordings made with AV1 on Windows in 2.0.53, 2.0.54 and 2.0.55-beta.1: their pieces were written as MPEG-TS, which
//! can't hold AV1 for ffmpeg, so the picture sits in them as unnamed data and saving failed with "Stream map '' matches no
//! streams". Nothing is missing, only the label: Echo keeps such a recording for the next start, and here each piece is
//! written again as the Matroska it should have been, with every picture at its own time and the sound untouched.

use super::*;
use std::path::Path;

/// an MPEG-TS piece with unnamed data and no video, as ffmpeg sees it
fn broken(piece: &Path) -> bool {
    let mut first = [0u8];
    if !fs::File::open(piece).is_ok_and(|mut f| std::io::Read::read_exact(&mut f, &mut first).is_ok()) || first[0] != 0x47 {
        return false;
    }
    hidden("ffprobe").args(["-v", "error", "-show_entries", "stream=codec_type", "-of", "csv=p=0"]).arg(piece).output().is_ok_and(|o| {
        let s = String::from_utf8_lossy(&o.stdout);
        s.contains("data") && !s.contains("video")
    })
}

/// Mends the broken AV1 pieces among `pieces` in place, and adds their lengths to the list next to them (exact joins).
/// A piece that can't be mended stays as it is. Returns how many were mended.
pub(super) fn mend_all(pieces: &[PathBuf]) -> usize {
    // a normal Record is checked at both ends only: asking ffprobe takes a moment per piece, and an hour has 1,800
    if !pieces.first().is_some_and(|p| broken(p)) && !pieces.last().is_some_and(|p| broken(p)) {
        return 0;
    }
    let mut n = 0;
    for p in pieces.iter().filter(|p| broken(p)) {
        match mend(p) {
            Ok(len) => {
                n += 1;
                if let (Some(dir), Some(name)) = (p.parent(), p.file_name().and_then(|x| x.to_str())) {
                    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(dir.join(save::PIECE_LIST)) {
                        let _ = f.write_all(format!("{name},0.000000,{len:.6}\n").as_bytes());
                    }
                }
            }
            Err(e) => log_line(&format!("session: an AV1 piece without a readable picture couldn't be mended: {e}")),
        }
    }
    if n > 0 {
        log_line(&format!("session: {n} AV1 piece(s) had their picture as unnamed data - mended"));
    }
    n
}

/// ffprobe's "1.400000,10593" lines -> (time in microseconds, bytes) of each picture
fn pictures(csv: &str) -> Vec<(i64, usize)> {
    csv.lines().filter_map(|l| {
        let mut f = l.trim().split(',');
        let (t, n) = (f.next()?.parse::<f64>().ok()?, f.next()?.parse::<usize>().ok()?);
        Some(((t * 1e6).round() as i64, n))
    }).collect()
}

/// how long the pictures last, the last one included (seconds)
fn length(pics: &[(i64, usize)]) -> Option<f64> {
    let mut t: Vec<i64> = pics.iter().map(|p| p.0).collect();
    t.sort_unstable();
    let mut steps: Vec<i64> = t.windows(2).map(|w| w[1] - w[0]).filter(|s| *s > 0).collect();
    steps.sort_unstable();
    let frame = steps.get(steps.len() / 2)?;
    Some((t.last()? - t.first()? + frame) as f64 / 1e6)
}

fn mend(piece: &Path) -> Result<f64, String> {
    let probe = |what: &[&str]| hidden("ffprobe").args(["-v", "error"]).args(what).args(["-of", "csv=p=0"]).arg(piece).output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string()).map_err(err);
    let pics = pictures(&probe(&["-select_streams", "d:0", "-show_entries", "packet=pts_time,size"])?);
    let len = length(&pics).ok_or("no pictures in it")?;
    let start = probe(&["-show_entries", "format=start_time"])?.trim().parse::<f64>().unwrap_or(0.0);
    let (raw, ivf, new) = (piece.with_extension("mend.obu"), piece.with_extension("mend.ivf"), piece.with_extension("mend.mkv"));
    let r = (|| {
        run(&["-i"], piece, &["-map", "0:d:0", "-c", "copy", "-f", "data"], &raw)?;
        let d = fs::read(&raw).map_err(err)?;
        if pics.iter().map(|p| p.1).sum::<usize>() != d.len() {
            return Err("its pictures and their sizes don't fit together".to_string());
        }
        // the same wrapper the recorder uses: each picture with its time
        let mut out = crate::framepipe::header("av1", 0, 0).to_vec();
        let mut at = 0;
        for (t, n) in &pics {
            out.extend_from_slice(&crate::framepipe::frame_head(*n, *t));
            out.extend_from_slice(&d[at..at + n]);
            at += n;
        }
        fs::write(&ivf, out).map_err(err)?;
        let (ivf_s, back) = (ivf.to_string_lossy().to_string(), format!("{:.6}", -start));
        run(&["-copyts", "-i"], piece, &["-f", "ivf", "-i", &ivf_s, "-map", "1:v", "-map", "0:a", "-c:v", "copy", "-c:a", "pcm_s16le",
            "-output_ts_offset", &back, "-f", "matroska"], &new)?;
        fs::rename(&new, piece).map_err(err)
    })();
    for f in [&raw, &ivf, &new] {
        let _ = fs::remove_file(f);
    }
    r.map(|_| len)
}

fn run(before: &[&str], input: &Path, args: &[&str], out: &Path) -> Result<(), String> {
    let o = save::ffmpeg_save().args(["-hide_banner", "-loglevel", "error", "-y"]).args(before).arg(input).args(args).arg(out)
        .stdout(Stdio::null()).stderr(Stdio::piped()).output().map_err(err)?;
    if o.status.success() {
        return Ok(());
    }
    Err(String::from_utf8_lossy(&o.stderr).trim().lines().next().unwrap_or("ffmpeg failed").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_length_counts_the_last_picture() {
        let p = pictures("1.400000,10593\n1.433333,31750\nN/A,5\n1.466667,2866\n");
        assert_eq!(p, [(1_400_000, 10593), (1_433_333, 31750), (1_466_667, 2866)]);
        assert!((length(&p).unwrap() - 0.1).abs() < 0.0001);
        assert_eq!(length(&p[..1]), None);
    }

    /// Real ffmpeg: AV1 pieces written the wrong way (no picture in them, as 2.0.53 / 2.0.54 did) join into a whole clip
    /// after mending: every picture, even steps over the joins, sound and picture together.
    #[test]
    fn a_recording_without_a_picture_gets_it_back() {
        let dir = std::env::temp_dir().join(format!("echo-av1-mend-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let ff = || { let mut c = std::process::Command::new("ffmpeg"); c.args(["-hide_banner", "-loglevel", "error", "-y"]).stdout(Stdio::null()).stderr(Stdio::null()); c };
        let ok = |c: &mut std::process::Command| c.status().is_ok_and(|s| s.success());
        let ivf = dir.join("in.ivf");
        if !ok(ff().args(["-f", "lavfi", "-i", "testsrc2=s=320x240:r=60:d=6", "-c:v", "libsvtav1", "-preset", "10", "-svtav1-params", "lp=2", "-g", "120", "-f", "ivf"]).arg(&ivf)) {
            eprintln!("this ffmpeg can't encode AV1 - skipped");
            let _ = fs::remove_dir_all(&dir);
            return;
        }
        assert!(ok(ff().args(["-f", "lavfi", "-i", "sine=r=48000:d=6", "-f", "ivf", "-i"]).arg(&ivf)
            .args(["-map", "1:v", "-map", "0:a", "-map", "0:a", "-c:v", "copy", "-c:a", "s302m", "-strict", "-2", "-ac", "2", "-f", "segment",
                "-segment_time", "2", "-reset_timestamps", "1", "-segment_format", "mpegts"]).arg(dir.join("%06d.ts"))));
        let mut segs: Vec<PathBuf> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "ts")).collect();
        segs.sort();
        let (list, out) = (dir.join("list.txt"), dir.join("clip.mp4"));
        let join = || {
            fs::write(&list, save::concat_list(&segs).body).unwrap();
            ok(ff().args(["-f", "concat", "-safe", "0", "-i"]).arg(&list).args(["-map", "0:v", "-map", "0:a", "-c:v", "copy", "-c:a", "aac", "-f", "mp4"]).arg(&out))
        };
        assert!(!join(), "the pieces have a picture already: this test makes them the wrong way");
        assert_eq!(mend_all(&segs), segs.len());
        assert!(join(), "the mended pieces didn't join");
        assert_eq!(mend_all(&segs), 0, "a good piece is left alone");
        let probe = |sel: &str| -> Vec<f64> {
            let o = std::process::Command::new("ffprobe").args(["-v", "error", "-select_streams", sel, "-show_entries", "packet=pts_time", "-of", "csv=p=0"]).arg(&out).output().unwrap();
            let mut t: Vec<f64> = String::from_utf8_lossy(&o.stdout).lines().filter_map(|l| l.trim().trim_end_matches(',').parse().ok()).collect();
            t.sort_by(|a, b| a.partial_cmp(b).unwrap());
            t
        };
        let (v, a) = (probe("v"), probe("a:1"));
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(v.len(), 360);
        let worst = v.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
        assert!(worst < 1.5 / 60.0, "a {:.1} ms step", worst * 1000.0);
        assert!((v[0] - a[0]).abs() < 0.05 && (v[359] - a[a.len() - 1]).abs() < 0.1, "picture {:.3}-{:.3} s, sound {:.3}-{:.3} s", v[0], v[359], a[0], a[a.len() - 1]);
    }
}
