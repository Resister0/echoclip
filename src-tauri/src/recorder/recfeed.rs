//! The Record (long recording) while it runs, and saving it. Each finished buffer piece's video is copied aside and its
//! sound goes into ONE AAC encoder that runs for the whole Record, so stopping only joins (no hour of raw sound to read
//! and encode again). Everything is on disk as it goes, so a Record cut off by a crash or a power cut is saved at the
//! next start (`recover_records`). AV1 pieces (Matroska) and anything this path can't read are copied raw as before.
//! A child module of recorder.rs: the same `impl Recorder`.

use super::*;

/// sample rate of every sound track in the buffer
pub(super) const RATE: u32 = 48_000;
/// ffmpeg's AAC encoder starts every stream with 1024 samples of priming. The sound file is fragmented MP4, and the
/// final join reads it with a plain -c copy, which doesn't carry that delay along: without this shift every Record's
/// sound came 21.3 ms late (measured 7 Dec 2026, real ffmpeg 8.1).
const AAC_PRIMING: u32 = 1024;
/// a piece with more sound tracks than the first ones within this many pieces restarts the sound (see `Feed::take`)
pub(super) const EARLY: u32 = 6;
/// what a Record leaves free on its drive (bytes)
const SPARE: u64 = 300_000_000;
pub(super) const SOUND: &str = "audio.m4a";
pub(super) const LENS: &str = "lens.txt";
pub(super) const ENDS: &str = "ends.txt";
pub(super) const MARKS: &str = "marks.txt";
pub(super) const INFO: &str = "info.txt";
/// in a Record's folder: its whole pieces aren't in the saved file, so `clear` leaves them. Holds their INFO and ENDS
pub(super) const KEEP: &str = "keep.txt";

/// Timing of one MPEG-TS buffer piece, read straight from its PES headers (no ffprobe).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PieceTiming {
    /// first video PTS (90 kHz)
    pub vmin: u64,
    /// video length incl. its last frame, seconds
    pub vlen: f64,
    /// first PTS of the first sound track (lowest PID), None = no sound
    pub a0: Option<u64>,
    /// how many sound tracks the piece has
    pub tracks: usize,
}

pub(super) fn piece_timing(d: &[u8]) -> Option<PieceTiming> {
    if d.first() != Some(&0x47) {
        return None;
    }
    let pts_of = |p: &[u8]| -> u64 {
        (((p[0] as u64 >> 1) & 7) << 30) | ((p[1] as u64) << 22) | (((p[2] as u64) >> 1) << 15) | ((p[3] as u64) << 7) | ((p[4] as u64) >> 1)
    };
    let mut vpts: Vec<u64> = Vec::new();
    let mut audio: std::collections::BTreeMap<u16, u64> = Default::default();
    let mut i = 0;
    while i + 188 <= d.len() {
        let pk = &d[i..i + 188];
        i += 188;
        if pk[0] != 0x47 || pk[1] & 0x40 == 0 {
            continue;
        }
        let pid = (((pk[1] & 0x1f) as u16) << 8) | pk[2] as u16;
        let afc = (pk[3] >> 4) & 3;
        if afc & 1 == 0 {
            continue;
        }
        let mut o = 4;
        if afc & 2 != 0 {
            o += 1 + pk[4] as usize;
        }
        if o + 14 > 188 {
            continue;
        }
        let p = &pk[o..];
        if p[0] != 0 || p[1] != 0 || p[2] != 1 || p[7] & 0x80 == 0 {
            continue;
        }
        let (sid, pts) = (p[3], pts_of(&p[9..14]));
        if (0xE0..=0xEF).contains(&sid) {
            vpts.push(pts);
        } else if sid == 0xBD || (0xC0..=0xDF).contains(&sid) {
            // s302m is private stream 1 (0xBD); 0xC0.. = other sound
            let e = audio.entry(pid).or_insert(pts);
            *e = (*e).min(pts);
        }
    }
    if vpts.len() < 2 {
        return None;
    }
    vpts.sort_unstable();
    let mut deltas: Vec<u64> = vpts.windows(2).map(|w| w[1] - w[0]).filter(|&x| x > 0).collect();
    if deltas.is_empty() {
        return None;
    }
    deltas.sort_unstable();
    let frame = deltas[deltas.len() / 2];
    let (vmin, vmax) = (vpts[0], vpts[vpts.len() - 1]);
    Some(PieceTiming { vmin, vlen: (vmax - vmin + frame) as f64 / 90000.0, a0: audio.values().next().copied(), tracks: audio.len() })
}

/// Where a piece's sound goes: `target` = the sample (counted from the Record's first picture) its first sound sample
/// belongs at, `written` = samples already sent. Returns (silent samples to send first, samples to drop from the front
/// of the piece). Gaps get silence and overlaps are cut, so the sound never drifts from the picture however long the
/// Record runs - the pieces' sound doesn't end exactly where their video does (a few ms either way).
pub(super) fn place(target: i64, written: i64) -> (u64, u64) {
    if target >= written {
        ((target - written) as u64, 0)
    } else {
        (0, (written - target) as u64)
    }
}

/// `pcm` (interleaved s16, `have` stereo tracks) as `want` stereo tracks: missing tracks silent, extra ones left out
pub(super) fn widen(pcm: &[u8], have: usize, want: usize) -> Vec<u8> {
    if have == want || have == 0 {
        return pcm.to_vec();
    }
    let (fi, fo) = (have * 4, want * 4);
    let frames = pcm.len() / fi;
    let keep = have.min(want) * 4;
    let mut out = vec![0u8; frames * fo];
    for f in 0..frames {
        out[f * fo..f * fo + keep].copy_from_slice(&pcm[f * fi..f * fi + keep]);
    }
    out
}

/// ffmpeg's filter that puts a piece's `tracks` stereo sounds next to each other in [m]
pub(super) fn all_in_one(tracks: usize) -> String {
    let fmt: Vec<String> = (0..tracks).map(|i| format!("[0:a:{i}]aformat=sample_fmts=s16:sample_rates={RATE}:channel_layouts=stereo[f{i}]")).collect();
    let ins: String = (0..tracks).map(|i| format!("[f{i}]")).collect();
    if tracks == 1 { format!("{};[f0]anull[m]", fmt[0]) } else { format!("{};{ins}amerge=inputs={tracks}[m]", fmt.join(";")) }
}

/// the long-running AAC encoder: raw sound in on stdin, every track out into the fragmented MP4 `SOUND`, or into a pipe (liverec.rs)
pub(super) struct Encoder {
    child: Child,
    stdin: Option<ChildStdin>,
    errs: Option<std::thread::JoinHandle<String>>,
}

impl Encoder {
    /// `dir` = the Record's folder for `SOUND`, None = the pipe that `output` gives
    pub fn start(dir: Option<&Path>, tracks: usize) -> Result<Encoder, String> {
        let split: String = if tracks == 1 {
            "[0:a]anull[o0]".into()
        } else {
            let outs: String = (0..tracks).map(|i| format!("[s{i}]")).collect();
            let pans: Vec<String> = (0..tracks).map(|i| format!("[s{i}]pan=stereo|c0=c{}|c1=c{}[o{i}]", 2 * i, 2 * i + 1)).collect();
            format!("[0:a]asplit={tracks}{outs};{}", pans.join(";"))
        };
        let mut c = super::save::ffmpeg_save();
        c.args(["-hide_banner", "-loglevel", "error", "-y", "-f", "s16le", "-ar", &RATE.to_string(), "-ac", &(tracks * 2).to_string(), "-i", "pipe:0",
            "-filter_complex", &split]);
        for i in 0..tracks {
            c.args(["-map".to_string(), format!("[o{i}]")]);
        }
        // fragmented: readable up to the last finished fragment if Echo or the PC stops mid-Record
        c.args(["-c:a", "aac", "-b:a", "160k", "-f", "mp4", "-movflags", "+frag_keyframe+empty_moov+default_base_moof", "-frag_duration", "2000000"])
            .stdin(Stdio::piped()).stderr(Stdio::piped());
        match dir {
            Some(d) => c.arg(d.join(SOUND)).stdout(Stdio::null()),
            None => c.args(["-flush_packets", "1", "pipe:1"]).stdout(Stdio::piped()),
        };
        let mut child = c.spawn().map_err(err)?;
        let stdin = child.stdin.take();
        let errs = child.stderr.take().map(|mut e| std::thread::spawn(move || {
            let mut b = String::new();
            let _ = std::io::Read::read_to_string(&mut e, &mut b);
            b
        }));
        Ok(Encoder { child, stdin, errs })
    }

