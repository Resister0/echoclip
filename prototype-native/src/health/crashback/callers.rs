//! Which program files called into the one that broke, for a crash in a library: "ntdll.dll +0x1a12d" alone (four PCs with 2.0.66, 26 Dec
//! 2026) says nothing, everybody uses that file. Read from the broken thread's own stack while it waits, by the helper thread, with the
//! tables every 64-bit program file brings along. No symbols, no memory picture, nothing is sent from here.
use windows_sys::Win32::System::Diagnostics::Debug::{RtlLookupFunctionEntry, RtlVirtualUnwind, CONTEXT, UNW_FLAG_NHANDLER};

const DEEP: usize = 48;
/// a stack is 1 to 8 MB; whatever points further away is no stack
const STACK: u64 = 8 << 20;

/// Windows writes the vector registers with instructions that want this
#[repr(C, align(16))]
struct Even(CONTEXT);

/// Addresses in the functions that called, the nearest first.
///
/// # Safety
/// `at` belongs to a thread that stands still. A stack that is broken itself can still end in a fault here: the caller has already
/// written down and started what matters.
pub unsafe fn addresses(at: *const CONTEXT) -> Vec<usize> {
    let mut out = vec![];
    if at.is_null() {
        return out;
    }
    let mut c = Even(std::ptr::read_unaligned(at));
    let first = c.0.Rsp;
    for _ in 0..DEEP {
        let (pc, sp) = (c.0.Rip, c.0.Rsp);
        if sp % 8 != 0 || sp < first || sp - first > STACK {
            break;
        }
        let mut base = 0u64;
        let f = if pc == 0 { std::ptr::null_mut() } else { RtlLookupFunctionEntry(pc, &mut base, std::ptr::null_mut()) };
        if f.is_null() {
            // a function that keeps nothing on the stack, or a call to nowhere: the way back lies on top
            c.0.Rip = std::ptr::read_unaligned(sp as *const u64);
            c.0.Rsp = sp + 8;
        } else {
            let (mut data, mut frame) = (std::ptr::null_mut(), 0u64);
            RtlVirtualUnwind(UNW_FLAG_NHANDLER, base, pc, f, &mut c.0, &mut data, &mut frame, std::ptr::null_mut());
        }
        if c.0.Rip == 0 || c.0.Rsp <= sp {
            break;
        }
        out.push(c.0.Rip as usize);
    }
    out
}

/// The program files in that order, each once in a row, without the one that broke and Windows' own middle layer. Three are enough to
/// know whose call it was, and the same crash keeps the same words on every PC.
pub fn files(broke: &str, called: &[String]) -> Vec<String> {
    const EVERYBODYS: [&str; 6] = ["ntdll.dll", "kernel32.dll", "kernelbase.dll", "ucrtbase.dll", "msvcrt.dll", "an unknown place"];
    let mut out: Vec<String> = vec![];
    for c in called {
        let f = c.split(" +0x").next().unwrap_or(c);
        let low = f.to_lowercase();
        if EVERYBODYS.contains(&low.as_str()) || broke.split(" +0x").next().is_some_and(|b| b.eq_ignore_ascii_case(f)) || out.last().is_some_and(|l| l == f) {
            continue;
        }
        out.push(f.into());
        if out.len() == 3 {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_who_called_and_nothing_everybody_uses() {
        let c = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(files("ntdll.dll +0x1a12d", &c(&["ntdll.dll +0x5", "nvoglv64.dll +0x10", "nvoglv64.dll +0x20", "OPENGL32.dll +0x1", "Echo +0x9", "Echo +0x8", "KERNEL32.DLL +0x2"])), ["nvoglv64.dll", "OPENGL32.dll", "Echo"]);
        assert_eq!(files("atio6axx.dll +0x1", &c(&["atio6axx.dll +0x2", "an unknown place", "Echo +0x1", "user32.dll +0x1", "Echo +0x7", "x.dll +0x1"])), ["Echo", "user32.dll", "Echo"]);
        assert!(files("ntdll.dll +0x1", &c(&["ntdll.dll +0x2"])).is_empty());
    }

    #[test]
    fn finds_the_way_back_through_real_functions() {
        use windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureContext;
        #[inline(never)]
        fn deep(n: u32) -> Vec<usize> {
            if n > 0 {
                let v = deep(n - 1);
                return std::hint::black_box(v);
            }
            // SAFETY: this thread's own state, read while it stands right here.
            unsafe {
                let mut c = Even(std::mem::zeroed());
                RtlCaptureContext(&mut c.0);
                addresses(&c.0)
            }
        }
        let v = deep(5);
        assert!(v.len() >= 6, "{v:x?}");
        let (from, to) = (deep as fn(u32) -> Vec<usize> as usize, deep as fn(u32) -> Vec<usize> as usize + 0x1000);
        assert!(v.iter().filter(|a| (from..to).contains(a)).count() >= 5, "{v:x?} {from:x}");
        // SAFETY: nothing to read.
        assert!(unsafe { addresses(std::ptr::null()) }.is_empty());
    }
}
