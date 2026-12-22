//! Echo Cloud, the account side: the server address and calls (`ec_call`), sign-in keys and their refresh, plan and
//! space left, Premium, the profile and avatar, share view counts, the list of files in Echo Cloud and deleting files
//! or the account. Uploads and share links stay in recorder.rs; the smaller copies are cloudsave.rs. A child module of
//! recorder.rs: the same `impl Recorder`, and it sees the recorder's private helpers.

use super::*;

/// One file in Echo Cloud for Settings → Cloud → "Manage Echo Cloud space".
#[derive(Serialize, Clone, Default)]
pub struct EcFile {
    /// where it is under Echo/ in Echo Cloud ("2026/11 - November/06 - Friday/Valorant/x.mp4")
    pub path: String,
    /// path as on the PC ("Valorant/x.mp4")
    pub rel: String,
    pub name: String,
    pub folder: String,
    pub size: u64,
    pub modified: u64,
    /// the same clip (same size) is on this PC
    pub local: bool,
    /// a share copy (Echo/.shared/…) that only exists for a link - deleting it ends that link
    pub copy: bool,
}

const EC_API_DEFAULT: &str = "https://echoclip.link";

pub(super) struct EcState {
    api: String,
    token: String,
    /// rclone remote name (acc_N)
    acc: String,
    /// when the current keys expire (unix s); 0 = get keys first
    exp: u64,
    /// over the quota: keys only read
    read_only: bool,
    /// bytes in Echo Cloud and the plan's size (from the server; `used` also counts our own uploads since then).
    /// Echo pauses uploads that wouldn't fit instead of relying on the server alone. 0 quota = not known yet.
    used: u64,
    quota: u64,
}

pub(super) static EC: Mutex<Option<EcState>> = Mutex::new(None);

/// has the account Echo Premium? 0 = not known yet, 1 = no, 2 = yes
static EC_PREMIUM: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// None = the server wasn't asked yet
pub fn ec_premium() -> Option<bool> {
    match EC_PREMIUM.load(Ordering::Relaxed) { 0 => None, n => Some(n == 2) }
}
/// for tests: what the server said about the plan
#[cfg(test)]
pub(crate) fn set_ec_premium(on: bool) { EC_PREMIUM.store(1 + on as u8, Ordering::Relaxed); }

/// new keys were written: the streaming server must restart to use them
pub(super) static EC_NEW_KEYS: AtomicBool = AtomicBool::new(false);

pub(super) fn ec_api(cfg: &crate::settings::Settings) -> String {
    let a = std::env::var("ECHO_CLOUD_API").ok().filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| if cfg.ec_api.trim().is_empty() { EC_API_DEFAULT.to_string() } else { cfg.ec_api.trim().to_string() });
    a.trim_end_matches('/').to_string()
}

/// Call the Echo Cloud server (JSON in and out). Server errors come back as Err(message).
pub(super) fn ec_call(api: &str, method: &str, path: &str, token: &str, body: Option<serde_json::Value>) -> Result<serde_json::Value, String> {
    let mut h = vec![("content-type".to_string(), "application/json".to_string())];
    if !token.is_empty() {
        h.push(("authorization".into(), format!("Bearer {token}")));
    }
    let (code, json) = match crate::net::request(method, &format!("{api}{path}"), h, body.map(|b| b.to_string()), 30) {
        Ok(r) => r,
        Err(e) => {
            // log why (DNS, TLS, timeout…)
            log_line(&format!("echo cloud: {api}{path} unreachable: {e}"));
            return Err("Couldn't reach Echo Cloud. Check your internet.".into());
        }
    };
    let json = json.as_str();
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or(serde_json::Value::Null);
    if let Some(e) = v["error"].as_str() {
        return Err(e.to_string());
    }
    if code >= 300 {
        return Err(format!("Echo Cloud answered {code}"));
    }
    // both answers say what the account has
    if path.starts_with("/me") || path == "/creds" {
        if let Some(p) = v["premium"].as_bool().or(v["paid"].as_bool()) { EC_PREMIUM.store(1 + p as u8, Ordering::Relaxed); }
    }
    Ok(v)
}