    pub fn output(&mut self) -> Option<std::process::ChildStdout> {
        self.child.stdout.take()
    }

    /// for a thread that writes to it; it ends when that is dropped
    pub fn input(&mut self) -> Option<ChildStdin> {
        self.stdin.take()
    }

    pub fn write(&mut self, b: &[u8]) -> bool {
        self.stdin.as_mut().is_some_and(|s| s.write_all(b).is_ok())
    }

    /// `bytes` of silence
    pub fn silence(&mut self, mut bytes: usize) -> bool {
        let z = [0u8; 65536];
        while bytes > 0 {
            let k = bytes.min(z.len());
            if !self.write(&z[..k]) {
                return false;
            }
            bytes -= k;
        }
        true
    }

    #[cfg(all(test, unix))]
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// it hangs
    pub fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// closes its input and waits for it to finish the file; the error text if it failed
    pub fn finish(mut self) -> Result<(), String> {
        drop(self.stdin.take());
        let st = self.child.wait().map_err(err)?;
        let e = self.errs.take().and_then(|h| h.join().ok()).unwrap_or_default();
        if st.success() { Ok(()) } else { Err(e.trim().lines().next().unwrap_or("the sound encoder failed").to_string()) }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        if self.stdin.is_some() {
            drop(self.stdin.take());
            let _ = self.child.wait();
        }
    }
}

/// adds a line to one of a Record's lists
pub(super) fn append(dir: &Path, file: &str, line: &str) {
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(dir.join(file)) {
        let _ = f.write_all(line.as_bytes());
    }
}

/// see `Feed::room`; `full` = it had none at the last look
pub(super) fn room(dir: &Path, piece: &Path, full: &mut bool) -> bool {
    let need = fs::metadata(piece).map_or(0, |m| m.len()) * 2 + SPARE;
    let ok = super::free_space(dir).is_none_or(|free| free > need);
    if ok == *full {
        *full = !ok;
        log_line(if ok { "session: there is room again, the Record goes on" } else { "session: the drive is full, the Record waits for room" });
    }
    ok
}

/// One Record's folder while it runs: `v/` the pieces' video, `audio.m4a` all their sound, `raw/` whole pieces once
/// this path can't be used (AV1, a piece it can't read, the encoder stopped) - then every later piece goes there too.
pub(super) struct Feed {
    dir: PathBuf,
    enc: Option<Encoder>,
    tracks: usize,
    written: i64,
    /// seconds of video taken so far (where the next piece's first picture goes)
    vpos: f64,
    n: u32,
    raw: bool,
    said: bool,
    empty: u32,
    /// the drive had no room at the last look
    full: bool,
}

impl Feed {
    pub fn new(dir: PathBuf) -> Feed {
        Feed { dir, enc: None, tracks: 0, written: 0, vpos: 0.0, n: 0, raw: false, said: false, empty: 0, full: false }
    }

    fn append(&self, file: &str, line: &str) {
        append(&self.dir, file, line);
    }

    /// it goes on after `n` whole pieces that are in raw/ already
    pub fn whole_from(&mut self, n: u32) {
        self.n = n;
        self.to_raw("the pieces so far are whole");
    }

    /// back to an empty start (the first pieces had fewer sound tracks than a later one)
    fn restart(&mut self) {
        if let Some(e) = self.enc.take() {
            let _ = e.finish();
        }
        let _ = fs::remove_dir_all(self.dir.join("v"));
        let _ = fs::remove_file(self.dir.join(SOUND));
        let _ = fs::remove_file(self.dir.join(LENS));
        let _ = fs::remove_file(self.dir.join(ENDS));
        self.tracks = 0;
        self.written = 0;
        self.vpos = 0.0;
        self.n = 0; // a piece's number is its line in ENDS
    }

    pub(super) fn to_raw(&mut self, why: &str) {
        if !self.raw {
            log_line(&format!("session: whole pieces from piece {} on ({why})", self.n));
            self.raw = true;
            if let Some(e) = self.enc.take() {
                if let Err(e) = e.finish() {
                    log_line(&format!("session: sound encoder: {e}"));
                }
            }
        }
    }

    /// Room for this piece? On a full drive it was dropped and counted as taken, and the rest of the Record switched to whole pieces,
    /// which are bigger. The recorder's own buffer may be on the same drive, so some space stays free for it.
    pub fn room(&mut self, piece: &Path) -> bool {
        room(&self.dir, piece, &mut self.full)
    }

    /// Takes one finished buffer piece. `end` = when it was finished (unix seconds), `av1_len` = its listed video
    /// length (AV1 pieces). Returns false if nothing of it could be kept.
    pub fn take(&mut self, piece: &Path, end: f64, av1_len: Option<f64>) -> bool {
        // 23 Dec 2026: one empty piece switched the rest of a Record to whole pieces, and was then the reason they
        // couldn't be joined. Nothing in it can be used, so only its own 2 seconds are left out.
        if !brokenpiece::usable(piece, &mut { brokenpiece::PATIENCE }) {
            self.empty += 1;
            if self.empty <= 5 {
                log_line(&format!("session: a piece after piece {} has nothing in it - left out", self.n));
            }
            self.append(ENDS, &format!("{}{end:.3}\n", recjoin::LEFT));
            return false;
        }
        let ok = if self.raw { false } else { self.encode(piece) };
        let ok = ok || {
            if !self.raw {
                self.to_raw("a piece this path can't read");
            }
            let raw = self.dir.join("raw");
            let _ = fs::create_dir_all(&raw);
            let name = format!("{:06}.ts", self.n);
            let copied = fs::copy(piece, raw.join(&name)).is_ok();
            if !copied {
                let _ = fs::remove_file(raw.join(&name)); // half a copy
            }
            if let (true, Some(len)) = (copied, av1_len) {
                if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(raw.join(save::PIECE_LIST)) {
                    let _ = f.write_all(format!("{name},0,{len:.6}\n").as_bytes());
                }
            }
            copied
        };
        if ok {
            self.n += 1;
            self.append(ENDS, &format!("{end:.3}\n"));
        }
        ok
    }

