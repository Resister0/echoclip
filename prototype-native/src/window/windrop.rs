//! Windows: files dragged onto Echo while it runs as administrator (Settings > App Settings). Windows doesn't let a normal program
//! (Explorer) hand anything to an administrator's one, so the usual drop target only shows the "no" sign and nothing
//! arrives. Windows' older way, the WM_DROPFILES message, may be let through for one window: here that's done when Echo
//! has those rights and Explorer doesn't. Every other PC keeps the usual target (with the overlay while dragging).
//! The server switch off:admin_drop leaves it all as it was.
#[cfg(windows)]
pub use win::wire;

/// Only when Echo has administrator rights and Explorer hasn't: the one case where Windows keeps the files back.
#[cfg_attr(not(windows), allow(dead_code))]
fn needed(echo_admin: bool, explorer_lower: bool, off: bool) -> bool {
    echo_admin && explorer_lower && !off
}

#[cfg(windows)]
mod win {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::Ole::RevokeDragDrop;
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, DragAcceptFiles, DragFinish, DragQueryFileW, SetWindowSubclass, HDROP};
    use windows_sys::Win32::UI::WindowsAndMessaging::{ChangeWindowMessageFilterEx, MSGFLT_ALLOW, WM_COPYDATA, WM_DROPFILES};

    /// the message Explorer's file list travels with; it has no name in the headers
    const WM_COPYGLOBALDATA: u32 = 0x0049;

    thread_local! {
        /// what to do with the files that arrive
        static TAKE: RefCell<Option<fn(Vec<PathBuf>)>> = const { RefCell::new(None) };
    }

    // SAFETY: Windows calls this with the window it was set on and a message's own values. For WM_DROPFILES wParam is a valid
    // file list until DragFinish, which comes after the last read; each buffer is as long as the length Windows gave, plus
    // the closing zero.
    unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
        if msg != WM_DROPFILES {
            return DefSubclassProc(h, msg, wp, lp);
        }
        let drop = wp as HDROP;
        let n = DragQueryFileW(drop, u32::MAX, std::ptr::null_mut(), 0);
        let mut files = Vec::new();
        for i in 0..n {
            let len = DragQueryFileW(drop, i, std::ptr::null_mut(), 0) as usize;
            let mut buf = vec![0u16; len + 1];
            DragQueryFileW(drop, i, buf.as_mut_ptr(), len as u32 + 1);
            files.push(PathBuf::from(<std::ffi::OsString as std::os::windows::ffi::OsStringExt>::from_wide(&buf[..len])));
        }
        DragFinish(drop);
        if let Some(take) = TAKE.with(|t| *t.borrow()) {
            take(files);
        }
        0
    }

    pub fn wire(hwnd: isize, take: fn(Vec<PathBuf>)) {
        if !super::needed(echo_core::winutil::echo_elevated(), echo_core::winutil::explorer_is_lower(), crate::crashmark::off("admin_drop")) {
            return;
        }
        TAKE.with(|t| *t.borrow_mut() = Some(take));
        let h = hwnd as HWND;
        // SAFETY: Echo's own window, on the thread that made it. The usual target goes first, or Windows asks only that one.
        // The procedure above handles one message and passes everything else on.
        let ok = unsafe {
            RevokeDragDrop(h);
            for m in [WM_DROPFILES, WM_COPYDATA, WM_COPYGLOBALDATA] {
                ChangeWindowMessageFilterEx(h, m, MSGFLT_ALLOW, std::ptr::null_mut());
            }
            DragAcceptFiles(h, 1);
            SetWindowSubclass(h, Some(proc), 0xEC41, 0)
        };
        echo_core::recorder::log_line(&format!("drop: Echo runs as administrator, Explorer doesn't - files come the older way ({})", if ok != 0 { "ok" } else { "failed" }));
    }
}

#[cfg(test)]
mod tests {
    use super::needed;

    #[test]
    fn only_an_administrators_echo_next_to_a_normal_explorer_changes() {
        assert!(needed(true, true, false));
        // a normal Echo, UAC off (both have the rights), and the server switch keep the usual target
        for (echo, explorer, off) in [(false, true, false), (false, false, false), (true, false, false), (true, true, true)] {
            assert!(!needed(echo, explorer, off));
        }
    }
}
