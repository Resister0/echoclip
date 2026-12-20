// echoclip.link/u/<name>: "Follow" (signed in on the site it follows right here, else it opens the sign-in page) and the
// page's "more" menu: copy the link, block, report. Moderators get their part from account.js.
(() => {
  const b = document.getElementById("fbtn");
  if (!b) return;
  let api = null, on = false;
  const FLAG = "M6 21V4 M6 5c4-2.5 8 2 12 0v8.5c-4 2-8-2.5-12 0", h = b.dataset.h;
  const more = document.getElementById("more") && window.echoMenu ? echoMenu(document.getElementById("more")) : null;
  const copy = { label: "Copy the link to this page", icon: "M10 14a4 4 0 0 0 5.66 0l3-3a4 4 0 0 0-5.66-5.66l-1 1 M14 10a4 4 0 0 0-5.66 0l-3 3a4 4 0 0 0 5.66 5.66l1-1", act: async () => {
    try { await navigator.clipboard.writeText(`${location.origin}/u/${h}`); more.note("main", "<b>Copied.</b>"); } catch { more.note("main", `<b class="bad">Couldn't copy.</b>`); }
    more.open(true); setTimeout(() => more.note("main", ""), 1600);
  } };
  const report = { label: "Report this profile", icon: FLAG, href: `/report?u=${h}` };
  if (more) { more.part("main", { items: [copy] }); more.part("safe", { items: [report] }); }
  document.addEventListener("echo-account", (e) => {
    const { me } = e.detail;
    // my own page: Customise instead of Follow
    if (me.handle === b.dataset.h) {
      const a = document.createElement("a");
      a.className = b.className; a.href = "/customize"; a.textContent = "Customise";
      a.style.cssText = "display:inline-flex;align-items:center;text-decoration:none";
      b.replaceWith(a);
      if (more) more.part("safe", null);
      return;
    }
    api = e.detail.api; on = !!me.follows; show();
    block(!!me.blocked);
  });
  const count = document.querySelector(".count b");   // the first number is the followers
  const show = () => { b.textContent = on ? "Following" : "Follow"; b.setAttribute("aria-pressed", String(on)); };
  // blocked people can't like or comment on my clips
  function block(is) {
    if (!more) return;
    const name = document.querySelector("h1") ? document.querySelector("h1").textContent : "@" + h;
    more.part("safe", { items: [{ label: is ? `Unblock ${name}` : `Block ${name}`, icon: "M5.6 5.6l12.8 12.8 M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18z", act: async () => {
      if (!is && await echoAsk(`Block ${name}?`, "They can't like or comment on your clips or your wall anymore and stop following you. You can undo it here.", ["Cancel", "Block"]) !== 1) return;
      const r = await api("POST", "/block", { handle: h, on: !is }).catch(() => ({ ok: false }));
      if (r.ok) block(!is); else { more.note("safe", `<b class="bad">That didn't work. Try again in a moment.</b>`); more.open(true); }
    } }, report] });
  }
  // the background loop: only on a wide screen and without reduced motion (phones keep the still picture: data and battery)
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const bgv = document.querySelector(".bgclip video[data-src]");
  if (bgv && !calm && matchMedia("(min-width: 900px)").matches) {
    bgv.src = bgv.dataset.src;
    // it only plays while it can be seen: scrolled past, the page has nothing to redraw behind the clips
    new IntersectionObserver(([e]) => (e.isIntersecting ? bgv.play().catch(() => {}) : bgv.pause())).observe(bgv);
  }
  // a moving profile picture stands still for reduced motion
  const avv = document.querySelector("video.av");
  if (avv && calm) { avv.removeAttribute("autoplay"); avv.pause(); }
  // a Top games tile shows that game's clips
  document.querySelectorAll(".gt[data-g]").forEach((t) => t.addEventListener("click", () => {
    const chip = [...document.querySelectorAll("#gm button")].find((x) => x.dataset.g === t.dataset.g);
    if (chip) chip.click();
  }));
  // the clips of one game
  const gm = document.getElementById("gm");
  if (gm) gm.onclick = (e) => {
    const g = e.target.closest("button");
    if (!g) return;
    gm.querySelectorAll("button").forEach((x) => x.classList.toggle("on", x === g));
    const cards = [...document.querySelectorAll("#clips .cc")], pick = () => cards.forEach((c) => { c.hidden = !!g.dataset.g && c.dataset.g !== g.dataset.g; });
    cards.forEach((c, i) => { c.dataset.flow = "clip" + i; });
    window.echoFlow ? echoFlow(() => cards, pick) : pick();
  };
  // the wall: comments on this page (talk.js; the owner turns it on under Customise)
  const wall = document.getElementById("wall");
  if (wall && window.echoTalk) {
    let token = "";
    try { token = localStorage.getItem("echo_site_token") || ""; } catch { /* private window */ }
    const call = async (method, path, body) => {
      try {
        const r = await fetch(path, { method, headers: { "content-type": "application/json", ...(token ? { authorization: "Bearer " + token } : {}) }, body: body ? JSON.stringify(body) : undefined });
        const y = await r.json().catch(() => ({}));
        return r.ok ? { y } : { no: y.error || "That didn't work. Try again in a moment.", need: y.need, status: r.status };
      } catch { return { no: "Couldn't reach echoclip.link. Try again in a moment." }; }
    };
    const path = `/u/${wall.dataset.h}/wall`;
    const load = async () => { const r = await call("GET", path); if (!r.no) talk.show(r.y); };
    const talk = echoTalk({ el: wall, call, token, post: path, hash: "#wall", title: "Wall", ownerWord: "owner", sendWord: "Post",
      hint: "Write something on the wall", where: "on the wall", emptyText: "Nothing here yet. Say hi.", offText: "The wall is closed.",
      closedText: `Only people @${wall.dataset.h} follows can write here.`, reload: load });
    document.addEventListener("echo-account", (e) => talk.setMe(e.detail.me));
    load();
  }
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
    // not signed in: sign in first, then back here to press Follow (following lives on the site, not in the app)
    location.href = "/signin?next=" + encodeURIComponent(location.pathname);
  });
})();