    /// the piece's video into v/, its sound into the encoder; false = use the raw copy
    fn encode(&mut self, piece: &Path) -> bool {
        let Ok(data) = brokenpiece::read(piece) else { return false };
        let Some(t) = piece_timing(&data) else { return false };
        drop(data);
        if t.tracks > self.tracks && self.tracks > 0 {
            if self.n < EARLY {
                // 29 Nov 2026: a Record with no sound at all - the first pieces after a recorder (re)start can have
                // fewer sound tracks; those few seconds are left out rather than the tracks
                log_line(&format!("session: the first {} piece(s) had {} sound track(s), now {} - started again without them", self.n, self.tracks, t.tracks));
                self.restart();
            }
        }
        let vdir = self.dir.join("v");
        let _ = fs::create_dir_all(&vdir);
        let name = format!("{:06}.ts", self.n);
        let mut c = super::save::ffmpeg_save();
        c.args(["-hide_banner", "-loglevel", "error", "-y", "-analyzeduration", "0", "-probesize", "65536", "-i"]).arg(piece)
            .args(["-map", "0:v", "-c:v", "copy", "-f", "mpegts"]).arg(vdir.join(&name));
        if t.tracks > 0 {
            c.args(["-filter_complex", &all_in_one(t.tracks), "-map", "[m]", "-f", "s16le", "pipe:1"]);
        }
        let out = match c.stdout(Stdio::piped()).stderr(Stdio::piped()).output() {
            Ok(o) if o.status.success() => o,
            Ok(o) => {
                log_line(&format!("session: piece {name}: {}", String::from_utf8_lossy(&o.stderr).trim().lines().next().unwrap_or("ffmpeg failed")));
                let _ = fs::remove_file(vdir.join(&name));
                return false;
            }
            Err(e) => {
                log_line(&format!("session: piece {name}: {e}"));
                return false;
            }
        };
        if self.tracks == 0 {
            self.tracks = t.tracks.max(1);
        }
        if self.enc.is_none() {
            match Encoder::start(Some(&self.dir), self.tracks) {
                Ok(e) => self.enc = Some(e),
                Err(e) => {
                    log_line(&format!("session: the sound encoder didn't start: {e}"));
                    let _ = fs::remove_file(vdir.join(&name));
                    return false;
                }
            }
        }
        // the piece's sound placed against its first picture (see `place`)
        let frame = self.tracks * 4;
        let pcm = if t.tracks == 0 { vec![] } else { widen(&out.stdout, t.tracks, self.tracks) };
        if t.tracks == 0 && !self.said {
            self.said = true;
            log_line(&format!("session: piece {name} has no sound - silence there"));
        }
        let lead = t.a0.map_or(0.0, |a| (a as f64 - t.vmin as f64) / 90000.0);
        let target = ((self.vpos + lead) * RATE as f64).round() as i64;
        let (pad, cut) = place(target, self.written);
        let Some(enc) = self.enc.as_mut() else { return false };
        let from = (cut as usize * frame).min(pcm.len());
        if !(enc.silence(pad as usize * frame) && enc.write(&pcm[from..])) {
            let _ = fs::remove_file(vdir.join(&name));
            self.to_raw("the sound encoder stopped"); // English for everybody
            return false;
        }
        self.written += pad as i64 + ((pcm.len() - from) / frame) as i64;
        // a piece without sound still moves the sound on by its length
        if t.tracks == 0 {
            let end = ((self.vpos + t.vlen) * RATE as f64).round() as i64;
            if end > self.written {
                let n = (end - self.written) as usize * frame;
                if !enc.write(&vec![0u8; n]) {
                    self.to_raw("the sound encoder stopped"); // English for everybody
                }
                self.written = end;
            }
        }
        self.vpos += t.vlen;
        self.append(LENS, &format!("{name},{:.6}\n", t.vlen));
        true
    }

    /// the encoder finishes its file (Stop)
    pub fn close(mut self) {
        if let Some(e) = self.enc.take() {
            if let Err(e) = e.finish() {
                log_line(&format!("session: sound encoder: {e}"));
            }
        }
    }
}

/// the .ts files right in `dir`, in no order
pub(super) fn pieces_in(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "ts")).collect()).unwrap_or_default()
}

/// The .ts files in `sub` that belong to the Record in `dir`: after a split the last ones of the part before can still lie there, in another
/// size or format (liverec.rs `split_here`)
pub(super) fn own_pieces(dir: &Path, sub: &Path) -> Vec<PathBuf> {
    let first = liverec::first_of(dir);
    pieces_in(sub).into_iter().filter(|p| first == 0 || p.file_stem().and_then(|n| n.to_str()?.parse::<u32>().ok()).is_none_or(|n| n >= first)).collect()
}

/// Somebody else holds the file open, or the drive dropped out: that says nothing about what's in it, so the folder has to stay
fn not_now(p: &Path, e: &std::io::Error) -> String {
    format!("{} can't be read right now ({e})", p.file_name().unwrap_or_default().to_string_lossy()) // English for everybody
}

pub(super) type Pieces = (Vec<(PathBuf, f64)>, Vec<PathBuf>);

/// What's in a Record's folder: (video pieces with their lengths, whole pieces). An error = a piece can't be read right now: without it
/// the Record would be saved with a hole, and the piece deleted with the folder.
pub(super) fn contents(dir: &Path) -> Result<Pieces, String> {
    let mut v: Vec<(PathBuf, f64)> = fs::read_to_string(dir.join(LENS)).unwrap_or_default().lines().filter_map(|l| {
        let (n, len) = l.trim().split_once(',')?;
        let p = dir.join("v").join(n);
        (p.is_file()).then_some((p, len.parse().ok()?))
    }).collect();
    // A power cut can take the end of that list, or all of it, while the pieces are there. They were left out then, and a Record without
    // one line in its list counted as empty: its folder was deleted (23 Dec 2026). A piece that isn't listed is measured itself. Not
    // without the sound's file: `only_the_rest` took it and the list away, and pieces it couldn't remove are saved already.
    if dir.join(SOUND).exists() {
        let listed: std::collections::HashSet<PathBuf> = v.iter().map(|x| x.0.clone()).collect();
        let mut found: Vec<(PathBuf, Option<f64>)> = v.into_iter().map(|(p, len)| (p, Some(len))).collect();
        for p in pieces_in(&dir.join("v")).into_iter().filter(|p| !listed.contains(p)) {
            let data = fs::read(&p).map_err(|e| not_now(&p, &e))?;
            found.push((p, piece_timing(&data).map(|t| t.vlen)));
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        v = with_lengths(found);
    }
    let mut raw = own_pieces(dir, &dir.join("raw"));
    // a Record from before 2.0.49 kept its whole pieces right in .session
    if raw.is_empty() && v.is_empty() {
        raw = pieces_in(dir);
    }
    raw.sort();
    Ok((v, raw))
}

/// A piece that can't be measured (a power cut) has no picture to show, but the Record's sound goes on through its 2 seconds: the piece
/// before it gets them, or everything after it would be 2 s out of step. In front of all the others it stays in the list, and
/// `join_encoded` starts the sound later for it. At the end it's left out, there the sound was cut off too.
fn with_lengths(found: Vec<(PathBuf, Option<f64>)>) -> Vec<(PathBuf, f64)> {
    let upto = found.iter().rposition(|x| x.1.is_some()).map_or(0, |i| i + 1);
    let mut v: Vec<(PathBuf, f64)> = vec![];
    for (p, len) in found.into_iter().take(upto) {
        if len.is_none() {
            log_line(&format!("session: {} can't be measured", p.file_name().unwrap_or_default().to_string_lossy()));
        }
        match (len, v.last_mut()) {
            (None, Some(before)) => before.1 += SEG as f64,
            _ => v.push((p, len.unwrap_or(SEG as f64))),
        }
    }
    v
}

/// concat list for the video pieces with their exact lengths (their own timing starts with the video)
fn video_list(v: &[(PathBuf, f64)]) -> String {
    let mut s = String::new();
    let options = ffmpeg_major() >= 5;
    for (k, (p, len)) in v.iter().enumerate() {
        s += &format!("file '{}'\n", p.to_string_lossy().replace('\\', "/").replace('\'', "'\\''"));
        if options {
            s += "option analyzeduration 0\noption probesize 65536\noption skip_estimate_duration_from_pts 1\n";
        }
        if k + 1 < v.len() {
            s += &format!("duration {len:.6}\n");
        }
    }
    s
}

/// How the encoded part is joined into the Record's file.
pub(super) struct JoinOpts<'a> {
    pub hevc_tag: bool,
    /// "-metadata:s:a:N" pairs (track names)
    pub names: &'a [String],
    /// sound tracks mixed into the first one (apps on another output device)
    pub mix: &'a [u32],
}

