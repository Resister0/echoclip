//! The user's own clouds through rclone (Google Drive, pCloud, MEGA, Filen, a NAS ...): rclone itself and its
//! encrypted config, connecting and removing accounts, the cloud library (the layout mirrors the clips folder:
//! echo:Echo/<folder>/<name>.mp4), downloads, streaming a cloud clip through rclone's local server, deleting, following
//! renames and moves, and syncing clips between PCs. Uploads and share links are shares.rs. A child module of
//! recorder.rs: the same `impl Recorder`, and it sees the recorder's private helpers.

use super::*;

/// Mixes desktop + mic and writes to ffmpeg at exactly real-time pace,
/// padding with silence when nothing is playing (keeps A/V in sync).
/// Tracks per frame: mix, desktop, mic (+ game, Discord, browsers when `apps`).
#[allow(clippy::too_many_arguments)]
/// mic gate: hotkey mute + push-to-talk (live, read by the audio thread)
/// cloud download progress: (rel, bytes so far, total)
/// cloud downloads running now: rel -> (bytes so far, total); also stops the same clip downloading twice at once
static DL_PROGRESS: std::sync::LazyLock<Mutex<std::collections::HashMap<String, (u64, u64)>>> = std::sync::LazyLock::new(|| Mutex::new(std::collections::HashMap::new()));

/// renames / moves of cloud clips in the last few minutes: (old rel, new rel, new cloud path, when). A cloud listing
/// that was made before the move finished still has the old name; cloud_refresh puts the new one in its place.
/// 29 Nov 2026: a clip renamed right after its share link came back as a "Cloud only" card under its old name (the
/// listing started before the rename and was saved after it; the server had moved the clip and its link fine).
static RECENT_MOVES: Mutex<Vec<(String, String, String, Instant)>> = Mutex::new(Vec::new());

const RECENT_MOVE_SECS: u64 = 600;

/// a cloud's name for people ("Google Drive", "Echo Cloud"…)
pub fn cloud_name(provider: &str) -> &'static str {
    match provider {
        "echocloud" => "Echo Cloud", "gdrive" => "Google Drive", "pcloud" => "pCloud", "mega" => "MEGA", "filen" => "Filen",
        "webdav" => "your WebDAV server", "sftp" => "your SFTP server", "s3" => "your S3 storage", "folder" => "your folder / NAS",
        "onedrive" => "OneDrive", "dropbox" => "Dropbox",
        _ => "the cloud",
    }
}

/// Put a clip on the clipboard as a file (paste straight into Discord, Explorer...).
/// rclone (for the Share button), downloaded to %APPDATA%\\Clipper\\rclone on first use.
fn ensure_rclone() -> Result<PathBuf, String> {
    #[cfg(not(windows))]
    {
        // Flatpak: rclone comes with Echo (/app/bin) - no downloading programs inside the sandbox
        #[cfg(target_os = "linux")]
        if crate::linuxutil::in_flatpak() {
            return Ok(PathBuf::from("/app/bin/rclone").exists().then(|| PathBuf::from("/app/bin/rclone")).unwrap_or_else(|| PathBuf::from("rclone")));
        }
        // own up-to-date copy (distro rclone is often too old for Filen): ~/.config/Clipper/rclone
        let dir = app_dir().join("rclone");
        if let Some(p) = find_file(&dir, &["rclone"]).filter(|p| p.is_file()) {
            return Ok(p);
        }
        fs::create_dir_all(&dir).map_err(err)?;
        let zip = dir.join("rclone.zip");
        log_line("cloud: downloading rclone (linux)");
        // pinned version + fingerprint (from rclone's SHA256SUMS)
        download_checked("https://github.com/rclone/rclone/releases/download/v1.75.2/rclone-v1.75.2-linux-amd64.zip", &zip,
            "sha256:349ac8fba6ff65d6247043f1750cdcb518ec5d500ef91463a10d37c0ccdf3702")?;
        let ok = unzip_to(&zip, &dir).map_err(|e| log_line(&format!("cloud: unpack failed: {e}"))).is_ok();
        let _ = fs::remove_file(&zip);
        let p = find_file(&dir, &["rclone"]).filter(|p| p.is_file());
        if let (true, Some(p)) = (ok, p) {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o755));
            return Ok(p);
        }
        log_line("cloud: rclone download/unpack failed, using the system rclone");
        return Ok(PathBuf::from("rclone"));
    }
    #[allow(unreachable_code)]
    let dir = app_dir().join("rclone");
    if let Some(p) = bundled(&["rclone.exe"]).or_else(|| find_file(&dir, &["rclone.exe"])) {
        return Ok(p);
    }
    fs::create_dir_all(&dir).map_err(err)?;
    let zip = dir.join("rclone.zip");
    log_line("share: downloading rclone");
    download_checked("https://github.com/rclone/rclone/releases/download/v1.75.2/rclone-v1.75.2-windows-amd64.zip", &zip,
        "sha256:8a9db2bad1dc79a65b3348fd857069598e2aab7cf4d118b77b1df23055aff818")?;
    let ok = unzip_to(&zip, &dir).map_err(|e| log_line(&format!("unpack failed: {e}"))).is_ok();
    let _ = fs::remove_file(&zip);
    if !ok {
        return Err("could not unpack rclone".into());
    }
    find_file(&dir, &["rclone.exe"]).ok_or_else(|| "rclone.exe missing after download".into())
}

/// A clip in the cloud. `rel` = path inside the Echo folder ("Valorant/x.mp4").
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct CloudFile {
    /// path as on the PC: "<folder>/<name>.mp4"
    pub rel: String,
    /// where it really is under Echo/ in the cloud: "2026/11/01/<folder>/<name>.mp4" (older uploads: = rel)
    #[serde(default)]
    pub path: String,
    pub name: String,
    pub folder: String,
    pub size: u64,
    pub modified: u64,
    /// also on this PC
    pub local: bool,
}

/// Free bytes on the drive that holds `dir` (None = couldn't tell).
pub fn free_space(dir: &Path) -> Option<u64> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let w: Vec<u16> = dir.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let mut avail: u64 = 0;
        // SAFETY: the path is NUL-terminated and lives through the call.
        let ok = unsafe {
            windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(windows::core::PCWSTR(w.as_ptr()), Some(&mut avail as *mut u64), None, None)
        };
        return ok.is_ok().then_some(avail);
    }
    #[cfg(not(windows))]
    {
        let o = sys_cmd("df").args(["-B1", "--output=avail", "--"]).arg(dir).output().ok()?;
        String::from_utf8_lossy(&o.stdout).lines().last()?.trim().parse().ok()
    }
}

#[derive(Serialize)]
pub struct CloudInfo {
    pub provider: String,
    pub used: u64,
    pub total: u64,
    pub accounts: Vec<AccountInfo>,
    pub busy: String,
}

#[derive(Serialize, Clone)]
pub struct AccountInfo {
    pub id: u32,
    pub provider: String,
    pub label: String,
    pub used: u64,
    pub total: u64,
    pub error: String,
}

fn acc_remote(a: &crate::settings::CloudAccount) -> String {
    let root = a.root.trim_end_matches(['/', '\\']);
    format!("acc_{}:{root}", a.id)
}

/// "acc_N:<root>/<sub>" (or "acc_N:<sub>" when the account has no root folder)
pub(super) fn acc_path(a: &crate::settings::CloudAccount, sub: &str) -> String {
    let r = acc_remote(a);
    if r.ends_with(':') { format!("{r}{sub}") } else { format!("{r}/{sub}") }
}

/// With several clouds and a chosen upload target: the account new clips go to.
/// None = let the union pick (most free space) - also when Echo Cloud is picked but the clip doesn't fit.
/// `for_link`: the clip is uploaded to make a share link - Echo Cloud first (links that play in Discord).
pub(super) fn upload_target(cfg: &crate::settings::Settings, size: u64, for_link: bool) -> Option<crate::settings::CloudAccount> {
    if cfg.cloud_accounts.len() < 2 || (cfg.cloud_target.is_empty() && !for_link) {
        return None;
    }
    let acc = if for_link || cfg.cloud_target == "echocloud" {
        cfg.cloud_accounts.iter().find(|a| a.provider == "echocloud")?
    } else {
        cfg.cloud_accounts.iter().find(|a| a.id.to_string() == cfg.cloud_target)?
    };
    if acc.provider == "echocloud" && (ec_full() || ec_space_left().map_or(false, |left| size > left)) {
        return None; // Echo Cloud is full: this one goes to the other clouds
    }
    Some(acc.clone())
}

/// Union upstream for an account: Echo Cloud is read-only there (":ro") - its uploads, deletes and moves go
/// through the server, so its storage keys never need write access (UPLOAD_KEYS="ro" on the server).
fn union_upstream(a: &crate::settings::CloudAccount) -> String {
    if a.provider == "echocloud" { format!("{}:ro", acc_remote(a)) } else { acc_remote(a) }
}

/// Rebuild the "echo" remote over all accounts: alias for one, union for several
/// (new clips go to the account with the most free space; reads/moves/deletes look everywhere).
fn rebuild_echo_remote(accs: &[crate::settings::CloudAccount]) -> Result<(), String> {
    let _ = rclone_out(&["config", "delete", "echo"]);
    match accs.len() {
        0 => Ok(()),
        1 => rclone_out(&["config", "create", "echo", "alias", "remote", &acc_remote(&accs[0])]).map(|_| ()),
        _ => {
            let ups = accs.iter().map(union_upstream).collect::<Vec<_>>().join(" ");
            rclone_out(&["config", "create", "echo", "union", "upstreams", &ups,
                "action_policy", "epall", "create_policy", "mfs", "search_policy", "ff"]).map(|_| ())
        }
    }
}

