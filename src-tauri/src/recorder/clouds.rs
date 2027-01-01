//! The user's own clouds through rclone (Google Drive, pCloud, MEGA, Filen, a NAS ...): rclone itself and its
//! encrypted config, connecting and removing accounts, the cloud library (the layout mirrors the clips folder:
//! echo:Echo/<folder>/<name>.mp4), downloads, streaming a cloud clip through rclone's local server, deleting, following
//! renames and moves, and syncing clips between PCs. Uploads and share links are shares.rs. A child module of
//! recorder.rs: the same `impl Recorder`, and it sees the recorder's private helpers.

use super::*;
#[path = "clouddl.rs"]
mod clouddl; // downloads from the cloud into the clips folder

/// Mixes desktop + mic and writes to ffmpeg at exactly real-time pace,
/// padding with silence when nothing is playing (keeps A/V in sync).
/// Tracks per frame: mix, desktop, mic (+ game, Discord, browsers when `apps`).
#[allow(clippy::too_many_arguments)]
/// mic gate: hotkey mute + push-to-talk (live, read by the audio thread)
/// cloud download progress: (rel, bytes so far, total)
/// cloud downloads running now: rel -> (bytes so far, total); also stops the same clip downloading twice at once
pub(super) static DL_PROGRESS: std::sync::LazyLock<Mutex<std::collections::HashMap<String, (u64, u64)>>> = std::sync::LazyLock::new(|| Mutex::new(std::collections::HashMap::new()));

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
    format!("acc_{}:{}", a.id, super::ownserver::clean_root(&a.root))
}

