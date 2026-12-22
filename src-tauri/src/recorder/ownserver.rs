//! Own servers and folders as a cloud (WebDAV, SFTP, a NAS folder): the address as people type it, what kind of WebDAV server it
//! is, which SSH key works, answers in words a person can act on, and a folder whose drive isn't connected right now.

use super::clouds::{acc_path, rclone_out};
use super::log_line;
use crate::settings::CloudAccount;
use std::path::{Path, PathBuf};

/// For the first connection: a wrong address says so within half a minute (rclone alone keeps trying for many minutes).
pub(super) const QUICK: [&str; 8] = ["--contimeout", "10s", "--timeout", "15s", "--low-level-retries", "1", "--retries", "1"];

pub(super) const WRONG_LOGIN: &str = "The server didn't accept the user name or the password.";
const NO_ANSWER: &str = "Echo can't reach that server. Check the address and the port, and that the server is on.";
const NO_TRUST: &str = "This PC doesn't trust the server's certificate, so Echo won't send your password there. Give the server a valid certificate, or use its http:// address at home.";
const NO_WRITE: &str = "Connected, but that account may not save files there. Pick another folder or give it write access.";
const NOT_DAV: &str = "That address answers, but not like WebDAV. Check the path after the server's name.";
const NEW_HOST_KEY: &str = "The server has another identity than when you added it. If you set it up again yourself, remove it here and add it again.";
const NO_KEY: &str = "Echo found no SSH key on this PC that the server accepts. Type the password instead, or add your key to the server.";
const IN_CLIPS: &str = "That folder is inside your clips folder. Pick one outside it, or every copy would count as a new clip.";
const GONE: &str = "Echo's folder isn't there right now. Connect the drive or the network share. If you deleted the folder, remove it here and add it again.";

/// rclone's last line as something a person can act on. None = nothing known, the caller says it as it is
pub(super) fn plain(e: &str) -> Option<&'static str> {
    let has = |l: &[&str]| l.iter().any(|w| e.contains(w));
    Some(if has(&["host key mismatch"]) { NEW_HOST_KEY }
        else if has(&["x509:", "certificate"]) { NO_TRUST }
        else if has(&["401 Unauthorized", "unable to authenticate"]) { WRONG_LOGIN }
        else if has(&["connection refused", "no such host", "network is unreachable", "no route to host", "i/o timeout", "deadline exceeded", "timeout awaiting"]) { NO_ANSWER }
        else if has(&["permission denied", "Permission denied", "403 Forbidden", "read-only file system", "Access is denied"]) { NO_WRITE }
        else { return None })
}

const NO_LINKS: &str = "Echo can't make a link on this cloud. Share links that play in Discord need Echo Cloud.";

/// What to say when a link on an own cloud didn't work. SFTP, WebDAV and folders have no links; rclone also can't sign one for an S3
/// server behind a proxy (`sign_accept_encoding = false`) and then only says "not found: FixupRequest" (21 Dec 2026).
pub(super) fn no_link(e: &str) -> String {
    let never = ["doesn't support public links", "optional feature not implemented", "not found: FixupRequest"];
    if never.iter().any(|w| e.contains(w)) { NO_LINKS.into() } else { format!("Couldn't make a link: {e}") }
}

/// Somebody with Echo Cloud ends up at their own cloud only when Echo Cloud refused (full, offline): then that reason is the one to
/// show, not that they need Echo Cloud. `refused` = what Echo Cloud said.
pub(super) fn why_no_link(own: String, refused: Option<&str>) -> String {
    match refused {
        Some(w) if own == NO_LINKS => format!("Couldn't make a link: {w}"),
        _ => own,
    }
}

/// "cloud.example.com/dav" typed without https:// in front
pub(super) fn with_scheme(typed: &str) -> String {
    let t = typed.trim();
    if t.contains("://") { t.to_string() } else { format!("https://{}", t.trim_start_matches('/')) }
}

