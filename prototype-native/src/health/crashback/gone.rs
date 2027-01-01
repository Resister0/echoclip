//! A crash "in an unknown place" is mostly a call into a program file that has been unloaded (three of four reports from one PC, 27 Dec
//! 2026). Windows keeps the names of the last 64 it unloaded, inside Echo's own process: the report then names that one file.

/// one entry as Windows keeps it (RTL_UNLOAD_EVENT_TRACE)
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Gone {
    base: usize,
    size: usize,
    /// counts up with every file unloaded
    nth: u32,
    _time: u32,
    _sum: u32,
    name: [u16; 32],
    _version: [u32; 2],
}

/// "x.dll (unloaded) +0x12" when `at` lay in one of them; the one unloaded last, since a place is used again
pub fn find(list: &[Gone], at: usize) -> Option<String> {
    let g = list.iter().filter(|g| g.base != 0 && at >= g.base && at - g.base < g.size).max_by_key(|g| g.nth)?;
    let name = String::from_utf16_lossy(&g.name);
    let name = name.split('\0').next().unwrap_or("").rsplit(['\\', '/']).next().unwrap_or("").trim();
    (!name.is_empty()).then(|| format!("{name} (unloaded) +0x{:x}", at - g.base)) // English for everybody
}

#[cfg(windows)]
pub fn place(at: usize) -> Option<String> {
    #[link(name = "ntdll")]
    extern "system" {
        fn RtlGetUnloadEventTrace() -> *const Gone;
    }
    // SAFETY: Windows' own list in this process, 64 entries since Vista and never freed; copied before it is looked at.
    let list: Vec<Gone> = unsafe {
        let p = RtlGetUnloadEventTrace();
        if p.is_null() {
            return None;
        }
        (0..64).map(|i| std::ptr::read_unaligned(p.add(i))).collect()
    };
    find(&list, at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gone(base: usize, size: usize, nth: u32, name: &str) -> Gone {
        let mut n = [0; 32];
        name.encode_utf16().take(32).enumerate().for_each(|(i, c)| n[i] = c);
        Gone { base, size, nth, _time: 0, _sum: 0, name: n, _version: [0; 2] }
    }

    #[test]
    fn a_file_that_is_gone_is_named() {
        let l = [gone(0x1000, 0x100, 1, "old.dll"), gone(0x1000, 0x200, 5, "overlay64.dll"), gone(0x9000, 0x10, 2, "x.dll"), gone(0, 0, 0, "")];
        assert_eq!(find(&l, 0x1012).as_deref(), Some("overlay64.dll (unloaded) +0x12"));
        assert_eq!((find(&l, 0x1200), find(&l, 0), find(&l, 0xfff)), (None, None, None));
        assert_eq!(find(&[gone(0x10, 0x10, 1, "a name that is longer than thirty-two.dll")], 0x10).as_deref(), Some("a name that is longer than thirt (unloaded) +0x0"));
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn an_entry_is_as_big_as_windows_one() {
        assert_eq!(std::mem::size_of::<Gone>(), 104);
    }

    /// a real file, loaded and let go of again
    #[cfg(windows)]
    #[test]
    fn windows_remembers_it() {
        use windows_sys::Win32::Foundation::FreeLibrary;
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
        // SAFETY: a file of Windows that nothing here uses; the address is only compared.
        let at = unsafe {
            let m = LoadLibraryA(c"cabinet.dll".as_ptr().cast());
            assert!(!m.is_null());
            let at = GetProcAddress(m, c"FDICreate".as_ptr().cast()).unwrap() as usize;
            FreeLibrary(m);
            at
        };
        assert!(place(at).is_some_and(|p| p.to_lowercase().starts_with("cabinet.dll (unloaded)")), "{:?}", place(at));
    }
}
