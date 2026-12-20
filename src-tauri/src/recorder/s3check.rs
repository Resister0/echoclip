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
        "lsjson" => args.contains(&"-R"),
        _ => false,
    };
    if folder { &[NO_HEAD] } else { &[] }
}

/// what comes back must be exactly what went up
const PROBE: &str = "Echo tries this storage with this small file";

/// Puts a small file into the new account, reads it back and takes it away again.
pub(super) fn try_storage(acc: &crate::settings::CloudAccount) -> Result<(), String> {
    let at = acc_path(acc, "Echo/.echo-test.txt");
    let file = std::env::temp_dir().join(format!("echo-s3-{}.txt", std::process::id()));
    std::fs::write(&file, PROBE).map_err(|e| e.to_string())?;
    let up = rclone_out(&["copyto", "--retries", "1", "--low-level-retries", "2", &file.to_string_lossy(), &at]);
    let _ = std::fs::remove_file(&file);
    let back = up.and_then(|_| rclone_out(&["cat", &at]));
    let r = judge(&back);
    if r.is_ok() { let _ = rclone_out(&["deletefile", "--retries", "1", &at]); }
    if let Err(e) = &r { log_line(&format!("cloud: the new S3 storage didn't keep a test file: {e}")); }
    r
}

const NOT_S3: &str = "That address answers, but not like S3 storage. Use the server's S3 address, not the one of its web page (they often have different ports).";
/// the answer to that small file, as something a person can act on
fn judge(back: &Result<String, String>) -> Result<(), String> {
    match back {
        Ok(t) if t == PROBE => Ok(()),
        Ok(_) => Err(NOT_S3.into()),
        // a web page has another size than what went up
        Err(e) if e.contains("corrupted on transfer") => Err(NOT_S3.into()),
        Err(e) => Err(format!("Connected, but Echo couldn't save a test file there: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_folder_commands_skip_the_question() {
        for a in [&["mkdir", "acc_1:clips/Echo"][..], &["rmdir", "x"], &["rmdirs", "--leave-root", "x"], &["lsjson", "-R", "--files-only", "echo:Echo"]] {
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
    fn a_web_page_is_not_storage() {
        assert!(judge(&Ok(PROBE.into())).is_ok());
        assert!(judge(&Ok("<!doctype html><title>Console</title>".into())).unwrap_err().contains("not like S3"));
        assert!(judge(&Err("corrupted on transfer: sizes differ src(Local file system at /tmp) 44 vs dst(S3 bucket clips path Echo) 37".into())).unwrap_err().contains("not like S3"));
        assert!(judge(&Err("AccessDenied".into())).unwrap_err().contains("AccessDenied"));
    }
}
