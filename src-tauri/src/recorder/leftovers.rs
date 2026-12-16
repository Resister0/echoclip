//! ffmpeg / rclone a crashed Echo left running, stopped at the recorder's start.

/// Kill ffmpeg recorders left behind by a crashed Clipper (they block screen capture). Only Echo's own copies (its
/// install folder, its data folder, the ffmpeg / rclone it finds on PATH): any orphaned ffmpeg or rclone on the PC was
/// killed, a user's own `rclone mount` or ffmpeg job too (16 Dec 2026, bug hunt R16).
pub(super) fn kill_leftovers() {
    #[cfg(windows)]
    {
        let mut ours: Vec<String> = vec![super::app_dir().to_string_lossy().into_owned()];
        ours.extend(std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_string_lossy().into_owned())));
        for name in ["ffmpeg.exe", "rclone.exe"] {
            ours.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).map(|d| d.join(name)).find(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned()));
        }
        crate::winutil::kill_orphans(&["ffmpeg.exe", "rclone.exe"], &|p| own_tool(p, &ours));
    }
}

/// `exe` is one of Echo's own tools: inside one of `ours` (folders) or one of them (files). Windows paths, any case.
#[cfg_attr(not(windows), allow(dead_code))]
fn own_tool(exe: &str, ours: &[String]) -> bool {
    let norm = |s: &str| s.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let e = norm(exe);
    !e.is_empty() && ours.iter().map(|o| norm(o)).any(|o| !o.is_empty() && (e == o || e.starts_with(&format!("{o}\\"))))
}

#[cfg(test)]
mod orphan_tests {
    #[test]
    fn kill_orphans_only_touches_echos_own_tools() {
        let ours = vec![r"C:\Users\a\AppData\Roaming\EchoClip".to_string(), r"C:\Program Files\Echo\".to_string(), r"C:\ffmpeg\bin\ffmpeg.exe".to_string()];
        assert!(super::own_tool(r"C:\Users\a\AppData\Roaming\EchoClip\ffmpeg\bin\ffmpeg.exe", &ours));
        assert!(super::own_tool(r"c:\program files\echo\tools\rclone.exe", &ours), "any case");
        assert!(super::own_tool(r"C:\ffmpeg\bin\ffmpeg.exe", &ours), "the one Echo finds on PATH");
        assert!(!super::own_tool(r"C:\Tools\rclone\rclone.exe", &ours), "a user's own rclone mount");
        assert!(!super::own_tool(r"C:\Users\a\AppData\Roaming\EchoClipOld\ffmpeg.exe", &ours), "a folder that only starts alike");
        assert!(!super::own_tool("", &ours));
    }
}
