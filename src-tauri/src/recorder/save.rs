//! Saving a clip: the last N seconds of the replay buffer's 2 s parts joined into one file (`save_to`, `join`) -
//! the video copied, the 7 sound tracks encoded, an exact concat list with the plain one as a fallback, silence where a
//! part has no sound, and the HEVC tag. Sound track rules: Echo's CLAUDE.md checklist. A child module of recorder.rs:
//! the same `impl Recorder`, and it sees the recorder's private helpers.

use super::*;

/// ffmpeg for saving a clip: since the buffer holds raw audio (9 Nov 2026) a save ENCODES the AAC tracks - a few
/// seconds of full CPU. Below-normal priority on Windows so a game running at the same time never waits for it.
pub(super) fn ffmpeg_save() -> Command {
    #[allow(unused_mut)]
    let mut c = sys_cmd("ffmpeg");
    c.arg("-nostdin");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000 | 0x0000_4000); // CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS
    }
    c
}

/// Video timing of one buffer segment (mpegts), read straight from the file's PES headers (no ffprobe):
/// (first video PTS - first PTS of any stream, video length incl. its last frame), both in seconds, and how many bytes
/// ffmpeg has to look at to find the same first PTS (first_look).
/// The concat demuxer otherwise steps from segment to segment by the LONGEST stream (audio runs a few ms
/// past the video), which left a one-frame hole in the video at every 2 s segment join = clips looked choppy.
fn ts_video_timing(path: &std::path::Path) -> Option<(f64, f64, usize)> {
    let d = std::fs::read(path).ok()?;
    // an AV1 piece is Matroska inside (capture.rs buffer_format): not this reader's
    if d.first() != Some(&0x47) { return None; }
    let pts_of = |p: &[u8]| -> u64 {
        (((p[0] as u64 >> 1) & 7) << 30) | ((p[1] as u64) << 22) | (((p[2] as u64) >> 1) << 15) | ((p[3] as u64) << 7) | ((p[4] as u64) >> 1)
    };
    let (mut vmin, mut vmax, mut smin) = (u64::MAX, 0u64, u64::MAX);
    let mut vpts: Vec<u64> = Vec::new();
    // where the second picture starts (the first one is whole by then), and the earliest sound with its place
    let (mut vsecond, mut sound) = (None, (u64::MAX, 0usize));
    let mut i = 0;
    while i + 188 <= d.len() {
        let pk = &d[i..i + 188];
        i += 188;
        if pk[0] != 0x47 || pk[1] & 0x40 == 0 { continue; } // only packets that start a PES
        let afc = (pk[3] >> 4) & 3;
        if afc & 1 == 0 { continue; }
        let mut o = 4;
        if afc & 2 != 0 { o += 1 + pk[4] as usize; }
        if o + 14 > 188 { continue; }
        let p = &pk[o..];
        if p[0] != 0 || p[1] != 0 || p[2] != 1 { continue; }
        let sid = p[3];
        if p[7] & 0x80 == 0 { continue; } // no PTS
        let pts = pts_of(&p[9..14]);
        smin = smin.min(pts);
        if (0xE0..=0xEF).contains(&sid) {
            if vpts.len() == 1 { vsecond = Some(i); }
            vmin = vmin.min(pts); vmax = vmax.max(pts); vpts.push(pts);
        } else if pts < sound.0 {
            sound = (pts, i);
        }
    }
    if vpts.len() < 2 || smin == u64::MAX { return None; }
    vpts.sort_unstable();
    let mut deltas: Vec<u64> = vpts.windows(2).map(|w| w[1] - w[0]).filter(|&x| x > 0).collect();
    if deltas.is_empty() { return None; }
    deltas.sort_unstable();
    let frame = deltas[deltas.len() / 2];
    let look = first_look(vmin, sound, vsecond.unwrap_or(0));
    Some(((vmin - smin) as f64 / 90000.0, (vmax - vmin + frame) as f64 / 90000.0, look))
}

/// ffmpeg's normal look into a piece (bytes). A short one keeps saves fast, see concat_list.
const LOOK: usize = 65536;

/// How far ffmpeg has to look into a piece to start it where ts_video_timing says. It takes the earliest time it has
/// SEEN as the piece's start: with a big first picture, or sound that comes far into the file, the short look missed
/// one of the two and the piece landed up to 85 ms off - an uneven step at every 2 s join (13 Dec 2026, a laptop
/// with built-in Intel graphics: 8 long and 7 short steps in 30 s). Only where picture and sound start at different
/// times; at the same time (1 ms) it doesn't matter which one it saw.
fn first_look(picture: u64, sound: (u64, usize), second_picture: usize) -> usize {
    if sound.0 == u64::MAX || picture.abs_diff(sound.0) < 90 {
        return LOOK;
    }
    second_picture.max(sound.1) + LOOK
}

