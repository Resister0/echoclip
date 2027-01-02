//! echo-core: Echo's REAL backend for the native app (9 Nov).
//! The modules below are Echo's own files from src-tauri/src, compiled UNCHANGED via #[path]: one source of truth,
//! so every recorder / settings / hotkey / cloud fix made for Echo is in the native app too. None of them use Tauri.
//! When the Tauri app is retired, move these files here and drop the #[path] lines.
#![allow(unused_imports, unused_variables, unused_mut)]

#[macro_use]
#[path = "../../../src-tauri/src/say.rs"]
mod say; // eprintln! that can't crash; first, so every file below gets it
#[path = "../../../src-tauri/src/net.rs"]
pub mod net;
#[path = "../../../src-tauri/src/recorder.rs"]
pub mod recorder;
#[path = "../../../src-tauri/src/childtie.rs"]
pub mod childtie; // helper processes end with Echo (10 Nov 2026)
#[path = "../../../src-tauri/src/settings.rs"]
pub mod settings;
#[path = "../../../src-tauri/src/safesave.rs"]
pub mod safesave; // settings.json: flushed, last good copy kept (16 Dec 2026)
#[path = "../../../src-tauri/src/pad.rs"]
pub mod pad;
#[path = "../../../src-tauri/src/darkcap.rs"]
pub mod darkcap; // dark-scene quality cap, used by gpucap (Windows); tests run everywhere
#[path = "../../../src-tauri/src/outsize.rs"]
pub mod outsize; // the recording size on Windows (encoder limits), used by gpucap; tests run everywhere
#[path = "../../../src-tauri/src/turnedscreen.rs"]
pub mod turnedscreen; // a portrait monitor's picture is put upright, used by gpucap and ffmpeg's ways (Windows); tests run everywhere
#[path = "../../../src-tauri/src/gpucolour.rs"]
pub mod gpucolour; // colours mixed by Echo where the graphics driver does it roughly, used by gpucap (Windows); tests run everywhere
#[path = "../../../src-tauri/src/hdrshot.rs"]
pub mod hdrshot; // screenshots on an HDR monitor take the recorder's converted frame (gpucap, Windows); tests run everywhere
#[path = "../../../src-tauri/src/framecount.rs"]
pub mod framecount; // where frames go missing on Windows (screen vs encoder), used by gpucap; tests run everywhere
#[path = "../../../src-tauri/src/encgpu.rs"]
pub mod encgpu; // Settings > Quality > Recording GPU
#[path = "../../../src-tauri/src/gpuprio.rs"]
pub mod gpuprio; // Echo's graphics work ahead of a game that keeps the card full
#[path = "../../../src-tauri/src/encsteps.rs"]
pub mod encsteps; // how long each step of the Windows encoder loop takes, for the per-minute log line; tests run everywhere
#[path = "../../../src-tauri/src/enclight.rs"]
pub mod enclight; // NVIDIA's encoder at a lighter setting (Beta and Dev channels); tests run everywhere
#[path = "../../../src-tauri/src/encshut.rs"]
pub mod encshut; // ends the Windows encoder in the order Media Foundation asks for; tests run everywhere
#[path = "../../../src-tauri/src/encwatch.rs"]
pub mod encwatch; // what the Windows encoder did when no picture came out in its first 5 s
#[path = "../../../src-tauri/src/encqueue.rs"]
pub mod encqueue; // the Windows encoder works on several frames at once when one at a time can't keep up
#[path = "../../../src-tauri/src/framepipe.rs"]
pub mod framepipe; // each Windows frame goes to ffmpeg with the time its picture was taken (IVF); tests run everywhere
#[path = "../../../src-tauri/src/picqueue.rs"]
pub mod picqueue; // Windows: finished pictures wait in memory while ffmpeg stalls; tests run everywhere
#[path = "../../../src-tauri/src/hiccups.rs"]
pub mod hiccups; // rare recording problems: the first one logged, the rest counted, one line per 10 min, 20 lines an hour at most
#[path = "../../../src-tauri/src/longpause.rs"]
pub mod longpause; // Windows: the picture stood still for half a second or more, one line with what was going on; tests run everywhere
#[path = "../../../src-tauri/src/framesteps.rs"]
pub mod framesteps; // how evenly a clip's frames come, for the log after save / copy and in Send log
#[path = "../../../src-tauri/src/oldpic.rs"]
pub mod oldpic; // leaves out a screen picture older than the one before (gpucap); tests run everywhere
#[path = "../../../src-tauri/src/hdrwatch.rs"]
pub mod hdrwatch; // when to ask Windows whether HDR was switched while it records (gpucap); tests run everywhere
#[path = "../../../src-tauri/src/hotmatch.rs"]
pub mod hotmatch; // which hotkeys a press runs, and presses Windows' hook never got; tests run everywhere
#[path = "../../../src-tauri/src/pttwatch.rs"]
pub mod pttwatch; // push-to-talk whose key-up Windows kept (hotkey.rs); tests run everywhere
#[path = "../../../src-tauri/src/vsynclock.rs"]
pub mod vsynclock; // keeps the Windows screen capture between the monitor's refreshes (gpucap); tests run everywhere
#[path = "../../../src-tauri/src/failtext.rs"]
pub mod failtext; // why an encoder try failed, for the admin page
#[path = "../../../src-tauri/src/diskcheck.rs"]
pub mod diskcheck; // room for the replay buffer and the next clip
#[path = "../../../src-tauri/src/bufplace.rs"]
pub mod bufplace; // the replay buffer on a drive the person picked
#[path = "../../../src-tauri/src/logprivacy.rs"]
pub mod logprivacy; // Send log leaves out the home folder and the account name in paths
#[path = "../../../src-tauri/src/storagecap.rs"]
pub mod storagecap; // which clips make room under the Storage limit (never favourites) and the report for the app
#[path = "../../../src-tauri/src/loudness.rs"]
pub mod loudness; // how loud the mic is (the "When you shout" auto-clip)
#[path = "../../../src-tauri/src/voicecmd/mod.rs"]
pub mod voicecmd; // "Echo Clip It": saying "Echo clip it" in the mic saves a clip (18 Dec 2026)
#[path = "../../../src-tauri/src/discordpipe.rs"]
pub mod discordpipe; // the way to the local Discord app; tests run everywhere
#[path = "../../../src-tauri/src/popupmark.rs"]
pub mod popupmark; // the popup stays out of recordings, and is it so? (Windows); tests run everywhere
#[path = "../../../src-tauri/src/notifystate.rs"]
pub mod notifystate; // may the "Clip saved" popup show (not over exclusive fullscreen games)
#[cfg(target_os = "linux")]
#[path = "../../../src-tauri/src/keyring_linux.rs"]
pub mod keyring_linux;
#[cfg(target_os = "linux")]
#[path = "../../../src-tauri/src/linuxutil.rs"]
pub mod linuxutil;
#[cfg(target_os = "linux")]
#[path = "../../../src-tauri/src/screenshare.rs"]
pub mod screenshare; // can this desktop hand the Flatpak the screen (Cinnamon, MATE and Xfce can't)
#[path = "../../../src-tauri/src/linuxmon.rs"]
pub mod linuxmon; // which monitor gpu-screen-recorder records, and the Settings list on Linux; tests run everywhere
#[cfg(target_os = "linux")]
#[path = "../../../src-tauri/src/gsrask.rs"]
pub mod gsrask; // questions to gpu-screen-recorder with a time limit, and the X11 grab when it hangs
#[path = "../../../src-tauri/src/gsrwatch.rs"]
pub mod gsrwatch; // Linux: is gpu-screen-recorder still recording, and why not; tests run everywhere
#[path = "../../../src-tauri/src/gsrqp.rs"]
pub mod gsrqp; // Linux, AMD: how hard the encoder may crush a dark picture; tests run everywhere
#[path = "../../../src-tauri/src/grabload.rs"]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub mod grabload; // Linux, the Flatpak on X11: how the grab keeps up and who has the processor, for the log; tests run everywhere
#[path = "../../../src-tauri/src/grablp.rs"]
pub mod grablp; // Linux, the Flatpak on X11: Intel chips that only have the low-power encoder; tests run everywhere
#[path = "../../../src-tauri/src/playinfo.rs"]
pub mod playinfo; // the Discord status: FiveM's server, Counter-Strike 2's mode; tests run everywhere
#[path = "../../../src-tauri/src/pace.rs"]
pub mod pace; // Windows capture loop: frames it fell behind are left out, not sent in a burst; tests run everywhere
#[cfg(target_os = "linux")]
#[path = "../../../src-tauri/src/trash_linux.rs"]
pub mod trash_linux; // the Trash (gio, the Trash portal, the freedesktop spec), never a permanent delete
#[cfg(target_os = "linux")]
#[path = "../../../src-tauri/src/mpvprobe.rs"]
pub mod mpvprobe; // AppImage: is the bundled libmpv safe here (a helper process tries it once per version)
#[cfg(target_os = "linux")]
#[path = "../../../src-tauri/src/gameicon_linux.rs"]
pub mod gameicon_linux;
#[path = "../../../src-tauri/src/recyclebin.rs"]
pub mod recyclebin; // Windows: would the Recycle Bin keep a file or delete it for good; tests run everywhere
#[path = "../../../src-tauri/src/killfeed.rs"]
pub mod killfeed; // Valorant: your own kills in the kill list of the recorded picture; tests run everywhere
#[path = "../../../src-tauri/src/cornerprobe.rs"]
pub mod cornerprobe; // copies that corner off the graphics card for it (Windows); tests run everywhere
#[path = "../../../src-tauri/src/capretry.rs"]
pub mod capretry; // Windows: the screen capture is refused, when to look for the monitor anew; tests run everywhere
#[path = "../../../src-tauri/src/lockstart.rs"]
pub mod lockstart; // Windows: a start behind the lock screen; tests run everywhere
#[path = "../../../src-tauri/src/otherchip.rs"]
pub mod otherchip; // Windows: a graphics chip without a video part, the other one takes over (gpucap); tests run everywhere
#[cfg(windows)]
#[path = "../../../src-tauri/src/gpucap.rs"]
pub mod gpucap;
#[cfg(windows)]
#[path = "../../../src-tauri/src/gpuinfo.rs"]
pub mod gpuinfo;
#[cfg(windows)]
#[path = "../../../src-tauri/src/winutil.rs"]
pub mod winutil;
#[path = "../../../src-tauri/src/keytrail.rs"]
pub mod keytrail; // keys on clips: which of a few keys were down while a game was in front
#[path = "../../../src-tauri/src/hotkey_names.rs"]
pub mod hotkey_names; // every key name the capture can save (both readers know them)
#[cfg(windows)]
#[path = "../../../src-tauri/src/hotkey.rs"]
pub mod hotkey;
#[cfg(target_os = "linux")]
#[path = "../../../src-tauri/src/hotkey_linux.rs"]
pub mod hotkey;
