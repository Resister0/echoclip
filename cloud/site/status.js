// echoclip.link/status (21 Nov 2026): a live check from the visitor's browser - /health answers = Echo Cloud and the
// share links work; the release list answers = updates work (never /update/..., which counts PCs). Nothing is stored or sent anywhere else.
(function () {
  const row = (id) => document.getElementById(id);
  const all = row("st-all"), at = row("st-at"), again = row("st-again");
  const set = (id, ok, good, bad) => {
    const el = row(id);
    if (!el) return ok;
    el.dataset.ok = ok ? "1" : "0";
    el.querySelector("p").textContent = ok ? good : bad;
    el.querySelector("b").textContent = ok ? "Working" : "Not working";
    return ok;
  };
  async function check() {
    again.disabled = true;
    at.textContent = "Checking now…";
    const t0 = Date.now();
    const cloud = fetch("/health", { cache: "no-store" })
      .then((r) => (r.ok ? r.json() : Promise.reject(r.status)))
      .then((j) => {
        const ms = Date.now() - t0;
        const a = set("st-cloud", !!j.ok, `Answered in ${ms} ms.`, "Not answering properly right now.");
        const b = set("st-share", !!j.ok, "Links play in Discord and in the browser.", "Links may not open right now.");
        return a && b;
      })
      .catch(() => {
        set("st-cloud", false, "", "Not reachable right now. It usually comes back within minutes.");
        return set("st-share", false, "", "Links may not open right now.");
      });
    // the release list (NOT /update/...: that one is counted as an Echo PC checking in)
    const upd = fetch("/changes", { cache: "no-store" })
      .then((r) => set("st-upd", r.ok, "Echo finds new versions by itself.", "The update check has trouble right now. Echo keeps working, it just won't see new versions for a while."))
      .catch(() => set("st-upd", false, "", "The update check has trouble right now. Echo keeps working, it just won't see new versions for a while."));
    const ok = await Promise.all([cloud, upd]);
    all.textContent = ok.every(Boolean) ? "Echo is working" : "Echo has trouble right now";
    at.textContent = "Checked " + new Date().toLocaleString();
    again.disabled = false;
  }
  again.addEventListener("click", check);
  check();
})();