/// Video length of each AV1 piece. They're Matroska (MPEG-TS can't hold AV1), so ts_video_timing can't read them;
/// ffmpeg keeps a list of every finished piece's cut times next to them (capture.rs), and the cuts are the video's own
/// keyframe times - the same exact joins TS pieces get. Lines are "seg_0003.ts,6.000000,8.000000".
pub(super) const PIECE_LIST: &str = "pieces.csv";

pub(super) fn listed_lengths(dir: &std::path::Path) -> std::collections::HashMap<String, f64> {
    std::fs::read_to_string(dir.join(PIECE_LIST)).unwrap_or_default().lines().filter_map(|l| {
        let mut f = l.trim().split(',');
        let (name, a, b) = (f.next()?, f.next()?.parse::<f64>().ok()?, f.next()?.parse::<f64>().ok()?);
        (b > a).then(|| (name.to_string(), b - a))
    }).collect()
}

/// How many of the newest buffer pieces a save of `seconds` takes, and the time they cover. `ends` = each piece's
/// last write (seconds, oldest first); a piece covers the time since the one before it ended. A piece is one
/// key-frame interval (fps x 2 frames), so it lasts 2 s only while the encoder gets every frame: on a PC whose game
/// kept the graphics card full it got ~47 a second, pieces were 2.5 s, and counting 151 of them made a 5-minute key
/// save 382 s (12 Dec 2026; a 4 Dec log had 522 s). The same time as before (seconds + one piece, the newest runs on
/// past the keypress) at a normal pace. A gap longer than 4 pieces is the PC asleep or the clock changed, not a long
/// piece: it counts as one piece, so a clip after a sleep isn't 2 s long and the clock-jump check still sees the jump.
pub(super) fn pieces_for(ends: &[f64], seconds: u32) -> (usize, f64) {
    let want = seconds as f64 + SEG as f64;
    let mut have = 0.0;
    for i in (1..ends.len()).rev() {
        let gap = ends[i] - ends[i - 1];
        have += if gap > 4.0 * SEG as f64 { SEG as f64 } else { gap.max(0.0) };
        if have >= want {
            return (ends.len() - i, have);
        }
    }
    // the whole buffer; the oldest piece's own start isn't known: one piece
    (ends.len(), if ends.is_empty() { 0.0 } else { have + SEG as f64 })
}

/// Major version of the ffmpeg Echo runs (Windows: the bundled 9.x; Linux AppImage: the system's; Flatpak: 9.0),
/// read once from "ffmpeg -version". Git builds ("N-112345-g…") count as new; unreadable = 0 (old, safe path).
pub(super) fn ffmpeg_major() -> u32 {
    static V: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *V.get_or_init(|| {
        let out = ffmpeg().arg("-version").stdout(Stdio::piped()).stderr(Stdio::null()).output()
            .map(|o| String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("").to_string()).unwrap_or_default();
        let v = out.split_whitespace().nth(2).unwrap_or("");
        let major = if v.starts_with("N-") { 99 } else {
            v.trim_start_matches('n').split(|c: char| !c.is_ascii_digit()).next().and_then(|d| d.parse().ok()).unwrap_or(0)
        };
        log_line(&format!("ffmpeg: '{}' -> version {major}{}", out.trim(), if major >= 5 { " (fast saves)" } else { " (saves read every segment fully)" }));
        major
    })
}

/// concat list for the segments: with "duration" lines so the VIDEO of each segment joins the next one exactly
/// (falls back to plain "file" lines if a segment can't be read).
pub(super) fn concat_list(segs: &[std::path::PathBuf]) -> String {
    let listed = segs.first().and_then(|p| p.parent()).map(listed_lengths).unwrap_or_default();
    let t: Vec<Option<(f64, f64, usize)>> = segs.iter().map(|p| ts_video_timing(p).or_else(|| {
        listed.get(p.file_name()?.to_str()?).map(|len| (0.0, *len, LOOK))
    })).collect();
    let all = t.iter().all(|x| x.is_some());
    let mut body = String::new();
    for (k, p) in segs.iter().enumerate() {
        body += &format!("file '{}'\n", p.to_string_lossy().replace('\\', "/").replace('\'', "'\\''"));
        // no stream probing per segment: the stream types are in each segment's header, and probing the raw
        // (s302m) audio of every 2 s segment made a save ~5x slower (9 Nov 2026: 2.0 -> 0.43 s per 24 s of clip).
        // "option" lines need ffmpeg 5+: the Linux AppImage uses the system's ffmpeg (Ubuntu 22.04 = 4.4 would
        // fail every save with them), so only when this PC's ffmpeg is new enough
        // skip_estimate_duration_from_pts: ffmpeg otherwise reads the END of each segment to guess its length, and a
        // frame from there could come out first on the real read. Every later frame of that segment then got squashed
        // behind it = a ~1.9 s freeze at some joins, in 120/144 fps clips (24 Nov 2026). The "duration" lines cover it.
        if ffmpeg_major() >= 5 {
            let look = t[k].map_or(LOOK, |x| x.2);
            body += &format!("option analyzeduration 0\noption probesize {look}\noption skip_estimate_duration_from_pts 1\n");
        }
        if let (true, Some((lead, vdur, _)), Some((next_lead, ..))) = (all, t[k], t.get(k + 1).copied().flatten()) {
            // next segment's video must start right where this one's video ends
            let dur = vdur + lead - next_lead;
            if dur > 0.0 { body += &format!("duration {dur:.6}\n"); }
        }
    }
    body
}

