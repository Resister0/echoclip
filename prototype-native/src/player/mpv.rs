//! Minimal libmpv binding, loaded at runtime (libmpv-2.dll next to the exe on Windows, libmpv.so.2 on Linux).
//! mpv does the decoding (GPU when it can), audio output and A/V sync; it draws each video frame into an
//! OpenGL texture that Slint then shows like any other image.
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::cell::Cell;
use std::ptr;

#[repr(C)]
pub struct RenderParam {
    pub kind: c_int,
    pub data: *mut c_void,
}
#[repr(C)]
pub struct OpenGlInitParams {
    pub get_proc_address: extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    pub get_proc_address_ctx: *mut c_void,
    /// always null. mpv up to 0.34 (the AppImage brings that one) has this third field and reads it as a text; without it here, it read
    /// whatever lay behind the struct in memory and crashed on most PCs. Newer versions don't look at it
    pub extra_exts: *const c_char,
}
#[repr(C)]
pub struct OpenGlFbo {
    pub fbo: c_int,
    pub w: c_int,
    pub h: c_int,
    pub internal_format: c_int,
}
#[repr(C)]
struct Event {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

pub const P_INVALID: c_int = 0;
pub const P_API_TYPE: c_int = 1;
pub const P_OPENGL_INIT_PARAMS: c_int = 2;
pub const P_OPENGL_FBO: c_int = 3;
pub const P_FLIP_Y: c_int = 4;
pub const P_X11_DISPLAY: c_int = 8;
pub const P_WL_DISPLAY: c_int = 9;
pub const P_BLOCK_FOR_TARGET_TIME: c_int = 12;
pub const P_SKIP_RENDERING: c_int = 13;
pub const P_SW_SIZE: c_int = 17;
pub const P_SW_FORMAT: c_int = 18;
pub const P_SW_STRIDE: c_int = 19;
pub const P_SW_POINTER: c_int = 20;
pub const UPDATE_FRAME: u64 = 1;

type Handle = c_void;
type RenderCtx = c_void;

struct Api {
    _lib: std::sync::Arc<libloading::Library>,
    create: unsafe extern "C" fn() -> *mut Handle,
    initialize: unsafe extern "C" fn(*mut Handle) -> c_int,
    set_option_string: unsafe extern "C" fn(*mut Handle, *const c_char, *const c_char) -> c_int,
    set_property_string: unsafe extern "C" fn(*mut Handle, *const c_char, *const c_char) -> c_int,
    get_property_string: unsafe extern "C" fn(*mut Handle, *const c_char) -> *mut c_char,
    command: unsafe extern "C" fn(*mut Handle, *const *const c_char) -> c_int,
    /// mpv_command_async: queue a command and return at once (the reply event is dropped by drain_events)
    command_async: Option<unsafe extern "C" fn(*mut Handle, u64, *const *const c_char) -> c_int>,
    free: unsafe extern "C" fn(*mut c_void),
    wait_event: unsafe extern "C" fn(*mut Handle, f64) -> *mut Event,
    error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    /// mpv_request_log_messages: mpv's own error lines as events (why a stream couldn't be opened)
    request_log: Option<unsafe extern "C" fn(*mut Handle, *const c_char) -> c_int>,
    /// mpv_observe_property: mpv sends a value's changes as events (mpv_watch.rs)
    observe: Option<unsafe extern "C" fn(*mut Handle, u64, *const c_char, c_int) -> c_int>,
    terminate_destroy: unsafe extern "C" fn(*mut Handle),
    rc_create: unsafe extern "C" fn(*mut *mut RenderCtx, *mut Handle, *mut RenderParam) -> c_int,
    rc_set_update_callback: unsafe extern "C" fn(*mut RenderCtx, Option<extern "C" fn(*mut c_void)>, *mut c_void),
    rc_update: unsafe extern "C" fn(*mut RenderCtx) -> u64,
    rc_render: unsafe extern "C" fn(*mut RenderCtx, *mut RenderParam) -> c_int,
    rc_report_swap: unsafe extern "C" fn(*mut RenderCtx),
    rc_free: unsafe extern "C" fn(*mut RenderCtx),
    /// mpv_command_ret + mpv_free_node_contents for "screenshot-raw" (optional: old libmpv = no still)
    #[cfg_attr(not(windows), allow(dead_code))]
    command_ret: Option<unsafe extern "C" fn(*mut Handle, *const *const c_char, *mut Node) -> c_int>,
    #[cfg_attr(not(windows), allow(dead_code))]
    free_node: Option<unsafe extern "C" fn(*mut Node)>,
}

// mpv_node (client.h) - only what "screenshot-raw" returns: a map of w / h / stride (int64), format (string), data
// (byte array)
#[repr(C)]
#[derive(Clone, Copy)]
#[cfg_attr(not(windows), allow(dead_code))]
union NodeU {
    string: *mut c_char,
    int64: i64,
    list: *mut NodeList,
    ba: *mut ByteArray,
}
#[repr(C)]
#[cfg_attr(not(windows), allow(dead_code))]
struct Node {
    u: NodeU,
    format: c_int,
}
#[repr(C)]
#[cfg_attr(not(windows), allow(dead_code))]
struct NodeList {
    num: c_int,
    values: *mut Node,
    keys: *mut *mut c_char,
}
#[repr(C)]
#[cfg_attr(not(windows), allow(dead_code))]
struct ByteArray {
    data: *mut c_void,
    size: usize,
}
#[cfg(windows)]
const FMT_STRING: c_int = 1;
#[cfg(windows)]
const FMT_INT64: c_int = 4;
#[cfg(windows)]
const FMT_NODE_MAP: c_int = 8;
#[cfg(windows)]
const FMT_BYTE_ARRAY: c_int = 9;

/// The loaded libmpv, kept between players while Echo's window is in use (7 Dec 2026). Loading it (with ffmpeg's
/// libraries) took 60-400 ms on the UI thread every time Home's player started after a minute unused - the Home page
/// hitched. Kept, it costs ~10 MB private memory; `let_go()` (minimized / tray / behind a game) gives that back, and
/// `warm()` loads it again on a worker thread when the window is in front, before anyone opens a clip.
static KEPT: std::sync::Mutex<Option<std::sync::Arc<libloading::Library>>> = std::sync::Mutex::new(None);
static WARMING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
// no libmpv on this PC: warm() stops trying (the player says why when a clip is opened)
static MISSING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn shared_lib() -> Result<std::sync::Arc<libloading::Library>, String> {
    let mut k = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(l) = k.as_ref() {
        return Ok(l.clone());
    }
    let l = std::sync::Arc::new(open_lib().map_err(|(text, tried)| {
        crate::errsend::tell_parts("player", &load_report(&text, &tried));
        text
    })?);
    *k = Some(l.clone());
    Ok(l)
}

/// Load libmpv in the background if it isn't loaded (cheap to call often)
pub fn warm() {
    use std::sync::atomic::Ordering;
    // try_lock: while it's being loaded (the AppImage's check can take a few seconds) the window doesn't wait for it
    if MISSING.load(Ordering::Acquire) || KEPT.try_lock().map(|k| k.is_some()).unwrap_or(true) || WARMING.swap(true, Ordering::AcqRel) {
        return;
    }
    std::thread::spawn(|| {
        if shared_lib().is_err() {
            MISSING.store(true, Ordering::Release);
        }
        WARMING.store(false, Ordering::Release);
    });
}

/// Stop keeping libmpv: it's unloaded once no player uses it any more. True if it was kept.
pub fn let_go() -> bool {
    KEPT.try_lock().map(|mut k| k.take().is_some()).unwrap_or(false)
}

fn load_api() -> Result<Api, String> {
    let lib = shared_lib()?;
    // SAFETY: the symbols are libmpv's C API with the signatures in Api; the Arc in `_lib` keeps the library loaded
    // for as long as these function pointers live
    unsafe {
        macro_rules! f {
            ($n:literal) => {
                *lib.get(concat!($n, "\0").as_bytes()).map_err(|e| format!("{}: {e}", $n))?
            };
        }
        Ok(Api {
            create: f!("mpv_create"),
            initialize: f!("mpv_initialize"),
            set_option_string: f!("mpv_set_option_string"),
            set_property_string: f!("mpv_set_property_string"),
            get_property_string: f!("mpv_get_property_string"),
            command: f!("mpv_command"),
            command_async: lib.get(b"mpv_command_async\0").ok().map(|s| *s),
            free: f!("mpv_free"),
            wait_event: f!("mpv_wait_event"),
            error_string: f!("mpv_error_string"),
            request_log: lib.get(b"mpv_request_log_messages\0").ok().map(|s| *s),
            observe: lib.get(b"mpv_observe_property\0").ok().map(|s| *s),
            terminate_destroy: f!("mpv_terminate_destroy"),
            rc_create: f!("mpv_render_context_create"),
            rc_set_update_callback: f!("mpv_render_context_set_update_callback"),
            rc_update: f!("mpv_render_context_update"),
            rc_render: f!("mpv_render_context_render"),
            rc_report_swap: f!("mpv_render_context_report_swap"),
            rc_free: f!("mpv_render_context_free"),
            command_ret: lib.get(b"mpv_command_ret\0").ok().map(|s| *s),
            free_node: lib.get(b"mpv_free_node_contents\0").ok().map(|s| *s),
            _lib: lib,
        })
    }
}

/// The error report about a libmpv that didn't load. The text for the person is long, and the report was cut before the part that says why.
/// First come the files that are there and didn't load: the AppImage's own names the library it misses. A report without such a line
/// means there was none, as in the plain .tar.gz. Then what the system said to each name.
fn load_report(text: &str, tried: &[String]) -> Vec<String> {
    let what = text.split(" - ").next().unwrap_or(text).to_string();
    let (mut there, mut gone) = (vec![], vec![]);
    for t in tried {
        let (name, why) = t.split_once(": ").unwrap_or((t.as_str(), ""));
        match name.rsplit_once(['/', '\\']) {
            Some((_, file)) => there.push(format!("{file} is there: {why}")), // English for everybody
            // "libmpv.so.2: libmpv.so.2: cannot open shared object file"
            None => gone.push(if why.starts_with(name) { why.to_string() } else { t.clone() }),
        }
    }
    std::iter::once(what).chain(there).chain(gone).collect()
}

/// Finds and loads libmpv (next to the exe first, then the system's). Err = the text for the person, and each file tried with its error
fn open_lib() -> Result<libloading::Library, (String, Vec<String>)> {
    let names: &[&str] = if cfg!(windows) { &["libmpv-2.dll", "mpv-2.dll", "mpv-1.dll"] } else { &["libmpv.so.2", "libmpv.so.1", "libmpv.so"] };
    let mut dirs: Vec<std::path::PathBuf> = vec![];
    if let Some(d) = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())) {
        dirs.push(d.clone());
        // cargo run puts the exe in target/release: also look in the project folder
        if let Some(p) = d.parent().and_then(|p| p.parent()) {
            dirs.push(p.to_path_buf());
        }
        // Linux AppImage: the bundled libmpv.so.1 (+ its libraries) sits in usr/lib next to usr/bin. Checked per name,
        // so a system libmpv.so.2 (newer mpv, the distro's own VA-API drivers) still wins over the bundled .so.1.
        if cfg!(target_os = "linux") {
            if let Some(p) = d.parent() {
                dirs.push(p.join("lib"));
            }
        }
    }
    let mut tried = vec![];
    #[cfg(windows)]
    if let Some(d) = dirs.first() {
        vulkan_fallback(d, &mut tried);
    }
    let mut lib = None;
    // ECHO_MPV_LIB=<file>: load exactly this libmpv first (testing the AppImage's bundled one on a PC that has mpv)
    if let Some(p) = std::env::var_os("ECHO_MPV_LIB") {
        // SAFETY: loading libmpv runs its start-up code; it is the mpv library the person picked with ECHO_MPV_LIB.
        match unsafe { libloading::Library::new(&p) } {
            Ok(l) => lib = Some(l),
            Err(e) => tried.push(format!("ECHO_MPV_LIB: {e}")),
        }
    }
    let mut skip_by_name = false;
    'outer: for n in names {
        if lib.is_some() {
            break;
        }
        for d in &dirs {
            let p = d.join(n);
            // the AppImage's own libmpv is tried by a helper first, a crash there can't take Echo down (echo_core::mpvprobe)
            if p.exists() && bundled_crashes(&p, d) {
                tried.push(format!("{}: crashes with this graphics driver", p.display()));
                skip_by_name = true;
                continue;
            }
            if p.exists() {
                #[cfg(target_os = "linux")]
                for l in echo_core::mpvprobe::lend(&p) {
                    echo_core::recorder::log_line(&format!("player: this PC has no {l}, the player uses Echo's copy"));
                }
                // SAFETY: loading libmpv runs its start-up code; these are the known libmpv file names next to Echo.
                match unsafe { libloading::Library::new(&p) } {
                    Ok(l) => {
                        lib = Some(l);
                        break 'outer;
                    }
                    // e.g. one of ITS libraries is missing: say so instead of a bare "not found"
                    Err(e) => tried.push(format!("{}: {}", p.display(), why(&e))),
                }
            }
        }
        // by its name alone the loader also looks in the AppImage's usr/lib (Echo's RUNPATH) - the same file again
        if std::mem::take(&mut skip_by_name) {
            continue;
        }
        // SAFETY: loading libmpv runs its start-up code; the system's own libmpv by its usual name.
        match unsafe { libloading::Library::new(n) } {
            Ok(l) => {
                lib = Some(l);
                break 'outer;
            }
            Err(e) => tried.push(format!("{n}: {}", why(&e))),
        }
    }
    // shown as "Can't play: ..." in the player; Linux: say which package brings it
    #[cfg(target_os = "linux")]
    let hint = linux_hint(echo_core::linuxutil::immutable_os(), &echo_core::linuxutil::install_cmd("mpv"));
    #[cfg(target_os = "linux")]
    let hint = if tried.iter().any(|t| crate::moretls::is_it(t)) && crate::moretls::remember() { " - restart Echo once, then it works".to_string() } else { hint };
    #[cfg(not(target_os = "linux"))]
    let hint = " - updating the graphics driver usually fixes this";
    let what = if tried.iter().any(|t| t.ends_with("crashes with this graphics driver")) {
        "the video player library inside Echo doesn't work with this graphics driver"
    } else {
        "libmpv not found"
    };
    lib.ok_or_else(|| (format!("{what}{hint} ({})", tried.join("; ")), tried))
}

