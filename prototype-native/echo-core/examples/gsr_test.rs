//! Linux: the real recorder against a gpu-screen-recorder that fails (gsrwatch.rs). Run it with HOME, XDG_CACHE_HOME,
//! TMPDIR and APPDATA in a test folder, and a stand-in `gpu-screen-recorder` + `pkill` first in PATH, so it never
//! touches the Echo that is running: `gsr_test <seconds> [kill]` ("kill" ends gpu-screen-recorder halfway).
fn main() {
    use echo_core::{gsrwatch, recorder::Recorder, settings::Settings};
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(8);
    let cfg = Settings { mic: false, app_tracks: false, ..Default::default() };
    let r = Recorder::new(cfg);
    let wait = |s: u64| std::thread::sleep(std::time::Duration::from_secs(s));
    let start = || {
        let t = std::time::Instant::now();
        let e = r.start();
        println!("start: {e:?} after {:.1} s, mode '{}', recording {}", t.elapsed().as_secs_f64(), r.mode.lock().unwrap(), r.is_recording());
    };
    start();
    wait(secs);
    println!("save: {:?}", r.save(Some(5)));
    if std::env::args().nth(2).as_deref() == Some("kill") {
        let _ = std::process::Command::new("sh").args(["-c", "kill -KILL $(cat $TMPDIR/gsr.pid)"]).status();
        wait(1);
        println!("gsrwatch: {:?}, ffmpeg still runs: {}", gsrwatch::end(), r.is_recording());
        println!("picture_ended: {:?}, recording {}, asked again: {:?}", r.picture_ended(), r.is_recording(), r.picture_ended());
        start();
        wait(secs);
        println!("save: {:?}", r.save(Some(5)));
    }
    r.stop();
    wait(1);
    println!("stopped by Echo: gsrwatch {:?}", gsrwatch::end());
}