/// Old single-account setup ([echo] was the provider itself) -> account acc_1 + alias.
/// Also: older unions had Echo Cloud writable -> rebuilt once with Echo Cloud ":ro".
fn migrate_cloud(cfg: &mut crate::settings::Settings) {
    if cfg.cloud_accounts.len() > 1 && cfg.cloud_accounts.iter().any(|a| a.provider == "echocloud") {
        let want = cfg.cloud_accounts.iter().map(union_upstream).collect::<Vec<_>>().join(" ");
        let t = rclone_out(&["config", "show", "echo"]).unwrap_or_default();
        let have = t.lines().find_map(|l| l.trim().strip_prefix("upstreams").map(|v| v.trim_start_matches([' ', '=']).trim().to_string()));
        if have.as_deref().map_or(false, |h| h != want) {
            match rebuild_echo_remote(&cfg.cloud_accounts) {
                Ok(()) => log_line("cloud: Echo Cloud is now read-only in the combined cloud (writes go through the server)"),
                Err(e) => log_line(&format!("cloud: couldn't update the combined cloud: {e}")),
            }
        }
    }
    if cfg.cloud.is_empty() || !cfg.cloud_accounts.is_empty() {
        return;
    }
    let Ok(t) = fs::read_to_string(cloud_conf()) else { return };
    if !t.contains("[echo]") || t.contains("type = alias") || t.contains("type = union") {
        return;
    }
    let _ = fs::write(cloud_conf(), t.replace("[echo]", "[acc_1]"));
    let acc = crate::settings::CloudAccount { id: 1, provider: cfg.cloud.clone(), label: String::new(), root: String::new() };
    if rebuild_echo_remote(std::slice::from_ref(&acc)).is_ok() {
        cfg.cloud_accounts.push(acc);
        let _ = cfg.save();
        log_line("cloud: moved the old cloud login to account 1");
    } else {
        let _ = fs::write(cloud_conf(), t);
    }
}

fn cloud_conf() -> PathBuf {
    app_dir().join("rclone").join("echo.conf")
}

/// Older rclone downloads may miss newer backends (Filen needs 1.73+): fetch the current rclone if so.
fn rclone_supports(backend: &str) -> Result<(), String> {
    let ok = |p: &Path| hidden(&p.to_string_lossy()).args(["help", "backend", backend]).output().map_or(false, |o| o.status.success());
    let exe = ensure_rclone()?;
    if ok(&exe) {
        return Ok(());
    }
    if cfg!(windows) {
        log_line(&format!("cloud: rclone too old for {backend} - updating"));
        let _ = fs::remove_dir_all(app_dir().join("rclone").join("bin"));
        // keep echo.conf; drop the old rclone folders
        if let Ok(rd) = fs::read_dir(app_dir().join("rclone")) {
            for e in rd.flatten() {
                if e.path().is_dir() {
                    let _ = fs::remove_dir_all(e.path());
                }
            }
        }
        let exe = ensure_rclone()?;
        if ok(&exe) {
            return Ok(());
        }
    }
    Err(format!("This rclone version can't use {backend} yet"))
}

/// Filen's rclone backend needs an API key that only the Filen CLI can export:
/// download the CLI (once) and run `export-api-key` with the login.
fn filen_api_key(email: &str, pass: &str, code: &str) -> Result<String, String> {
    let dir = app_dir().join("filen");
    fs::create_dir_all(&dir).map_err(err)?;
    let exe = dir.join(if cfg!(windows) { "filen.exe" } else { "filen" });
    if !exe.exists() {
        log_line("cloud: downloading the Filen CLI");
        let v = crate::net::get_json("https://api.github.com/repos/FilenCloudDienste/filen-cli-releases/releases/latest")
            .map_err(|e| { log_line(&format!("filen: {e}")); "Couldn't reach GitHub to get the Filen tool".to_string() })?;
        let want_os = if cfg!(windows) { "windows" } else { "linux-gnu" };
        let asset = v["assets"].as_array().into_iter().flatten()
            .find(|a| a["browser_download_url"].as_str().map_or(false, |u| { let l = u.to_lowercase(); l.contains("x86_64") && l.contains(want_os) }))
            .ok_or("No Filen tool for this system in the latest release")?;
        let url = asset["browser_download_url"].as_str().unwrap_or_default().to_string();
        // GitHub's own SHA-256 of the file ("digest": "sha256:…") - checked before it's run
        let digest = asset["digest"].as_str().unwrap_or_default().to_string();
        if digest.is_empty() { log_line("filen: no fingerprint from GitHub for this file - downloading without a check"); }
        let tmp = dir.join(url.rsplit('/').next().unwrap_or("filen.bin"));
        download_checked(&url, &tmp, &digest)?;
        let low = tmp.to_string_lossy().to_lowercase();
        if low.ends_with(".zip") || low.ends_with(".tar.gz") || low.ends_with(".tgz") {
            if low.ends_with(".zip") {
                unzip_to(&tmp, &dir)?;
            } else {
                // .tar.gz only exists for Linux, where tar is a normal system tool
                hidden("tar").arg("-xf").arg(&tmp).arg("-C").arg(&dir).status().map_err(err)?;
            }
            let _ = fs::remove_file(&tmp);
            let found = find_file(&dir, &[if cfg!(windows) { "filen.exe" } else { "filen" }])
                .or_else(|| fs::read_dir(&dir).ok()?.flatten().map(|e| e.path()).find(|p| p.is_file() && p.extension().map_or(cfg!(not(windows)), |x| x == "exe")))
                .ok_or("Filen tool missing after unpacking")?;
            if found != exe {
                fs::rename(&found, &exe).map_err(err)?;
            }
        } else {
            fs::rename(&tmp, &exe).map_err(err)?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&exe, fs::Permissions::from_mode(0o755));
        }
    }
    // 1) login flags before the command, 2) login through FILEN_CLI_* environment variables
    let _ = fs::create_dir_all(dir.join("config")); // the CLI won't create it itself
    let run = |via_env: bool| -> Result<std::process::Output, String> {
        let mut c = hidden(&exe.to_string_lossy());
        c.arg("--config-dir").arg(dir.join("config"));
        if via_env {
            c.env("FILEN_CLI_EMAIL", email).env("FILEN_CLI_PASSWORD", pass);
            if !code.is_empty() {
                c.env("FILEN_CLI_2FA_CODE", code);
            }
        } else {
            c.args(["--email", email, "--password", pass]);
            if !code.is_empty() {
                c.args(["--two-factor-code", code]);
            }
        }
        c.arg("export-api-key").stdin(Stdio::null()).output().map_err(err)
    };
    let mut o = run(false)?;
    if !o.status.success() {
        log_line(&format!("cloud: filen (flags) failed: {}", String::from_utf8_lossy(&o.stdout).lines().chain(String::from_utf8_lossy(&o.stderr).lines()).map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" | ")));
        o = run(true)?;
    }
    let out = format!("{}\n{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    // the key: the longest token of letters / digits / - _ in the output
    let key = out.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '-' || ch == '_'))
        .filter(|t| t.len() >= 24).max_by_key(|t| t.len()).map(|t| t.to_string());
    match key {
        Some(k) if o.status.success() => Ok(k),
        _ => {
            let lines: Vec<&str> = out.lines().map(str::trim).filter(|l| !l.is_empty() && !l.contains("report it at")).collect();
            let msg = lines.last().copied().unwrap_or("login failed").trim_start_matches(['✘', ' ']).to_string();
            log_line(&format!("cloud: filen export-api-key failed (exit {:?}): {}", o.status.code(), lines.join(" | ")));
            if msg.to_lowercase().contains("two") || msg.to_lowercase().contains("2fa") {
                Err("Filen asks for your 2FA code - enter it and try again".into())
            } else {
                Err(format!("Filen login failed: {msg}"))
            }
        }
    }
}

fn rclone_cmd() -> Result<Command, String> {
    ec_ensure();
    rclone_cmd_raw()
}

pub(super) fn rclone_cmd_raw() -> Result<Command, String> {
    let mut c = hidden(&ensure_rclone()?.to_string_lossy());
    c.arg("--config").arg(cloud_conf());
    // encrypted cloud config (Windows): the password goes in the child's environment, never on the command line;
    // without it rclone must fail instead of waiting for someone to type a password into a hidden window
    let pass = RCLONE_PASS.lock().map(|p| p.clone()).unwrap_or_default();
    if !pass.is_empty() {
        c.env("RCLONE_CONFIG_PASS", pass);
    }
    c.arg("--ask-password=false");
    Ok(c)
}

/// Password of the encrypted echo.conf (from settings, decrypted with the Windows login).
static RCLONE_PASS: Mutex<String> = Mutex::new(String::new());

pub fn set_rclone_pass(p: &str) {
    if let Ok(mut g) = RCLONE_PASS.lock() { *g = p.to_string(); }
}

/// `Echo.exe --rclone-pass`: rclone asks Echo itself for the password while encrypting echo.conf
/// (so the password never appears on a command line).
pub fn print_rclone_pass() {
    use std::io::Write;
    let _ = std::io::stdout().write_all(crate::settings::Settings::load().rclone_pass.as_bytes());
    let _ = std::io::stdout().flush();
}

/// echo.conf holds the cloud logins (Google Drive sign-in, Filen, MEGA…). Windows: encrypt it once with a
/// random password that Echo keeps DPAPI-encrypted in settings.json. Returns true when `cfg` changed.
fn secure_cloud_conf(cfg: &mut crate::settings::Settings) -> bool {
    if !crate::settings::secret::available() {
        crate::settings::secret::private_file(&cloud_conf());
        return false;
    }
    let conf = cloud_conf();
    let Ok(t) = fs::read_to_string(&conf) else { return false };
    if t.starts_with("# Encrypted rclone configuration") {
        if !cfg.rclone_pass.is_empty() { return false; }
        if crate::settings::secret::keyring_down() {
            // Linux: the keyring isn't open (yet) - the logins are fine, just not usable this run
            log_line("cloud: the keyring (KDE Wallet) isn't open - cloud paused until Echo restarts");
            return false;
        }
        // encrypted, but the password is gone (settings from another PC / Windows user): the logins can't be used
        let _ = fs::rename(&conf, conf.with_extension("conf.locked"));
        cfg.cloud.clear();
        cfg.cloud_accounts.clear();
        cfg.ec_token.clear();
        let _ = cfg.save();
        log_line("cloud: the saved cloud logins belong to another PC or Windows user - sign in again");
        return true;
    }
    if t.trim().is_empty() { return false; }
    // the one-time account move still reads the file in plain text: do it first
    migrate_cloud(cfg);
    let mut changed = false;
    if cfg.rclone_pass.is_empty() {
        cfg.rclone_pass = format!("{}{}", random_token(), random_token());
        changed = true;
    }
    if cfg.save().is_err() { return changed; }
    set_rclone_pass(&cfg.rclone_pass);
    // AppImage: the outer file (the inner binary needs the AppImage's libraries)
    let Some(exe) = std::env::var_os("APPIMAGE").map(PathBuf::from).or_else(|| std::env::current_exe().ok()) else { return changed };
    let bak = conf.with_extension("conf.bak");
    if fs::copy(&conf, &bak).is_err() { return changed; }
    let ok = ensure_rclone().ok().and_then(|r| hidden(&r.to_string_lossy())
        .arg("--config").arg(&conf).arg("--ask-password=false")
        .args(["config", "encryption", "set", "--password-command"]).arg(format!("\"{}\" --rclone-pass", exe.to_string_lossy()))
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).output().ok())
        .map_or(false, |o| o.status.success())
        && fs::read_to_string(&conf).map_or(false, |t| t.starts_with("# Encrypted"))
        && rclone_out(&["listremotes"]).map_or(false, |l| t.contains('[') == !l.trim().is_empty());
    if ok {
        log_line("cloud: cloud logins are now stored encrypted");
    } else {
        // anything odd: put the plain file back, Echo keeps working as before
        let _ = fs::copy(&bak, &conf);
        set_rclone_pass("");
        log_line("cloud: couldn't encrypt the cloud logins - kept as they were");
    }
    let _ = fs::remove_file(&bak);
    changed
}

