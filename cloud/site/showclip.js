// "Post a clip" on the Community page: my share links as pictures. A click on one opens it in the same window with its
// video, title, description and game (postclip.js), and Post puts it on the page. Signed out it goes to the sign-in page and
// comes back here with the list open.
(() => {
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const len = (d) => (d ? `${Math.floor(d / 60)}:${String(Math.round(d % 60)).padStart(2, "0")}` : "");
  const CSS = `dialog.pc.pick{width:min(960px,calc(100vw - 48px))}.sc__q{width:min(280px,40vw);height:42px;box-sizing:border-box;padding:0 14px;border:1px solid #ffffff26;border-radius:10px;background:#0d0d0f;color:#efefef;font:inherit;font-size:15px}
.sc__g{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:26px 20px;flex:1 1 auto;min-height:0;align-content:start;padding:28px;overflow:auto}.pc>[hidden]{display:none}
.sc__c{display:block;padding:0;border:0;background:none;color:#efefef;text-align:left;border-radius:10px}.sc__p{position:relative;display:block;aspect-ratio:16/9;border-radius:10px;overflow:hidden;background:#232327;box-shadow:0 0 0 0 #efefef;transition:box-shadow .15s}.sc__p :is(img,video){position:absolute;inset:0;width:100%;height:100%;object-fit:cover}.sc__c:not(:disabled):hover .sc__p{box-shadow:0 0 0 2px #efefef}.sc__p em{position:absolute;right:8px;bottom:8px;z-index:1;padding:0 6px;border-radius:6px;background:#000c;font-style:normal;font-size:12.5px;line-height:20px}
.sc__c b{display:block;margin-top:10px;font-weight:500;line-height:1.35;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.sc__c small{display:block;margin-top:2px;color:#a3a3a3;font-size:14px;line-height:1.4;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.sc__c small .ok{color:#57d3a0}.sc__c:disabled{cursor:default}.sc__c:disabled :is(.sc__p,b){opacity:.45}
.sc__say{grid-column:1/-1;margin:0;color:#c4c4c4}
@media(max-width:820px){dialog.pc.pick{width:calc(100vw - 24px)}.sc__g{grid-template-columns:repeat(2,minmax(0,1fr));gap:18px 12px;padding:18px}.sc__c b{font-size:15px}.sc__c small{font-size:12.5px}}@media(max-width:520px){.pick .pc__h{flex-wrap:wrap;padding-top:10px;padding-bottom:12px}.sc__q{order:3;width:100%}}`;
  let token = "";
  try { token = localStorage.getItem("echo_site_token") || ""; } catch { /* private window */ }
  const signIn = () => { location.href = "/signin?next=/clips?show=1"; };
  const call = async (method, path, b) => {
    try {
      const r = await fetch(path, { method, headers: { "content-type": "application/json", authorization: "Bearer " + token }, body: b ? JSON.stringify(b) : undefined });
      const x = await r.json().catch(() => ({}));
      if (r.status === 401) { try { localStorage.removeItem("echo_site_token"); } catch { /* fine */ } signIn(); }
      return r.ok ? { x } : { no: x.error || "That didn't work. Try again in a moment.", need: x.need };
    } catch { return { no: "Couldn't reach echoclip.link. Try again in a moment." }; }
  };
  // why a link can't be shown to everybody, "" = it can
  const why = (l) => (l.hidden ? "Taken down by a moderator" : l.locked ? "Taken off by a moderator" : l.password ? "It has a password" : l.max_views ? "It has a number of views" : "");
  const day = (t) => new Date(t * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "short" });
  const card = (l) => `<button class="sc__c" type="button" data-id="${esc(l.id)}"${why(l) ? " disabled" : ""}><span class="sc__p">${l.thumb && !l.hidden ? `<img src="/s/${esc(l.id)}.jpg" alt="" loading="lazy">` : ""}${l.dur ? `<em>${len(l.dur)}</em>` : ""}</span><b data-raw>${esc(l.title)}</b><small>${why(l) ? esc(why(l)) : `${l.public ? '<span class="ok">On the page</span>' : esc(l.game || day(l.created))}${l.expires ? ` · link until ${day(l.expires)}` : ""}`}</small></button>`;
  async function open() {
    if (!token) return signIn();
    if (document.querySelector("dialog.pc[open]")) return;
    if (!document.getElementById("sc-css")) { const s = document.createElement("style"); s.id = "sc-css"; s.textContent = CSS; document.head.append(s); }
    const d = echoPostWindow("Post a clip");
    d.classList.add("pick");
    d.innerHTML = `<div class="pc__h"><h3>Post a clip</h3><span class="sp"></span><button class="pc__x" type="button" aria-label="Close"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12 M18 6L6 18"/></svg></button></div><div class="sc__g"><p class="sc__say">Loading…</p></div>`;
    const head = d.querySelector(".pc__h"), g = d.querySelector(".sc__g");
    let changed = false, busy = false;
    d.addEventListener("close", () => { if (changed) location.replace(`/clips?sort=new&t=${Date.now()}`); });   // past the copy the browser keeps of the page
    head.querySelector("button").onclick = () => d.close();
    d.addEventListener("click", (e) => { if (e.target === d && !busy) d.close(); });
    d.showModal();
    const r = await call("GET", "/my/links"), say = g.querySelector(".sc__say");
    if (r.no) { say.textContent = r.no; return; }
    const links = r.x.links.slice().sort((a, b) => b.created - a.created), mine = [...new Set(links.map((l) => l.game).filter(Boolean))];
    if (!links.length) { say.textContent = "You have no share links yet. In Echo, pick a clip and press Share link, then come back here."; return; }
    let q = "";
    const draw = () => { const l = links.filter((x) => !q || `${x.title} ${x.game}`.toLowerCase().includes(q)); g.innerHTML = l.map(card).join("") || '<p class="sc__say">No clip matches that.</p>'; };
    if (links.length > 9) {
      const i = document.createElement("input");
      i.className = "sc__q"; i.type = "search"; i.placeholder = "Search your clips"; i.setAttribute("aria-label", "Search your clips");
      i.oninput = () => { q = i.value.trim().toLowerCase(); draw(); };
      head.querySelector(".pc__x").before(i);
    }
    draw();
    g.onclick = async (e) => {
      const b = e.target.closest(".sc__c"), l = b && links.find((x) => x.id === b.dataset.id);
      if (!l || busy) return;
      busy = true;
      const at = g.scrollTop, posting = !l.public;
      const x = await echoPost({ clip: l, call, post: posting, host: d, from: b.querySelector(".sc__p"), mine });
      if (x.saved) { changed = true; Object.assign(l, x.saved); }
      if (x.shut) return;
      // posted: to the clip's own page, where the likes and comments will be
      if (posting && x.saved) { changed = false; location.href = `/s/${l.name || l.id}?${Date.now()}`; return; }
      echoPostGrow(d, x.form.querySelector(".pc__v"), () => { x.form.remove(); d.classList.add("pick"); head.hidden = g.hidden = false; draw(); g.scrollTop = at; const c = g.querySelector(`[data-id="${l.id}"]`); if (c) c.focus({ preventScroll: true }); return c && c.querySelector(".sc__p"); });
      busy = false;
    };
  }
  document.addEventListener("click", (e) => {
    const a = e.target.closest && e.target.closest("[data-show]");
    if (!a || e.ctrlKey || e.metaKey || e.shiftKey || e.button) return;
    e.preventDefault(); open();
  });
  if (new URLSearchParams(location.search).has("show")) { history.replaceState(null, "", "/clips"); open(); }
})();