// The follower count opens who follows this page: only people who chose to show up in follower lists (Settings > Privacy),
// the others are counted below the names. Asked when it's opened, never kept.
(() => {
  const btn = document.getElementById("fl"), h = document.getElementById("fbtn")?.dataset.h;
  if (!btn || !h) return;
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const X = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>';
  let me = null;
  document.addEventListener("echo-account", (e) => { me = e.detail.me; });
  btn.addEventListener("click", async () => {
    const d = document.createElement("dialog");
    d.className = "fls";
    d.setAttribute("aria-label", "Followers");
    d.innerHTML = `<h3>Followers<button type="button" aria-label="Close">${X}</button></h3><p>Loading…</p>`;
    document.body.append(d);
    d.querySelector("h3 button").onclick = () => d.close();
    d.onclose = () => setTimeout(() => d.remove(), 220);
    d.addEventListener("click", (e) => { if (e.target === d) d.close(); });
    d.showModal();
    let l = null;
    try { const r = await fetch(`/u/${h}/followers`); if (r.ok) l = await r.json(); } catch { /* says so below */ }
    const p = d.querySelector("p");
    if (!l) { p.textContent = "Couldn't load the list. Try again in a moment."; return; }
    const rows = l.people.map((x) => `<li><a href="/u/${esc(x.handle)}">${x.avatar ? `<img src="${esc(x.avatar)}" alt="" loading="lazy">` : `<span class="fav" style="background:${esc(x.color)}">${esc((x.name || "?")[0].toUpperCase())}</span>`}<span><b>${esc(x.name)}</b><small>@${esc(x.handle)}</small></span></a></li>`).join("");
    if (rows) p.insertAdjacentHTML("beforebegin", `<ul>${rows}</ul>`);
    const more = l.hidden ? `${l.people.length ? "And " : ""}${l.hidden} ${l.people.length ? "more" : (l.hidden === 1 ? "person" : "people")} who keep${l.hidden === 1 ? "s" : ""} it private.` : (l.people.length ? "" : "Nobody follows this page yet.");
    // a signed-in visitor who isn't in lists yet sees where to change that
    const self = me && me.handle && !me.inlists ? ` <a href="/settings">Show yourself in follower lists</a>` : "";
    p.innerHTML = esc(more) + (me && me.handle && me.handle !== h ? self : "");
    if (!p.innerHTML) p.remove();
  });
})();

// The song: nothing loads until the visitor presses play. A link becomes its site's player, an uploaded song a plain player.
(() => {
  const row = document.querySelector(".song");
  if (!row) return;
  row.querySelector(".song__b").addEventListener("click", () => {
    const name = row.querySelector("b").textContent;
    if (row.dataset.file) {
      const a = document.createElement("audio");
      a.controls = true; a.autoplay = true; a.src = row.dataset.file; a.setAttribute("aria-label", name);
      // the plain player has no title of its own, so the name stays above it
      const t = document.createElement("b");
      t.textContent = name;
      row.replaceChildren(t, a);
    } else {
      const f = document.createElement("iframe"), h = Number(row.dataset.h) || 0;
      f.src = row.dataset.frame; f.title = name; f.allow = "autoplay; encrypted-media"; f.referrerPolicy = "strict-origin-when-cross-origin";
      f.style.height = h ? `${h}px` : ""; if (!h) f.style.aspectRatio = "16 / 9";
      row.replaceChildren(f);
    }
    row.classList.add("on");
  });
})();