/// The cloud config (logins) can't be decrypted any more - its password is gone (the Flatpak had
/// overwritten it in the shared keyring). The UI shows a warning + "Sign out and start over".
pub static CLOUD_LOCKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(super) fn rclone_out(args: &[&str]) -> Result<String, String> {
    let o = rclone_cmd()?.args(args).output().map_err(err)?;
    CLOUD_LOCKED.store(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains("decrypt configuration"), Ordering::Relaxed);
    if !o.status.success() {
        let e = String::from_utf8_lossy(&o.stderr).to_string();
        let last = e.trim().lines().last().unwrap_or("rclone failed").to_string();
        log_line(&format!("cloud: rclone {} failed: {last}", args.first().unwrap_or(&"")));
        return Err(last);
    }
    Ok(String::from_utf8_lossy(&o.stdout).to_string())
}

/// rclone with live byte counts: JSON stats every 0.5 s on stderr -> on_bytes(sent, total)
pub(super) fn rclone_progress(args: &[&str], on_bytes: impl Fn(u64, u64)) -> Result<(), String> {
    use std::io::BufRead;
    let mut c = rclone_cmd()?;
    c.args(args);
    // the upload speed limit (Settings > Cloud); downloads stay free ("up:down")
    let lim = crate::net::up_limit();
    if lim > 0 { c.arg("--bwlimit").arg(format!("{}k:off", lim as u64 * 122)); }
    let mut ch = c.args(["--use-json-log", "--stats", "500ms", "-v"])
        .stdout(Stdio::null()).stderr(Stdio::piped()).spawn().map_err(err)?;
    let mut last_err = String::new();
    let mut logged = 0;
    let stderr = ch.stderr.take();
    // "Cancel" on the upload box: stop rclone (its unfinished upload is thrown away by the cloud)
    let ch = std::sync::Arc::new(Mutex::new(ch));
    let done = std::sync::Arc::new(AtomicBool::new(false));
    let watch = { let (ch, done) = (ch.clone(), done.clone()); std::thread::spawn(move || {
        while !done.load(Ordering::Relaxed) {
            if UP_CANCEL.load(Ordering::Relaxed) { let _ = ch.lock().unwrap().kill(); return true; }
            std::thread::sleep(Duration::from_millis(200));
        }
        false
    }) };
    if let Some(e) = stderr {
        for line in std::io::BufReader::new(e).lines().map_while(Result::ok) {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
            // the file being sent right now (rclone's totals count a retried upload twice: "1.43 GB of 1.43 GB"
            // for a 716 MB clip, stuck at 100%)
            let cur = &v["stats"]["transferring"][0];
            if let (Some(b), Some(t)) = (cur["bytes"].as_u64(), cur["size"].as_u64()) {
                on_bytes(b, t);
            } else if let (Some(b), Some(t)) = (v["stats"]["bytes"].as_u64(), v["stats"]["totalBytes"].as_u64()) {
                if b < t { on_bytes(b, t); }
            }
            let lvl = v["level"].as_str().unwrap_or("");
            if lvl == "error" || lvl == "critical" || lvl == "warning" || lvl == "notice" {
                let m = v["msg"].as_str().unwrap_or("").trim().to_string();
                // say it now (retries, Google Drive slowness), not only when rclone gives up
                if logged < 12 && !m.is_empty() { logged += 1; log_line(&format!("cloud: rclone {lvl}: {}", m.chars().take(300).collect::<String>())); }
                if lvl != "notice" { last_err = m; }
            }
        }
    }
    let st = ch.lock().unwrap().wait();
    done.store(true, Ordering::Relaxed);
    if watch.join().unwrap_or(false) { return Err("Upload cancelled".into()); }
    let st = st.map_err(err)?;
    if !st.success() {
        let e = if last_err.is_empty() { "rclone failed".to_string() } else { last_err };
        log_line(&format!("cloud: rclone {} failed: {e}", args.first().unwrap_or(&"")));
        return Err(e);
    }
    Ok(())
}

const CLOUD_ROOT: &str = "echo:Echo";

/// Echo's Google Drive login (see cloud_connect "gdrive")
const GDRIVE_CLIENT_ID: &str = "38239043070-6q95iidaueoc8bij14u1fpj8g1qdjs9p.apps.googleusercontent.com";

/// Its secret comes in at build time (build.rs: env ECHO_GDRIVE_SECRET or src-tauri/gdrive.secret.txt), so it isn't in
/// the public code - GitHub's push protection blocks Google client secrets. Empty = rclone's own Google login.
const GDRIVE_CLIENT_SECRET: &str = env!("ECHO_GDRIVE_SECRET");

/// The page the browser shows after signing in to Google Drive / pCloud (rclone's own is a bare "Success! All done.
/// Please go back to rclone."). Passed as rclone's config_template key (Go template: .OK .Name .Description .Code);
/// it isn't saved in rclone.conf - tested with rclone 1.75.2. ONE line: rclone refuses values with \n.
const OAUTH_PAGE: &str = r##"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{{ if .OK }}Connected to Echo{{ else }}Echo couldn't connect{{ end }}</title><style>*{box-sizing:border-box}body{margin:0;min-height:100vh;display:grid;place-items:center;background:radial-gradient(900px 500px at 50% -10%,#2a2150 0%,#0e0f13 60%);color:#eceef2;font:15px/1.55 system-ui,"Segoe UI",Roboto,Arial,sans-serif;padding:24px}.c{width:100%;max-width:440px;background:#16181d;border:1px solid #262a31;border-radius:18px;padding:34px 30px 28px;text-align:center;box-shadow:0 30px 80px #0008}.logo{width:56px;height:56px;border-radius:15px;margin:0 auto 18px;display:grid;place-items:center;background:linear-gradient(135deg,#8b7cf6,#6d5ce8);box-shadow:0 10px 30px #7c5cff55}.st{width:44px;height:44px;border-radius:50%;margin:-4px auto 14px;display:grid;place-items:center;font-size:22px;font-weight:700}.ok{background:#3fb27f22;color:#3fb27f}.bad{background:#e5534b22;color:#e5534b}h1{font-size:22px;margin:0 0 8px}p{color:#a0a6b1;margin:0 0 6px}.small{font-size:12.5px;color:#6b7280;margin-top:18px}.err{margin-top:14px;text-align:left;background:#0e0f13;border:1px solid #262a31;border-radius:10px;padding:10px 12px;font-size:12.5px;color:#c9ccd3;word-break:break-word}</style></head><body><div class="c"><div class="logo"><svg viewBox="0 0 64 64" width="34" height="34" aria-hidden="true"><g opacity=".72"><path d="M11.8 40 A21.75 21.75 0 1 1 35.6 53.5 A1.75 1.75 0 0 1 35 50 A18.25 18.25 0 1 0 15 38.7 A1.75 1.75 0 0 1 11.8 40Z" fill="#fff" stroke-width="0"/><path d="M18 16.7 L9.4 21.2 L17.7 26.4Z" fill="#fff" stroke="#fff" stroke-width="2" stroke-linejoin="round"/></g><path d="M27.6 21.4 L43.2 31.9 L27.6 42.4Z" fill="#fff" stroke="#fff" stroke-width="2" stroke-linejoin="round"/></svg></div>{{ if .OK }}<div class="st ok">&#10003;</div><h1>You're connected</h1><p>Your cloud is now linked to Echo.</p><p>You can close this tab and go back to Echo - it finishes setting up by itself.</p>{{ else }}<div class="st bad">!</div><h1>That didn't work</h1><p>Echo couldn't connect to your cloud. Close this tab, go back to Echo and try again.</p><div class="err">{{ .Name }}{{ if .Description }}<br>{{ .Description }}{{ end }}{{ if .Code }}<br>Code: {{ .Code }}{{ end }}</div>{{ end }}<p class="small">Echo · echoclip.link</p></div></body></html>"##;

/// a clip was uploaded since "rclone serve" listed the folders: restart it before the next stream
pub(super) static SERVE_STALE: AtomicBool = AtomicBool::new(false);

/// port of the last streaming server (reused, the player keeps the address)
static SERVE_PORT: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);

/// last time the window asked for the streaming server (unix s)
static SERVE_USED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// A cloud listing with the renames / moves of the last few minutes put in (RECENT_MOVES): the old name is
/// dropped when the new one is listed too (the move was half way: the server copies first, then deletes), and
/// takes the new name when it isn't listed yet.
fn apply_recent_moves(mut files: Vec<CloudFile>, root: &Path) -> Vec<CloudFile> {
    let moves: Vec<(String, String, String)> = {
        let mut m = RECENT_MOVES.lock().unwrap();
        m.retain(|x| x.3.elapsed().as_secs() < RECENT_MOVE_SECS);
        m.iter().map(|(o, n, np, _)| (o.clone(), n.clone(), np.clone())).collect()
    };
    for (old, new, new_p) in moves {
        if !files.iter().any(|f| f.rel == old) { continue; }
        if files.iter().any(|f| f.rel == new) {
            files.retain(|f| f.rel != old);
        } else if let Some(f) = files.iter_mut().find(|f| f.rel == old) {
            let p = Path::new(&new);
            f.name = p.file_stem().unwrap_or_default().to_string_lossy().into();
            f.folder = p.parent().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            f.local = root.join(&new).exists();
            f.rel = new.clone();
            f.path = new_p;
        }
        files.retain({ let mut seen = false; move |f| f.rel != new || !std::mem::replace(&mut seen, true) });
    }
    files
}

