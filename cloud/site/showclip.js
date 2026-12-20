// "Show a clip" on the Community page: a list of my own share links, each with one button that puts the clip on the page or
// takes it off again. Signed out it goes to the sign-in page and comes back here with the list open.
(() => {
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const len = (d) => (d ? `${Math.floor(d / 60)}:${String(Math.round(d % 60)).padStart(2, "0")}` : "");
  const CSS = `dialog.sc{margin:auto;width:min(640px,calc(100vw - 32px));padding:0;max-height:min(760px,calc(100dvh - 48px));overflow:hidden;border-radius:20px;border:1px solid #ffffff1f;background:#151515;color:#efefef;color-scheme:dark;font:16px/1.5 "Host Grotesk",system-ui,sans-serif}dialog.sc[open]{display:flex;flex-direction:column}dialog.sc::backdrop{background:#000b}
.sc button{border-radius:99px;border:1px solid transparent;background:var(--p-action,#6a4cf5);color:#fff;font:inherit;font-weight:500;white-space:nowrap;cursor:pointer}.sc button:focus-visible{outline:2px solid #a996ff;outline-offset:2px}.sc h3{font-size:21px;font-weight:500;letter-spacing:-.02em;line-height:1.25}
.sc header{display:flex;gap:16px;align-items:flex-start;padding:24px 24px 18px}.sc header h3{margin:0 0 6px}.sc header p{margin:0;color:#c4c4c4;font-size:15px}.sc header button{flex:none;width:40px;min-height:40px;margin:-6px -6px 0 auto;padding:0;border-radius:10px;background:none;color:#c4c4c4;font-size:22px;line-height:1}.sc header button:hover{background:#ffffff12;color:#efefef}
.sc ul{list-style:none;margin:0;padding:0 24px;overflow:auto;border-top:1px solid #ffffff14}.sc li{display:grid;grid-template-columns:112px minmax(0,1fr) auto;gap:14px;align-items:center;padding:12px 0;border-bottom:1px solid #ffffff14}.sc li:last-child{border:0}
.sc .p{position:relative;display:block;aspect-ratio:16/9;border-radius:8px;overflow:hidden;background:#232327}.sc .p img{width:100%;height:100%;object-fit:cover;display:block}.sc .p em{position:absolute;right:5px;bottom:5px;padding:0 5px;border-radius:5px;background:#000c;font-style:normal;font-size:12px;line-height:18px}
.sc li b{display:block;font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.sc li small{display:block;color:#a3a3a3;font-size:13.5px;line-height:1.4}.sc li small.bad{color:#ff8b84}
.sc li button{flex:none;min-height:40px;min-width:92px;padding:0 16px;font-size:15px}.sc li button.on{background:none;border-color:#ffffff33;color:#c4c4c4}.sc li button:disabled{opacity:.5;cursor:default}
.sc .say{margin:0;padding:18px 24px 26px;color:#c4c4c4;border-top:1px solid #ffffff14}.sc .say a{color:#efefef}
.sc footer{display:flex;gap:14px;align-items:center;padding:14px 24px;border-top:1px solid #ffffff14;color:#c4c4c4;font-size:15px}.sc footer[hidden]{display:none}.sc footer button{flex:none;margin-left:auto;min-height:40px;padding:0 20px}
@media(max-width:560px){.sc li{grid-template-columns:84px minmax(0,1fr) auto;gap:10px}.sc li button{min-width:76px;padding:0 12px}.sc header,.sc .say{padding-left:18px;padding-right:18px}.sc ul{padding:0 18px}}`;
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
  const row = (l) => `<li data-id="${esc(l.id)}"><span class="p">${l.thumb && !l.hidden ? `<img src="/s/${esc(l.id)}.jpg" alt="" loading="lazy">` : ""}${l.dur ? `<em>${len(l.dur)}</em>` : ""}</span><span><b>${esc(l.title)}</b><small>${esc([l.game, why(l), l.expires && !why(l) ? `link until ${new Date(l.expires * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "short" })}` : ""].filter(Boolean).join(" · "))}</small></span><button type="button"${l.public ? ' class="on"' : ""}${why(l) && !l.public ? " disabled" : ""}>${l.public ? "Take off" : "Show"}</button></li>`;
  async function open() {
    if (!token) return signIn();
    if (document.querySelector("dialog.sc[open]")) return;
    if (!document.getElementById("sc-css")) { const s = document.createElement("style"); s.id = "sc-css"; s.textContent = CSS; document.head.append(s); }
    const d = document.createElement("dialog");
    d.className = "sc"; d.setAttribute("aria-label", "Show a clip");
    d.innerHTML = `<header><div><h3>Show a clip on the Community page</h3><p>Everybody can watch it there, with your name next to it. You can take it off again whenever you want.</p></div><button type="button" aria-label="Close">×</button></header><p class="say">Loading your links.</p><footer hidden><span>It's on the page.</span><button type="button">Done</button></footer>`;
    document.body.append(d);
    let changed = false;
    const end = () => { setTimeout(() => d.remove(), 220); if (changed) location.replace(`/clips?sort=new&t=${Date.now()}`); };   // past the copy the browser keeps of the page
    d.addEventListener("close", end);
    d.querySelector("header button").onclick = d.querySelector("footer button").onclick = () => d.close();
    d.addEventListener("click", (e) => { if (e.target === d) d.close(); });
    d.showModal();
    const r = await call("GET", "/my/links"), say = d.querySelector(".say");
    if (r.no) { say.textContent = r.no; return; }
    const links = r.x.links.slice().sort((a, b) => b.created - a.created);
    if (!links.length) { say.innerHTML = "You have no share links yet. In Echo, pick a clip and press Share link, then come back here."; return; }
    const ul = document.createElement("ul");
    ul.innerHTML = links.map(row).join("");
    say.replaceWith(ul);
    ul.onclick = async (e) => {
      const b = e.target.closest("button"), li = b && b.closest("li"), l = li && links.find((x) => x.id === li.dataset.id);
      if (!l) return;
      b.disabled = true;
      const w = await echoWrite(call, "/my/public", { id: l.id, public: !l.public });
      if (w.no !== undefined) { b.disabled = false; if (w.no) { const s = li.querySelector("small"); s.className = "bad"; s.textContent = w.no; } return; }
      changed = true; l.public = w.x.public;
      li.outerHTML = row(l);
      const f = d.querySelector("footer"); f.hidden = false; f.querySelector("span").textContent = l.public ? "It's on the page." : "It's off the page.";
    };
  }
  document.addEventListener("click", (e) => {
    const a = e.target.closest && e.target.closest("[data-show]");
    if (!a || e.ctrlKey || e.metaKey || e.shiftKey || e.button) return;
    e.preventDefault(); open();
  });
  if (new URLSearchParams(location.search).has("show")) { history.replaceState(null, "", "/clips"); open(); }
})();