/// Put fresh keys into the rclone remote.
fn ec_apply(acc: &str, j: &serde_json::Value) -> Result<(), String> {
    let g = |k: &str| j[k].as_str().unwrap_or("").to_string();
    let (id, secret, tok) = (g("access_key_id"), g("secret_access_key"), g("session_token"));
    if id.is_empty() || secret.is_empty() {
        return Err("Echo Cloud sent no storage keys".into());
    }
    let o = rclone_cmd_raw()?.args(["config", "update", acc, "access_key_id", &id, "secret_access_key", &secret, "session_token", &tok])
        .stdout(Stdio::null()).stderr(Stdio::piped()).output().map_err(err)?;
    if !o.status.success() {
        return Err(format!("couldn't save the Echo Cloud keys: {}", String::from_utf8_lossy(&o.stderr).trim()));
    }
    Ok(())
}

/// Renew the keys when they run out in the next 10 minutes (called before every rclone command).
pub(super) fn ec_ensure() {
    let mut g = EC.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = g.as_mut() else { return };
    if s.exp > now_unix() + 600 {
        return;
    }
    match ec_call(&s.api, "POST", "/creds", &s.token, Some(serde_json::json!({}))) {
        Ok(j) => match ec_apply(&s.acc, &j) {
            Ok(()) => {
                s.exp = j["expires"].as_u64().unwrap_or(now_unix() + 3600);
                s.read_only = j["read_only"].as_bool().unwrap_or(false);
                s.used = j["used"].as_u64().unwrap_or(s.used);
                s.quota = j["quota"].as_u64().unwrap_or(s.quota);
                EC_NEW_KEYS.store(true, Ordering::Relaxed);
                log_line(&format!("echo cloud: new storage keys{}", if s.read_only { " (read only - over the quota)" } else { "" }));
            }
            Err(e) => { log_line(&format!("echo cloud: {e}")); s.exp = now_unix() + 660; }
        },
        Err(e) => {
            log_line(&format!("echo cloud: no new keys: {e}"));
            // don't ask again on every rclone call: retry in a minute
            s.exp = now_unix() + 660;
        }
    }
}

/// Point the key renewal at the current Echo Cloud account (after start, sign-in, removal).
pub(super) fn ec_sync_state(cfg: &crate::settings::Settings, exp: u64) {
    let acc = cfg.cloud_accounts.iter().find(|a| a.provider == "echocloud");
    let mut g = EC.lock().unwrap_or_else(|e| e.into_inner());
    *g = match acc {
        Some(a) if !cfg.ec_token.is_empty() => Some(EcState { api: ec_api(cfg), token: cfg.ec_token.clone(), acc: format!("acc_{}", a.id), exp, read_only: false, used: 0, quota: 0 }),
        _ => None,
    };
}

/// The plan got bigger (paid) while the keys were read-only: get new keys on the next cloud command.
pub(super) fn ec_room_again(used: u64, total: u64) {
    if let Ok(mut g) = EC.lock() {
        if let Some(s) = g.as_mut() {
            if s.read_only && used < total { s.read_only = false; s.exp = 0; }
            if total > 0 { s.used = used; s.quota = total; }
        }
    }
}

/// Free space left in Echo Cloud as far as Echo knows (None = not known yet).
pub(super) fn ec_space_left() -> Option<u64> {
    EC.lock().ok().and_then(|g| g.as_ref().and_then(|s| (s.quota > 0).then(|| s.quota.saturating_sub(s.used))))
}

/// Count an upload against the space left until the server's next number arrives.
pub(super) fn ec_add_used(bytes: u64) {
    if let Ok(mut g) = EC.lock() {
        if let Some(s) = g.as_mut() { s.used = s.used.saturating_add(bytes); }
    }
}

pub(super) fn ec_full() -> bool {
    EC.lock().map(|g| g.as_ref().map_or(false, |s| s.read_only)).unwrap_or(false)
}

/// what the server knows about the links of this PC's clips
#[derive(Default)]
pub struct ShareNews {
    /// clip name (no .mp4) -> views
    pub views: std::collections::BTreeMap<String, u64>,
    pub names: Vec<SiteName>,
    /// links that were ended on echoclip.link; Echo forgot them just now
    pub ended: usize,
}