/// The fallback list (24 Nov 2026): only "file" lines - no option lines, no exact joins. Works with any ffmpeg.
/// "+faststart" (the file's index at the front, so a browser starts playing before it has all of it) makes ffmpeg write
/// the whole file a SECOND time. 7 Dec 2026: an hour-long recording took many minutes to show up; anything over
/// 10 minutes keeps the index at the end - players on the PC don't mind, and share links use their own copy.
fn faststart(pieces: usize) -> bool {
    pieces as u64 * SEG as u64 <= 600
}

/// ffmpeg's `-progress` lines: "out_time_us=12345678" (also "out_time_ms", which is microseconds too) -> seconds
fn progress_secs(line: &str) -> Option<f64> {
    let v = line.strip_prefix("out_time_us=").or_else(|| line.strip_prefix("out_time_ms="))?;
    v.trim().parse::<f64>().ok().filter(|x| *x >= 0.0).map(|x| x / 1e6)
}

/// runs the save's ffmpeg like `output()`; with `progress` it also reads ffmpeg's progress lines while it works
pub(super) fn run_reporting(mut c: Command, progress: Option<&dyn Fn(f64)>) -> std::io::Result<std::process::Output> {
    let Some(on) = progress else {
        return c.stdout(Stdio::null()).stderr(Stdio::piped()).output();
    };
    let mut child = c.args(["-progress", "pipe:1", "-nostats"]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    // stderr in its own thread: a full pipe would stop ffmpeg
    let err = child.stderr.take().map(|mut e| std::thread::spawn(move || { let mut b = vec![]; let _ = std::io::Read::read_to_end(&mut e, &mut b); b }));
    if let Some(o) = child.stdout.take() {
        for line in std::io::BufRead::lines(std::io::BufReader::new(o)).map_while(Result::ok) {
            if let Some(t) = progress_secs(&line) {
                on(t);
            }
        }
    }
    let status = child.wait()?;
    let stderr = err.and_then(|h| h.join().ok()).unwrap_or_default();
    Ok(std::process::Output { status, stdout: vec![], stderr })
}

fn concat_list_plain(segs: &[std::path::PathBuf]) -> String {
    segs.iter().map(|p| format!("file '{}'\n", p.to_string_lossy().replace('\\', "/").replace('\'', "'\\''"))).collect()
}

impl Recorder {
    /// Save the last `seconds` (default: first hotkey's length).
    pub fn save(&self, seconds: Option<u32>) -> Result<String, String> {
        self.save_to(seconds, None)
    }

    /// Where a clip saved now goes, for the library's "Saving clip…" card (only shown in the folder it lands in):
    /// the clip's folder, else its game name (name_by_game), else "" (no folder / game). Same rules as save_to.
    pub fn save_target(&self, seconds: u32) -> String {
        let cfg = self.settings();
        let game = detect_game().or_else(|| {
            self.last_game.lock().unwrap().as_ref()
                .filter(|(_, t)| t.elapsed().as_secs() <= seconds as u64 + 30)
                .map(|(g, _)| g.clone())
        });
        let folder = game.as_ref().map(|g| cfg.game_folder(g)).filter(|g| !g.is_empty() && cfg.game_folders && cfg.game_rule(g).folder && !RESERVED_DIRS.iter().any(|r| r.eq_ignore_ascii_case(g)));
        match folder {
            Some(f) => f.trim_end_matches('.').to_string(),
            None => if cfg.name_by_game { game.unwrap_or_default() } else { String::new() },
        }
    }

    /// `to`: write the clip there instead of the library (self-test); no thumbnail / storage check then.
    pub(super) fn save_to(&self, seconds: Option<u32>, to: Option<PathBuf>) -> Result<String, String> {
        let cfg = self.settings();
        let seconds = seconds.unwrap_or_else(|| cfg.hotkeys.first().map(|h| h.seconds).unwrap_or(30));
        let _one_at_a_time = self.save_lock.lock().unwrap_or_else(|e| e.into_inner());
        let t0 = Instant::now();
        let list = || -> Result<Vec<(SystemTime, PathBuf)>, String> {
            // 8 Dec 2026: no buffer folder at all = the recorder never started (a full /tmp on a Bazzite PC): say the
            // buffer is empty, not "No such file or directory (os error 2)"
            let dir = match fs::read_dir(&self.buf_dir) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
                r => r.map_err(err)?,
            };
            let mut v: Vec<(SystemTime, PathBuf)> = dir
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().map_or(false, |x| x == "ts"))
                .filter_map(|p| modified(&p).map(|t| (t, p)))
                .collect();
            v.sort();
            Ok(v)
        };
        let mut segs = list()?;
        if segs.is_empty() {
            // 17 Nov 2026: in the Flatpak the usual cause is the screen-share dialog, often hidden behind Echo
            #[cfg(target_os = "linux")]
            if crate::linuxutil::in_flatpak() {
                return Err("Buffer is empty - recording hasn't started. Look for the \"share your screen\" dialog (it can be behind Echo's window), pick a screen and press Share.".into());
            }
            return Err("Buffer is empty - recording isn't running. Check the ffmpeg log.".into());
        }
        // The newest segment is still being written (ffmpeg holds back its last second or so).
        // Wait until ffmpeg moves on to the next file, so the clip reaches the moment of the keypress.
        let live = segs.last().unwrap().1.clone();
        if self.is_recording() {
            let wait = Instant::now();
            while wait.elapsed() < Duration::from_millis(SEG as u64 * 1000 * 2 + 1500) {
                std::thread::sleep(Duration::from_millis(100));
                let now = list()?;
                if now.last().map_or(false, |(_, p)| *p != live) {
                    segs = now;
                    // keep everything up to (and including) the segment that was live at the keypress
                    if let Some(i) = segs.iter().position(|(_, p)| *p == live) {
                        segs.truncate(i + 1);
                    }
                    break;
                }
            }
        }
        let ends: Vec<f64> = segs.iter().map(|(t, _)| t.duration_since(SystemTime::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())).collect();
        let (need, covered) = pieces_for(&ends, seconds);
        let start = segs.len().saturating_sub(need);

        fs::create_dir_all(&cfg.clips_dir).map_err(err)?;
        // game in front now, else the last game seen during this clip
        let game = detect_game().or_else(|| {
            self.last_game.lock().unwrap().as_ref()
                .filter(|(_, t)| t.elapsed().as_secs() <= seconds as u64 + 30)
                .map(|(g, _)| g.clone())
        });
        let prefix = if cfg.name_by_game { game.clone() } else { None }.unwrap_or_else(|| "Clip".into());
        // " (Echo)" only in the file name (Discord shows it when the file is pasted); the library hides it
        let name = format!("{prefix} {}", chrono::Local::now().format("%Y-%m-%d %H-%M-%S (Echo).mp4"));
        let dir = match game.map(|g| cfg.game_folder(&g)).filter(|g| !g.is_empty() && cfg.game_folders && cfg.game_rule(g).folder && !RESERVED_DIRS.iter().any(|r| r.eq_ignore_ascii_case(g))) {
            Some(g) => PathBuf::from(&cfg.clips_dir).join(g.trim_end_matches('.')),
            None => PathBuf::from(&cfg.clips_dir),
        };
        fs::create_dir_all(&dir).map_err(err)?;
        let test = to.is_some();
        let out = to.unwrap_or_else(|| dir.join(name));
        // write next to it under a temp name: the library never shows a half-written (black) clip
        let fin = out.clone();
        let out = out.with_extension("saving.tmp");
        // Try with the newest (still-being-written) segment; if that breaks the join, drop it.
        // Still failing: drop the oldest segments one by one (up to 3 = 6 s) - a broken oldest segment
        // (e.g. half overwritten by the buffer wrap) shouldn't lose the whole clip. (An audio track without
        // any data is handled inside join() with a silent track.)
        let mut ok = false;
        'tries: for skip in 0..=3usize {
            for end in [segs.len(), segs.len().saturating_sub(1)] {
                if end <= start + skip {
                    break 'tries;
                }
                if self.join(&segs[start + skip..end], &out)? {
                    if skip > 0 {
                        log_line(&format!("save: worked without the oldest {skip} segment(s)"));
                    }
                    ok = true;
                    break 'tries;
                }
            }
        }
        if !ok {
            return Err("ffmpeg failed to join the clip".into());
        }
        fs::rename(&out, &fin).map_err(err)?;
        let out = fin.to_string_lossy().to_string();
        log_line(&format!("save: {seconds}s -> {out} in {:.1}s", t0.elapsed().as_secs_f32()));
        if test {
            return Ok(out);
        }
        if let Some(t) = crate::framesteps::clip_timing(ffmpeg(), Path::new(&out), 30) {
            log_line(&format!("save: frames {t}"));
        }
        if let Ok(t) = self.thumb(&out) {
            // a clip far longer than the time its pieces cover = audio and video timestamps split apart: restart for
            // the next one
            if t.duration > covered.max(seconds as f64) + 60.0 {
                log_line(&format!("save: clip is {:.0} s long, wanted {seconds} s - timestamps broke, restarting the recorder", t.duration));
                RESTART_REC.store(true, Ordering::Relaxed);
            }
        }
        self.enforce_storage(&cfg);
        Ok(out)
    }

    /// HEVC clips get the "hvc1" tag (plays on Apple / in browsers). Not when the software fallback recorded H.264 anyway.
    pub(super) fn hevc_tag(&self) -> bool {
        self.settings().codec == "hevc" && self.mode.lock().map_or(true, |m| m.as_str() != SOFTWARE_MODE)
    }

    pub(super) fn join(&self, segs: &[(SystemTime, PathBuf)], out: &PathBuf) -> Result<bool, String> {
        self.join_with(segs, out, None)
    }

    /// `join` that also says how far it is (seconds of the output written so far) - the long recording's card.
    pub(super) fn join_with(&self, segs: &[(SystemTime, PathBuf)], out: &PathBuf, progress: Option<&dyn Fn(f64)>) -> Result<bool, String> {
        let list = self.buf_dir.join(format!("list_{}.txt", std::process::id()));
        let paths: Vec<PathBuf> = segs.iter().map(|(_, p)| p.clone()).collect();
        let body = concat_list(&paths);
        fs::write(&list, &body).map_err(err)?;
        let cfg = self.settings();
        // video copied, the buffer's raw audio (s302m) encoded to AAC here - the same tracks clips always had.
        // 18 Nov 2026: apps that play to another output device than the recorded one (off_device_tracks) are mixed
        // into the mix track here, for the whole clip - the audio gets encoded here anyway, so it costs next to nothing
        let off: Vec<u32> = if cfg.app_tracks { off_device_tracks() } else { vec![] };
        // the tracks' names: which apps were heard in these pieces (the editor shows them)
        let (t0, t1) = (paths.first().and_then(|p| modified(p)), paths.last().and_then(|p| modified(p)));
        let named: Vec<String> = match (t0, t1) {
            (Some(a), Some(b)) if cfg.app_tracks => (1..4).filter_map(|k| {
                let n = heard_names(k, unix_secs(a).saturating_sub(SEG as u64), unix_secs(b));
                (!n.is_empty()).then(|| [format!("-metadata:s:a:{}", k + 3), format!("handler_name={}: {}", APP_TRACKS[k], n.join(" + "))])
            }).flatten().collect(),
            _ => vec![],
        };
        let run = |off: &[u32], named: &[String]| {
            let mut c = ffmpeg_save();
            c.args(["-hide_banner", "-loglevel", "error", "-y", "-f", "concat", "-safe", "0", "-i"]).arg(&list);
            if off.is_empty() {
                c.args(["-map", "0:v", "-map", "0:a"]);
            } else {
                let ins: String = off.iter().map(|t| format!("[0:a:{t}]")).collect();
                c.args(["-filter_complex".to_string(), format!("[0:a:0]{ins}amix=inputs={}:normalize=0:duration=first[mix]", off.len() + 1)]);
                c.args(["-map", "0:v", "-map", "[mix]"]);
                for t in 1..7 {
                    c.args(["-map".to_string(), format!("0:a:{t}")]);
                }
            }
            c.args(["-c:v", "copy", "-c:a", "aac", "-b:a", "160k", "-ac", "2"])
                .args(if faststart(segs.len()) { &["-movflags", "+faststart"][..] } else { &[][..] })
                .args(if self.hevc_tag() { &["-tag:v", "hvc1"][..] } else { &[][..] })
                .args(named)
                .args(["-f", "mp4"])
                .arg(out);
            run_reporting(c, progress)
        };
        let mut status = run(&off, &named).map_err(err)?;
        if !off.is_empty() {
            if status.status.success() {
                let names: Vec<&str> = off.iter().map(|&t| APP_TRACKS[(t - 3) as usize]).collect();
                log_line(&format!("save: {} plays to another output device - mixed into the clip's main track", names.join(", ")));
            } else {
                log_line(&format!("save: mixing the other-device app tracks in failed ({}) - saved without", String::from_utf8_lossy(&status.stderr).trim().lines().next().unwrap_or("")));
                status = run(&[], &[]).map_err(err)?;
            }
        }
        let msg = String::from_utf8_lossy(&status.stderr);
        if !msg.trim().is_empty() {
            log_line(&format!("save: ffmpeg: {}", msg.trim().lines().take(5).collect::<Vec<_>>().join(" | ")));
        }
        let mut ok = status.status.success();
        // An audio track with NO packets in these segments has no sample rate, and the mp4 can't be written
        // at all ("sample rate not set", seen in a self-test on 2 Nov). Put a silent track in its place so the
        // clip still saves with all its tracks, and log which track was empty.
        if !ok && msg.contains("sample rate not set") {
            ok = self.join_with_silence(&list, segs.len(), out).unwrap_or(false);
        }
        // 24 Nov 2026: the list's newer lines ("option ..." for ffmpeg 5+,
        // exact "duration" joins) are what keep 120/144 fps clips from freezing at joins - but an ffmpeg that chokes on
        // them must never cost the clip. Still failing = once more with only "file" lines (how every save worked before
        // 2.0.6) and nothing mixed in: a clip that may stutter at a join beats no clip.
        let plain = concat_list_plain(&paths);
        if !ok && plain != body && fs::write(&list, &plain).is_ok() {
            let st = run(&[], &[]).map_err(err)?;
            let m2 = String::from_utf8_lossy(&st.stderr).to_string();
            ok = st.status.success();
            if !ok && m2.contains("sample rate not set") {
                ok = self.join_with_silence(&list, segs.len(), out).unwrap_or(false);
            }
            log_line(&format!("save: failed with the exact joins - plain list {} ({})", if ok { "worked" } else { "failed too" },
                m2.trim().lines().next().unwrap_or("no error text")));
        }
        let _ = fs::remove_file(&list);
        Ok(ok)
    }

    fn join_with_silence(&self, list: &PathBuf, n_segs: usize, out: &PathBuf) -> Result<bool, String> {
        let probe = hidden("ffprobe")
            .args(["-v", "error", "-f", "concat", "-safe", "0", "-i"]).arg(list)
            .args(["-select_streams", "a", "-count_packets", "-show_entries", "stream=nb_read_packets", "-of", "csv=p=0"])
            .output().map_err(err)?;
        let counts: Vec<u64> = String::from_utf8_lossy(&probe.stdout).lines()
            .map(|l| l.trim().parse().unwrap_or(0)).collect();
        if counts.is_empty() || !counts.iter().any(|&c| c == 0) {
            return Ok(false);
        }
        let names = ["mix", "desktop", "mic", "game", "Discord", "browsers", "music"];
        let empty: Vec<String> = counts.iter().enumerate().filter(|(_, c)| **c == 0)
            .map(|(i, _)| names.get(i).map(|n| n.to_string()).unwrap_or_else(|| format!("#{i}"))).collect();
        log_line(&format!("save: audio track(s) {} had no sound data at all - saved with silence there", empty.join(", ")));
        let secs = (n_segs as u32 * SEG + 4).to_string();
        let mut cmd = ffmpeg_save();
        cmd.args(["-hide_banner", "-loglevel", "error", "-y", "-f", "concat", "-safe", "0", "-i"]).arg(list)
            .args(["-f", "lavfi", "-t", &secs, "-i", "anullsrc=r=48000:cl=stereo", "-map", "0:v"]);
        for (i, &c) in counts.iter().enumerate() {
            if c == 0 { cmd.args(["-map", "1:a"]); } else { cmd.args(["-map".to_string(), format!("0:a:{i}")]); }
        }
        // raw buffer audio -> AAC (see join); the silent stand-in tracks small
        cmd.args(["-c:v", "copy", "-c:a", "aac", "-b:a", "160k", "-ac", "2"]);
        for (i, &c) in counts.iter().enumerate() {
            if c == 0 { cmd.args([format!("-b:a:{i}"), "32k".into()]); }
        }
        cmd.args(["-shortest", "-movflags", "+faststart"])
            .args(if self.hevc_tag() { &["-tag:v", "hvc1"][..] } else { &[][..] })
            .args(["-f", "mp4"]).arg(out)
            .stdout(Stdio::null()).stderr(Stdio::piped());
        let o = cmd.output().map_err(err)?;
        let m = String::from_utf8_lossy(&o.stderr);
        if !m.trim().is_empty() {
            log_line(&format!("save: ffmpeg (with silence): {}", m.trim().lines().take(3).collect::<Vec<_>>().join(" | ")));
        }
        Ok(o.status.success())
    }
}