/// The video pieces + the sound file -> `out` (mp4). Only copies, except the first track when `mix` has tracks. A piece
/// ffmpeg can't open (a power cut) shows the picture before it a little longer, so the sound still fits. Returns how many
/// pieces had to go from the start. A file that only can't be read right now is an error: the folder stays for the next try.
pub(super) fn join_encoded(dir: &Path, v: &[(PathBuf, f64)], out: &Path, o: &JoinOpts, progress: Option<&dyn Fn(f64)>) -> Result<usize, String> {
    let (mut v, mut from, mut late) = (v.to_vec(), 0, 0.0);
    loop {
        let msg = match join_encoded_once(dir, &v, late, out, o, progress)? {
            None => return Ok(from),
            Some(msg) => msg,
        };
        let Some(k) = recjoin::stopped_at(&msg, &v) else { return Err(msg.trim().lines().next().unwrap_or("ffmpeg failed to join the recording").to_string()) };
        brokenpiece::piece_starts(&v[k].0).map_err(|e| not_now(&v[k].0, &e))?;
        let (p, len) = v.remove(k);
        log_line(&format!("session: ffmpeg can't open {} - left out", p.file_name().unwrap_or_default().to_string_lossy()));
        if k > 0 {
            v[k - 1].1 += len;
        } else {
            (from, late) = (from + 1, late + len);
        }
    }
}

/// One try; None = joined to the end, else what ffmpeg said. `late` = the sound starts this far in
fn join_encoded_once(dir: &Path, v: &[(PathBuf, f64)], late: f64, out: &Path, o: &JoinOpts, progress: Option<&dyn Fn(f64)>) -> Result<Option<String>, String> {
    let list = dir.join("vlist.txt");
    fs::write(&list, video_list(v)).map_err(err)?;
    let shift = format!("-{:.6}", AAC_PRIMING as f64 / RATE as f64);
    let tracks = probe_tracks(&dir.join(SOUND));
    let run = |mix: &[u32], names: &[String], sound: bool| {
        let mut c = super::save::ffmpeg_save();
        c.args(["-hide_banner", "-loglevel", "error", "-y", "-f", "concat", "-safe", "0", "-i"]).arg(&list);
        if sound {
            c.args(if late > 0.0 { vec!["-ss".to_string(), format!("{late:.6}")] } else { vec![] })
                .args(["-itsoffset", &shift, "-i"]).arg(dir.join(SOUND));
        }
        c.args(["-map", "0:v"]);
        if !sound {
            c.args(["-c", "copy"]);
        } else if mix.is_empty() {
            c.args(["-map", "1:a", "-c", "copy"]);
        } else {
            let ins: String = mix.iter().map(|t| format!("[1:a:{t}]")).collect();
            c.args(["-filter_complex".to_string(), format!("[1:a:0]{ins}amix=inputs={}:normalize=0:duration=first[mix]", mix.len() + 1), "-map".into(), "[mix]".into()]);
            for t in 1..tracks {
                c.args(["-map".to_string(), format!("1:a:{t}")]);
            }
            c.args(["-c", "copy", "-c:a:0", "aac", "-b:a:0", "160k"]);
        }
        c.args(if v.len() as u64 * SEG as u64 <= 600 { &["-movflags", "+faststart"][..] } else { &[][..] })
            .args(if o.hevc_tag { &["-tag:v", "hvc1"][..] } else { &[][..] })
            .args(names)
            .args(["-f", "mp4"]).arg(out);
        super::save::run_reporting(c, progress)
    };
    let mix: Vec<u32> = o.mix.iter().copied().filter(|&t| (t as usize) < tracks).collect();
    let mut st = run(&mix, o.names, true).map_err(super::ffstart::cant_start)?;
    if !mix.is_empty() && !st.status.success() {
        log_line(&format!("session: mixing the other-device app tracks in failed ({}) - saved without", String::from_utf8_lossy(&st.stderr).trim().lines().next().unwrap_or("")));
        st = run(&[], o.names, true).map_err(super::ffstart::cant_start)?;
    }
    if !st.status.success() && tracks == 0 && sound_is_lost(&dir.join(SOUND), &String::from_utf8_lossy(&st.stderr))? {
        log_line("session: the sound file is broken or gone (a power cut?) - the picture is saved without it");
        st = run(&[], &[], false).map_err(super::ffstart::cant_start)?;
    }
    let _ = fs::remove_file(&list);
    let msg = String::from_utf8_lossy(&st.stderr).to_string();
    Ok((!st.status.success() || recjoin::stopped_early(&msg)).then_some(msg))
}

/// Is there no sound to save any more? A power cut can leave its file empty, cut off in its first bytes, or take it away; that stopped
/// every try to save the Record, at every start. The folder goes after the save, so it takes proof (STANDARDS K7): the file is gone, or it
/// can be read and ffmpeg (`msg`) found nothing in it. A virus scanner or a backup program that holds it open, or a drive that dropped
/// out, is an error instead, and the next start tries again. Asked only when ffprobe finds no track in it either.
fn sound_is_lost(sound: &Path, msg: &str) -> Result<bool, String> {
    if msg.contains("Impossible to open") {
        return Ok(false); // ffmpeg stopped at a piece
    }
    match brokenpiece::piece_starts(sound) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(e) => Err(not_now(sound, &e)),
        Ok(_) => Ok(["moov atom not found", "Invalid data found", "matches no streams"].iter().any(|w| msg.contains(w))), // English for everybody
    }
}

fn probe_tracks(f: &Path) -> usize {
    hidden("ffprobe").args(["-v", "error", "-select_streams", "a", "-show_entries", "stream=index", "-of", "csv=p=0"]).arg(f)
        .output().ok().map(|o| String::from_utf8_lossy(&o.stdout).lines().filter(|l| !l.trim().is_empty()).count()).unwrap_or(0)
}

/// what a Record's folder remembers about it, for saving it after a crash
pub(super) fn write_info(dir: &Path, started: u64) {
    let _ = fs::write(dir.join(INFO), format!("{started}\n"));
}

pub(super) fn add_mark(dir: &Path, mark: &Bookmark) {
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(dir.join(MARKS)) {
        let _ = f.write_all(format!("{}\n", mark.to_line()).as_bytes());
    }
}

/// a Record's marks.txt lines: plain numbers (older recordings) or typed JSON marks
fn read_marks(p: &Path) -> Vec<Bookmark> {
    fs::read_to_string(p).unwrap_or_default().lines().filter_map(Bookmark::from_line).collect()
}

/// running Records' folders: never touched by `recover_records`
static LIVE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static RECOVERING: AtomicBool = AtomicBool::new(false);
/// somebody asked while it ran
static ONCE_MORE: AtomicBool = AtomicBool::new(false);

pub(super) fn set_live(dir: &Path, on: bool) {
    second::record(dir, on);
    let mut l = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    l.retain(|d| d != dir);
    if on {
        l.push(dir.to_path_buf());
    }
}

/// A saved Record's folder goes. With pieces in it that aren't in the file (`KEEP`) only the saved part of it does.
pub(super) fn clear(dir: &Path) {
    if !recjoin::only_the_rest(dir) {
        liverec::gone(dir);
    }
}

/// a piece's video is HEVC (None: ffprobe couldn't tell)
pub(super) fn piece_is_hevc(p: &Path) -> Option<bool> {
    let o = hidden("ffprobe").args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=codec_name", "-of", "csv=p=0"]).arg(p).output().ok()?;
    // a .ts piece names it twice (its program, then the stream): "hevc\n\nhevc"
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    let name = out.lines().map(str::trim).find(|l| !l.is_empty())?;
    Some(name == "hevc")
}