/// Linux: what to do when libmpv didn't load. 21 Dec 2026: Bazzite / Silverblue / SteamOS don't install packages the
/// usual way - a Bazzite player was told to install mpv-libs; the Flatpak has the player inside (like the recorder's
/// message, screenshare.rs). `cmd` = this system's own command for it (linuxutil.rs `install_cmd`)
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn linux_hint(immutable: bool, cmd: &str) -> String {
    if immutable {
        " - this system doesn't install programs the usual way: use Echo's Flatpak instead, it has the player built in (echoclip.link/download)".into()
    } else if cmd.starts_with("sudo apt") {
        format!(" - {cmd} brings it (on Ubuntu 22.04, Debian 11 and older it's called libmpv1), then restart Echo")
    } else if cmd.starts_with("sudo") {
        format!(" - {cmd} brings it, then restart Echo")
    } else {
        " - install mpv with its library (libmpv) from your package manager, then restart Echo".into()
    }
}

/// a load error with Windows' own reason ("LoadLibraryExW failed" alone hid which file was missing)
fn why(e: &libloading::Error) -> String {
    match std::error::Error::source(e) {
        Some(s) => format!("{e}: {s}"),
        None => e.to_string(),
    }
}

/// 19 Dec 2026: Windows' libmpv-2.dll needs vulkan-1.dll, which comes with a graphics driver. A PC with only Windows'
/// basic display driver, a virtual machine or Windows Server has none, and libmpv didn't load ("LoadLibraryExW
/// failed", a player that never starts). Echo ships the Vulkan loader in vulkan\ (not next to the exe, so it never
/// takes the place of the PC's own) and loads it only when Windows has none; libmpv then uses the one already loaded.
/// mpv still draws with Direct3D or OpenGL there: the loader alone finds no Vulkan driver, which mpv handles.
///
/// 28 Dec 2026: the same for a loader that is too old. The last driver of a GeForce GT 610 brings one from before Vulkan 1.1, libmpv asks it
/// for functions it doesn't have, and Windows says "the specified procedure could not be found".
#[cfg(windows)]
fn vulkan_fallback(dir: &std::path::Path, tried: &mut Vec<String>) {
    // SAFETY: Windows' own Vulkan loader by its usual name; loading it only runs its start-up code.
    if let Ok(own) = unsafe { libloading::Library::new("vulkan-1.dll") } {
        // SAFETY: only asks whether the function is there, nothing is called.
        let Some(gone) = vulkan_misses(|f| unsafe { own.get::<*const c_void>(f.as_bytes()) }.is_ok()) else { return };
        echo_core::recorder::log_line(&format!("player: this PC's Vulkan is too old (no {gone}), the player uses Echo's copy"));
        // it is let go of here: libmpv takes the one that is loaded under that name
    }
    let p = dir.join("vulkan").join("vulkan-1.dll");
    if !p.exists() {
        return;
    }
    // SAFETY: the Khronos Vulkan loader Echo ships, by its full path.
    match unsafe { libloading::Library::new(&p) } {
        // kept loaded for good, so libmpv's import finds it
        Ok(l) => std::mem::forget(l),
        Err(e) => tried.push(format!("{}: {}", p.display(), why(&e))),
    }
}

