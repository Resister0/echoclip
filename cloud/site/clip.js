// A clip's page: like, copy the link, follow, comments, and for the owner whether it's on the Clips page.
(() => {
  const box = document.querySelector(".player[data-id]");
  if (!box) return;
  const id = box.dataset.id, $ = (x) => document.getElementById(x);
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const HEART = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 20S4 15.2 4 9.6A4.3 4.3 0 0 1 12 7.3a4.3 4.3 0 0 1 8 2.3C20 15.2 12 20 12 20z"/></svg>';
  const SHIELD = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3l7 3v5c0 4.6-3 8.3-7 10-4-1.7-7-5.4-7-10V6z"/></svg>';
  let me = null, api = null, x = null, token = "", newest = true;
  try { token = localStorage.getItem("echo_site_token") || ""; } catch { /* private window */ }
  const signIn = () => { location.href = "/signin?next=" + encodeURIComponent(location.pathname); };
  const ago = (t) => { const d = Math.max(0, Date.now() / 1000 - t), n = (v, w) => `${Math.floor(v)} ${w}${Math.floor(v) === 1 ? "" : "s"} ago`;
    return d < 60 ? "just now" : d < 3600 ? n(d / 60, "minute") : d < 86400 ? n(d / 3600, "hour") : d < 30 * 86400 ? n(d / 86400, "day") : new Date(t * 1000).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" }); };
  async function call(method, path, b) {
    try {
      const r = await fetch(path, { method, headers: { "content-type": "application/json", ...(token ? { authorization: "Bearer " + token } : {}) }, body: b ? JSON.stringify(b) : undefined });
      const y = await r.json().catch(() => ({}));
      return r.ok ? { y } : { no: y.error || "That didn't work. Try again in a moment.", need: y.need, status: r.status };
    } catch { return { no: "Couldn't reach echoclip.link. Try again in a moment." }; }
  }

  const write = (path, b) => echoWrite(call, path, b), ask = echoAsk;

  // ----- copy -----
  $("cp").onclick = async () => {
    const t = $("cp").querySelector("span");
    try { await navigator.clipboard.writeText($("cp").dataset.u); t.textContent = "Copied"; } catch { t.textContent = "Couldn't copy"; }
    setTimeout(() => { t.textContent = "Copy link"; }, 1600);
  };

  // ----- like -----
  const li = $("li");
  const heart = () => { if (!li || !x) return; li.classList.toggle("on", x.liked); li.setAttribute("aria-pressed", String(!!x.liked)); li.querySelector("span").textContent = x.likes || "Like"; li.setAttribute("aria-label", `Like, ${x.likes} so far`); };
  if (li) li.onclick = async () => {
    if (!token) return signIn();
    if (!x) return;
    const on = !x.liked;
    x.liked = on; x.likes += on ? 1 : -1; heart();
    const r = await call("POST", `/s/${id}/like`, { on });
    if (r.no) { x.liked = !on; x.likes += on ? -1 : 1; } else { x.likes = r.y.likes; x.liked = r.y.liked; }
    heart();
  };

  // ----- follow -----
  const fo = $("fo");
  let follows = false;
  const showFollow = () => { fo.textContent = follows ? "Following" : "Follow"; fo.classList.toggle("on", follows); fo.setAttribute("aria-pressed", String(follows)); };
  if (fo) {
    if (!token) fo.hidden = false;
    fo.onclick = async () => {
      if (!token) return signIn();
      const r = await call("POST", "/follow", { handle: fo.dataset.h, on: !follows });
      if (!r.no) { follows = !follows; showFollow(); }
    };
  }

  // ----- the owner -----
  function own() {
    const o = $("own");
    if (!o || !x || !x.owner) return;
    o.hidden = false; o.className = "own";
    o.innerHTML = x.public ? `<p><b>On the Clips page</b>Everybody can find it, like it and comment.</p><label class="sw"><input type="checkbox" id="tk"${x.talk ? " checked" : ""}>Comments</label><button class="btn" id="pb">Take it off</button>`
      : x.locked ? `<p><b>Off the Clips page</b>A moderator took it off. Questions: support@echoclip.link. The link keeps working.</p>`
      : x.gate ? `<p><b>Private link</b>It has a password or a number of views, so it can't be on the Clips page.</p><a class="btn" href="/links">My links</a>`
      : `<p><b>Only people with the link see this clip</b>Put it on the Clips page and everybody can find it, like it and comment.</p><button class="btn p" id="pb">Show on the Clips page</button>`;
    const pb = $("pb"), tk = $("tk"), say = (t) => { const p = o.querySelector("p"); p.lastChild.textContent = t; };
    if (pb) pb.onclick = async () => {
      pb.disabled = true;
      const r = await write("/my/public", { id, public: !x.public });
      pb.disabled = false;
      if (r.no !== undefined) { if (r.no) say(r.no); return; }
      location.replace(location.pathname + "?" + Date.now());   // past the copy the browser keeps of the page
    };
    if (tk) tk.onchange = async () => {
      const r = await call("POST", "/my/public", { id, talk: tk.checked });
      if (r.no) { tk.checked = !tk.checked; say(r.no); } else { x.talk = tk.checked; load(); }
    };
  }

  // ----- comments -----
  const face = (b) => (b.avatar ? `<img class="fc" src="${esc(b.avatar)}" alt="">` : `<i class="fc" style="background:${/^#[0-9a-f]{6}$/i.test(b.color) ? b.color : "#7c5cff"}">${esc(b.name[0].toUpperCase())}</i>`);
  const one = (c, deep) => `<div class="c" data-c="${c.id}"><a href="/u/${esc(c.by.handle)}" tabindex="-1" aria-hidden="true">${face(c.by)}</a><div><div class="t"><a href="/u/${esc(c.by.handle)}">${esc(c.by.name)}</a>${c.by.team ? `<span class="bd tm" title="Echo team">${SHIELD}</span>` : ""}${c.by.sup ? `<span class="bd" title="Supporter">${HEART}</span>` : ""}${c.by.owner ? "<em>made this clip</em>" : ""}<span>${ago(c.at)}</span></div>
      <p>${esc(c.text)}</p>${c.hidden ? `<p class="off">Taken down by a moderator: ${esc(c.hidden)}. Only you see this. Wrong? support@echoclip.link</p>` : ""}
      <div class="a">${c.hidden ? "" : `<button data-a="like"${c.liked ? ' class="on"' : ""}>${c.liked ? "Liked" : "Like"}${c.likes ? ` · ${c.likes}` : ""}</button><button data-a="answer">Answer</button>`}${c.mine || x.owner ? `<button data-a="del">Delete</button>` : ""}${!c.mine && x.owner && !c.by.team ? `<button data-a="block">Block</button>` : ""}${c.mine ? "" : `<a href="/report?c=${c.id}">Report</a>`}${me && me.level && !c.mine ? `<button data-a="hide" class="red">Hide</button>` : ""}</div>
      <div class="an"></div>${deep ? "" : (x.comments.filter((k) => k.parent === c.id).sort((a, b) => a.at - b.at)).map((k) => one(k, true)).join("")}</div></div>`;
  const form = (parent, hint) => `<form class="say" data-p="${parent}"><textarea maxlength="500" rows="1" placeholder="${hint}" aria-label="${hint}"></textarea><div class="er" role="alert"></div><div class="r"><small>${parent ? "" : "Be nice. No links."}</small>${parent ? '<button class="btn" type="button" data-x>Cancel</button>' : ""}<button class="btn p" type="submit">${parent ? "Answer" : "Comment"}</button></div></form>`;
  function draw() {
    const t = $("talk");
    if (!t || !x) return;
    if (!x.talk) { t.innerHTML = `<h2>Comments</h2><p class="fa">Comments are off for this clip.</p>`; return; }
    const tops = x.comments.filter((c) => !c.parent || !x.comments.some((k) => k.id === c.parent)).sort((a, b) => (newest ? b.at - a.at || b.id - a.id : b.likes - a.likes || b.at - a.at)), n = x.comments.filter((c) => !c.hidden).length;
    const open = t.querySelector(".say textarea"), kept = open ? open.value : "";
    t.innerHTML = `<h2>Comments<small>${n || ""}</small>${tops.length > 2 ? `<button id="so" title="Change the order">${newest ? "Newest first" : "Most liked first"}</button>` : ""}</h2>${token ? form(0, "Write a comment") : `<p class="fa"><a href="/signin?next=${encodeURIComponent(location.pathname)}">Sign in</a> to write a comment.</p>`}<div>${tops.map((c) => one(c)).join("") || (token ? `<p class="fa">No comments yet.</p>` : "")}</div>`;
    const f = t.querySelector(".say textarea"); if (f) f.value = kept;
    const so = $("so"); if (so) so.onclick = () => { newest = !newest; draw(); };
    t.querySelectorAll("form.say").forEach(wire);
    t.querySelectorAll("[data-a]").forEach((b) => b.onclick = () => act(b));
  }
  function wire(f) {
    const ta = f.querySelector("textarea"), er = f.querySelector(".er"), cancel = f.querySelector("[data-x]");
    if (cancel) cancel.onclick = () => f.remove();
    ta.onkeydown = (e) => { if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) f.requestSubmit(); };
    f.onsubmit = async (e) => {
      e.preventDefault();
      const b = f.querySelector("[type=submit]");
      b.disabled = true; er.textContent = "";
      const r = await write(`/s/${id}/comment`, { text: ta.value, parent: Number(f.dataset.p) });
      b.disabled = false;
      if (r.no !== undefined) { er.textContent = r.no; return; }
      ta.value = "";
      load();
    };
  }
  async function act(b) {
    const el = b.closest(".c"), c = x.comments.find((k) => String(k.id) === el.dataset.c), a = b.dataset.a;
    if (!token && a !== "answer") return signIn();
    if (a === "like") {
      const r = await call("POST", `/c/${c.id}/like`, { on: !c.liked });
      if (!r.no) { c.liked = !c.liked; c.likes += c.liked ? 1 : -1; draw(); }
    } else if (a === "answer") {
      if (!token) return signIn();
      const an = el.querySelector(".an");
      if (an.firstChild) { an.innerHTML = ""; return; }
      an.innerHTML = form(c.id, `Answer ${esc(c.by.name)}`);
      wire(an.firstChild); an.querySelector("textarea").focus();
    } else if (a === "del") {
      // the second press does it
      if (b.dataset.sure) { const r = await call("POST", `/c/${c.id}/remove`); if (r.no) b.textContent = r.no; else load(); }
      else { b.dataset.sure = "1"; b.textContent = "Delete it?"; b.classList.add("red"); setTimeout(() => { if (b.isConnected) { delete b.dataset.sure; b.textContent = "Delete"; b.classList.remove("red"); } }, 4000); }
    } else if (a === "block") {
      const i = await ask(`Block ${c.by.name}?`, "They can't like or comment on your clips anymore and stop following you. You can undo it on their profile page.", ["Cancel", "Block"]);
      if (i === 1) { const r = await call("POST", "/block", { handle: c.by.handle }); b.textContent = r.no || "Blocked"; b.disabled = true; }
    } else if (a === "hide") {
      const { kit } = await import("/modkit.js");
      kit({ token, level: me.level }).ACT.hidec(String(c.id), load);
    }
  }

  async function load() {
    if (!box.dataset.public && !token) return;
    const r = await call("GET", `/s/${id}/talk`);
    if (r.no) return;
    x = r.y;
    heart(); own(); draw();
  }
  document.addEventListener("echo-account", (e) => {
    me = e.detail.me; api = e.detail.api;
    if (fo && me.handle !== fo.dataset.h) api("GET", "/account?u=" + encodeURIComponent(fo.dataset.h)).then((r) => { if (r.ok) { follows = !!r.x.follows; fo.hidden = false; showFollow(); } }).catch(() => {});
    if (x && me.level) draw();
  });
  load();
})();
