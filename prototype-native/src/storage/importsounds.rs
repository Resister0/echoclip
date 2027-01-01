//! A clip of another app with separate sounds (Medal: "All Audio", the game, Discord, the microphone), put into Echo's seven
//! tracks: Mix, Desktop, Mic, Game, Voice chat, Browser, Music. The editor and Trim's mixer know a track by its number, so in
//! another order Discord would be called the game. Only for a file whose sounds the other app names; the picture is copied.
use echo_core::recorder::{app_track, seven_tags};

const MIX: usize = 0;
const DESKTOP: usize = 1;
const MIC: usize = 2;

/// which of the file's sounds go on each of Echo's seven tracks, and the programs' names for the last four
#[derive(PartialEq, Debug)]
pub struct Plan {
    from: [Vec<usize>; 7],
    heard: [Vec<String>; 4],
}

fn slot(name: &str) -> usize {
    let n = name.trim().to_lowercase();
    match n.as_str() {
        "all audio" | "all" | "mix" | "master" => MIX,
        "desktop" | "desktop audio" | "system" | "system audio" | "pc audio" | "output" | "speakers" => DESKTOP,
        "mic" | "microphone" | "input" => MIC,
        _ if n.contains("microphone") => MIC,
        _ => app_track(&n),
    }
}

/// "Discord.exe" -> "Discord". The game's own track needs no name
fn shown(name: &str) -> String {
    let n = name.trim();
    let n = n.strip_suffix(".exe").or_else(|| n.strip_suffix(".EXE")).unwrap_or(n);
    let mut c = n.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// `names` = what the other app calls the sounds, in the file's order; `tracks` = how many the file really has. None = leave the
/// file's sounds as they are: one sound only, or the names don't belong to this file
pub fn plan(names: &[String], tracks: usize) -> Option<Plan> {
    if tracks < 2 || names.len() != tracks || names.iter().any(|n| n.trim().is_empty()) {
        return None;
    }
    let mut p = Plan { from: Default::default(), heard: Default::default() };
    for (i, n) in names.iter().enumerate() {
        let k = slot(n);
        p.from[k].push(i);
        if k > 3 && p.heard[k - 3].len() < 3 {
            p.heard[k - 3].push(shown(n));
        }
    }
    let apps: Vec<usize> = (3..7).flat_map(|k| p.from[k].clone()).collect();
    if apps.is_empty() && p.from[MIC].is_empty() {
        return None; // nothing separate in it
    }
    if p.from[DESKTOP].is_empty() {
        p.from[DESKTOP] = apps;
    }
    if p.from[MIX].is_empty() {
        // no sound of everything in the file: made from the others
        p.from[MIX] = p.from[DESKTOP].iter().chain(&p.from[MIC]).copied().collect();
    } else {
        // two of them would be heard as an echo
        p.from[MIX].truncate(1);
    }
    Some(p)
}

/// ffmpeg's arguments for the sound, with the picture mapped first (how it goes in is the caller's): seven sounds, the mix as the one a player takes. A track nobody was
/// heard on is there too, silent, as long as the others
pub fn args(p: &Plan) -> Vec<String> {
    let mut f: Vec<String> = vec![];
    for (k, from) in p.from.iter().enumerate() {
        let one = |i: usize, how: &str| format!("[0:a:{i}]aresample=48000,aformat=channel_layouts=stereo{how}");
        f.push(match from.as_slice() {
            [] => format!("{}[t{k}]", one(0, ",volume=0")),
            [i] => format!("{}[t{k}]", one(*i, "")),
            many => {
                let parts: Vec<String> = many.iter().map(|i| format!("{}[t{k}s{i}]", one(*i, ""))).collect();
                let names: String = many.iter().map(|i| format!("[t{k}s{i}]")).collect();
                format!("{};{names}amix=inputs={}:normalize=0:duration=longest[t{k}]", parts.join(";"), many.len())
            }
        });
    }
    let mut a: Vec<String> = ["-filter_complex", &f.join(";"), "-map", "0:v:0"].map(String::from).to_vec();
    for k in 0..7 {
        a.extend(["-map".to_string(), format!("[t{k}]")]);
    }
    a.extend(["-c:a", "aac", "-ac", "2"].map(String::from));
    for (k, from) in p.from.iter().enumerate() {
        a.extend([format!("-b:a:{k}"), if from.is_empty() { "32k" } else { "160k" }.to_string()]);
        a.extend([format!("-disposition:a:{k}"), if k == MIX { "default" } else { "0" }.to_string()]);
    }
    a.extend(seven_tags(&p.heard));
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn every_program_gets_its_track() {
        let p = plan(&names(&["All Audio", "VALORANT-Win64-Shipping", "Discord.exe", "Microphone", "spotify"]), 5).unwrap();
        assert_eq!(p.from, [vec![0], vec![1, 2, 4], vec![3], vec![1], vec![2], vec![], vec![4]]);
        assert_eq!(p.heard, [vec![], names(&["Discord"]), vec![], names(&["Spotify"])]);
        // the older kind, in another order than Echo's own three
        let p = plan(&names(&["All Audio", "Game", "Mic"]), 3).unwrap();
        assert_eq!(p.from, [vec![0], vec![1], vec![2], vec![1], vec![], vec![], vec![]]);
        // no sound of everything: the mix is made
        let p = plan(&names(&["Desktop", "Microphone (Yeti)"]), 2).unwrap();
        assert_eq!(p.from[..3], [vec![0, 1], vec![0], vec![1]]);
    }

    #[test]
    fn names_that_do_not_fit_the_file_change_nothing() {
        assert_eq!(plan(&names(&["All Audio"]), 1), None);
        assert_eq!(plan(&names(&["All Audio", "Game", "Mic"]), 1), None, "Medal put them together afterwards");
        assert_eq!(plan(&names(&["All Audio", ""]), 2), None);
        assert_eq!(plan(&names(&["All Audio", "Desktop"]), 2), None, "nothing separate in it");
        assert_eq!(plan(&[], 4), None);
    }
}
