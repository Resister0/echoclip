//! Uploads and share links: uploading a clip to the user's cloud or Echo Cloud (`upload_inner`), "upload and copy a
//! link", the Discord-size preview copy, Echo Cloud share copies, remembering links so the same clip reuses its link,
//! and unsharing. The upload progress / cancel flags stay in recorder.rs (cloudsave.rs uses them too). A child module
//! of recorder.rs: the same `impl Recorder`, and it sees the recorder's private helpers.

use super::*;

/// the Discord-size copy of a link (Discord plays videos up to about 100 MB)
const DISCORD_MB: f64 = 90.0;

/// Percent-encode one URL path segment.
pub(super) fn url_part(s: &str) -> String {
    s.bytes().map(|b| match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
        _ => format!("%{b:02X}"),
    }).collect()
}

/// What the share page says about a clip's video; 0 = ffprobe didn't say.
#[derive(Default, Debug, PartialEq)]
struct ClipFacts { w: u32, h: u32, fps: u32, kbps: u64 }

/// ffprobe "default=nw=1" lines: width=2560, avg_frame_rate=57000/479, bit_rate=45210000
fn clip_facts(probe: &str) -> ClipFacts {
    let get = |k: &str| probe.lines().find_map(|l| l.trim().strip_prefix(k)?.strip_prefix('=')).unwrap_or("");
    let fps = get("avg_frame_rate").split_once('/')
        .and_then(|(a, b)| Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?))
        .filter(|f| f.is_finite() && *f > 0.0).unwrap_or(0.0);
    // a few frames missing in a 120 FPS clip come out as 119: the speed it was set to, when it's within 2 %
    let set = [24.0, 25.0, 30.0, 50.0, 60.0, 75.0, 90.0, 100.0, 120.0, 144.0, 165.0, 240.0].into_iter().find(|s: &f64| (fps - s).abs() <= s * 0.02);
    ClipFacts {
        w: get("width").parse().unwrap_or(0),
        h: get("height").parse().unwrap_or(0),
        fps: set.unwrap_or(fps).round() as u32,
        kbps: get("bit_rate").parse::<u64>().map_or(0, |b| b / 1000),
    }
}

impl Recorder {
    pub fn cloud_upload(&self, path: &str) -> Result<(), String> {
        match self.upload_inner(path, false, false)? {
            None => Ok(()),
            // cloud-savings: the same clip is on this PC twice - Echo Cloud already has it under the other name
            Some(other) => Err(format!("This clip is already in Echo Cloud as “{}” - it isn't stored twice",
                Path::new(&other).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or(other.clone()))),
        }
    }