#[cfg(test)]
mod pieces_tests {
    use super::pieces_for;

    /// piece end times, oldest first, `step` seconds apart
    fn ends(n: usize, step: f64) -> Vec<f64> {
        (0..n).map(|i| 1000.0 + i as f64 * step).collect()
    }

    #[test]
    fn a_normal_pace_takes_what_it_always_took() {
        // 300 s key: seconds / 2 + 1 = 151 pieces, as before
        assert_eq!(pieces_for(&ends(400, 2.0), 300).0, 151);
        assert_eq!(pieces_for(&ends(400, 2.0), 30).0, 16);
    }

    #[test]
    fn a_slow_feed_takes_fewer_longer_pieces() {
        // ~47 frames a second at 60 fps: 2.55 s pieces; 151 of them made a 382 s clip
        let (n, covered) = pieces_for(&ends(400, 2.55), 300);
        assert_eq!(n, 119);
        assert!((300.0..310.0).contains(&covered), "{covered}");
    }

    #[test]
    fn a_sleep_counts_as_one_piece() {
        // an hour asleep between two pieces: still about 300 s of pieces, and the jump is left for the clock check
        let mut e = ends(300, 2.0);
        for x in e.iter_mut().skip(250) {
            *x += 3600.0;
        }
        let (n, covered) = pieces_for(&e, 300);
        assert_eq!(n, 151);
        assert!(covered < 310.0, "{covered}");
    }

