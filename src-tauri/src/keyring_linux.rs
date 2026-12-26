//! Linux: Echo's secrets (Echo Cloud sign-in, R2 keys, the cloud config password) in the desktop's keyring
//! through the freedesktop Secret Service API - KDE Wallet on Plasma, GNOME Keyring on GNOME.
//! Items: attributes application=echo, name=<field>. When the keyring is unlocked at login (usual on
//! Nobara/KDE) nothing is ever shown; a locked keyring shows the desktop's own unlock dialog once.
use dbus::arg::{PropMap, RefArg, Variant};
use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;
use dbus::blocking::Connection;
use dbus::message::MatchRule;
use dbus::Path;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const DEST: &str = "org.freedesktop.secrets";
const SVC: &str = "org.freedesktop.Secret.Service";
const T: Duration = Duration::from_secs(10);

/// Why a read didn't give a value.
#[derive(Debug, PartialEq)]
pub enum Miss {
    /// keyring works, the item isn't there
    NotFound,
    /// no keyring service / it couldn't be unlocked (try again later, don't throw anything away)
    Unavailable,
}

type Secret = (Path<'static>, Vec<u8>, Vec<u8>, String);

struct Ks {
    conn: Connection,
    session: Path<'static>,
}

fn open() -> Result<Ks, String> {
    // 26 Dec 2026: a test's own cloud password landed in the desktop's real keyring, over the one that opens the saved logins.
    // A scratch home doesn't help (the bus is found without its address too), so a test never gets a keyring.
    if cfg!(test) { return Err("no keyring in tests".into()); }
    let conn = Connection::new_session().map_err(|e| e.to_string())?;
    let p = conn.with_proxy(DEST, "/org/freedesktop/secrets", T);
    let (_, session): (Variant<Box<dyn RefArg>>, Path<'static>) =
        p.method_call(SVC, "OpenSession", ("plain", Variant(Box::new(String::new()) as Box<dyn RefArg>))).map_err(|e| e.to_string())?;
    Ok(Ks { conn, session })
}

impl Ks {
    fn svc(&self) -> dbus::blocking::Proxy<'_, &Connection> {
        self.conn.with_proxy(DEST, "/org/freedesktop/secrets", T)
    }

    /// Run a keyring prompt (unlock dialog) and wait until you answer (max 2 minutes).
    fn prompt(&self, prompt: &Path) -> Result<(), String> {
        if &**prompt == "/" { return Ok(()); }
        let done = Arc::new(AtomicBool::new(false));
        let ok = Arc::new(AtomicBool::new(false));
        let (d2, o2) = (done.clone(), ok.clone());
        let rule = MatchRule::new_signal("org.freedesktop.Secret.Prompt", "Completed").with_path(prompt.clone().into_static());
        let tok = self.conn.add_match(rule, move |(dismissed, _): (bool, Variant<Box<dyn RefArg>>), _, _| {
            o2.store(!dismissed, Ordering::Relaxed);
            d2.store(true, Ordering::Relaxed);
            false
        }).map_err(|e| e.to_string())?;
        let pp = self.conn.with_proxy(DEST, prompt.clone(), T);
        let r: Result<(), _> = pp.method_call("org.freedesktop.Secret.Prompt", "Prompt", ("",));
        r.map_err(|e| e.to_string())?;
        let t0 = Instant::now();
        while !done.load(Ordering::Relaxed) && t0.elapsed() < Duration::from_secs(120) {
            self.conn.process(Duration::from_millis(300)).map_err(|e| e.to_string())?;
        }
        let _ = self.conn.remove_match(tok);
        if ok.load(Ordering::Relaxed) { Ok(()) } else { Err("keyring stayed locked".into()) }
    }

    fn unlock(&self, objs: Vec<Path<'static>>) -> Result<(), String> {
        if objs.is_empty() { return Ok(()); }
        let (_, prompt): (Vec<Path<'static>>, Path<'static>) = self.svc().method_call(SVC, "Unlock", (objs,)).map_err(|e| e.to_string())?;
        self.prompt(&prompt)
    }

    /// The default collection ("kdewallet" on KDE, "login" on GNOME), unlocked. None = there is none
    /// (Echo doesn't create one: that would ask you for a new password).
    fn collection(&self) -> Result<Option<Path<'static>>, String> {
        let (c,): (Path<'static>,) = self.svc().method_call(SVC, "ReadAlias", ("default",)).map_err(|e| e.to_string())?;
        if &*c == "/" { return Ok(None); }
        let locked: bool = self.conn.with_proxy(DEST, c.clone(), T).get("org.freedesktop.Secret.Collection", "Locked").unwrap_or(false);
        if locked { self.unlock(vec![c.clone()])?; }
        Ok(Some(c))
    }

    fn find(&self, name: &str) -> Result<Option<Path<'static>>, String> {
        self.find_in(app_attr(), name)
    }

    fn find_in(&self, app: &str, name: &str) -> Result<Option<Path<'static>>, String> {
        let (unlocked, locked): (Vec<Path<'static>>, Vec<Path<'static>>) =
            self.svc().method_call(SVC, "SearchItems", (attrs_for(app, name),)).map_err(|e| e.to_string())?;
        if let Some(p) = unlocked.into_iter().next() { return Ok(Some(p)); }
        match locked.into_iter().next() {
            Some(p) => { self.unlock(vec![p.clone()])?; Ok(Some(p)) }
            None => Ok(None),
        }
    }
}