impl Recorder {
    /// `finish_record`, and the file under its name. After an error the folder has everything, and there is nothing half done next to the clips
    pub(super) fn finish_to(&self, dir: &Path, out: &Path, progress: &dyn Fn(f64, f64)) -> Result<recjoin::Times, String> {
        let tmp = out.with_extension("saving.tmp");
        liverec::away(&tmp)?;
        let r = self.finish_record(dir, &tmp, progress).and_then(|times| liverec::bring(dir, &tmp, out).map(|_| times));
        match &r {
            Ok(_) => second::record_ready(dir, out),
            Err(_) => { let _ = fs::remove_file(&tmp); }
        }
        r
    }

    /// Joins a Record's folder into `out`: the encoded part, the whole pieces, or both one after the other. Returns when
    /// the pieces in the file were finished, for the bookmarks. An error leaves every piece where it is.
    pub(super) fn finish_record(&self, dir: &Path, out: &Path, progress: &dyn Fn(f64, f64)) -> Result<recjoin::Times, String> {
        if !liverec::put_back(dir) {
            return Err("some of its pieces are in use".into()); // English for everybody
        }
        let _ = fs::remove_file(dir.join(KEEP)); // from a try before this one
        if liverec::is_live(dir) {
            return self.finish_live(dir, out, progress);
        }
        recjoin::drop_parts(dir);
        let r = self.finish_pieces(dir, out, progress);
        recjoin::drop_parts(dir);
        r
    }

    fn finish_pieces(&self, dir: &Path, out: &Path, progress: &dyn Fn(f64, f64)) -> Result<recjoin::Times, String> {
        let (v, mut raw) = contents(dir)?;
        let mut times = recjoin::Times::of(dir, v.first().map(|x| &x.0).or(raw.first()));
        let bad = recjoin::drop_broken(&mut raw, &mut times)?;
        if bad > 0 {
            log_line(&format!("session: left out {bad} piece(s) with nothing in them"));
        }
        if v.is_empty() && raw.is_empty() {
            return Err("nothing was recorded".into());
        }
        if let Some(e) = recjoin::no_room(dir, v.iter().map(|x| &x.0), &raw) {
            return Err(e);
        }
        // AV1 pieces 2.0.53 / 2.0.54 wrote without a readable picture
        av1mend::mend_all(&raw);
        // whole pieces: the first ones may have fewer sound tracks (see the encoded path's restart) - left out
        if v.is_empty() && !raw.is_empty() {
            let sound = |p: &PathBuf| hidden("ffprobe").args(["-v", "error", "-select_streams", "a", "-show_entries", "stream=index", "-of", "csv=p=0"]).arg(p)
                .output().ok().map(|o| String::from_utf8_lossy(&o.stdout).lines().filter(|l| !l.trim().is_empty()).count()).unwrap_or(0);
            let counts: Vec<usize> = raw.iter().take(EARLY as usize).map(sound).collect();
            let most = counts.iter().copied().max().unwrap_or(0);
            if let Some(i) = counts.iter().position(|&c| c == most).filter(|&i| i > 0 && most > 0) {
                log_line(&format!("session: first {i} piece(s) had fewer sound tracks ({counts:?}) - left out"));
                raw.drain(..i).for_each(|p| times.leave_out(&p));
            }
        }
        let total = (v.len() + raw.len()) as f64 * SEG as f64;
        let vtime: f64 = v.iter().map(|(_, l)| l).sum();
        let cfg = self.settings();
        let mix: Vec<u32> = if cfg.app_tracks { off_device_tracks() } else { vec![] };
        let names = self.track_names(&times.ends());
        // the tag from the pieces, not today's settings: a Record recorded in H.264 and saved after a switch to HEVC (a
        // restart cut it off, the codec changed in the middle) got "hvc1" and failed at every start (16 Dec 2026)
        // (the first one can be broken: then the next says it)
        let hevc = v.iter().map(|x| &x.0).chain(&raw).take(3).find_map(|p| piece_is_hevc(p)).unwrap_or_else(|| self.hevc_tag());
        let opts = JoinOpts { hevc_tag: hevc, names: &names, mix: &mix };
        let raw_list: Vec<(SystemTime, PathBuf)> = raw.iter().map(|p| (SystemTime::UNIX_EPOCH, p.clone())).collect();
        let mut halves = recjoin::Halves::new(dir);
        if !v.is_empty() {
            let to = if raw.is_empty() { out.to_path_buf() } else { halves.next() };
            let gone = join_encoded(dir, &v, &to, &opts, Some(&|t| progress(t, total)))?;
            v[..gone].iter().for_each(|(p, _)| times.leave_out(p));
            if raw.is_empty() {
                return Ok(times);
            }
            halves.parts.push(to);
        }
        let first = halves.parts.len();
        let done = std::cell::Cell::new(vtime);
        let all = halves.join(&raw_list, &mut |segs, to| {
            let at = done.get();
            let ok = self.join_tagged(segs, &to.to_path_buf(), Some(&|t| progress(at + t, total)), Some(hevc)).is_ok_and(|j| j == joinwhy::Join::Worked)
                && recjoin::long_enough(to, segs.len());
            if ok {
                done.set(at + segs.len() as f64 * SEG as f64);
            }
            ok
        }, &|| recjoin::has_room(dir, &raw));
        if all && !halves.left.is_empty() {
            log_line(&format!("session: {} piece(s) couldn't be joined and are left out, the rest is in {} part(s)", halves.left.len(), halves.parts.len()));
        }
        // everything in one file, or (with an encoded part) that part now and the rest at the next start
        if all && halves.parts.len() > first && recjoin::join_parts(&halves.parts, out) {
            halves.left.iter().for_each(|&k| times.leave_out(&raw[k]));
            return Ok(times);
        }
        if v.is_empty() {
            return Err("ffmpeg failed to save the recording".into());
        }
        recjoin::set_aside(dir, &raw, &mut times)?;
        if recjoin::join_parts(&halves.parts[..1], out) { Ok(times) } else { Err(err("the drive didn't take the recording")) }
    }

    /// "-metadata:s:a:N handler_name=..." naming every track, with the app tracks' apps heard while the pieces were recorded
    pub(super) fn track_names(&self, ends: &[f64]) -> Vec<String> {
        let span = ends.first().zip(ends.last());
        track_tags(if self.settings().app_tracks { 7 } else { 3 }, |k| match span {
            Some((&a, &b)) if k > 0 => heard_names(k, (a as u64).saturating_sub(SEG as u64), b as u64),
            _ => vec![],
        })
    }

    /// Where a Record's file goes: the game's folder when the settings say so, "<game or Recording> <time> (Echo).mp4".
    pub(super) fn record_path(&self, game: Option<String>, when: chrono::DateTime<chrono::Local>) -> Result<PathBuf, String> {
        let cfg = self.settings();
        let prefix = if cfg.name_by_game { game.clone() } else { None }.unwrap_or_else(|| "Recording".into());
        let dir = match game.map(|g| cfg.game_folder(&g)).filter(|g| !g.is_empty() && cfg.game_folders && cfg.game_rule(g).folder && !RESERVED_DIRS.iter().any(|r| r.eq_ignore_ascii_case(g))) {
            Some(g) => self.clips_dir().join(g.trim_end_matches('.')),
            None => self.clips_dir(),
        };
        fs::create_dir_all(&dir).map_err(err)?;
        let mut out = dir.join(format!("{prefix} {} (Echo).mp4", when.format("%Y-%m-%d %H-%M-%S")));
        let mut k = 2;
        while out.exists() {
            out = dir.join(format!("{prefix} {} ({k}) (Echo).mp4", when.format("%Y-%m-%d %H-%M-%S")));
            k += 1;
        }
        Ok(out)
    }