    #[test]
    fn a_short_buffer_gives_all_it_has() {
        assert_eq!(pieces_for(&ends(20, 2.0), 300), (20, 40.0));
        assert_eq!(pieces_for(&[], 300), (0, 0.0));
    }
}

#[cfg(test)]
mod progress_tests {
    use super::*;

    #[test]
    fn progress_lines_are_read_in_seconds() {
        assert_eq!(progress_secs("out_time_us=62500000"), Some(62.5));
        assert_eq!(progress_secs("out_time_ms=1000000"), Some(1.0));
        assert_eq!(progress_secs("out_time=00:01:02.500000"), None);
        assert_eq!(progress_secs("out_time_us=N/A"), None);
        assert_eq!(progress_secs("progress=continue"), None);
    }

    #[test]
    fn real_ffmpeg_reports_its_progress_while_it_works() {
        let ff = std::env::var("ECHO_TEST_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
        if Command::new(&ff).arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| !s.success()).unwrap_or(true) {
            eprintln!("no ffmpeg here - skipped");
            return;
        }
        let out = std::env::temp_dir().join(format!("echo-progress-{}.mp4", std::process::id()));
        let mut c = Command::new(&ff);
        c.args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=s=160x120:r=30:d=6", "-f", "lavfi", "-i",
            "sine=f=440:d=6:r=48000", "-c:v", "libx264", "-c:a", "aac", "-f", "mp4"]).arg(&out);
        let seen = std::sync::Mutex::new(vec![]);
        let r = run_reporting(c, Some(&|t| seen.lock().unwrap().push(t))).unwrap();
        let _ = fs::remove_file(&out);
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        let v = seen.into_inner().unwrap();
        assert!(!v.is_empty(), "no progress lines");
        assert!(v.windows(2).all(|w| w[1] >= w[0]), "goes forward: {v:?}");
        assert!((v.last().copied().unwrap_or(0.0) - 6.0).abs() < 0.5, "ends at the file's length: {v:?}");
    }

    #[test]
    fn only_long_files_skip_the_second_write() {
        assert!(faststart(30)); // a 1 min clip
        assert!(faststart(300)); // 10 min
        assert!(!faststart(301));
        assert!(!faststart(1800)); // an hour
    }
}