/// "2026/November/November 1st/FiveM/x.mp4" (or older "2026/11/01/…") -> "FiveM/x.mp4"
/// (the cloud's date folders aren't part of the PC layout)
pub(super) fn strip_date(p: &str) -> String {
    let parts: Vec<&str> = p.splitn(4, '/').collect();
    let num = |x: &str, n: usize| x.len() == n && x.bytes().all(|b| b.is_ascii_digit());
    if parts.len() == 4 && num(parts[0], 4) {
        let numeric = num(parts[1], 2) && num(parts[2], 2);
        let words = MONTHS.contains(&parts[1]) && parts[2].starts_with(parts[1])
            && parts[2][parts[1].len()..].trim().chars().next().map_or(false, |c| c.is_ascii_digit());
        // "11 November" / "01 November 1st"
        let both = parts[1].len() > 3 && num(&parts[1][..2], 2) && MONTHS.contains(&&parts[1][3..])
            && parts[2].len() > 3 && num(&parts[2][..2], 2) && parts[2][3..].starts_with(&parts[1][3..]);
        // "11 - November" / "04 - Wednesday"
        let dashed = |x: &str| x.get(..2).map_or(false, |n| num(n, 2)) && x.get(2..5) == Some(" - ");
        let dash = dashed(parts[1]) && dashed(parts[2]) && parts[1].get(5..).map_or(false, |w| MONTHS.contains(&w))
            && parts[2].get(5..).map_or(false, |w| DAYS.contains(&w) || w == "Day");
        if numeric || words || both || dash {
            return parts[3].to_string();
        }
    }
    p.to_string()
}

/// Cloud date folder for a clip, e.g. "2026/11 - November/01 - Sunday": the date in its name
/// ("… 2026-11-01 08-18-00"), else the file's date.
pub(super) fn date_folder(local: &Path) -> String {
    let stem = local.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let mut ymd: Option<(i32, u32, u32)> = None;
    for i in 0..stem.len().saturating_sub(9) {
        if !stem.is_char_boundary(i) || !stem.is_char_boundary(i + 10) { continue; }
        let w = &stem[i..i + 10];
        let ok = w.bytes().enumerate().all(|(k, c)| if k == 4 || k == 7 { c == b'-' } else { c.is_ascii_digit() });
        if ok {
            let (y, m, d) = (w[0..4].parse().unwrap_or(0), w[5..7].parse().unwrap_or(0), w[8..10].parse().unwrap_or(0));
            if (1..=12).contains(&m) && (1..=31).contains(&d) { ymd = Some((y, m, d)); break; }
        }
    }
    let (y, m, d) = ymd.unwrap_or_else(|| {
        use chrono::Datelike;
        let t: chrono::DateTime<chrono::Local> = modified(local).unwrap_or_else(SystemTime::now).into();
        (t.year(), t.month(), t.day())
    });
    let month = MONTHS[(m - 1) as usize];
    // number first so cloud websites sort them in calendar order, words after for reading:
    // "2026/11 - November/04 - Wednesday" (was "11 November/04 November 4th", read like a date)
    use chrono::Datelike;
    let wd = chrono::NaiveDate::from_ymd_opt(y, m, d).map(|x| DAYS[x.weekday().num_days_from_monday() as usize]).unwrap_or("Day");
    format!("{y}/{m:02} - {month}/{d:02} - {wd}")
}

pub(super) fn remote(rel: &str) -> String {
    format!("{CLOUD_ROOT}/{}", rel.trim_start_matches('/'))
}

