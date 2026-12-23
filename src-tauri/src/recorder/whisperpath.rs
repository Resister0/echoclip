//! Where whisper-cli runs and how its files are named. On Windows it can't open a path with letters outside plain ASCII: the
//! folder of a user called Jørgen or Иван. Captions and "Echo clip it" failed there every time (23 Dec 2026). For those it runs
//! inside the model's folder and gets bare names; everyone else keeps the full paths.

use super::*;

pub(super) struct Place {
    /// the folder it runs in
    pub cwd: PathBuf,
    /// where its sound and its answer lie
    pub files: PathBuf,
    bare: bool,
}

pub(super) fn place(cli: &Path, model: &Path) -> Place {
    place_in(cli, model, std::env::temp_dir(), cfg!(windows))
}

fn place_in(cli: &Path, model: &Path, temp: PathBuf, windows: bool) -> Place {
    let ascii = |p: &Path| p.to_str().is_some_and(str::is_ascii);
    match model.parent() {
        Some(dir) if windows && !(ascii(model) && ascii(&temp)) => Place { cwd: dir.into(), files: dir.into(), bare: true },
        _ => Place { cwd: cli.parent().unwrap_or(Path::new(".")).into(), files: temp, bare: false },
    }
}

impl Place {
    /// how whisper-cli is told about this file
    pub fn arg(&self, p: &Path) -> PathBuf {
        p.file_name().filter(|_| self.bare).map_or_else(|| p.into(), PathBuf::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_with_other_letters_gets_bare_file_names() {
        let at = |home: &str, windows| {
            let model = PathBuf::from(format!("/{home}/whisper/models/ggml-base.bin"));
            let p = place_in(Path::new("/x/whisper/whisper-cli"), &model, format!("/{home}/Temp").into(), windows);
            let wav = p.files.join("run.wav");
            (p.arg(&model), p.arg(&wav), p.cwd)
        };
        for home in ["Jørgen", "Иван"] {
            let (model, wav, cwd) = at(home, true);
            assert_eq!((model, wav, cwd), ("ggml-base.bin".into(), "run.wav".into(), format!("/{home}/whisper/models").into()));
        }
        // plain names, and Linux with any name: as it was
        for (home, windows) in [("Sam", true), ("Jørgen", false)] {
            let (model, wav, cwd) = at(home, windows);
            assert_eq!((model, wav, cwd), (format!("/{home}/whisper/models/ggml-base.bin").into(), format!("/{home}/Temp/run.wav").into(), "/x/whisper".into()));
        }
    }
}
