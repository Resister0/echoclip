//! Linux: more room for the video player next to a graphics driver. Libraries loaded while a program runs share a small block of memory
//! that is set aside when it starts ("static TLS", 512 bytes of it to spare). NVIDIA's driver can take all of it, and then libmpv doesn't
//! load: "cannot allocate memory in static TLS block" (an RTX 5050 on CachyOS, 31 Dec 2026). The size can only be given at the start.
//!
//! So the failed load leaves a file behind, and with it there Echo starts itself once more with more room, before there is a window or a
//! recorder. Nobody else gets that second start. `ROOM` in the environment says it has happened: it can't go round in circles.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

const ROOM: &str = "ECHO_MORE_TLS";
const TUNABLES: &str = "GLIBC_TUNABLES";
/// 16 KB for each thread, NVIDIA's libraries and libmpv's take a few hundred bytes each
const SIZE: &str = "glibc.rtld.optional_static_tls=0x4000";

/// this Echo was started with more room
static HAS: AtomicBool = AtomicBool::new(false);

fn mark() -> PathBuf {
    echo_core::settings::data_dir().join("more-tls")
}

pub fn is_it(error: &str) -> bool {
    error.contains("static TLS block") // English for everybody
}

/// The player didn't load for this reason. true = the next start helps
pub fn remember() -> bool {
    !HAS.load(Ordering::Relaxed) && std::fs::write(mark(), "").is_ok()
}

/// what somebody set themselves stays
fn tunables(before: Option<&OsStr>) -> OsString {
    let mut v = before.map(OsStr::to_owned).unwrap_or_default();
    if !v.is_empty() {
        v.push(":");
    }
    v.push(SIZE);
    v
}

/// In main(), before any thread. Only for Echo itself, not for the helpers it starts from its own file
pub fn early() {
    use std::os::unix::process::CommandExt as _;
    if std::env::var_os(ROOM).is_some() {
        HAS.store(true, Ordering::Relaxed);
        std::env::remove_var(ROOM);
        // the programs Echo starts get what was set before
        let was = std::env::var_os("ECHO_TLS_WAS").filter(|v| !v.is_empty());
        std::env::remove_var("ECHO_TLS_WAS");
        match was {
            Some(v) => std::env::set_var(TUNABLES, v),
            None => std::env::remove_var(TUNABLES),
        }
        return;
    }
    if !mark().exists() || std::env::args().any(|a| a == "--mpv-probe" || a == "--rclone-pass") {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let was = std::env::var_os(TUNABLES);
    let mut args = std::env::args_os();
    let name = args.next().unwrap_or_else(|| exe.clone().into());
    // comes back only when it didn't work: then this Echo goes on as it is
    let e = std::process::Command::new(&exe).arg0(name).args(args).env(ROOM, "1").env(TUNABLES, tunables(was.as_deref())).env("ECHO_TLS_WAS", was.unwrap_or_default()).exec();
    echo_core::recorder::log_line(&format!("player: Echo couldn't start itself with more room ({e})"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_that_error_and_nothing_set_before_is_lost() {
        assert!(is_it("/usr/lib/libgomp.so.1: cannot allocate memory in static TLS block"));
        assert!(!is_it("libmpv.so.2: cannot open shared object file: No such file or directory"));
        assert_eq!(tunables(None), SIZE);
        assert_eq!(tunables(Some(OsStr::new("glibc.malloc.check=1"))).to_string_lossy(), format!("glibc.malloc.check=1:{SIZE}"));
    }

    /// The setting really gives a library that room. Two processes of a small C program: without it the library is refused
    #[test]
    fn a_library_that_needs_the_room_loads_with_it() {
        let d = std::env::temp_dir().join(format!("echo-moretls-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("l.c"), "__thread char big[6000] __attribute__((tls_model(\"initial-exec\"))); char *f(void) { return big; }").unwrap();
        std::fs::write(d.join("m.c"), "#include <dlfcn.h>\n#include <stdio.h>\nint main(int n, char **v) { if (dlopen(v[1], RTLD_NOW)) return 0; puts(dlerror()); return 1; }").unwrap();
        let cc = |args: &[&str]| std::process::Command::new("cc").current_dir(&d).args(args).status().is_ok_and(|s| s.success());
        if cc(&["-shared", "-fPIC", "-o", "l.so", "l.c"]) && cc(&["-o", "m", "m.c", "-ldl"]) {
            let run = |room: bool| {
                let mut c = std::process::Command::new(d.join("m"));
                c.arg(d.join("l.so")).env_remove(TUNABLES);
                if room { c.env(TUNABLES, SIZE); }
                let o = c.output().unwrap();
                (o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned())
            };
            let (ok, said) = run(false);
            assert!(!ok && is_it(&said), "{said}");
            assert!(run(true).0);
        }
        std::fs::remove_dir_all(&d).unwrap();
    }
}