/// The clips whose link is on the server's list of links that are gone. Only links Echo Cloud made (they have a key) and
/// only the link the clip has right now: one shared again in the meantime has a new id.
fn ended_links(links: &std::collections::BTreeMap<String, super::LinkEntry>, gone: &serde_json::Value) -> Vec<String> {
    let gone: Vec<&str> = gone.as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect();
    links.iter().filter(|(_, e)| !e.key.is_empty() && id_in(&e.url).is_some_and(|id| gone.contains(&id))).map(|(rel, _)| rel.clone()).collect()
}
/// the id in ".../s/<id>"
fn id_in(url: &str) -> Option<&str> {
    url.split("/s/").nth(1)?.split(['?', '#', '.']).next().filter(|id| !id.is_empty())
}

/// a shared clip's title that was typed on echoclip.link
pub struct SiteName {
    /// the clip ("Valorant/x.mp4")
    pub rel: String,
    /// the link
    pub id: String,
    pub title: String,
    /// when it was typed (unix s)
    pub at: u64,
}

impl Recorder {
    /// Echo Cloud sign-in step 1: email the 6-digit code.
    pub fn echocloud_start(&self, email: &str) -> Result<(), String> {
        let email = email.trim().to_lowercase();
        if email.is_empty() { return Err("Enter your email".into()); }
        ec_call(&ec_api(&self.settings()), "POST", "/auth/start", "", Some(serde_json::json!({ "email": email }))).map(|_| ())
    }

    /// Echo Cloud plans for sale (the server reads them from Polar).
    pub fn echocloud_plans(&self) -> Result<serde_json::Value, String> {
        let v = ec_call(&ec_api(&self.settings()), "GET", "/plans", "", None)?;
        Ok(v["plans"].clone())
    }

    /// Open the checkout for a plan in the browser (already paying: the page to change or cancel it).
    pub fn echocloud_checkout(&self, product_id: &str) -> Result<(), String> {
        let cfg = self.settings();
        if cfg.ec_token.is_empty() { return Err("Sign in to Echo Cloud first".into()); }
        let j = ec_call(&ec_api(&cfg), "POST", "/checkout", &cfg.ec_token, Some(serde_json::json!({ "product_id": product_id })))?;
        log_line("echo cloud: opened the checkout");
        open_web(j["url"].as_str().unwrap_or(""))
    }

    /// Can this account pay with crypto? While it isn't open for everybody, only the owner can. No answer = no.
    pub fn echocloud_coin(&self) -> bool {
        let cfg = self.settings();
        ec_call(&ec_api(&cfg), "GET", "/coin", &cfg.ec_token, None).is_ok_and(|j| j["open"] == true || j["owner"] == true)
    }

    /// Open the page to pay for a plan: Polar's by card (the choice was made here, so the website doesn't ask again),
    /// or NOWPayments' with crypto.
    pub fn echocloud_buy(&self, product_id: &str, gb: u64, year: bool, coin: bool) -> Result<(), String> {
        let cfg = self.settings();
        if cfg.ec_token.is_empty() { return Err("Sign in to Echo Cloud first".into()); }
        let (path, body) = if coin {
            ("/coin/plan", serde_json::json!({ "gb": gb, "interval": if year { "year" } else { "month" } }))
        } else {
            ("/checkout", serde_json::json!({ "product_id": product_id, "way": "card" }))
        };
        let j = ec_call(&ec_api(&cfg), "POST", path, &cfg.ec_token, Some(body))?;
        log_line(if coin { "echo cloud: opened the crypto payment" } else { "echo cloud: opened the checkout" });
        open_web(j["url"].as_str().unwrap_or(""))
    }

    /// Open the subscription page (change plan, cancel, invoices, card).
    pub fn echocloud_manage(&self) -> Result<(), String> {
        let cfg = self.settings();
        if cfg.ec_token.is_empty() { return Err("Sign in to Echo Cloud first".into()); }
        let j = ec_call(&ec_api(&cfg), "POST", "/portal", &cfg.ec_token, Some(serde_json::json!({})))?;
        open_web(j["url"].as_str().unwrap_or(""))
    }

