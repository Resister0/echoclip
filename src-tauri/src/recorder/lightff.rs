//! The recorder's ffmpeg on Linux with less memory it doesn't use. It runs the whole session, and most of what it held was
//! kept for nothing: glibc gives every thread its own memory pool and keeps freed blocks in it, and ffmpeg starts one filter
//! thread per processor core. Measured on 23 Dec 2026 (ffmpeg 8.1.3, 16 threads, 7 sound tracks): 23.5 -> 18.9 MB with the mic filter,
//! 21.6 -> 16.9 without, and 34 -> 25 after ffmpeg had been held up for 6 s. The same processor time, and the
//! pieces come out the same to the last bit. The 7 tracks themselves take about 2 MB, the mic filter another 2.
//!
//! Only where ffmpeg copies the picture (gpu-screen-recorder made it): an encoder inside ffmpeg wants its threads and pools.
//! A system without glibc doesn't know these settings and goes on as before. Not measured on Windows, so nothing changes there.

use std::process::Command;

/// one memory pool for all threads, and what is freed goes back to the system instead of staying in it
const POOLS: [(&str, &str); 4] =
    [("MALLOC_ARENA_MAX", "1"), ("MALLOC_TRIM_THRESHOLD_", "131072"), ("MALLOC_MMAP_THRESHOLD_", "65536"), ("MALLOC_TOP_PAD_", "0")];
/// the sound's filters take about 2 % of one core: one thread is plenty, also to catch up after ffmpeg was held up
const ONE_THREAD: [&str; 4] = ["-filter_threads", "1", "-filter_complex_threads", "1"];

/// does ffmpeg pass the picture on as it is?
fn copies(video: &[String]) -> bool {
    video.windows(2).any(|w| (w[0] == "-c:v" || w[0] == "-c") && w[1] == "copy")
}

/// Before the other arguments: these count for the whole command
pub(super) fn apply(cmd: &mut Command, video: &[String]) {
    if cfg!(target_os = "linux") && copies(video) {
        cmd.envs(POOLS).args(ONE_THREAD);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    fn video(codec: &str) -> Vec<String> {
        ["-i", "v.fifo", "-map", "1:v", "-c:v", codec].map(String::from).to_vec()
    }

    #[test]
    fn only_where_the_picture_is_copied() {
        let set = |codec: &str| {
            let mut c = Command::new("ffmpeg");
            apply(&mut c, &video(codec));
            (c.get_envs().count(), c.get_args().count())
        };
        assert_eq!(set("copy"), (4, 4));
        assert_eq!(set("libx264"), (0, 0)); // the encoder keeps its threads
    }

    /// 14 channels into 7 tracks, the mix built from two of them, like the recorder does it
    #[test]
    fn the_sound_stays_the_same_to_the_last_bit() {
        let run = |light: bool| {
            let mut c = crate::recorder::sys_cmd("ffmpeg");
            if light {
                apply(&mut c, &video("copy"));
            }
            let src = (0..14).map(|i| format!("0.3*sin({}*t)+0.1*random({i})", 300 + 170 * i)).collect::<Vec<_>>().join("|");
            let mut fc = format!("aevalsrc=exprs='{src}':s=48000:d=3,aformat=s16,asplit=7{}", (0..7).map(|t| format!("[s{t}]")).collect::<String>());
            for t in 0..7 {
                fc += &format!(";[s{t}]pan=stereo|c0=c{}|c1=c{}[{}]", 2 * t, 2 * t + 1, ["dm", "a1", "m1", "a3", "a4", "a5", "a6"][t]);
            }
            fc += ";[m1]afftdn=nf=-25,asplit[a2][mm];[dm][mm]amix=inputs=2:normalize=0:duration=longest[a0]";
            c.args(["-hide_banner", "-nostdin", "-loglevel", "error", "-filter_complex", &fc]);
            for t in 0..7 {
                c.args(["-map", &format!("[a{t}]")]);
            }
            c.args(["-c:a", "s302m", "-strict", "-2", "-f", "streamhash", "-hash", "md5", "-"]).output()
        };
        let (Ok(before), Ok(light)) = (run(false), run(true)) else { return }; // no ffmpeg on this PC
        let tracks = String::from_utf8_lossy(&light.stdout).lines().count();
        assert!(light.status.success() && tracks == 7, "{tracks} tracks: {}", String::from_utf8_lossy(&light.stderr));
        assert_eq!(before.stdout, light.stdout);
    }
}