/// "acc_N:<root>/<sub>" (or "acc_N:<sub>" when the account has no root folder)
pub(super) fn acc_path(a: &crate::settings::CloudAccount, sub: &str) -> String {
    let r = acc_remote(a);
    if r.ends_with([':', '/']) { format!("{r}{sub}") } else { format!("{r}/{sub}") }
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
/// 17 Dec 2026 (bug hunt 2, C1): rclone reads `upstreams` as a space-separated CSV list, so a folder with a space
/// ("D:\Game Clips") split in two and new clips went to "D:\Game" and a "Clips" folder in Echo's working directory -
/// such an upstream is quoted the CSV way (inner quotes doubled).
fn union_upstream(a: &crate::settings::CloudAccount) -> String {
    let u = if a.provider == "echocloud" { format!("{}:ro", acc_remote(a)) } else { acc_remote(a) };
    csv_field(&u)
}

fn csv_field(u: &str) -> String {
    if u.contains([' ', '"', '\t']) { format!("\"{}\"", u.replace('"', "\"\"")) } else { u.to_string() }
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
    // also unions made before paths with a space were quoted (C1): rebuilt once
    if cfg.cloud_accounts.len() > 1 && cfg.cloud_accounts.iter().any(|a| a.provider == "echocloud" || a.root.contains([' ', '"'])) {
        let want = cfg.cloud_accounts.iter().map(union_upstream).collect::<Vec<_>>().join(" ");
        let t = rclone_out(&["config", "show", "echo"]).unwrap_or_default();
        let have = t.lines().find_map(|l| l.trim().strip_prefix("upstreams").map(|v| v.trim_start_matches([' ', '=']).trim().to_string()));
        if have.as_deref().is_some_and(|h| h != want) {
            match rebuild_echo_remote(&cfg.cloud_accounts) {
                Ok(()) => log_line("cloud: the combined cloud was rebuilt (Echo Cloud read-only, folders with a space quoted)"),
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
    let ok = |p: &Path| hidden(&p.to_string_lossy()).args(["help", "backend", backend]).output().is_ok_and(|o| o.status.success());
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

fn rclone_cmd() -> Result<Command, String> {
    ec_ensure();
    rclone_cmd_raw()
}

pub(super) fn rclone_cmd_raw() -> Result<Command, String> {
    let mut c = hidden(&ensure_rclone()?.to_string_lossy());
    super::save::maybe_behind(&mut c);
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
        && fs::read_to_string(&conf).is_ok_and(|t| t.starts_with("# Encrypted"))
        && rclone_out(&["listremotes"]).is_ok_and(|l| t.contains('[') == !l.trim().is_empty());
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

/// a browser sign-in (Google Drive, pCloud): rclone waits for the browser on 127.0.0.1:53682 for as long as it takes.
/// 17 Dec 2026 (bug hunt 2, C4): closing the tab left it waiting for ever (outliving Echo), and every later try failed
/// with "address already in use" - now it's tied to Echo and given up after 5 minutes.
/// 20 Dec 2026: a second try within those 5 minutes (the tab was closed, "Connect" again) met its own first one on that
/// port. The newest sign-in wins: an older one still waiting stops first.
fn rclone_oauth(args: &[&str]) -> Result<String, String> {
    use std::io::Read;
    static NEWEST: AtomicU32 = AtomicU32::new(0);
    static ONE: Mutex<()> = Mutex::new(());
    let me = NEWEST.fetch_add(1, Ordering::Relaxed) + 1;
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut c = rclone_cmd()?;
    c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut ch = crate::childtie::spawn(c).map_err(err)?;
    let (mut so, mut se) = (ch.stdout.take(), ch.stderr.take());
    let out = std::thread::spawn(move || { let mut s = String::new(); if let Some(o) = so.as_mut() { let _ = o.read_to_string(&mut s); } s });
    let errs = std::thread::spawn(move || { let mut s = String::new(); if let Some(e) = se.as_mut() { let _ = e.read_to_string(&mut s); } s });
    let end = Instant::now() + Duration::from_secs(5 * 60);
    let status = loop {
        if let Some(s) = ch.try_wait().map_err(err)? {
            break Some(s);
        }
        if Instant::now() > end || NEWEST.load(Ordering::Relaxed) != me {
            let _ = ch.kill();
            let _ = ch.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    let (o, e) = (out.join().unwrap_or_default(), errs.join().unwrap_or_default());
    match status {
        None => {
            log_line("cloud: the browser sign-in wasn't finished in 5 minutes - stopped");
            Err("The sign-in in your browser wasn't finished - try again".into())
        }
        Some(s) if s.success() => Ok(o),
        Some(_) => {
            let last = e.trim().lines().last().unwrap_or("rclone failed").to_string();
            log_line(&format!("cloud: rclone sign-in failed: {last}"));
            Err(last)
        }
    }
}

pub(super) fn rclone_out(args: &[&str]) -> Result<String, String> {
    let o = rclone_cmd()?.args(args).args(super::s3check::folder_flags(args)).output().map_err(err)?;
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
/// `rel`: the clip it's for (its Cancel stops it)
pub(super) fn rclone_progress(rel: &str, args: &[&str], on_bytes: impl Fn(u64, u64)) -> Result<(), String> {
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
    let watch = { let (ch, done, rel) = (ch.clone(), done.clone(), rel.to_string()); std::thread::spawn(move || {
        while !done.load(Ordering::Relaxed) {
            if super::up_cancelled(&rel) { let _ = ch.lock().unwrap().kill(); return true; }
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
const OAUTH_PAGE: &str = r##"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{{ if .OK }}Connected to Echo{{ else }}Echo couldn't connect{{ end }}</title><style>*{box-sizing:border-box}body{margin:0;min-height:100vh;display:grid;place-items:center;background:radial-gradient(900px 500px at 50% -10%,#2a2150 0%,#0e0f13 60%);color:#eceef2;font:15px/1.55 system-ui,"Segoe UI",Roboto,Arial,sans-serif;padding:24px}.c{width:100%;max-width:440px;background:#16181d;border:1px solid #262a31;border-radius:18px;padding:34px 30px 28px;text-align:center;box-shadow:0 30px 80px #0008}.logo{width:56px;height:56px;border-radius:15px;margin:0 auto 18px;overflow:hidden;background:linear-gradient(149deg,#9072ff 7%,#6447e6 93%);box-shadow:0 10px 30px #7c5cff55}.st{width:44px;height:44px;border-radius:50%;margin:-4px auto 14px;display:grid;place-items:center;font-size:22px;font-weight:700}.ok{background:#3fb27f22;color:#3fb27f}.bad{background:#e5534b22;color:#e5534b}h1{font-size:22px;margin:0 0 8px}p{color:#a0a6b1;margin:0 0 6px}.small{font-size:12.5px;color:#6b7280;margin-top:18px}.err{margin-top:14px;text-align:left;background:#0e0f13;border:1px solid #262a31;border-radius:10px;padding:10px 12px;font-size:12.5px;color:#c9ccd3;word-break:break-word}</style></head><body><div class="c"><div class="logo"><svg width="56" height="56" viewBox="0 0 1024 1024" aria-hidden="true"><path fill="#5f44dd" d="M-14 675C240 724 560 733 760 700C870 682 960 640 1038 578V1040H-14Z"/><path fill="#513aba" d="M-14 820C220 725 430 705 610 708C760 711 900 748 1038 778V1040H-14Z"/><path fill="#cbbdff" d="M638 172C642 143 653 118 674 100C727 128 761 202 749 309L689 315L630 231ZM140 601L176 457L252 382L403 382L571 432L710 491L682 508L640 549L622 583L487 625L370 735L262 810C197 742 159 687 140 601Z"/><path fill="#fff" d="M262 810C369 630 490 555 640 549C689 549 794 570 860 475C864 470 867 471 871 477C882 493 885 523 885 555C885 713 745 912 516 916C422 916 327 878 262 810Z"/><path fill="#bcaaff" d="M746 547L701 574L672 600L646 630L624 665L648 656L666 650L704 644L722 643L740 645L756 649L766 652L692 763L746 753L779 744L811 733L840 719L851 698L867 657L874 636L882 595L885 555L884 528L880 500L874 481L868 473L863 472L843 496L834 505L815 521L785 536L764 543Z"/><path fill="#2a1e62" d="M640 549C689 543 794 563 860 475C794 599 689 578 640 549Z"/><path fill="#fff" d="M140 601C109 452 182 352 238 296C301 233 403 195 487 190C487 158 496 118 519 90C578 101 627 157 648 225C695 244 728 271 749 312C774 362 757 412 812 461L821 486C769 513 723 518 682 508C610 490 525 420 405 420C286 420 170 481 140 601Z"/><path fill="#1e1545" d="M575 334C616 374 678 406 754 396C734 435 714 444 685 444C656 444 599 422 575 334Z"/><path fill="#cbbdff" d="M535 127C578 143 605 177 617 217C586 225 548 217 519 200C517 175 522 150 535 127Z"/><path fill="#7c61f6" d="M684 132C719 160 741 207 740 268C729 246 706 226 676 214C670 185 672 157 684 132Z"/><path fill="#fff" d="M812 461C822 470 831 481 821 486L804 486Z"/></svg></div>{{ if .OK }}<div class="st ok">&#10003;</div><h1>You're connected</h1><p>Your cloud is now linked to Echo.</p><p>You can close this tab and go back to Echo - it finishes setting up by itself.</p>{{ else }}<div class="st bad">!</div><h1>That didn't work</h1><p>Echo couldn't connect to your cloud. Close this tab, go back to Echo and try again.</p><div class="err">{{ .Name }}{{ if .Description }}<br>{{ .Description }}{{ end }}{{ if .Code }}<br>Code: {{ .Code }}{{ end }}</div>{{ end }}<p class="small">Echo · echoclip.link</p></div></body></html>"##;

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
        super::listfile::read(&self.thumbs_dir().join("cloud.json"))
    }

    pub(super) fn save_cloud_state(&self, st: &CloudState) {
        super::listfile::save(&self.thumbs_dir().join("cloud.json"), &serde_json::to_string(st).unwrap_or_default());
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
        let mut ec_signin: Option<(String, String)> = None;
        let mut tries = super::ownserver::Tries::new();
        let made = match provider {
            "pcloud" => rclone_oauth(&["config", "create", &name, "pcloud", "config_template", OAUTH_PAGE]),
            // drive.file: Echo only sees the files it made itself, not the rest of the Drive.
            // Echo's own Google login (project "Echo" in Google Cloud, desktop client "Echo app
            // (rclone)") instead of rclone's shared one, which Google is retiring. A desktop app's
            // "secret" isn't secret (Google says so - it ships inside every copy). Accounts connected before keep
            // rclone's login: drive.file only shows files made with the SAME login, so switching them would hide
            // their clips.
            "gdrive" if GDRIVE_CLIENT_SECRET.is_empty() => {
                log_line("cloud: this build has no Google login of its own - using rclone's");
                rclone_oauth(&["config", "create", &name, "drive", "scope", "drive.file", "config_template", OAUTH_PAGE])
            }
            "gdrive" => rclone_oauth(&["config", "create", &name, "drive", "scope", "drive.file",
                "client_id", GDRIVE_CLIENT_ID, "client_secret", GDRIVE_CLIENT_SECRET, "config_template", OAUTH_PAGE]),
            "mega" => {
                need(user, "MEGA email")?; need(pass, "MEGA password")?;
                // flags first and "--": a password like "-Summer2026!" is a value, not a flag (bug hunt 2 C5)
                // rclone signs in once and keeps the session, so the 2FA code is only needed now
                let mut a = vec!["config", "create", "--obscure", "--", &name, "mega", "user", user.trim(), "pass", pass];
                if !code.trim().is_empty() { a.extend(["2fa", code.trim()]); }
                rclone_out(&a)
            }
            "filen" => {
                need(user, "Filen email")?; need(pass, "Filen password")?;
                rclone_supports("filen")?;
                let key = super::filenkey::api_key(user.trim(), pass, code.trim())?;
                rclone_out(&["config", "create", "--obscure", "--", &name, "filen", "email", user.trim(), "password", pass, "api_key", &key])
            }
            "webdav" => {
                let url = x("url"); need(&url, "server address")?;
                label = url.clone();
                tries = super::ownserver::dav_tries(&url, user.trim(), |u| crate::net::get_json(u).ok());
                rclone_out(&["config", "create", "--obscure", "--", &name, "webdav", "url", &url, "vendor", "other",
                    "user", user.trim(), "pass", pass])
            }
            "sftp" => {
                let host = x("host"); need(&host, "server address")?; need(user, "user name")?;
                let port = if x("port").is_empty() { "22".to_string() } else { x("port") };
                label = format!("{}@{host}", user.trim());
                root = super::ownserver::sftp_root(&x("path"));
                // the server's key is remembered at the first connection: another server at that address gets no password
                let mut a = vec!["config", "create", "--obscure", "--", &name, "sftp", "host", &host, "user", user.trim(), "port", &port, "pin_host_key", "true"];
                if !pass.is_empty() { a.extend(["pass", pass]); } else { tries = super::ownserver::key_tries(&super::ownserver::home(), super::ownserver::agent()); }
                rclone_out(&a)
            }
            "s3" => {
                let (ep, bucket) = (x("url"), x("bucket").trim_matches('/').to_string()); need(&ep, "endpoint address")?; need(&bucket, "bucket name")?;
                need(user, "access key")?; need(pass, "secret key")?;
                label = format!("{bucket} @ {ep}");
                root = bucket;
                rclone_out(&["config", "create", "--", &name, "s3", "provider", "Other", "endpoint", &ep,
                    "access_key_id", user.trim(), "secret_access_key", pass.trim()])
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
                if token.is_empty() { return Err("Echo Cloud didn't sign you in. Try again.".into()); }
                // 17 Dec 2026 (bug hunt 2, C7): the token is saved only once the account is fully added - saved here, a
                // failed /creds or rclone step left Echo half signed in, with no Sign out to clear it
                ec_signin = Some((token.clone(), email.clone()));
                let j = ec_call(&api, "POST", "/creds", &token, Some(serde_json::json!({})))
                    .map_err(|e| format!("{e} (the code from the email is used up - ask for a new one)"))?;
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
                super::ownserver::check_folder(Path::new(&path), &self.clips_dir())?;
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
        let opened = match provider {
            "s3" => super::s3check::open_storage(&name, &acc).and_then(|_| super::s3check::try_storage(&acc, super::s3check::NOT_S3)),
            "webdav" | "sftp" | "folder" => super::ownserver::open(&name, &acc, &tries),
            _ => rclone_out(&["mkdir", &acc_path(&acc, "Echo")]).map(|_| ()).map_err(|e| format!("Signed in, but the cloud didn't answer: {e}")),
        };
        if let Err(e) = opened {
            let _ = rclone_out(&["config", "delete", &name]);
            return Err(e);
        }
        let mut all = accs.clone();
        all.push(acc);
        rebuild_echo_remote(&all)?;
        {
            let mut c = self.cfg.lock().unwrap();
            if let Some((t, e)) = ec_signin.take() {
                c.ec_token = t;
                c.ec_email = e;
            }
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
            let held = super::statelock::hold();
            let mut m = self.links();
            m.retain(|_, e| e.key.is_empty());
            self.save_links(&m);
            drop(held);
        }
        all.retain(|a| a.id != id);
        let _ = rclone_out(&["config", "delete", &format!("acc_{id}")]);
        // the last listing still has that cloud's clips: the library must not show them any more.
        // The other clouds' clips come back with the next listing (the sync runs right after).
        let held = super::statelock::hold();
        let mut st = self.cloud_state();
        upasked::signed_out(&mut st, all.is_empty());
        self.save_cloud_state(&st);
        drop(held);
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
        let held = super::statelock::hold();
        let mut st = self.cloud_state();
        upasked::signed_out(&mut st, true);
        self.save_cloud_state(&st);
        drop(held);
        super::listfile::remove(&self.thumbs_dir().join("links.json"));
        let mut c = self.cfg.lock().unwrap();
        c.cloud.clear();
        c.cloud_accounts.clear();
        let _ = c.save();
        ec_sync_state(&c, 0);
        log_line("cloud: signed out");
    }

    pub fn cloud_info(&self) -> CloudInfo {
        // on a copy: migrate_cloud runs rclone, and the settings stayed locked meanwhile - a clip key waited for them
        // (16 Dec 2026, bug hunt C8). Only a moved login (one more account) is written back; the save after it puts
        // back anything the copy's own save missed
        {
            let mut c = self.settings();
            let n = c.cloud_accounts.len();
            migrate_cloud(&mut c);
            if c.cloud_accounts.len() != n {
                let mut g = self.cfg.lock().unwrap();
                g.cloud_accounts = c.cloud_accounts;
                let _ = g.save();
            }
        }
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
                let r = match super::ownserver::gone(std::slice::from_ref(a)) {
                    Some(e) => Err(e.to_string()),
                    None => rclone_out(&["about", &acc_remote(a), "--json"]),
                };
                if t0.elapsed() > Duration::from_secs(2) { log_line(&format!("cloud: {} space check took {:.1} s", a.provider, t0.elapsed().as_secs_f32())); }
                match r {
                    Ok(j) => if let Ok(v) = serde_json::from_str::<serde_json::Value>(&j) {
                        ai.used = v["used"].as_u64().unwrap_or(0);
                        ai.total = v["total"].as_u64().unwrap_or(0);
                    },
                    // S3 can't say how full it is, that's no error
                    Err(e) if e.contains("doesn't support about") => {}
                    Err(e) => ai.error = super::ownserver::plain(&e).map_or(e, String::from),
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
        let accs = self.settings().cloud_accounts;
        if let Some(e) = super::ownserver::gone(&accs) { return Err(e.into()); }
        let upload_times = super::ownserver::upload_times(&accs);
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
            let modified = if upload_times { super::ownserver::made(&path, modified) } else { modified };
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
        let files = apply_recent_moves(super::cloudsilent::whole(files, &self.cloud_state().files, &accs), &root);
        let held = super::statelock::hold();
        let mut st = self.cloud_state();
        st.files = files.clone();
        st.seen = now_unix();
        self.save_cloud_state(&st);
        drop(held);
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

    /// Free up space: delete the PC copy once the cloud has the whole file (thumbnail stays).
    pub fn cloud_remove_local(&self, path: &str) -> Result<(), String> {
        let rel = self.rel_of(path).ok_or("not a clip")?;
        let size = fs::metadata(path).map_err(err)?.len();
        let _one = super::cloudlimit::TAKING.lock().unwrap_or_else(|e| e.into_inner());
        let j = rclone_out(&["lsjson", &remote(&self.cpath(&rel))]).map_err(|_| "This clip isn't in the cloud yet - upload it first".to_string())?;
        let v: Vec<serde_json::Value> = serde_json::from_str(&j).unwrap_or_default();
        // cloud-savings: Echo Cloud may hold the smaller copy Echo made of exactly this file
        let cloud_size = v.first().and_then(|f| f["Size"].as_u64());
        // an AV1 clip uploaded before Echo remembered its H.264 copy - check that copy on this PC
        if !cloud_size.is_some_and(|c| self.same_clip(&self.cloud_state(), &rel, c, size) || self.h264_copy_matches(path, &rel, c, size)) {
            return Err("The cloud copy isn't complete yet - upload it first".into());
        }
        // uploaded only for a share link: Echo Cloud must keep it now (it's the only copy left)
        if self.cloud_state().share_only.contains(&rel) {
            self.ec_keep(std::slice::from_ref(&rel)).map_err(|e| format!("Couldn't reach Echo Cloud to keep this clip - try again ({e})"))?;
        }
        // 12 Dec 2026: the cloud list knows the clip BEFORE its file goes. The list only grows when the whole cloud is
        // read again (cloud_refresh), so a clip uploaded since then had no cloud-only card yet: the library dropped it
        // when the file went and brought it back after the next read - it looked deleted for a moment
        let held = super::statelock::hold();
        let mut st = self.cloud_state();
        if let Some(f) = cloud_file_for(&rel, self.cpath(&rel), cloud_size.unwrap_or(size), local_modified(path)).filter(|_| !st.files.iter().any(|f| f.rel == rel)) {
            st.files.push(f);
            self.save_cloud_state(&st);
        }
        drop(held);
        // asked last: it can be opened while the cloud answers
        if super::autodel::is_edited(path) {
            return Err("This clip is open in the editor".into());
        }
        // ... or be another video by now
        if fs::metadata(path).map_err(err)?.len() != size {
            return Err("The clip changed meanwhile - try again".into());
        }
        fs::remove_file(path).map_err(err)?;
        self.remove_if_empty(Path::new(path).parent());
        let held = super::statelock::hold();
        let mut st = self.cloud_state();
        st.keep_remote.insert(rel.clone());
        st.own.by_hand(&rel); // the ones that free up space say otherwise right after
        self.save_cloud_state(&st);
        drop(held);
        log_line(&format!("cloud: removed PC copy of {rel}"));
        Ok(())
    }

    pub fn cloud_delete(&self, rel: &str) -> Result<(), String> {
        self.cloud_delete_by(rel, false)
    }
    /// `limit`: the Cloud limit takes it. It waits for every cloud's answer (up to 100 in a row, next to a game), and a clip still on this PC
    /// goes on a list of its own: a star or an upload by hand sends it up again
    pub(super) fn cloud_delete_by(&self, rel: &str, limit: bool) -> Result<(), String> {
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
        if limit && !server_ok && cfg.cloud_accounts.iter().any(|a| a.provider == "echocloud") {
            return Err("Echo Cloud didn't delete it".into()); // gone from the other cloud alone, it would count as gone here and stay there
        }
        if server_ok && !only_ec && limit {
            // most clips are in one of the clouds only: not there = gone
            if let Err(e) = rclone_out(&["deletefile", "--retries", "1", &remote(&cp)]) {
                if !e.contains("not found") { return Err(e); }
            }
        } else if server_ok && !only_ec {
            // Echo Cloud's copy is gone; a copy on the other clouds (Google Drive answers slowly) is removed in the
            // background, so the button doesn't wait ~10 s for a copy that usually isn't there
            let cp2 = cp.clone();
            std::thread::spawn(move || { let _ = rclone_out(&["deletefile", "--retries", "1", &remote(&cp2)]); });
        } else if !server_ok {
            rclone_out(&["deletefile", "--retries", "1", &remote(&cp)])?;
        }
        let held = super::statelock::hold();
        let mut st = self.cloud_state();
        st.files.retain(|f| f.rel != rel);
        st.keep_remote.remove(rel);
        st.share_only.remove(rel);
        st.smaller.remove(rel);
        st.h264.remove(rel);
        st.dups.retain(|k, v| k != rel && v != rel);
        // still on this PC: the background sync must not upload it straight back
        let here = self.clips_dir().join(rel).exists();
        if limit { st.own.taken(rel, here); } else { st.own.gone(rel); }
        if here && !limit { st.no_upload.insert(rel.to_string()); }
        self.save_cloud_state(&st);
        drop(held);
        log_line(&format!("cloud: deleted {rel}"));
        Ok(())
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
            let _held = super::statelock::hold();
            let mut m = self.links();
            if let Some(mut e) = m.remove(&old_rel) {
                if e.key == format!("Echo/{}", old_p.trim_start_matches('/')) { e.key = format!("Echo/{}", new_p.trim_start_matches('/')); }
                m.insert(new_rel.clone(), e);
                self.save_links(&m);
            }
        }
        self.asked_renamed(&old_rel, &new_rel);
        if !self.cloud_on() || !self.cloud_state().files.iter().any(|f| f.rel == old_rel) {
            return;
        }
        let held = super::statelock::hold();
        let mut st = self.cloud_state();
        // keep the date folder: only the part after it changes (old_p / new_p above)
        for f in st.files.iter_mut().filter(|f| f.rel == old_rel) {
            f.rel = new_rel.clone();
            f.path = new_p.clone();
        }
        // cloud-savings marks follow the clip (the server moves its own with /move)
        if st.share_only.remove(&old_rel) { st.share_only.insert(new_rel.clone()); }
        if let Some(v) = st.smaller.remove(&old_rel) { st.smaller.insert(new_rel.clone(), v); }
        if let Some(v) = st.whole.remove(&old_rel) { st.whole.insert(new_rel.clone(), v); }
        if st.h264.remove(&old_rel) { st.h264.insert(new_rel.clone()); }
        st.own.renamed(&old_rel, &new_rel);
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
        drop(held);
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
            // at normal priority also when the round that comes by itself starts it: a clip opened later plays from this same server
            let mut c = super::save::aloud(rclone_cmd)?;
            // --dir-cache-time 10s (26 Nov 2026): rclone remembers a folder's list for 5 min by default - a clip that
            // reached the cloud after that (a share-first original moved into place, an upload from another PC) was
            // "not found" for minutes: "Couldn't stream this clip" + a full download on every open
            c.args(["serve", "http", CLOUD_ROOT, "--read-only", "--addr", &format!("127.0.0.1:{port}"), "--vfs-cache-mode", "minimal",
                    "--dir-cache-time", "10s", "--baseurl", &format!("/{}", serve_token()), super::s3check::NO_HEAD])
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

    /// Something waits for the round every 5 minutes: clips from other PCs, a round that didn't get through, uploads that failed or free up
    /// space, a server somebody watches from
    pub fn cloud_has_work(&self) -> bool {
        let c = self.settings();
        LEFT.load(Ordering::Relaxed) || c.cloud_download || c.cloud_free_after || uphold::waiting() > 0 || self.cloud_serve.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    /// the round that comes by itself: its rclone runs behind a game (24 Dec 2026, it ran at normal priority every 5 minutes)
    pub fn cloud_sync_behind(&self) -> bool {
        super::save::quietly(|| self.cloud_sync())
    }

    pub fn cloud_sync(&self) -> bool {
        if !self.cloud_on() {
            uphold::none();
            LEFT.store(false, Ordering::Relaxed);
            return false;
        }
        LEFT.store(true, Ordering::Relaxed); // until this round got through
        let Ok(_one) = self.cloud_lock.try_lock() else { return false };
        // Echo Cloud keys renewed: a running streaming server gets them too (restarted on the same port)
        ec_ensure();
        if EC_NEW_KEYS.swap(false, Ordering::Relaxed) && self.cloud_serve.lock().unwrap().is_some() {
            self.stop_serve();
            let _ = self.cloud_stream_base();
        }
        let cfg = self.settings();
        let mut changed = false;
        let files = self.cloud_refresh();
        if self.cloud_on() { uphold::listed(files.is_ok(), self.cloud_state().seen, now_unix()); }
        let Ok(files) = files else { return false };
        self.tidy_cloud_folders(&cfg);
        // expired own-cloud links take their share copies with them
        self.sweep_own_share_copies();
        let in_cloud: std::collections::HashSet<String> = files.iter().map(|f| f.rel.clone()).collect();
        changed |= self.free_waiting(cfg.cloud_free_after, &in_cloud);
        changed |= self.cloud_limit_keep(cfg.cloud_max_gb, &files);
        let asked = self.asked_left(&in_cloud); // picked in the Library: they go up whatever the setting says
        { let root = self.clips_dir(); uphold::keep(|rel| (cfg.cloud_upload != "off" || asked.contains(rel)) && !in_cloud.contains(rel) && root.join(rel).exists()); }
        // 1) uploads
        let mut through = true;
        if cfg.cloud_upload != "off" || !asked.is_empty() {
            let favs = if cfg.cloud_upload != "off" { self.favorites() } else { Default::default() };
            let st0 = self.cloud_state();
            let no_up = st0.no_upload.clone();
            let taken = st0.own.over_the_limit(&self.clips_dir());
            // "game": like "all", but only once the game is closed (no upload traffic while playing)
            let game_running = self.last_game.lock().unwrap().as_ref().map_or(false, |(_, t)| t.elapsed().as_secs() < 15);
            let every = cfg.cloud_upload == "all" || (cfg.cloud_upload == "game" && !game_running);
            let rel_of = upasked::name_in_cloud;
            let auto = |c: &ClipInfo| favs.contains(&c.name) || (every && c.modified >= cfg.cloud_since && !secondfile::is_second(&c.name));
            // cloud-savings: a clip uploaded only for a share link that now counts as backed up (favourite / auto
            // upload): Echo Cloud keeps it when the link expires
            let clips = self.list_clips();
            let keep: Vec<String> = clips.iter().map(|c| (rel_of(c), c)).filter(|(rel, c)| {
                st0.share_only.contains(rel) && in_cloud.contains(rel) && (asked.contains(rel) || auto(c))
            }).map(|(rel, _)| rel).collect();
            // ... and one whose PC copy was deleted (it's the only copy now; the native library writes keep_remote itself)
            let root = self.clips_dir();
            let mut keep = keep;
            let extra: Vec<String> = st0.share_only.iter().filter(|r| in_cloud.contains(*r) && !root.join(r).exists() && !keep.contains(*r)).cloned().collect();
            keep.extend(extra);
            if let Err(e) = self.ec_keep(&keep) { log_line(&format!("echo cloud: couldn't keep share-link uploads: {e}")); }
            let todo: Vec<ClipInfo> = clips.into_iter().filter(|c| {
                let rel = rel_of(c);
                !in_cloud.contains(&rel) && (asked.contains(&rel) || auto(c))
                    // the same clip twice on this PC: Echo Cloud has it once, as the other name
                    && !st0.dups.get(&rel).map_or(false, |o| in_cloud.contains(o))
                    && !UP_SKIPPED.lock().unwrap().contains(&rel) // cancelled by hand: not again on its own
                    && !uphold::waits(&rel, ec_space_left()) // couldn't go up a while ago
                    && !up_busy(&rel) // a share link is sending it right now (it'll be in the cloud after that)
                    && (asked.contains(&rel) || !no_up.contains(&rel)) // its cloud copy was deleted on purpose (cloud space manager)
                    && (asked.contains(&rel) || favs.contains(&c.name) || !taken(&rel)) // the Cloud limit took it
                    && { let done = now_unix().saturating_sub(c.modified) > 20; through &= done; done } // not still being written; last, it says so for the next round
            }).collect();
            let mut round = uphold::Round::default();
            for (i, c) in todo.iter().enumerate() {
                if round.too_big(fs::metadata(&c.path).map_or(0, |m| m.len())) { continue; }
                // a share link started on it meanwhile: that one sends it (the next sync sees it in the cloud)
                if up_busy(&rel_of(c)) { continue; }
                self.set_busy(&format!("Uploading {} of {}…", i + 1, todo.len()));
                { let mut p = UP_PROGRESS.lock().unwrap(); p.idx = i as u32 + 1; p.count = todo.len() as u32; }
                match save::quietly(|| self.upload_inner(&c.path, false, false)) {
                    Ok(None) => round.sent(),
                    // the same clip is already in Echo Cloud under its other name: skip this one, go on with the rest
                    Ok(Some(_)) => { round.sent(); continue }
                    Err(e) if round.failed(&rel_of(c), &e, ec_space_left()) => {
                        log_line(&format!("cloud: {} didn't go up ({e}), on with the next clip", rel_of(c)));
                        through = false;
                        continue;
                    }
                    Err(e) => {
                        through = false;
                        if e == "Upload cancelled" && asked.contains(&rel_of(c)) { self.asked_cancelled(); }
                        break;
                    }
                }
                // one picked by hand stays on this PC, like one uploaded from its cloud menu
                if cfg.cloud_free_after && auto(c) { changed |= self.free_or_later(&rel_of(c), &c.path); }
            }
            round.end();
            // however it ended: "2 of 3" stood at the next upload by hand
            { let mut p = UP_PROGRESS.lock().unwrap(); p.idx = 0; p.count = 0; }
        }
        // 2) downloads from other PCs
        if cfg.cloud_download {
            let st = self.cloud_state();
            let root = self.clips_dir();
            // `files` is from the start of the round: one the Cloud limit took since can't be fetched
            let still: std::collections::HashSet<&str> = st.files.iter().map(|f| f.rel.as_str()).collect();
            let todo: Vec<&CloudFile> = files.iter().filter(|f| {
                still.contains(f.rel.as_str()) && !root.join(&f.rel).exists() && !st.keep_remote.contains(&f.rel) && f.modified >= cfg.cloud_since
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
        LEFT.store(!through, Ordering::Relaxed);
        changed
    }
}

/// The last round didn't get through: no answer from the cloud, a clip that failed or was still too new, another cloud job in its way. It comes again after 5 minutes,
/// also in the tray (gamecheck.rs `sync_due`). True at the start: what waits from last time isn't known yet
static LEFT: AtomicBool = AtomicBool::new(true);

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
pub(super) fn local_modified(path: &str) -> u64 {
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

#[cfg(test)]
mod union_tests {
    use super::*;

    /// Go's encoding/csv with ' ' as the separator - how rclone splits `upstreams`
    fn go_csv_split(s: &str) -> Vec<String> {
        let (mut out, mut cur, mut q, mut chars) = (vec![], String::new(), false, s.chars().peekable());
        while let Some(c) = chars.next() {
            match c {
                '"' if q && chars.peek() == Some(&'"') => { cur.push('"'); chars.next(); }
                '"' => q = !q,
                ' ' if !q => { if !cur.is_empty() { out.push(std::mem::take(&mut cur)); } }
                c => cur.push(c),
            }
        }
        if !cur.is_empty() { out.push(cur); }
        out
    }

    #[test]
    fn union_upstreams_keep_paths_with_spaces() {
        let acc = |id, p: &str, root: &str| crate::settings::CloudAccount { id, provider: p.into(), label: String::new(), root: root.into() };
        let accs = [acc(1, "echocloud", ""), acc(2, "local", "D:\\Game Clips"), acc(3, "sftp", "/mnt/nas/say \"hi\"")];
        let ups = accs.iter().map(union_upstream).collect::<Vec<_>>().join(" ");
        assert_eq!(go_csv_split(&ups), ["acc_1::ro", "acc_2:D:\\Game Clips", "acc_3:/mnt/nas/say \"hi\""]);
        // plain ones stay as they were (an old union isn't rebuilt for nothing)
        assert_eq!(union_upstream(&acc(4, "gdrive", "Echo")), "acc_4:Echo");
    }
}
