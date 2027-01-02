//! Minecraft (Java Edition): its log file says what the chat says.
use super::{now_secs, Event, Hit, Src, Stop};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::time::SystemTime;

pub const EVENTS: &[Event] = &[
    ("auto_mc_challenge", "Challenge completed", true),
    ("auto_mc_goal", "Goal reached", true),
    ("auto_mc_kill", "You killed a player", true),
    ("auto_mc_adv", "Every advancement", false),
    ("auto_mc_death", "You died", false),
];

/// logs/latest.log of the game that is open, else the newest one of the usual folders.
fn log_file() -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = vec![];
    #[cfg(target_os = "linux")]
    if let Ok(rd) = std::fs::read_dir("/proc") {
        for e in rd.flatten() {
            let p = e.path();
            if std::fs::read_to_string(p.join("comm")).is_ok_and(|c| c.trim() == "java") {
                if let Ok(d) = std::fs::read_link(p.join("cwd")) { v.push(d.join("logs/latest.log")); }
            }
        }
    }
    if let Some(d) = home().map(|h| h.join("logs/latest.log")) { v.push(d); }
    v.extend(instance_logs(&launcher_roots()));
    // Lunar and Badlion keep one game folder of their own
    if let Some(h) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from) {
        v.push(h.join(".lunarclient/offline/multiver/logs/latest.log"));
    }
    if let Some(d) = home() { v.push(d.join("logs/blclient/minecraft/latest.log")); }
    v.extend(oneclient_logs());
    let fresh = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    v.into_iter().filter_map(|p| fresh(&p).map(|t| (t, p)))
        // one nobody wrote to for an hour is from an earlier game
        .filter(|(t, _)| SystemTime::now().duration_since(*t).map_or(true, |d| d.as_secs() < 3600))
        .max_by_key(|x| x.0).map(|x| x.1)
}

/// the instance folders of the other launchers. 17 Dec 2026 (bug hunt 2, A6): on Windows only %APPDATA%\.minecraft was
/// read (Linux also finds the running game's folder), so CurseForge, Prism, Modrinth, ATLauncher... said "Waiting for
/// the game" for ever.
fn launcher_roots() -> Vec<PathBuf> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut v = vec![];
    if let Some(a) = env("APPDATA") {
        for r in ["PrismLauncher/instances", "PolyMC/instances", "MultiMC/instances", "ModrinthApp/profiles",
                  "com.modrinth.theseus/profiles", "ATLauncher/instances", "gdlauncher_next/instances", "GDLauncher/instances"] {
            v.push(a.join(r));
        }
    }
    if let Some(h) = env("USERPROFILE").or_else(|| env("HOME")) {
        v.push(h.join("curseforge/minecraft/Instances"));
        for r in ["PrismLauncher/instances", "ModrinthApp/profiles", "multimc/instances", "ATLauncher/instances"] {
            v.push(h.join(".local/share").join(r));
        }
    }
    v
}

/// Polyfrost's OneClient (its own source, 17 Dec 2026): <data>/.minecraft shared by most clusters, clusters/<name> for
/// one with a folder of its own, shared/<group>. <data> = %APPDATA%\Polyfrost\OneClient or ~/.local/share/Polyfrost/
/// OneClient; older installs %LOCALAPPDATA%\Polyfrost\OneClient\data or ~/.local/share/oneclient.
fn oneclient_logs() -> Vec<PathBuf> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let share = env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share")));
    let datas = [env("APPDATA").map(|a| a.join("Polyfrost/OneClient")), env("LOCALAPPDATA").map(|a| a.join("Polyfrost/OneClient/data")),
                 share.clone().map(|s| s.join("Polyfrost/OneClient")), share.map(|s| s.join("oneclient"))];
    let mut v = vec![];
    for d in datas.into_iter().flatten().filter(|d| d.is_dir()) {
        v.push(d.join(".minecraft/logs/latest.log"));
        v.extend(instance_logs(&[d.join("clusters"), d.join("shared")]));
    }
    v
}

/// logs/latest.log of every instance under these folders (an instance keeps its game in itself, .minecraft or minecraft)
fn instance_logs(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut v = vec![];
    for r in roots {
        let Ok(rd) = std::fs::read_dir(r) else { continue };
        for e in rd.flatten().filter(|e| e.path().is_dir()) {
            for sub in ["", ".minecraft", "minecraft"] {
                v.push(e.path().join(sub).join("logs/latest.log"));
            }
        }
    }
    v
}

