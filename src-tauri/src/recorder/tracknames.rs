//! The names a saved clip gives its sound tracks, so video editors and players (DaVinci Resolve, VLC, Premiere) show
//! "Mix", "Desktop", "Mic", "Game", "Voice chat", "Browser", "Music" instead of "Track 1-7". The app tracks add the apps
//! heard on them ("Voice chat: Discord"); Echo's own editor reads that part for its rows (edrender::parse_track_app).

/// every track's name, in the order the tracks are recorded (sound-tracks topic: never reordered)
pub(super) const TRACK_NAMES: [&str; 7] = ["Mix", "Desktop", "Mic", "Game", "Voice chat", "Browser", "Music"];

/// ffmpeg arguments that name the first `count` tracks of the output (3 with Per-app tracks off, else 7).
/// `heard(k)` = the apps heard on app track k (0 game, 1 voice chat, 2 browser, 3 music).
/// Each name goes in twice: `handler_name` (the hdlr box, what ffprobe and Echo read) and `title` (the track's
/// udta "name" box, what VLC and editors show).
pub(super) fn track_tags(count: usize, heard: impl Fn(usize) -> Vec<String>) -> Vec<String> {
    let mut v = Vec::new();
    for (i, base) in TRACK_NAMES.iter().enumerate().take(count) {
        let apps = if i >= 3 && count == TRACK_NAMES.len() { heard(i - 3) } else { vec![] };
        let name = if apps.is_empty() { base.to_string() } else { format!("{base}: {}", apps.join(" + ")) };
        for key in ["handler_name", "title"] {
            v.push(format!("-metadata:s:a:{i}"));
            v.push(format!("{key}={name}"));
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(v: &[String]) -> Vec<(String, String)> {
        v.chunks(2).map(|c| (c[0].clone(), c[1].clone())).collect()
    }

    #[test]
    fn every_track_of_a_seven_track_clip_is_named() {
        let v = track_tags(7, |k| if k == 1 { vec!["Discord".into()] } else { vec![] });
        let p = pairs(&v);
        assert_eq!(p.len(), 14);
        assert!(p.contains(&("-metadata:s:a:0".into(), "handler_name=Mix".into())));
        assert!(p.contains(&("-metadata:s:a:0".into(), "title=Mix".into())));
        assert!(p.contains(&("-metadata:s:a:2".into(), "title=Mic".into())));
        assert!(p.contains(&("-metadata:s:a:3".into(), "title=Game".into())));
        assert!(p.contains(&("-metadata:s:a:4".into(), "handler_name=Voice chat: Discord".into())));
        assert!(p.contains(&("-metadata:s:a:6".into(), "title=Music".into())));
    }

    #[test]
    fn three_track_clips_name_only_their_three() {
        let v = track_tags(3, |_| vec!["never asked".into()]);
        assert_eq!(v.len(), 12);
        assert!(!v.iter().any(|a| a.contains("s:a:3") || a.contains("never asked")));
        assert!(v.contains(&"title=Desktop".to_string()));
    }

    #[test]
    fn echo_s_editor_still_reads_the_app_names() {
        // the editor's rows take the app from "Voice chat: Discord" and nothing from the plain names
        let v = track_tags(7, |k| if k == 3 { vec!["Spotify".into(), "VLC".into()] } else { vec![] });
        assert!(v.contains(&"handler_name=Music: Spotify + VLC".to_string()));
        assert!(v.contains(&"handler_name=Game".to_string()));
    }
}