#[cfg(test)]
mod save_list_tests {
    use super::*;

    /// 24 Nov 2026 ("ensure it works no matter what"): a save that fails with the exact-joins list is tried again with
    /// the plain one. Real ffmpeg (skipped without one): three 2 s buffer-like segments (H.264 + s302m audio in TS)
    /// saved with the full list, the plain list, and a list with a broken line - the plain list must always save.
    #[test]
    fn plain_list_saves_when_the_exact_one_cannot() {
        let ff = std::env::var("ECHO_TEST_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
        if Command::new(&ff).arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| !s.success()).unwrap_or(true) {
            eprintln!("no ffmpeg here - skipped");
            return;
        }
        let dir = std::env::temp_dir().join(format!("echo-save-list-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let mut segs = vec![];
        for i in 0..3 {
            let p = dir.join(format!("seg_{i}.ts"));
            let ok = Command::new(&ff)
                .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=s=320x240:r=120:d=2",
                    "-f", "lavfi", "-i", "sine=f=440:d=2:r=48000", "-c:v", "libx264", "-g", "240", "-c:a", "s302m", "-strict", "-2", "-ac", "2",
                    "-output_ts_offset", &format!("{}", i * 2), "-f", "mpegts"])
                .arg(&p).output();
            let ok = match &ok { Ok(o) if o.status.success() => true, Ok(o) => { eprintln!("{}", String::from_utf8_lossy(&o.stderr)); false } Err(e) => { eprintln!("{e}"); false } };
            if !ok {
                eprintln!("this ffmpeg can't make test segments - skipped");
                return;
            }
            segs.push(p);
        }
        let save = |list: &str, name: &str| {
            let l = dir.join(format!("{name}.txt"));
            fs::write(&l, list).unwrap();
            let out = dir.join(format!("{name}.mp4"));
            let st = Command::new(&ff).args(["-hide_banner", "-loglevel", "error", "-y", "-f", "concat", "-safe", "0", "-i"]).arg(&l)
                .args(["-map", "0:v", "-map", "0:a", "-c:v", "copy", "-c:a", "aac", "-b:a", "160k", "-ac", "2", "-f", "mp4"]).arg(&out)
                .output().unwrap();
            (st.status.success() && fs::metadata(&out).map(|m| m.len() > 1000).unwrap_or(false), String::from_utf8_lossy(&st.stderr).to_string())
        };
        let plain = concat_list_plain(&segs);
        assert!(plain.lines().all(|l| l.starts_with("file '")), "{plain}");
        assert!(save(&plain, "plain").0, "the plain list must save with any ffmpeg");
        let full = concat_list(&segs);
        let (ok_full, e_full) = save(&full, "full");
        eprintln!("exact list: {} {}", if ok_full { "saved" } else { "FAILED" }, e_full.trim());
        // a line this ffmpeg can't take: the first try may fail, the plain list is what join() then uses
        let broken = full.replacen("file '", "option no_such_option_here 1\nfile '", 1).replace("duration ", "duraton ");
        let (ok_broken, e_broken) = save(&broken, "broken");
        eprintln!("broken list: {} {}", if ok_broken { "saved anyway" } else { "failed (plain list takes over)" }, e_broken.trim().lines().next().unwrap_or(""));
        let _ = fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod join_step_tests {
    use super::*;

    #[test]
    fn the_look_grows_only_when_picture_and_sound_start_apart() {
        assert_eq!(first_look(9000, (9000, 300_000), 250_000), LOOK); // together: the fast one
        assert_eq!(first_look(9000, (9060, 300_000), 250_000), LOOK); // under 1 ms
        assert_eq!(first_look(9000, (u64::MAX, 0), 250_000), LOOK); // no sound at all
        assert_eq!(first_look(9000, (6600, 300_000), 250_000), 300_000 + LOOK); // sound first, far into the file
        assert_eq!(first_look(9000, (9960, 157_000), 304_000), 304_000 + LOOK); // a big first picture
    }

    /// Real ffmpeg (skipped without one): 20 s cut into 2 s pieces the way the recorder does, joined with concat_list.
    /// Every frame has to come one step after the one before, with the picture handed over `ahead` frames early and on time.
    #[test]
    fn frames_stay_even_over_the_joins() {
        let ff = std::env::var("ECHO_TEST_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
        let run = |args: &str, last: &std::path::Path| Command::new(&ff).args(args.split(' ')).arg(last).output().map(|o| o.status.success()).unwrap_or(false);
        for (fps, rate, ahead) in [(30, "6M", 3), (60, "30M", 0)] {
            let dir = std::env::temp_dir().join(format!("echo-joins-{}-{fps}", std::process::id()));
            let _ = fs::create_dir_all(&dir);
            let made = run(&format!("-hide_banner -loglevel error -y -f lavfi -i testsrc2=s=1280x720:r={fps},noise=alls=20:allf=t \
                -f lavfi -i sine=f=440:r=48000 -t 20 -map 0:v -map 1:a -map 1:a -map 1:a -map 1:a -map 1:a -map 1:a -map 1:a \
                -c:v libx264 -preset ultrafast -threads 2 -b:v {rate} -maxrate {rate} -bufsize 2M -bf 0 -g {} \
                -bsf:v setts=dts=DTS-{ahead}/({fps}*TB) -af asetnsamples=4096 -c:a s302m -strict -2 -ac 2 \
                -f segment -segment_time 2 -reset_timestamps 1 -segment_format mpegts", fps * 2), &dir.join("seg_%04d.ts"));
            let segs: Vec<_> = (1..9).map(|i| dir.join(format!("seg_{i:04}.ts"))).filter(|p| p.exists()).collect();
            if !made || segs.len() < 8 {
                eprintln!("no ffmpeg here that can make the pieces - skipped");
                let _ = fs::remove_dir_all(&dir);
                return;
            }
            let (list, out) = (dir.join("list.txt"), dir.join("out.mp4"));
            fs::write(&list, concat_list(&segs)).unwrap();
            let ok = Command::new(&ff).args(["-hide_banner", "-loglevel", "error", "-y", "-f", "concat", "-safe", "0", "-i"]).arg(&list)
                .args(["-map", "0", "-c:v", "copy", "-c:a", "aac"]).arg(&out).output().unwrap();
            assert!(ok.status.success(), "{}", String::from_utf8_lossy(&ok.stderr));
            let steps = crate::framesteps::clip_timing(Command::new(&ff), &out, 30).unwrap();
            let _ = fs::remove_dir_all(&dir);
            assert!(steps.contains(" 0 long steps, 0 short"), "{fps} fps, {ahead} ahead: {steps}");
        }
    }
}
