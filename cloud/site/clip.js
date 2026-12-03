// A clip's page: like, copy the link, follow, comments. Everything else is in the clip's "more" menu (report; for the owner
// the Community page and comments; for moderators their part, added by account.js).
(() => {
  const box = document.querySelector(".player[data-id]");
  if (!box) return;
  const id = box.dataset.id, $ = (x) => document.getElementById(x);
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const GEM = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 4h10l4 5-9 11L3 9z M3 9h18 M12 20L8.5 9 10 4 M12 20l3.5-11L14 4"/></svg>';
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

  // ----- the "more" menu -----
  const FLAG = "M6 21V4 M6 5c4-2.5 8 2 12 0v8.5c-4 2-8-2.5-12 0";
  const more = $("more") && window.echoMenu ? echoMenu($("more")) : null;
  if (more) more.part("safe", { items: [{ label: "Report this clip", icon: FLAG, href: `/report?s=${id}` }] });

  // ----- the owner: where the clip stands is one more word in the line under the title; the switches are in the menu -----
  function own() {
    if (!x || !x.owner || !more) return;
    more.part("safe", null);
    const fa = document.querySelector(".tx .fa");
    if (fa && !fa.querySelector(".st")) fa.insertAdjacentHTML("beforeend", `${fa.textContent.trim() ? " · " : ""}<span class="st"></span>`);
    const st = fa && fa.querySelector(".st");
    if (st) { st.textContent = x.public ? "On the Community page" : x.locked ? "Taken off the Community page" : x.gate ? "Private link" : "Only people with the link"; st.classList.toggle("bad", !!x.locked); }
    const say = (t) => { more.note("own", `<b class="bad">${esc(t)}</b>`); more.open(true); };
    more.part("own", { title: "Your clip", note: x.locked ? "A moderator took it off the Community page. The link keeps working. Questions: support@echoclip.link" : x.gate ? "With a password or a number of views it can't be on the Community page." : "", items: [
      !x.locked && !x.gate && { label: x.public ? "Take it off the Community page" : "Show on the Community page", icon: x.public ? "M5 12h14" : "M12 5v14 M5 12h14", act: async () => {
        const r = await write("/my/public", { id, public: !x.public });
        if (r.no !== undefined) { if (r.no) say(r.no); return; }
        location.replace(location.pathname + "?" + Date.now());   // past the copy the browser keeps of the page
      } },
      x.public && { label: "Comments", icon: "M5 5h14a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-5l-4 3v-3H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z", check: !!x.talk, act: async (b) => {
        const on = !x.talk;
        b.setAttribute("aria-checked", String(on));
        const r = await call("POST", "/my/public", { id, talk: on });
        if (r.no) { b.setAttribute("aria-checked", String(!on)); say(r.no); } else { x.talk = on; own(); draw(); }
      } },
      { label: "Name, password and numbers", icon: "M4 20h4L19 9l-4-4L4 16z M14 6l4 4", href: "/links" },
    ] });
  }

  // ----- comments -----
  const face = (b) => (b.avatar ? `<img class="fc" src="${esc(b.avatar)}" alt="">` : `<i class="fc" style="background:${/^#[0-9a-f]{6}$/i.test(b.color) ? b.color : "#7c5cff"}">${esc(b.name[0].toUpperCase())}</i>`);
  const one = (c, deep) => `<div class="c" data-c="${c.id}"><a href="/u/${esc(c.by.handle)}" tabindex="-1" aria-hidden="true">${face(c.by)}</a><div><div class="t"><a href="/u/${esc(c.by.handle)}">${esc(c.by.name)}</a>${c.by.team ? `<span class="bd tm" title="Echo team">${SHIELD}</span>` : ""}${c.by.sup ? `<span class="bd" title="Echo Premium">${GEM}</span>` : ""}${c.by.owner ? "<em>made this clip</em>" : ""}<span>${ago(c.at)}</span></div>
      <p>${esc(c.text)}</p>${c.hidden ? `<p class="off">Taken down by a moderator: ${esc(c.hidden)}. Only you see this. Wrong? support@echoclip.link</p>` : ""}
      <div class="a">${c.hidden ? "" : `<button data-a="like"${c.liked ? ' class="on"' : ""}>${c.liked ? "Liked" : "Like"}${c.likes ? ` · ${c.likes}` : ""}</button><button data-a="answer">Answer</button>`}<button data-a="more" class="mb--flat" aria-label="More for this comment"><svg viewBox="0 0 24 24" aria-hidden="true" style="stroke-width:3"><path d="M5 12h.1 M12 12h.1 M19 12h.1"/></svg></button></div>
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
    if (!token && a !== "answer" && a !== "more") return signIn();
    if (a === "like") {
      const r = await call("POST", `/c/${c.id}/like`, { on: !c.liked });
      if (!r.no) { c.liked = !c.liked; c.likes += c.liked ? 1 : -1; draw(); }
    } else if (a === "answer") {
      if (!token) return signIn();
      const an = el.querySelector(".an");
      if (an.firstChild) { an.innerHTML = ""; return; }
      an.innerHTML = form(c.id, `Answer ${esc(c.by.name)}`);
      wire(an.firstChild); an.querySelector("textarea").focus();
    } else if (a === "more") commentMenu(b, c);
  }
  // a comment's menu: delete (mine, or on my clip), block (on my clip), report, and for moderators hide
  function commentMenu(b, c) {
    const m = echoMenu(b), fail = (r) => { if (r.no) { m.note("main", `<b class="bad">${esc(r.no)}</b>`); m.open(true); } };
    m.part("main", { items: [
      (c.mine || x.owner) && { label: "Delete", icon: "M3 6h18 M8 6V4h8v2 M19 6l-1 14H6L5 6", danger: true, act: async () => {
        if (await ask("Delete this comment?", c.mine ? "It's gone for everybody, answers to it too." : `${esc(c.by.name)}'s comment is gone for everybody, answers to it too.`, ["Cancel", "Delete"]) !== 1) return;
        const r = await call("POST", `/c/${c.id}/remove`); r.no ? fail(r) : load();
      } },
    ] });
    m.part("safe", { items: [
      !c.mine && x.owner && !c.by.team && token && { label: `Block ${c.by.name}`, icon: "M5.6 5.6l12.8 12.8 M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18z", act: async () => {
        if (await ask(`Block ${c.by.name}?`, "They can't like or comment on your clips anymore and stop following you. You can undo it on their profile page.", ["Cancel", "Block"]) !== 1) return;
        fail(await call("POST", "/block", { handle: c.by.handle }));
      } },
      !c.mine && { label: "Report", icon: FLAG, href: `/report?c=${c.id}` },
    ] });
    if (me && me.level && !c.mine) m.part("mod", { title: "Moderation", items: [{ label: "Hide this comment…", icon: "M3 3l18 18 M10.6 5.1A10 10 0 0 1 12 5c6.5 0 10 7 10 7a17 17 0 0 1-3.2 4.2 M6.6 6.6A17 17 0 0 0 2 12s3.5 7 10 7a9.6 9.6 0 0 0 5.4-1.6 M9.9 9.9a3 3 0 0 0 4.2 4.2", danger: true, act: async () => {
      const { kit } = await import("/modkit.js");
      kit({ token, level: me.level }).ACT.hidec(String(c.id), load);
    } }] });
    m.open(true);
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