    /// Plan + usage of the signed-in Echo Cloud account.
    /// Echo profile (echoclip.link/u/<name>): only these Echo Cloud calls are allowed from the window
    pub fn ec_profile(&self, method: &str, path: &str, body: Option<serde_json::Value>) -> Result<serde_json::Value, String> {
        const OK: [(&str, &str); 9] = [("GET", "/profile/me"), ("POST", "/profile"), ("POST", "/profile/pin"), ("POST", "/profile/delete"),
            ("POST", "/follow"), ("POST", "/profile/avatar"), ("POST", "/profile/look"), ("POST", "/auth/hand"), ("POST", "/discord/unlink")];
        if !OK.contains(&(method, path)) {
            return Err("not allowed".into());
        }
        let cfg = self.settings();
        if cfg.ec_token.is_empty() {
            return Err("Sign in to Echo Cloud first (Settings → Cloud)".into());
        }
        ec_call(&ec_api(&cfg), method, path, &cfg.ec_token, body)
    }

    /// Profile picture: any picture (first frame of a GIF) -> 256x256 JPEG, centre crop -> Echo Cloud
    pub fn profile_avatar(&self, path: &str) -> Result<serde_json::Value, String> {
        let tmp = std::env::temp_dir().join(format!("echo-avatar-{}.jpg", std::process::id()));
        let ok = ffmpeg()
            .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(path)
            .args(["-vf", "scale=256:256:force_original_aspect_ratio=increase,crop=256:256", "-frames:v", "1", "-q:v", "4"])
            .arg(&tmp)
            .stdout(Stdio::null()).stderr(Stdio::null()).status().map_err(err)?.success();
        let bytes = fs::read(&tmp);
        let _ = fs::remove_file(&tmp);
        let bytes = match (ok, bytes) {
            (true, Ok(b)) if !b.is_empty() => b,
            _ => return Err("Couldn't read that picture - try a PNG or JPG".into()),
        };
        self.ec_profile("POST", "/profile/avatar", Some(serde_json::json!({ "img": base64(&bytes) })))
    }

    /// How often each shared clip was watched on its share page: {clip name (no .mp4): views}. Only Echo Cloud
    /// links (echoclip.link/s/<id>) count; other clouds' links can't be counted.
    pub fn share_views(&self) -> Result<std::collections::BTreeMap<String, u64>, String> {
        self.share_news().map(|n| n.views)
    }

    /// The same, with the titles that were typed on the site, and how many links were ended there
    pub fn share_news(&self) -> Result<ShareNews, String> {
        let cfg = self.settings();
        let mut out = ShareNews::default();
        if cfg.ec_token.is_empty() {
            return Ok(out);
        }
        let now = now_unix();
        let ids: Vec<(String, String, String)> = self.links().into_iter()
            .filter(|(_, e)| e.expires == 0 || e.expires > now)
            .filter_map(|(rel, e)| {
                let id = id_in(&e.url)?.to_string();
                let stem = Path::new(&rel).file_stem()?.to_string_lossy().to_string();
                Some((stem, id, rel))
            }).collect();
        if ids.is_empty() {
            return Ok(out);
        }
        let v = ec_call(&ec_api(&cfg), "POST", "/shares/views", &cfg.ec_token,
            Some(serde_json::json!({ "ids": ids.iter().map(|(_, i, _)| i.clone()).collect::<Vec<_>>() })))?;
        let ended = ended_links(&self.links(), &v["gone"]);
        for rel in &ended {
            self.forget_link(rel);
            log_line(&format!("cloud: {rel}'s link was ended on the website - it isn't shared any more"));
        }
        out.ended = ended.len();
        for (stem, id, rel) in ids {
            if let Some(n) = v["views"][&id].as_u64() {
                *out.views.entry(stem).or_insert(0) += n;
            }
            let typed = &v["names"][&id];
            if let (Some(title), Some(at)) = (typed["title"].as_str(), typed["at"].as_u64()) {
                out.names.push(SiteName { rel, id, title: title.into(), at });
            }
        }
        Ok(out)
    }