/// rclone settings to try for a new account, one after the other
pub(super) type Tries = Vec<Vec<(&'static str, String)>>;

/// WebDAV: Nextcloud and ownCloud are told apart by their own status page, because rclone has to know. Only then clips keep their
/// date, and Nextcloud takes a big clip in pieces instead of refusing it. Any other server stays "other".
/// `status` = GET that address as JSON (no login is sent).
pub(super) fn dav_tries(typed: &str, user: &str, status: impl Fn(&str) -> Option<serde_json::Value>) -> Tries {
    let url = with_scheme(typed).trim_end_matches('/').to_string();
    let cut = ["/remote.php", "/index.php", "/apps/"].iter().filter_map(|w| url.find(w)).min();
    let base = &url[..cut.unwrap_or(url.len())];
    let set = |url: String, vendor: &str| vec![("url", url), ("vendor", vendor.to_string())];
    let Some(s) = status(&format!("{base}/status.php")).filter(|s| s["versionstring"].is_string()) else { return vec![set(url, "other")] };
    let path = url.find("/remote.php").map(|i| &url[i + "/remote.php".len()..]);
    let own = [&s["product"], &s["productname"]].iter().any(|n| n.as_str().unwrap_or("").to_lowercase().contains("owncloud"));
    if own {
        return vec![set(if path.is_some() { url.clone() } else { format!("{base}/remote.php/webdav") }, "owncloud")];
    }
    // pieces only work at /dav/files/<user>, not at the older /webdav address
    let files = format!("{base}/remote.php/dav/files/{}", super::shares::url_part(user));
    match path {
        Some(p) if p.starts_with("/dav/files/") => vec![set(url, "nextcloud")],
        // signed in with an email: the user's folder has another name, then the older address works, without pieces
        p => {
            let sub = p.and_then(|p| p.strip_prefix("/webdav")).unwrap_or("");
            let mut whole = set(format!("{base}/remote.php/webdav{sub}"), "nextcloud");
            whole.push(("nextcloud_chunk_size", "0".into()));
            vec![set(format!("{files}{sub}"), "nextcloud"), whole]
        }
    }
}

/// SFTP without a password: the running SSH agent first, then the usual key files. rclone itself only asks the agent, and
/// many PCs run none.
pub(super) fn key_tries(home: &Path, agent: bool) -> Tries {
    let mut t: Tries = if agent { vec![vec![]] } else { vec![] };
    t.extend(["id_ed25519", "id_ecdsa", "id_rsa"].iter().map(|n| home.join(".ssh").join(n)).filter(|p| p.is_file())
        .map(|p| vec![("key_file", p.to_string_lossy().to_string())]));
    t
}

pub(super) fn home() -> PathBuf {
    PathBuf::from(std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default())
}

/// Windows has its own agent (a service), elsewhere it says where it listens
pub(super) fn agent() -> bool {
    cfg!(windows) || std::env::var_os("SSH_AUTH_SOCK").is_some()
}

/// The folder on an SFTP server: rclone starts in the user's home and takes "~" for a folder's name
pub(super) fn sftp_root(typed: &str) -> String {
    let t = typed.trim();
    if t == "~" { String::new() } else { t.strip_prefix("~/").unwrap_or(t).to_string() }
}

/// An account's root folder as rclone needs it: no slash at the end, but "/" and a whole Windows drive ("D:\") keep theirs
pub(super) fn clean_root(root: &str) -> String {
    let t = root.trim_end_matches(['/', '\\']);
    let drive = t.len() == 2 && t.ends_with(':') && t.as_bytes()[0].is_ascii_alphabetic();
    if t.len() < root.len() && (t.is_empty() || drive) { format!("{t}/") } else { t.to_string() }
}

/// Opens a new account's storage: makes Echo's folder with the first settings that work (`name` = its rclone remote), then puts
/// a small file there and reads it back, so a folder that can't be written is found now and not when a clip is missing.
pub(super) fn open(name: &str, acc: &CloudAccount, tries: &Tries) -> Result<(), String> {
    let key = tries.iter().flatten().any(|(k, _)| *k == "key_file");
    let mut last = String::new();
    let as_made = vec![vec![]];
    for t in if tries.is_empty() { &as_made } else { tries } {
        if !t.is_empty() {
            let mut a = vec!["config", "update", name];
            t.iter().for_each(|(k, v)| a.extend([*k, v.as_str()]));
            rclone_out(&a)?;
        }
        let at = acc_path(acc, "Echo");
        let mut a = vec!["mkdir", at.as_str()];
        a.extend(QUICK);
        match rclone_out(&a) {
            Ok(_) => return super::s3check::try_storage(acc, NOT_DAV).map_err(|e| plain(&e).map_or(e, String::from)),
            Err(e) => last = e,
        }
        // the same silence again with the next setting
        if plain(&last) == Some(NO_ANSWER) { break; }
    }
    let ssh = acc.provider == "sftp" && (key || last.contains("ssh-agent") || last.contains("private key"));
    Err(match plain(&last) {
        Some(WRONG_LOGIN) | None if ssh => NO_KEY.into(),
        Some(p) => p.into(),
        None if acc.provider == "webdav" && (last.contains("405 ") || last.contains("404 ") || last.contains("XML")) => NOT_DAV.into(),
        None => format!("Signed in, but the cloud didn't answer: {last}"),
    })
}

/// A folder inside the clips folder would be read as clips again, and those uploaded again
pub(super) fn check_folder(path: &Path, clips: &Path) -> Result<(), String> {
    let full = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    if full(path).starts_with(full(clips)) { Err(IN_CLIPS.into()) } else { Ok(()) }
}

/// A folder account whose drive or share isn't there. Echo made the "Echo" folder in it when it was added, so without it this is
/// the empty folder a share gets mounted on: writing there fills the PC's own drive, and the clips on the NAS look deleted.
pub(super) fn gone(accs: &[CloudAccount]) -> Option<&'static str> {
    accs.iter().any(|a| a.provider == "folder" && !Path::new(&clean_root(&a.root)).join("Echo").is_dir()).then_some(GONE)
}