impl Recorder {
    pub(super) fn cloud_state(&self) -> CloudState {
        fs::read_to_string(self.thumbs_dir().join("cloud.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub(super) fn save_cloud_state(&self, st: &CloudState) {
        let _ = fs::create_dir_all(self.thumbs_dir());
        let _ = write_patient(&self.thumbs_dir().join("cloud.json"), &serde_json::to_string(st).unwrap_or_default());
    }

    /// Where a clip lives in the cloud (with its date folder), from the last listing; rel itself if unknown.
    pub(super) fn cpath(&self, rel: &str) -> String {
        self.cloud_state().files.into_iter().find(|f| f.rel == rel && !f.path.is_empty()).map(|f| f.path).unwrap_or_else(|| rel.to_string())
    }

    pub(super) fn cloud_on(&self) -> bool {
        !self.settings().cloud.is_empty() && cloud_conf().exists()
    }

    fn set_busy(&self, s: &str) {
        *self.cloud_busy.lock().unwrap() = s.to_string();
    }

    /// Path of a local clip inside the cloud folder ("Valorant/x.mp4"); None for non-clips.
    pub fn rel_of(&self, path: &str) -> Option<String> {
        let p = PathBuf::from(path);
        if !self.is_clip(&p) {
            return None;
        }
        let rel = p.strip_prefix(self.clips_dir()).ok()?.to_string_lossy().replace('\\', "/");
        Some(rel)
    }

    /// Add a cloud account. pCloud / Google Drive: browser login (rclone OAuth). MEGA / Filen: email + password
    /// (+ 2FA for Filen). Own server: WebDAV / SFTP / S3 / a folder (NAS share) - details in `extra`.
    pub fn cloud_connect(&self, provider: &str, user: &str, pass: &str, code: &str,
                         extra: &std::collections::HashMap<String, String>) -> Result<CloudInfo, String> {
        let _ = fs::create_dir_all(app_dir().join("rclone"));
        { let mut c = self.cfg.lock().unwrap(); migrate_cloud(&mut c); }
        let accs = self.settings().cloud_accounts;
        let id = accs.iter().map(|a| a.id).max().unwrap_or(0) + 1;
        let name = format!("acc_{id}");
        let x = |k: &str| extra.get(k).map(|v| v.trim().to_string()).unwrap_or_default();
        let need = |v: &str, what: &str| if v.trim().is_empty() { Err(format!("Enter the {what}")) } else { Ok(()) };
        log_line(&format!("cloud: adding {provider} as {name}"));
        let (mut label, mut root) = (user.trim().to_string(), String::new());
        let mut ec_exp = 0u64;
        let made = match provider {
            "pcloud" => rclone_out(&["config", "create", &name, "pcloud", "config_template", OAUTH_PAGE]),
            // drive.file: Echo only sees the files it made itself, not the rest of the Drive.
            // Echo's own Google login (project "Echo" in Google Cloud, desktop client "Echo app
            // (rclone)") instead of rclone's shared one, which Google is retiring. A desktop app's
            // "secret" isn't secret (Google says so - it ships inside every copy). Accounts connected before keep
            // rclone's login: drive.file only shows files made with the SAME login, so switching them would hide
            // their clips.
            "gdrive" if GDRIVE_CLIENT_SECRET.is_empty() => {
                log_line("cloud: this build has no Google login of its own - using rclone's");
                rclone_out(&["config", "create", &name, "drive", "scope", "drive.file", "config_template", OAUTH_PAGE])
            }
            "gdrive" => rclone_out(&["config", "create", &name, "drive", "scope", "drive.file",
                "client_id", GDRIVE_CLIENT_ID, "client_secret", GDRIVE_CLIENT_SECRET, "config_template", OAUTH_PAGE]),
            "mega" => {
                need(user, "MEGA email")?; need(pass, "MEGA password")?;
                rclone_out(&["config", "create", &name, "mega", "user", user.trim(), "pass", pass, "--obscure"])
            }
            "filen" => {
                need(user, "Filen email")?; need(pass, "Filen password")?;
                rclone_supports("filen")?;
                let key = filen_api_key(user.trim(), pass, code.trim())?;
                rclone_out(&["config", "create", &name, "filen", "email", user.trim(), "password", pass, "api_key", &key, "--obscure"])
            }
            "webdav" => {
                let url = x("url"); need(&url, "server address")?;
                label = url.clone();
                let vendor = if x("vendor").is_empty() { "other".to_string() } else { x("vendor") };
                rclone_out(&["config", "create", &name, "webdav", "url", &url, "vendor", &vendor,
                    "user", user.trim(), "pass", pass, "--obscure"])
            }
            "sftp" => {
                let host = x("host"); need(&host, "server address")?; need(user, "user name")?;
                let port = if x("port").is_empty() { "22".to_string() } else { x("port") };
                label = format!("{}@{host}", user.trim());
                root = x("path");
                let mut a = vec!["config", "create", &name, "sftp", "host", &host, "user", user.trim(), "port", &port];
                if !pass.is_empty() { a.extend(["pass", pass]); }
                a.push("--obscure");
                rclone_out(&a)
            }
            "s3" => {
                let (ep, bucket) = (x("url"), x("bucket")); need(&ep, "endpoint address")?; need(&bucket, "bucket name")?;
                need(user, "access key")?; need(pass, "secret key")?;
                label = format!("{bucket} @ {ep}");
                root = bucket;
                rclone_out(&["config", "create", &name, "s3", "provider", "Other", "endpoint", &ep,
                    "access_key_id", user.trim(), "secret_access_key", pass])
            }
            "echocloud" => {
                if accs.iter().any(|a| a.provider == "echocloud") {
                    return Err("You're already signed in to Echo Cloud".into());
                }
                let email = user.trim().to_lowercase();
                let api = ec_api(&self.settings());
                // "Continue with Discord" brings its token in `pass` (echocloud.rs); the email code comes in `code`
                let token = if !pass.is_empty() && code.is_empty() { pass.to_string() } else {
                    need(&email, "email")?; need(code, "code from the email")?;
                    let v = ec_call(&api, "POST", "/auth/verify", "", Some(serde_json::json!({ "email": email, "code": code.trim() })))?;
                    v["token"].as_str().unwrap_or("").to_string()
                };
                if token.is_empty() { return Err("Echo Cloud didn't sign you in - try again".into()); }
                {
                    let mut c = self.cfg.lock().unwrap();
                    c.ec_token = token.clone();
                    c.ec_email = email.clone();
                    let _ = c.save();
                }
                let j = ec_call(&api, "POST", "/creds", &token, Some(serde_json::json!({})))?;
                let g = |k: &str| j[k].as_str().unwrap_or("").to_string();
                label = email;
                root = g("root");
                ec_exp = j["expires"].as_u64().unwrap_or(0);
                rclone_out(&["config", "create", &name, "s3", "provider", "Cloudflare", "endpoint", &g("endpoint"), "region", "auto",
                    "access_key_id", &g("access_key_id"), "secret_access_key", &g("secret_access_key"), "session_token", &g("session_token"),
                    "no_check_bucket", "true"])
            }
            "folder" => {
                let path = x("path"); need(&path, "folder")?;
                if !Path::new(&path).is_dir() { return Err("That folder doesn't exist (is the drive / network share connected?)".into()); }
                label = path.clone();
                root = path.clone();
                rclone_out(&["config", "create", &name, "local"])
            }
            _ => return Err("unknown cloud".into()),
        };
        if let Err(e) = made {
            let _ = rclone_out(&["config", "delete", &name]);
            return Err(e);
        }
        let echo_cloud = provider == "echocloud";
        if label.is_empty() {
            label = format!("account {id}");
        }
        let acc = crate::settings::CloudAccount { id, provider: provider.into(), label, root };
        if let Err(e) = rclone_out(&["mkdir", &acc_path(&acc, "Echo")]) {
            let _ = rclone_out(&["config", "delete", &name]);
            return Err(format!("Signed in, but the cloud didn't answer: {e}"));
        }
        let mut all = accs.clone();
        all.push(acc);
        rebuild_echo_remote(&all)?;
        {
            let mut c = self.cfg.lock().unwrap();
            c.cloud = if all.len() > 1 { "multi".into() } else { provider.into() };
            c.cloud_accounts = all;
            // an own cloud was (re)connected: new clips go there, not on into Echo Cloud ("Echo Cloud first" or a
            // removed account's id was left over - after reconnecting Google Drive, uploads kept filling Echo Cloud)
            if !echo_cloud && !c.cloud_target.is_empty() {
                log_line(&format!("cloud: uploads now go to your own clouds (was \"{}\")", c.cloud_target));
                c.cloud_target.clear();
            }
            if c.cloud_since == 0 {
                c.cloud_since = now_unix();
            }
            let _ = c.save();
        }
        if echo_cloud {
            ec_sync_state(&self.settings(), ec_exp);
        }
        let _ = rclone_out(&["mkdir", CLOUD_ROOT]);
        self.secure_cloud();
        let _ = self.cloud_refresh();
        Ok(self.cloud_info())
    }

    /// Remove one account (its clips stay in that cloud, Echo just stops using it).
    pub fn cloud_remove_account(&self, id: u32) -> Result<(), String> {
        { let mut c = self.cfg.lock().unwrap(); migrate_cloud(&mut c); }
        self.stop_serve();
        let mut all = self.settings().cloud_accounts;
        if all.iter().any(|a| a.id == id && a.provider == "echocloud") {
            self.ec_sign_out();
        }
        if all.iter().any(|a| a.id == id && a.provider == "echocloud") {
            // its links aren't handed out again (signing in to another account must not reuse them)
            let mut m = self.links();
            m.retain(|_, e| e.key.is_empty());
            self.save_links(&m);
        }
        all.retain(|a| a.id != id);
        let _ = rclone_out(&["config", "delete", &format!("acc_{id}")]);
        // the last listing still has that cloud's clips: the library must not show them any more.
        // The other clouds' clips come back with the next listing (the sync runs right after).
        let mut st = self.cloud_state();
        st.files.clear();
        self.save_cloud_state(&st);
        rebuild_echo_remote(&all)?;
        let mut c = self.cfg.lock().unwrap();
        c.cloud = match all.len() { 0 => String::new(), 1 => all[0].provider.clone(), _ => "multi".into() };
        // the upload target was that account (or only one cloud is left): back to the default
        if c.cloud_target == id.to_string() || all.len() < 2 { c.cloud_target.clear(); }
        c.cloud_accounts = all;
        let _ = c.save();
        ec_sync_state(&c, 0);
        log_line(&format!("cloud: removed account {id}"));
        Ok(())
    }

    /// Startup / after adding a cloud: make sure the cloud logins are stored encrypted (Windows).
    pub fn secure_cloud(&self) {
        let mut c = self.cfg.lock().unwrap();
        set_rclone_pass(&c.rclone_pass);
        secure_cloud_conf(&mut c);
    }

    pub fn cloud_disconnect(&self) {
        self.stop_serve();
        self.ec_sign_out();
        let _ = fs::remove_file(cloud_conf());
        CLOUD_LOCKED.store(false, Ordering::Relaxed);
        // signed out: no cloud-only clips in the library, no old links handed out
        let mut st = self.cloud_state();
        st.files.clear();
        self.save_cloud_state(&st);
        let _ = fs::remove_file(self.thumbs_dir().join("links.json"));
        let mut c = self.cfg.lock().unwrap();
        c.cloud.clear();
        c.cloud_accounts.clear();
        let _ = c.save();
        ec_sync_state(&c, 0);
        log_line("cloud: signed out");
    }

    pub fn cloud_info(&self) -> CloudInfo {
        { let mut c = self.cfg.lock().unwrap(); migrate_cloud(&mut c); }
        let on = self.cloud_on();
        let cfg = self.settings();
        let provider = if on { cfg.cloud.clone() } else { String::new() };
        let (mut used, mut total) = (0, 0);
        let mut accounts = Vec::new();
        if on {
            for a in &cfg.cloud_accounts {
                let mut ai = AccountInfo { id: a.id, provider: a.provider.clone(), label: a.label.clone(), used: 0, total: 0, error: String::new() };
                if a.provider == "echocloud" {
                    let t0 = Instant::now();
                    let r = ec_call(&ec_api(&cfg), "GET", "/me", &cfg.ec_token, None);
                    if t0.elapsed() > Duration::from_secs(2) { log_line(&format!("cloud: Echo Cloud space check took {:.1} s", t0.elapsed().as_secs_f32())); }
                    match r {
                        Ok(v) => { ai.used = v["used"].as_u64().unwrap_or(0); ai.total = v["quota"].as_u64().unwrap_or(0); ec_room_again(ai.used, ai.total); }
                        Err(e) => ai.error = e,
                    }
                    used += ai.used;
                    total += ai.total;
                    accounts.push(ai);
                    continue;
                }
                let t0 = Instant::now();
                let r = rclone_out(&["about", &acc_remote(a), "--json"]);
                if t0.elapsed() > Duration::from_secs(2) { log_line(&format!("cloud: {} space check took {:.1} s", a.provider, t0.elapsed().as_secs_f32())); }
                match r {
                    Ok(j) => if let Ok(v) = serde_json::from_str::<serde_json::Value>(&j) {
                        ai.used = v["used"].as_u64().unwrap_or(0);
                        ai.total = v["total"].as_u64().unwrap_or(0);
                    },
                    Err(e) => ai.error = e,
                }
                used += ai.used;
                total += ai.total;
                accounts.push(ai);
            }
        }
        CloudInfo { provider, used, total, accounts, busy: self.cloud_busy.lock().unwrap().clone() }
    }

    /// List the cloud folder (and remember it).
    pub fn cloud_refresh(&self) -> Result<Vec<CloudFile>, String> {
        if !self.cloud_on() {
            return Ok(Vec::new());
        }
        let j = match rclone_out(&["lsjson", "-R", "--files-only", CLOUD_ROOT]) {
            Ok(j) => j,
            Err(e) if e.contains("not found") => {
                // Echo folder missing (deleted on the website?) - recreate it
                rclone_out(&["mkdir", CLOUD_ROOT])?;
                "[]".into()
            }
            Err(e) => return Err(e),
        };
        let v: Vec<serde_json::Value> = serde_json::from_str(&j).map_err(err)?;
        let root = self.clips_dir();
        let files: Vec<CloudFile> = v.iter().filter_map(|f| {
            let path = f["Path"].as_str()?.to_string();
            let rel = strip_date(&path);
            if !rel.to_lowercase().ends_with(".mp4") || rel.split('/').any(|p| p.starts_with('.')) {
                return None;
            }
            let p = Path::new(&rel);
            let folder = p.parent().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            let modified = f["ModTime"].as_str().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()).map(|t| t.timestamp().max(0) as u64).unwrap_or(0);
            Some(CloudFile {
                name: p.file_stem()?.to_string_lossy().to_string(),
                folder,
                size: f["Size"].as_u64().unwrap_or(0),
                modified,
                local: root.join(&rel).exists(),
                rel,
                path,
            })
        }).collect();
        let files = apply_recent_moves(files, &root);
        let mut st = self.cloud_state();
        st.files = files.clone();
        self.save_cloud_state(&st);
        Ok(files)
    }

    /// Last known cloud listing (fast, no network), with "on this PC" refreshed.
    pub fn cloud_files(&self) -> Vec<CloudFile> {
        if !self.cloud_on() {
            return Vec::new();
        }
        let root = self.clips_dir();
        self.cloud_state().files.into_iter().map(|mut f| { f.local = root.join(&f.rel).exists(); f }).collect()
    }

    /// Download a cloud clip into the clips folder (same sub-folder). Returns the local path.
    /// (bytes so far, total bytes) of the cloud download in progress for `rel`
    pub fn cloud_dl_progress(rel: &str) -> (u64, u64) {
        DL_PROGRESS.lock().unwrap().get(rel).copied().unwrap_or((0, 0))
    }

    pub fn cloud_download(&self, rel: &str) -> Result<String, String> {
        self.cloud_touch(rel);
        let out = self.clips_dir().join(rel);
        if let Some(d) = out.parent() {
            fs::create_dir_all(d).map_err(err)?;
        }
        let t0 = Instant::now();
        // progress for the UI: watch the (partial) file grow next to the destination
        let total = self.cloud_state().files.iter().find(|f| f.rel == rel).map_or(0, |f| f.size);
        // the same clip already downloading (player + a button, or "get clips from my other PCs"): two rclone runs
        // into one file made the progress jump back to 0 - wait for that one instead
        let mut waited = false;
        loop {
            let mut p = DL_PROGRESS.lock().unwrap();
            if !p.contains_key(rel) { p.insert(rel.to_string(), (0, total)); break; }
            drop(p);
            waited = true;
            std::thread::sleep(Duration::from_millis(300));
        }
        if waited && out.exists() && (total == 0 || fs::metadata(&out).map_or(0, |m| m.len()) == total) {
            DL_PROGRESS.lock().unwrap().remove(rel);
            return Ok(out.to_string_lossy().to_string());
        }
        let done = Arc::new(AtomicBool::new(false));
        {
            let (done, out, rel) = (done.clone(), out.clone(), rel.to_string());
            std::thread::spawn(move || {
                let name = out.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                while !done.load(Ordering::Relaxed) {
                    // fs::metadata on the path: on Windows the folder listing's size of a file that's still being
                    // written is out of date (often 0)
                    let got: u64 = out.parent().and_then(|d| fs::read_dir(d).ok()).into_iter().flatten().flatten()
                        .filter(|e| e.file_name().to_string_lossy().starts_with(&name))
                        .filter_map(|e| fs::metadata(e.path()).ok()).map(|m| m.len()).max().unwrap_or(0);
                    if let Some(p) = DL_PROGRESS.lock().unwrap().get_mut(&rel) { p.0 = p.0.max(got); }
                    std::thread::sleep(Duration::from_millis(300));
                }
            });
        }
        // fast path: through the streaming server that's already running (its folder look-ups are cached) - a new
        // rclone process per download first searched the folders again: ~20 s at 0 % even for a 2 MB clip
        let fast = self.serve_download(rel, &out);
        if let Err(e) = &fast { log_line(&format!("cloud: quick download of {rel} didn't work ({e}) - using rclone")); }
        let r = if fast.is_ok() { Ok(String::new()) } else { rclone_out(&["copyto", &remote(&self.cpath(rel)), &out.to_string_lossy()]) };
        done.store(true, Ordering::Relaxed);
        DL_PROGRESS.lock().unwrap().remove(rel);
        r?;
        log_line(&format!("cloud: downloaded {rel} in {:.0}s{}", t0.elapsed().as_secs_f32(), if fast.is_ok() { " (streaming server)" } else { "" }));
        let mut st = self.cloud_state();
        st.keep_remote.remove(rel);
        self.save_cloud_state(&st);
        let out = out.to_string_lossy().to_string();
        let _ = self.thumb(&out);
        Ok(out)
    }

    /// Download one cloud clip over the local streaming server (rclone serve http) into `out`, keeping the clip's
    /// date (Last-Modified). Writes "<name>.echodl" first (the progress watcher sees it grow), renamed when complete.
    fn serve_download(&self, rel: &str, out: &Path) -> Result<(), String> {
        use std::io::{BufRead, BufReader, Write};
        let base = self.cloud_stream_base()?;
        let rest = base.strip_prefix("http://").ok_or("bad address")?;
        let (host, tok) = rest.split_once('/').ok_or("bad address")?;
        let enc = |seg: &str| seg.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
        let path = format!("/{tok}/{}", self.cpath(rel).trim_start_matches('/').split('/').map(enc).collect::<Vec<_>>().join("/"));
        // the server process may still be starting (it answers only once it has connected to the cloud):
        // "connection refused" -> try again for up to 20 s
        let t0 = Instant::now();
        let mut sock = loop {
            match std::net::TcpStream::connect(host) {
                Ok(c) => break c,
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused && t0.elapsed() < Duration::from_secs(20) => {
                    std::thread::sleep(Duration::from_millis(250));
                }
                Err(e) => return Err(err(e)),
            }
        };
        if t0.elapsed() > Duration::from_secs(1) { log_line(&format!("cloud: streaming server answered after {:.1} s", t0.elapsed().as_secs_f32())); }
        let _ = sock.set_read_timeout(Some(Duration::from_secs(60)));
        // HTTP/1.0: a plain body, no chunked encoding
        write!(sock, "GET {path} HTTP/1.0\r\nHost: {host}\r\nConnection: close\r\n\r\n").map_err(err)?;
        let mut r = BufReader::with_capacity(1 << 20, sock);
        let mut line = String::new();
        r.read_line(&mut line).map_err(err)?;
        if line.split_whitespace().nth(1) != Some("200") { return Err(format!("server answered {}", line.trim())); }
        let (mut len, mut modified): (Option<u64>, Option<SystemTime>) = (None, None);
        loop {
            let mut h = String::new();
            if r.read_line(&mut h).map_err(err)? == 0 || h.trim().is_empty() { break; }
            let (k, v) = match h.split_once(':') { Some((k, v)) => (k.trim().to_ascii_lowercase(), v.trim().to_string()), None => continue };
            if k == "content-length" { len = v.parse().ok(); }
            if k == "last-modified" {
                modified = chrono::DateTime::parse_from_rfc2822(&v).ok()
                    .and_then(|d| u64::try_from(d.timestamp()).ok()).map(|t| SystemTime::UNIX_EPOCH + Duration::from_secs(t));
            }
        }
        let tmp = PathBuf::from(format!("{}.echodl", out.to_string_lossy()));
        let mut f = fs::File::create(&tmp).map_err(err)?;
        // copy in pieces and report every piece: the player's download bar moves with the bytes (the file-size
        // watcher in cloud_download only looks every 300 ms - the bar went in steps)
        let copy = |r: &mut BufReader<std::net::TcpStream>, f: &mut fs::File| -> std::io::Result<u64> {
            use std::io::Read;
            let (mut buf, mut n) = (vec![0u8; 64 << 10], 0u64);
            loop {
                let k = match r.read(&mut buf) { Ok(0) => return Ok(n), Ok(k) => k, Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue, Err(e) => return Err(e) };
                f.write_all(&buf[..k])?;
                n += k as u64;
                if let Some(p) = DL_PROGRESS.lock().unwrap().get_mut(rel) { p.0 = p.0.max(n); }
            }
        };
        let n = match copy(&mut r, &mut f) { Ok(n) => n, Err(e) => { drop(f); let _ = fs::remove_file(&tmp); return Err(err(e)); } };
        if let Some(t) = modified { let _ = f.set_modified(t); }
        drop(f);
        if n == 0 || len.map_or(false, |l| l != n) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("got {n} of {} bytes", len.map_or("?".into(), |l| l.to_string())));
        }
        fs::rename(&tmp, out).map_err(err)
    }

    /// Free up space: delete the PC copy once the cloud has the whole file (thumbnail stays).
    pub fn cloud_remove_local(&self, path: &str) -> Result<(), String> {
        let rel = self.rel_of(path).ok_or("not a clip")?;
        let size = fs::metadata(path).map_err(err)?.len();
        let j = rclone_out(&["lsjson", &remote(&self.cpath(&rel))]).map_err(|_| "This clip isn't in the cloud yet - upload it first".to_string())?;
        let v: Vec<serde_json::Value> = serde_json::from_str(&j).unwrap_or_default();
        // cloud-savings: Echo Cloud may hold the smaller copy Echo made of exactly this file
        let cloud_size = v.first().and_then(|f| f["Size"].as_u64());
        // an AV1 clip uploaded before Echo remembered its H.264 copy - check that copy on this PC
        if !cloud_size.map_or(false, |c| self.same_clip(&self.cloud_state(), &rel, c, size) || self.h264_copy_matches(path, &rel, c, size)) {
            return Err("The cloud copy isn't complete yet - upload it first".into());
        }
        // uploaded only for a share link: Echo Cloud must keep it now (it's the only copy left)
        if self.cloud_state().share_only.contains(&rel) {
            self.ec_keep(std::slice::from_ref(&rel)).map_err(|e| format!("Couldn't reach Echo Cloud to keep this clip - try again ({e})"))?;
        }
        // 12 Dec 2026: the cloud list knows the clip BEFORE its file goes. The list only grows when the whole cloud is
        // read again (cloud_refresh), so a clip uploaded since then had no cloud-only card yet: the library dropped it
        // when the file went and brought it back after the next read - it looked deleted for a moment
        let mut st = self.cloud_state();
        if let Some(f) = cloud_file_for(&rel, self.cpath(&rel), cloud_size.unwrap_or(size), local_modified(path)).filter(|_| !st.files.iter().any(|f| f.rel == rel)) {
            st.files.push(f);
            self.save_cloud_state(&st);
        }
        fs::remove_file(path).map_err(err)?;
        self.remove_if_empty(Path::new(path).parent());
        let mut st = self.cloud_state();
        st.keep_remote.insert(rel.clone());
        self.save_cloud_state(&st);
        log_line(&format!("cloud: removed PC copy of {rel}"));
        Ok(())
    }

    pub fn cloud_delete(&self, rel: &str) -> Result<(), String> {
        // a link that plays a share copy (Echo/.shared/…) keeps working after the clip's cloud copy is deleted
        // (the server only ends links of the deleted file) - so remember it, or "Shared" + "Stop sharing" vanished
        // while the link still worked
        // same for a share copy in your own cloud while the clip is still on this PC ("Delete from
        // the cloud"); deleted everywhere / a cloud-only clip: the link and its share copy go
        let here = self.clips_dir().join(rel).exists();
        if !self.links().get(rel).map_or(false, |e| e.key.contains("/.shared/") || (here && !e.own.is_empty())) { self.forget_link(rel); }
        let cp = self.cpath(rel);
        let cfg = self.settings();
        // Echo Cloud: delete through the server (works with read-only keys); other clouds: rclone as before
        let mut server_ok = false;
        if cfg.cloud_accounts.iter().any(|a| a.provider == "echocloud") && !cfg.ec_token.is_empty() {
            server_ok = ec_call(&ec_api(&cfg), "POST", "/delete", &cfg.ec_token,
                Some(serde_json::json!({ "paths": [format!("Echo/{}", cp.trim_start_matches('/'))] }))).is_ok();
        }
        let only_ec = cfg.cloud_accounts.len() == 1 && cfg.cloud_accounts[0].provider == "echocloud";
        if server_ok && !only_ec {
            // Echo Cloud's copy is gone; a copy on the other clouds (Google Drive answers slowly) is removed in the
            // background, so the button doesn't wait ~10 s for a copy that usually isn't there
            let cp2 = cp.clone();
            std::thread::spawn(move || { let _ = rclone_out(&["deletefile", "--retries", "1", &remote(&cp2)]); });
        } else if !server_ok {
            rclone_out(&["deletefile", "--retries", "1", &remote(&cp)])?;
        }
        let mut st = self.cloud_state();
        st.files.retain(|f| f.rel != rel);
        st.keep_remote.remove(rel);
        st.share_only.remove(rel);
        st.smaller.remove(rel);
        st.h264.remove(rel);
        st.dups.retain(|k, v| k != rel && v != rel);
        // still on this PC: the background sync must not upload it straight back
        if self.clips_dir().join(rel).exists() { st.no_upload.insert(rel.to_string()); }
        self.save_cloud_state(&st);
        log_line(&format!("cloud: deleted {rel}"));
        Ok(())
    }

    /// A local clip was deleted from this PC only: don't download it again from the cloud.
    pub fn cloud_forget_local(&self, path: &str) {
        if let Some(rel) = self.rel_of(path) {
            let mut st = self.cloud_state();
            if st.files.iter().any(|f| f.rel == rel) {
                let so = st.share_only.contains(&rel);
                st.keep_remote.insert(rel.clone());
                self.save_cloud_state(&st);
                // cloud-savings: uploaded only for a share link, and now its only copy - Echo Cloud must keep it
                // (if this fails, the next sync tries again: it keeps share-link uploads that aren't on this PC)
                if so { if let Err(e) = self.ec_keep(std::slice::from_ref(&rel)) { log_line(&format!("echo cloud: couldn't keep {rel} yet: {e}")); } }
            }
        }
    }

    /// Keep the cloud copy in step when a clip is renamed / moved on this PC.
    pub fn cloud_follow_move(&self, old_rel: String, new_rel: String) {
        if old_rel == new_rel { return; }
        // the clip's share link keeps working after a move / rename (the server moves the clip's link with it, a share
        // copy doesn't move at all): carry the link over instead of forgetting it - forgetting it left links that still
        // played but that Echo no longer showed or could stop
        let old_p = self.cpath(&old_rel);
        let new_p = match old_p.strip_suffix(old_rel.as_str()) { Some(pre) => format!("{pre}{new_rel}"), None => new_rel.clone() };
        {
            let mut m = self.links();
            if let Some(mut e) = m.remove(&old_rel) {
                if e.key == format!("Echo/{}", old_p.trim_start_matches('/')) { e.key = format!("Echo/{}", new_p.trim_start_matches('/')); }
                m.insert(new_rel.clone(), e);
                self.save_links(&m);
            }
        }
        if !self.cloud_on() || !self.cloud_state().files.iter().any(|f| f.rel == old_rel) {
            return;
        }
        let mut st = self.cloud_state();
        // keep the date folder: only the part after it changes (old_p / new_p above)
        for f in st.files.iter_mut().filter(|f| f.rel == old_rel) {
            f.rel = new_rel.clone();
            f.path = new_p.clone();
        }
        // cloud-savings marks follow the clip (the server moves its own with /move)
        if st.share_only.remove(&old_rel) { st.share_only.insert(new_rel.clone()); }
        if let Some(v) = st.smaller.remove(&old_rel) { st.smaller.insert(new_rel.clone(), v); }
        if st.h264.remove(&old_rel) { st.h264.insert(new_rel.clone()); }
        if let Some(v) = st.dups.remove(&old_rel) { st.dups.insert(new_rel.clone(), v); }
        for v in st.dups.values_mut().filter(|v| **v == old_rel) { *v = new_rel.clone(); }
        // a cloud listing still running (or made while the server copies the clip over) has the old name: it gets
        // the new one (apply_recent_moves)
        {
            let mut m = RECENT_MOVES.lock().unwrap();
            m.retain(|x| x.0 != old_rel && x.3.elapsed().as_secs() < RECENT_MOVE_SECS);
            m.push((old_rel.clone(), new_rel.clone(), new_p.clone(), Instant::now()));
        }
        self.save_cloud_state(&st);
        let cfg = self.settings();
        let has_ec = cfg.cloud_accounts.iter().any(|a| a.provider == "echocloud") && !cfg.ec_token.is_empty();
        let only_ec = has_ec && cfg.cloud_accounts.len() == 1;
        std::thread::spawn(move || {
            // nothing moved anywhere: the listing shows the truth again (old name)
            let forget = |why: &str| {
                RECENT_MOVES.lock().unwrap().retain(|x| x.0 != old_rel);
                log_line(&format!("cloud: couldn't move {old_rel} -> {new_rel} in the cloud: {why}"));
            };
            // Echo Cloud's copy moves on the server (its keys may be read-only); other clouds through rclone -
            // in the combined cloud Echo Cloud is read-only, so rclone only touches the other accounts
            let mut ec_err = String::new();
            if has_ec {
                let b = serde_json::json!({ "from": format!("Echo/{}", old_p.trim_start_matches('/')), "to": format!("Echo/{}", new_p.trim_start_matches('/')) });
                match ec_call(&ec_api(&cfg), "POST", "/move", &cfg.ec_token, Some(b)) {
                    Ok(_) => {
                        log_line(&format!("cloud: moved {old_rel} -> {new_rel} in Echo Cloud"));
                        if only_ec { return }
                    }
                    // OLD-ECHO: a server without /upload answers "not found" - keys are used instead
                    Err(e) if e.contains("not found") && only_ec => {}   // older server: keys
                    Err(e) => { if only_ec { forget(&e); return; } ec_err = e; }   // multi: maybe not in Echo Cloud
                }
            }
            if rclone_out(&["moveto", "--retries", "1", &remote(&old_p), &remote(&new_p)]).is_ok() {
                log_line(&format!("cloud: moved {old_rel} -> {new_rel} in {}", if has_ec { "the other clouds" } else { "the cloud" }));
            } else {
                if !has_ec || !ec_err.is_empty() { forget(if ec_err.is_empty() { "rclone moveto failed" } else { &ec_err }); }
                // the clip wasn't in that cloud (e.g. only in Echo Cloud, which moved on the server above): rclone had
                // already made the new folder - remove it again if it's empty, so no empty "Mixed" folders are left
                // in Google Drive. rmdir never removes a folder that has files.
                if let Some((dir, _)) = new_p.rsplit_once('/') {
                    if rclone_out(&["rmdir", &remote(dir)]).is_ok() { log_line(&format!("cloud: removed the empty folder {dir} again")); }
                }
            }
        });
    }

    pub(super) fn stop_serve(&self) {
        if let Some((mut c, _)) = self.cloud_serve.lock().unwrap().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    /// The streaming server (rclone, ~40-80 MB RAM) wasn't asked for in `secs`: stop it. The window asks
    /// again (cloud_stream_base) before every cloud video and every couple of minutes while one plays,
    /// and a restart reuses the same port + address.
    pub fn stop_idle_serve(&self, secs: u64) {
        let running = self.cloud_serve.lock().map(|g| g.is_some()).unwrap_or(false);
        if running && now_unix().saturating_sub(SERVE_USED.load(Ordering::Relaxed)) > secs {
            self.stop_serve();
            log_line(&format!("cloud: streaming server stopped (not used for {} min)", secs / 60));
        }
    }

    /// Streaming servers an earlier Echo left running (before childtie, or killed some other way): stop them.
    pub fn reap_stale_serves() {
        let n = crate::childtie::reap_orphans(&cloud_conf());
        if n > 0 { log_line(&format!("cloud: stopped {n} streaming server(s) left over from an earlier Echo")); }
    }

    /// Local streaming address for cloud clips (starts "rclone serve http" once).
    pub fn cloud_stream_base(&self) -> Result<String, String> {
        SERVE_USED.store(now_unix(), Ordering::Relaxed);
        ec_ensure();
        if SERVE_STALE.swap(false, Ordering::Relaxed) {
            log_line("cloud: restarting the streaming server (new uploads since it listed the folders)");
            self.stop_serve();
        }
        if EC_NEW_KEYS.swap(false, Ordering::Relaxed) {
            self.stop_serve(); // restart with the new Echo Cloud keys (same port: the player keeps its address)
        }
        let mut g = self.cloud_serve.lock().unwrap();
        if let Some((c, port)) = g.as_mut() {
            if matches!(c.try_wait(), Ok(None)) {
                return Ok(format!("http://127.0.0.1:{port}/{}", serve_token()));
            }
        }
        let pref = SERVE_PORT.load(Ordering::Relaxed);
        let open = |port: u16| std::net::TcpStream::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_millis(200)).is_ok();
        for port in std::iter::once(pref).filter(|p| *p != 0).chain(53980u16..53990) {
            if open(port) {
                continue; // another program has this port: its "yes" below would look like rclone's
            }
            let t0 = Instant::now();
            let mut c = rclone_cmd()?;
            // --dir-cache-time 10s (26 Nov 2026): rclone remembers a folder's list for 5 min by default - a clip that
            // reached the cloud after that (a share-first original moved into place, an upload from another PC) was
            // "not found" for minutes: "Couldn't stream this clip" + a full download on every open
            c.args(["serve", "http", CLOUD_ROOT, "--read-only", "--addr", &format!("127.0.0.1:{port}"), "--vfs-cache-mode", "minimal",
                    "--dir-cache-time", "10s", "--baseurl", &format!("/{}", serve_token())])
                .stdout(Stdio::null()).stderr(Stdio::null());
            // ends together with Echo (quit, crash, restart) - servers were left running before (10 Nov 2026)
            let mut c = crate::childtie::spawn(c).map_err(err)?;
            // rclone listens only once it has connected to every cloud (Google Drive: a few seconds). Handing the
            // address out before that = "connection refused" for the player (native player on Linux: "Couldn't
            // stream this clip", 10 Nov 2026) - wait until it answers (or quits: port taken / bad config)
            let ready = loop {
                if !matches!(c.try_wait(), Ok(None)) { break false; }
                if open(port) { break true; }
                if t0.elapsed() > Duration::from_secs(20) { break matches!(c.try_wait(), Ok(None)); }
                std::thread::sleep(Duration::from_millis(100));
            };
            if ready {
                log_line(&format!("cloud: streaming server on port {port} (ready after {:.1} s)", t0.elapsed().as_secs_f32()));
                SERVE_PORT.store(port, Ordering::Relaxed);
                *g = Some((c, port));
                return Ok(format!("http://127.0.0.1:{port}/{}", serve_token()));
            }
            let _ = c.kill();
            let _ = c.wait();
        }
        Err("could not start the streaming server".into())
    }

    /// Thumbnail + length of a cloud-only clip (read over the streaming server, cached like local ones).
    pub fn cloud_thumb(&self, rel: &str) -> Result<Thumb, String> {
        let stem = Path::new(rel).file_stem().ok_or("bad path")?.to_string_lossy().to_string();
        let img = self.thumbs_dir().join(format!("{stem}.jpg"));
        let dur_file = self.thumbs_dir().join(format!("{stem}.dur"));
        if img.exists() && dur_file.exists() {
            return Ok(Thumb { thumb: img.to_string_lossy().into(), duration: fs::read_to_string(&dur_file).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0.0) });
        }
        let url = format!("{}/{}", self.cloud_stream_base()?, self.cpath(rel).split('/').map(url_part).collect::<Vec<_>>().join("/"));
        fs::create_dir_all(self.thumbs_dir()).map_err(err)?;
        let at = self.thumb_time(&stem).map_or("0.5".to_string(), |t| format!("{t:.3}"));
        let _ = ffmpeg().args(["-hide_banner", "-loglevel", "error", "-y", "-ss", &at, "-i", &url, "-frames:v", "1", "-vf", "scale=480:-2", "-q:v", "4"])
            .arg(&img).stdout(Stdio::null()).stderr(Stdio::null()).status();
        let o = hidden("ffprobe").args(["-v", "error", "-show_entries", "format=duration", "-of", "default=nw=1:nk=1", &url]).output().map_err(err)?;
        let d: f64 = String::from_utf8_lossy(&o.stdout).trim().parse().unwrap_or(0.0);
        if d > 0.0 {
            let _ = fs::write(&dur_file, d.to_string());
        }
        Ok(Thumb { thumb: img.to_string_lossy().into(), duration: d })
    }

    /// Background sync, run every few minutes: upload new clips / favourites, download clips from other PCs.
    /// Returns true when the library changed.
    /// Once a week: remove EMPTY folders under Echo/ in your own clouds (Google Drive…) - left by failed moves
    /// and deleted clips. rclone rmdirs never removes a folder that has a file in it; Echo Cloud has no
    /// real folders (its stray share copies are cleaned up by the server).
    fn tidy_cloud_folders(&self, cfg: &crate::settings::Settings) {
        let stamp = self.thumbs_dir().join("cloud_tidy.txt");
        let last: u64 = fs::read_to_string(&stamp).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        if now_unix().saturating_sub(last) < 7 * 86400 { return; }
        let _ = fs::write(&stamp, now_unix().to_string());
        for a in cfg.cloud_accounts.iter().filter(|a| a.provider != "echocloud").cloned() {
            std::thread::spawn(move || {
                let t = Instant::now();
                match rclone_out(&["rmdirs", "--leave-root", &acc_path(&a, "Echo")]) {
                    Ok(_) => log_line(&format!("cloud: tidied empty folders in {} ({} s)", cloud_name(&a.provider), t.elapsed().as_secs())),
                    Err(e) => log_line(&format!("cloud: tidying {} skipped: {e}", cloud_name(&a.provider))),
                }
            });
        }
    }

    pub fn cloud_sync(&self) -> bool {
        if !self.cloud_on() {
            return false;
        }
        let Ok(_one) = self.cloud_lock.try_lock() else { return false };
        // Echo Cloud keys renewed: a running streaming server gets them too (restarted on the same port)
        ec_ensure();
        if EC_NEW_KEYS.swap(false, Ordering::Relaxed) && self.cloud_serve.lock().unwrap().is_some() {
            self.stop_serve();
            let _ = self.cloud_stream_base();
        }
        let cfg = self.settings();
        let mut changed = false;
        let Ok(files) = self.cloud_refresh() else { return false };
        self.tidy_cloud_folders(&cfg);
        // expired own-cloud links take their share copies with them
        self.sweep_own_share_copies();
        let in_cloud: std::collections::HashSet<String> = files.iter().map(|f| f.rel.clone()).collect();
        // 1) uploads
        if cfg.cloud_upload != "off" {
            let favs = self.favorites();
            let st0 = self.cloud_state();
            let no_up = st0.no_upload.clone();
            // "game": like "all", but only once the game is closed (no upload traffic while playing)
            let game_running = self.last_game.lock().unwrap().as_ref().map_or(false, |(_, t)| t.elapsed().as_secs() < 15);
            let every = cfg.cloud_upload == "all" || (cfg.cloud_upload == "game" && !game_running);
            let rel_of = |c: &ClipInfo| if c.folder.is_empty() { format!("{}.mp4", c.name) } else { format!("{}/{}.mp4", c.folder, c.name) };
            // cloud-savings: a clip uploaded only for a share link that now counts as backed up (favourite / auto
            // upload): Echo Cloud keeps it when the link expires
            let clips = self.list_clips();
            let keep: Vec<String> = clips.iter().map(|c| (rel_of(c), c)).filter(|(rel, c)| {
                st0.share_only.contains(rel) && in_cloud.contains(rel) && (favs.contains(&c.name) || (every && c.modified >= cfg.cloud_since))
            }).map(|(rel, _)| rel).collect();
            // ... and one whose PC copy was deleted (it's the only copy now; the native library writes keep_remote itself)
            let root = self.clips_dir();
            let mut keep = keep;
            let extra: Vec<String> = st0.share_only.iter().filter(|r| in_cloud.contains(*r) && !root.join(r).exists() && !keep.contains(*r)).cloned().collect();
            keep.extend(extra);
            if let Err(e) = self.ec_keep(&keep) { log_line(&format!("echo cloud: couldn't keep share-link uploads: {e}")); }
            let todo: Vec<ClipInfo> = clips.into_iter().filter(|c| {
                let rel = rel_of(c);
                !in_cloud.contains(&rel) && (favs.contains(&c.name) || (every && c.modified >= cfg.cloud_since))
                    // the same clip twice on this PC: Echo Cloud has it once, as the other name
                    && !st0.dups.get(&rel).map_or(false, |o| in_cloud.contains(o))
                    && !UP_SKIPPED.lock().unwrap().contains(&rel) // cancelled by hand: not again on its own
                    && !up_busy(&rel) // a share link is sending it right now (it'll be in the cloud after that)
                    && !no_up.contains(&rel) // its cloud copy was deleted on purpose (cloud space manager)
                    && now_unix().saturating_sub(c.modified) > 20 // not still being written
            }).collect();
            for (i, c) in todo.iter().enumerate() {
                // a share link started on it meanwhile: that one sends it (the next sync sees it in the cloud)
                if up_busy(&rel_of(c)) { continue; }
                self.set_busy(&format!("Uploading {} of {}…", i + 1, todo.len()));
                { let mut p = UP_PROGRESS.lock().unwrap(); p.idx = i as u32 + 1; p.count = todo.len() as u32; }
                match self.upload_inner(&c.path, false, false) {
                    Ok(None) => {}
                    // the same clip is already in Echo Cloud under its other name: skip this one, go on with the rest
                    Ok(Some(_)) => continue,
                    Err(_) => {
                        let mut p = UP_PROGRESS.lock().unwrap(); p.idx = 0; p.count = 0;
                        break;
                    }
                }
                if cfg.cloud_free_after && self.cloud_remove_local(&c.path).is_ok() {
                    changed = true;
                }
            }
        }
        // 2) downloads from other PCs
        if cfg.cloud_download {
            let st = self.cloud_state();
            let root = self.clips_dir();
            let todo: Vec<&CloudFile> = files.iter().filter(|f| {
                !root.join(&f.rel).exists() && !st.keep_remote.contains(&f.rel) && f.modified >= cfg.cloud_since
            }).collect();
            for (i, f) in todo.iter().enumerate() {
                self.set_busy(&format!("Downloading {} of {} from the cloud…", i + 1, todo.len()));
                if self.cloud_download(&f.rel).is_ok() {
                    changed = true;
                } else {
                    break;
                }
            }
        }
        self.set_busy("");
        changed
    }
}