    pub fn echocloud_me(&self) -> Result<serde_json::Value, String> {
        let cfg = self.settings();
        if cfg.ec_token.is_empty() { return Err("Sign in to Echo Cloud first".into()); }
        ec_call(&ec_api(&cfg), "GET", "/me?fresh=1", &cfg.ec_token, None)
    }

    pub(super) fn ec_sign_out(&self) {
        let cfg = self.settings();
        EC_PREMIUM.store(0, Ordering::Relaxed);
        if !cfg.ec_token.is_empty() {
            let _ = ec_call(&ec_api(&cfg), "POST", "/auth/logout", &cfg.ec_token, Some(serde_json::json!({})));
        }
        let mut c = self.cfg.lock().unwrap();
        c.ec_token.clear();
        let _ = c.save();
    }

    /// The Echo Cloud account (signed in) or an error for the UI.
    fn ec_account(&self) -> Result<crate::settings::CloudAccount, String> {
        let cfg = self.settings();
        match cfg.cloud_accounts.iter().find(|a| a.provider == "echocloud") {
            Some(a) if !cfg.ec_token.is_empty() => Ok(a.clone()),
            _ => Err("Sign in to Echo Cloud first".into()),
        }
    }

    /// Everything in Echo Cloud (clips + share copies), newest first, with the account's use and plan.
    pub fn echocloud_files(&self) -> Result<serde_json::Value, String> {
        let acc = self.ec_account()?;
        ec_ensure();
        let j = match rclone_out(&["lsjson", "-R", "--files-only", &acc_path(&acc, "Echo")]) {
            Ok(j) => j,
            Err(e) if e.contains("not found") => "[]".into(),
            Err(e) => return Err(format!("Couldn't list Echo Cloud: {e}")),
        };
        let v: Vec<serde_json::Value> = serde_json::from_str(&j).map_err(err)?;
        let root = self.clips_dir();
        let st0 = self.cloud_state();
        let mut files: Vec<EcFile> = v.iter().filter_map(|f| {
            let path = f["Path"].as_str()?.to_string();
            let copy = path.split('/').any(|p| p.starts_with('.'));
            let rel = strip_date(&path);
            let p = Path::new(&rel);
            let size = f["Size"].as_u64().unwrap_or(0);
            let modified = f["ModTime"].as_str().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()).map(|t| t.timestamp().max(0) as u64).unwrap_or(0);
            Some(EcFile {
                name: p.file_stem()?.to_string_lossy().to_string(),
                folder: if copy { String::new() } else { p.parent().map(|x| x.to_string_lossy().to_string()).unwrap_or_default() },
                local: !copy && fs::metadata(root.join(&rel)).map_or(false, |m| self.same_clip(&st0, &rel, size, m.len())),
                size, modified, copy, rel, path,
            })
        }).collect();
        files.sort_by(|a, b| b.modified.cmp(&a.modified));
        // the library's listing should know every Echo Cloud clip (downloads look their path up there)
        let held = super::statelock::hold();
        let mut st = self.cloud_state();
        let mut added = false;
        for f in files.iter().filter(|f| !f.copy && f.rel.to_lowercase().ends_with(".mp4")) {
            if !st.files.iter().any(|x| x.rel == f.rel) {
                st.files.push(CloudFile { rel: f.rel.clone(), path: f.path.clone(), name: f.name.clone(), folder: f.folder.clone(), size: f.size, modified: f.modified, local: f.local });
                added = true;
            }
        }
        if added { self.save_cloud_state(&st); }
        drop(held);
        let me = self.echocloud_me().unwrap_or(serde_json::Value::Null);
        let used: u64 = files.iter().map(|f| f.size).sum();
        log_line(&format!("echo cloud: space manager listed {} files ({:.2} GB)", files.len(), used as f64 / 1e9));
        Ok(serde_json::json!({
            "files": files,
            "used": me["used"].as_u64().unwrap_or(used),
            "quota": me["quota"].as_u64().unwrap_or(0),
            "free_pc": free_space(&root).unwrap_or(0),
        }))
    }

    /// Delete these files (paths under Echo/ from echocloud_files) from Echo Cloud. Clips that are still on this PC
    /// stay there and aren't uploaded again by the background sync. Returns how many were deleted.
    pub fn echocloud_delete_files(&self, paths: &[String]) -> Result<u64, String> {
        self.ec_account()?;
        let cfg = self.settings();
        let paths: Vec<String> = paths.iter().map(|p| p.trim_start_matches('/').to_string())
            .filter(|p| !p.is_empty() && !p.split('/').any(|s| s.is_empty() || s == "..")).collect();
        let mut done: u64 = 0;
        for chunk in paths.chunks(500) {
            let keys: Vec<String> = chunk.iter().map(|p| format!("Echo/{p}")).collect();
            ec_call(&ec_api(&cfg), "POST", "/delete", &cfg.ec_token, Some(serde_json::json!({ "paths": keys })))
                .map_err(|e| if done > 0 { format!("{e} (after {done} were deleted)") } else { e })?;
            done += chunk.len() as u64;
            let root = self.clips_dir();
            let held = super::statelock::hold();
            let mut st = self.cloud_state();
            for p in chunk {
                let rel = strip_date(p);
                if p.split('/').any(|s| s.starts_with('.')) { continue; }
                // the share link of that clip ended with it (unless it plays a share copy)
                if !self.links().get(&rel).map_or(false, |e| e.key.contains("/.shared/")) { self.forget_link(&rel); }
                let only_ec = cfg.cloud_accounts.len() == 1;
                if only_ec { st.files.retain(|f| f.rel != rel); }
                st.keep_remote.remove(&rel);
                if root.join(&rel).exists() { st.no_upload.insert(rel); }
            }
            self.save_cloud_state(&st);
            drop(held);
        }
        if let Ok(mut g) = EC.lock() { if let Some(s) = g.as_mut() { s.exp = 0; } } // fresh keys/usage next time (may not be full anymore)
        log_line(&format!("echo cloud: space manager deleted {done} files"));
        Ok(done)
    }

    /// Delete the Echo Cloud account and everything in it (the server needs the email typed as confirmation).
    pub fn echocloud_delete_account(&self, confirm: &str) -> Result<(), String> {
        let cfg = self.settings();
        if cfg.ec_token.is_empty() { return Err("Not signed in to Echo Cloud".into()); }
        for _ in 0..200 {
            let j = ec_call(&ec_api(&cfg), "POST", "/account/delete", &cfg.ec_token, Some(serde_json::json!({ "confirm": confirm })))?;
            if j["done"].as_bool().unwrap_or(false) {
                log_line("echo cloud: account deleted");
                if let Some(a) = cfg.cloud_accounts.iter().find(|a| a.provider == "echocloud") {
                    let _ = self.cloud_remove_account(a.id);
                }
                return Ok(());
            }
        }
        Err("Deleting is taking long - try again, it continues where it stopped".into())
    }
}