fn home() -> Option<PathBuf> {
    if cfg!(windows) { std::env::var("APPDATA").ok().map(|d| PathBuf::from(d).join(".minecraft")) } else { std::env::var("HOME").ok().map(|d| PathBuf::from(d).join(".minecraft")) }
}

pub fn run(stop: Stop) {
    // the Flatpak sees neither the game's process nor ~/.minecraft: say so instead of waiting for ever
    let seen = home().is_some_and(|h| h.exists()) || launcher_roots().iter().any(|r| r.exists());
    if super::flatpak() && !seen && log_file().is_none() {
        super::set_status(Src::Minecraft, &super::not_found("Minecraft"));
        return;
    }
    super::set_status(Src::Minecraft, "Waiting for the game");
    let mut at: Option<(PathBuf, u64)> = None;
    let mut mc = Mc::default();
    let mut look = 0;
    while !stop.nap(1000) {
        if look == 0 {
            look = 10;
            let f = log_file();
            if f.as_ref() != at.as_ref().map(|a| &a.0) {
                mc = Mc::default();
                at = f.map(|p| {
                    let end = whose(&p, &mut mc);
                    (p, end)
                });
                super::set_status(Src::Minecraft, if at.is_some() { "Reading the game's log" } else { "Waiting for the game" });
            }
        }
        look -= 1;
        let Some((p, pos)) = at.as_mut() else { continue };
        let len = std::fs::metadata(&*p).map_or(0, |m| m.len());
        if len < *pos {
            // a new game starts the file from the beginning
            *pos = 0;
            mc = Mc::default();
        }
        if len == *pos { continue; }
        let Ok(mut f) = std::fs::File::open(&*p) else { continue };
        let mut t = vec![];
        if f.seek(SeekFrom::Start(*pos)).is_err() || f.take(1 << 20).read_to_end(&mut t).is_err() { continue; }
        // whole lines only
        let Some(end) = t.iter().rposition(|c| *c == b'\n') else { continue };
        *pos += end as u64 + 1;
        for l in String::from_utf8_lossy(&t[..end]).lines() {
            if let Some(h) = mc.feed(l, now_secs()) { super::hit(Src::Minecraft, h); }
        }
    }
}

/// The player's name stands at the start of the log, and what happened before now is old: a few MB from there, and on with the end of
/// the file. A mod that writes an error each frame makes a log of gigabytes, and all of it was read into memory here.
fn whose(p: &std::path::Path, mc: &mut Mc) -> u64 {
    let Ok(f) = std::fs::File::open(p) else { return 0 };
    let end = f.metadata().map_or(0, |m| m.len());
    let mut t = vec![];
    let _ = f.take(NAME_IN.min(end)).read_to_end(&mut t);
    for l in String::from_utf8_lossy(&t).lines() { let _ = mc.feed(l, 0.0); }
    end
}
const NAME_IN: u64 = 4 << 20;

#[derive(Default)]
struct Mc { me: String }

/// how the game says that somebody was killed by somebody else
const KILLED: [&str; 8] = [" was slain by ", " was shot by ", " was blown up by ", " was pummeled by ", " was fireballed by ", " was impaled by ", " was killed by ", " was obliterated by "];
/// how a death starts
const DIED: [&str; 26] = ["was slain", "was shot", "was blown up", "blew up", "was pummeled", "was fireballed", "was impaled", "was killed", "was obliterated", "fell ", "hit the ground", "drowned", "burned to death", "went up in flames", "tried to swim in lava", "suffocated", "starved", "froze", "was pricked", "walked into", "was stung", "was struck by lightning", "discovered the floor was lava", "withered away", "died", "experienced kinetic energy"];

