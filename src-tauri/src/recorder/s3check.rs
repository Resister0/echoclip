//! Own S3 servers (RustFS, MinIO, Garage, ...). rclone asks whether a path is a file before it opens it as a folder, and
//! some servers say yes for a folder ("is a file not a directory", RustFS, 20 Dec 2026): the commands that only work on
//! folders skip that question. And a new S3 account is tried with a small file first, so an address that answers but isn't
//! S3 (the server's web console) is found while connecting, not when a clip is gone.
use super::clouds::{acc_path, rclone_out};
use super::log_line;

/// rclone's switch: a path is opened as a folder without asking the server. Only S3 reads it.
pub(super) const NO_HEAD: &str = "--s3-no-head-object";

/// What a command that only works on folders gets on top. Commands for one file (copyto, moveto, lsjson of a clip) never
/// get it: they need that question, or rclone takes the file for a folder.
pub(super) fn folder_flags(args: &[&str]) -> &'static [&'static str] {
    let folder = match args.first().copied().unwrap_or("") {
        "mkdir" | "rmdir" | "rmdirs" | "backend" => true,
        "lsjson" | "lsf" => args.contains(&"-R"),
        _ => false,
    };
    if folder { &[NO_HEAD] } else { &[] }
}

/// One rclone setting more for a new account, when the server's own answer shows it's needed. Nobody else's account changes.
/// - the signature doesn't fit: a proxy in front of the server (Cloudflare) rewrites Accept-Encoding on the way, and rclone signs
///   that header (RustFS on a tester's server, 20 Dec 2026). Every S3 server takes a signature without it.
/// - the key may not create buckets: rclone asks for the bucket even when it's there. Whether it is, the small file shows.
fn way_around(err: &str, tried: &[&str]) -> Option<(&'static str, &'static str)> {
    let w = if err.contains("SignatureDoesNotMatch") { ("sign_accept_encoding", "false") }
        else if err.contains("CreateBucket") && err.contains("AccessDenied") { ("no_check_bucket", "true") }
        else { return None };
    (!tried.contains(&w.0)).then_some(w)
}

const WRONG_KEY: &str = "The server didn't accept the secret key. Check it for a typo, or make a new key there.";

/// Opens the bucket of a new account (`name` = its rclone remote).
pub(super) fn open_storage(name: &str, acc: &crate::settings::CloudAccount) -> Result<(), String> {
    let mut tried: Vec<&str> = Vec::new();
    loop {
        let at = acc_path(acc, "Echo");
        let mut a = vec!["mkdir", at.as_str()];
        a.extend(super::ownserver::QUICK);
        let Err(e) = rclone_out(&a) else { return Ok(()) };
        let Some((key, value)) = way_around(&e, &tried) else {
            return Err(if e.contains("SignatureDoesNotMatch") { WRONG_KEY.into() } else { super::ownserver::plain(&e).map_or_else(|| format!("Signed in, but the cloud didn't answer: {e}"), String::from) });
        };
        log_line(&format!("cloud: the S3 server refused, trying again with {key} = {value}"));
        rclone_out(&["config", "update", name, key, value])?;
        tried.push(key);
    }
}

/// what comes back must be exactly what went up
const PROBE: &str = "Echo tries this storage with this small file";

/// Puts a small file into the new account, reads it back and takes it away again. `not_it` = what to say when something else comes back.
pub(super) fn try_storage(acc: &crate::settings::CloudAccount, not_it: &str) -> Result<(), String> {
    let at = acc_path(acc, "Echo/.echo-test.txt");
    let file = std::env::temp_dir().join(format!("echo-s3-{}.txt", std::process::id()));
    std::fs::write(&file, PROBE).map_err(|e| e.to_string())?;
    let up = rclone_out(&["copyto", "--retries", "1", "--low-level-retries", "2", &file.to_string_lossy(), &at]);
    let _ = std::fs::remove_file(&file);
    let back = up.and_then(|_| rclone_out(&["cat", &at]));
    let r = judge(&back, not_it);
    if r.is_ok() { let _ = rclone_out(&["deletefile", "--retries", "1", &at]); }
    if let Err(e) = &r { log_line(&format!("cloud: the new storage didn't keep a test file: {e}")); }
    r
}