    /// Records cut off by a crash or a power cut (their folders in `<clips>/.session` are still there): each is saved
    /// as a normal recording, with its bookmarks. Returns the saved files. Runs once at a time; never on a running
    /// Record's folder. 7 Dec 2026: before this, the next Record deleted the folder and the whole recording was gone.
    pub fn recover_records(&self) -> Vec<String> {
        if RECOVERING.swap(true, Ordering::SeqCst) {
            ONCE_MORE.store(true, Ordering::SeqCst); // the folder can be a new one (`save_parts`)
            return vec![];
        }
        // Clips on a USB or network drive: right after signing in it can still be missing, and its Records waited for another start, which
        // went the same way. Anybody else's folder is there at the first look, or the recorder makes it in the next seconds.
        let began = Instant::now();
        while !self.clips_dir().is_dir() && began.elapsed() < Duration::from_secs(600) {
            std::thread::sleep(Duration::from_secs(5));
        }
        let root = self.clips_dir().join(".session");
        let mut dirs: Vec<PathBuf> = [root.clone(), self.clips_dir().join(liverec::HOME)].iter()
            .flat_map(|r| fs::read_dir(r).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect::<Vec<_>>()).unwrap_or_default()).collect();
        dirs.sort();
        // a Record from before 2.0.49: its pieces right in .session
        if fs::read_dir(&root).is_ok_and(|rd| rd.flatten().any(|e| e.path().extension().is_some_and(|x| x == "ts"))) {
            dirs.insert(0, root.clone());
        }
        let (mut saved, mut tools) = (vec![], false);
        for d in dirs.clone() {
            if LIVE.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|l| *l == d) {
                continue;
            }
            if second::left_over(self, &d) {
                continue;
            }
            if !liverec::ready(&d) {
                continue;
            }
            let (v, raw) = match contents(&d) {
                Ok(c) => c,
                Err(e) => {
                    log_line(&format!("session: a cut-off Record waits for the next start: {e}"));
                    continue;
                }
            };
            if v.is_empty() && raw.is_empty() && !liverec::is_live(&d) {
                // a drive that dropped out: a piece that can't be read now isn't an empty one
                if d != root && pieces_in(&d.join("v")).iter().all(|p| brokenpiece::piece_starts(p).is_ok()) {
                    let _ = fs::remove_dir_all(&d);
                }
                continue;
            }
            // 23 Dec 2026: this runs before the recorder's first start, and only that start told Windows where Echo's ffmpeg is. So on
            // every PC without an ffmpeg of its own no cut-off Record was ever saved ("program not found", error reports of two PCs)
            if !std::mem::replace(&mut tools, true) {
                ensure_ffmpeg();
            }
            let started = fs::read_to_string(d.join(INFO)).ok().and_then(|s| s.trim().parse::<i64>().ok())
                .or_else(|| raw.first().or(v.first().map(|x| &x.0)).and_then(|p| modified(p)).map(|t| unix_secs(t) as i64))
                .unwrap_or_else(|| chrono::Local::now().timestamp());
            let when = chrono::DateTime::from_timestamp(started, 0).map(|t| t.with_timezone(&chrono::Local)).unwrap_or_else(chrono::Local::now);
            let out = match self.record_path(None, when) {
                Ok(o) => o,
                Err(e) => {
                    log_line(&format!("session: no folder to save a cut-off Record in ({e}) - kept for the next start"));
                    continue;
                }
            };
            match self.finish_to(&d, &out, &|_, _| {}) {
                Ok(times) => {
                    let out = out.to_string_lossy().to_string();
                    log_line(&format!("session: a Record started at {} was cut off, saved after the restart -> {out}", when.format("%Y-%m-%d %H:%M")));
                    let _ = self.thumb(&out);
                    let marks = times.marks(&read_marks(&d.join(MARKS)));
                    if !marks.is_empty() {
                        self.write_marks(&out, &marks);
                    }
                    saved.push(out);
                    if d == root {
                        for e in fs::read_dir(&root).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect::<Vec<_>>()).unwrap_or_default() {
                            let _ = fs::remove_file(e);
                        }
                    } else {
                        clear(&d);
                    }
                }
                Err(e) if e == "nothing was recorded" && d != root => clear(&d),
                Err(e) => {
                    // kept for the next start: a full disk may be the reason
                    log_line(&format!("session: a Record started at {} was cut off and couldn't be saved yet: {e}", when.format("%Y-%m-%d %H:%M")));
                }
            }
        }
        // one of them became two just now
        let part = |p: &PathBuf| p.extension().is_some_and(|x| x.to_string_lossy().parse::<u32>().is_ok()) && !dirs.contains(p);
        if fs::read_dir(self.clips_dir().join(liverec::HOME)).is_ok_and(|rd| rd.flatten().any(|e| part(&e.path()))) {
            ONCE_MORE.store(true, Ordering::SeqCst);
        }
        RECOVERING.store(false, Ordering::SeqCst);
        if ONCE_MORE.swap(false, Ordering::SeqCst) {
            saved.extend(self.recover_records());
        }
        saved
    }
}

