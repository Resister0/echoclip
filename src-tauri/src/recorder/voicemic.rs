//! Linux: the microphone "Echo Clip It" listens to (voicecmd/mic.rs), through the sound server like the recorder's own.
//! The direct way (ALSA) doesn't know the sound server's names, so a microphone picked in Settings wasn't found and the
//! command listened to the default one.
#![cfg(target_os = "linux")]
use super::sys_cmd;
use std::io::Read;
use std::process::Stdio;

/// Reads the microphone as 16 kHz mono until `keep` says no. Err = it couldn't start, or it ended by itself.
pub(crate) fn listen(mic_name: &str, keep: impl Fn() -> bool, mut push: impl FnMut(&[f32])) -> Result<(), String> {
    let Some(device) = super::linuxdev::mic_now(mic_name) else {
        // the caller tries again a second later: not a program started every second for a microphone that isn't there
        for _ in 0..10 {
            if keep() { std::thread::sleep(std::time::Duration::from_millis(300)); }
        }
        return Err("No microphone found".into());
    };
    let mut child = sys_cmd("parec")
        .args([&format!("--device={device}"), "--format=float32le", "--rate=16000", "--channels=1", "--raw", "--latency-msec=20",
            "--client-name=Echo", "--stream-name=Echo Clip It"])
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()
        .map_err(|e| format!("mic capture needs parec ({}): {e}", crate::linuxutil::install_cmd("pulseaudio-utils")))?;
    let mut out = child.stdout.take().ok_or("parec has no output")?;
    let (mut b, mut rest, mut ended) = ([0u8; 4096], Vec::new(), false);
    while keep() {
        match out.read(&mut b) {
            Ok(0) | Err(_) => { ended = true; break; }
            Ok(n) => push(&floats(&mut rest, &b[..n])),
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    if ended { Err("the mic stopped (unplugged?)".into()) } else { Ok(()) }
}

/// The whole samples in what arrived; a cut-off one waits in `rest` for its other bytes.
fn floats(rest: &mut Vec<u8>, new: &[u8]) -> Vec<f32> {
    rest.extend_from_slice(new);
    let whole = rest.len() / 4 * 4;
    rest.drain(..whole).collect::<Vec<u8>>().chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

#[cfg(test)]
mod tests {
    use super::floats;

    #[test]
    fn samples_cut_in_two_come_out_whole() {
        let bytes: Vec<u8> = [0.5f32, -0.25, 1.0].iter().flat_map(|f| f.to_le_bytes()).collect();
        let mut rest = Vec::new();
        let mut got = floats(&mut rest, &bytes[..6]);
        got.extend(floats(&mut rest, &bytes[6..7]));
        got.extend(floats(&mut rest, &bytes[7..]));
        assert_eq!(got, [0.5, -0.25, 1.0]);
        assert!(rest.is_empty());
    }
}
