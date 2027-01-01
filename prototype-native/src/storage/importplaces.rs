//! Where other clipping apps keep their clips, for "Bring in clips from other apps" (import.rs): the usual folders, the
//! app's own setting where it has one, and which files in there are its clips. No window parts in here.
//! NVIDIA and OBS often save straight into Videos, next to everything else, so for those two only file names that look like
//! theirs count.
use std::path::{Path, PathBuf};

/// which files of a folder are the app's clips
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Only {
    /// the folder is the app's own: every video
    All,
    /// "Counter-strike 2 2026.12.26 - 20.10.10.01.DVR.mp4", in one folder per game
    Nvidia,
    /// "Replay 2026-12-26 20-10-10.mkv": the replay buffer's files, not the long recordings
    Obs,
}

/// does `s` have `pattern` somewhere? 0 stands for any digit, everything else for itself
fn has(s: &str, pattern: &str) -> bool {
    let (s, p) = (s.as_bytes(), pattern.as_bytes());
    s.windows(p.len()).any(|w| w.iter().zip(p).all(|(c, p)| if *p == b'0' { c.is_ascii_digit() } else { c == p }))
}

impl Only {
    pub fn takes(self, file: &str) -> bool {
        match self {
            Only::All => true,
            Only::Nvidia => has(file, " 0000.00.00 - 00.00.00"),
            Only::Obs => file.starts_with("Replay") && has(file, "0000-00-00 00-00-00"),
        }
    }

    /// how many folders deep to look. Videos can hold a whole film collection, and NVIDIA's clips are one folder down
    pub fn depth(self) -> u32 {
        match self {
            Only::All => 4,
            Only::Nvidia => 1,
            Only::Obs => 0,
        }
    }

    /// the folder may hold Echo's own clips folder: only files with the app's names are taken from it anyway
    pub fn shared(self) -> bool {
        self != Only::All
    }
}

/// OBS's basic.ini: the folder of simple mode and the one of advanced mode
fn obs_paths(ini: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = vec![];
    for l in ini.lines() {
        let Some((k, v)) = l.split_once('=') else { continue };
        if ["FilePath", "RecFilePath"].contains(&k.trim()) && !v.trim().is_empty() {
            let p = PathBuf::from(v.trim().replace("\\\\", "\\"));
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// every profile of OBS has its own basic.ini
fn obs(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir.join("basic").join("profiles")) else { return vec![] };
    let mut out = vec![];
    for e in rd.flatten() {
        let ini = std::fs::read(e.path().join("basic.ini")).unwrap_or_default();
        for p in obs_paths(&String::from_utf8_lossy(&ini)) {
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// a text in this person's part of the registry; NVIDIA keeps its folder as raw bytes, the others as text
#[cfg(windows)]
fn registry(key: &str, name: &str) -> Option<PathBuf> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RRF_RT_REG_SZ};
    let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (k, v) = (w(key), w(name));
    let mut buf = [0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: NUL-terminated key and value names; size tells Windows the buffer's length in bytes.
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), RRF_RT_REG_SZ | RRF_RT_REG_BINARY, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size) };
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    (r == 0 && n > 2).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}
#[cfg(not(windows))]
fn registry(_: &str, _: &str) -> Option<PathBuf> {
    None
}

/// the folders to look in, with the app's name as the person knows it. A folder that isn't there is dropped by the caller
pub fn more(videos: &Path, home: &Path, appdata: &Path) -> Vec<(&'static str, PathBuf, Only)> {
    let mut out = vec![
        ("AMD Software", videos.join("Radeon ReLive"), Only::All),
        ("Segra", videos.join("Segra"), Only::All),
    ];
    // Windows only has this value once the folder was moved
    let shell = r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders";
    let moved = registry(shell, "{EDC0FE71-98D8-4F4A-B920-C8DC133CB165}");
    out.push(("Xbox Game Bar", moved.filter(|p| p.is_dir()).unwrap_or_else(|| videos.join("Captures")), Only::All));
    if cfg!(windows) {
        let own = registry(r"Software\NVIDIA Corporation\Global\ShadowPlay\NVSPCAPS", "DefaultPathW");
        out.push(("NVIDIA", own.filter(|p| p.is_dir()).unwrap_or_else(|| videos.to_path_buf()), Only::Nvidia));
    }
    let obs_dir = if cfg!(windows) { appdata.join("obs-studio") } else { home.join(".config").join("obs-studio") };
    out.extend(obs(&obs_dir).into_iter().map(|p| ("OBS", p, Only::Obs)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_app_s_own_files_come_out_of_a_shared_folder() {
        assert!(Only::Nvidia.takes("Counter-strike 2 2026.12.26 - 20.10.10.01.DVR.mp4"));
        assert!(Only::Nvidia.takes("Desktop 2026.12.26 - 20.10.10.01.mp4"));
        assert!(!Only::Nvidia.takes("Minecraft 2026-12-26 20-10-10.mp4") && !Only::Nvidia.takes("holiday 2026.12.26.mp4"));
        assert!(Only::Obs.takes("Replay 2026-12-26 20-10-10.mkv") && Only::Obs.takes("Replay_2026-12-26 20-10-10.mp4"));
        // a long recording, and one of Echo's own clips
        assert!(!Only::Obs.takes("2026-12-26 20-10-10.mkv") && !Only::Obs.takes("Minecraft 2026-12-26 20-10-10.mp4"));
        assert!(Only::All.takes("anything.mp4"));
        // letters of more than one byte must not trip it
        assert!(Only::Nvidia.takes("Pokémon 2026.12.26 - 20.10.10.01.DVR.mp4") && !Only::Nvidia.takes("é"));
    }

    #[test]
    fn obs_says_where_it_records() {
        let ini = "\u{feff}[General]\nName=Untitled\n[SimpleOutput]\nFilePath=D:\\\\Clips\\\\OBS\nRecQuality=Small\n[AdvOut]\nRecFilePath=D:\\\\Clips\\\\OBS\nFFFilePath=E:\\\\x\n";
        assert_eq!(obs_paths(ini), vec![PathBuf::from("D:\\Clips\\OBS")]);
        assert_eq!(obs_paths("[SimpleOutput]\nFilePath=/home/me/Videos\n[AdvOut]\nRecFilePath=/data/obs\n"), vec![PathBuf::from("/home/me/Videos"), PathBuf::from("/data/obs")]);
        assert!(obs_paths("nonsense\nFilePath=\n").is_empty());
    }
}