/// the cloud list's entry for a clip that is in the cloud at `path` (where it really is under Echo/), made here instead of
/// waiting for the next read of the whole cloud. None = `rel` isn't a clip path.
fn cloud_file_for(rel: &str, path: String, size: u64, modified: u64) -> Option<CloudFile> {
    let p = Path::new(rel);
    Some(CloudFile {
        name: p.file_stem()?.to_string_lossy().to_string(),
        folder: p.parent().map(|x| x.to_string_lossy().to_string()).unwrap_or_default(),
        size,
        modified,
        local: false,
        rel: rel.to_string(),
        path,
    })
}

/// the clip file's own time (seconds), so its cloud-only card keeps its place in the list
fn local_modified(path: &str) -> u64 {
    fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod freed_clip_tests {
    use super::*;
    #[test]
    fn a_freed_clip_gets_its_cloud_entry_with_folder_name_and_place() {
        let f = cloud_file_for("Minecraft/Minecraft 2026-12-10 23-26-09 (Echo).mp4", "2026/12 - December/10 - Thursday/Minecraft/Minecraft 2026-12-10 23-26-09 (Echo).mp4".into(), 347, 1_765_000_000).unwrap();
        assert_eq!(f.folder, "Minecraft");
        assert_eq!(f.name, "Minecraft 2026-12-10 23-26-09 (Echo)");
        assert_eq!(f.rel, "Minecraft/Minecraft 2026-12-10 23-26-09 (Echo).mp4");
        assert!(f.path.starts_with("2026/12"));
        assert_eq!((f.size, f.modified, f.local), (347, 1_765_000_000, false));
        // a clip at the top of the clips folder: no folder
        assert_eq!(cloud_file_for("Clip 2026-12-12 06-45-07 (Echo).mp4", "x".into(), 1, 0).unwrap().folder, "");
    }
}

#[cfg(test)]
mod recent_move_tests {
    use super::*;
    fn cf(rel: &str) -> CloudFile {
        CloudFile { rel: rel.into(), path: format!("2026/11 - November/28 - Saturday/{rel}"), name: String::new(), folder: String::new(), size: 1, modified: 0, local: false }
    }
    #[test]
    fn listing_made_before_a_rename_gets_the_new_name() {
        RECENT_MOVES.lock().unwrap().push(("MC/a.mp4".into(), "MC/clutch.mp4".into(), "2026/11 - November/28 - Saturday/MC/clutch.mp4".into(), Instant::now()));
        // old name only (listed before the move): renamed
        let f = apply_recent_moves(vec![cf("MC/a.mp4"), cf("MC/b.mp4")], Path::new("/nonexistent"));
        assert_eq!(f.iter().map(|f| f.rel.as_str()).collect::<Vec<_>>(), ["MC/clutch.mp4", "MC/b.mp4"]);
        assert_eq!(f[0].name, "clutch");
        assert_eq!(f[0].folder, "MC");
        assert!(f[0].path.ends_with("MC/clutch.mp4"));
        // both (half way through the server's copy): the old one goes, the new one stays once
        let f = apply_recent_moves(vec![cf("MC/a.mp4"), cf("MC/clutch.mp4")], Path::new("/nonexistent"));
        assert_eq!(f.iter().map(|f| f.rel.as_str()).collect::<Vec<_>>(), ["MC/clutch.mp4"]);
        RECENT_MOVES.lock().unwrap().clear();
    }
}
