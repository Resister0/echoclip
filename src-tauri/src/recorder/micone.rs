//! A microphone with one channel goes through the noise filter once. Clips keep it on both sides, so the filter cleaned the same sound twice, the
//! whole time Echo records (24 Dec 2026). Measured on 5 minutes of sound: 2.8 s of processor time before, 1.6 s now, and the same samples come out.
//! Only when the device itself has one channel. The average of two sides isn't used: it made a headset's microphone 5 dB quieter (9 Nov 2026).

use std::sync::atomic::{AtomicBool, Ordering};

/// the server's switch (off:mic_one)
pub static OFF: AtomicBool = AtomicBool::new(false);
/// the recorder that runs filters one side
static ONE: AtomicBool = AtomicBool::new(false);

/// How many channels the picked microphone has right now ("" = the default). None = can't say
fn channels(chosen: &str) -> Option<u16> {
    #[cfg(target_os = "linux")]
    {
        let d = super::linuxdev::mic_now(chosen)?;
        let ask = |what: &[&str]| super::sys_cmd("pactl").env("LC_ALL", "C").args(what).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null())
            .output().ok().map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
        let name = if d.starts_with('@') { ask(&["get-default-source"])?.trim().to_string() } else { d };
        return listed(&ask(&["list", "sources", "short"])?, &name);
    }
    #[allow(unreachable_code)]
    {
        use cpal::traits::{DeviceTrait, HostTrait};
        let host = cpal::default_host();
        let picked = (!chosen.is_empty()).then(|| host.input_devices().ok()?.find(|d| d.name().is_ok_and(|n| n == chosen))).flatten();
        Some(picked.or_else(|| host.default_input_device())?.default_input_config().ok()?.channels())
    }
}

/// "77\talsa_input.usb-X\tPipeWire\ts16le 1ch 48000Hz\tRUNNING"
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn listed(list: &str, name: &str) -> Option<u16> {
    let l = list.lines().find(|l| l.split('\t').nth(1) == Some(name))?;
    l.split('\t').nth(3)?.split_whitespace().find_map(|w| w.strip_suffix("ch")?.parse().ok())
}

/// The noise filter `f` for a recorder with `ch` channels, asked at each start. None = it's switched off: then both sides stay as they come
pub(super) fn filter(f: Option<String>, chosen: &str, ch: u16) -> Option<String> {
    let one = f.is_some() && ch == 2 && !OFF.load(Ordering::Relaxed) && channels(chosen) == Some(1);
    ONE.store(one, Ordering::Relaxed);
    f.map(|f| with_guard(&f, one, ch))
}

/// The noise filter can output NaN (ffmpeg 8/9 arnndn: on silence and at the end; tested).
/// One NaN stops that track's AAC encoder for good -> mix + mic tracks empty/dead, clips can't save.
/// aeval turns NaN/Inf into 0 (cheap: 4 s of audio in 0.13 s).
fn with_guard(f: &str, one: bool, ch: u16) -> String {
    let e = (0..if one || ch == 1 { 1 } else { 2 }).map(|i| format!("if(isnan(val({i}))+isinf(val({i})),0,val({i}))")).collect::<Vec<_>>().join("|");
    let f = format!("{f},aeval=exprs='{e}'");
    if one { format!("pan=mono|c0=c0,{f},pan=stereo|c0=c0|c1=c0") } else { f }
}

/// Another microphone can come in while the recorder runs (reopen.rs, linuxdev.rs), and one with two sides may have its voice on the right only:
/// the filter would hear nothing. So the louder side goes on both. A microphone with one channel has the same on each and stays as it is.
#[derive(Default)]
pub(super) struct Fold {
    /// how loud each side was over the last second
    left: f32,
    right: f32,
    /// 0 = the left side, 1 = the right one, in between for 20 ms
    at: f32,
    to: f32,
}

impl Fold {
    /// `m` = pairs of samples
    pub(super) fn run(&mut self, m: &mut [f32], rate: u32) {
        if ONE.load(Ordering::Relaxed) {
            self.fold(m, rate);
        }
    }
    fn fold(&mut self, m: &mut [f32], rate: u32) {
        let (l, r) = m.as_chunks::<2>().0.iter().fold((0.0f32, 0.0f32), |a, f| (a.0 + f[0] * f[0], a.1 + f[1] * f[1]));
        let keep = (-(m.len() as f32 / 2.0) / rate as f32).exp();
        self.left = self.left * keep + l;
        self.right = self.right * keep + r;
        if self.right > self.left * 1.5 {
            self.to = 1.0;
        } else if self.left > self.right * 1.5 {
            self.to = 0.0;
        }
        let step = 50.0 / rate as f32;
        for f in m.as_chunks_mut::<2>().0 {
            self.at = if self.at < self.to { (self.at + step).min(self.to) } else { (self.at - step).max(self.to) };
            let v = f[0] + (f[1] - f[0]) * self.at;
            f[0] = v;
            f[1] = v;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_with_one_channel_is_found_in_the_list() {
        let l = "76\tout.monitor\tPipeWire\ts24le 2ch 48000Hz\tRUNNING\n77\tmic.mono\tPipeWire\ts16le 1ch 48000Hz\tRUNNING\n";
        assert_eq!((listed(l, "mic.mono"), listed(l, "out.monitor"), listed(l, "mic")), (Some(1), Some(2), None));
        assert_eq!(listed("77\tmic.mono", "mic.mono"), None, "a list I don't know");
    }

    #[test]
    fn only_one_channel_is_filtered_once() {
        assert_eq!(with_guard("nr", false, 2), "nr,aeval=exprs='if(isnan(val(0))+isinf(val(0)),0,val(0))|if(isnan(val(1))+isinf(val(1)),0,val(1))'");
        assert_eq!(with_guard("nr", true, 2), "pan=mono|c0=c0,nr,aeval=exprs='if(isnan(val(0))+isinf(val(0)),0,val(0))',pan=stereo|c0=c0|c1=c0");
        assert_eq!(with_guard("nr", false, 1), "nr,aeval=exprs='if(isnan(val(0))+isinf(val(0)),0,val(0))'");
    }

    #[test]
    fn without_the_noise_filter_a_stereo_microphone_keeps_both_sides() {
        ONE.store(true, Ordering::Relaxed); // the recorder before this one cleaned one side
        assert_eq!(filter(None, "", 2), None);
        let mut m = [0.0, 0.5, 0.0, 0.5];
        Fold::default().run(&mut m, 48000);
        assert_eq!(m, [0.0, 0.5, 0.0, 0.5]);
    }

    #[test]
    fn the_side_with_the_voice_is_kept_and_one_channel_stays_exact() {
        let tone = |i: usize| (i as f32 * 0.05).sin() * 0.3;
        let mut same: Vec<f32> = (0..9600).flat_map(|i| [tone(i), tone(i)]).collect();
        let was = same.clone();
        let mut f = Fold::default();
        for c in same.chunks_mut(960) {
            f.fold(c, 48000);
        }
        assert_eq!(same, was);
        // another microphone, its voice on the right only
        let mut right: Vec<f32> = (0..48000).flat_map(|i| [0.0, tone(i)]).collect();
        for c in right.chunks_mut(960) {
            f.fold(c, 48000);
        }
        let end = &right[right.len() - 960..];
        let want: Vec<f32> = (48000 - 480..48000).flat_map(|i| [tone(i), tone(i)]).collect();
        assert_eq!(end, want, "on both sides, as loud as it was");
        // no jump on the way over
        assert!(right.as_chunks::<2>().0.windows(2).all(|w| (w[0][0] - w[1][0]).abs() < 0.03));
    }
}
