//! Linux AppImage: is the bundled video player library safe to load? (15 Dec 2026, Discord report, Nobara 44 laptop.)
//! The AppImage carries Ubuntu 22.04's libmpv.so.1 (mpv 0.34) for PCs without a libmpv of their own. It crashed in
//! mpv_render_context_create and took Echo down the moment Home's player started: at start whenever there are clips, after
//! every save. The cause (found 22 Dec 2026) wasn't the graphics driver but Echo: mpv 0.34 reads a third field of the
//! OpenGL parameters that Echo's struct didn't have (`GlInit` below, `mpv::OpenGlInitParams`), so it worked or crashed by what
//! lay behind it in memory. Both have it now. The check stays for whatever else can go wrong in there: a crash in a library
//! can't be caught in the same process, so a helper (Echo itself with `--mpv-probe <lib>`) starts that library's OpenGL
//! renderer once per Echo version, on an offscreen EGL context. The helper dying = proof: Echo doesn't load that library and
//! the player asks for the system's mpv (Fedora / Nobara: mpv-libs) instead of the whole app closing.
//!
//! STANDARDS K7: only the bundled library is checked (a system libmpv.so.2 is loaded before it is ever looked at);
//! a helper that can't make an OpenGL context (no EGL, no GPU), times out or ends with an error proves nothing and
//! changes nothing; one helper run per version (~0.2 s, offscreen, nothing on screen); the answer and why go in the log;
//! server switch `off:mpv_probe`.

use std::path::Path;
use std::time::{Duration, Instant};

/// the helper's exit code when it couldn't test (no EGL / OpenGL here): no proof either way
pub const CANT_TEST: i32 = 2;

/// What the helper's end says about the library.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Verdict {
    Works,
    Crashes,
    Unknown,
}

/// exit code (None = ended by a signal) -> verdict; `signal` = which one. Only a crash signal is proof (16 Dec 2026): a
/// SIGKILL from the out-of-memory killer or a memory cap, or a SIGTERM while the PC logs out, says nothing about the
/// library - and a "bad" answer is kept for the whole version (seen once in a busy test run)
pub fn verdict(code: Option<i32>, signal: Option<i32>) -> Verdict {
    match (code, signal) {
        (Some(0), _) => Verdict::Works,
        // SIGILL, SIGTRAP, SIGABRT, SIGBUS, SIGFPE, SIGSEGV
        (None, Some(4 | 5 | 6 | 7 | 8 | 11)) => Verdict::Crashes,
        _ => Verdict::Unknown, // CANT_TEST, a missing library, a timeout we killed, a kill from outside...
    }
}

/// the helper's end -> verdict
fn verdict_of(st: &std::process::ExitStatus) -> Verdict {
    use std::os::unix::process::ExitStatusExt;
    verdict(st.code(), st.signal())
}

/// the remembered answer: "<version> <bad|ok> <library>" - kept per version and library
fn cached(text: &str, version: &str, lib: &str) -> Option<bool> {
    let (v, rest) = text.trim().split_once(' ')?;
    let (r, l) = rest.split_once(' ')?;
    (v == version && l == lib).then(|| r == "ok")
}

/// the name the answer is kept under: the library's path inside the AppImage. The AppImage is mounted at a new
/// /tmp/.mount_EchoXXXXXX each start, so the whole path never matched again and the check (a crashing helper on the
/// PCs it's for) ran at every start (15 Dec 2026). Any other path is kept as it is.
fn lib_key(lib: &Path) -> String {
    let s = lib.to_string_lossy();
    match s.find("/.mount_") {
        Some(i) => match s[i + 1..].find('/') {
            Some(j) => format!("appimage:{}", &s[i + 1 + j + 1..]),
            None => s.to_string(),
        },
        None => s.to_string(),
    }
}

/// Ends the helper at once with `code`, without running the libraries' exit handlers: a crash while libmpv or the
/// graphics driver cleans up at exit would count as "crashes" for a library that worked
pub fn exit_now(code: i32) -> ! {
    extern "C" {
        fn _exit(code: i32) -> !;
    }
    // SAFETY: _exit only ends the process; nothing after it runs.
    unsafe { _exit(code) }
}