/// The first function libmpv-2.dll takes from vulkan-1.dll that isn't there. The list is that file's import table; the last two came with
/// Vulkan 1.1.
#[cfg_attr(not(windows), allow(dead_code))]
fn vulkan_misses(has: impl Fn(&str) -> bool) -> Option<&'static str> {
    ["vkGetInstanceProcAddr", "vkEnumeratePhysicalDevices", "vkGetPhysicalDeviceProperties", "vkCreateDisplayPlaneSurfaceKHR",
        "vkGetDisplayModePropertiesKHR", "vkGetDisplayPlaneSupportedDisplaysKHR", "vkGetPhysicalDeviceDisplayPlanePropertiesKHR",
        "vkGetPhysicalDeviceDisplayPropertiesKHR", "vkGetPhysicalDeviceProperties2", "vkGetPhysicalDeviceQueueFamilyProperties2"]
        .into_iter().find(|f| !has(f))
}

/// Linux: `lib` is the AppImage's bundled one (in usr/lib next to usr/bin) and its helper check says it crashes here
fn bundled_crashes(lib: &std::path::Path, dir: &std::path::Path) -> bool {
    #[cfg(target_os = "linux")]
    {
        let Ok(exe) = std::env::current_exe() else { return false };
        if exe.parent().and_then(|b| b.parent()).map(|u| u.join("lib")).as_deref() != Some(dir) {
            return false; // not the bundled one
        }
        let log = |l: &str| echo_core::recorder::log_line(l);
        !echo_core::mpvprobe::usable(lib, &exe, &echo_core::recorder::app_dir_pub(), &crate::lib_set::app_version(), crate::crashmark::off("mpv_probe"), &log)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (lib, dir);
        false
    }
}

fn cs(s: &str) -> CString {
    CString::new(s).unwrap_or_default()
}

pub struct Mpv {
    api: Api,
    h: *mut Handle,
    rc: *mut RenderCtx,
    /// since the last arm_first_frame(): mpv began the new file (START_FILE) / showed its first picture
    /// (PLAYBACK_RESTART after START_FILE). Set while reading events - any drain_events() call updates them.
    started: Cell<bool>,
    restarted: Cell<bool>,
    /// mpv showed a picture after the last seek_sent() (PLAYBACK_RESTART); true while nothing is in flight
    seek_shown: Cell<bool>,
    seek_at: Cell<Option<std::time::Instant>>,
    /// the seek in flight is an exact one / how long the last exact seek took to show its picture (ms)
    exact_pending: Cell<bool>,
    /// the newest exact-seek time: (count, ms, finished - false = cancelled by the next seek, so at least that long)
    exact_ms: Cell<(u32, u32, bool)>,
    /// the size Echo last drew mpv's picture at (render API): mpv's OSD is that size
    drawn: Cell<Option<(i32, i32)>>,
    /// the values mpv sends by itself (val())
    watch: crate::mpv_watch::Watch,
    /// reads of steady values (val), for the occasional comparison
    reads: Cell<u32>,
    /// when arm_first_frame() ran (opening(): the file is still being opened)
    armed_at: Cell<Option<std::time::Instant>>,
    /// the last file mpv couldn't open (END_FILE with reason "error"): mpv's reason text
    load_error: std::cell::RefCell<Option<String>>,
    /// the file couldn't be played (END_FILE with reason "error") - e.g. a cloud stream that broke
    failed: Cell<bool>,
    /// mpv's last error line since arm_first_frame() ("tcp: Connection to tcp://127.0.0.1:53980 failed: ...")
    last_err: std::cell::RefCell<String>,
}

const EV_START_FILE: c_int = 6;
const EV_PLAYBACK_RESTART: c_int = 21;
const EV_END_FILE: c_int = 7;
const EV_LOG_MESSAGE: c_int = 2;
const EV_PROPERTY_CHANGE: c_int = 22;
/// MPV_FORMAT_STRING: a value as text, the same text mpv_get_property_string gives
const FORMAT_STRING: c_int = 1;
/// mpv_event_property (client.h): name, format, data (char** for FORMAT_STRING; FORMAT_NONE = unavailable now)
#[repr(C)]
struct PropertyChange {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}
/// mpv_event_log_message (client.h)
#[repr(C)]
struct LogMessage {
    prefix: *const c_char,
    level: *const c_char,
    text: *const c_char,
}
/// mpv_event_end_file (client.h): reason (4 = MPV_END_FILE_REASON_ERROR), error
#[repr(C)]
struct EndFile {
    reason: c_int,
    error: c_int,
}
/// mpv_event_end_file.reason = MPV_END_FILE_REASON_ERROR
const END_REASON_ERROR: c_int = 4;

