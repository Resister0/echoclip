// echoclip.link/u/<name>: "Follow". Signed in on the site it follows right here, else it says how to follow in Echo.
(() => {
  const b = document.getElementById("fbtn"), n = document.getElementById("note");
  if (!b || !n) return;
  let h, api = null, on = false;
  document.addEventListener("echo-account", (e) => {
    const { me } = e.detail;
    if (me.handle === b.dataset.h) { b.hidden = true; return; }   // my own page
    api = e.detail.api; on = !!me.follows; show();
    block(!!me.blocked);
  });
  const count = document.querySelector(".count b");   // the first number is the followers
  const show = () => { b.textContent = on ? "Following" : "Follow"; b.setAttribute("aria-pressed", String(on)); };
  // blocked people can't like or comment on my clips
  const bl = document.getElementById("bl");
  function block(is) {
    if (!bl) return;
    bl.hidden = false; bl.textContent = is ? "Unblock" : "Block";
    bl.onclick = async () => { bl.disabled = true; const r = await api("POST", "/block", { handle: b.dataset.h, on: !is }).catch(() => ({ ok: false })); bl.disabled = false; if (r.ok) block(!is); };
  }
  // the clips of one game
  const gm = document.getElementById("gm");
  if (gm) gm.onclick = (e) => {
    const g = e.target.closest("button");
    if (!g) return;
    gm.querySelectorAll("button").forEach((x) => x.classList.toggle("on", x === g));
    document.querySelectorAll("#clips .cc").forEach((c) => { c.hidden = !!g.dataset.g && c.dataset.g !== g.dataset.g; });
  };
  b.addEventListener("click", async () => {
    if (api) {
      b.disabled = true;
      const r = await api("POST", "/follow", { handle: b.dataset.h, on: !on }).catch(() => ({ ok: false }));
      b.disabled = false;
      if (!r.ok) return;
      on = !on; show();
      if (count && /^\d+$/.test(count.textContent)) {
        const c = Math.max(0, Number(count.textContent) + (on ? 1 : -1));
        count.textContent = c; count.nextSibling.textContent = c === 1 ? "follower" : "followers";
      }
      return;
    }
    n.classList.add("on"); clearTimeout(h); h = setTimeout(() => n.classList.remove("on"), 7000);
    try { navigator.clipboard.writeText("@" + b.dataset.h).catch(() => {}); } catch { /* fine */ }
  });
})();
