//! Where you died, from the games that say so (auto-clips: CS2, Dota 2). Kept like the bookmarks: a list of times
//! while the buffer holds them, written next to a saved clip as <thumbs>/<stem>.deaths.json, and drawn as red marks
//! on the player's seek bar and the editor's ruler. A death never saves a clip by itself.
//! (21 Dec 2026) A file of its own, so the bookmark file keeps its old form and older builds simply don't see these.
use std::path::Path;
use std::sync::Mutex;

static DEATHS: Mutex<Vec<f64>> = Mutex::new(Vec::new());

/// a death at `at` (unix seconds); the list keeps what the buffer can still hold
pub fn add(at: f64, keep: f64) {
    let mut d = DEATHS.lock().unwrap_or_else(|e| e.into_inner());
    d.retain(|t| at - *t < keep);
    d.push(at);
}

/// the deaths inside a clip that runs from `start` to `end`, as seconds into the clip
pub fn within(start: f64, end: f64) -> Vec<f64> {
    pick(&DEATHS.lock().unwrap_or_else(|e| e.into_inner()), start, end)
}

fn pick(all: &[f64], start: f64, end: f64) -> Vec<f64> {
    all.iter().filter(|t| **t >= start && **t <= end).map(|t| ((t - start) * 100.0).round() / 100.0).collect()
}

fn file(clip: &Path, thumbs: &Path) -> Option<std::path::PathBuf> {
    clip.file_stem().map(|s| thumbs.join(format!("{}.deaths.json", s.to_string_lossy())))
}

/// a saved clip's deaths go next to its bookmarks
pub fn write(clip: &str, start: f64, end: f64) {
    let d = within(start, end);
    if d.is_empty() { return; }
    let thumbs = crate::library::find_clips_dir().join(".thumbs");
    if let Some(f) = file(Path::new(clip), &thumbs) {
        let _ = std::fs::create_dir_all(&thumbs);
        let _ = std::fs::write(f, serde_json::to_string(&d).unwrap_or_default());
    }
}

/// a clip's deaths (seconds into it), for the player and the editor
pub fn read(clip: &Path, thumbs: &Path) -> Vec<f32> {
    file(clip, thumbs)
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|s| serde_json::from_str::<Vec<f64>>(&s).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|t| t as f32)
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_deaths_inside_the_clip_count_from_its_start() {
        assert_eq!(super::pick(&[90.0, 105.25, 130.0, 141.0], 100.0, 140.0), vec![5.25, 30.0]);
        assert!(super::pick(&[], 0.0, 10.0).is_empty());
    }
    #[test]
    fn the_file_sits_next_to_the_bookmarks_and_reads_back() {
        let d = std::env::temp_dir().join(format!("echo-deaths-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let clip = std::path::Path::new("/clips/Ace.mp4");
        let f = super::file(clip, &d).unwrap();
        assert_eq!(f.file_name().unwrap(), "Ace.deaths.json");
        std::fs::write(&f, "[3.5,12]").unwrap();
        assert_eq!(super::read(clip, &d), vec![3.5, 12.0]);
        assert!(super::read(std::path::Path::new("/clips/Other.mp4"), &d).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }
}