/// Linux (OpenGL texture mode): how frames are handed to Echo's renderer. Drawing NV12 (2 planes, what VA-API gives)
/// inside Slint's GL context showed black 128 px tiles at FIXED screen positions on some opens (9 Nov 2026, Nobara
/// RX 9070 XT, H.264 + AV1, vaapi AND vaapi-copy); 3-plane VA surfaces (scale_vaapi=yuv420p) came out solid blue.
/// GPU frames: the GPU's video processor makes single-plane RGB (zero-copy, same CPU as before: 38.3 vs 37.8 % of a
/// core while playing). Frames in memory (copy-back / software / editor filters): CPU format=yuv420p (always clean).
/// `copied` = the decoder hands over frames in memory. ECHO_NV12=1 = old behaviour.
pub fn base_vf(copied: bool) -> &'static str {
    if cfg!(windows) || std::env::var("ECHO_NV12").is_ok() {
        ""
    } else if copied {
        "format=yuv420p"
    } else {
        // out_range=full (7 Dec 2026): the video processor kept TV range (16-235) in the RGB it made, and mpv takes
        // RGB as full range - every clip played washed out on this path (blacks at ~13, measured on an RX 9070 XT;
        // software decoding, Windows, Discord and browsers showed them right). ⚠ Intel's VA driver not tried.
        "scale_vaapi=format=bgr0:out_range=full"
    }
}

/// 25 Dec 2026: a picture made in memory (`render_sw`) is shrunk and turned into RGB by zimg, and the zimg in our Windows mpv has quick code only
/// for processors with AVX2. The ones without it (Intel before 2013, Pentium and Celeron until 2020, AMD's FX) ran its plain code: 4.5 to 7.8 ms
/// a picture on four threads where 0.4 is usual, a Community clip took a whole core more, and on an i5-3475S 9 pictures a second were left of it.
/// ffmpeg's own way has quick code for them: 1.0 ms on one thread, the colours differ by 1 to 2 of 255. With AVX2 zimg stays the better one
/// (0.4 against 1.5 ms). Linux keeps what it has: the system's zimg still has the older quick code.
const PLAIN_SHRINK: [(&str, &str); 3] = [("sws-allow-zimg", "no"), ("sws-scaler", "bilinear"), ("sws-fast", "yes")];
fn plain_shrink(windows: bool, avx2: bool) -> bool {
    windows && !avx2
}
fn has_avx2() -> bool {
    #[cfg(target_arch = "x86_64")]
    return std::arch::is_x86_feature_detected!("avx2");
    #[cfg(not(target_arch = "x86_64"))]
    true
}

/// 9 Dec 2026: the decoder mpv picked hands over GPU frames that base_vf can't turn into RGB (only VAAPI's can): NVIDIA's
/// nvdec / cuda, vdpau, vulkan. Those reach the drawing as 2-plane NV12, which Echo's GL path draws with stripes and
/// blocks (seen on an RTX 3050 laptop, Linux Mint 22.3, 2.0.48), so the player switches to the copy-back form.
pub fn needs_copy(hw_current: &str) -> bool {
    !base_vf(false).is_empty() && !hw_current.is_empty() && hw_current != "no" && !hw_current.ends_with("-copy") && !hw_current.starts_with("vaapi")
}

/// the player's check once mpv says which decoder runs: a decoder `needs_copy` names switches the player (and, through
/// `hwdec`, the next clips and the editor) to copy-back with its in-memory filter. ECHO_HWDEC set by hand wins.
/// Returns the log line when it switched.
pub fn copy_back_if_needed(m: &Mpv, hwdec: &mut String, hw_current: &str) -> Option<String> {
    if hwdec.contains("copy") || std::env::var("ECHO_HWDEC").is_ok() || !needs_copy(hw_current) {
        return None;
    }
    *hwdec = "auto-copy-safe".into();
    m.set("hwdec", hwdec);
    m.command(&["vf", "set", &with_base_vf("", true)]);
    Some(format!("player: {hw_current} hands over frames Echo draws with stripes - decoding with copy-back"))
}

/// Appearance > Play clips without the graphics card. For a graphics driver that hands the player broken pictures (coloured noise
/// over every clip on an AMD card, 22 Dec 2026, while the files themselves were fine). Nothing turns it on by itself: noise in a
/// picture can't be told from a clip that looks like that.
pub static ON_CPU: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// what the player asks mpv for: ECHO_HWDEC set by hand, else the processor when that's switched on, else the graphics card
pub fn player_hwdec() -> std::borrow::Cow<'static, str> {
    match std::env::var("ECHO_HWDEC") {
        Ok(v) => v.into(),
        Err(_) if ON_CPU.load(std::sync::atomic::Ordering::Relaxed) => "no".into(),
        Err(_) => "auto-safe".into(),
    }
}

/// the switch was changed since the player started: the value the player goes on with, None = nothing to change.
/// `now` may also be the copy-back form a clip needed; that one stays.
fn decoder_after(now: &str, on_cpu: bool, windows: bool) -> Option<&'static str> {
    match (on_cpu, now == "no") {
        (true, false) => Some("no"),
        (false, true) => Some(if windows { "d3d11va" } else { "auto-safe" }),
        _ => None,
    }
}

/// before a clip opens: the player follows the switch without a restart
pub fn follow_switch(m: &Mpv, hwdec: &mut String) {
    if std::env::var("ECHO_HWDEC").is_ok() {
        return;
    }
    if let Some(v) = decoder_after(hwdec, ON_CPU.load(std::sync::atomic::Ordering::Relaxed), cfg!(windows)) {
        *hwdec = v.into();
        m.set("hwdec", v);
        let vf = with_base_vf("", hwdec_copies(v));
        if !vf.is_empty() {
            m.command(&["vf", "set", &vf]);
        }
    }
}

/// hwdec value -> frames come out in memory (no GPU surfaces)
pub fn hwdec_copies(hwdec: &str) -> bool {
    hwdec == "no" || hwdec.contains("copy")
}

/// `vf` with Echo's base filter appended (Linux), for "vf set"
pub fn with_base_vf(vf: &str, copied: bool) -> String {
    let base = base_vf(copied);
    match (vf.is_empty(), base.is_empty()) {
        (_, true) => vf.to_string(),
        (true, false) => base.to_string(),
        (false, false) => format!("{vf},{base}"),
    }
}

/// Windows window mode: mpv's flip-model swap chain (default) or the old blit model (ECHO_D3D_FLIP=0)
pub fn d3d_flip() -> bool {
    std::env::var("ECHO_D3D_FLIP").map(|v| v != "0").unwrap_or(true)
}

