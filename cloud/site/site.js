// translated pages (cloud/i18n, 29 Nov 2026) load /i18n/<code>.js first: window.ECHO_T = {English text: translation}
const ECT = (s) => (window.ECHO_T && window.ECHO_T[s]) || s;
// The language picked stays while people move around the site (21 Dec 2026: Spanish was gone after one click on the
// menu). The front page, download, pricing, vs-medal and the Linux guide exist in every language (/es/download), the
// rest only in English. A page in a language remembers it; an English page that also exists in the remembered language
// goes there, and links to those pages lead to it. The language menu stays on the same page where that page exists.
// The choice stays in the browser (the key say.js reads too), it's never sent.
(() => {
  const CODES = ["pt", "de", "es", "fr", "tr", "ja", "da", "fo", "pl", "cs", "it", "lt", "lv", "nl", "no", "ro", "ru", "sv", "uk", "vi"];
  const PAGES = ["", "download", "pricing", "vs-medal", "clip-games-on-linux"], KEY = "echo-lang";
  const split = window.echoLangPage = (path) => {
    const m = /^\/([a-z]{2})(?=\/|$)/.exec(path), c = m && CODES.includes(m[1]) ? m[1] : "";
    return { c, page: path.slice(c ? 3 : 0).replace(/^\/+|\/+$/g, "").replace(/\.html$/, "").replace(/^index$/, "") };
  };
  const at = (c, page) => (c && c !== "en" ? `/${c}/${page}` : `/${page}`);
  const here = split(location.pathname);
  let want = "";
  try { want = localStorage.getItem(KEY) || ""; } catch { /* private window: no memory */ }
  if (here.c && want !== here.c) { try { localStorage.setItem(KEY, here.c); } catch { /* as above */ } want = here.c; }
  if (!here.c && CODES.includes(want) && PAGES.includes(here.page)) { location.replace(at(want, here.page) + location.search + location.hash); return; }
  const lang = CODES.includes(want) ? want : "";
  for (const a of document.querySelectorAll("a[href^='/']")) {
    const u = new URL(a.href), t = split(u.pathname);
    if (a.closest(".langpop")) {
      // the menu: the same page in that language, and the pick is remembered (English too, so it isn't sent back)
      if (PAGES.includes(here.page)) a.setAttribute("href", at(a.lang, here.page) + u.search + location.hash);
      a.addEventListener("click", () => { try { localStorage.setItem(KEY, a.lang); } catch { /* as above */ } });
    } else if (lang && !t.c && PAGES.includes(t.page)) a.setAttribute("href", at(lang, t.page) + u.search + u.hash);
  }
})();
// echoclip.link: download buttons for the visitor's system, changelog page, theme picker + drifting particles in the hero
// anonymous counts for Echo's stats page: page views and a few button clicks (no cookies, nothing stored in the browser)
(() => {
  if (!/^https?:$/.test(location.protocol) || /^(localhost|127\.)/.test(location.hostname)) return;
  // clip and profile pages aren't visits to the site: they're counted as link views on their own
  if (/^\/[su]\//.test(location.pathname)) return;
  const send = (o) => { try {
    const b = JSON.stringify(o);
    if (!(navigator.sendBeacon && navigator.sendBeacon("/hit", new Blob([b], { type: "text/plain" })))) fetch("/hit", { method: "POST", body: b, keepalive: true }).catch(() => {});
  } catch { /* never mind */ } };
  send({ t: "view", p: location.pathname, r: document.referrer });
  // the Echo Premium page: which parts people rest the mouse on, tap or scroll to (server: interest.js). Each part counts
  // once per visit; the list goes out once, when the page is left.
  const parts = document.querySelectorAll("[data-look]");
  if (parts.length) {
    const seen = new Set(["view"]), page = location.pathname.replace(/^\/[a-z]{2}(?=\/)/, "").replace(/\.html$/, "");
    for (const el of parts) {
      const k = el.dataset.look;
      // the wait starts when the mouse moves over it: a part that only scrolls under a still mouse doesn't count
      let t = 0;
      el.addEventListener("pointermove", (e) => { if (e.pointerType === "mouse" && !t && !seen.has(k)) t = setTimeout(() => seen.add(k), 700); });
      el.addEventListener("pointerleave", () => { clearTimeout(t); t = 0; });
      el.addEventListener("click", () => seen.add(k));
    }
    if ("IntersectionObserver" in window) {
      const io = new IntersectionObserver((es) => es.forEach((e) => { if (e.isIntersecting) { seen.add(e.target.dataset.seen); io.unobserve(e.target); } }), { threshold: 0.35 });
      document.querySelectorAll("[data-seen]").forEach((el) => io.observe(el));
    }
    // only what's new since the last time it was sent (someone can switch tabs and come back)
    const done = new Set();
    const out = () => { const k = [...seen].filter((x) => !done.has(x)); if (!k.length) return; k.forEach((x) => done.add(x)); send({ t: "look", p: page, k }); };
    document.addEventListener("visibilitychange", () => { if (document.visibilityState === "hidden") out(); });
    addEventListener("pagehide", out);
  }
  document.addEventListener("click", (e) => {
    const a = e.target.closest && e.target.closest("a[href]");
    if (!a) return;
    const h = a.getAttribute("href");
    const k = /discord\.(gg|com)/.test(h) ? "discord" : /github\.com/.test(h) ? "github" : /apps\.microsoft\.com/.test(h) ? "store" : /^\/pricing/.test(h) ? "plans"
      : /#storage$/.test(h) ? "storage" : /#features$/.test(h) ? "features" : /^\/changelog/.test(h) ? "changelog" : /#download$|^\/download\/?$/.test(h) ? "download" : "";
    if (k) send({ t: "click", k });
  }, true);
})();

(() => {
  // Linux visitors see the Linux download first (and highlighted)
  const ua = navigator.userAgent || "", linux = /Linux|X11/.test(ua) && !/Android/.test(ua);
  const dl = document.querySelector(".dl"), win = dl && dl.querySelector('[data-os="windows"]'), lin = dl && dl.querySelector('[data-os="linux"]');
  if (linux && win && lin) {
    dl.insertBefore(lin, win); lin.classList.add("primary"); win.classList.remove("primary");
    // the new homepage (11 Nov 2026) uses the kit's button classes too: swap them along
    if (win.classList.contains("btn--primary")) { win.classList.replace("btn--primary", "btn--secondary"); lin.classList.replace("btn--secondary", "btn--primary"); const arrow = win.querySelector(".m-arrow"); if (arrow) lin.append(arrow); }
  }
  // /download "All downloads": on Linux the Linux cards come first and the AppImage (= the big Linux button) is the
  // purple, recommended one
  const grid = document.querySelector(".dlgrid");
  if (linux && grid) {
    const cards = [...grid.querySelectorAll(".card[data-os]")];
    cards.filter((c) => c.dataset.os === "linux").reverse().forEach((c) => grid.prepend(c));
    const main = grid.querySelector('.card[data-os="linux"][data-main]'), rec = grid.querySelector(".rec");
    // (the new pages also carry the kit classes btn--primary / btn--secondary: swapped along)
    grid.querySelectorAll(".btn.primary").forEach((b) => { b.classList.remove("primary"); b.classList.replace("btn--primary", "btn--secondary"); });
    if (main) { const mb = main.querySelector(".btn"); mb.classList.add("primary"); mb.classList.replace("btn--secondary", "btn--primary"); if (rec) main.querySelector("p").append(" ", rec); }
    const sub = document.getElementById("dlsub");
    if (sub) sub.textContent = ECT("The AppImage is the easy choice. The Flatpak brings everything it needs - best for Steam Deck and Bazzite.");
  }
  // /linux: the copy button next to a command
  document.querySelectorAll(".ec-cmd [data-copy]").forEach((b) => b.addEventListener("click", async () => {
    try { await navigator.clipboard.writeText(b.parentElement.querySelector("code").textContent); } catch { return; }
    const svg = b.innerHTML;
    if (b.classList.contains("done")) return;
    b.classList.add("done"); b.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>';
    setTimeout(() => { b.classList.remove("done"); b.innerHTML = svg; }, 1600);
  }));
  // /download: the latest version under the buttons
  const dv = document.getElementById("dlver");
  if (dv) fetch("/changes").then((r) => r.json()).then((j) => {
    const x = (j.releases || [])[0]; if (!x) return;
    const d = new Date(x.at * 1000).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
    dv.innerHTML = `Echo ${String(x.version).replace(/[^0-9.]/g, "")} · ${d} · ${ECT("Windows 10/11 and Linux")} · <a href="/changelog">${ECT("What's new")}</a>`;
  }).catch(() => {});
  // /changelog: the versions grouped by day, the newest one marked; each "What changed?" text is split
  // into its parts (commas) and every part gets a tag (New / Fix / Linux / Windows) that the filter buttons use
  const box = document.getElementById("changes");
  if (box) fetch("/changes").then((r) => r.json()).then((j) => {
    const esc = (t) => String(t).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
    const day = (t) => new Date(t * 1000).toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long", year: "numeric" });
    const list = j.releases || [];
    if (!list.length) { box.innerHTML = '<p class="sub">No versions listed yet.</p>'; return; }
    // split on commas + sentence ends that aren't inside quotes or brackets; first letter up. A comma right after
    // "Something: Word" is a list ("Light themes: Light, Paper and Match system") and doesn't split
    const parts = (n) => { const out = []; let cur = "", q = false, br = 0; const t = String(n);
      for (let i = 0; i < t.length; i++) { const ch = t[i];
        if (ch === '"') q = !q; else if (ch === "(") br++; else if (ch === ")" && br) br--;
        const top = !q && !br;
        if (top && ch === "," && !/:\s*\S+$/.test(cur)) { out.push(cur); cur = ""; }
        else if (top && ch === "." && /^\s+[A-Z0-9]/.test(t.slice(i + 1, i + 3))) { out.push(cur); cur = ""; }
        else cur += ch; }
      out.push(cur); return out.map((x) => x.trim().replace(/\.$/, "")).filter(Boolean).map((x) => x[0].toUpperCase() + x.slice(1)); };
    const tags = (t) => { const g = [];
      if (/\b(fix|fixed|fixes|no longer|crash|bug|broken|stuck|works again|instead of)\b/i.test(t)) g.push("fix"); else g.push("new");
      if (/linux|appimage|flatpak|kde|wayland|nobara|steam deck|bazzite/i.test(t)) g.push("linux");
      if (/windows|installer|echo\.exe|smartscreen/i.test(t)) g.push("windows");
      return g; };
    const NAME = { new: "New", fix: "Fix", linux: "Linux", windows: "Windows" };
    const items = (n) => `<ul>${parts(n).map((p) => { const g = tags(p);
      return `<li data-t="${g.join(" ")}">${g.map((x) => `<span class="tg ${x}">${NAME[x]}</span>`).join("")}<span>${esc(g[0] === "fix" ? p.replace(/^Fixed: (.)/, (_, c) => c.toUpperCase()) : p)}</span></li>`; }).join("")}</ul>`;
    let html = `<div class="cfilter" role="group" aria-label="Show">${["all", "new", "fix", "linux", "windows"].map((f, i) =>
      `<button type="button" data-f="${f}"${i ? "" : ' class="on"'}>${f === "all" ? "Everything" : f === "fix" ? "Fixes" : NAME[f]}</button>`).join("")}</div>`;
    let lastDay = "";
    for (const x of list) {
      const d = day(x.at);
      if (d !== lastDay) { html += `<h3 class="cday">${esc(d)}</h3>`; lastDay = d; }
      html += `<article class="crel${x === list[0] ? " clatest" : ""}"><div class="chead"><b>${esc(x.version)}</b>${x === list[0] ? `<span class="new">Latest</span>` : ""}</div>${items(x.notes)}</article>`;
    }
    html += `<p class="sub cnote">Missing version numbers were internal test builds that never went out.</p>`;
    box.innerHTML = html;
    box.querySelector(".cfilter").addEventListener("click", (e) => {
      const b = e.target.closest("button"); if (!b) return;
      box.querySelectorAll(".cfilter button").forEach((x) => x.classList.toggle("on", x === b));
      const f = b.dataset.f;
      box.querySelectorAll("li[data-t]").forEach((li) => { li.hidden = f !== "all" && !li.dataset.t.split(" ").includes(f); });
      box.querySelectorAll("article").forEach((a) => { a.hidden = ![...a.querySelectorAll("li")].some((li) => !li.hidden); });
      box.querySelectorAll(".cday").forEach((h) => { let n = h.nextElementSibling, any = false;
        while (n && n.tagName === "ARTICLE") { if (!n.hidden) any = true; n = n.nextElementSibling; } h.hidden = !any; });
    });
  }).catch(() => { box.innerHTML = '<p class="sub">Couldn\'t load the changelog - try again in a moment.</p>'; });
})();

(() => {
  const THEMES = [
    ["", "Violet", "#7c5cff"], ["ocean", "Ocean", "#2fa8e0"], ["ember", "Ember", "#f07a1a"], ["emerald", "Emerald", "#2fbf86"],
    ["crimson", "Crimson", "#d0505a"], ["rose", "Rosé", "#e0609e"], ["slate", "Slate", "#8a96a8"],
  ];
  const root = document.documentElement, btn = document.getElementById("themebtn"), box = document.getElementById("themes");
  const current = () => root.dataset.theme || "";
  const set = (t) => {
    if (t) root.dataset.theme = t; else delete root.dataset.theme;
    try { t ? localStorage.setItem("echo-theme", t) : localStorage.removeItem("echo-theme"); } catch (e) { /* private mode */ }
    box.querySelectorAll("button").forEach((b) => b.classList.toggle("on", b.dataset.t === t));
  };
  if (btn && box) {
    for (const [t, name, col] of THEMES) {
      const b = document.createElement("button");
      b.type = "button"; b.dataset.t = t;
      b.innerHTML = `<i style="background:${col}"></i>${ECT(name)}`;
      b.onclick = () => set(t);
      box.appendChild(b);
    }
    set(current());
    // the button and its list share one small box, like the language button: the list's right edge is the button's,
    // with nothing measured (working it out from the row's width put it 115 px off in one browser)
    if (!btn.parentElement.classList.contains("themepick")) {
      const pick = document.createElement("div");
      pick.className = "themepick";
      btn.before(pick);
      pick.append(btn, box);
    }
    btn.onclick = (e) => {
      e.stopPropagation();
      box.hidden = !box.hidden;
      btn.setAttribute("aria-expanded", String(!box.hidden));
      if (!box.hidden) document.dispatchEvent(new CustomEvent("echo-popup", { detail: box }));
    };
    // one menu at a time: whichever opens tells the others (the buttons keep their clicks to themselves)
    document.addEventListener("echo-popup", (e) => { if (e.detail !== box && !box.hidden) { box.hidden = true; btn.setAttribute("aria-expanded", "false"); } });
    document.addEventListener("click", (e) => { if (!box.hidden && !box.contains(e.target)) { box.hidden = true; btn.setAttribute("aria-expanded", "false"); } });
    document.addEventListener("keydown", (e) => { if (e.key === "Escape") box.hidden = true; });
  }

  // the menu never runs into the buttons on its right: when it would, Discord leaves first, then Support Echo (both are
  // in the footer, Support Echo in the account menu too). Worked out again when the window or the buttons change size.
  const navLinks = document.querySelector(".nav__links"), navActs = document.querySelector(".nav__actions");
  if (navLinks && navActs) {
    const items = [...navLinks.children];
    const drop = [items.find((i) => i.querySelector('a[href^="https://discord"]')), items.find((i) => i.querySelector('a[href$="/pricing"]'))].filter(Boolean);
    const wide = matchMedia("(min-width: 1024px)");
    const fit = () => {
      drop.forEach((i) => { i.style.display = ""; });
      if (!wide.matches || document.querySelector(".nav.is-open")) return;
      for (const i of drop) {
        const shown = items.filter((x) => x.offsetWidth);
        const last = shown[shown.length - 1];
        if (!last || navActs.getBoundingClientRect().left - last.getBoundingClientRect().right >= 12) break;
        i.style.display = "none";
      }
    };
    const ro = new ResizeObserver(() => requestAnimationFrame(fit));
    ro.observe(navActs); ro.observe(navLinks);
    addEventListener("resize", fit); addEventListener("load", fit);
    if (document.fonts) document.fonts.ready.then(fit);
    fit();
  }

  // the language button in the header: a list of the site's languages, closed by a click elsewhere or Esc
  for (const pick of document.querySelectorAll(".langpick")) {
    const lb = pick.querySelector(".langbtn"), pop = pick.querySelector(".langpop");
    const shut = () => { pop.hidden = true; lb.setAttribute("aria-expanded", "false"); };
    lb.onclick = (e) => { e.stopPropagation(); pop.hidden = !pop.hidden; lb.setAttribute("aria-expanded", String(!pop.hidden)); if (!pop.hidden) document.dispatchEvent(new CustomEvent("echo-popup", { detail: pop })); };
    document.addEventListener("echo-popup", (e) => { if (e.detail !== pop && !pop.hidden) shut(); });
    document.addEventListener("click", (e) => { if (!pop.hidden && !pick.contains(e.target)) shut(); });
    document.addEventListener("keydown", (e) => { if (e.key === "Escape") shut(); });
  }

  // particles: small dots drifting up in the accent colour, like bcso.xyz's backgrounds
  const c = document.getElementById("sky");
  if (!c || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  const ctx = c.getContext("2d");
  let w, h, dots = [];
  const size = () => {
    const r = c.getBoundingClientRect(), d = Math.min(devicePixelRatio || 1, 2);
    w = r.width; h = r.height; c.width = w * d; c.height = h * d; ctx.setTransform(d, 0, 0, d, 0, 0);
    dots = Array.from({ length: Math.round(w * h / 9000) }, () => ({ x: Math.random() * w, y: Math.random() * h, r: Math.random() * 1.6 + .4, s: Math.random() * .25 + .05, a: Math.random() * .6 + .2, p: Math.random() * 6.3 }));
  };
  size(); addEventListener("resize", size);
  let run = true;
  document.addEventListener("visibilitychange", () => { run = !document.hidden; if (run) requestAnimationFrame(tick); });
  function tick(t) {
    if (!run) return;
    const col = getComputedStyle(root).getPropertyValue("--accent-rgb").trim() || "124,92,255";
    ctx.clearRect(0, 0, w, h);
    for (const d of dots) {
      d.y -= d.s; d.x += Math.sin(t / 2000 + d.p) * .15;
      if (d.y < -4) { d.y = h + 4; d.x = Math.random() * w; }
      ctx.globalAlpha = d.a * (.6 + .4 * Math.sin(t / 900 + d.p));
      ctx.fillStyle = `rgb(${col})`;
      ctx.beginPath(); ctx.arc(d.x, d.y, d.r, 0, 6.3); ctx.fill();
    }
    requestAnimationFrame(tick);
  }
  requestAnimationFrame(tick);
})();

// homepage app preview: hover shows a clip's buttons like in Echo 2.0.28 (Delete, Show in folder and Cloud slide out
// left of Edit), the Cloud button opens the cloud menu (share link + how long it lasts, upload), Copy ▾ the Discord
// sizes, the Settings tab opens the Settings pages; pressing anything else explains what it does in Echo and points to the
// download - nothing actually happens. Icons = the app's own (theme.slint Ic.*)
(() => {
  const app = document.querySelector(".app"); if (!app) return;
  const svg = (d) => `<svg viewBox="0 0 24 24">${d}</svg>`;
  const ICON = {
    edit: svg('<path d="M4 20h4L19 9l-4-4L4 16z M14 6l4 4"/>'),
    cloud: svg('<path d="M7 19a5 5 0 0 1-.7-9.95A6 6 0 0 1 18 9a4.5 4.5 0 0 1 0 10z"/>'),
    link: svg('<path d="M10 14a4 4 0 0 0 5.66 0l3-3a4 4 0 0 0-5.66-5.66l-1 1 M14 10a4 4 0 0 0-5.66 0l-3 3a4 4 0 0 0 5.66 5.66l1-1"/>'),
    folder: svg('<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>'),
    del: svg('<path d="M3 6h18 M8 6V4h8v2 M19 6l-1 14H6L5 6"/>'),
  };
  const TIP = { edit: "Edit", cloud: "Cloud: share link, upload, free up space, delete", folder: "Show in folder", del: "Delete" };
  const SAY = {
    copy: "In Echo, this copies the clip - paste it straight into Discord or anywhere.",
    full: "In Echo, this copies the full-quality clip.",
    free: "In Echo, this shrinks the clip to fit Discord's free upload limit, then copies it.",
    basic: "In Echo, this shrinks the clip to fit Nitro Basic, then copies it.",
    nitro: "In Echo, this copies the clip sized for Nitro.",
    custom: "In Echo, this shrinks the clip to the size you type, then copies it.",
    link: "In Echo, this uploads the clip and copies a link that plays right inside Discord.",
    upload: "In Echo, this uploads the clip to Echo Cloud, so you can free up space on this PC.",
    edit: "In Echo, this opens the editor: trim, captions, zoom, stickers and more.",
    folder: "In Echo, this shows the clip in its folder.",
    del: "In Echo, this moves the clip to the Recycle Bin.",
    save: "In Echo, this saves the last minutes you played as a clip.",
    rec: "In Echo, this starts recording by hand, like a normal recorder.",
    home: "In Echo, Home shows your newest clip, ready to copy or share.",
    hotkey: "In Echo, you click a hotkey and press the keys you want.",
  };
  const box = document.createElement("div"); box.className = "atoasts"; (app.querySelector(".amain") || app).appendChild(box);
  const toast = (k) => {
    const old = [...box.children].find((t) => t.dataset.k === k && !t._gone);
    if (old) { clearTimeout(old._h); old._h = setTimeout(() => out(old), 4500); return; }
    const t = document.createElement("div"); t.className = "atoast"; t.dataset.k = k;
    t.innerHTML = `<span><b>${ECT("Just a preview.")}</b> ${ECT(SAY[k])}</span><a href="${document.documentElement.dataset.home || "/"}download">${ECT("Get Echo →")}</a>`;
    box.appendChild(t); requestAnimationFrame(() => t.classList.add("on"));
    // max 2 at once. Count only notes that aren't already fading out: the old loop counted fading ones too, never
    // got below 3 and froze the page when the buttons were clicked quickly
    const live = [...box.children].filter((x) => !x._gone);
    live.slice(0, Math.max(0, live.length - 2)).forEach(out);
    t._h = setTimeout(() => out(t), 4500);
  };
  const out = (t) => { if (!t || t._gone) return; t._gone = true; t.classList.remove("on"); setTimeout(() => t.remove(), 220); };
  const menu = document.createElement("div"); menu.className = "mmenu"; menu.hidden = true;
  const tile = (k, name, size, note, good, def) => `<button class="${def ? "def" : ""}" data-k="${k}"><span>${name}</span>${def ? `<em>${ECT("default")}</em>` : ""}<b>${size}</b><small class="${good ? "good" : ""}">${note}</small></button>`;
  // the app's two menus: the Cloud button's (cloud.rs) and Copy ▾ (the sizes for Discord)
  const MENU = {
    cloud: (c) => '<div class="mhead"><img alt="" src="' + c.img + '"><span><b>' + c.name + '</b><small>' + ICON.cloud + ECT("Not backed up yet") + '</small></span></div>' +
      '<button class="mlink" data-k="link">' + ICON.link + ECT("Create share link") + '</button>' +
      '<div class="mexp"><span>' + ECT("Expires") + '</span><i class="on">' + ECT("Never") + '</i><i>' + ECT("1 day") + '</i><i>' + ECT("7 days") + '</i><i>' + ECT("30 days") + '</i></div><hr>' +
      '<button data-k="upload">' + svg('<path d="M12 20V9 M7 14l5-5 5 5 M5 4h14"/>') + ECT("Save in the cloud") + '</button>',
    copy: (c) => '<div class="mtitle"><b>' + ECT("Copy to clipboard") + '</b><small>' + c.size + '</small></div><div class="mtiles">' +
      tile("full", ECT("Full size"), c.size, ECT("original"), true, true) + tile("free", "Discord Free", "20 MB", c.mb <= 20 ? ECT("fits") : ECT("smaller"), c.mb <= 20) +
      tile("basic", "Nitro Basic", "50 MB", c.mb <= 50 ? ECT("fits") : ECT("smaller"), c.mb <= 50) + tile("nitro", "Nitro", "1 GB", ECT("fits"), true) +
      '</div><div class="mown"><span>' + ECT("Custom size") + '</span><em>100 <small>MB</small></em><button data-k="custom">' + ECT("Copy") + '</button></div>' +
      // the app's Resolution / Frame rate rows (copyfit.slint), like the Expires row
      '<div class="mexp mfit"><span>' + ECT("Resolution") + '</span><i class="on">' + ECT("Auto") + '</i><i>1080p</i><i>720p</i><i>480p</i></div>' +
      '<div class="mexp mfit"><span>' + ECT("Frame rate") + '</span><i class="on">' + ECT("Auto") + '</i><i>' + ECT("30 fps") + '</i><i>' + ECT("60 fps") + '</i></div>',
  };
  app.appendChild(menu);
  let owner = null, from = null;
  const closeMenu = () => { menu.hidden = true; if (owner) owner.classList.remove("menu"); owner = null; from = null; };
  app.querySelectorAll(".mclip").forEach((c) => {
    const act = c.querySelector(".mact"); if (!act) return;
    const edit = act.querySelector(".medit");   // like the app: the extra buttons slide in left of Edit
    // in one box that opens from no width (library.slint .more), so the name is squeezed smoothly instead of jumping
    const more = document.createElement("span"); more.className = "mmore";
    for (const k of ["del", "folder", "cloud"]) {
      const i = document.createElement("i"); i.className = "mx" + (k === "del" ? " del" : ""); i.dataset.k = k; i.title = ECT(TIP[k]);
      i.innerHTML = ICON[k]; more.appendChild(i);
    }
    act.insertBefore(more, edit);
  });
  // the colour bar under the open page (echo.css .atabs::after): as wide as the word; it slides only on a switch
  const tabs = app.querySelector(".atabs");
  const placeBar = (slide) => {
    const on = tabs && tabs.querySelector('.atab[data-v="' + app.dataset.view + '"]');
    if (!on || !tabs.offsetWidth) return;   // the sidebar is hidden on narrow screens
    const word = document.createRange(); word.selectNodeContents(on);
    const w = word.getBoundingClientRect(), a = tabs.getBoundingClientRect(), z = a.width / tabs.offsetWidth || 1;   // zoomed page: see the menus below
    tabs.classList.toggle("slide", !!slide);
    tabs.style.setProperty("--bx", (w.left - a.left) / z + "px"); tabs.style.setProperty("--bw", w.width / z + "px");
  };
  placeBar();
  if (tabs && window.ResizeObserver) new ResizeObserver(() => placeBar()).observe(tabs);
  if (document.fonts && document.fonts.ready) document.fonts.ready.then(() => placeBar());
  // the search words end in "…" where they are too long, like in the app
  app.querySelectorAll(".asearch").forEach((s) => [...s.childNodes].forEach((n) => {
    if (n.nodeType !== 3 || !n.textContent.trim()) return;
    const u = document.createElement("span"); u.className = "stx"; n.replaceWith(u); u.append(n);
  }));
  // the Settings pages: Capture Hotkeys is in the page, the others come with preview-settings.js when one is opened,
  // in the app's own words (its language pack). Switches, choices and sliders work; nothing is saved.
  const IDS = ["hotkeys", "quality", "audio", "games", "auto", "storage", "cloud", "profile", "appearance", "app"];
  const first = app.querySelector(".amain .vset");
  let setPage = null, TX = null, want = "";
  const tx = (s) => (TX && TX[s]) || s;
  const esc = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;");
  // a slider: n %, or [n, its own value text] ("12 Mbps")
  // or [n, text, low, high, unit] = a slider in its own unit (Bitrate: 4-48 Mbps)
  const PCT = (n) => {
    const [v, t, lo, hi, u] = Array.isArray(n) ? n : [n, n + "%"];
    const d = lo == null ? "" : ` data-lo="${lo}" data-hi="${hi}" data-u="${esc(u)}"`;
    return `<span class="ec-sl${lo == null ? "" : " rnd"}" style="--v:${v / 100}"${d}><b></b></span><em class="spct">${esc(t)}</em>`;
  };
  const BTN = (t, cls = "") => `<span class="sadd sbtn${cls}">${esc(tx(t))}</span>`;
  const ROW = {
    sw: (v) => `<span class="ec-sw${v ? " on" : ""}"></span>`,
    seg: (v) => `<span class="sseg">${v[0].map((x, i) => `<i${i === v[1] ? ' class="on"' : ""}>${esc(tx(x))}</i>`).join("")}</span>`,
    sel: (v) => `<span class="hlen ssel" data-o="${esc(v.map(tx).join("|")).replace(/"/g, "&quot;")}"><u>${esc(tx(v[0]))}</u>${svg('<path d="M6 9l6 6 6-6"/>')}</span>`,
    sl: PCT,
    // two buttons = Echo Cloud's sign-in: Discord's blue one first, like the app
    btn: (v) => (Array.isArray(v) ? v.map((t, i) => BTN(t, i ? "" : " sbtn--dc")).join("") : BTN(v)),
    // a value with a button next to it: [value, button] (Language: English · Change)
    val: (v) => `<span class="sval">${esc(tx(v[0]))}</span>${v[1] ? BTN(v[1]) : ""}`,
  };
  // rows across the whole page, like the app's: the Quality summary, the preset cards, the theme cards
  const WIDE = {
    banner: (r) => `<div class="sban"><div><b>${esc(r[1])}</b><small><i></i>${esc(tx(r[2]))}</small></div>${r[3].map((x) => `<span class="sbn"><strong>${esc(x[0])}</strong><small>${esc(tx(x[1]))}</small></span>`).join("")}</div>`,
    presets: (r) => `<div class="srow spre">${r[1].map((x, i) => `<i${i === r[2] ? ' class="on"' : ""}><b>${esc(tx(x[0]))}</b>${x[1] ? `<small>${esc(x[1])}</small>` : ""}</i>`).join("")}</div>`,
    // a light background (Light, Paper) gets white panels, a dark one panels a little lighter than itself
    themes: (r) => `<div class="srow sthm">${r[1].map((x, i) => `<i class="${i === r[2] ? "on" : ""}${parseInt(x[2].slice(1, 3), 16) > 128 ? " lt" : ""}" style="--ac:${x[1]};--bg:${x[2]}"><u><s></s><span></span><span></span></u>${esc(tx(x[0]))}</i>`).join("")}</div>`,
  };
  const draw = (id) => {
    const [head, sub, rows, note] = window.ECHO_SET[id];
    if (!setPage) { setPage = document.createElement("div"); setPage.className = "vset vpage"; first.after(setPage); }
    setPage.innerHTML = `<h3 class="shead">${esc(tx(head))}</h3>${sub ? `<p class="ssub">${esc(tx(sub))}</p>` : ""}` + rows.map((r) => r.length === 1 ? `<p class="alab salab">${esc(tx(r[0]))}</p>` : WIDE[r[0]] ? WIDE[r[0]](r) : r[0] === "info" ? `<p class="sinfo">${esc(tx(r[1]))}</p>` :
      `<div class="hrow srow"><div><b>${esc(tx(r[1]))}</b>${r[2] ? `<small>${esc(tx(r[2]))}</small>` : ""}</div>${ROW[r[0]](r[3])}</div>`).join("")
      + (note ? `<p class="snote">${esc(tx(note))}</p>` : "");
    setPage.hidden = false; first.hidden = true; setPage.parentNode.scrollTop = 0;
  };
  const load = () => Promise.all([
    window.ECHO_SET ? 0 : new Promise((ok, no) => { const s = document.createElement("script"); s.src = "/preview-settings.js"; s.onload = ok; s.onerror = no; document.head.appendChild(s); }),
    TX || (document.documentElement.lang || "en").startsWith("en") ? 0 : fetch(`/app-lang/${document.documentElement.lang.slice(0, 2)}.json`).then((r) => r.json()).then((j) => { TX = j.texts; }).catch(() => {}),
  ]);
  const openSet = (nav) => {
    const all = [...app.querySelectorAll(".arail .aset")], id = IDS[all.indexOf(nav)];
    all.forEach((x) => x.classList.toggle("on", x === nav));
    want = id;
    if (id === "hotkeys") { first.hidden = false; if (setPage) setPage.hidden = true; return; }
    load().then(() => { if (want === id) draw(id); }, () => {});
  };
  const turn = (t) => {
    const row = t.closest(".srow"); if (!row) return false;
    const i = t.closest(".sseg i, .spre i, .sthm i"), o = t.closest(".ssel"), w = row.querySelector(".ec-sw");
    if (i) i.parentNode.querySelectorAll("i").forEach((x) => x.classList.toggle("on", x === i));
    else if (o) { const l = o.dataset.o.split("|"), u = o.querySelector("u"); u.textContent = l[(l.indexOf(u.textContent) + 1) % l.length]; }
    else if (w) w.classList.toggle("on");
    return true;
  };
  app.addEventListener("pointerdown", (e) => {
    const s = e.target.closest(".vpage .ec-sl"); if (!s) return;
    const set = (x) => { const r = s.getBoundingClientRect(), n = Math.round(Math.max(0, Math.min(1, (x - r.left) / r.width)) * 100); s.style.setProperty("--v", n / 100); const d = s.dataset; s.nextElementSibling.textContent = d.lo == null ? n + "%" : `${Math.round(+d.lo + n / 100 * (d.hi - d.lo))} ${d.u}`; };
    set(e.clientX); s.setPointerCapture(e.pointerId); e.preventDefault();
    s.onpointermove = (m) => set(m.clientX); s.onpointerup = s.onpointercancel = () => { s.onpointermove = null; };
  });
  app.addEventListener("click", (e) => {
    const t = e.target;
    const tab = t.closest(".atab[data-v]");
    if (tab) { closeMenu(); app.dataset.view = tab.dataset.v; placeBar(true); return; }
    const ch = t.closest(".mch, .mx[data-k='cloud']");
    if (ch) {
      const c = ch.closest(".mclip"); if (from === ch) return closeMenu();
      closeMenu(); owner = c; from = ch; c.classList.add("menu");
      const size = (c.querySelector(".mmeta small").textContent.split("·").pop() || "").trim();
      const copy = ch.classList.contains("mch");
      menu.innerHTML = MENU[copy ? "copy" : "cloud"]({ img: c.querySelector("img").getAttribute("src"), name: c.querySelector("strong").textContent, size, mb: parseFloat(size.replace(",", ".")) || 0 });
      menu.classList.toggle("mmenu--copy", copy);
      const r = ch.getBoundingClientRect(), a = app.getBoundingClientRect();
      menu.hidden = false;
      // the page may be zoomed (big screens: echo-head.js): screen positions are scaled, style.left/top are not
      const z = a.width / app.offsetWidth || 1, W = app.offsetWidth, H = app.offsetHeight;
      const left = Math.min((r.left - a.left) / z, W - menu.offsetWidth - 8);
      let top = (r.bottom - a.top) / z + 4; if (top + menu.offsetHeight > H - 6) top = (r.top - a.top) / z - menu.offsetHeight - 4;
      menu.style.left = Math.max(8, left) + "px"; menu.style.top = top + "px";
      return;
    }
    const exp = t.closest(".mexp i"); if (exp) { exp.parentNode.querySelectorAll("i").forEach((x) => x.classList.toggle("on", x === exp)); return; }
    const star = t.closest(".mstar"); if (star) { star.classList.toggle("on"); return; }
    const nav = t.closest(".arail .aset"); if (nav) { closeMenu(); openSet(nav); return; }
    if (setPage && setPage.contains(t) && turn(t)) return;
    const k = t.closest("[data-k]");
    if (k && SAY[k.dataset.k]) { closeMenu(); return toast(k.dataset.k); }
    if (t.closest(".mcopy")) { closeMenu(); return toast("copy"); }
    const b = t.closest(".abtn"); if (b) { closeMenu(); const d = b.querySelector(".rec"); if (d) { d.classList.remove("go"); void d.offsetWidth; d.classList.add("go"); } return toast(b.classList.contains("pri") ? "save" : "rec"); }
    if (!t.closest(".mmenu")) closeMenu();
  });
  document.addEventListener("click", (e) => { if (!app.contains(e.target)) closeMenu(); });
})();

// ----- first visit to the homepage: a short, skippable "what makes Echo different" walk. Shown once per
// browser (localStorage), never on phones, never if the visitor already scrolled. Scrolls to each highlight. -----
(() => {
  if (!/^\/([a-z]{2}\/)?(index(\.html)?)?$/.test(location.pathname)) return;
  let seen = false; try { seen = !!localStorage.getItem("echo_tour"); } catch { return; }
  if (seen || innerWidth < 900 || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  const STEPS = [
    ["#library .app", ECT("Try it right here"), ECT("This is the real app layout - click around. One key saves the last moments; Copy ▾ shrinks a clip to fit Discord and copies it.")],
    ["#edit", ECT("Everything after the moment"), ECT("Cut the clip, add text and captions, mix several clips into one and export. Echo can even write captions from what was said.")],
    ["#sound", ECT("Too loud in the call? Turn it down later."), ECT("Seven tracks, each with its own volume: the mix, all desktop sound, the game, voice chat, browsers, music apps and your mic. The mic gets push-to-talk and background noise removal.")],
    ["#light", ECT("Tiny and light"), ECT("~81 MB of memory while it records in the background: a native Rust app with no bundled browser. Echo records in the background without costing you frames, even on low-end PCs.")],
    ["#switch", ECT("Bring your old clips"), ECT("Coming from Medal or another app? Echo finds your clips and copies them in, dates and game folders kept.")],
    ["#storage", ECT("Your clips, your storage"), ECT("Echo Cloud, or your own Google Drive, NAS or server for free. No ads, no account needed to clip.")],
  ];
  const start = () => {
    try { localStorage.setItem("echo_tour", "1"); } catch {}
    const ov = document.createElement("div"); ov.className = "wtour";
    const wd = ECT("What makes Echo different");
    ov.innerHTML = `<div class="wthole"></div><div class="wtbub" role="dialog" aria-label="${wd}"><span class="wtk">${wd}</span><b></b><p></p><div class="wtbtns"><span class="wtn"></span><button class="wtskip">${ECT("Skip")}</button><button class="wtnext">${ECT("Next")}</button></div></div>`;
    document.body.appendChild(ov);
    let i = -1, el = null;
    const hole = ov.querySelector(".wthole"), bub = ov.querySelector(".wtbub");
    const place = () => {
      if (!el) return;
      // big screens: echo-head.js zooms the page, so screen numbers are divided by the zoom for the fixed overlay
      const z = parseFloat(document.documentElement.style.zoom) || 1, innerWidth = window.innerWidth / z, innerHeight = window.innerHeight / z;
      const b = el.getBoundingClientRect(), r = { left: b.left / z, top: b.top / z, width: b.width / z, height: b.height / z, bottom: b.bottom / z }, pad = 10;
      Object.assign(hole.style, { left: r.left - pad + "px", top: Math.max(8, r.top - pad) + "px", width: r.width + pad * 2 + "px", height: Math.min(r.height + pad * 2, innerHeight - 16) + "px" });
      const bh = bub.offsetHeight, below = r.bottom + 18 + bh < innerHeight;
      // a big section: the bubble waits in the bottom-right corner instead of covering its heading
      if (r.height > innerHeight * 0.55) { bub.style.left = innerWidth - bub.offsetWidth - 24 + "px"; bub.style.top = innerHeight - bh - 24 + "px"; return; }
      bub.style.left = Math.max(16, Math.min(innerWidth - bub.offsetWidth - 16, r.left)) + "px";
      bub.style.top = (below ? r.bottom + 18 : Math.max(16, Math.min(innerHeight - bh - 16, r.top + 20))) + "px";
    };
    const end = () => { ov.remove(); removeEventListener("scroll", place); removeEventListener("resize", place); removeEventListener("keydown", key); };
    const next = () => {
      i++; if (i >= STEPS.length) return end();
      const [sel, t, p] = STEPS[i];
      el = document.querySelector(sel); if (!el) return next();
      bub.querySelector("b").textContent = t; bub.querySelector("p").textContent = p;
      bub.querySelector(".wtn").textContent = `${i + 1} / ${STEPS.length}`;
      bub.querySelector(".wtnext").textContent = ECT(i === STEPS.length - 1 ? "Get started" : "Next");
      el.scrollIntoView({ behavior: "smooth", block: el.offsetHeight > innerHeight * 0.7 ? "start" : "center" });
      setTimeout(place, 450); place();
    };
    const key = (e) => { if (e.key === "Escape") end(); else if (e.key === "ArrowRight" || e.key === "Enter") { e.preventDefault(); next(); } };
    ov.querySelector(".wtskip").onclick = end;
    ov.querySelector(".wtnext").onclick = () => { if (i === STEPS.length - 1) { end(); location.hash = "#download"; scrollTo({ top: 0, behavior: "smooth" }); } else next(); };
    // the page stays usable during the tour (step 2 says "click around" - a click used to close the tour);
    // Skip / Esc / the last step end it
    addEventListener("scroll", place, { passive: true }); addEventListener("resize", place); addEventListener("keydown", key);
    next();
  };
  // not on top of someone who's already reading: a small invite after a few seconds, only if they haven't scrolled
  setTimeout(() => {
    if (scrollY > 120) { try { localStorage.setItem("echo_tour", "1"); } catch {} return; }
    const inv = document.createElement("div"); inv.className = "wtinv";
    inv.innerHTML = `<span>${ECT("New here? See what makes Echo different <i>(30 seconds)</i>")}</span><button class="wtgo">${ECT("Show me")}</button><button class="wtno" aria-label="${ECT("No thanks")}">✕</button>`;
    document.body.appendChild(inv);
    requestAnimationFrame(() => inv.classList.add("on"));
    const close = () => { inv.classList.remove("on"); setTimeout(() => inv.remove(), 300); };
    inv.querySelector(".wtgo").onclick = () => { close(); start(); };
    inv.querySelector(".wtno").onclick = () => { close(); try { localStorage.setItem("echo_tour", "1"); } catch {} };
  }, 2500);
})();

// these used to be inline <script>s on index.html / pricing.html - the site's Content-Security-Policy
// (cloud/site/_headers) only runs scripts from files
// index: "Try it here / Real screenshot" switch
(function(){var sw=document.querySelector('.viewsw');if(!sw)return;var app=document.querySelector('.hero .app'),img=document.querySelector('.realshot');
sw.addEventListener('click',function(e){var b=e.target.closest('button');if(!b)return;var shot=b.dataset.view==='shot';
img.hidden=!shot;app.hidden=shot;sw.querySelectorAll('button').forEach(function(x){x.setAttribute('aria-selected',x===b)});});})();
// pricing: month / year toggle + live prices from Polar
if (document.querySelector(".plan .price[data-month]")) (() => {
  let interval = "month";
  const money = (n, cur) => new Intl.NumberFormat(document.documentElement.lang === "en" ? "en-IE" : document.documentElement.lang, { style: "currency", currency: (cur || "eur").toUpperCase(),
    minimumFractionDigits: n % 1 ? 2 : 0 }).format(n);
  const show = () => {
    document.querySelectorAll(".toggle button").forEach((b) => b.classList.toggle("on", b.dataset.int === interval));
    document.querySelectorAll(".plan .price[data-month]").forEach((p) => {
      p.innerHTML = `${p.dataset[interval]} <small>/ ${ECT(interval)}</small>`;
    });
  };
  document.querySelectorAll(".toggle button").forEach((b) => b.onclick = () => { interval = b.dataset.int; show(); });
  // live prices from Polar (same list Echo shows)
  fetch("/plans").then((r) => r.ok ? r.json() : null).then((j) => {
    if (!j || !j.plans) return;
    for (const p of j.plans) {
      const card = document.querySelector(`.plan[data-gb="${p.gb >= 1000 ? 1000 : p.gb}"] .price`);
      if (card && (p.interval === "month" || p.interval === "year")) card.dataset[p.interval] = money(p.price, p.currency);
    }
    show();
  }).catch(() => {});
})();

// the account button in the header (account.js). Its texts stand here too, so they're translated with the rest.
(() => {
  [ECT("Sign in"), ECT("Sign out"), ECT("Your profile"), ECT("No profile yet"), ECT("Make your profile"), ECT("My links"), ECT("Invite a friend"), ECT("Customise your page"), ECT("Settings"), ECT("Echo Premium"), ECT("ends")].length;
  // signed in: the account button stands in its place at once, drawn from the last answer, so the header doesn't jump
  // and show the signed-out look while account.js loads (21 Dec 2026). account.js takes this box over.
  try {
    const bar = document.querySelector(".nav__actions, header .bar"), c = JSON.parse(localStorage.getItem("echo_site_me_last") || "null");
    if (bar && c && localStorage.getItem("echo_site_token") && !bar.querySelector(".ac")) {
      const box = document.createElement("div"), last = bar.querySelector(".btn--primary, .get"), i = document.createElement("i");
      box.className = "ac";
      if (/^#[0-9a-f]{3,8}$/i.test(c.color || "")) i.style.background = c.color;
      if (c.avatar) { const im = document.createElement("img"); im.src = c.avatar; im.alt = ""; i.append(im); } else i.textContent = c.letter || "";
      const b = document.createElement("button"); b.type = "button"; b.append(i); box.append(b);
      last ? last.before(box) : bar.append(box);
      if (last && last.classList.contains("get")) last.style.marginLeft = "0";
    }
  } catch { /* drawn by account.js */ }
  const s = document.createElement("script"); s.src = "/account.js"; document.head.append(s);
})();

// the buttons on the plans (buyplan.js). Its texts stand here too, so they're translated with the rest.
if (document.querySelector(".plan .ec-buy")) (() => {
  [ECT("Get {size}"), ECT("Your plan"), ECT("Change or cancel"), ECT("Switch to {size}"), ECT("Add a year"), ECT("Add 3 months"), ECT("Card"), ECT("Pay {sum} by card"), ECT("Opening Polar…"),
    ECT("Renews every year until you cancel"), ECT("Renews every month until you cancel"), ECT("A year, doesn't renew by itself"), ECT("3 months, doesn't renew by itself"), ECT("Checkout by Polar"), ECT("Checkout by NOWPayments"), ECT("See your plan"), ECT("In your plan"),
    ECT("That didn't work. Try again in a moment."),
    // the sign-in box (signbox.js), with what the server can answer there
    ECT("Sign in to get {size}"), ECT("Your plan goes on your Echo account."), ECT("Continue with Discord"), ECT("or"), ECT("Email"), ECT("Send me a code"), ECT("The code from the email"), ECT("Type the code"),
    ECT("Six numbers, on their way to {email}. Good for 10 minutes."), ECT("New here? This also makes your Echo account. The [terms] and the [privacy policy] apply."), ECT("Send a new code"), ECT("Sent again"), ECT("Use another email"),
    ECT("Couldn't reach echoclip.link. Try again in a moment."), ECT("Enter a valid email address"), ECT("Wrong code"), ECT("The code expired - ask for a new one"), ECT("Too many wrong codes - ask for a new one"),
    ECT("Too many new Echo Cloud accounts from this network today - try again tomorrow"), ECT("A code was just sent - wait a moment before asking again"), ECT("Too many sign-in emails - try again in an hour")].length;
  const s = document.createElement("script"); s.type = "module"; s.src = "/buyplan.js"; document.head.append(s);
})();

// the tip box on /pricing (tip.js). Its texts stand here too, so they're translated with the rest.
if (document.querySelector('a[data-look^="tip"]')) (() => {
  [ECT("Your profile gets the Tipped Echo badge."), ECT("[Sign in] to get the Tipped Echo badge on your profile. You can also do that after the tip."), ECT("Close"), ECT("Give Echo a tip"), ECT("It helps keep Echo free. Your plan stays as it is."),
    ECT("Amount"), ECT("Other amount"), ECT("You pay on PayPal's page, with PayPal or a card."), ECT("[Apple Pay] works too, then [email us] for the badge."), ECT("Pay {sum} with PayPal"), ECT("From €2 to €500"), ECT("Opening PayPal…"),
    ECT("Pay with"), ECT("PayPal or card"), ECT("Crypto"), ECT("You pick the coin on NOWPayments' page and pay from your own wallet."), ECT("Pay {sum} with crypto"), ECT("Crypto works from €5 to €500"), ECT("Opening NOWPayments…")].length;
  const s = document.createElement("script"); s.src = "/tip.js"; document.head.append(s);
})();

// pressing an @handle copies it (atcopy.js), on every page
{ const s = document.createElement("script"); s.src = "/atcopy.js"; document.head.append(s); }
