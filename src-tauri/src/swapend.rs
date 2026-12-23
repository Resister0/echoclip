//! A long clip's link plays its original while Echo makes the smaller copy (a "swap", cloudsave.rs). When the clip
//! changes meanwhile (a Replace trim), the new clip goes up to the clip's key and ends the swap, so the link plays the
//! new clip and no smaller copy of the old one follows.

use super::*;

/// the clip at `path` isn't the one with signature `sig` ("size:change time") any more, or it's gone
pub(super) fn changed(path: &str, sig: &str) -> bool {
    let sig = sig.strip_suffix(":1440").unwrap_or(sig); // (a copy that keeps 1440p says so at the end)
    fs::metadata(path).ok().map(|m| format!("{}:{}", m.len(), mtime_secs(Path::new(path)))).as_deref() != Some(sig)
}

impl Recorder {
    /// the clip on this PC isn't the one whose original went up for the link any more (a Replace trim since)
    pub(crate) fn swap_changed(&self, rel: &str) -> bool {
        self.swaps().iter().find(|j| j.rel == rel).is_some_and(|j| changed(&j.path, &j.sig))
    }

    /// the changed clip went up to the clip's own key: the server ends the swap with it (no keep_original - the
    /// file there is the new upload), so the link plays the new clip and no smaller copy of the old one follows.
    /// If the server can't be told now, run_swaps ends it later (the clip changed: it keeps what's at the key).
    /// 16 Dec 2026, bug hunt C4: the re-upload was dropped while a swap was pending, and the link kept playing the
    /// untrimmed clip - the cut-out part stayed public.
    pub(crate) fn end_swap(&self, rel: &str) {
        let Some(job) = self.swaps().into_iter().find(|j| j.rel == rel) else { return };
        let cfg = self.settings();
        match ec_call(&ec_api(&cfg), "POST", "/upload/swap", &cfg.ec_token, Some(serde_json::json!({ "path": job.key }))) {
            Ok(_) => {
                let held = super::statelock::hold();
                let mut v = self.swaps();
                v.retain(|x| !(x.rel == job.rel && x.key == job.key));
                self.save_swaps(&v);
                drop(held);
                log_line(&format!("echo cloud: {rel} changed while its smaller copy was due - the new clip is in place"));
            }
            Err(e) => log_line(&format!("echo cloud: couldn't end the swap of {rel} yet ({e}) - later")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replace_during_a_pending_swap_is_uploaded_later() {
        let d = std::env::temp_dir().join(format!("echo-swapend-{}", std::process::id()));
        let _ = fs::create_dir_all(&d);
        let clip = d.join("Ace.mp4");
        fs::write(&clip, vec![0u8; 1000]).unwrap();
        let p = clip.to_string_lossy().to_string();
        let sig = format!("1000:{}", mtime_secs(&clip));
        assert!(!changed(&p, &sig), "the clip that went up");
        assert!(!changed(&p, &format!("{sig}:1440")), "with a copy that keeps 1440p");
        fs::write(&clip, vec![0u8; 600]).unwrap(); // trimmed in place
        assert!(changed(&p, &sig), "trimmed: it goes up and ends the swap");
        let _ = fs::remove_dir_all(&d);
        assert!(changed(&p, &sig), "gone");
    }
}