impl Mpv {
    /// `wid` = a native window to draw into (Windows window mode: Direct3D 11, frames stay on the GPU);
    /// None = draw through the OpenGL render API into Slint's texture.
    pub fn new(hwdec: &str, wid: Option<i64>) -> Result<Mpv, String> {
        let api = load_api()?;
        // SAFETY: mpv_create takes no arguments; a null handle is checked below.
        let h = unsafe { (api.create)() };
        if h.is_null() {
            return Err("mpv_create failed".into());
        }
        let m = Mpv { api, h, rc: ptr::null_mut(), started: Cell::new(false), restarted: Cell::new(false), seek_shown: Cell::new(true), seek_at: Cell::new(None), exact_pending: Cell::new(false), exact_ms: Cell::new((0, 0, false)), drawn: Cell::new(None), watch: Default::default(), reads: Cell::new(0), armed_at: Cell::new(None), load_error: Default::default(), failed: Cell::new(false), last_err: Default::default() };
        match wid {
            Some(w) => {
                m.set_option("vo", "gpu-next");
                m.set_option("gpu-api", "d3d11");
                m.set_option("wid", &w.to_string());
                // flip-model presentation (mpv's default) = new clips appear instantly. The older "blit" model
                // respected the window region (rounded corners, seek-preview hole) but opened clips with a black flash
                // + a piece of the previous clip. ECHO_D3D_FLIP=0 = blit model again.
                if !d3d_flip() {
                    m.set_option("d3d11-flip", "no");
                }
                m.set_option("background-color", "#000000");
                // keep the video output between files: prev/next swaps pictures directly (no re-init = no black), and
                // after "stop" the window holds plain black instead of the last clip
                m.set_option("force-window", "yes");
            }
            None => {
                m.set_option("vo", "libmpv");
                let vf = base_vf(hwdec_copies(hwdec));
                if !vf.is_empty() {
                    m.set_option("vf", vf);
                }
            }
        }
        for (k, v) in [
            ("hwdec", hwdec),
            ("idle", "yes"),
            ("keep-open", "yes"),
            ("terminal", "no"),
            ("input-default-bindings", "no"),
            ("input-vo-keyboard", "no"),
            ("osc", "no"),
            ("audio-client-name", "Echo"),
            ("hr-seek", "yes"),
            // no yt-dlp: mpv runs it on every web address it couldn't open (a cloud stream that failed waited
            // ~1-3 s more for it, then failed anyway)
            ("ytdl", "no"),
            // small demuxer cache: these are local files
            ("demuxer-max-bytes", "16MiB"),
            ("demuxer-max-back-bytes", "8MiB"),
        ] {
            m.set_option(k, v);
        }
        // ECHO_MPV_LOG=<file> writes mpv's own log (for debugging playback)
        if let Ok(f) = std::env::var("ECHO_MPV_LOG") {
            m.set_option("log-file", &f);
        }
        // ECHO_MPV_OPTS="key=value;key=value" sets any extra mpv option (experiments)
        if let Ok(o) = std::env::var("ECHO_MPV_OPTS") {
            for kv in o.split(';') {
                if let Some((k, v)) = kv.split_once('=') {
                    m.set_option(k.trim(), v.trim());
                }
            }
        }
        // SAFETY: m.h is the live handle from mpv_create.
        let r = unsafe { (m.api.initialize)(m.h) };
        if r < 0 {
            return Err(format!("mpv_initialize: {}", m.err(r)));
        }
        if let Some(f) = m.api.request_log {
            // "v" for libass's font choices (written to proto.log once each); only errors become last_err
            // SAFETY: the live handle and a C string that lives until the end of the statement.
            unsafe { f(m.h, cs("v").as_ptr()) };
        }
        if let Some(f) = m.api.observe {
            for k in crate::mpv_watch::WATCHED {
                // SAFETY: the live handle and a C string that lives until the end of the statement (mpv copies it).
                unsafe { f(m.h, 0, cs(k).as_ptr(), FORMAT_STRING) };
            }
        }
        Ok(m)
    }

    fn err(&self, r: c_int) -> String {
        // SAFETY: mpv_error_string returns a static C string for any error code.
        unsafe { CStr::from_ptr((self.api.error_string)(r)).to_string_lossy().into_owned() }
    }

    pub fn set_option(&self, k: &str, v: &str) {
        // SAFETY: the live handle and C strings that live until the end of the statement.
        unsafe { (self.api.set_option_string)(self.h, cs(k).as_ptr(), cs(v).as_ptr()) };
    }

    pub fn set(&self, k: &str, v: &str) {
        let t = std::time::Instant::now();
        // SAFETY: the live handle and C strings that live until the end of the statement.
        unsafe { (self.api.set_property_string)(self.h, cs(k).as_ptr(), cs(v).as_ptr()) };
        slow_call("set", k, t);
    }

    pub fn get(&self, k: &str) -> Option<String> {
        let t = std::time::Instant::now();
        // SAFETY: the live handle; a non-null answer is a C string mpv owns until mpv_free, called below.
        unsafe {
            let p = (self.api.get_property_string)(self.h, cs(k).as_ptr());
            slow_call("get", k, t);
            if p.is_null() {
                return None;
            }
            let s = CStr::from_ptr(p).to_string_lossy().into_owned();
            (self.api.free)(p as *mut c_void);
            Some(s)
        }
    }

    pub fn get_f64(&self, k: &str) -> Option<f64> {
        self.get(k).and_then(|s| s.parse().ok())
    }

    /// The value as mpv last sent it (mpv_watch.rs), without waiting for mpv; asks like get() only when mpv hasn't
    /// sent this one yet. For reads that run all the time (ticks, the frame hook): a value can be a few ms old.
    pub fn val(&self, k: &str) -> Option<String> {
        self.drain_events();
        // render API: the OSD is the size Echo draws at. mpv may not send a new osd-width when only that changes.
        if !self.rc.is_null() {
            if let Some((w, h)) = self.drawn.get() {
                match k {
                    "osd-width" => return Some(w.to_string()),
                    "osd-height" => return Some(h.to_string()),
                    _ => {}
                }
            }
        }
        let Some(v) = self.watch.get(k) else { return self.get(k) };
        // now and then (never during a seek or before the file plays, when asking would wait) a steady value is compared with mpv's own answer
        let seeking = self.watch.get("seeking").flatten().as_deref() == Some("yes");
        if crate::mpv_watch::STEADY.contains(&k) && self.seek_shown.get() && !seeking && !crate::pl_seek::any_busy() && self.restarted.get() {
            let n = self.reads.get().wrapping_add(1);
            self.reads.set(n);
            if n.is_multiple_of(crate::mpv_watch::CHECK_EVERY) {
                let real = self.get(k);
                if real != v {
                    thread_local!(static SAID: std::cell::RefCell<std::collections::HashSet<String>> = Default::default());
                    if SAID.with(|s| s.borrow_mut().insert(k.to_string())) {
                        crate::lib_net::log_line(&format!("mpv: the copy of {k} was {v:?}, mpv says {real:?} - using mpv's"));
                    }
                    self.watch.changed(k, real.clone());
                    return real;
                }
            }
        }
        v
    }

    /// What mpv sent for this one, and nothing else: no question to mpv, also when it hasn't sent any yet (then None)
    pub fn sent(&self, k: &str) -> Option<String> {
        self.watch.get(k).flatten()
    }

    pub fn val_f64(&self, k: &str) -> Option<f64> {
        self.val(k).and_then(|s| s.parse().ok())
    }