#[cfg(test)]
mod tests {
    /// Real ffmpeg (skipped without one): the join's tag comes from what the pieces are, H.264 or HEVC
    #[test]
    fn a_record_join_takes_the_tag_from_its_pieces() {
        let dir = std::env::temp_dir().join(format!("echo-rectag-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        for (enc, want) in [("libx264", false), ("libx265", true)] {
            let p = dir.join(format!("{enc}.ts"));
            let made = std::process::Command::new("ffmpeg").args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=320x240:r=10", "-t", "1", "-c:v", enc]).arg(&p)
                .output().is_ok_and(|o| o.status.success());
            if !made {
                eprintln!("no ffmpeg with {enc} here - skipped");
                continue;
            }
            assert_eq!(super::piece_is_hevc(&p), Some(want), "{enc}");
        }
        assert_eq!(super::piece_is_hevc(&dir.join("gone.ts")), None, "unreadable: the settings decide, as before");
        let _ = fs::remove_dir_all(&dir);
    }

    use super::*;

    #[test]
    fn sound_is_placed_by_its_time_not_by_its_length() {
        assert_eq!(place(96_000, 96_000), (0, 0));
        assert_eq!(place(96_100, 96_000), (100, 0)); // a gap: silence
        assert_eq!(place(95_900, 96_000), (0, 100)); // runs over: cut
        assert_eq!(place(-768, 0), (0, 768)); // the first piece's sound starts before its picture
    }

    #[test]
    fn missing_tracks_are_silent_and_extra_ones_left_out() {
        // two frames of 1 track (L,R as s16) -> 2 tracks
        let one: Vec<u8> = vec![1, 0, 2, 0, 3, 0, 4, 0];
        assert_eq!(widen(&one, 1, 2), vec![1, 0, 2, 0, 0, 0, 0, 0, 3, 0, 4, 0, 0, 0, 0, 0]);
        let two = widen(&one, 1, 2);
        assert_eq!(widen(&two, 2, 1), one);
        assert_eq!(widen(&one, 1, 1), one);
    }

    #[test]
    fn crash_folders_list_their_pieces_in_order() {
        let d = std::env::temp_dir().join(format!("echo-recfeed-list-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("v")).unwrap();
        fs::create_dir_all(d.join("raw")).unwrap();
        for n in ["000000.ts", "000001.ts"] {
            fs::write(d.join("v").join(n), b"x").unwrap();
        }
        fs::write(d.join(LENS), "000000.ts,2.000000\n000001.ts,1.991667\n000002.ts,2.0\n").unwrap();
        fs::write(d.join("raw").join("000003.ts"), b"x").unwrap();
        let (v, raw) = contents(&d).unwrap();
        assert_eq!(v.len(), 2, "a listed piece that isn't on disk is left out");
        assert!((v[1].1 - 1.991667).abs() < 1e-9);
        assert_eq!(raw.len(), 1);
        // the old layout: pieces right in the folder
        let old = d.join("old");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("000000.ts"), b"x").unwrap();
        assert_eq!(contents(&old).unwrap().1.len(), 1);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_piece_without_a_length_keeps_its_place_in_the_sound() {
        let list = |lens: &[Option<f64>]| with_lengths(lens.iter().enumerate().map(|(i, l)| (PathBuf::from(format!("{i:06}.ts")), *l)).collect());
        let got = |lens: &[Option<f64>]| list(lens).into_iter().map(|(p, l)| (p.to_string_lossy()[..6].parse::<usize>().unwrap(), l)).collect::<Vec<_>>();
        let two = SEG as f64;
        assert_eq!(got(&[Some(2.0), Some(1.99), Some(2.0)]), [(0, 2.0), (1, 1.99), (2, 2.0)]);
        assert_eq!(got(&[Some(2.0), None, None, Some(1.99)]), [(0, 2.0 + 2.0 * two), (3, 1.99)]);
        assert_eq!(got(&[None, None, Some(2.0)]), [(0, 2.0 * two), (2, 2.0)], "join_encoded takes the first one out, with its time");
        assert_eq!(got(&[Some(2.0), None]), [(0, 2.0)]);
        assert!(got(&[None, None]).is_empty() && got(&[]).is_empty());
    }

    /// what ffmpeg 8.1 says about each
    #[test]
    fn the_sound_is_given_up_only_when_its_file_is_broken_or_gone() {
        let d = std::env::temp_dir().join(format!("echo-recfeed-sound-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let f = d.join(SOUND);
        assert_eq!(sound_is_lost(&f, "Error opening input: No such file or directory\nError opening input file d/audio.m4a."), Ok(true));
        fs::write(&f, b"").unwrap();
        assert_eq!(sound_is_lost(&f, "[in#1 @ 0x5] moov atom not found\n[in#1 @ 0x5] Error opening input: Invalid data found when processing input"), Ok(true));
        assert_eq!(sound_is_lost(&f, "Stream map '' matches no streams."), Ok(true), "cut off in its first bytes");
        assert_eq!(sound_is_lost(&f, "Error opening input: Permission denied\nError opening input file d/audio.m4a."), Ok(false), "it was held open a moment ago");
        assert_eq!(sound_is_lost(&f, "Impossible to open 'd/v/000001.ts'\nd/vlist.txt: Invalid data found when processing input"), Ok(false), "a piece");
        // a folder in its place opens and can't be read, like a file on a drive with an error
        fs::remove_file(&f).unwrap();
        fs::create_dir_all(&f).unwrap();
        assert!(sound_is_lost(&f, "Invalid data found when processing input").is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn a_piece_that_cant_be_read_right_now_isnt_left_out() {
        use std::os::unix::fs::PermissionsExt as _;
        let d = std::env::temp_dir().join(format!("echo-recfeed-locked-{}", std::process::id()));
        fs::create_dir_all(d.join("v")).unwrap();
        fs::write(d.join(SOUND), b"x").unwrap();
        let p = d.join("v").join("000000.ts");
        fs::write(&p, b"x").unwrap();
        assert!(contents(&d).unwrap().0.is_empty(), "read, and nothing in it");
        fs::set_permissions(&p, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::File::open(&p).is_err() { // root reads everything
            assert!(contents(&d).unwrap_err().contains("000000.ts"));
        }
        let _ = fs::remove_dir_all(&d);
    }

    /// At Echo's start nobody has said yet where its ffmpeg is, and there's no buffer folder: the recovery has to manage alone. Runs in
    /// a second copy of this test program (brokenpiece.rs `in_scratch`), with an ffmpeg only in Echo's own folder.
    #[cfg(unix)]
    #[test]
    fn a_cut_off_record_is_saved_before_the_recorders_first_start() {
        brokenpiece::tests::in_scratch("cutrecord", "recorder::recfeed::tests::recover_inside_scratch");
    }

    #[cfg(unix)]
    #[test]
    #[ignore]
    fn recover_inside_scratch() {
        let Some(root) = brokenpiece::tests::scratch() else { return };
        let on_path = |n: &str| std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).map(|d| d.join(n)).find(|p| p.is_file());
        let (Some(ff), Some(probe)) = (on_path("ffmpeg"), on_path("ffprobe")) else {
            eprintln!("no ffmpeg here - skipped");
            return;
        };
        let (buf, clips) = (root.join("buf"), root.join("clips"));
        fs::create_dir_all(&buf).unwrap();
        let made = Command::new(&ff).args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=160x90:r=30:d=8", "-f", "lavfi", "-i", "sine=f=440:r=48000:d=8",
            "-map", "0:v", "-map", "1:a", "-map", "1:a", "-map", "1:a", "-c:v", "libx264", "-g", "60", "-keyint_min", "60", "-sc_threshold", "0", "-bf", "0",
            "-pix_fmt", "yuv420p", "-c:a", "s302m", "-strict", "-2", "-ac", "2", "-f", "segment", "-segment_time", "2", "-segment_format", "mpegts", "-reset_timestamps", "1"])
            .arg(buf.join("seg_%04d.ts")).output().is_ok_and(|o| o.status.success());
        if !made {
            eprintln!("no ffmpeg with libx264 here - skipped");
            return;
        }
        let mut segs = pieces_in(&buf);
        segs.sort();
        // one Record with its sound encoded while it ran, one with whole pieces
        let session = clips.join(".session");
        let (one, two) = (session.join("1766000000"), session.join("1766003600"));
        fs::create_dir_all(&one).unwrap();
        fs::create_dir_all(two.join("raw")).unwrap();
        let mut f = Feed::new(one.clone());
        for (i, p) in segs.iter().enumerate() {
            assert!(f.take(p, 1_766_000_002.0 + i as f64 * 2.0, None), "piece {i}");
            fs::copy(p, two.join("raw").join(format!("{i:06}.ts"))).unwrap();
        }
        f.close();
        write_info(&one, 1_766_000_000);
        write_info(&two, 1_766_003_600);

        let tools = app_dir().join("ffmpeg");
        fs::create_dir_all(&tools).unwrap();
        for (name, real) in [("ffmpeg", &ff), ("ffprobe", &probe), ("ffmpeg.exe", &ff), ("ffprobe.exe", &probe)] {
            std::os::unix::fs::symlink(real, tools.join(name)).unwrap();
        }
        let nowhere = root.join("nowhere").into_os_string();
        std::env::set_var("PATH", &nowhere);
        let rec = |clips: &Path| Recorder::new(Settings { clips_dir: clips.to_string_lossy().into(), app_tracks: false, ..Default::default() });
        // without a cut-off Record nothing is looked for
        assert!(rec(&root).recover_records().is_empty());
        assert_eq!(std::env::var_os("PATH"), Some(nowhere));

        // the first one's sound is held open by another program: nothing of it is saved or deleted, the next start gets all of it
        use std::os::unix::fs::PermissionsExt as _;
        let sound = one.join(SOUND);
        fs::set_permissions(&sound, fs::Permissions::from_mode(0o000)).unwrap();
        let held = fs::File::open(&sound).is_err(); // root reads everything
        let mut saved = rec(&clips).recover_records();
        if held {
            assert_eq!(saved.len(), 1, "{}", fs::read_to_string(log_path()).unwrap_or_default());
            assert!(sound.is_file() && !pieces_in(&one.join("v")).is_empty());
            fs::set_permissions(&sound, fs::Permissions::from_mode(0o644)).unwrap();
            saved.extend(rec(&clips).recover_records());
        }
        assert_eq!(saved.len(), 2, "{}", fs::read_to_string(log_path()).unwrap_or_default());
        for f in &saved {
            let o = Command::new(&probe).args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"]).arg(f).output().unwrap();
            let secs: f64 = String::from_utf8_lossy(&o.stdout).trim().parse().unwrap_or(0.0);
            assert!((7.0..9.0).contains(&secs), "{f} is {secs} s");
            assert!(probe_tracks(Path::new(f)) > 0, "{f} has its sound");
        }
        assert_eq!(fs::read_dir(&session).unwrap().count(), 0, "saved, so the pieces go");
    }

    /// Real ffmpeg (skipped without one): 30 s of 120 fps buffer pieces written the way the buffer writes them (7 sound
    /// tracks, s302m, MPEG-TS, timestamps from 0 in each), a white flash and a beep at every whole second. Fed through
    /// the Record path and joined: every beep within 2 ms of its flash from the first second to the last (no drift, no
    /// AAC delay), 7 tracks, the whole length. Then a Record cut off mid-way (the encoder never told to finish) must
    /// still join from what's on disk.
    #[test]
    fn record_sound_stays_with_the_picture() {
        let ff = std::env::var("ECHO_TEST_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
        let d = std::env::temp_dir().join(format!("echo-recfeed-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let buf = d.join("buf");
        fs::create_dir_all(&buf).unwrap();
        let beep = "if(lt(mod(t\\,1)\\,0.05)\\,sin(2*PI*1000*t)\\,0)";
        let mut c = Command::new(&ff);
        c.args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i",
            "color=black:s=160x120:r=120:d=30,drawbox=c=white:t=fill:enable='lt(mod(t\\,1)\\,0.05)'",
            "-f", "lavfi", "-i", &format!("aevalsrc={beep}|{beep}:s=48000:d=30"), "-map", "0:v"]);
        for _ in 0..7 {
            c.args(["-map", "1:a"]);
        }
        let made = c.args(["-c:v", "libx264", "-preset", "ultrafast", "-g", "240", "-c:a", "s302m", "-strict", "-2",
            "-f", "segment", "-segment_time", "2", "-reset_timestamps", "1", "-segment_format", "mpegts"])
            .arg(buf.join("seg_%04d.ts")).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
        if !made {
            eprintln!("this ffmpeg can't make test pieces - skipped");
            let _ = fs::remove_dir_all(&d);
            return;
        }
        let mut segs: Vec<PathBuf> = fs::read_dir(&buf).unwrap().flatten().map(|e| e.path()).collect();
        segs.sort();
        let t = piece_timing(&fs::read(&segs[1]).unwrap()).unwrap();
        assert_eq!(t.tracks, 7);
        assert!((t.vlen - 2.0).abs() < 0.01, "{t:?}");
        let run = |name: &str, upto: usize, finish: bool, skip: Option<usize>| -> PathBuf {
            let dir = d.join(name);
            fs::create_dir_all(&dir).unwrap();
            let mut f = Feed::new(dir.clone());
            for (i, p) in segs.iter().take(upto).enumerate().filter(|(i, _)| Some(*i) != skip) {
                assert!(f.take(p, i as f64 * 2.0, None), "piece {i}");
            }
            if finish {
                f.close();
            } else {
                // cut off: the encoder is killed, nothing finishes the file
                if let Some(mut e) = f.enc.take() {
                    let _ = e.child.kill();
                    let _ = e.child.wait();
                    e.stdin = None;
                }
            }
            let (v, raw) = contents(&dir).unwrap();
            assert!(raw.is_empty());
            let out = d.join(format!("{name}.mp4"));
            join_encoded(&dir, &v, &out, &JoinOpts { hevc_tag: false, names: &[], mix: &[] }, None).unwrap();
            out
        };
        let out = run("whole", segs.len(), true, None);
        let probe = |f: &Path, what: &str| String::from_utf8_lossy(&Command::new(ff.replace("ffmpeg", "ffprobe"))
            .args(["-v", "error", "-show_entries", what, "-of", "csv=p=0"]).arg(f).output().unwrap().stdout).to_string();
        assert_eq!(probe(&out, "stream=codec_type").lines().filter(|l| l.trim() == "audio").count(), 7);
        let len: f64 = probe(&out, "format=duration").trim().parse().unwrap();
        assert!((len - 30.0).abs() < 0.1, "{len} s");
        // beeps vs flashes: (beeps, flashes, the worst gap between them)
        let sync = |out: &Path| {
            let pcm = Command::new(&ff).args(["-v", "error", "-i"]).arg(&out).args(["-map", "0:a:6", "-ac", "1", "-ar", "48000", "-f", "s16le", "-"]).output().unwrap().stdout;
            let s: Vec<i16> = pcm.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
            let mut beeps = vec![];
            let mut i = 0;
            while i < s.len() {
                if s[i].unsigned_abs() > 8000 { beeps.push(i as f64 / 48000.0); i += 24000; } else { i += 1; }
            }
            let fl = String::from_utf8_lossy(&Command::new(ff.replace("ffmpeg", "ffprobe")).args(["-v", "error", "-f", "lavfi"])
                .arg(format!("movie='{}',signalstats", crate::recorder::ff_path(out))).args(["-show_entries", "frame=pts_time:frame_tags=lavfi.signalstats.YAVG", "-of", "csv=p=0"])
                .output().unwrap().stdout).to_string();
            let mut flashes = vec![];
            let mut prev = 0.0;
            for l in fl.lines() {
                let mut p = l.split(',');
                let (Some(t), Some(y)) = (p.next().and_then(|x| x.parse::<f64>().ok()), p.next().and_then(|x| x.parse::<f64>().ok())) else { continue };
                if y > 100.0 && prev <= 100.0 { flashes.push(t); }
                prev = y;
            }
            let worst = beeps.iter().zip(&flashes).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
            (beeps.len(), flashes.len(), worst)
        };
        let (beeps, flashes, worst) = sync(&out);
        assert!(beeps >= 29 && flashes >= 29, "{beeps} beeps, {flashes} flashes");
        assert!(worst < 0.002, "sound {:.1} ms off the picture", worst * 1000.0);
        // 16 Dec 2026: a recorder restart during the Record (now allowed: GPU reset, clock jump) loses the piece being
        // written; every piece starts at time 0 (-reset_timestamps), so the rest joins on and stays in sync
        let (beeps, flashes, worst) = sync(&run("restart", segs.len(), true, Some(7)));
        assert!(beeps >= 27 && flashes >= 27, "after a restart: {beeps} beeps, {flashes} flashes");
        assert!(worst < 0.002, "after a restart the sound is {:.1} ms off the picture", worst * 1000.0);
        // cut off after 10 pieces: still a recording, about 20 s
        let cut = run("cut", 10, false, None);
        let len: f64 = probe(&cut, "format=duration").trim().parse().unwrap_or(0.0);
        assert!(len > 15.0, "the cut-off Record is {len} s");
        // a power cut that took the list of lengths and the sound's file too: the pieces are found and still make a recording
        let dir = d.join("cut");
        fs::write(dir.join(LENS), [0u8; 64]).unwrap();
        fs::write(dir.join(SOUND), b"").unwrap();
        let v = contents(&dir).unwrap().0;
        assert_eq!(v.len(), 10);
        let (out, names) = (d.join("nosound.mp4"), ["-metadata:s:a:0".to_string(), "handler_name=Mix".to_string()]);
        join_encoded(&dir, &v, &out, &JoinOpts { hevc_tag: false, names: &names, mix: &[] }, None).unwrap();
        let len: f64 = probe(&out, "format=duration").trim().parse().unwrap_or(0.0);
        assert!(len > 15.0, "without its sound it is {len} s");
        let _ = fs::remove_dir_all(&d);
    }
}
