//! Windows: would the Recycle Bin keep a file, or delete it for good? SHFileOperation with FOF_ALLOWUNDO quietly
//! deletes for good a file on a drive without a Recycle Bin (USB stick, network share), one bigger than the Bin's
//! size, or any file when the Bin is set to "Don't move files to the Recycle Bin" - and still says it worked. Echo then
//! showed "Clip deleted - Undo" and Undo failed (16 Dec 2026, bug hunt L1). Both deletes ask here first and leave the
//! clip when the Bin wouldn't keep it. A company or a "debloat" tool can switch the Bin off for every drive at once, in a policy that the
//! drives' own settings know nothing about (24 Dec 2026).

/// GetDriveTypeW's answers that have no Recycle Bin
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_REMOTE: u32 = 4;
const DRIVE_CDROM: u32 = 5;
const DRIVE_RAMDISK: u32 = 6;

/// the message when the Bin wouldn't keep it (None = it would, or Windows can't tell: delete as before)
/// `kind` = GetDriveTypeW; `nuke` / `max_mb` = the drive's NukeOnDelete / MaxCapacity (MB) from the registry
pub fn refuses(kind: u32, nuke: Option<u32>, max_mb: Option<u32>, size: u64) -> Option<&'static str> {
    if matches!(kind, DRIVE_REMOVABLE | DRIVE_REMOTE | DRIVE_CDROM | DRIVE_RAMDISK) {
        return Some("This drive has no Recycle Bin, so Echo didn't delete the clip. Delete it in File Explorer if you're sure");
    }
    if nuke == Some(1) {
        return Some("The Recycle Bin is set to delete files for good, so Echo didn't delete the clip. Delete it in File Explorer if you're sure");
    }
    if max_mb.is_some_and(|m| size > m as u64 * 1024 * 1024) {
        return Some("The clip is too big for the Recycle Bin, so Echo didn't delete it. Delete it in File Explorer if you're sure");
    }
    None
}

/// The drive's own "delete for good", or the policy for all of them (`policies` = NoRecycleFiles for this account and for the PC)
#[cfg_attr(not(windows), allow(dead_code))]
fn for_good(drive: Option<u32>, policies: [Option<u32>; 2]) -> Option<u32> {
    if policies.contains(&Some(1)) { Some(1) } else { drive }
}

/// `refuses` for a file on this PC
#[cfg(windows)]
pub fn bin_refuses(path: &std::path::Path) -> Option<&'static str> {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW};
    use windows::Win32::System::Registry::{RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD};
    let size = std::fs::metadata(path).ok()?.len();
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let file = wide(&path.to_string_lossy());
    let mut root = [0u16; 512];
    // SAFETY: both strings are NUL-terminated; root is a writable buffer of its stated length.
    unsafe { GetVolumePathNameW(PCWSTR(file.as_ptr()), &mut root) }.ok()?;
    // SAFETY: root was NUL-terminated by GetVolumePathNameW.
    let kind = unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) };
    let mut vol = [0u16; 64];
    // SAFETY: as above; vol is a writable buffer ("\\?\Volume{guid}\" is 49 letters).
    let guid = unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(root.as_ptr()), &mut vol) }.ok().map(|_| {
        let s = String::from_utf16_lossy(&vol[..vol.iter().position(|&c| c == 0).unwrap_or(vol.len())]);
        s.find('{').map(|a| s[a..].trim_end_matches('\\').to_string()).unwrap_or_default()
    });
    let dword = |root: HKEY, sub: &str, name: &str| -> Option<u32> {
        let (sub, name) = (wide(sub), wide(name));
        let (mut v, mut n) = (0u32, 4u32);
        // SAFETY: v is a 4-byte buffer and n says so; the key and value names are NUL-terminated.
        let r = unsafe { RegGetValueW(root, PCWSTR(sub.as_ptr()), PCWSTR(name.as_ptr()), RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as *mut _), Some(&mut n)) };
        r.is_ok().then_some(v)
    };
    let read = |name: &str| dword(HKEY_CURRENT_USER, &format!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\BitBucket\\Volume\\{}", guid.as_deref().filter(|g| !g.is_empty())?), name);
    let policy = |root: HKEY| dword(root, r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer", "NoRecycleFiles");
    refuses(kind, for_good(read("NukeOnDelete"), [policy(HKEY_CURRENT_USER), policy(HKEY_LOCAL_MACHINE)]), read("MaxCapacity"), size)
}

#[cfg(test)]
mod tests {
    use super::{for_good, refuses};

    #[test]
    fn a_policy_for_all_drives_counts_like_the_drives_own_setting() {
        assert_eq!(for_good(Some(0), [Some(1), None]), Some(1));
        assert_eq!(for_good(None, [None, Some(1)]), Some(1));
        assert_eq!(for_good(Some(1), [None, None]), Some(1));
        assert_eq!(for_good(Some(0), [Some(0), None]), Some(0), "a policy that is there and off");
        assert_eq!(for_good(None, [None, None]), None, "no setting at all: as before");
    }

    #[test]
    fn recycle_refuses_when_no_bin() {
        let gb = 1024 * 1024 * 1024;
        assert!(refuses(3, None, None, 50 * gb).is_none(), "a fixed drive with no settings: as before");
        assert!(refuses(3, Some(0), Some(20_000), gb).is_none(), "fits");
        assert!(refuses(3, Some(0), Some(500), gb).unwrap().contains("too big"));
        assert!(refuses(3, Some(1), Some(20_000), 1).unwrap().contains("for good"));
        assert!(refuses(2, None, None, 1).unwrap().contains("no Recycle Bin"), "USB stick");
        assert!(refuses(4, None, None, 1).unwrap().contains("no Recycle Bin"), "network share");
        assert!(refuses(0, None, None, 1).is_none() && refuses(1, None, None, 1).is_none(), "Windows can't tell: as before");
    }
}