/// Should Echo load the bundled library `lib`? `exe` = Echo (the helper), `dir` = Echo's data folder (the answer is
/// kept there), `off` = the server switched the check off. Logs through `log`.
pub fn usable(lib: &Path, exe: &Path, dir: &Path, version: &str, off: bool, log: &dyn Fn(&str)) -> bool {
    if off {
        return true;
    }
    let file = dir.join("mpv-probe");
    let key = lib_key(lib);
    if let Some(ok) = std::fs::read_to_string(&file).ok().and_then(|t| cached(&t, version, &key)) {
        return ok;
    }
    let started = Instant::now();
    let once = || -> Option<(Verdict, Option<std::process::ExitStatus>)> {
        let mut child = std::process::Command::new(exe)
            .arg("--mpv-probe")
            .arg(lib)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok()?;
        let at = Instant::now();
        let code = loop {
            match child.try_wait() {
                Ok(Some(st)) => break Some(st),
                Ok(None) if at.elapsed() < Duration::from_secs(10) => std::thread::sleep(Duration::from_millis(20)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
            }
        };
        // timed out: I killed it myself, that's no proof
        Some((code.as_ref().map_or(Verdict::Unknown, verdict_of), code))
    };
    let Some((mut v, mut code)) = once() else {
        log("player: couldn't start the video library check - loading the bundled one");
        return true;
    };
    // 16 Dec 2026: a crash is asked again before it's kept for the whole version - a working library that died once
    // (a busy PC) would otherwise lose the player until the next update
    if v == Verdict::Crashes {
        if let Some((v2, c2)) = once() {
            if v2 != Verdict::Crashes {
                log(&format!("player: the video library check crashed once ({code:?}), then ended {c2:?} - not kept"));
                (v, code) = (Verdict::Unknown, c2);
            }
        }
    }
    let ms = started.elapsed().as_millis();
    match v {
        Verdict::Works => log(&format!("player: the AppImage's video library works here (checked in {ms} ms)")),
        Verdict::Crashes => log(&format!("player: the AppImage's video library crashes with this graphics driver (checked in {ms} ms) - not loaded; install mpv (Fedora/Nobara: mpv-libs)")),
        Verdict::Unknown => log(&format!("player: the video library check couldn't tell ({code:?}, {ms} ms) - loading the bundled one")),
    }
    if v != Verdict::Unknown {
        let _ = std::fs::write(&file, format!("{version} {} {key}", if v == Verdict::Works { "ok" } else { "bad" }));
    }
    v != Verdict::Crashes
}

type GetProc = unsafe extern "C" fn(*const std::ffi::c_char) -> *mut std::ffi::c_void;
type GetPlatformDisplay = unsafe extern "C" fn(u32, *mut std::ffi::c_void, *const isize) -> *mut std::ffi::c_void;

#[repr(C)]
struct GlInit {
    get_proc_address: extern "C" fn(*mut std::ffi::c_void, *const std::ffi::c_char) -> *mut std::ffi::c_void,
    ctx: *mut std::ffi::c_void,
    /// null; mpv up to 0.34 reads this field (see the top of the file)
    extra_exts: *const std::ffi::c_char,
}

#[repr(C)]
struct Param {
    kind: i32,
    data: *mut std::ffi::c_void,
}

static EGL_GPA: std::sync::OnceLock<GetProc> = std::sync::OnceLock::new();

extern "C" fn gpa(_: *mut std::ffi::c_void, name: *const std::ffi::c_char) -> *mut std::ffi::c_void {
    // SAFETY: eglGetProcAddress takes any name string and returns null when it doesn't know it.
    EGL_GPA.get().map_or(std::ptr::null_mut(), |f| unsafe { f(name) })
}

/// The helper (`echo --mpv-probe <lib>`): an offscreen OpenGL context, then the library's renderer on it. Returns the
/// exit code: 0 = the renderer started, CANT_TEST = no OpenGL here or the library didn't load. A crash ends the
/// process before it returns - that is the answer.
pub fn child(lib: &str) -> i32 {
    // SAFETY: only system EGL and the given libmpv are loaded; every pointer below comes from them and is checked for
    // null before use; the structs match EGL's and libmpv's C headers (client API 1.x render API).
    unsafe {
        let Ok(egl) = libloading::Library::new("libEGL.so.1") else { return CANT_TEST };
        let Ok(get_proc) = egl.get::<GetProc>(b"eglGetProcAddress\0") else { return CANT_TEST };
        let get_proc: GetProc = *get_proc;
        let _ = EGL_GPA.set(get_proc);
        let gpd = get_proc(c"eglGetPlatformDisplayEXT".as_ptr());
        if gpd.is_null() {
            return CANT_TEST;
        }
        let gpd: GetPlatformDisplay = std::mem::transmute(gpd);
        let dpy = gpd(0x31DD, std::ptr::null_mut(), std::ptr::null()); // EGL_PLATFORM_SURFACELESS_MESA
        type Init = unsafe extern "C" fn(*mut std::ffi::c_void, *mut i32, *mut i32) -> u32;
        type Bind = unsafe extern "C" fn(u32) -> u32;
        type Choose = unsafe extern "C" fn(*mut std::ffi::c_void, *const i32, *mut *mut std::ffi::c_void, i32, *mut i32) -> u32;
        type MakeCtx = unsafe extern "C" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, *mut std::ffi::c_void, *const i32) -> *mut std::ffi::c_void;
        type MakeSurf = unsafe extern "C" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, *const i32) -> *mut std::ffi::c_void;
        type Current = unsafe extern "C" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, *mut std::ffi::c_void, *mut std::ffi::c_void) -> u32;
        let (Ok(init), Ok(bind), Ok(choose), Ok(mk_ctx), Ok(mk_surf), Ok(current)) = (
            egl.get::<Init>(b"eglInitialize\0"),
            egl.get::<Bind>(b"eglBindAPI\0"),
            egl.get::<Choose>(b"eglChooseConfig\0"),
            egl.get::<MakeCtx>(b"eglCreateContext\0"),
            egl.get::<MakeSurf>(b"eglCreatePbufferSurface\0"),
            egl.get::<Current>(b"eglMakeCurrent\0"),
        ) else {
            return CANT_TEST;
        };
        let (mut maj, mut min) = (0, 0);
        if dpy.is_null() || init(dpy, &mut maj, &mut min) == 0 || bind(0x30A2) == 0 {
            return CANT_TEST; // EGL_OPENGL_API
        }
        // EGL_SURFACE_TYPE = PBUFFER, EGL_RENDERABLE_TYPE = OPENGL, EGL_NONE
        let want = [0x3033, 0x0001, 0x3040, 0x0008, 0x3038];
        let (mut cfg, mut n) = (std::ptr::null_mut(), 0);
        if choose(dpy, want.as_ptr(), &mut cfg, 1, &mut n) == 0 || n < 1 {
            return CANT_TEST;
        }
        let ctx = mk_ctx(dpy, cfg, std::ptr::null_mut(), std::ptr::null());
        let surf = mk_surf(dpy, cfg, [0x3057, 64, 0x3056, 64, 0x3038].as_ptr()); // width, height
        if ctx.is_null() || surf.is_null() || current(dpy, surf, surf, ctx) == 0 {
            return CANT_TEST;
        }
        let Ok(mpv) = libloading::Library::new(lib) else { return CANT_TEST };
        type Create = unsafe extern "C" fn() -> *mut std::ffi::c_void;
        type SetOpt = unsafe extern "C" fn(*mut std::ffi::c_void, *const std::ffi::c_char, *const std::ffi::c_char) -> i32;
        type Initialize = unsafe extern "C" fn(*mut std::ffi::c_void) -> i32;
        type RenderCreate = unsafe extern "C" fn(*mut *mut std::ffi::c_void, *mut std::ffi::c_void, *mut Param) -> i32;
        type RenderFree = unsafe extern "C" fn(*mut std::ffi::c_void);
        type Destroy = unsafe extern "C" fn(*mut std::ffi::c_void);
        let (Ok(create), Ok(set), Ok(initialize), Ok(rc_create), Ok(rc_free), Ok(destroy)) = (
            mpv.get::<Create>(b"mpv_create\0"),
            mpv.get::<SetOpt>(b"mpv_set_option_string\0"),
            mpv.get::<Initialize>(b"mpv_initialize\0"),
            mpv.get::<RenderCreate>(b"mpv_render_context_create\0"),
            mpv.get::<RenderFree>(b"mpv_render_context_free\0"),
            mpv.get::<Destroy>(b"mpv_terminate_destroy\0"),
        ) else {
            return CANT_TEST;
        };
        let h = create();
        if h.is_null() {
            return CANT_TEST;
        }
        set(h, c"vo".as_ptr(), c"libmpv".as_ptr());
        set(h, c"ao".as_ptr(), c"null".as_ptr());
        if initialize(h) < 0 {
            return CANT_TEST;
        }
        let mut gl = GlInit { get_proc_address: gpa, ctx: std::ptr::null_mut(), extra_exts: std::ptr::null() };
        let mut params = [
            Param { kind: 1, data: c"opengl".as_ptr() as *mut _ }, // MPV_RENDER_PARAM_API_TYPE
            Param { kind: 2, data: &mut gl as *mut GlInit as *mut _ }, // MPV_RENDER_PARAM_OPENGL_INIT_PARAMS
            Param { kind: 0, data: std::ptr::null_mut() },
        ];
        let mut rc = std::ptr::null_mut();
        let r = rc_create(&mut rc, h, params.as_mut_ptr());
        if r < 0 || rc.is_null() {
            destroy(h);
            return CANT_TEST; // it said no without crashing: Echo's player reports that itself
        }
        rc_free(rc);
        destroy(h);
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// without mpv 0.34's third field that library reads past the struct and crashes, by luck of what lies there
    #[test]
    fn the_opengl_parameters_have_mpv_034s_third_field() {
        assert_eq!(std::mem::size_of::<GlInit>(), 3 * std::mem::size_of::<usize>());
        assert_eq!(std::mem::offset_of!(GlInit, extra_exts), 2 * std::mem::size_of::<usize>());
    }
    #[test]
    fn probe_cache_ignores_the_mount_folder() {
        let a = lib_key(Path::new("/tmp/.mount_EchoAb12/usr/lib/libmpv.so.1"));
        let b = lib_key(Path::new("/tmp/.mount_EchoZz99/usr/lib/libmpv.so.1"));
        assert_eq!(a, b);
        assert_eq!(a, "appimage:usr/lib/libmpv.so.1");
        let t = format!("2.0.57 bad {a}");
        assert_eq!(cached(&t, "2.0.57", &b), Some(false), "the next start finds the answer");
        assert_eq!(lib_key(Path::new("/opt/echo/lib/libmpv.so.1")), "/opt/echo/lib/libmpv.so.1");
    }
    #[test]
    fn only_a_crash_counts_as_proof() {
        assert_eq!(verdict(Some(0), None), Verdict::Works);
        assert_eq!(verdict(None, Some(11)), Verdict::Crashes, "SIGSEGV");
        assert_eq!(verdict(None, Some(6)), Verdict::Crashes);
        assert_eq!(verdict(None, Some(9)), Verdict::Unknown, "SIGKILL: out of memory, not the library");
        assert_eq!(verdict(None, Some(15)), Verdict::Unknown, "SIGTERM: logging out");
        assert_eq!(verdict(Some(CANT_TEST), None), Verdict::Unknown);
        assert_eq!(verdict(Some(1), None), Verdict::Unknown);
    }

    #[test]
    fn the_answer_is_kept_per_version_and_library() {
        let t = "2.0.57 bad /tmp/.mount_Echo/usr/lib/libmpv.so.1";
        assert_eq!(cached(t, "2.0.57", "/tmp/.mount_Echo/usr/lib/libmpv.so.1"), Some(false));
        assert_eq!(cached(t, "2.0.58", "/tmp/.mount_Echo/usr/lib/libmpv.so.1"), None, "a new version checks again");
        assert_eq!(cached(t, "2.0.57", "/other/libmpv.so.1"), None);
        assert_eq!(cached("2.0.57 ok /a/libmpv.so.1", "2.0.57", "/a/libmpv.so.1"), Some(true));
        assert_eq!(cached("", "2.0.57", "/a"), None);
    }

    /// The real thing: the helper runs this test binary's `probe_child` with a library. ECHO_PROBE_BUNDLED = the libmpv.so.1
    /// unpacked from an AppImage; without it, that part is skipped.
    #[test]
    fn the_helper_tells_a_crashing_library_from_a_working_one() {
        let exe = std::env::current_exe().unwrap();
        let run = |lib: &str| {
            let mut c = std::process::Command::new(&exe);
            c.args(["--exact", "mpvprobe::tests::probe_child", "--ignored", "--nocapture"]).env("ECHO_PROBE_LIB", lib);
            let st = c.env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY").output().unwrap().status;
            eprintln!("probe of {lib}: {st:?}");
            verdict_of(&st)
        };
        if std::path::Path::new("/usr/lib64/libmpv.so.2").exists() {
            assert_eq!(run("libmpv.so.2"), Verdict::Works, "the system's mpv");
        }
        // the AppImage's own library, several times: before the third field it crashed by luck
        match std::env::var("ECHO_PROBE_BUNDLED") {
            Ok(lib) => (0..5).for_each(|_| assert_eq!(run(&lib), Verdict::Works, "the bundled mpv 0.34")),
            Err(_) => eprintln!("ECHO_PROBE_BUNDLED not set - the bundled library skipped"),
        }
        assert_eq!(run("/nonexistent/libmpv.so.1"), Verdict::Unknown);
    }

    /// what the helper runs (only through the test above)
    #[test]
    #[ignore]
    fn probe_child() {
        std::process::exit(child(&std::env::var("ECHO_PROBE_LIB").unwrap_or_default()));
    }
}