/// The Flatpak keeps its own items: it has its own settings + cloud config, and sharing "echo" let it overwrite
/// the normal Echo's cloud password ("Couldn't decrypt configuration" in the AppImage after the Flatpak
/// had signed in to the cloud).
fn app_attr() -> &'static str {
    if crate::linuxutil::in_flatpak() { "echo-flatpak" } else { "echo" }
}

fn attrs_for(app: &str, name: &str) -> HashMap<String, String> {
    HashMap::from([("application".to_string(), app.to_string()), ("name".to_string(), name.to_string())])
}

fn attrs(name: &str) -> HashMap<String, String> {
    attrs_for(app_attr(), name)
}

static UP: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// Is there a keyring with a default collection? (asked once per run)
pub fn available() -> bool {
    *UP.get_or_init(|| open().and_then(|k| k.collection()).map_or(false, |c| c.is_some()))
}

/// Save (or replace) one secret.
pub fn store(name: &str, value: &str) -> Result<(), String> {
    let k = open()?;
    let c = k.collection()?.ok_or("no default keyring")?;
    let mut props = PropMap::new();
    props.insert("org.freedesktop.Secret.Item.Label".into(), Variant(Box::new(format!("Echo ({name})")) as Box<dyn RefArg>));
    props.insert("org.freedesktop.Secret.Item.Attributes".into(), Variant(Box::new(attrs(name)) as Box<dyn RefArg>));
    let secret: Secret = (k.session.clone(), Vec::new(), value.as_bytes().to_vec(), "text/plain; charset=utf8".into());
    let (_, prompt): (Path<'static>, Path<'static>) = k.conn.with_proxy(DEST, c, T)
        .method_call("org.freedesktop.Secret.Collection", "CreateItem", (props, secret, true)).map_err(|e| e.to_string())?;
    k.prompt(&prompt)
}

/// Read one secret.
pub fn load(name: &str) -> Result<String, Miss> {
    let k = open().map_err(|_| Miss::Unavailable)?;
    let item = match k.find(name).map_err(|_| Miss::Unavailable)? {
        Some(i) => i,
        None => {
            // Flatpak from before its own items: its secret is still under "echo" - copy it over once
            if app_attr() == "echo" { return Err(Miss::NotFound); }
            let old = k.find_in("echo", name).map_err(|_| Miss::Unavailable)?.ok_or(Miss::NotFound)?;
            let v = read(&k, old)?;
            if store(name, &v).is_ok() { crate::recorder::log_line(&format!("keyring: Flatpak now keeps its own '{name}'")); }
            return Ok(v);
        }
    };
    read(&k, item)
}

fn read(k: &Ks, item: Path<'static>) -> Result<String, Miss> {
    let (s,): (Secret,) = k.conn.with_proxy(DEST, item, T)
        .method_call("org.freedesktop.Secret.Item", "GetSecret", (k.session.clone(),)).map_err(|_| Miss::Unavailable)?;
    String::from_utf8(s.2).map_err(|_| Miss::NotFound)
}

/// Remove one secret (signed out: nothing left behind).
pub fn delete(name: &str) {
    if let Ok(k) = open() {
        if let Ok(Some(item)) = k.find(name) {
            let r: Result<(Path<'static>,), _> = k.conn.with_proxy(DEST, item, T).method_call("org.freedesktop.Secret.Item", "Delete", ());
            if let Ok((p,)) = r { let _ = k.prompt(&p); }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_test_never_reaches_the_real_keyring() {
        assert!(!super::available());
        assert!(super::store("echo_test_only", "x").is_err());
        assert_eq!(super::load("echo_test_only"), Err(super::Miss::Unavailable));
    }
}
