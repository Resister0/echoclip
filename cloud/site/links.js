// echoclip.link/links: the share links of the account that's signed in. Each row has the link to copy and one "more"
// menu (open, copy, Community page, comments, settings, stop sharing). Names, passwords, a number of views and the
// numbers are Echo Premium; without it the page shows the links and says what it would add.
(() => {
  const $ = (id) => document.getElementById(id), KEY = "echo_site_token";
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  let token = "";
  try { token = localStorage.getItem(KEY) || ""; } catch { /* private window */ }
  // ?clip=<id>: "Name, password and numbers" on a clip's page, so this one is wanted (also after signing in)
  const want = (new URLSearchParams(location.search).get("clip") || "").replace(/[^a-z0-9]/g, "");
  const signin = () => location.replace("/signin?next=" + encodeURIComponent(want ? "/links?clip=" + want : "/links"));
  if (!token) { signin(); return; }
  const api = async (method, path, b) => {
    try {
      const r = await fetch(path, { method, headers: { "content-type": "application/json", authorization: "Bearer " + token }, body: b ? JSON.stringify(b) : undefined });
      const x = await r.json().catch(() => ({}));
      if (r.status === 401) { try { localStorage.removeItem(KEY); } catch { /* fine */ } signin(); }
      return r.ok ? { x } : { no: x.error || "That didn't work. Try again in a moment.", need: x.need };
    } catch { return { no: "Couldn't reach echoclip.link. Try again in a moment." }; }
  };
  const IC = {
    copy: '<path d="M11 9h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-8a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2z M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/>',
    ok: '<path d="M5 12.5l4.5 4.5L19 7.5"/>',
    lock: '<path d="M6.5 11h11A1.5 1.5 0 0 1 19 12.5v7a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 5 19.5v-7A1.5 1.5 0 0 1 6.5 11z M8 11V7.5a4 4 0 0 1 8 0V11"/>',
    dots: '<path d="M5 12h.1 M12 12h.1 M19 12h.1" style="stroke-width:3"/>',
  };
  const svg = (k) => `<svg viewBox="0 0 24 24" aria-hidden="true">${IC[k]}</svg>`;
  const num = (n) => Number(n || 0).toLocaleString();
  const many = (n, one, more) => `${num(n)} ${n === 1 ? one : more}`;
  const day = (t) => new Date(t * 1000).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
  const len = (d) => (d ? `${Math.floor(d / 60)}:${String(Math.round(d % 60)).padStart(2, "0")}` : "");
  const addr = (l) => `${location.host}/s/${l.name || l.id}`;
  const FROM = { discord: "Discord", reddit: "Reddit", youtube: "YouTube", x: "X", twitch: "Twitch", tiktok: "TikTok", instagram: "Instagram", facebook: "Facebook", steam: "Steam", search: "A search engine", profile: "Your Echo profile", direct: "Opened directly or from an app", other: "Another site" };
  let links = [], premium = false, open = "";

  // the last 30 days as bars, the number on each when it's pointed at
  function chart(days) {
    const top = Math.max(1, ...days.map((d) => d.n)), sum = days.reduce((a, d) => a + d.n, 0);
    const name = (d) => new Date(d.day + "T12:00:00Z").toLocaleDateString(undefined, { day: "numeric", month: "short" });
    return `<figure class="lk-chart"><figcaption><b>${many(sum, "view", "views")}</b> in the last 30 days</figcaption>
      <div class="lk-bars" role="img" aria-label="Views per day, ${many(sum, "view", "views")} in 30 days">${days.map((d) => `<i style="--h:${d.n ? Math.max(6, Math.round(d.n / top * 100)) : 0}%" data-t="${esc(name(d))}: ${num(d.n)}"></i>`).join("")}</div>
      <div class="lk-axis"><span>${esc(name(days[0]))}</span><span>${esc(name(days[days.length - 1]))}</span></div></figure>`;
  }
  function from(list) {
    const sum = list.reduce((a, r) => a + r.n, 0);
    if (!sum) return "";
    return `<div class="lk-from"><h3>Where they came from</h3>${list.slice(0, 6).map((r) => `<p><span>${FROM[r.host] || FROM.other}</span><i style="--w:${Math.max(2, Math.round(r.n / sum * 100))}%"></i><b>${num(r.n)}</b></p>`).join("")}</div>`;
  }
  const state = (l) => [l.public ? `<span class="lk-tag pub">On the Community page</span>` : "", l.password ? `<span class="lk-tag">${svg("lock")}Password</span>` : "",
    l.max_views ? `<span class="lk-tag${l.opens >= l.max_views ? " bad" : ""}">${l.opens >= l.max_views ? "No views left" : `${num(l.max_views - l.opens)} of ${many(l.max_views, "view", "views")} left`}</span>` : "",
    l.hidden ? `<span class="lk-tag bad">Taken down</span>` : "", l.expires ? `<span class="lk-tag">Until ${day(l.expires)}</span>` : ""].join("");
  const row = (l) => `<article class="lk-row" data-id="${l.id}">
      <a class="lk-pic" href="/s/${esc(l.name || l.id)}" tabindex="-1" aria-hidden="true">${l.password || l.max_views ? svg("lock") : l.thumb && !l.hidden ? `<img src="/s/${l.id}.jpg" alt="" loading="lazy" width="320" height="180">` : ""}${l.dur ? `<em>${len(l.dur)}</em>` : ""}</a>
      <div class="lk-what"><h3><a data-raw href="/s/${esc(l.name || l.id)}">${esc(l.title)}</a></h3><p>${[l.game, day(l.created)].filter(Boolean).map(esc).join(" · ")}</p><div class="lk-tags">${state(l)}</div></div>
      <button class="lk-url" type="button" data-a="copy" title="Copy the link"><span>${esc(addr(l))}</span>${svg("copy")}</button>
      <p class="lk-n"><b>${num(l.views)}</b>${l.views === 1 ? "view" : "views"}</p>
      <button class="lk-more" type="button" aria-label="More for this link">${svg("dots")}</button>
      <div class="lk-box" hidden></div></article>`;
  // without Premium what's set can still be taken off
  const lock = (set) => (premium || set ? "" : " disabled");
  const wrap = (set) => (premium || set ? `<span class="lk-in">` : `<span class="lk-in shut" data-tip="Part of Echo Premium">`);
  const shutIc = (set) => (premium || set ? "" : svg("lock"));
  function box(l) {
    return `<form class="lk-form"><label>Name of the link${wrap(l.name)}<span>${esc(location.host)}/s/</span><input name="name" maxlength="40" value="${esc(l.name)}" placeholder="${esc(l.id)}" autocomplete="off" spellcheck="false"${lock(l.name)}>${shutIc(l.name)}</span><small>The old address keeps working too.</small></label>
      <label>Password${wrap()}<input name="password" type="text" maxlength="64" autocomplete="off" spellcheck="false" placeholder="${l.password ? "A new password" : "None"}"${lock()}>${shutIc()}</span>${l.password ? `<label class="lk-off"><input type="checkbox" name="nopw">Take the password off</label>` : "<small>Asked once per browser, then again after 6 hours.</small>"}</label>
      <label>Number of views${wrap(l.max_views)}<input name="views" type="number" min="0" max="10000" inputmode="numeric" value="${l.max_views || ""}" placeholder="No limit"${lock(l.max_views)}>${shutIc(l.max_views)}</span><small>${l.max_views ? `${many(l.opens, "view", "views")} used so far.` : "The link stops after that many."}${l.max_views && premium ? " A new number starts from 0." : ""}</small></label>
      <div class="lk-go">${premium || l.name || l.password || l.max_views ? `<button class="btn btn--primary" type="submit">Save</button>` : `<a class="btn btn--primary" href="/pricing">See Echo Premium</a>`}<button class="btn btn--secondary" type="button" data-a="close">Close</button><p class="lk-msg" role="status">${premium ? "" : l.name || l.password || l.max_views ? "Without Echo Premium you can take these off, but not set new ones." : "Names, passwords, a number of views and the numbers of a clip are part of Echo Premium."}</p></div></form>
      <p class="fine lk-warn">A link with a password or a number of views shows no preview in Discord and can't be pinned to your profile. What Discord already loaded, it may keep showing.</p>
      ${premium ? `<div class="lk-nums" data-nums><p class="fine">Loading the numbers.</p></div>` : ""}`;
  }
  // `same`: only the order or the search changed, so an open box stays as it is, with what was typed in it
  let kept = null;
  function draw(same) {
    const was = open && art(open);
    if (was) kept = { id: open, box: was.querySelector(".lk-box") };
    const q = $("lk-q").value.trim().toLowerCase(), by = $("lk-sort").value;
    const list = links.filter((l) => !q || `${l.title} ${l.game} ${l.name}`.toLowerCase().includes(q));
    if (by === "views") list.sort((a, b) => b.views - a.views);
    else if (by === "name") list.sort((a, b) => a.title.localeCompare(b.title));
    else list.sort((a, b) => b.created - a.created);
    $("lk-list").innerHTML = list.map(row).join("") || (links.length ? `<p class="lk-none">No link matches that.</p>` : "");
    list.forEach((l) => menuOf(l));
    const now = open && art(open);
    if (now && same === true && kept && kept.id === open) { now.querySelector(".lk-box").replaceWith(kept.box); now.classList.add("on"); }
    else if (open) { const l = links.find((x) => x.id === open); if (l) show(l); }
  }
  const art = (id) => document.querySelector(`.lk-row[data-id="${id}"]`);
  async function show(l) {
    const a = art(l.id);
    if (!a) return;
    open = l.id;
    const b = a.querySelector(".lk-box");
    b.hidden = false; b.innerHTML = box(l);
    a.classList.add("on");
    const f = b.querySelector("form"), msg = f.querySelector(".lk-msg");
    f.onsubmit = async (e) => {
      e.preventDefault();
      const want = { id: l.id, name: f.elements.name.value, views: Number(f.elements.views.value) || 0 };
      const pw = f.elements.password.value;
      if (pw) want.password = pw; else if (f.elements.nopw && f.elements.nopw.checked) want.password = "";
      const go = f.querySelector("[type=submit]");
      go.disabled = true; msg.textContent = "";
      const r = await api("POST", "/my/links", want);
      go.disabled = false;
      if (r.no) { msg.className = "lk-msg bad"; msg.textContent = r.no; return; }
      Object.assign(l, r.x.link);
      const keep = row(l), el = document.createElement("div");
      el.innerHTML = keep;
      const there = art(l.id);   // the list may have been sorted since the box opened
      if (!there) return;
      there.replaceWith(el.firstElementChild);
      menuOf(l);
      // the same box again after saving: there at once, not opened a second time
      const same = art(l.id).querySelector(".lk-box");
      same.style.transition = "none"; setTimeout(() => { same.style.transition = ""; }, 60);
      await show(l);
      const m = art(l.id).querySelector(".lk-form .lk-msg");
      m.textContent = "Saved.";
    };
    const nums = b.querySelector("[data-nums]");
    if (nums) {
      const r = await api("GET", "/my/numbers?id=" + l.id);
      nums.innerHTML = r.no ? `<p class="fine">${esc(r.no)}</p>` : chart(r.x.days) + from(r.x.from);
    }
  }
  function shut(id) {
    const a = art(id); open = "";
    if (!a) return;
    a.classList.remove("on");
    const b = a.querySelector(".lk-box"); b.hidden = true;
    setTimeout(() => { if (b.hidden) b.innerHTML = ""; }, 240);   // once it has folded up
  }
  $("lk-list").addEventListener("click", async (e) => {
    const b = e.target.closest("[data-a]"), a = b && b.closest(".lk-row");
    if (!a) return;
    const l = links.find((x) => x.id === a.dataset.id);
    if (b.dataset.a === "copy") {
      try { await navigator.clipboard.writeText("https://" + addr(l)); } catch { return; }
      const s = b.querySelector("svg"); b.classList.add("done"); s.outerHTML = svg("ok");
      setTimeout(() => { b.classList.remove("done"); b.querySelector("svg").outerHTML = svg("copy"); }, 1600);
    } else if (b.dataset.a === "close") shut(l.id);
  });
  // one menu per row, the same as on clip and profile pages
  const IC2 = {
    open: "M7 17L17 7M8 7h9v9",
    link: "M10 14a4 4 0 0 0 5.66 0l3-3a4 4 0 0 0-5.66-5.66l-1 1 M14 10a4 4 0 0 0-5.66 0l-3 3a4 4 0 0 0 5.66 5.66l1-1",
    pub: "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18z M3.5 9h17 M3.5 15h17 M12 3c-2.4 2.5-3.6 5.5-3.6 9s1.2 6.5 3.6 9 M12 3c2.4 2.5 3.6 5.5 3.6 9s-1.2 6.5-3.6 9",
    talk: "M5 5h14a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-5l-4 3v-3H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z",
    edit: "M4 20h4L19 9l-4-4L4 16z M14 6l4 4",
    del: "M3 6h18 M8 6V4h8v2 M19 6l-1 14H6L5 6",
  };
  function menuOf(l) {
    const a = art(l.id), btn = a && a.querySelector(".lk-more");
    if (!btn) return;
    const m = echoMenu(btn), say = (t, bad) => { m.note("own", bad ? `<b class="bad">${esc(t)}</b>` : esc(t)); m.open(true); };
    const can = !(l.locked || l.hidden || l.password || l.max_views);
    const sw = (k) => async (it) => {
      const on = it.getAttribute("aria-checked") !== "true";
      it.setAttribute("aria-checked", String(on));
      const r = await echoWrite(api, "/my/public", { id: l.id, [k]: on });
      if (r.no !== undefined) { it.setAttribute("aria-checked", String(!on)); if (r.no) say(r.no, true); return; }
      l.public = r.x.public; l.talk = r.x.talk;
      a.querySelector(".lk-tags").innerHTML = state(l);
      parts();
    };
    const words = async (post) => {
      const x = await echoPost({ clip: { ...l, gate: !!(l.password || l.max_views) }, call: api, post, mine: [...new Set(links.map((o) => o.game).filter(Boolean))] });
      if (!x) return;
      Object.assign(l, x); draw();
    };
    const parts = () => {
      m.part("main", { items: [
        { label: "Open the clip page", icon: IC2.open, href: `/s/${l.name || l.id}` },
        { label: "Copy the link", icon: IC2.link, act: async () => { try { await navigator.clipboard.writeText("https://" + addr(l)); m.note("main", "<b>Copied.</b>"); } catch { m.note("main", `<b class="bad">Couldn't copy.</b>`); } m.open(true); setTimeout(() => m.note("main", ""), 1600); } },
      ] });
      m.part("own", { title: "This link", note: can ? "" : esc(l.locked ? "A moderator took it off the Community page. Questions: support@echoclip.link" : l.hidden ? "A moderator took this link down." : "With a password or a number of views it can't be on the Community page."), items: [
        { label: "Edit", icon: "M4 6h16 M4 11h16 M4 16h10", off: !!l.hidden, act: () => words(false) },
        { label: "On the Community page", icon: IC2.pub, check: !!l.public, off: !can && !l.public, act: (it) => (l.public ? sw("public")(it) : words(true)) },
        l.public && { label: "Comments", icon: IC2.talk, check: !!l.talk, act: sw("talk") },
        { label: premium ? "Name, password, views and numbers" : "Name, password and views", icon: IC2.edit, act: () => { const was = open; if (open) shut(open); if (was !== l.id) { show(l); a.scrollIntoView({ block: "nearest", behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" }); } } },
      ] });
      m.part("safe", { items: [{ label: "Stop sharing", icon: IC2.del, danger: true, act: async () => {
        if (await echoAsk("Stop sharing this clip?", "The link stops working for everybody. The clip itself stays in Echo. What Discord already loaded, it may keep showing for a while.", ["Cancel", "Stop sharing"]) !== 1) return;
        const r = await api("POST", "/share/remove", { path: l.path });
        if (r.no) { m.note("safe", `<b class="bad">${esc(r.no)}</b>`); m.open(true); return; }
        links = links.filter((x) => x !== l); if (open === l.id) open = ""; head(); draw();
      } }] });
    };
    parts();
  }
  // the clip somebody came from: its settings open, at the top of the screen, lit up for a moment
  function land() {
    const l = want && links.find((x) => x.id === want);
    if (want) history.replaceState(null, "", location.pathname);   // a reload is just the list again
    if (!l) return;
    show(l);
    const a = art(l.id), still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    // a long list: most of the way at once, the last screen smoothly; it lights up when it's there
    const far = a.getBoundingClientRect().top - innerHeight;
    if (far > innerHeight / 2) scrollBy({ top: far, behavior: "instant" });
    let lit = false;
    const light = () => { if (lit) return; lit = true; a.classList.add("here"); setTimeout(() => a.classList.remove("here"), 2100); };
    addEventListener("scrollend", light, { once: true }); setTimeout(light, 900);
    a.scrollIntoView({ block: "start", behavior: still ? "instant" : "smooth" });
  }
  $("lk-q").oninput = () => draw(true); $("lk-sort").onchange = () => draw(true);
  let all = null;
  function head() {
    $("lk-lead").textContent = links.length ? `${many(links.length, "link", "links")}, ${many(links.reduce((a, l) => a + l.views, 0), "view", "views")} in all.` : "You haven't shared a clip yet. Share one in Echo and its link shows up here.";
    $("lk-tools").hidden = links.length < 2; $("lk-foot").hidden = !links.length;
    const s = $("lk-sum");
    s.hidden = !links.length;
    if (links.length) s.innerHTML = premium && all ? chart(all.days) + from(all.from)
      : `<div class="lk-plus"><div><h2>More for your links with Echo Premium</h2><p>A name of your own (echoclip.link/s/my-ace), a password, a number of views, and how many people watched on which day and where they came from.</p></div><a class="btn btn--primary" href="/pricing">See Echo Premium</a></div>`;
  }
  api("GET", "/my/links").then((r) => {
    if (r.no) { $("lk-lead").textContent = r.no; return; }
    links = r.x.links; premium = r.x.premium; all = r.x.days ? r.x : null;
    head(); draw(); land();
  });
})();