/// the same before an upload: only the folder it goes to counts when one is picked
pub(super) fn ready(accs: &[CloudAccount], target: Option<&CloudAccount>) -> Result<(), String> {
    match gone(target.map_or(accs, std::slice::from_ref)) {
        Some(e) => {
            log_line("cloud: not uploaded, the folder / NAS isn't connected");
            Err(e.into())
        }
        None => Ok(()),
    }
}

/// When a clip was made, for clouds that only keep the time of the upload (most WebDAV servers, MEGA): its date folder says another
/// day, then the time in its name counts, or noon of that day. `path` = "2026/11 - November/01 - Sunday/CS2/Ace 2026-11-01 20-15-00.mp4".
pub(super) fn made(path: &str, uploaded: u64) -> u64 {
    use chrono::{Local, NaiveDate, NaiveDateTime, TimeZone};
    let stamp = || {
        let mut p = path.splitn(4, '/');
        let num = |s: Option<&str>| s.and_then(|s| s.get(..2)).and_then(|s| s.parse::<u32>().ok());
        let day = NaiveDate::from_ymd_opt(p.next().filter(|y| y.len() == 4)?.parse().ok()?, num(p.next())?, num(p.next())?)?;
        if Local.timestamp_opt(i64::try_from(uploaded).ok()?, 0).single()?.date_naive() == day { return None; }
        let name = p.next()?;
        let at = name.find(&day.format("%Y-%m-%d").to_string()).and_then(|i| name.get(i..i + 19))
            .and_then(|s| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H-%M-%S").ok()).or(day.and_hms_opt(12, 0, 0))?;
        u64::try_from(Local.from_local_datetime(&at).earliest()?.timestamp()).ok()
    };
    stamp().unwrap_or(uploaded)
}

/// the clouds `made` is for: nothing else is signed in, so every time in the list is an upload's
pub(super) fn upload_times(accs: &[CloudAccount]) -> bool {
    !accs.is_empty() && accs.iter().all(|a| matches!(a.provider.as_str(), "webdav" | "mega"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acc(provider: &str, root: &str) -> CloudAccount {
        CloudAccount { id: 1, provider: provider.into(), label: String::new(), root: root.into() }
    }

    #[test]
    fn a_cloud_without_links_says_so_and_other_errors_stay() {
        for e in ["2026/12/21 16:13:00 NOTICE: Failed to link: not found: FixupRequest", "NOTICE: Failed to link: Local file system at /mnt/nas doesn't support public links", "Failed to link: optional feature not implemented"] {
            assert_eq!(no_link(e), NO_LINKS, "{e}");
        }
        for e in ["Failed to link: object not found", "dial tcp: i/o timeout", "googleapi: Error 403: userRateLimitExceeded"] {
            assert_eq!(no_link(e), format!("Couldn't make a link: {e}"));
        }
    }

    #[test]
    fn with_echo_cloud_its_own_reason_is_shown() {
        assert_eq!(why_no_link(NO_LINKS.into(), Some("Echo Cloud is full")), "Couldn't make a link: Echo Cloud is full");
        assert_eq!(why_no_link(NO_LINKS.into(), None), NO_LINKS);
        assert_eq!(why_no_link("Upload cancelled".into(), Some("Echo Cloud is full")), "Upload cancelled");
    }

    #[test]
    fn nextcloud_is_told_by_its_own_status_page() {
        let nc = |u: &str| (u == "https://c.me/status.php" || u == "http://nas/nc/status.php").then(|| serde_json::json!({"installed": true, "versionstring": "31.0.4", "productname": "My files"}));
        let first = |typed: &str| { let t = dav_tries(typed, "Mia K", nc); (t[0][0].1.clone(), t[0][1].1.clone(), t.len()) };
        let files = "https://c.me/remote.php/dav/files/Mia%20K";
        assert_eq!(first("c.me/"), (files.into(), "nextcloud".into(), 2));
        assert_eq!(first("https://c.me/index.php/apps/files"), (files.into(), "nextcloud".into(), 2));
        assert_eq!(first("https://c.me/remote.php/webdav/Clips"), (format!("{files}/Clips"), "nextcloud".into(), 2));
        assert_eq!(first("https://c.me/remote.php/dav/files/mia/"), ("https://c.me/remote.php/dav/files/mia".into(), "nextcloud".into(), 1));
        assert_eq!(first("http://nas/nc").0, "http://nas/nc/remote.php/dav/files/Mia%20K");
        // the older address takes no pieces
        assert_eq!(dav_tries("c.me", "Mia K", nc)[1], vec![("url", "https://c.me/remote.php/webdav".into()), ("vendor", "nextcloud".into()), ("nextcloud_chunk_size", "0".into())]);
    }

    #[test]
    fn every_other_webdav_server_stays_as_typed() {
        let t = dav_tries("http://192.168.1.5:5005/home", "a", |_| None);
        assert_eq!(t, vec![vec![("url", "http://192.168.1.5:5005/home".to_string()), ("vendor", "other".to_string())]]);
        assert_eq!(dav_tries("https://x.y/dav", "a", |_| Some(serde_json::json!({"status": "ok"})))[0][1].1, "other");
        let oc = |_: &str| Some(serde_json::json!({"versionstring": "10.15", "productname": "ownCloud", "product": "ownCloud"}));
        assert_eq!(dav_tries("https://x.y", "a", oc), vec![vec![("url", "https://x.y/remote.php/webdav".to_string()), ("vendor", "owncloud".to_string())]]);
    }

    #[test]
    fn roots_and_homes() {
        assert_eq!(clean_root("/mnt/nas/"), "/mnt/nas");
        assert_eq!(clean_root("/"), "/");
        assert_eq!(clean_root("D:\\"), "D:/");
        assert_eq!(clean_root("D:\\Clips\\"), "D:\\Clips");
        assert_eq!(clean_root(""), "");
        assert_eq!(clean_root("bucket"), "bucket");
        assert_eq!((sftp_root("~/clips"), sftp_root("~"), sftp_root(" /srv/x ")), ("clips".into(), String::new(), "/srv/x".into()));
    }

    #[test]
    fn an_unmounted_share_is_not_an_empty_cloud() {
        let d = std::env::temp_dir().join(format!("echo-nas-{}", std::process::id()));
        std::fs::create_dir_all(d.join("Echo")).unwrap();
        let nas = acc("folder", &d.to_string_lossy());
        let other = acc("webdav", "");
        assert_eq!(gone(std::slice::from_ref(&nas)), None);
        std::fs::remove_dir(d.join("Echo")).unwrap(); // the mount is gone, its folder is still there
        assert_eq!(gone(&[other.clone(), nas.clone()]), Some(GONE));
        assert!(ready(&[other.clone(), nas.clone()], None).is_err());
        assert!(ready(&[other.clone(), nas], Some(&other)).is_ok(), "goes to the other cloud");
        assert_eq!(gone(&[other]), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_clips_folder_is_not_its_own_cloud() {
        let d = std::env::temp_dir().join(format!("echo-inclips-{}", std::process::id()));
        std::fs::create_dir_all(d.join("Clips/cloud")).unwrap();
        for bad in ["Clips", "Clips/cloud"] { assert!(check_folder(&d.join(bad), &d.join("Clips")).is_err(), "{bad}"); }
        assert!(check_folder(&d, &d.join("Clips")).is_ok());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_key_file_is_used_without_an_agent() {
        let d = std::env::temp_dir().join(format!("echo-ssh-{}", std::process::id()));
        std::fs::create_dir_all(d.join(".ssh")).unwrap();
        assert!(key_tries(&d, false).is_empty());
        std::fs::write(d.join(".ssh/id_rsa"), "x").unwrap();
        assert_eq!(key_tries(&d, true), vec![vec![], vec![("key_file", d.join(".ssh/id_rsa").to_string_lossy().to_string())]]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn rclones_words_become_ours() {
        assert_eq!(plain("read metadata failed: 401 Unauthorized"), Some(WRONG_LOGIN));
        assert_eq!(plain("ssh: handshake failed: ssh: unable to authenticate, attempted methods [none password]"), Some(WRONG_LOGIN));
        assert_eq!(plain("ssh: handshake failed: sftp: host key mismatch for 127.0.0.1:8852"), Some(NEW_HOST_KEY));
        assert_eq!(plain("dial tcp 10.0.0.2:22: connect: connection refused"), Some(NO_ANSWER));
        assert_eq!(plain("Propfind \"http://nas/Echo\": net/http: timeout awaiting response headers"), Some(NO_ANSWER));
        assert_eq!(plain("tls: failed to verify certificate: x509: certificate signed by unknown authority"), Some(NO_TRUST));
        assert_eq!(plain("mkdir /mnt/nas/Echo: permission denied"), Some(NO_WRITE));
        assert_eq!(plain("something new"), None);
    }

    #[test]
    fn a_clip_keeps_its_own_date() {
        use chrono::{Local, TimeZone};
        let t = |d: u32, h: u32, m: u32| Local.with_ymd_and_hms(2026, 11, d, h, m, 0).unwrap().timestamp() as u64;
        let dir = "2026/11 - November/01 - Sunday";
        assert_eq!(made(&format!("{dir}/CS2/Ace 2026-11-01 20-15-00.mp4"), t(20, 9, 0)), t(1, 20, 15));
        assert_eq!(made(&format!("{dir}/CS2/Renamed.mp4"), t(20, 9, 0)), t(1, 12, 0));
        assert_eq!(made(&format!("{dir}/CS2/Ace 2026-11-01 20-15-00.mp4"), t(1, 20, 16)), t(1, 20, 16), "the same day: the cloud's own time");
        assert_eq!(made("CS2/Old upload.mp4", 77), 77);
    }

    /// A clip's whole life on real servers. ECHO_OWN = one per line "provider|address|user|password|folder|port"; XDG_CONFIG_HOME and HOME on
    /// a scratch folder with rclone in it.
    #[test]
    #[ignore]
    fn a_clips_whole_life() {
        use std::io::{Read, Write};
        let Ok(list) = std::env::var("ECHO_OWN") else { return };
        for (n, line) in list.lines().filter(|l| !l.is_empty()).enumerate() {
            let f: Vec<&str> = line.split('|').collect();
            let dir = std::env::temp_dir().join("own-clips");
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("CS #2 é")).unwrap();
            let rec = crate::recorder::Recorder::new(crate::settings::Settings { clips_dir: dir.to_string_lossy().to_string(), ..Default::default() });
            let extra = [("url", f[1]), ("host", f[1]), ("path", f[4]), ("port", f[5])].iter().filter(|x| !x.1.is_empty()).map(|x| (x.0.to_string(), x.1.to_string())).collect();
            let info = rec.cloud_connect(f[0], f[2], f[3], "", &extra).unwrap_or_else(|e| panic!("{line}: {e}"));
            assert_eq!(info.accounts[0].error, "", "{line}");
            // another name each time: a rename is remembered for a while
            let (rel, rel2) = (format!("CS #2 é/Ace{n} “x” & 100% 2026-11-01 12-00-00.mp4"), format!("CS #2 é/New name #{n}.mp4"));
            let (rel, rel2) = (rel.as_str(), rel2.as_str());
            let clip = dir.join(rel);
            let body: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
            std::fs::write(&clip, &body).unwrap();
            let made = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_793_534_400);
            std::fs::File::options().write(true).open(&clip).unwrap().set_modified(made).unwrap();
            assert!(rec.upload_inner(&clip.to_string_lossy(), false, false).unwrap().is_none(), "{line}");
            let l = rec.cloud_refresh().unwrap();
            assert_eq!((l.len(), l[0].rel.as_str(), l[0].size, l[0].modified / 86400), (1, rel, 3_000_000, 1_793_534_400 / 86400), "{line}");
            // playing it from the middle
            let base = rec.cloud_stream_base().unwrap();
            let (host, tok) = base.strip_prefix("http://").unwrap().split_once('/').unwrap();
            let path = l[0].path.split('/').map(super::super::shares::url_part).collect::<Vec<_>>().join("/");
            let mut s = std::net::TcpStream::connect(host).unwrap();
            write!(s, "GET /{tok}/{path} HTTP/1.0\r\nRange: bytes=2000000-2000009\r\n\r\n").unwrap();
            let mut got = Vec::new();
            s.read_to_end(&mut got).unwrap();
            assert!(got.starts_with(b"HTTP/1.0 206") && got.ends_with(&body[2_000_000..2_000_010]), "{line}: {}", String::from_utf8_lossy(&got[..got.len().min(300)]));
            // renamed, only in the cloud, back again, deleted
            std::fs::rename(&clip, dir.join(rel2)).unwrap();
            rec.cloud_follow_move(rel.into(), rel2.into());
            std::thread::sleep(std::time::Duration::from_secs(4));
            assert_eq!(rec.cloud_refresh().unwrap()[0].rel, rel2, "{line}");
            rec.cloud_remove_local(&dir.join(rel2).to_string_lossy()).unwrap_or_else(|e| panic!("{line}: {e}"));
            assert!(!dir.join(rel2).exists());
            rec.cloud_download(rel2).unwrap();
            assert_eq!(std::fs::read(dir.join(rel2)).unwrap(), body, "{line}");
            rec.cloud_delete(rel2).unwrap();
            assert!(rec.cloud_refresh().unwrap().is_empty(), "{line}");
            rec.cloud_remove_account(rec.settings().cloud_accounts[0].id).unwrap();
            println!("ok {}", f[0..2].join(" "));
        }
        // wrong ones say why, quickly, and leave nothing behind. ECHO_OWN_BAD = the same lines + "|" + a piece of the message
        for line in std::env::var("ECHO_OWN_BAD").unwrap_or_default().lines().filter(|l| !l.is_empty()) {
            let f: Vec<&str> = line.split('|').collect();
            let dir = std::env::temp_dir().join("own-clips");
            let rec = crate::recorder::Recorder::new(crate::settings::Settings { clips_dir: dir.to_string_lossy().to_string(), ..Default::default() });
            let extra = [("url", f[1]), ("host", f[1]), ("path", f[4]), ("port", f[5])].iter().filter(|x| !x.1.is_empty()).map(|x| (x.0.to_string(), x.1.to_string())).collect();
            let t = std::time::Instant::now();
            let e = rec.cloud_connect(f[0], f[2], f[3], "", &extra).err().unwrap_or_else(|| panic!("{line}: connected"));
            println!("bad {} in {:.0} s: {e}", f[0..2].join(" "), t.elapsed().as_secs_f32());
            assert!(e.contains(f[6]), "{line}: {e}");
            assert!(t.elapsed().as_secs() < 60 && rec.settings().cloud_accounts.is_empty(), "{line}");
        }
    }
}