pub(super) const NOT_S3: &str = "That address answers, but not like S3 storage. Use the server's S3 address, not the one of its web page (they often have different ports).";
/// the answer to that small file, as something a person can act on
fn judge(back: &Result<String, String>, not_it: &str) -> Result<(), String> {
    match back {
        Ok(t) if t == PROBE => Ok(()),
        Ok(_) => Err(not_it.into()),
        // a web page has another size than what went up
        Err(e) if e.contains("corrupted on transfer") => Err(not_it.into()),
        Err(e) => Err(format!("Connected, but Echo couldn't save a test file there: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_folder_commands_skip_the_question() {
        for a in [&["mkdir", "acc_1:clips/Echo"][..], &["rmdir", "x"], &["rmdirs", "--leave-root", "x"], &["lsjson", "-R", "--files-only", "echo:Echo"], &["lsf", "-R", "--files-only", "acc_1:clips/Echo"]] {
            assert_eq!(folder_flags(a), [NO_HEAD], "{a:?}");
        }
        for a in [&["copyto", "a", "b"][..], &["moveto", "a", "b"], &["lsjson", "echo:Echo/x.mp4"], &["deletefile", "x"], &["cat", "x"], &["link", "x"], &["about", "acc_1:clips"]] {
            assert!(folder_flags(a).is_empty(), "{a:?}");
        }
    }

    /// Connects for real against the fake S3 servers (fakes3.py): ECHO_S3_OK = one whose
    /// folders look like files, ECHO_S3_WEB = a web page. Needs XDG_CONFIG_HOME on a scratch folder with rclone in it.
    #[test]
    #[ignore]
    fn connect_end_to_end() {
        let (Ok(good), Ok(web)) = (std::env::var("ECHO_S3_OK"), std::env::var("ECHO_S3_WEB")) else { return };
        let dir = std::env::temp_dir().join("echo-s3-clips");
        let _ = std::fs::create_dir_all(&dir);
        let rec = crate::recorder::Recorder::new(crate::settings::Settings { clips_dir: dir.to_string_lossy().to_string(), ..Default::default() });
        let at = |ep: &str| std::collections::HashMap::from([("url".to_string(), ep.to_string()), ("bucket".to_string(), "clips".to_string())]);
        assert!(rec.cloud_connect("s3", "k", "s", "", &at(&web)).err().unwrap().contains("not like S3"));
        assert!(rec.settings().cloud_accounts.is_empty());
        rec.cloud_connect("s3", "k", "s", "", &at(&good)).unwrap();
        assert_eq!(rec.settings().cloud_accounts.len(), 1);
        std::fs::write(dir.join("a.mp4"), b"clip").unwrap();
        rclone_out(&["copyto", &dir.join("a.mp4").to_string_lossy(), "echo:Echo/2026/Minecraft/a.mp4"]).unwrap();
        let list = rclone_out(&["lsjson", "-R", "--files-only", "echo:Echo"]).unwrap();
        assert!(list.contains("2026/Minecraft/a.mp4") && !list.contains("echo-test"), "{list}");
    }

    #[test]
    fn a_setting_changes_only_on_the_servers_own_answer() {
        let sig = "operation error S3: CreateBucket, https response error StatusCode: 403, api error SignatureDoesNotMatch: The request signature we calculated";
        let no = "operation error S3: CreateBucket, https response error StatusCode: 403, api error AccessDenied: Access Denied";
        assert_eq!(way_around(sig, &[]), Some(("sign_accept_encoding", "false")));
        assert_eq!(way_around(no, &["sign_accept_encoding"]), Some(("no_check_bucket", "true")));
        // each one once: a wrong key ends with a message, not a loop
        assert_eq!(way_around(sig, &["sign_accept_encoding"]), None);
        for other in ["dial tcp: connection refused", "api error InvalidAccessKeyId: unknown key", "operation error S3: HeadObject, api error Forbidden: Forbidden", "api error NoSuchBucket"] {
            assert_eq!(way_around(other, &[]), None, "{other}");
        }
    }

    /// The same against servers that check signatures (fakes3.py): ECHO_S3_PROXY = behind a proxy that rewrites a header,
    /// ECHO_S3_NOCREATE = a key that may not create buckets.
    #[test]
    #[ignore]
    fn connect_behind_a_proxy() {
        let (Ok(proxy), Ok(nocreate)) = (std::env::var("ECHO_S3_PROXY"), std::env::var("ECHO_S3_NOCREATE")) else { return };
        for ep in [&proxy, &nocreate] {
            let dir = std::env::temp_dir().join("echo-s3-clips");
            let _ = std::fs::create_dir_all(&dir);
            let rec = crate::recorder::Recorder::new(crate::settings::Settings { clips_dir: dir.to_string_lossy().to_string(), ..Default::default() });
            let at = std::collections::HashMap::from([("url".to_string(), ep.to_string()), ("bucket".to_string(), "clips".to_string())]);
            assert_eq!(rec.cloud_connect("s3", "k", "wrong", "", &at).err().unwrap(), WRONG_KEY);
            rec.cloud_connect("s3", "k", " s\n", "", &at).unwrap();
            std::fs::write(dir.join("a.mp4"), b"clip").unwrap();
            rclone_out(&["copyto", &dir.join("a.mp4").to_string_lossy(), "echo:Echo/2026/Minecraft/a.mp4"]).unwrap();
            let list = rclone_out(&["lsjson", "-R", "--files-only", "echo:Echo"]).unwrap();
            assert!(list.contains("2026/Minecraft/a.mp4") && !list.contains("echo-test"), "{list}");
            rec.cloud_remove_account(rec.settings().cloud_accounts[0].id).unwrap();
        }
    }

    #[test]
    fn a_web_page_is_not_storage() {
        assert!(judge(&Ok(PROBE.into()), NOT_S3).is_ok());
        assert!(judge(&Ok("<!doctype html><title>Console</title>".into()), NOT_S3).unwrap_err().contains("not like S3"));
        assert!(judge(&Err("corrupted on transfer: sizes differ src(Local file system at /tmp) 44 vs dst(S3 bucket clips path Echo) 37".into()), NOT_S3).unwrap_err().contains("not like S3"));
        assert!(judge(&Err("AccessDenied".into()), NOT_S3).unwrap_err().contains("AccessDenied"));
    }
}