    /// the picture on screen now as RGB8 (w, h, pixels) - mpv's "screenshot-raw" (bgr0). `mode` =
    /// "video" (the frame itself, no OSD) or "window". None when libmpv can't (old version, nothing decoded yet).
    #[cfg(windows)]
    pub fn screenshot_raw(&self, mode: &str) -> Option<(u32, u32, Vec<u8>)> {
        let (run, free) = (self.api.command_ret?, self.api.free_node?);
        let args = [cs("screenshot-raw"), cs(mode), cs("bgr0")];
        let mut p: Vec<*const c_char> = args.iter().map(|a| a.as_ptr()).collect();
        p.push(ptr::null());
        let mut node = Node { u: NodeU { int64: 0 }, format: 0 };
        // SAFETY: the argument list is NUL-terminated and outlives the call; the node's map is read only within num entries and freed once with mpv_free_node_contents.
        unsafe {
            if run(self.h, p.as_ptr(), &mut node) < 0 {
                return None;
            }
            let out = (|| {
                if node.format != FMT_NODE_MAP || node.u.list.is_null() {
                    return None;
                }
                let l = &*node.u.list;
                let (mut w, mut h, mut stride, mut fmt, mut data) = (0i64, 0i64, 0i64, String::new(), None);
                for i in 0..l.num.max(0) as usize {
                    let k = CStr::from_ptr(*l.keys.add(i)).to_string_lossy();
                    let v = &*l.values.add(i);
                    match (k.as_ref(), v.format) {
                        ("w", FMT_INT64) => w = v.u.int64,
                        ("h", FMT_INT64) => h = v.u.int64,
                        ("stride", FMT_INT64) => stride = v.u.int64,
                        ("format", FMT_STRING) if !v.u.string.is_null() => fmt = CStr::from_ptr(v.u.string).to_string_lossy().into_owned(),
                        ("data", FMT_BYTE_ARRAY) if !v.u.ba.is_null() => data = Some(&*v.u.ba),
                        _ => {}
                    }
                }
                let ba = data?;
                if fmt != "bgr0" || w <= 0 || h <= 0 || stride < w * 4 || (ba.size as i64) < stride * h || ba.data.is_null() {
                    return None;
                }
                let src = std::slice::from_raw_parts(ba.data as *const u8, ba.size);
                let (w, h, stride) = (w as usize, h as usize, stride as usize);
                let mut rgb = Vec::with_capacity(w * h * 3);
                for y in 0..h {
                    for px in src[y * stride..y * stride + w * 4].chunks_exact(4) {
                        rgb.extend_from_slice(&[px[2], px[1], px[0]]);
                    }
                }
                Some((w as u32, h as u32, rgb))
            })();
            free(&mut node);
            out
        }
    }

    pub fn command(&self, args: &[&str]) {
        let c: Vec<CString> = args.iter().map(|a| cs(a)).collect();
        let mut p: Vec<*const c_char> = c.iter().map(|a| a.as_ptr()).collect();
        p.push(ptr::null());
        let t = std::time::Instant::now();
        // SAFETY: the live handle and a NUL-terminated list of C strings that outlive the call.
        unsafe { (self.api.command)(self.h, p.as_ptr()) };
        slow_call("command", args.first().copied().unwrap_or(""), t);
    }

    /// Like command(), but never waits for mpv's core (which can be busy seeking / decoding for a while): for seeks
    /// fired many times a second while dragging on the seek strip (10 Nov 2026: the sync seeks made the whole UI lag).
    pub fn command_async(&self, args: &[&str]) {
        let Some(run) = self.api.command_async else { return self.command(args) };
        let c: Vec<CString> = args.iter().map(|a| cs(a)).collect();
        let mut p: Vec<*const c_char> = c.iter().map(|a| a.as_ptr()).collect();
        p.push(ptr::null());
        // SAFETY: the live handle and a NUL-terminated list of C strings that outlive the call (mpv copies them for the async command).
        unsafe { run(self.h, 0, p.as_ptr()) };
    }

