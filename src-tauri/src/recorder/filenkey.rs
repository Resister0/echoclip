//! Filen's API key. rclone can't sign in to Filen by itself yet: only Filen's own command-line tool gives out the key it needs. Echo
//! fetches that tool once (a fixed version, checked by its fingerprint) and asks it for the key.

use super::*;

/// The tool's output and options change between versions, so it's always this one. A newer one: read its release notes for
/// export-api-key, then change the version and both fingerprints.
const VERSION: &str = "0.3.1";
const TOOL: (&str, &str) = if cfg!(windows) {
    ("filen-cli-0.3.1-x86_64-pc-windows-msvc.exe", "sha256:40709ff92095772491320d1becb5edfc6e0c0569de135bba49fb656393af32de")
} else {
    ("filen-cli-0.3.1-x86_64-unknown-linux-gnu", "sha256:f2d1fc83b2c4fc3805528f5dec4d86faefb8b665c5e20d780ad6278a19e3de3f")
};

/// Filen's tool in Echo's folder, downloaded the first time
fn tool() -> Result<PathBuf, String> {
    let dir = app_dir().join("filen");
    fs::create_dir_all(dir.join("config")).map_err(err)?;
    let exe = dir.join(TOOL.0);
    if !exe.exists() {
        log_line(&format!("cloud: downloading Filen's tool {VERSION}"));
        let new = dir.join("filen.new");
        download_checked(&format!("https://github.com/FilenCloudDienste/filen-cli-releases/releases/download/{VERSION}/{}", TOOL.0), &new, TOOL.1)
            .map_err(|e| { log_line(&format!("filen: {e}")); "Couldn't download Filen's sign-in tool. Try again in a moment.".to_string() })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&new, fs::Permissions::from_mode(0o755)).map_err(err)?;
        }
        fs::rename(&new, &exe).map_err(err)?;
        // the one earlier versions of Echo fetched
        let _ = fs::remove_file(dir.join(if cfg!(windows) { "filen.exe" } else { "filen" }));
    }
    Ok(exe)
}

pub(super) fn api_key(email: &str, pass: &str, code: &str) -> Result<String, String> {
    let exe = tool()?;
    let mut c = hidden(&exe.to_string_lossy());
    // the login goes in the tool's environment: a command line can be read by every program on the PC. One try, because a
    // 2FA code only works once.
    c.arg("--config-dir").arg(exe.with_file_name("config")).args(["--no-input", "export-api-key"])
        .env("FILEN_CLI_EMAIL", email).env("FILEN_CLI_PASSWORD", pass).env_remove("FILEN_CLI_2FA_CODE");
    if !code.is_empty() {
        c.env("FILEN_CLI_2FA_CODE", code);
    }
    let o = c.stdin(Stdio::null()).output().map_err(err)?;
    if let (true, Some(k)) = (o.status.success(), key_in(&String::from_utf8_lossy(&o.stdout))) {
        return Ok(k);
    }
    let said = String::from_utf8_lossy(&o.stderr).to_string();
    log_line(&format!("cloud: filen export-api-key failed (exit {:?}): {}", o.status.code(), said.replace(email, "<email>").lines().map(str::trim).collect::<Vec<_>>().join(" | ")));
    Err(why(&said, !code.is_empty()))
}

/// the key = the longest run of letters, digits, - and _ in what the tool printed
fn key_in(out: &str) -> Option<String> {
    out.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')).filter(|t| t.len() >= 32).max_by_key(|t| t.len()).map(String::from)
}

fn why(said: &str, with_code: bool) -> String {
    let low = said.to_lowercase();
    if low.contains("two-factor") || low.contains("2fa") {
        return if with_code { "Filen didn't accept the 2FA code. Wait for the next one and try again." } else { "Filen asks for your 2FA code - enter it and try again" }.into();
    }
    if low.contains("password wrong") {
        return super::ownserver::WRONG_LOGIN.into();
    }
    let last = said.lines().map(str::trim).rfind(|l| !l.is_empty() && !l.contains("report")).unwrap_or("no answer").trim_start_matches(['✘', ' ']);
    format!("Filen login failed: {last}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_found_and_nothing_else() {
        let key = "0123456789abcdef".repeat(4);
        assert_eq!(key_in(&format!("API Key for a-very-long-name-of-somebody-else@example.com: {key}\n")), Some(key));
        assert_eq!(key_in("API key not printed\n"), None);
    }

    #[test]
    fn a_failed_login_says_what_to_do() {
        assert!(why("✘ Wrong two-factor code\n", false).contains("enter it"));
        assert!(why("✘ Wrong two-factor code\n", true).contains("next one"));
        assert_eq!(why("✘ Email or password wrong", false), super::super::ownserver::WRONG_LOGIN);
        assert_eq!(why("✘ Server is down\nPlease report it at https://x\n", false), "Filen login failed: Server is down");
    }
}