/// "Continue with Discord" (3 Dec 2026): Echo keeps a secret, the browser gets only its SHA-256, and Echo asks
/// /auth/discord/poll with the secret until the server has a session for it. The token never passes the browser.
fn discord_secret() -> Result<(String, String), String> {
    use ring::rand::SecureRandom;
    let mut b = [0u8; 32];
    ring::rand::SystemRandom::new().fill(&mut b).map_err(|_| "Couldn't make a sign-in key".to_string())?;
    let hex = |x: &[u8]| x.iter().map(|v| format!("{v:02x}")).collect::<String>();
    let secret = hex(&b);
    let hash = hex(ring::digest::digest(&ring::digest::SHA256, secret.as_bytes()).as_ref());
    Ok((secret, hash))
}

/// the poll's answer: Some((token, email)) once signed in, None while the browser isn't done
fn discord_answer(v: &serde_json::Value) -> Option<(String, String)> {
    let token = v["token"].as_str().filter(|t| t.len() >= 32 && t.chars().all(|c| c.is_ascii_hexdigit()))?;
    Some((token.to_string(), v["email"].as_str().unwrap_or("").trim().to_lowercase()))
}

impl Recorder {
    /// Discord sign-in: (the secret to poll with, its hash for the browser), made here without the server, so the
    /// waiting box can show the code (discord_signin::code) at once
    pub fn echocloud_discord_keys(&self) -> Result<(String, String), String> {
        discord_secret()
    }

