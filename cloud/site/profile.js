// echoclip.link/u/<name>: "Follow" (signed in on the site it follows right here, else it opens the sign-in page) and the
// page's "more" menu: copy the link, block, report. Moderators get their part from account.js.
// account.js is put in by site.js and often answers before a deferred page script runs: it keeps its answer, and this
// hands it over, so a refresh shows "Following" again (20 Dec 2026: it stayed "Follow" after every refresh)
window.echoOnAccount = window.echoOnAccount || ((fn) => { if (window.echoAccount) queueMicrotask(() => fn({ detail: window.echoAccount })); else document.addEventListener("echo-account", fn); });
(() => {
  const b = document.getElementById("fbtn");
  if (!b) return;
  // back from the Customise page: the page as it was before the save isn't shown again (customize.js renew)
  if (window.addEventListener) window.addEventListener("pageshow", (e) => {
    let saved = 0;
    try { saved = Number(localStorage.getItem("echo_page_saved")) || 0; } catch { /* private window */ }
    if (e.persisted && saved > performance.timeOrigin) location.reload();
  });
  let api = null, on = false;
  const FLAG = "M6 21V4 M6 5c4-2.5 8 2 12 0v8.5c-4 2-8-2.5-12 0", h = b.dataset.h;
  const more = document.getElementById("more") && window.echoMenu ? echoMenu(document.getElementById("more")) : null;
  const copy = { label: "Copy the link to this page", icon: "M10 14a4 4 0 0 0 5.66 0l3-3a4 4 0 0 0-5.66-5.66l-1 1 M14 10a4 4 0 0 0-5.66 0l-3 3a4 4 0 0 0 5.66 5.66l1-1", act: async () => {
    try { await navigator.clipboard.writeText(`${location.origin}/u/${h}`); more.note("main", "<b>Copied.</b>"); } catch { more.note("main", `<b class="bad">Couldn't copy.</b>`); }
    more.open(true); setTimeout(() => more.note("main", ""), 1600);
  } };
  const report = { label: "Report this profile", icon: FLAG, href: `/report?u=${h}` };
  if (more) { more.part("main", { items: [copy] }); more.part("safe", { items: [report] }); }
  echoOnAccount((e) => {
    const { me } = e.detail;
    // my own page: Customise instead of Follow
    if (me.handle === b.dataset.h) { if (b.isConnected) mine(); return; }
    api = e.detail.api; on = !!me.follows; memo(on); show();
    block(!!me.blocked);
  });
  const count = document.querySelector("#fl b");   // the followers number (it stands last, next to Follow)
  const show = (moved) => { if (window.echoFollowFx) window.echoFollowFx(b, on, moved); else { b.textContent = on ? "Following" : "Follow"; b.setAttribute("aria-pressed", String(on)); } };
  // signed in: the last answer draws at once - my own page gets Customise, a page I follow says Following - so the
  // button doesn't show the signed-out "Follow" first on every page change; the account answer then confirms it
  const memo = (set) => { try { const s = new Set(JSON.parse(localStorage.getItem("echo_site_follows") || "[]")); if (set !== undefined) { if (set) s.add(h); else s.delete(h); localStorage.setItem("echo_site_follows", JSON.stringify([...s].slice(-500))); } return s.has(h); } catch { return false; } };
  const mine = () => { const a = document.createElement("a"); a.className = b.className; a.dataset.h = b.dataset.h; a.href = "/customize"; a.textContent = "Customise"; a.style.cssText = "display:inline-flex;align-items:center;text-decoration:none"; b.replaceWith(a); if (more) more.part("safe", null); };
  try {
    const last = localStorage.getItem("echo_site_token") && JSON.parse(localStorage.getItem("echo_site_me_last") || "null");
    if (last && last.handle === h) mine(); else if (last && memo()) { on = true; show(); }
  } catch { /* the account answer draws it */ }
  // blocked people can't like or comment on my clips
  function block(is) {
    if (!more) return;
    const name = document.querySelector("h1") ? document.querySelector("h1").textContent : "@" + h;
    more.part("safe", { items: [{ label: is ? `Unblock ${name}` : `Block ${name}`, icon: "M5.6 5.6l12.8 12.8 M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18z", act: async () => {
      if (!is && await echoAsk(`Block ${name}?`, "They can't like or comment on your clips or your wall anymore and stop following you. You can undo it here.", ["Cancel", "Block"]) !== 1) return;
      const r = await api("POST", "/block", { handle: h, on: !is }).catch(() => ({ ok: false }));
      if (r.status === 401) return window.echoSignedOut();
      // blocking ends the following in both directions on the server, so the button and the number say so too
      if (r.ok) { block(!is); if (!is && on) { step(false); memo(false); } } else { more.note("safe", `<b class="bad">That didn't work. Try again in a moment.</b>`); more.open(true); }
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
  // the game and sort buttons over the clips open their menu; a click outside or Esc closes it
  const dds = [...document.querySelectorAll(".dd")], shut = () => dds.forEach((d) => { d.querySelector(".ddm").hidden = true; d.querySelector(".ddb").setAttribute("aria-expanded", "false"); });
  dds.forEach((d) => d.querySelector(".ddb").addEventListener("click", (e) => {
    e.stopPropagation();
    const m = d.querySelector(".ddm"), was = !m.hidden;
    shut();
    if (!was) { m.hidden = false; d.querySelector(".ddb").setAttribute("aria-expanded", "true"); }
  }));
  document.addEventListener("click", (e) => { if (!e.target.closest(".ddm")) shut(); });
  document.addEventListener("keydown", (e) => { if (e.key === "Escape") shut(); });
  const grid = document.getElementById("clips"), cards = grid ? [...grid.querySelectorAll(".cc")] : [];
  cards.forEach((c, i) => { c.dataset.i = i; c.dataset.flow = "clip" + i; });
  const redo = (fn) => (window.echoFlow ? echoFlow(() => cards, fn) : fn());
  // not every clip is on the page (60 at a time): a game or an order then asks the server, which covers them all
  const srv = !!grid && (grid.hasAttribute("data-srv") || !!document.querySelector("a[data-more]"));
  // the list for that game or order comes in place of the one there; the address keeps it for a reload or a link
  const ask = async (k, v) => {
    const u = new URL(location.href);
    if (v && v !== "new") u.searchParams.set(k, v); else u.searchParams.delete(k);
    u.searchParams.delete("p"); u.hash = "";
    const f = new URL(u); f.searchParams.set("part", "clips");
    try {
      const r = await fetch(f, { credentials: "same-origin" });
      if (!r.ok) throw new Error(String(r.status));
      const doc = new DOMParser().parseFromString(await r.text(), "text/html");
      const now = [...doc.querySelectorAll("#clips .cc")];
      now.forEach((c, i) => { c.dataset.i = i; c.dataset.flow = "clip" + i; });
      redo(() => { cards.splice(0).forEach((c) => c.remove()); now.forEach((c) => { cards.push(c); grid.append(c); }); });
      const old = document.querySelector("a[data-more]"), next = doc.querySelector("a[data-more]");
      if (old) old.remove();
      if (next) grid.after(next);
      history.replaceState(null, "", u);
    } catch { location.assign(u); }
  };
  // More clips: the next 60 come in under the ones there
  document.addEventListener("click", async (e) => {
    const a = e.target.closest("a[data-more]");
    if (!a || e.ctrlKey || e.metaKey || e.shiftKey) return;
    e.preventDefault();
    if (a.classList.contains("busy")) return;
    a.classList.add("busy");
    try {
      const u = new URL(a.href); u.searchParams.set("part", "clips"); u.hash = "";
      const r = await fetch(u, { credentials: "same-origin" });
      if (!r.ok) throw new Error(String(r.status));
      const doc = new DOMParser().parseFromString(await r.text(), "text/html");
      doc.querySelectorAll("#clips .cc").forEach((c) => { c.dataset.i = cards.length; c.dataset.flow = "clip" + cards.length; cards.push(c); grid.append(c); });
      const next = doc.querySelector("a[data-more]");
      if (next) a.replaceWith(next); else a.remove();
    } catch { location.assign(a.href); }
  });
  // the clips of one game; the button then shows that game
  const gm = document.getElementById("gm"), gmb = document.getElementById("gmb"), pad = gmb && gmb.querySelector(".ddl").innerHTML;
  if (gm) gm.onclick = (e) => {
    const g = e.target.closest("button");
    if (!g) return;
    if (srv) ask("g", g.dataset.g);
    gm.querySelectorAll("button").forEach((x) => x.classList.toggle("on", x === g));
    if (gmb) gmb.classList.toggle("on", !!g.dataset.g);
    const pic = g.querySelector("img, i");
    if (gmb) gmb.querySelector(".ddl").innerHTML = g.dataset.g ? (pic ? pic.outerHTML : "") + `<span>${g.dataset.g.replace(/&/g, "&amp;").replace(/</g, "&lt;")}</span>` : pad;
    shut();
    if (!srv) redo(() => cards.forEach((c) => { c.hidden = !!g.dataset.g && c.dataset.g !== g.dataset.g; }));
  };
  // a game the address asked for shows on the game button too
  const picked = gm && [...gm.querySelectorAll("button.on")].find((b) => b.dataset.g);
  if (picked && gmb) { const pic = picked.querySelector("img, i"); gmb.classList.add("on"); gmb.querySelector(".ddl").innerHTML = (pic ? pic.outerHTML : "") + `<span>${picked.dataset.g.replace(/&/g, "&amp;").replace(/</g, "&lt;")}</span>`; }
  // newest (the order the page came in), oldest, most liked, most viewed
  const srt = document.getElementById("srt");
  if (srt) srt.onclick = (e) => {
    const b = e.target.closest("button");
    if (!b) return;
    srt.querySelectorAll("button").forEach((x) => x.classList.toggle("on", x === b));
    shut();
    if (srv) return ask("s", b.dataset.s);
    const k = b.dataset.s, by = { new: (c) => +c.dataset.i, old: (c) => -c.dataset.i, likes: (c) => -c.dataset.l, views: (c) => -c.dataset.v }[k];
    redo(() => [...cards].sort((x, y) => by(x) - by(y) || x.dataset.i - y.dataset.i).forEach((c) => grid.append(c)));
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
        if (r.status === 401 && method === "POST" && token) window.echoSignedOut();   // the session ended
        return r.ok ? { y } : { no: y.error || "That didn't work. Try again in a moment.", need: y.need, status: r.status };
      } catch { return { no: "Couldn't reach echoclip.link. Try again in a moment." }; }
    };
    const path = `/u/${wall.dataset.h}/wall`;
    // a failed load said nothing and left the wall empty under its title: it says so now, with a retry
    const load = async () => {
      const r = await call("GET", path);
      if (!r.no) return talk.show(r.y);
      wall.innerHTML = `<h2>Wall</h2><p class="fa">Couldn't load the wall. <button type="button" class="btn">Try again</button></p>`;
      wall.querySelector("button").onclick = load;
      console.log("wall", r.status || "", r.no);
    };
    const talk = echoTalk({ el: wall, call, token, post: path, hash: "#wall", title: "Wall", ownerWord: "owner", sendWord: "Post",
      hint: "Write something on the wall", where: "on the wall", emptyText: "Nothing here yet. Say hi.", bareText: "Nothing here yet.", offText: "The wall is closed.",
      closedText: `Only people @${wall.dataset.h} follows can write here.`, reload: load });
    echoOnAccount((e) => talk.setMe(e.detail.me));
    load();
  }
  // follow or not, with the followers number next to it
  function step(to) {
    on = to; show(true);
    if (count && /^\d+$/.test(count.textContent)) {
      const c = Math.max(0, Number(count.textContent) + (on ? 1 : -1));
      if (window.echoRollFx) window.echoRollFx(count, c, on); else count.textContent = c;
      // the number's column keeps its widest width, so "followers" -> "follower" doesn't shift the row
      const col = count.parentElement, w = col.offsetWidth;
      count.nextSibling.textContent = c === 1 ? "follower" : "followers";
      col.style.minWidth = Math.max(w, col.offsetWidth) + "px";
    }
  }
  b.addEventListener("click", async () => {
    let token = "";
    try { token = localStorage.getItem("echo_site_token") || ""; } catch { /* private window */ }
    // not signed in: sign in first, then back here to press Follow (following lives on the site, not in the app)
    if (!token) { location.href = "/signin?next=" + encodeURIComponent(location.pathname); return; }
    const want = !on;
    b.disabled = true;
    if (!api) {
      // signed in, but who I am didn't come yet: ask again. The sign-in page would only send me straight back here
      const who = await (window.echoAccountAgain ? window.echoAccountAgain() : Promise.reject(new Error("no account.js"))).catch(() => undefined);
      await 0;   // the answer draws the button first (echoOnAccount above)
      if (!api) {
        b.disabled = false;
        if (who === null) window.echoSignedOut(); else if (b.isConnected) window.echoTell(b, "Couldn't reach echoclip.link. Try again in a moment.");
        return;
      }
    }
    if (on === want) { b.disabled = false; return; }   // it was so already
    // it changes at once (followfx.js) and goes back if the server says no
    step(want);
    const r = await api("POST", "/follow", { handle: h, on }).catch(() => ({ ok: false }));
    b.disabled = false;
    if (r.status === 401) return window.echoSignedOut();
    if (r.ok) return memo(on);
    step(!want);
    window.echoTell(b, (r.x && r.x.error) || "That didn't work. Try again in a moment.");
  });
})();

// The follower count opens who follows this page: only people who chose to show up in follower lists (Settings > Privacy),
// the others are counted below the names. Asked when it's opened, never kept.
(() => {
  // 21 Dec 2026: on my own page Follow is already Customise here (drawn from the last answer), so the handle is read
  // from either - with only #fbtn my own follower count did nothing
  const btn = document.getElementById("fl"), h = (document.getElementById("fbtn") || document.querySelector('a[href="/customize"][data-h]'))?.dataset.h;
  if (!btn || !h) return;
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const X = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>';
  let me = null;
  echoOnAccount((e) => { me = e.detail.me; });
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
    const rows = l.people.map((x) => `<li><a href="/u/${esc(x.handle)}">${x.avatar ? `<img src="${esc(x.avatar)}" alt="" loading="lazy">` : `<span class="fav" style="background:${esc(x.color)}">${esc((x.name || "?")[0].toUpperCase())}</span>`}<span data-raw><b>${esc(x.name)}</b><small>@${esc(x.handle)}</small></span></a></li>`).join("");
    if (rows) p.insertAdjacentHTML("beforebegin", `<ul>${rows}</ul>`);
    const more = l.hidden ? `${l.people.length ? "And " : ""}${l.hidden} ${l.people.length ? "more" : (l.hidden === 1 ? "person" : "people")} who keep${l.hidden === 1 ? "s" : ""} it private.` : (l.people.length ? "" : "Nobody follows this page yet.");
    // a signed-in visitor who isn't in lists yet sees where to change that
    const self = me && me.handle && !me.inlists ? ` <a href="/settings">Show yourself in follower lists</a>` : "";
    p.innerHTML = esc(more) + (me && me.handle && me.handle !== h ? self : "");
    if (!l.people.length && !l.hidden) {
      p.className = "none";
      p.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 11a3 3 0 1 0 0-6 3 3 0 0 0 0 6z M3.5 19a5.5 5.5 0 0 1 11 0 M16 5.3a3 3 0 0 1 0 5.5 M17.3 13.8a5.5 5.5 0 0 1 3.2 5.2"/></svg><b>No followers yet</b><span>Nobody follows this page yet.</span>`;
    }
    if (!p.innerHTML) p.remove();
  });
})();

// The song (21 Dec 2026): it plays by itself when the profile opens, unless the visitor turned that off in Settings
// (this browser). Browsers allow sound only after a click on the page: then it starts with the first one. Off: nothing
// loads until the visitor presses play. The volume slider is the visitor's, remembered, and starts at 60.
// Spotify's player can't be started or turned down from the page, so a Spotify song always waits for its own play button.
(() => {
  const row = document.querySelector(".song");
  if (!row) return;
  const store = (k, v) => { try { if (v === undefined) return localStorage.getItem(k); localStorage.setItem(k, v); } catch { /* private window */ } return null; };
  // paused in Customise's preview: it stays quiet there when a save draws the preview again
  const pv = new URLSearchParams(location.search).has("preview");
  const quiet = (v) => { try { if (!pv) return false; if (v !== undefined) sessionStorage.setItem("echo_song_pv", v ? "1" : "0"); return sessionStorage.getItem("echo_song_pv") === "1"; } catch { return false; } };
  const auto = store("echo_song_auto") !== "0" && !quiet();
  const kept = Number(store("echo_song_vol"));
  let vol = store("echo_song_vol") !== null && kept >= 0 && kept <= 100 ? kept : 60, before = vol || 60;
  const name = row.querySelector("b").textContent, frame = row.dataset.frame || "";
  const site = row.dataset.file ? "file" : /youtube/.test(frame) ? "yt" : /soundcloud/.test(frame) ? "sc" : "sp";
  const SVG = (d, fill) => `<svg viewBox="0 0 24 24" aria-hidden="true"${fill ? "" : ' fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"'}><path d="${d}"/></svg>`;
  const ICON = { play: SVG("M8.7 5.5v13l11-6.5z", 1), pause: SVG("M7 5h3.5v14H7zM13.5 5H17v14h-3.5z", 1) };
  let send = () => {}, started = false;
  // ears hear loudness on a curve: the slider's 60 plays at about a third (0.36), the same for every kind of song
  const gain = () => (vol / 100) ** 2;

  // the volume like Echo's own player (player.js): VOL (click = mute / back) and ten slanted ticks, the % over them
  const ticks = `<svg viewBox="0 0 71 12" width="71" height="12" aria-hidden="true">${Array.from({ length: 10 }, (_, i) => `<path d="M${i * 7 + 3.9} 0H${i * 7 + 7.9}L${i * 7 + 4} 12H${i * 7}Z"/>`).join("")}</svg>`;
  const volBox = () => {
    const w = document.createElement("div");
    w.className = "song__vol";
    w.innerHTML = `<button type="button" class="song__lbl">Vol</button><span class="song__tk" role="slider" tabindex="0" aria-label="Volume" aria-valuemin="0" aria-valuemax="100">${ticks}<span class="song__tip"></span></span>`;
    const btn = w.querySelector("button"), tk = w.querySelector(".song__tk"), tip = w.querySelector(".song__tip");
    const show = () => {
      tk.querySelectorAll("path").forEach((p, i) => p.classList.toggle("on", i < Math.round(vol / 10)));
      tk.setAttribute("aria-valuenow", String(vol));
      tip.textContent = vol ? `${vol} %` : "Muted";
      btn.textContent = vol ? "Vol" : "Muted";
      btn.setAttribute("aria-label", vol ? "Mute" : "Sound on");
    };
    const set = (v) => { vol = Math.min(100, Math.max(0, Math.round(v / 10) * 10)); if (vol) before = vol; store("echo_song_vol", String(vol)); show(); send("vol"); };
    tk.addEventListener("pointerdown", (e) => {
      const at = (ev) => { const r = tk.getBoundingClientRect(); set(Math.min(1, Math.max(0, (ev.clientX - r.left) / r.width)) * 100 + 4); };
      if (e.button === 0) e.preventDefault();   // the same as the seek line: no selection, no browser drag
      getSelection()?.removeAllRanges();
      try { tk.setPointerCapture(e.pointerId); } catch { /* fine without */ }
      at(e);
      const mv = (ev) => at(ev), up = () => { tk.removeEventListener("pointermove", mv); tk.removeEventListener("pointerup", up); tk.removeEventListener("pointercancel", up); };
      tk.addEventListener("pointermove", mv); tk.addEventListener("pointerup", up); tk.addEventListener("pointercancel", up);
    });
    tk.addEventListener("keydown", (e) => {
      if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
      e.preventDefault();
      set(vol + (e.key === "ArrowRight" ? 10 : -10));
    });
    btn.addEventListener("click", () => set(vol ? 0 : before));
    show();
    return w;
  };
  const clock = (s) => { s = Math.max(0, Math.floor(s || 0)); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`; };

  const open = (now) => {
    row.ondragstart = (e) => e.preventDefault();   // nothing in the player is dragged out as a picture
    if (site === "file") {
      // Echo's own player: play / pause, the name with a line to jump in, the volume
      const a = new Audio(row.dataset.file);
      a.preload = "auto";
      row.innerHTML = `<button type="button" class="song__b"></button><span class="song__mid"><span class="song__name"><b></b><span class="song__time"><b>0:00</b> <i>/</i> <span>0:00</span></span></span><span class="song__tl" role="slider" tabindex="0" aria-label="Position"><span class="song__track"><i></i></span><i class="song__knob"></i></span></span>`;
      row.querySelector("b").textContent = name;
      row.append(volBox());
      const b = row.querySelector(".song__b"), tl = row.querySelector(".song__tl"), done = tl.querySelector(".song__track i"), knob = tl.querySelector(".song__knob");
      const now = row.querySelector(".song__time b"), all = row.querySelector(".song__time span");
      const face = () => { b.innerHTML = a.paused ? ICON.play : ICON.pause; b.setAttribute("aria-label", `${a.paused ? "Play" : "Pause"} ${name}`); };
      send = () => { a.volume = gain(); };
      send();
      const draw = () => {
        const f = a.duration ? a.currentTime / a.duration : 0;
        done.style.transform = `scaleX(${f})`; knob.style.left = `${f * 100}%`;
        now.textContent = clock(a.currentTime); all.textContent = clock(a.duration);
      };
      a.addEventListener("play", () => { started = true; face(); });
      a.addEventListener("pause", face);
      a.addEventListener("timeupdate", draw);
      a.addEventListener("loadedmetadata", draw);
      b.addEventListener("click", () => { started = true; quiet(!a.paused); if (a.paused) a.play().catch(() => {}); else a.pause(); });
      tl.addEventListener("pointerdown", (e) => {
        const at = (ev) => { const r = tl.getBoundingClientRect(); if (a.duration) { a.currentTime = a.duration * Math.min(1, Math.max(0, (ev.clientX - r.left) / r.width)); draw(); } };
        // no text selection and no browser drag: after play / pause a press here could pick up selected text ("VOL")
        // and drag that instead, which cancelled the seek (21 Dec 2026)
        if (e.button === 0) e.preventDefault();
        getSelection()?.removeAllRanges();
        try { tl.setPointerCapture(e.pointerId); } catch { /* fine without */ }
        tl.classList.add("held"); at(e);
        const mv = (ev) => at(ev), up = () => { tl.classList.remove("held"); tl.removeEventListener("pointermove", mv); tl.removeEventListener("pointerup", up); tl.removeEventListener("pointercancel", up); };
        tl.addEventListener("pointermove", mv); tl.addEventListener("pointerup", up); tl.addEventListener("pointercancel", up);
      });
      tl.addEventListener("keydown", (e) => {
        if ((e.key === "ArrowRight" || e.key === "ArrowLeft") && a.duration) { e.preventDefault(); a.currentTime = Math.min(a.duration, Math.max(0, a.currentTime + (e.key === "ArrowRight" ? 5 : -5))); draw(); }
      });
      face();
      if (now) a.play().catch(() => {});
      return () => { if (!started) a.play().catch(() => {}); };
    }
    row.classList.add("on");
    const f = document.createElement("iframe"), h = Number(row.dataset.h) || 0;
    // YouTube and SoundCloud take orders from the page: volume, and play after the first click when sound was blocked
    f.src = site === "yt" ? `${frame}&enablejsapi=1&origin=${encodeURIComponent(location.origin)}` : frame;
    f.title = name; f.allow = "autoplay; encrypted-media"; f.referrerPolicy = "strict-origin-when-cross-origin";
    f.style.height = h ? `${h}px` : ""; if (!h) f.style.aspectRatio = "16 / 9";
    const top = document.createElement("div"), t = document.createElement("b");
    top.className = "song__top"; t.textContent = name;
    top.append(t);
    if (site !== "sp") top.append(volBox());
    row.replaceChildren(top, f);
    const to = site === "yt" ? "https://www.youtube-nocookie.com" : "https://w.soundcloud.com";
    const post = (m) => { try { f.contentWindow.postMessage(JSON.stringify(m), to); } catch { /* not loaded yet */ } };
    send = (what) => {
      if (site === "yt") post(what === "play" ? { event: "command", func: "playVideo", args: [] } : { event: "command", func: "setVolume", args: [Math.round(gain() * 100)] });
      else if (site === "sc") post(what === "play" ? { method: "play" } : { method: "setVolume", value: Math.round(gain() * 100) });
    };
    // the player says when it plays (so a later click doesn't start it again after the visitor paused it)
    addEventListener("message", (e) => {
      if (e.origin !== to || e.source !== f.contentWindow) return;
      let d; try { d = typeof e.data === "string" ? JSON.parse(e.data) : e.data; } catch { return; }
      if ((d && d.info && d.info.playerState === 1) || (d && d.method === "play")) started = true;
    });
    f.addEventListener("load", () => {
      if (site === "yt") post({ event: "listening", id: 1 });
      if (site === "sc") post({ method: "addEventListener", value: "play" });
      // the player takes orders once it's ready: say the volume a few times while it starts
      for (const ms of [0, 400, 1200, 2500]) setTimeout(() => send("vol"), ms);
    });
    return () => { if (!started) send("play"); };
  };

  if (auto && site !== "sp") {
    const kick = open(true);
    // sound was blocked until the visitor does something on the page: the first click or key starts it
    const first = (e) => { if (e.target.closest && e.target.closest(".song__vol, .song__b, .song__tl")) return; removeEventListener("pointerdown", first, true); removeEventListener("keydown", first, true); kick(); };
    addEventListener("pointerdown", first, true);
    addEventListener("keydown", first, true);
  } else {
    row.querySelector(".song__b").addEventListener("click", () => { quiet(false); open(true); }, { once: true });
  }
})();