    /// Empty mpv's event queue (state is read by polling properties, except the "new file's first picture is on
    /// screen" moment below).
    pub fn drain_events(&self) {
        // SAFETY: the live handle; each event pointer is valid until the next mpv_wait_event call and is only read before it.
        unsafe {
            loop {
                let e = (self.api.wait_event)(self.h, 0.0);
                if e.is_null() || (*e).event_id == 0 {
                    break;
                }
                match (*e).event_id {
                    EV_START_FILE => {
                        self.started.set(true);
                        self.restarted.set(false);
                        self.failed.set(false);
                    }
                    EV_PLAYBACK_RESTART => {
                        if self.exact_pending.replace(false) {
                            if let Some(t) = self.seek_at.get().filter(|_| !self.seek_shown.get()) {
                                self.exact_sample(t.elapsed().as_millis().min(60_000) as u32, true);
                            }
                        }
                        self.seek_shown.set(true);
                        if self.started.get() {
                            self.restarted.set(true);
                        }
                    }
                    EV_PROPERTY_CHANGE if !(*e).data.is_null() => {
                        let pc = &*((*e).data as *const PropertyChange);
                        if !pc.name.is_null() {
                            let v = (pc.format == FORMAT_STRING && !pc.data.is_null())
                                .then(|| *(pc.data as *const *const c_char))
                                .filter(|s| !s.is_null())
                                .map(|s| CStr::from_ptr(s).to_string_lossy().into_owned());
                            self.watch.changed(&CStr::from_ptr(pc.name).to_string_lossy(), v);
                        }
                    }
                    EV_LOG_MESSAGE if !(*e).data.is_null() => {
                        let l = &*((*e).data as *const LogMessage);
                        let part = |p: *const c_char| if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().trim().to_string() };
                        let (prefix, level, text) = (part(l.prefix), part(l.level), part(l.text));
                        if level == "error" || level == "fatal" {
                            *self.last_err.borrow_mut() = format!("{prefix}: {text}");
                        } else if text.contains("fontselect") {
                            // which font file libass really draws the editor texts with, once per answer
                            thread_local!(static SEEN: std::cell::RefCell<std::collections::HashSet<String>> = Default::default());
                            if SEEN.with(|s| s.borrow_mut().insert(text.clone())) {
                                crate::lib_net::log_line(&format!("libass: {text}"));
                            }
                        }
                    }
                    // the data is mpv_event_end_file (reason, error). Error: the cloud overlay's fallback (`failed`)
                    // and the player's "can't play" message (`load_error`) both need it.
                    EV_END_FILE if !(*e).data.is_null() => {
                        let ef = &*((*e).data as *const EndFile);
                        if ef.reason == END_REASON_ERROR {
                            self.failed.set(true);
                            let why = CStr::from_ptr((self.api.error_string)(ef.error)).to_string_lossy().into_owned();
                            *self.load_error.borrow_mut() = Some(why);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// A drag seek just went out (command_async): seek_shown() is false until mpv shows its picture.
    /// `exact`: an exact seek (its time goes into exact_ms()).
    pub fn seek_sent(&self, exact: bool) {
        self.drain_events();
        // an exact seek still without its picture is cancelled by this one: it took at least this long
        if self.exact_pending.get() && !self.seek_shown.get() {
            if let Some(t) = self.seek_at.get() {
                self.exact_sample(t.elapsed().as_millis().min(60_000) as u32, false);
            }
        }
        self.exact_pending.set(exact);
        self.seek_shown.set(false);
        self.seek_at.set(Some(std::time::Instant::now()));
    }

    /// mpv has shown the picture of the last seek_sent() seek. Reads only mpv's event queue, never its core.
    fn exact_sample(&self, ms: u32, finished: bool) {
        let n = self.exact_ms.get().0.wrapping_add(1);
        self.exact_ms.set((n, ms, finished));
    }

    /// the newest exact-seek time on this PC: (count, ms until mpv showed its picture, finished); count 0 = none yet
    pub fn exact_ms(&self) -> (u32, u32, bool) {
        self.exact_ms.get()
    }

    /// a seek that doesn't go through seek_sent() replaces the one in flight (letting go of the play head): its time
    /// would be counted from the wrong seek
    pub fn seek_cancelled(&self) {
        self.exact_pending.set(false);
    }

    /// After 2 s it counts as shown anyway (a seek mpv never answers mustn't keep the readers away for ever).
    pub fn seek_shown(&self) -> bool {
        self.drain_events();
        self.seek_shown.get() || self.seek_at.get().is_some_and(|t| t.elapsed() > std::time::Duration::from_secs(2))
    }

    /// the file just loaded couldn't be opened (damaged, still being written, not a video) - once
    pub fn take_load_error(&self) -> Option<String> {
        self.drain_events();
        self.load_error.borrow_mut().take()
    }

    /// Call right BEFORE loadfile: forget old events, then wait for this file's own START_FILE + PLAYBACK_RESTART.
    /// (Properties like vo-configured / estimated-frame-number still describe the PREVIOUS clip for a moment after
    /// loadfile - checking them showed the video window too early: black flash + a piece of the old clip.)
    pub fn arm_first_frame(&self) {
        self.drain_events();
        *self.load_error.borrow_mut() = None;
        self.last_err.borrow_mut().clear();
        self.started.set(false);
        self.restarted.set(false);
        self.failed.set(false);
        self.armed_at.set(Some(std::time::Instant::now()));
    }

    /// The file loaded after arm_first_frame() is still being opened (no PLAYBACK_RESTART yet, at most 3 s). Reading a
    /// property now waits for mpv's core, busy opening the file and starting the decoder: 7 Dec 2026, the player's
    /// 250 ms reads held the window 120-320 ms each time Home loaded its clip (the Settings -> Home hitch).
    pub fn opening(&self) -> bool {
        self.drain_events();
        !self.restarted.get() && !self.failed.get() && self.armed_at.get().is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(3))
    }

    /// mpv's last error line since the file was loaded (empty = none), for the log
    pub fn last_error(&self) -> String {
        self.last_err.borrow().clone()
    }

    /// the file mpv was opening / playing ended with an error (read and forget)
    pub fn take_failed(&self) -> bool {
        self.failed.replace(false)
    }

    /// the file loaded after arm_first_frame() has started playing (PLAYBACK_RESTART seen),
    /// without reading events itself (main.rs's tick reads them)
    pub fn has_played(&self) -> bool {
        self.restarted.get()
    }

    /// The file loaded after arm_first_frame() has its first picture on screen.
    pub fn first_frame_shown(&self) -> bool {
        self.drain_events();
        self.restarted.get()
    }

    /// Must be called with Slint's OpenGL context current. `params` are the extra render params (display handles).
    pub fn create_render_context(
        &mut self,
        gpa: extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
        gpa_ctx: *mut c_void,
        mut extra: Vec<RenderParam>,
        on_update: extern "C" fn(*mut c_void),
        update_ctx: *mut c_void,
    ) -> Result<(), String> {
        let api_type = cs("opengl");
        let mut init = OpenGlInitParams { get_proc_address: gpa, get_proc_address_ctx: gpa_ctx, extra_exts: ptr::null() };
        let mut params = vec![
            RenderParam { kind: P_API_TYPE, data: api_type.as_ptr() as *mut c_void },
            RenderParam { kind: P_OPENGL_INIT_PARAMS, data: &mut init as *mut _ as *mut c_void },
        ];
        params.append(&mut extra);
        params.push(RenderParam { kind: P_INVALID, data: ptr::null_mut() });
        let mut rc = ptr::null_mut();
        // SAFETY: the live handle and a parameter list ended by P_INVALID that outlives the call.
        let r = unsafe { (self.api.rc_create)(&mut rc, self.h, params.as_mut_ptr()) };
        if r < 0 {
            return Err(format!("mpv_render_context_create: {}", self.err(r)));
        }
        self.rc = rc;
        // SAFETY: rc was just created; the callback and its context outlive the render context (freed in free_render_context).
        unsafe { (self.api.rc_set_update_callback)(rc, Some(on_update), update_ctx) };
        Ok(())
    }

    /// Software renderer (last fallback: no GPU drawing at all - VMs, remote desktop, broken drivers):
    /// mpv converts + scales each frame on the CPU into memory we hand it.
    pub fn create_sw_render_context(&mut self, on_update: extern "C" fn(*mut c_void), update_ctx: *mut c_void) -> Result<(), String> {
        if plain_shrink(cfg!(windows), has_avx2()) && !crate::crashmark::off("plain_shrink") {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| crate::lib_net::log_line("mpv: this processor has no AVX2, pictures in memory are made the way that is quick here"));
            for (k, v) in PLAIN_SHRINK {
                self.set(k, v);
            }
        }
        let api_type = cs("sw");
        let mut params = [
            RenderParam { kind: P_API_TYPE, data: api_type.as_ptr() as *mut c_void },
            RenderParam { kind: P_INVALID, data: ptr::null_mut() },
        ];
        let mut rc = ptr::null_mut();
        // SAFETY: the live handle and a parameter list ended by P_INVALID that outlives the call.
        let r = unsafe { (self.api.rc_create)(&mut rc, self.h, params.as_mut_ptr()) };
        if r < 0 {
            return Err(format!("mpv software renderer: {}", self.err(r)));
        }
        self.rc = rc;
        // SAFETY: rc was just created; the callback and its context outlive the render context (freed in free_render_context).
        unsafe { (self.api.rc_set_update_callback)(rc, Some(on_update), update_ctx) };
        Ok(())
    }

    /// draw the current frame as RGB0 (4 bytes per pixel) into `buf` (w*h*4 bytes, `stride` bytes per line)
    pub fn render_sw(&self, w: i32, h: i32, stride: usize, buf: &mut [u8]) -> bool {
        if self.rc.is_null() || buf.len() < stride * h as usize {
            return false;
        }
        self.drawn.set(Some((w, h)));
        let mut size: [c_int; 2] = [w, h];
        let fmt = cs("rgb0");
        let mut stride = stride;
        // 24 Dec 2026: mpv held this thread until the picture's moment had come (8 ms of a 120 FPS clip, 1 without): the window shows it when it can anyway
        let mut block: c_int = 0;
        let mut params = [
            RenderParam { kind: P_BLOCK_FOR_TARGET_TIME, data: &mut block as *mut c_int as *mut c_void },
            RenderParam { kind: P_SW_SIZE, data: size.as_mut_ptr() as *mut c_void },
            RenderParam { kind: P_SW_FORMAT, data: fmt.as_ptr() as *mut c_void },
            RenderParam { kind: P_SW_STRIDE, data: &mut stride as *mut usize as *mut c_void },
            RenderParam { kind: P_SW_POINTER, data: buf.as_mut_ptr() as *mut c_void },
            RenderParam { kind: P_INVALID, data: ptr::null_mut() },
        ];
        // SAFETY: rc is non-null (checked above) and buf holds stride * h bytes (checked above).
        unsafe { (self.api.rc_render)(self.rc, params.as_mut_ptr()) >= 0 }
    }

    /// take the new picture without drawing it: mpv goes on in time, and the next `render_sw` draws the newest one
    pub fn skip_sw(&self) {
        if self.rc.is_null() {
            return;
        }
        let (mut skip, mut block): (c_int, c_int) = (1, 0);
        let mut params = [
            RenderParam { kind: P_SKIP_RENDERING, data: &mut skip as *mut c_int as *mut c_void },
            RenderParam { kind: P_BLOCK_FOR_TARGET_TIME, data: &mut block as *mut c_int as *mut c_void },
            RenderParam { kind: P_INVALID, data: ptr::null_mut() },
        ];
        // SAFETY: rc is non-null (checked above); both values live until the call is over.
        unsafe { (self.api.rc_render)(self.rc, params.as_mut_ptr()) };
    }

    /// true = mpv draws into an OpenGL texture (texture mode): dropping it needs the window's GL context current
    pub fn has_render_context(&self) -> bool {
        !self.rc.is_null()
    }

    pub fn update(&self) -> u64 {
        if self.rc.is_null() {
            return 0;
        }
        // SAFETY: rc is non-null (checked above).
        unsafe { (self.api.rc_update)(self.rc) }
    }

    pub fn render(&self, fbo: i32, w: i32, h: i32, flip: bool) {
        if self.rc.is_null() {
            return;
        }
        self.drawn.set(Some((w, h)));
        let mut f = OpenGlFbo { fbo, w, h, internal_format: 0 };
        let mut flip_y: c_int = flip as c_int;
        // never let mpv sleep on Slint's UI thread waiting for the frame's display time
        let mut block: c_int = 0;
        let mut params = [
            RenderParam { kind: P_OPENGL_FBO, data: &mut f as *mut _ as *mut c_void },
            RenderParam { kind: P_FLIP_Y, data: &mut flip_y as *mut _ as *mut c_void },
            RenderParam { kind: P_BLOCK_FOR_TARGET_TIME, data: &mut block as *mut _ as *mut c_void },
            RenderParam { kind: P_INVALID, data: ptr::null_mut() },
        ];
        let t = std::time::Instant::now();
        // SAFETY: rc is non-null (checked above); the parameter list outlives the call.
        unsafe { (self.api.rc_render)(self.rc, params.as_mut_ptr()) };
        slow_call("render", "", t);
    }

    pub fn report_swap(&self) {
        if !self.rc.is_null() {
            // SAFETY: rc is non-null (checked above).
            unsafe { (self.api.rc_report_swap)(self.rc) };
        }
    }

    /// Free the render context (needs the GL context current).
    pub fn free_render_context(&mut self) {
        if !self.rc.is_null() {
            // SAFETY: rc is non-null and is set to null right after, so it is freed once.
            unsafe { (self.api.rc_free)(self.rc) };
            self.rc = ptr::null_mut();
        }
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        self.free_render_context();
        // SAFETY: the render context is freed first; the handle is destroyed once, here.
        unsafe { (self.api.terminate_destroy)(self.h) };
    }
}

thread_local! {
    static SLOW_LINES: Cell<u32> = const { Cell::new(0) };
}

/// A call into mpv that took 40 ms or more goes in the log, at most 40 lines a run (7 Dec 2026: the cloud loading bar
/// ran at 5-10 fps with no stall over 150 ms logged - every get / set / command waits for mpv's core, and render for
/// its video side; this says which one holds the window, e.g. "mpv: get duration took 95 ms").
fn slow_call(what: &str, k: &str, t: std::time::Instant) {
    let ms = t.elapsed().as_millis();
    if ms < 40 || SLOW_LINES.with(|n| n.get()) >= 40 {
        return;
    }
    SLOW_LINES.with(|n| n.set(n.get() + 1));
    crate::lib_net::log_line(&format!("mpv: {what} {k} took {ms} ms"));
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::{decoder_after, needs_copy};

    /// the third field mpv 0.34 reads: without it the AppImage's player crashed (mpvprobe.rs)
    #[test]
    fn the_opengl_parameters_have_mpv_034s_third_field() {
        assert_eq!(std::mem::offset_of!(super::OpenGlInitParams, extra_exts), 2 * std::mem::size_of::<usize>());
    }

    #[test]
    fn only_a_windows_pc_without_avx2_makes_pictures_the_plain_way() {
        assert!(super::plain_shrink(true, false));
        assert!(!super::plain_shrink(true, true), "zimg is the quicker one there");
        assert!(!super::plain_shrink(false, false), "the system's zimg has the older quick code");
    }

    /// cargo test the_plain_way_is_one_mpv_knows -- --ignored   (needs mpv)
    #[test]
    #[ignore]
    fn the_plain_way_is_one_mpv_knows() {
        let Ok(m) = super::Mpv::new("no", None) else { panic!("mpv didn't start") };
        for (k, v) in super::PLAIN_SHRINK {
            m.set(k, v);
            assert_eq!(m.get(k).as_deref(), Some(v), "{k}");
        }
    }

    #[test]
    fn the_player_follows_the_processor_switch() {
        // nobody touched it: every decoder stays as it is, the copy-back one too
        for now in ["auto-safe", "auto-copy-safe", "d3d11va"] {
            assert_eq!((decoder_after(now, false, true), decoder_after(now, true, true)), (None, Some("no")));
        }
        // on already, and back again
        assert_eq!(decoder_after("no", true, false), None);
        assert_eq!((decoder_after("no", false, false), decoder_after("no", false, true)), (Some("auto-safe"), Some("d3d11va")));
    }

    #[test]
    fn only_non_vaapi_gpu_frames_switch_to_copy_back() {
        // NVIDIA's decoders (and other GPU-frame decoders) skip the VAAPI filter: copy-back
        for hw in ["nvdec", "cuda", "vdpau", "vulkan"] {
            assert!(needs_copy(hw), "{hw}");
        }
        // VAAPI frames get the GPU's RGB filter; frames in memory and software decoding are already clean
        for hw in ["vaapi", "vaapi-copy", "nvdec-copy", "auto-copy", "no", ""] {
            assert!(!needs_copy(hw), "{hw}");
        }
    }
}

#[cfg(test)]
mod hint_tests {
    #[test]
    fn immutable_systems_are_sent_to_the_flatpak() {
        let h = super::linux_hint(true, "or use Echo's Flatpak");
        assert!(h.contains("Flatpak") && !h.contains("sudo"), "no package they can't install");
    }

    #[test]
    fn an_old_vulkan_is_noticed() {
        assert_eq!(super::vulkan_misses(|_| true), None, "the PC's own is used");
        assert_eq!(super::vulkan_misses(|f| !f.ends_with('2')), Some("vkGetPhysicalDeviceProperties2"), "from before Vulkan 1.1");
        assert!(super::vulkan_misses(|_| false).is_some());
    }

    #[test]
    fn the_player_names_this_systems_own_command() {
        for (cmd, old) in [("sudo pacman -S mpv", false), ("sudo dnf install mpv-libs", false), ("sudo apt install libmpv2", true)] {
            let h = super::linux_hint(false, cmd);
            assert!(h.contains(cmd) && h.contains("libmpv1") == old, "{h}");
        }
        assert!(super::linux_hint(false, "with your package manager").contains("from your package manager"));
    }

    #[test]
    fn the_report_names_the_library_that_is_missing() {
        let gone = |n: &str| format!("{n}: {n}: cannot open shared object file: No such file or directory");
        let text = |t: &[String]| format!("libmpv not found{} ({})", super::linux_hint(false, "sudo apt install libmpv2"), t.join("; "));
        // the AppImage on a small Debian: its own file is there and needs one the system lacks
        let tried = [gone("libmpv.so.2"), "/tmp/.mount_EchoAb12/usr/lib/libmpv.so.1: libva-wayland.so.2: cannot open shared object file: No such file or directory".to_string(), gone("libmpv.so")];
        assert_eq!(super::load_report(&text(&tried), &tried), ["libmpv not found",
            "libmpv.so.1 is there: libva-wayland.so.2: cannot open shared object file: No such file or directory",
            "libmpv.so.2: cannot open shared object file: No such file or directory", "libmpv.so: cannot open shared object file: No such file or directory"]);
        // the .tar.gz has none
        let tried = [gone("libmpv.so.2"), gone("libmpv.so.1")];
        let r = super::load_report(&text(&tried), &tried);
        assert!(r.len() == 3 && !r.iter().any(|l| l.contains("is there")), "{r:?}");
        // one that crashes
        let tried = [gone("libmpv.so.2"), "/tmp/.mount_EchoAb12/usr/lib/libmpv.so.1: crashes with this graphics driver".to_string()];
        let r = super::load_report("the video player library inside Echo doesn't work with this graphics driver - install mpv (...)", &tried);
        assert_eq!(r[..2], ["the video player library inside Echo doesn't work with this graphics driver", "libmpv.so.1 is there: crashes with this graphics driver"]);
    }
}
