// An album (/a/<id>) in the browser: adding my clips, taking them off, and for the one who made it its name, password, picture and
// deleting it. On My links (/links) the list of my albums. What is allowed is decided by the server (src/album.js).
(() => {
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  let token = "";
  try { token = localStorage.getItem("echo_site_token") || ""; } catch { /* private window */ }
  const api = async (method, path, b) => {
    try {
      const r = await fetch(path, { method, headers: { "content-type": "application/json", authorization: "Bearer " + token }, body: b ? JSON.stringify(b) : undefined });
      const x = await r.json().catch(() => ({}));
      if (r.status === 401) { echoSignedOut(); return { no: "" }; }
      return r.ok ? { x } : { no: x.error || "That didn't work. Try again in a moment." };
    } catch { return { no: "Couldn't reach echoclip.link. Try again in a moment." }; }
  };
  const ic = (d) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg>`;
  const X = "M6 6l12 12 M18 6L6 18", OK = "M5 12.5l4.5 4.5L19 7.5";
  const many = (n, a, b) => `${n} ${n === 1 ? a : b}`;
  const len = (d) => (d ? `${Math.floor(d / 60)}:${String(Math.round(d % 60)).padStart(2, "0")}` : "");
  const CSS = `dialog.aw{flex-direction:column;margin:auto;width:min(860px,calc(100vw - 32px));max-width:none;max-height:calc(100dvh - 32px);padding:0;overflow:hidden;border:1px solid #ffffff1f;border-radius:20px;background:#151515;color:#efefef;color-scheme:dark;font:16px/1.5 "Host Grotesk",system-ui,sans-serif}
dialog.aw[open]{display:flex}dialog.aw.sm{width:min(560px,calc(100vw - 32px))}dialog.aw::backdrop{background:#000a}
.aw__h{display:flex;align-items:center;gap:14px;flex:none;min-height:68px;padding:0 16px 0 24px;border-bottom:1px solid #ffffff14}.aw__h h3{flex:1;margin:0;font-size:20px;font-weight:500;letter-spacing:-.02em}
.aw button{font:inherit;cursor:pointer}.aw :focus-visible{outline:2px solid #a996ff;outline-offset:2px}.aw svg{width:20px;height:20px;fill:none;stroke:currentColor;stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round}
.aw__x{display:grid;place-items:center;width:40px;height:40px;padding:0;border:0;border-radius:10px;background:none;color:#c4c4c4}.aw__x:hover{background:#ffffff12;color:#efefef}
.aw__in{flex:1;min-height:0;overflow:auto;scrollbar-width:thin;scrollbar-color:#ffffff40 transparent;padding:20px 24px}.aw__go{display:flex;align-items:center;gap:12px;flex:none;padding:14px 24px;border-top:1px solid #ffffff14}.aw__go p{flex:1;margin:0;color:#a3a3a3;font-size:15px}.aw p.bad,.aw .bad{color:#ff8b84}
.aw__b{min-height:44px;padding:0 22px;border:0;border-radius:999px;background:var(--p-action,#4c57f6);color:#fff;font-weight:500;transition:background-color .15s}.aw__b:hover{background:color-mix(in srgb,var(--p-action,#4c57f6) 91%,#fff)}.aw__b:disabled{opacity:.45;cursor:default}.aw__b.no{background:none;color:#ff8b84;padding:0 14px}.aw__b.no:hover{background:#ff8b8414}
.aw__g{display:grid;grid-template-columns:repeat(auto-fill,minmax(180px,1fr));gap:18px 14px}
.aw__c{position:relative;display:block;padding:0;border:0;background:none;color:inherit;text-align:left;min-width:0}.aw__c>span:first-child{position:relative;display:block;aspect-ratio:16/9;border-radius:10px;overflow:hidden;background:#232327;box-shadow:0 0 0 1px #ffffff1f;outline:2px solid transparent;outline-offset:2px;transition:outline-color .12s}
.aw__c:hover>span:first-child{outline-color:#ffffff40}.aw__c[aria-pressed=true]>span:first-child{outline-color:var(--p-accent,#7c5cff)}.aw__c img{width:100%;height:100%;object-fit:cover;display:block}.aw__c em{position:absolute;right:6px;bottom:6px;padding:0 6px;border-radius:6px;background:#000c;color:#fff;font-family:inherit;font-size:12.5px;font-weight:500;line-height:20px;font-style:normal}
.aw__c i{position:absolute;left:8px;top:8px;display:none;place-items:center;width:26px;height:26px;border-radius:50%;background:var(--p-accent,#7c5cff);color:#fff}.aw__c i svg{width:16px;height:16px;stroke-width:2.4}.aw__c[aria-pressed=true] i,.aw__c:disabled i{display:grid}.aw__c:disabled{cursor:default;opacity:.55}.aw__c:disabled i{background:#3a3a42}
.aw__c b,.aw__c small{display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.aw__c b{margin-top:8px;font-weight:500;font-size:15px}.aw__c small{color:#a3a3a3;font-size:14px}
.aw__f{display:grid;gap:22px}.aw__f label,.aw__f fieldset{display:grid;gap:8px;margin:0;padding:0;border:0;font-weight:500;font-size:15px}.aw__f legend{padding:0;margin-bottom:8px}.aw__f small{font-weight:400;color:#a3a3a3;font-size:14px}.aw__f input:not([type=checkbox]){box-sizing:border-box;width:100%;height:48px;padding:0 14px;border:1px solid #ffffff26;border-radius:10px;background:#0d0d0f;color:#efefef;font:inherit;font-weight:400;font-size:16px}.aw__f input:disabled{opacity:.5}
.aw__f .sw{display:flex;align-items:center;justify-content:space-between;gap:16px;cursor:pointer}.aw__f .sw span{display:grid;gap:2px}.aw__f .sw input{flex:none;appearance:none;width:40px;height:22px;margin:0;border-radius:6px;background:#ffffff1a;position:relative;cursor:pointer;transition:background-color .15s}.aw__f .sw input::after{content:"";position:absolute;left:3px;top:3px;width:16px;height:16px;border-radius:6px;background:#fff;transition:transform .15s}.aw__f .sw input:checked{background:var(--p-accent,#7c5cff)}.aw__f .sw input:checked::after{transform:translateX(18px)}
.aw__p{display:grid;grid-template-columns:repeat(auto-fill,minmax(112px,1fr));grid-auto-rows:max-content;gap:10px;max-height:216px;overflow:auto;padding:3px;margin:-3px;scrollbar-width:thin;scrollbar-color:#ffffff40 transparent}.aw__p button{aspect-ratio:16/9;min-width:0;padding:0;border:0;border-radius:10px;overflow:hidden;background:#232327;color:#c4c4c4;font-size:14px;outline:2px solid transparent;outline-offset:1px}.aw__p button:hover{outline-color:#ffffff40}.aw__p button[aria-pressed=true]{outline-color:var(--p-accent,#7c5cff)}.aw__p img{width:100%;height:100%;object-fit:cover;display:block}.aw__p button:disabled{opacity:.5;cursor:default}
.aw__pr{margin:0;padding:12px 14px;border-radius:10px;background:#ffffff0d;font-size:15px;color:#c4c4c4}.aw__pr a{color:#efefef}
@media(max-width:560px){.aw__g{grid-template-columns:1fr 1fr}.aw__in{padding:16px}.aw__go{padding:12px 16px;flex-wrap:wrap}}@media(prefers-reduced-motion:reduce){.aw *{transition:none!important}}`;
  const win = (title, cls = "") => {
    if (!document.getElementById("aw-css")) { const s = document.createElement("style"); s.id = "aw-css"; s.textContent = CSS; document.head.append(s); }
    const d = document.createElement("dialog");
    d.className = "aw" + cls; d.setAttribute("aria-label", title);
    d.innerHTML = `<div class="aw__h"><h3>${esc(title)}</h3><button class="aw__x" type="button" aria-label="Close" title="Close">${ic(X)}</button></div><div class="aw__in"></div><div class="aw__go"><p role="status"></p></div>`;
    d.querySelector(".aw__x").onclick = () => d.close();
    d.addEventListener("click", (e) => { if (e.target === d) d.close(); });
    d.addEventListener("close", () => setTimeout(() => d.remove(), 200));
    document.body.append(d); d.showModal();
    const p = d.querySelector(".aw__go p");
    return { d, body: d.querySelector(".aw__in"), foot: d.querySelector(".aw__go"), say: (t, bad) => { p.textContent = t; p.className = bad ? "bad" : ""; } };
  };
  const button = (text, cls = "") => { const b = document.createElement("button"); b.type = "button"; b.className = "aw__b" + cls; b.textContent = text; return b; };

  // ----- My links: my albums -----
  const host = document.getElementById("lk-albums");
  if (host && token) (async () => {
    const r = await api("GET", "/my/albums");
    if (r.no !== undefined) return;
    host.innerHTML = `<div class="lk-ah"><div><h2>Albums</h2><p class="fine">One link for the clips of a whole evening. Friends with an Echo account can add theirs.</p></div><button type="button">New album</button></div>${r.x.albums.length ? `<div class="lk-al">${r.x.albums.map((a) =>
      `<a href="/a/${esc(a.id)}"><b data-raw>${esc(a.name)}</b><small>${a.hidden ? "Taken down" : many(a.n, "clip", "clips")}${a.password ? " · Password" : ""}</small></a>`).join("")}</div>` : ""}`;
    host.hidden = false;
    const b = host.querySelector("button");
    b.onclick = async () => {
      b.disabled = true;
      const n = await api("POST", "/my/album/new", { clips: [] });
      b.disabled = false;
      if (n.no !== undefined) { if (n.no) echoTell(b, n.no); return; }
      location.href = `/a/${n.x.id}#add`;
    };
  })();

  // ----- the page of an album -----
  const page = document.querySelector("main[data-album]");
  if (!page) return;
  const id = page.dataset.album, go = (a) => page.querySelector(`[data-a="${a}"]`);
  let me = null;
  const load = async () => { const r = await api("GET", `/my/album?id=${id}`); if (r.no === undefined) me = r.x; return r; };

  go("copy").onclick = async (e) => {
    const b = e.currentTarget, was = b.innerHTML;
    try { await navigator.clipboard.writeText(`${location.origin}/a/${id}`); } catch { echoTell(b, "Your browser didn't let Echo copy. Copy the address at the top instead."); return; }
    b.innerHTML = `${ic(OK)}Copied`; setTimeout(() => { b.innerHTML = was; }, 1600);
  };
  go("add").onclick = async (e) => {
    const b = e.currentTarget;
    if (!token) { location.href = "/signin?next=" + encodeURIComponent(`/a/${id}#add`); return; }
    b.disabled = true;
    const r = await load();
    b.disabled = false;
    if (r.no !== undefined) { if (r.no) echoTell(b, r.no); return; }
    if (me.why) { echoTell(b, me.why); return; }
    pick();
  };
  function pick() {
    const w = win("Add your clips"), chosen = new Set(), add = button("Add");
    add.disabled = true; w.foot.append(add);
    if (!me.links.length) {
      w.body.innerHTML = '<p>You have no share links yet. Share a clip in Echo first, then it shows here.</p><p>No Echo yet? <a href="/download?via=album">Get Echo, it\'s free</a></p><p><small>Links with a password or a number of views can\'t be on an album.</small></p>';
      add.remove(); return;
    }
    w.body.innerHTML = `<div class="aw__g">${me.links.map((l) => `<button class="aw__c" type="button" data-id="${esc(l.id)}" aria-pressed="false"${l.on ? " disabled title=\"Already on this album\"" : ""}><span>${l.thumb ? `<img src="/s/${esc(l.id)}.jpg" alt="" loading="lazy">` : ""}<i>${ic(OK)}</i>${l.dur ? `<em>${len(l.dur)}</em>` : ""}</span><b data-raw>${esc(l.title)}</b><small data-raw>${esc(l.game)}</small></button>`).join("")}</div>`;
    w.say("Pick the clips that belong here.");
    w.body.onclick = (e) => {
      const c = e.target.closest(".aw__c");
      if (!c || c.disabled) return;
      const on = !chosen.has(c.dataset.id);
      if (on) chosen.add(c.dataset.id); else chosen.delete(c.dataset.id);
      c.setAttribute("aria-pressed", String(on));
      add.disabled = !chosen.size; add.textContent = chosen.size ? `Add ${many(chosen.size, "clip", "clips")}` : "Add";
    };
    add.onclick = async () => {
      add.disabled = true;
      const r = await api("POST", "/my/album/add", { id, clips: [...chosen] });
      if (r.no !== undefined) { w.say(r.no, true); add.disabled = false; return; }
      fresh();
    };
  }
  // drawn by the server, so the cards look the same for everybody
  const fresh = () => { history.replaceState(null, "", `/a/${id}`); location.reload(); };

  function mark() {
    if (me.own) go("edit").hidden = false;
    page.querySelectorAll(".al-c").forEach((c) => {
      if (!me.own && !me.mine.includes(c.dataset.clip)) return;
      const x = document.createElement("button");
      x.type = "button"; x.className = "al-x"; x.title = "Take off this album"; x.setAttribute("aria-label", x.title); x.innerHTML = ic(X);
      x.onclick = async () => {
        x.disabled = true;
        const r = await api("POST", "/my/album/out", { id, clip: c.dataset.clip });
        if (r.no !== undefined) { x.disabled = false; if (r.no) echoTell(x, r.no); return; }
        if (page.querySelectorAll(".al-c").length < 2) return fresh();
        c.remove();
        const n = page.querySelectorAll(".al-c").length, line = page.querySelector(".al-by span");
        line.textContent = many(n, "clip", "clips");
      };
      c.append(x);
    });
  }
  go("edit").onclick = () => {
    const w = win("Edit the album", " sm"), P = me.premium, pics = [...page.querySelectorAll(".al-c")].filter((c) => c.querySelector(".th img")).map((c) => c.dataset.clip);
    let head = me.head;
    w.body.innerHTML = `<form class="aw__f"><label>Name<input name="name" maxlength="60" autocomplete="off" value="${esc(me.name)}" placeholder="${esc(me.given)}"${P || me.name ? "" : " disabled"}></label>
<label>Password<input name="pw" type="text" maxlength="64" autocomplete="off" spellcheck="false" placeholder="${me.password ? "A new password" : "None"}"${P ? "" : " disabled"}>${me.password ? "<small>People who opened the album stay in for up to 6 hours, until you set a new one.</small>" : ""}</label>
${me.password ? '<label class="sw"><span>Take the password off</span><input type="checkbox" name="nopw"></label>' : ""}
${pics.length ? `<fieldset><legend>Picture on top</legend><div class="aw__p"><button type="button" data-h="" aria-pressed="${!head}">None</button>${pics.map((p) => `<button type="button" data-h="${esc(p)}" aria-pressed="${p === head}"${P || p === head ? "" : " disabled"}><img src="/s/${esc(p)}.jpg" alt="" loading="lazy"></button>`).join("")}</div></fieldset>` : ""}
<label class="sw"><span>Others can add clips<small>Everybody with the link and an Echo account</small></span><input type="checkbox" name="open"${me.open ? " checked" : ""}></label>
${P ? "" : '<p class="aw__pr">A name, a password and a picture on top are part of Echo Premium. <a href="/pricing">See Echo Premium</a></p>'}</form>`;
    const f = w.body.querySelector("form"), save = button("Save"), end = button("Delete album", " no");
    w.foot.prepend(end); w.foot.append(save);
    f.onclick = (e) => { const b = e.target.closest("[data-h]"); if (!b || b.disabled) return; head = b.dataset.h; f.querySelectorAll("[data-h]").forEach((x) => x.setAttribute("aria-pressed", String(x === b))); };
    f.onsubmit = (e) => { e.preventDefault(); save.click(); };
    save.onclick = async () => {
      const el = f.elements, want = { id, open: el.open.checked };
      if (el.name.value.trim() !== me.name) want.name = el.name.value;
      if (head !== me.head) want.head = head;
      if (el.pw.value) want.password = el.pw.value; else if (el.nopw && el.nopw.checked) want.password = "";
      save.disabled = true;
      const r = await api("POST", "/my/album/set", want);
      save.disabled = false;
      if (r.no !== undefined) { w.say(r.no, true); return; }
      fresh();
    };
    end.onclick = async () => {
      w.d.close();
      if ((await echoAsk("Delete this album?", "The link stops working. The clips and their own links stay.", ["Keep it", "Delete"])) !== 1) return;
      const r = await api("POST", "/my/album/end", { id });
      if (r.no !== undefined) { if (r.no) echoTell(go("edit"), r.no); return; }
      location.href = "/links";
    };
  };
  if (token) load().then((r) => { if (r.no !== undefined) return; mark(); if (location.hash === "#add" && !me.why) pick(); });
})();