    /// Discord sign-in step 1: the address to open in the browser, for the hash from echocloud_discord_keys
    pub fn echocloud_discord_begin(&self, hash: &str) -> Result<String, String> {
        let api = ec_api(&self.settings());
        if !ec_call(&api, "GET", "/auth/discord/ready", "", None)?["ready"].as_bool().unwrap_or(false) {
            return Err("Signing in with Discord isn't available yet. Use your email for now.".into());
        }
        Ok(format!("{api}/auth/discord?app={hash}"))
    }

    /// Discord sign-in step 2, every few seconds: Some((token, email)) once the browser is done
    pub fn echocloud_discord_poll(&self, secret: &str) -> Result<Option<(String, String)>, String> {
        let v = ec_call(&ec_api(&self.settings()), "POST", "/auth/discord/poll", "", Some(serde_json::json!({ "secret": secret })))?;
        Ok(discord_answer(&v))
    }
}

#[cfg(test)]
mod discord_tests {
    use super::{discord_answer, discord_secret};
    use serde_json::json;
    #[test]
    fn the_browser_gets_only_the_hash() {
        let (s, h) = discord_secret().unwrap();
        assert_eq!((s.len(), h.len()), (64, 64));
        assert_ne!(s, h);
    }
    #[test]
    fn waiting_until_a_real_token_comes() {
        assert_eq!(discord_answer(&json!({ "waiting": true })), None);
        assert_eq!(discord_answer(&json!({ "token": "short" })), None);
        let t = "a".repeat(64);
        assert_eq!(discord_answer(&json!({ "token": t, "email": " Me@X.dk " })), Some((t.clone(), "me@x.dk".into())));
    }
}

#[cfg(test)]
mod copy_line_tests {
    use super::*;

    /// The pricing page's "Links in 1440p": only with a plan, a sign-in and the switch in Settings > Cloud.
    #[test]
    fn copies_keep_1440_lines_with_premium_only() {
        let lines = |switch: bool, token: &str, premium: bool| {
            let cfg = crate::settings::Settings { cloud_1440: switch, ec_token: token.into(), ..Default::default() };
            set_ec_premium(premium);
            crate::recorder::Recorder::new(cfg).copy_lines()
        };
        assert_eq!(lines(true, "t", true), 1440);
        assert_eq!(lines(false, "t", true), 1080);
        assert_eq!(lines(true, "t", false), 1080);
        assert_eq!(lines(true, "", true), 1080);
    }
}

#[cfg(test)]
mod ended_link_tests {
    use super::*;

    fn link(url: &str, key: &str) -> super::super::LinkEntry {
        serde_json::from_value(serde_json::json!({ "url": url, "key": key })).unwrap()
    }

    #[test]
    fn a_link_ended_on_the_website_is_the_only_one_forgotten() {
        let links: std::collections::BTreeMap<String, super::super::LinkEntry> = [
            ("CS2/a.mp4", link("https://echoclip.link/s/aaaa1111", "Echo/CS2/a.mp4")),
            ("CS2/b.mp4", link("https://echoclip.link/s/bbbb2222", "Echo/CS2/b.mp4")),
            // shared again since the question went out: the old id is gone, the new one isn't
            ("CS2/c.mp4", link("https://echoclip.link/s/cccc9999", "Echo/CS2/c.mp4")),
            // a link of another cloud is never Echo Cloud's to end
            ("CS2/d.mp4", link("https://www.dropbox.com/s/dddd4444", "")),
        ].into_iter().map(|(k, e)| (k.to_string(), e)).collect();
        assert_eq!(ended_links(&links, &serde_json::json!(["aaaa1111", "cccc3333", "dddd4444"])), ["CS2/a.mp4"]);
        // an older server says nothing about it, and a broken answer isn't a yes
        for none in [serde_json::Value::Null, serde_json::json!([]), serde_json::json!("aaaa1111"), serde_json::json!([null, 3])] {
            assert!(ended_links(&links, &none).is_empty(), "{none}");
        }
    }
}