impl Mc {
    fn feed(&mut self, line: &str, now: f64) -> Option<Hit> {
        if let Some(n) = line.split("Setting user: ").nth(1) {
            self.me = n.trim().to_string();
            return None;
        }
        if self.me.is_empty() || now == 0.0 { return None; }
        // what a player writes starts with "<name>", so nobody can fake one of these
        let chat = line.split("[CHAT] ").nth(1)?.trim();
        let hit = |key, label: &str, rank| Some(Hit { key, label: label.into(), rank, from: now, at: now, wait: 8.0 });
        if let Some(rest) = chat.strip_prefix(&self.me).and_then(|r| r.strip_prefix(' ')) {
            if rest.starts_with("has completed the challenge [") { return hit("auto_mc_challenge", "Challenge", 4); }
            if rest.starts_with("has reached the goal [") { return hit("auto_mc_goal", "Goal", 3); }
            if rest.starts_with("has made the advancement [") { return hit("auto_mc_adv", "Advancement", 2); }
            if DIED.iter().any(|d| rest.starts_with(d)) { return hit("auto_mc_death", "Death", 1); }
            return None;
        }
        if chat.starts_with('<') { return None; }
        let (who, by) = KILLED.iter().find_map(|k| chat.split_once(k))?;
        // a player's name is one word; "by X using [sword]"
        (!who.contains(' ') && by.split(' ').next() == Some(self.me.as_str())).then(|| hit("auto_mc_kill", "Kill", 3))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn f(m: &mut Mc, t: &str) -> Option<String> { m.feed(&format!("[12:01:02] [Render thread/INFO]: [System] [CHAT] {t}"), 5.0).map(|h| h.label) }
    #[test]
    fn mine_only() {
        let mut m = Mc::default();
        assert_eq!(f(&mut m, "Steve has completed the challenge [Return to Sender]"), None);
        m.feed("[12:00:00] [Render thread/INFO]: Setting user: Steve", 1.0);
        assert_eq!(f(&mut m, "Steve has completed the challenge [Return to Sender]").as_deref(), Some("Challenge"));
        assert_eq!(f(&mut m, "Steve has made the advancement [Stone Age]").as_deref(), Some("Advancement"));
        assert_eq!(f(&mut m, "Steve has reached the goal [The End?]").as_deref(), Some("Goal"));
        assert_eq!(f(&mut m, "Steve2 has reached the goal [The End?]"), None);
        assert_eq!(f(&mut m, "<Alex> Steve has reached the goal [The End?]"), None);
        assert_eq!(f(&mut m, "Alex was slain by Steve using [Netherite Sword]").as_deref(), Some("Kill"));
        assert_eq!(f(&mut m, "Alex was slain by Steve2"), None);
        assert_eq!(f(&mut m, "Village Guard was slain by Steve"), None);
        assert_eq!(f(&mut m, "Steve was slain by Zombie").as_deref(), Some("Death"));
        assert_eq!(f(&mut m, "Steve joined the game"), None);
        assert_eq!(f(&mut m, "<Alex> Bob was slain by Steve"), None);
    }
    #[test]
    fn a_huge_log_is_read_at_its_start_and_followed_from_its_end() {
        let p = std::env::temp_dir().join(format!("echo-mc-huge-{}.log", std::process::id()));
        std::fs::write(&p, "[12:00:00] [Render thread/INFO]: Setting user: Steve\n").unwrap();
        // 40 GB on paper, nothing on the drive
        std::fs::OpenOptions::new().write(true).open(&p).unwrap().set_len(40 << 30).unwrap();
        let mut m = Mc::default();
        assert_eq!(whose(&p, &mut m), 40 << 30);
        assert_eq!(m.me, "Steve");
        let _ = std::fs::remove_file(&p);
    }
    #[test]
    fn other_launchers_logs_are_found() {
        let d = std::env::temp_dir().join(format!("echo-mc-launchers-{}", std::process::id()));
        let prism = d.join("PrismLauncher/instances/Fabric 1.21/.minecraft/logs");
        let cf = d.join("curseforge/minecraft/Instances/ATM9/logs");
        std::fs::create_dir_all(&prism).unwrap();
        std::fs::create_dir_all(&cf).unwrap();
        std::fs::write(prism.join("latest.log"), "x").unwrap();
        std::fs::write(cf.join("latest.log"), "x").unwrap();
        let found: Vec<PathBuf> = instance_logs(&[d.join("PrismLauncher/instances"), d.join("curseforge/minecraft/Instances")])
            .into_iter().filter(|p| p.exists()).collect();
        assert_eq!(found, [prism.join("latest.log"), cf.join("latest.log")]);
        let _ = std::fs::remove_dir_all(&d);
    }

}
