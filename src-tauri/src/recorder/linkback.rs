// Share links come back after signing in again (4 Dec 2026). Signing out empties the Echo Cloud part of
// .thumbs/links.json (another account must not hand them out), but the links themselves keep working on the
// server. After a sign-in (and once per Echo start) the account's links (GET /my/links) are written back for every
// clip that is on this PC or in the cloud and has no entry yet, so the Library shows "Stop sharing" and Copy hands
// out the same link again. Links of clips that are gone from this PC and the cloud are left out.

use super::*;
use super::echocloud::{ec_api, ec_call};

/// the account the links were last read for: once per sign-in, not every few minutes
static DONE_FOR: Mutex<String> = Mutex::new(String::new());

/// the clip a link plays: "Echo/.shared/<rel>" is a share copy of <rel>, "Echo/<cloud path>" the clip itself
/// (by_path = cloud path -> clip, for a clip whose cloud name differs)
fn rel_of_link(path: &str, by_path: &std::collections::HashMap<String, String>) -> Option<String> {
    let rest = path.strip_prefix("Echo/")?;
    if let Some(r) = rest.strip_prefix(".shared/") {
        return (!r.is_empty()).then(|| r.to_string());
    }
    if rest.is_empty() || rest.starts_with('.') {
        return None;
    }
    Some(by_path.get(rest).cloned().unwrap_or_else(|| rest.to_string()))
}

impl Recorder {
    /// the clips that have a link in the account now; none without an Echo Cloud account
    pub(super) fn account_links(&self) -> Result<Vec<String>, String> {
        let cfg = self.settings();
        if cfg.ec_token.is_empty() {
            return Ok(vec![]);
        }
        let v = ec_call(&ec_api(&cfg), "GET", "/my/links", &cfg.ec_token, None)?;
        // the server sends the newest 1,000: a full list says nothing about the older ones
        let links = v["links"].as_array().filter(|l| l.len() < 1000 && v["more"] != true).ok_or("no list of links")?;
        let by_path = self.cloud_state().files.into_iter().filter(|f| !f.path.is_empty()).map(|f| (f.path, f.rel)).collect();
        Ok(links.iter().filter_map(|l| rel_of_link(l["path"].as_str()?, &by_path)).collect())
    }

    /// Echo Cloud links -> links.json; how many came back. Ok(0) = nothing to do (or done for this sign-in already).
    pub fn ec_links_restore(&self) -> Result<usize, String> {
        let cfg = self.settings();
        if cfg.ec_token.is_empty() || DONE_FOR.lock().map(|d| *d == cfg.ec_token).unwrap_or(true) {
            return Ok(0);
        }
        let v = ec_call(&ec_api(&cfg), "GET", "/my/links", &cfg.ec_token, None)?;
        if let Ok(mut d) = DONE_FOR.lock() { *d = cfg.ec_token.clone(); }
        let files = self.cloud_state().files;
        let by_path: std::collections::HashMap<String, String> = files.iter().filter(|f| !f.path.is_empty()).map(|f| (f.path.clone(), f.rel.clone())).collect();
        let in_cloud: std::collections::HashSet<String> = files.iter().map(|f| f.rel.clone()).collect();
        let held = super::statelock::hold();
        let mut m = self.links();
        let (api, wm, now) = (ec_api(&cfg), share_wm(&cfg), now_unix());
        let mut n = 0;
        // newest first: the newest link of a clip wins
        for l in v["links"].as_array().cloned().unwrap_or_default() {
            let (Some(path), Some(id)) = (l["path"].as_str(), l["id"].as_str()) else { continue };
            let Some(rel) = rel_of_link(path, &by_path) else { continue };
            let expires = l["expires"].as_u64().unwrap_or(0);
            if m.contains_key(&rel) || (expires != 0 && expires <= now) || l["hidden"].as_bool().unwrap_or(false) {
                continue;
            }
            if !self.clips_dir().join(&rel).exists() && !in_cloud.contains(&rel) {
                continue;
            }
            let made = l["created"].as_u64().unwrap_or(now);
            let days = if expires == 0 { 0 } else { ((expires.saturating_sub(made) + 43200) / 86400) as u32 };
            // meta stays empty: a new lifetime then makes the link again in full (same address), so the share page
            // keeps its size and length
            m.insert(rel.clone(), LinkEntry { url: format!("{api}/s/{id}"), key: path.to_string(), days, expires, wm: wm.clone(), sig: self.link_sig(&rel), meta: serde_json::Value::Null, own: String::new() });
            n += 1;
        }
        if n > 0 {
            self.save_links(&m);
            log_line(&format!("cloud: {n} share link(s) back from the account"));
        }
        drop(held);
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::rel_of_link;
    #[test]
    fn which_clip_a_link_plays() {
        let mut by = std::collections::HashMap::new();
        by.insert("Minecraft/clutch (1).mp4".to_string(), "Minecraft/clutch.mp4".to_string());
        assert_eq!(rel_of_link("Echo/Minecraft/x.mp4", &by).as_deref(), Some("Minecraft/x.mp4"));
        assert_eq!(rel_of_link("Echo/Minecraft/clutch (1).mp4", &by).as_deref(), Some("Minecraft/clutch.mp4"));
        assert_eq!(rel_of_link("Echo/.shared/FiveM/y.mp4", &by).as_deref(), Some("FiveM/y.mp4"));
        assert_eq!(rel_of_link("Lasso/a.png", &by), None);
        assert_eq!(rel_of_link("Echo/.thumbs/a.jpg", &by), None);
    }
}