    /// "Copy share link" on a clip that's only on this PC: upload it (to Echo Cloud when there is one and it
    /// has room, so the link plays in Discord), then make the link. Returns the link (also copied by the caller).
    /// cloud-savings: with an expiring link the upload is share-only - Echo Cloud deletes it when the link expires,
    /// unless the clip gets backed up on purpose later (favourite / auto upload / "Remove from PC").
    pub fn upload_and_link(&self, path: &str, days: Option<u32>, progress: &dyn Fn(f64)) -> Result<String, String> {
        // 3 Dec 2026: a clip whose link will surely want a Discord copy (over 100 MB after its smaller copy: AV1 over
        // 100 MB, anything over 250 MB) gets it made NEXT to the upload instead of after it (33 s at the end before).
        // shrink_clip keeps it, so discord_preview finds it ready; not needed after all = thrown away.
        let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        // (not for a clip that has its link already: the whole copy was made and thrown away, 24 Dec 2026)
        let linked = self.rel_of(path).is_some_and(|rel| self.links().get(&rel).is_some_and(|e| e.sig == self.link_sig(&rel)));
        // on a PC with few threads the two copies at once only slowed each other down: there the Discord one is made after the link
        let room = std::thread::available_parallelism().map_or(1, |n| n.get()) > 4;
        let early = !linked && room && !self.settings().ec_token.is_empty() && (size > 250_000_000 || (is_av1(path) && size > 100_000_000));
        // its progress fills the end of the bar (90-98 %) when the link is ready before it
        let made = std::sync::atomic::AtomicU32::new(0);
        // a Discord copy running next to the upload stops with "Cancel" too
        // its Cancel: the box shows this clip, then (link made, Discord copy on its way) LINK_REL
        let rel_c = self.rel_of(path).unwrap_or_default();
        if let Ok(mut r) = super::LINK_REL.lock() { *r = rel_c.clone(); }
        LINK_STAGE.store(early, Ordering::Relaxed);
        let (url, early_copy) = std::thread::scope(|sc| {
            let h = early.then(|| sc.spawn(|| self.shrink_clip(path, DISCORD_MB, &|f| made.store((f as f32).to_bits(), Ordering::Relaxed)).ok()));
            let url = self.upload_and_link_core(path, days, progress);
            if url.is_ok() { LINK_STAGE.store(true, Ordering::Relaxed); }
            if let (Some(h), true) = (&h, url.is_ok()) {
                while !h.is_finished() {
                    progress(0.9 + f32::from_bits(made.load(Ordering::Relaxed)) as f64 * 0.08);
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
            (url, h.and_then(|h| h.join().ok().flatten()))
        });
        let url = match url { Ok(u) => u, Err(e) => { LINK_STAGE.store(false, Ordering::Relaxed); return Err(e); } };
        let wanted = !super::up_cancelled(&rel_c) && self.discord_preview(path, &url, progress);
        LINK_STAGE.store(false, Ordering::Relaxed);
        if !wanted {
            if let Some(c) = early_copy.filter(|c| c.as_str() != path) {
                let _ = fs::remove_file(&c);
                let _ = fs::remove_file(format!("{c}.sig"));
            }
        }
        // cancelled while the Discord copy was made: the link is taken back (a share-only upload goes with it)
        if super::take_cancel(&rel_c) {
            if let Some(rel) = self.rel_of(path) {
                if let Err(e) = self.cloud_unshare(&rel) { log_line(&format!("share: couldn't take back the link of {rel} after cancel ({e})")); }
            }
            log_line("share: cancelled while the Discord copy was made - link taken back");
            return Err("Upload cancelled".into());
        }
        progress(1.0);
        Ok(url)
    }

    /// 29 Nov 2026: Discord plays a link's video only up to about 100 MB - a bigger clip's link got a picture card.
    /// The server (POST /share/preview) says when the link wants a Discord-size copy; Echo makes one (~90 MB, the
    /// Copy for Discord encoder) and uploads it before the link is handed out, so the preview plays when it's pasted.
    /// Anything going wrong = the link still works, with the picture card. An older server: 404, nothing happens.
    /// true = the link wanted a Discord copy (it was made, maybe not uploaded)
    fn discord_preview(&self, path: &str, url: &str, progress: &dyn Fn(f64)) -> bool {
        const MB: f64 = DISCORD_MB;
        let cfg = self.settings();
        let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        // the Echo Cloud file is never much bigger than the clip (an AV1 clip's H.264 share copy can be a bit bigger)
        if cfg.ec_token.is_empty() || size < 50_000_000 {
            return false;
        }
        let Some(key) = self.links().into_values().find(|e| e.url == url && !e.key.is_empty()).map(|e| e.key) else { return false };
        let need = ec_call(&ec_api(&cfg), "POST", "/share/preview", &cfg.ec_token, Some(serde_json::json!({ "path": key })));
        if !need.as_ref().is_ok_and(|j| j["need"].as_bool() == Some(true)) {
            return false;
        }
        let t0 = Instant::now();
        let copy = match self.shrink_clip(path, MB, &|f| progress(0.9 + f * 0.08)) {
            Ok(c) => PathBuf::from(c),
            Err(e) => { log_line(&format!("share: no Discord copy for {key} ({e}) - the link shows a picture in Discord")); return true; }
        };
        let csize = fs::metadata(&copy).map(|m| m.len()).unwrap_or(0);
        let r = ec_call(&ec_api(&cfg), "POST", "/share/preview", &cfg.ec_token, Some(serde_json::json!({ "path": key, "size": csize, "parts": true, "part": partup::FILE_PART })))
            .and_then(|j| {
                // in parts (a server since 2.0.36); OLD-ECHO: an older server gives the upload link
                if let Some(id) = j["id"].as_str() {
                    let plan = partup::PartPlan::started(ec_api(&cfg), cfg.ec_token.clone(), id.to_string(), j["part"].as_u64().unwrap_or(partup::FILE_PART));
                    return partup::send_file(plan, &copy, std::sync::Arc::new(|| false), &|b, t| progress(0.98 + b as f64 / t.max(1) as f64 * 0.019)).map(|_| ());
                }
                let put = j["url"].as_str().unwrap_or("").to_string();
                if put.is_empty() { return Err("no upload link".into()); }
                crate::net::put_file(&put, &copy, |_, _| {}, || false)
            });
        match r {
            Ok(_) => log_line(&format!("share: Discord copy for {key} ({:.0} MB of {:.0} MB) in {:.0}s - it plays in Discord", csize as f64 / 1e6, size as f64 / 1e6, t0.elapsed().as_secs_f32())),
            Err(e) => log_line(&format!("share: Discord copy for {key} not uploaded ({e}) - the link shows a picture in Discord")),
        }
        // the copy was only for this (Copy for Discord makes its own at the size you set)
        if copy != Path::new(path) {
            let _ = fs::remove_file(&copy);
            let _ = fs::remove_file(format!("{}.sig", copy.to_string_lossy()));
        }
        true
    }

    fn upload_and_link_core(&self, path: &str, days: Option<u32>, progress: &dyn Fn(f64)) -> Result<String, String> {
        let rel = self.rel_of(path).ok_or("not a clip")?;
        let _busy = UpBusy::new(&rel);
        let cfg = self.settings();
        let has_ec = cfg.cloud_accounts.iter().any(|a| a.provider == "echocloud") && !cfg.ec_token.is_empty();
        // linked before: the same link again, nothing to upload
        if let Ok(u) = self.reuse_link(&rel, days.map(|d| d.min(3650)).unwrap_or(cfg.link_days)) {
            progress(1.0);
            return Ok(u);
        }
        let share_only = days.map(|d| d.min(3650)).unwrap_or(cfg.link_days) > 0;
        // own clouds only: an AV1 clip's link plays an H.264 share copy, so the whole AV1 clip doesn't go up first
        // (cloud_link_new makes the copy). 3 Dec 2026: with Echo Cloud an AV1 clip goes the same way as any other -
        // its smaller H.264 copy is made AND sent in parts at the same time, and the link plays that copy. It used to
        // make a full-size share copy first (186 MB for a 3 min clip, 42 s), upload it after (134 s), then a third
        // copy for Discord (103 s).
        if (!is_av1(path) || has_ec) && !self.cloud_state().files.iter().any(|f| f.rel == rel) {
            let fsize = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
            let to_ec = upload_target(&cfg, fsize, true).map_or(cfg.cloud_accounts.len() == 1, |a| a.provider == "echocloud");
            if has_ec && !to_ec {
                // the clip would go to the other cloud (Google Drive took 47 s for 69 MB at "0%") and the link
                // then needs a copy in Echo Cloud anyway: only that copy goes up (cloud_link -> link_via_copy)
                log_line(&format!("cloud: link for {rel} without uploading the whole clip first"));
            } else {
                // the upload's progress shows on the card as "Making link N%" (it used to sit at 0% until the link)
                let r = std::thread::scope(|sc| {
                    let h = sc.spawn(|| self.upload_inner(path, true, share_only));
                    // a copy made first (AV1 -> H.264 / Echo Cloud's smaller copy) is most of the bar: its parts go up
                    // while it's made, so the upload after it is short (3 Dec 2026: half / half made the bar crawl to
                    // 50 % and jump to 90 %); a copy given up part way leaves the bar where it stands
                    let mut from = 0.0f64;
                    while !h.is_finished() {
                        let f = {
                            let p = UP_PROGRESS.lock().unwrap();
                            if p.rel != rel { None }
                            else {
                                let making = (p.got == 0 && matches!(p.stage.as_str(), "h264" | "smaller")).then_some(p.stage_f as f64);
                                up_line(making, (p.total > 0).then(|| p.got as f64 / p.total as f64), &mut from)
                            }
                        };
                        if let Some(f) = f { progress(f * LINK_UP); }
                        std::thread::sleep(Duration::from_millis(250));
                    }
                    h.join().unwrap_or_else(|_| Err("upload crashed".into()))
                });
                // the same clip is in Echo Cloud under its other name on this PC: link that one
                if let Some(other) = r? {
                    return self.cloud_link(&other, days, progress);
                }
            }
        }
        self.cloud_link(&rel, days, progress)
    }

    /// Ok(Some(other)) = not uploaded: Echo Cloud already has this very clip as `other` (cloud-savings, no duplicates).
    pub(super) fn upload_inner(&self, path: &str, for_link: bool, share_only: bool) -> Result<Option<String>, String> {
        let rel = self.rel_of(path).ok_or("not a clip")?;
        let _busy = UpBusy::new(&rel);
        let turn = uponce::turn(&rel, Path::new(path), &|| super::up_cancelled(&rel)).map_err(|_| "Upload cancelled".to_string())?;
        if turn.done && self.cloud_state().files.iter().any(|f| f.rel == rel) {
            log_line(&format!("cloud: {rel} just went up already"));
            // it went up only for a link, and now it's wanted for good
            if !share_only && self.cloud_state().share_only.contains(&rel) {
                self.ec_keep(std::slice::from_ref(&rel))?;
            }
            return Ok(None);
        }
        ec_ensure();
        let only_ec = self.settings().cloud_accounts.len() == 1 && EC.lock().map(|g| g.is_some()).unwrap_or(false);
        if ec_full() && only_ec {
            return Err("Echo Cloud is full - delete some clips from the cloud or upgrade your plan".into());
        }
        let t0 = Instant::now();
        // the clip's own date: the cloud entry keeps it (now_unix() made a "freed up" clip jump to the top of the
        // library as if it were brand new until the next cloud listing)
        let made = fs::metadata(path).ok().and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or_else(now_unix, |d| d.as_secs());
        let orig = path.to_string();
        let orig_size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        // new uploads go into Echo/<year>/<month>/<day>/<folder>/; re-uploads overwrite where the clip already is
        let known = self.cloud_state().files.into_iter().find(|f| f.rel == rel).map(|f| if f.path.is_empty() { f.rel } else { f.path });
        let cp = known.unwrap_or_else(|| format!("{}/{rel}", date_folder(Path::new(path))));
        // several clouds: the one picked in Settings → Cloud ("Upload new clips to"), else the union decides
        // (decided on the clip's own size: a smaller Echo Cloud copy fits wherever the clip does)
        let cfg = self.settings();
        let target = upload_target(&cfg, orig_size, for_link);
        super::ownserver::ready(&cfg.cloud_accounts, target.as_ref())?;
        // where it's going, for the progress box. The union puts new files on the writable cloud with the most
        // free space (Echo Cloud is read-only there): with one other cloud that's always it
        let dest = match &target {
            Some(a) => cloud_name(&a.provider).to_string(),
            None => {
                let w: Vec<_> = cfg.cloud_accounts.iter().filter(|a| a.provider != "echocloud").collect();
                match (cfg.cloud_accounts.len(), w.len()) {
                    (1, _) => cloud_name(&cfg.cloud_accounts[0].provider).to_string(),
                    (_, 1) => cloud_name(&w[0].provider).to_string(),
                    _ => "the cloud with the most free space".to_string(),
                }
            }
        };
        // Echo Cloud: one size-checked upload link per file from the server (keys can't upload past the plan)
        let to_ec = match &target {
            Some(a) => a.provider == "echocloud",
            None => cfg.cloud_accounts.len() == 1 && cfg.cloud_accounts[0].provider == "echocloud",
        } && !cfg.ec_token.is_empty();
        let ec_key = format!("Echo/{}", cp.trim_start_matches('/'));
        super::clear_cancel(&rel);
        // live progress for the UI (card bar, bottom bar, player): "Getting ready…" while the copy is made
        {
            let mut p = UP_PROGRESS.lock().unwrap();
            if p.count == 0 { p.idx = 1; p.count = 1; }
            p.rel = rel.clone(); p.got = 0; p.total = orig_size; p.dest = dest.clone();
            p.stage.clear(); p.stage_f = 0.0;
        }
        // the copy being made shows in the progress box ("Converting AV1 to H.264… 40%")
        let stage = |s: &str, f: f64| {
            let mut p = UP_PROGRESS.lock().unwrap();
            if p.rel == rel { if p.stage != s { p.stage = s.to_string(); } p.stage_f = f as f32; }
        };
        let up_done = || {
            let mut p = UP_PROGRESS.lock().unwrap();
            if p.rel == rel { p.rel.clear(); if p.idx >= p.count { p.idx = 0; p.count = 0; } }
        };
        // cloud-savings: the same clip already in Echo Cloud under another name -> moved there / kept once
        let hash = if to_ec { self.clip_hash(Path::new(&orig), &rel) } else { None };
        if let Some(h) = &hash {
            if let Some(other) = self.ec_dedup(&cfg, &rel, &cp, &ec_key, h) {
                up_done();
                return Ok(other);
            }
        }
        // 11 Nov 2026: its upload is already under way (shared first, smaller copy to come);
        // a long clip's link: the clip as it is first, its smaller copy replaces it in the background (cloudsave.rs)
        // (16 Dec 2026: only while the clip is unchanged - after a Replace trim it goes up and ends the swap, end_swap)
        let swap_after = to_ec && self.swap_pending(&rel);
        if swap_after && !self.swap_changed(&rel) { up_done(); return Ok(None); }
        if to_ec && for_link && !swap_after {
            if let Some(r) = self.share_first(path, &rel, &cp, &ec_key, hash.as_deref(), share_only, made) {
                up_done();
                if r.is_ok() { turn.sent(); }
                return r;
            }
        }
        // Echo Cloud gets a smaller copy (cloudsave.rs); your own clouds always get the clip itself, AV1 too
        // (10 Nov 2026 - they used to get an AV1 clip's H.264 copy; its share link now plays an H.264 share
        // copy next to it instead, cloudsave.rs link_via_own_copy)
        // the copy already goes up in parts while it's made (partup.rs)
        let mut live: Option<partup::PartUp> = None;
        let made_copy = if to_ec {
            let plan = {
                let mut req = serde_json::json!({ "path": ec_key, "allow_dup": true, "fmt": "small" });
                if let Some(h) = &hash { req["hash"] = serde_json::json!(h); }
                if share_only { req["share_only"] = serde_json::json!(true); }
                // without the fingerprint nobody asked /upload/check, and it's the one that says the server takes parts
                hash.as_ref().and_then(|_| self.part_plan(&cfg, path, req))
            };
            self.cloud_copy(path, &rel, &stage, plan, &mut live)
        } else { Ok((path.to_string(), nomusic::Goes::Itself)) };
        let (up, goes) = match made_copy {
            Ok(x) => x,
            Err(e) => {
                up_done();
                // cancelled while the AV1 clip's H.264 copy was made: not again on its own (like a cancelled upload)
                if super::take_cancel(&rel) {
                    log_line(&format!("cloud: upload of {rel} cancelled while making its copy"));
                    let mut sk = UP_SKIPPED.lock().unwrap();
                    if !sk.contains(&rel) { sk.push(rel.clone()); }
                    return Err("Upload cancelled".into());
                }
                return Err(e);
            }
        };
        let path = up.as_str();
        let temp = goes != nomusic::Goes::Itself;
        let whole = goes == nomusic::Goes::Whole;
        let _file = whole.then(|| nomusic::Passing(PathBuf::from(path)));
        // what goes up isn't the clip itself: Echo Cloud's smaller copy, or an AV1 clip's H.264 copy
        let is_copy = up != orig;
        let fsize = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        { let mut p = UP_PROGRESS.lock().unwrap(); if p.rel == rel { p.total = fsize; p.stage = "send".into(); p.stage_f = 0.0; } }
        // pause instead of going over the plan: a clip that doesn't fit isn't uploaded
        // (the server also stops handing out upload keys once the account is full)
        if only_ec {
            if let Some(left) = ec_space_left() {
                if fsize > left {
                    up_done();
                    log_line(&format!("echo cloud: upload paused - {rel} needs {:.2} GB, {:.2} GB left", fsize as f64 / 1e9, left as f64 / 1e9));
                    return Err(format!("Echo Cloud is full - this clip needs {:.1} GB but only {:.1} GB is left. Uploads are paused until you free up space or upgrade your plan.",
                        fsize as f64 / 1e9, left as f64 / 1e9));
                }
            }
        }
        let mut r: Result<(), String> = Err(String::new());
        let mut via_server = false;
        let mut kept_share_only = false;
        if let Some(l) = live.take() {
            match l.finish(&|b, t| { let mut p = UP_PROGRESS.lock().unwrap(); if p.rel == rel { p.got = b; p.total = t; } }) {
                Ok(Some((bytes, secs))) => {
                    (via_server, kept_share_only, r) = (true, share_only, Ok(()));
                    self.note_speed(Some((bytes, secs)), None);
                }
                Ok(None) => {}
                Err(_) if super::up_cancelled(&rel) => (via_server, r) = (true, Err("Upload cancelled".into())),
                Err(e) => log_line(&format!("echo cloud: {rel} couldn't go up in parts ({e}) - sending it as one file")),
            }
        }
        if to_ec && !via_server {
            let mut req = serde_json::json!({ "path": ec_key, "size": fsize });
            // allow_dup: /upload/check above already said there's no other copy (or it couldn't be moved)
            if let Some(h) = &hash { req["hash"] = serde_json::json!(h); req["allow_dup"] = serde_json::json!(true); }
            if share_only { req["share_only"] = serde_json::json!(true); }
            // faster-share-links: what this file is, for the server (the daily sweep looks for originals)
            req["fmt"] = serde_json::json!(if temp && !whole { "small" } else if is_copy { "keep" } else { self.orig_fmt(&orig, &rel) });
            // a big file goes up in parts: one dropped connection only repeats its part, not the whole clip
            if let Some(plan) = partup::PartPlan::for_file(ec_api(&cfg), cfg.ec_token.clone(), req.clone()) {
                let rel2 = rel.clone();
                let tp = Instant::now();
                let prog = move |b: u64, t: u64| { let mut p = UP_PROGRESS.lock().unwrap(); if p.rel == rel2 { p.got = b; p.total = t; } };
                match partup::send_file(plan, Path::new(path), super::cancel_for(&rel), &prog) {
                    Ok(Some((bytes, secs))) => {
                        (via_server, kept_share_only, r) = (true, share_only, Ok(()));
                        self.note_speed(Some((bytes, secs.max(tp.elapsed().as_secs_f64() * 0.5))), None);
                    }
                    Ok(None) => {}
                    Err(_) if super::up_cancelled(&rel) => (via_server, r) = (true, Err("Upload cancelled".into())),
                    Err(e) => {
                        log_line(&format!("echo cloud: upload of {rel} in parts failed: {e}"));
                        (via_server, r) = (true, Err(format!("Upload to Echo Cloud failed: {e}")));
                    }
                }
            }
            if !via_server { match ec_call(&ec_api(&cfg), "POST", "/upload", &cfg.ec_token, Some(req)) {
                Ok(j) => {
                    via_server = true;
                    kept_share_only = j["share_only"].as_bool().unwrap_or(false);
                    let url = j["url"].as_str().unwrap_or("").to_string();
                    let rel2 = rel.clone();
                    let tp = Instant::now();
                    r = crate::net::put_file(&url, Path::new(path), move |b, t| {
                        let mut p = UP_PROGRESS.lock().unwrap();
                        if p.rel == rel2 { p.got = b; p.total = t; }
                    }, { let r = rel.clone(); move || super::up_cancelled(&r) }).map_err(|e| {
                        if super::up_cancelled(&rel) { return "Upload cancelled".to_string(); }
                        log_line(&format!("echo cloud: upload of {rel} failed: {e}")); format!("Upload to Echo Cloud failed: {e}")
                    });
                    // faster-share-links: this PC's upload speed (share first only where it's quicker)
                    if r.is_ok() { self.note_speed(Some((fsize, tp.elapsed().as_secs_f64())), None); }
                }
                // older server without /upload: the keys still work
                // OLD-ECHO: a server without /upload (before 2.0.x) - kept for the time between a release and its deploy
                Err(e) if e.contains("not found") => log_line("echo cloud: server has no /upload yet - uploading with keys"),
                Err(e) => r = Err(e),
            } }
        }
        if !via_server && (r.as_ref().err().map_or(true, |e| e.is_empty())) {
            let dst = target.as_ref()
                .map(|a| acc_path(a, &ec_key))
                .unwrap_or_else(|| remote(&cp));
            r = rclone_progress(&rel, &["copyto", path, &dst], |b, t| {
                let mut p = UP_PROGRESS.lock().unwrap();
                if p.rel == rel { p.got = b; if t > 0 { p.total = t; } }
            });
        }
        up_done();
        if super::take_cancel(&rel) && r.is_err() {
            log_line(&format!("cloud: upload of {rel} to {dest} cancelled"));
            let mut sk = UP_SKIPPED.lock().unwrap();
            if !sk.contains(&rel) { sk.push(rel.clone()); }
            return Err("Upload cancelled".into());
        }
        r?;
        // the smaller copy was only made for this upload
        if temp { let _ = fs::remove_file(path); let _ = fs::remove_file(format!("{path}.sig")); }
        ec_add_used(fsize);
        // the streaming server's folder listing is from before this upload: it couldn't find the new file
        // (player stuck at 0 s for ~15 s, then "Couldn't stream this clip") -> fresh start on next use
        if self.cloud_serve.lock().unwrap().is_some() { SERVE_STALE.store(true, Ordering::Relaxed); }
        log_line(&format!("cloud: uploaded {rel} to {dest} in {:.0}s ({}{}{})", t0.elapsed().as_secs_f32(),
            if via_server { "Echo Cloud, size-checked upload link" } else if to_ec { "Echo Cloud, keys" } else { "rclone" },
            if whole { ", with a track without music".to_string() } else if temp { format!(", smaller copy {:.1} of {:.1} MB", fsize as f64 / 1e6, orig_size as f64 / 1e6) }
            else if is_copy { format!(", H.264 copy {:.1} MB of the {:.1} MB AV1 clip", fsize as f64 / 1e6, orig_size as f64 / 1e6) } else { String::new() },
            if kept_share_only { ", only for its share link" } else { "" }));
        let held = super::statelock::hold();
        let mut st = self.cloud_state();
        st.keep_remote.remove(&rel);
        st.no_upload.remove(&rel);
        let before = st.files.iter().any(|f| f.rel == rel);
        st.own.sent(&rel, now_unix(), before);
        st.dups.remove(&rel);
        if kept_share_only { st.share_only.insert(rel.clone()); } else { st.share_only.remove(&rel); st.asked.remove(&rel); }
        // remember any copy (not only Echo Cloud's smaller one) - "Free up space" compared the AV1
        // clip with its H.264 copy in Google Drive and said "The cloud copy isn't complete yet" (10 Nov 2026)
        if is_copy { st.smaller.insert(rel.clone(), [fsize, orig_size]); } else { st.smaller.remove(&rel); }
        if whole { st.whole.insert(rel.clone(), fsize); } else { st.whole.remove(&rel); }
        if is_copy && !temp { st.h264.insert(rel.clone()); } else { st.h264.remove(&rel); }
        st.files.retain(|f| f.rel != rel);
        let p = Path::new(&rel);
        st.files.push(CloudFile {
            rel: rel.clone(),
            path: cp,
            name: p.file_stem().unwrap_or_default().to_string_lossy().into(),
            folder: p.parent().map(|x| x.to_string_lossy().to_string()).unwrap_or_default(),
            size: fsize, modified: made, local: true,
        });
        self.save_cloud_state(&st);
        drop(held);
        if swap_after { self.end_swap(&rel); }
        turn.sent();
        Ok(None)
    }

    /// "Delete > Everywhere" for one clip: its share link stops first, then the cloud copy goes. 17 Dec 2026 (bug hunt 2,
    /// C2): cloud_delete keeps a link that plays a share copy (.shared), so the public link went on playing while the
    /// toast said the clip was gone. Ok(Some(note)) = deleted, but the link couldn't be stopped (the note says why).
    pub fn cloud_delete_everywhere(&self, rel: &str) -> Result<Option<String>, String> {
        let note = if self.links().contains_key(rel) { self.cloud_unshare(rel).err() } else { None };
        self.cloud_delete(rel)?;
        Ok(note)
    }

    /// "Stop sharing": the clip's Echo Cloud link stops working (the clip stays).
    pub fn cloud_unshare(&self, rel: &str) -> Result<(), String> {
        let cfg = self.settings();
        let entry = self.links().get(rel).cloned();
        // a link that plays an H.264 share copy in your own cloud - deleting that copy ends it
        if let Some(e) = entry.as_ref().filter(|e| !e.own.is_empty()) {
            cloudsave::own_copy_delete(&e.own)?;
            let held = super::statelock::hold();
            let mut m = self.links();
            m.remove(rel);
            self.save_links(&m);
            drop(held);
            log_line(&format!("cloud: stopped sharing {rel} (share copy deleted)"));
            return Ok(());
        }
        // a link straight to the clip's file in your own cloud (older Echo, or a cloud that
        // can't copy on its own): Echo can't end it - say where it's done, and keep the link (it still works)
        if entry.as_ref().is_some_and(|e| e.key.is_empty()) {
            let name = self.own_link_cloud(rel);
            log_line(&format!("cloud: can't stop {rel}'s link in {name} from Echo (a link to the clip itself) - told the user"));
            return Err(if name == "Google Drive" {
                "Google Drive links can't be stopped from Echo - in Google Drive: the clip → Share → General access → Restricted".to_string()
            } else {
                format!("{name} links can't be stopped from Echo - remove the clip's link in {name}'s sharing settings")
            });
        }
        if cfg.ec_token.is_empty() { return Err("Sign in to Echo Cloud first".into()); }
        let mut paths = vec![format!("Echo/{}", self.cpath(rel).trim_start_matches('/'))];
        // the exact object the link plays (a share copy keeps its old name when the clip is renamed later). Without
        // one (links.json lost): this clip's share copy, and the old by-name place (only then - it may
        // be another clip's with the same name)
        match self.links().get(rel).filter(|e| !e.key.is_empty()) {
            Some(e) => { if !paths.contains(&e.key) { paths.push(e.key.clone()); } }
            None => {
                paths.push(format!("Echo/.shared/{}", rel.trim_start_matches('/')));
                if let Some(n) = Path::new(rel).file_name() { paths.push(format!("Echo/.shared/{}", n.to_string_lossy())); }
            }
        }
        let mut removed = 0;
        let mut upload_gone = false;
        for p in paths {
            let j = ec_call(&ec_api(&cfg), "POST", "/share/remove", &cfg.ec_token, Some(serde_json::json!({ "path": p })))?;
            removed += j["removed"].as_u64().unwrap_or(0);
            upload_gone |= j["upload_deleted"].as_bool().unwrap_or(false);
        }
        // forgotten only when the link is really gone - it was removed now, or Echo Cloud has no link
        // on the object Echo remembered (it ended already). Forgetting it first lost a link Echo Cloud couldn't
        // remove (Vice_Clip_23, 10 Nov 2026: a Google Drive link, "This clip had no share link" and gone from Echo)
        let known_dead = entry.as_ref().is_some_and(|e| !e.key.is_empty());
        if removed > 0 || known_dead { self.forget_link(rel); }
        // cloud-savings: the clip was uploaded only for this link - the server deleted it with the link
        if upload_gone {
            let held = super::statelock::hold();
            let mut st = self.cloud_state();
            st.files.retain(|f| f.rel != rel);
            st.share_only.remove(rel);
            st.smaller.remove(rel);
            st.h264.remove(rel);
            self.save_cloud_state(&st);
            drop(held);
            log_line(&format!("cloud: {rel} was uploaded only for its link - removed from Echo Cloud with it"));
        }
        log_line(&format!("cloud: stopped sharing {rel} ({removed} link(s){})", if removed == 0 && known_dead { ", it had ended already" } else { "" }));
        if removed == 0 && !known_dead { return Err("This clip had no share link".into()); }
        Ok(())
    }

    /// What an Echo Cloud share page / Discord embed shows: the clip's name, video size, length and a
    /// thumbnail (1280 px from the clip on this PC, else the cached library thumbnail). All best-effort.
    /// What a share link plays: H.264 (plays on every phone and browser) with the Echo watermark when it's on
    /// (Settings → watermark). Cached in .thumbs/shared/. A clip without watermark and not AV1 is used as it is.
    pub(super) fn share_copy(&self, src: &Path, progress: &dyn Fn(f64)) -> Result<PathBuf, String> {
        let cfg = self.settings();
        // no burned-in watermark any more (the share page shows it): a copy is only made for AV1 clips
        let _ = &cfg;
        let style = "off".to_string();
        let s = src.to_string_lossy().to_string();
        let av1 = is_av1(&s);
        if style == "off" && !av1 {
            return Ok(src.to_path_buf());
        }
        let dir = self.thumbs_dir().join("shared");
        fs::create_dir_all(&dir).map_err(err)?;
        let stem = src.file_stem().ok_or("bad clip path")?.to_string_lossy().to_string();
        // one cached copy per clip (by name only, a same-named clip in another folder could reuse it)
        let place = self.rel_of(&s).map(|r| h264_cache_name(Some(r.trim_end_matches(".mp4").trim_end_matches(".MP4")), "")).unwrap_or_else(|| stem.clone());
        let out = dir.join(format!("{place}.{style}.mp4"));
        let sm = fs::metadata(src).map_err(err)?;
        if let Ok(m) = fs::metadata(&out) {
            if m.len() > 0 && m.modified().ok() >= sm.modified().ok() {
                return Ok(out);
            }
        }
        let dur = self.thumb(&s).map(|t| t.duration).unwrap_or(0.0).max(1.0);
        let (_w, h, audio) = self.probe(src);
        let tracks = self.audio_tracks(&s).max(1) as f64;
        // like the clip (AV1 needs about twice the bitrate in H.264), but capped for sharing: plenty for Discord and
        // phones, and a much smaller upload; only the first (mixed) sound track
        let cap = if h <= 720 { 5000.0 } else if h <= 1080 { 8000.0 } else if h <= 1440 { 12000.0 } else { 20000.0 };
        let kbps = ((sm.len() as f64 * 8.0 / dur / 1000.0 - 192.0 * tracks) * if av1 { 2.0 } else { 1.0 }).clamp(2500.0, cap) as u64;
        let b = format!("{kbps}k");
        let tmp = dir.join(format!("{place}.sharing.tmp"));
        let graph = match if style == "off" { None } else { self.watermark_graph("v0", "out", h) } {
            Some(w) => format!("[in]null[v0];{w}"),
            None => TV_YUV.to_string(),
        };
        let t0 = Instant::now();
        // 11 Nov 2026: an AV1 clip that's already TV-range BT.709 (Echo's own) is decoded on the
        // GPU and needs no colour filter - 60 s -> 33 s for a 3 min clip, the same file; the CPU is the fallback
        let gpu = cfg!(windows) && av1 && style == "off" && cloudsave::tv_bt709(src);
        let run = |venc: &[&str], hw: bool| -> bool {
            if skip_enc(venc) { return false; }
            let mut c = super::save::ffmpeg_copy();
            c.args(["-hide_banner", "-loglevel", "error", "-y"]);
            if hw { c.args(cloudsave::AMF_DEC); }
            c.arg("-i").arg(src).args(["-map", "0:v:0"]);
            if audio { c.args(["-map", "0:a:0", "-c:a", "copy"]); }
            if !hw { c.args(["-vf", &graph]); }
            c.args(venc).args(["-b:v", &b, "-maxrate", &b]).args(TV_TAGS)
                .args(["-movflags", "+faststart", "-progress", "pipe:1", "-nostats", "-f", "mp4"]).arg(&tmp);
            ffmpeg_watch("share copy", &mut c, dur, progress, &|| false) && fs::metadata(&tmp).map_or(false, |m| m.len() > 0)
                && (!hw || cloudsave::video_secs(&tmp) >= cloudsave::video_secs(src) * 0.97)
        };
        let ok = (gpu && run(&["-c:v", "h264_amf", "-frame_skipping", "0", "-quality", "speed"], true))
            || run(&["-c:v", "h264_amf", "-frame_skipping", "0", "-quality", "speed"], false)
            || run(&["-c:v", "h264_nvenc", "-preset", "p3"], false)
            || run(&["-c:v", "h264_qsv", "-preset", "veryfast"], false)
            || run(&["-c:v", "libx264", "-preset", "superfast", "-pix_fmt", "yuv420p"], false);
        if !ok {
            let _ = fs::remove_file(&tmp);
            return Err("Couldn't make the share copy - see the log".into());
        }
        let _ = fs::remove_file(&out);
        fs::rename(&tmp, &out).map_err(err)?;
        log_line(&format!("share: copy of {stem} ({}{}, {kbps} kbps, {:.0} MB) in {:.0}s", if style == "off" { "no watermark" } else { "watermark" },
            if av1 { ", from AV1" } else { "" }, fs::metadata(&out).map(|m| m.len()).unwrap_or(0) as f64 / 1e6, t0.elapsed().as_secs_f32()));
        Ok(out)
    }

    /// Put a file into Echo Cloud at `key` ("Echo/…"): the server's size-checked upload link, or the keys on an older server.
    fn ec_put(&self, file: &Path, key: &str, progress: &dyn Fn(f64)) -> Result<(), String> {
        let cfg = self.settings();
        let size = fs::metadata(file).map_err(err)?.len();
        let t0 = Instant::now();
        // in parts where the server takes them: faster than one request, and a dropped connection repeats one part
        if let Some(plan) = partup::PartPlan::for_file(ec_api(&cfg), cfg.ec_token.clone(), serde_json::json!({ "path": key })) {
            if partup::send_file(plan, file, std::sync::Arc::new(|| false), &|b, t| progress(b as f64 / t.max(1) as f64))
                .map_err(|e| format!("Upload to Echo Cloud failed: {e}"))?.is_some() {
                log_line(&format!("echo cloud: put {key} ({:.0} MB, in parts) in {:.0}s", size as f64 / 1e6, t0.elapsed().as_secs_f32()));
                return Ok(());
            }
        }
        match ec_call(&ec_api(&cfg), "POST", "/upload", &cfg.ec_token, Some(serde_json::json!({ "path": key, "size": size }))) {
            Ok(j) => {
                // the upload runs on its own thread; this one passes its progress on
                let sent = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
                let (s2, url, f2) = (sent.clone(), j["url"].as_str().unwrap_or("").to_string(), file.to_path_buf());
                let h = std::thread::spawn(move || crate::net::put_file(&url, &f2, move |b, _| s2.store(b, Ordering::Relaxed), || false));
                while !h.is_finished() {
                    progress(sent.load(Ordering::Relaxed) as f64 / size.max(1) as f64);
                    std::thread::sleep(Duration::from_millis(250));
                }
                h.join().unwrap_or_else(|_| Err("upload crashed".into())).map_err(|e| format!("Upload to Echo Cloud failed: {e}"))?;
                log_line(&format!("echo cloud: put {key} ({:.0} MB, size-checked link) in {:.0}s", size as f64 / 1e6, t0.elapsed().as_secs_f32()));
            }
            Err(e) if e.contains("not found") => {
                ec_ensure();
                let acc = cfg.cloud_accounts.iter().find(|a| a.provider == "echocloud").ok_or("Echo Cloud isn't connected")?;
                rclone_out(&["copyto", &file.to_string_lossy(), &acc_path(acc, key)])?;
            }
            Err(e) => return Err(e),
        }
        ec_add_used(size);
        Ok(())
    }

    /// Share link through a copy in Echo Cloud (Echo/.shared/<folder>/<name>.mp4): H.264 + watermark, also for clips that
    /// are only on another cloud (Google Drive links don't play in Discord). The clip itself isn't touched.
    fn link_via_copy(&self, rel: &str, days: u32, progress: &dyn Fn(f64), try_old: bool) -> Result<(String, String, u64, serde_json::Value), String> {
        let cfg = self.settings();
        let local = self.clips_dir().join(rel);
        // 10 Nov 2026: one place per clip - with the file name only, two "Clip_1.mp4" in different
        // folders overwrote each other's copy (the older link then played the other clip). Copies made before stay
        // at Echo/.shared/<name>.mp4 (links.json "key" points there; the server cleans both up the same way)
        let key = format!("Echo/.shared/{}", rel.trim_start_matches('/'));
        // shared before (by an older Echo, or links.json was lost): the copy is still in Echo Cloud -
        // link it again instead of fetching, converting and uploading the whole clip once more
        if try_old {
            let mut req = serde_json::json!({ "path": key, "days": days });
            self.share_preview(rel, &mut req);
            if let Ok(j) = ec_call(&ec_api(&cfg), "POST", "/share", &cfg.ec_token, Some(req.clone())) {
                if let Some(url) = j["url"].as_str().filter(|u| u.starts_with("http")) {
                    log_line(&format!("cloud: echo cloud link for {rel} (share copy from before)"));
                    return Ok((url.to_string(), key, j["expires"].as_u64().unwrap_or(0), req));
                }
            }
        }
        // the boxes say what's going on ("Downloading from Google Drive to make a share copy… N%",
        // "Converting AV1 to H.264…"); a failed download is a clear error and leaves nothing behind
        let others: Vec<_> = cfg.cloud_accounts.iter().filter(|a| a.provider != "echocloud").collect();
        let lp = cloudsave::LinkProg::begin(rel, if others.len() == 1 { cloud_name(&others[0].provider) } else { "the cloud" });
        let mut fetched = None;
        let src = if local.exists() { local } else {
            // only in a cloud: fetch it next to the share copies, just for this
            let tmp = self.fetch_for_share(rel, &lp, progress, 0.0, 0.3)?;
            fetched = Some(tmp.clone());
            tmp
        };
        let at = if fetched.is_some() { 0.3 } else { 0.0 };
        progress(at);
        let copy = self.share_copy(&src, &|f| { lp.stage("convert", f); progress(at + f * (0.45 - at)); });
        lp.stage("send", 0.0);
        let copy = match copy { Ok(c) => c, Err(e) => { if let Some(f) = &fetched { let _ = fs::remove_file(f); } return Err(e); } };
        let up = self.ec_put(&copy, &key, &|f| progress(0.45 + f * 0.55));
        let logo = super::wmark::in_picture(&src);
        if let Some(f) = &fetched { let _ = fs::remove_file(f); }
        if fetched.is_some() && copy != src { let _ = fs::remove_file(&copy); }
        up?;
        let mut req = serde_json::json!({ "path": key, "days": days });
        self.share_preview(rel, &mut req);
        if fetched.is_some() {
            // it isn't on this PC, but it was a moment ago
            if logo { req["wm"] = "off".into(); }
            req["wm_seen"] = true.into();
        }
        let j = ec_call(&ec_api(&cfg), "POST", "/share", &cfg.ec_token, Some(req.clone()))?;
        let url = j["url"].as_str().unwrap_or("").to_string();
        if !url.starts_with("http") { return Err("Echo Cloud didn't return a link".into()); }
        log_line(&format!("cloud: echo cloud link for {rel} (share copy)"));
        Ok((url, key, j["expires"].as_u64().unwrap_or(0), req))
    }

    fn share_preview(&self, rel: &str, req: &mut serde_json::Value) {
        let stem = Path::new(rel).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        req["title"] = serde_json::json!(stem.replacen(" (Echo)", "", 1));   // the share page has its own Echo branding
        let cfg = self.settings();
        let local = self.clips_dir().join(rel);
        let inside = super::wmark::in_picture(&local);
        let wm = if cfg.share_watermark && !inside { super::wmark::tag(&cfg.watermark_style, 100) } else { "off".into() };
        req["wm"] = serde_json::json!(wm);
        req["wm_seen"] = local.exists().into(); // the file was asked: the server doesn't go by the name
        req["wm_size"] = super::wmark::size(cfg.watermark_size).into();
        let tdir = self.thumbs_dir();
        if let Some(d) = fs::read_to_string(tdir.join(format!("{stem}.dur"))).ok().and_then(|s| s.trim().parse::<f64>().ok()) {
            req["duration"] = serde_json::json!(d);
        }
        let mut jpg: Option<Vec<u8>> = None;
        if local.exists() {
            let mut size = None;
            if let Ok(o) = hidden("ffprobe").args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height,avg_frame_rate,bit_rate", "-of", "default=nw=1"])
                .arg(&local).output() {
                let f = clip_facts(&String::from_utf8_lossy(&o.stdout));
                if f.w > 0 && f.h > 0 { req["width"] = f.w.into(); req["height"] = f.h.into(); size = Some((f.w, f.h)); }
                // the share page's "Recorded in" line
                if f.fps > 0 { req["fps"] = f.fps.into(); }
                if f.kbps > 0 { req["kbps"] = f.kbps.into(); }
            }
            let tmp = std::env::temp_dir().join(format!("echo_share_{}.jpg", std::process::id()));
            // the clip's own thumbnail moment ("Use as thumbnail" in the player), else 1 s in
            let share_at = self.thumb_time(&stem).map_or_else(|| super::wmark::still_at(inside, req["duration"].as_f64()).to_string(), |t| format!("{t:.3}"));
            let still = |graph: Option<String>| -> bool {
                let mut c = ffmpeg();
                c.args(["-hide_banner", "-loglevel", "error", "-y", "-ss", &share_at, "-i"]).arg(&local).args(["-frames:v", "1"]);
                match graph {
                    Some(g) => { c.args(["-filter_complex", &g]); }
                    None => { c.args(["-vf", "scale='min(1280,iw)':-2"]); }
                }
                c.args(["-q:v", "5"]).arg(&tmp).stdout(Stdio::null()).stderr(Stdio::null()).status().map_or(false, |s| s.success())
            };
            // the preview image (Discord shows it before the video plays) gets the logo in the same spot as the page;
            // reverse = the APNG's last frame (the finished logo) comes first
            let logo = Self::watermark_file(&wm).zip(size.filter(|s| s.0 > 0 && s.1 > 0)).map(|(p, (w, h))| {
                let tw = w.min(1280);
                let th = ((h as f64 * tw as f64 / w as f64 / 2.0).round() as u32 * 2).max(2);
                let lh = super::wmark::height(th, cfg.watermark_size, 12);
                let m = ((th as f64 * 0.025).round() as u32).max(4);
                format!("[0:v]scale={tw}:{th}[v];movie='{}':f=apng,reverse,format=rgba,scale=-1:{lh}[l];[v][l]overlay=W-w-{m}:H-h-{m}", ff_path(&p))
            });
            let ok = (logo.is_some() && still(logo)) || still(None);
            if ok { jpg = fs::read(&tmp).ok(); }
            let _ = fs::remove_file(&tmp);
        }
        if jpg.as_ref().map_or(true, |b| b.len() > 280_000) {
            jpg = fs::read(tdir.join(format!("{stem}.jpg"))).ok();
        }
        if let Some(b) = jpg.filter(|b| b.len() <= 280_000) {
            req["thumb"] = serde_json::json!(base64(&b));
        }
    }

    /// A link to the cloud copy (pCloud / MEGA / Filen public link); copied to the clipboard by the caller.
    /// `days`: this link's lifetime (None = the default from Settings → Sharing, 0 = never expires).
    pub(super) fn links(&self) -> std::collections::BTreeMap<String, LinkEntry> {
        super::listfile::read(&self.thumbs_dir().join("links.json"))
    }

    pub(super) fn save_links(&self, m: &std::collections::BTreeMap<String, LinkEntry>) {
        super::listfile::save(&self.thumbs_dir().join("links.json"), &serde_json::to_string(m).unwrap_or_default());
    }

    /// The server gave this link (`key`) new days. Gone meanwhile, or another link now: nothing changes.
    pub fn link_expires(&self, rel: &str, key: &str, expires: u64) {
        let _held = super::statelock::hold();
        let mut m = self.links();
        if let Some(e) = m.get_mut(rel).filter(|e| e.key == key) {
            e.expires = expires;
            self.save_links(&m);
        }
    }

    /// The clip's link must not be handed out again (stopped sharing, deleted, moved, signed out…).
    pub fn forget_link(&self, rel: &str) {
        let held = super::statelock::hold();
        let mut m = self.links();
        if let Some(e) = m.remove(rel) {
            self.save_links(&m);
            drop(held);
            // its share copy in your own cloud goes too (no orphans)
            if !e.own.is_empty() { self.drop_own_copy(&e.own); }
        }
    }

    /// Size + change time of the clip (or its cloud copy): a link made for an older version isn't reused.
    pub(super) fn link_sig(&self, rel: &str) -> String {
        let local = self.clips_dir().join(rel);
        if let Ok(md) = fs::metadata(&local) {
            let t = md.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
            return format!("{}:{t}", md.len());
        }
        self.cloud_state().files.iter().find(|f| f.rel == rel).map(|f| format!("c{}", f.size)).unwrap_or_default()
    }

    fn remember_link(&self, rel: &str, url: &str, key: &str, days: u32, expires: u64, req: &serde_json::Value) {
        let mut meta = req.clone();
        if let Some(o) = meta.as_object_mut() { o.remove("thumb"); o.remove("path"); o.remove("days"); }
        let own = meta.as_object_mut().and_then(|o| o.remove("own_copy")).and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
        let e = LinkEntry { url: url.into(), key: key.into(), days, expires, wm: share_wm(&self.settings()), sig: self.link_sig(rel), meta, own: own.clone() };
        let held = super::statelock::hold();
        let mut m = self.links();
        // the share-link file names expire anyway; keep the list small
        let now = now_unix();
        // an expired link's share copy in your own cloud goes with it (not the one just made)
        let gone: Vec<String> = m.values().filter(|v| v.expires != 0 && v.expires <= now && !v.own.is_empty() && v.own != own).map(|v| v.own.clone()).collect();
        m.retain(|_, v| v.expires == 0 || v.expires > now);
        // a link made again for the same clip whose copy went to another place (renamed clip / other cloud): the old copy goes
        if let Some(old) = m.get(rel) { if !old.own.is_empty() && old.own != own { self.drop_own_copy(&old.own); } }
        m.insert(rel.to_string(), e);
        self.save_links(&m);
        drop(held);
        if !gone.is_empty() { std::thread::spawn(move || for p in gone { let _ = cloudsave::own_copy_delete(&p); }); }
    }

    /// The link Echo made before, when it still works (same clip, same watermark, not expired or removed).
    /// Only the lifetime is different: Echo Cloud changes it on the same link.
    fn reuse_link(&self, rel: &str, days: u32) -> Result<String, bool> {
        let Some(e) = self.links().get(rel).cloned() else { return Err(false) };
        let cfg = self.settings();
        let ok = (e.expires == 0 || e.expires > now_unix() + 3600) && e.sig == self.link_sig(rel) && e.wm == share_wm(&cfg)
            && (e.key.is_empty() || !cfg.ec_token.is_empty());
        // Echo Cloud links: ask the server whether the link still plays (taken down / removed elsewhere -> make a new one).
        // No internet: hand out the known link anyway.
        let alive = ok && (e.key.is_empty() || match crate::net::request("HEAD", &format!("{}.mp4", e.url), vec![], None, 8) {
            Ok((code, _)) => code < 400,
            Err(_) => true,
        });
        if !alive {
            // read again after the check over the network, under the lock: other links may have changed meanwhile
            let held = super::statelock::hold();
            let mut m = self.links();
            m.remove(rel);
            self.save_links(&m);
            drop(held);
            // an expired own-cloud link's share copy goes (a changed clip's new copy goes to the same
            // place and replaces it)
            if !e.own.is_empty() && e.expires != 0 && e.expires <= now_unix() + 3600 { self.drop_own_copy(&e.own); }
            return Err(true);
        }
        if e.days == days {
            log_line(&format!("cloud: same link as before for {rel}"));
            return Ok(e.url);
        }
        // a link that came back from the account (linkback.rs) has no page details: made again in full
        if e.key.is_empty() || e.meta.is_null() { return Err(false); }
        let mut req = e.meta.clone();
        if !req.is_object() { req = serde_json::json!({}); }
        req["path"] = serde_json::json!(e.key);
        req["days"] = serde_json::json!(days);
        match ec_call(&ec_api(&cfg), "POST", "/share", &cfg.ec_token, Some(req.clone())) {
            Ok(j) if j["url"].as_str() == Some(e.url.as_str()) => {
                self.remember_link(rel, &e.url, &e.key, days, j["expires"].as_u64().unwrap_or(0), &req);
                log_line(&format!("cloud: same link for {rel}, new lifetime {days} days"));
                Ok(e.url)
            }
            _ => { self.forget_link(rel); Err(true) }
        }
    }

    pub fn cloud_link(&self, rel: &str, days: Option<u32>, progress: &dyn Fn(f64)) -> Result<String, String> {
        let days = days.map(|d| d.min(3650)).unwrap_or_else(|| self.settings().link_days);
        // pressed "Copy share link" before: the same link again (in well under a second)
        let stale = match self.reuse_link(rel, days) {
            Ok(u) => { progress(1.0); return Ok(u); }
            Err(stale) => stale,
        };
        let (url, key, exp, req) = self.cloud_link_new(rel, days, progress, stale)?;
        self.remember_link(rel, &url, &key, days, exp, &req);
        Ok(url)
    }

    /// Make the link (Echo Cloud: the same link comes back for the same file; other clouds: a new one).
    /// Returns (link, Echo Cloud object or "", expires, what the share page shows).
    fn cloud_link_new(&self, rel: &str, days: u32, progress: &dyn Fn(f64), stale: bool) -> Result<(String, String, u64, serde_json::Value), String> {
        let exp = format!("{days}d");
        let mut args = vec!["link"];
        if days > 0 {
            args.extend(["--expire", exp.as_str()]);
        }
        // the union remote can't make links: ask the account that holds the file
        let cp = self.cpath(rel);
        let mut r = remote(&cp);
        let cfg = self.settings();
        // share copy (an AV1 clip): an H.264 copy goes to Echo Cloud, so the link plays everywhere
        let has_ec = cfg.cloud_accounts.iter().any(|a| a.provider == "echocloud") && !cfg.ec_token.is_empty();
        let local = self.clips_dir().join(rel);
        // 10 Nov 2026: the link would play an AV1 file (the clip on this PC that isn't
        // uploaded yet, or the cloud's file - also a cloud-only clip): it plays an H.264 share copy instead. A cloud
        // that already has Echo's H.264 copy (Echo Cloud's smaller copy, old AV1 uploads) is linked as it is.
        let needs_copy = self.link_needs_h264(rel, &local);
        let mut refused: Option<String> = None; // why Echo Cloud didn't make the link
        if has_ec && needs_copy {
            match self.link_via_copy(rel, days, progress, !stale) {
                Ok(r) => return Ok(r),
                Err(e) if e.contains("full") => {
                    log_line(&format!("cloud: no room for a share copy ({e}) - linking the clip itself"));
                    refused = Some(e);
                }
                Err(e) => return Err(e),
            }
        }
        // own clouds only (10 Nov 2026): they keep the AV1 original, so the link plays an
        // H.264 share copy next to it
        if !has_ec && needs_copy {
            if let Some(r) = self.link_via_own_copy(rel, &local, days, progress)? { return Ok(r); }
        }
        // Echo Cloud first and without a listing: the server checks the clip itself and answers in ~1 s
        // (looking the file up in e.g. a big Google Drive first took up to a minute)
        if has_ec {
            let key = format!("Echo/{}", cp.trim_start_matches('/'));
            let mut req = serde_json::json!({ "path": key, "days": days });
            self.share_preview(rel, &mut req);
            match ec_call(&ec_api(&cfg), "POST", "/share", &cfg.ec_token, Some(req.clone())) {
                Ok(j) => {
                    let url = j["url"].as_str().unwrap_or("").to_string();
                    if url.starts_with("http") {
                        log_line(&format!("cloud: echo cloud link for {rel}"));
                        return Ok((url, key, j["expires"].as_u64().unwrap_or(0), req));
                    }
                }
                // only on another cloud (e.g. Google Drive): copy it to Echo Cloud, so the link plays in Discord
                Err(e) if e.contains("isn't in Echo Cloud") => match self.link_via_copy(rel, days, progress, !stale) {
                    Ok(r) => return Ok(r),
                    Err(e2) => {
                        log_line(&format!("cloud: couldn't copy {rel} to Echo Cloud for a link ({e2}) - using the other cloud's link"));
                        refused = Some(e2);
                    }
                },
                Err(e) => return Err(format!("Couldn't make a link: {e}")),
            }
        }
        let mut holder = None;
        for a in cfg.cloud_accounts.iter().filter(|a| a.provider != "echocloud") {
            let p = acc_path(a, &format!("Echo/{}", cp.trim_start_matches('/')));
            if rclone_out(&["lsjson", &p]).map_or(false, |j| j.contains("\"Path\"")) {
                r = p;
                holder = Some(a.clone());
                break;
            }
        }
        // 10 Nov 2026: the link plays a share copy next to the clip (a copy inside the cloud, nothing
        // downloaded), so "Stop sharing" / expiry / deleting the clip can end it - Google Drive links can't be
        // switched off from Echo, and they never expire. A cloud that can't copy by itself: the clip's own link.
        if let Some(acc) = &holder {
            let own = self.link_via_server_copy(rel, acc, &r, days, progress);
            if let Some(x) = own.map_err(|e| super::ownserver::why_no_link(e, refused.as_deref()))? { return Ok(x); }
        }
        args.push(r.as_str());
        let url = rclone_out(&args).map_err(|e| super::ownserver::why_no_link(super::ownserver::no_link(&e), refused.as_deref()))?.trim().lines().last().unwrap_or("").to_string();
        if !url.starts_with("http") {
            return Err("This cloud didn't return a link".into());
        }
        log_line(&format!("cloud: link for {rel}"));
        let exp = if days > 0 { now_unix() + days as u64 * 86400 } else { 0 };
        Ok((url, String::new(), exp, serde_json::json!({})))
    }
}

#[cfg(test)]
mod clip_facts_tests {
    use super::*;

    #[test]
    fn size_speed_and_bitrate_are_read() {
        assert_eq!(clip_facts("width=2560\nheight=1440\navg_frame_rate=57000/479\nbit_rate=45210000\n"), ClipFacts { w: 2560, h: 1440, fps: 120, kbps: 45210 });
        assert_eq!(clip_facts("width=1280\r\nheight=720\r\navg_frame_rate=30000/1001\r\nbit_rate=N/A\r\n"), ClipFacts { w: 1280, h: 720, fps: 30, kbps: 0 }, "Windows line ends");
        // a game that only drew 47 pictures a second: that number, not the setting
        assert_eq!(clip_facts("avg_frame_rate=47/1\n").fps, 47);
        assert_eq!(clip_facts("avg_frame_rate=0/0\n"), ClipFacts::default());
        assert_eq!(clip_facts(""), ClipFacts::default());
    }
}
