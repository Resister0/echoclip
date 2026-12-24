// A small card about a person: rest the mouse on someone's picture on a clip page or the Community page and it shows
// their banner, picture, name, a line of their text and the numbers. The page after a change of plan shows somebody their own (echoCard).
(() => {
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const cache = new Map();
  const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const short = (n) => (n >= 1e6 ? `${(n / 1e6).toFixed(1).replace(/\.0$/, "")}M` : n >= 10000 ? `${Math.round(n / 1000)}k` : n >= 1000 ? `${(n / 1000).toFixed(1).replace(/\.0$/, "")}k` : String(n));
  const T = (t) => (window.ECHO_T && window.ECHO_T[t]) || t;
  const color = (c) => (/^#[0-9a-f]{6}$/i.test(c || "") ? c : "#7c5cff");

  const css = document.createElement("style");
  css.textContent = `
.nc{position:fixed;z-index:90;width:300px;border-radius:14px;overflow:hidden;background:#131316;border:1px solid #ffffff24;box-shadow:0 24px 60px #000a;color:#f5f5f7;text-decoration:none;opacity:0;transform:translateY(4px);transition:opacity .14s,transform .14s;font-size:14px;line-height:1.4}
.nc.on{opacity:1;transform:none}.nc.still{position:static;display:block;width:100%;max-width:340px;opacity:1;transform:none}
.nc__top{position:relative;height:88px;background-size:cover;background-position:center 35%;overflow:hidden}.nc__top video{width:100%;height:100%;object-fit:cover;display:block}.nc__top.v::after{content:"";position:absolute;inset:0;background:linear-gradient(#0000 40%,#131316cc)}
.nc__body{padding:0 16px 16px;margin-top:-30px;position:relative}
.nc__av{position:relative;width:60px;height:60px;border-radius:50%;display:grid;place-items:center;font-size:24px;font-weight:600;color:#fff;border:3px solid #131316;overflow:hidden}.nc__av:not(:has(*)){display:block;text-align:center;align-content:center;text-box:trim-both cap alphabetic}
.nc__av img,.nc__av video{width:100%;height:100%;object-fit:cover;display:block}
.nc__ring{position:relative;width:66px;height:66px;border-radius:50%;display:grid;place-items:center;overflow:hidden}
.nc__ring::before{content:"";position:absolute;inset:0;background:var(--rg)}
.nc__ring.turn::before{animation:nc-turn 4s linear infinite}.nc__ring.glow{box-shadow:0 0 18px var(--rc)}
.nc__ring .nc__av{width:60px;height:60px;border-width:2px}.nc__av[data-sq]{border-radius:27%}
@keyframes nc-turn{to{transform:rotate(1turn)}}
.nc__n{margin-top:8px;font-size:17px;font-weight:600;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.nc__h{color:#a0a0ab;font-size:12.5px}
.nc__b{margin-top:8px;color:#d6d6d6;display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;overflow-wrap:anywhere}
.nc__s{display:flex;gap:16px;margin-top:12px;color:#a0a0ab;font-size:12.5px}.nc__s b{color:#f5f5f7;font-weight:600;margin-right:4px}
@media(prefers-reduced-motion:reduce){.nc{transition:none}.nc__ring.turn::before{animation:none}}`;
  document.head.append(css);

  const get = (h) => {
    if (!cache.has(h)) cache.set(h, fetch(`/u/${h}/card`).then((r) => (r.ok ? r.json() : null)).catch(() => null));
    return cache.get(h);
  };
  const draw = (card, d) => {
    const c = color(d.color), c2 = d.color2 ? color(d.color2) : `color-mix(in srgb,${c} 35%,#fff)`;
    const h1 = d.hc1 ? color(d.hc1) : c, h2 = d.hc2 ? color(d.hc2) : d.color2 ? color(d.color2) : "#1e1e23";
    const top = d.top ? `background-image:linear-gradient(#0000 40%,#131316cc),url('${encodeURI(d.top)}')` : `background:linear-gradient(120deg,${h1},${h2})`;
    const moving = d.moving && !calm;
    const pic = moving && !d.gif ? `<video src="${esc(d.moving)}" muted loop playsinline autoplay${d.avatar ? ` poster="${esc(d.avatar)}"` : ""}></video>`
      : moving ? `<img src="${esc(d.moving)}" alt="">` : d.avatar ? `<img src="${esc(d.avatar)}" alt="">` : esc((d.name || d.handle)[0].toUpperCase());
    let av = `<span class="nc__av" style="background:${c}">${pic}</span>`;
    // the frame and the name's style come from the theme (the server builds them from checked colours); an older server only
    // sends ring / ringstyle / grad
    if (d.frame !== undefined) {
      const f1 = color(d.fc1), f2 = d.fc2 ? color(d.fc2) : c2, sq = d.frame === "square";
      // double = two thin rings in the two colours, dashed = one dashed line; the rest turn a colour ring
      const rg = d.frame === "double" ? `${f1};box-shadow:0 0 0 2px #131316,0 0 0 4px ${f2}` : d.frame === "dashed" ? `transparent;border:2px dashed ${f1}` : `conic-gradient(${f1},${f2},${f1})`;
      const turn = d.turn !== false && d.frame !== "double" && d.frame !== "dashed";
      if (d.frame !== "none") av = `<span class="nc__ring${turn ? " turn" : ""}${d.frame === "glow" ? " glow" : ""}" style="--rg:${rg.split(";")[0]};--rc:${f1}88${sq ? ";border-radius:30%" : ""}${rg.includes(";") ? ";" + rg.split(";")[1] : ""}">${sq ? av.replace('class="nc__av"', 'class="nc__av" data-sq') : av}</span>`;
    } else if (d.ring) av = `<span class="nc__ring${d.ringstyle === "still" ? "" : d.ringstyle === "glow" ? " turn glow" : " turn"}" style="--rg:conic-gradient(${c},${c2},${c});--rc:${c}88">${av}</span>`;
    const name = d.namestyle !== undefined ? (d.namestyle ? ` style="${esc(d.namestyle)}"` : "") : d.grad ? ` style="background:linear-gradient(90deg,${c},${c2});-webkit-background-clip:text;background-clip:text;color:transparent"` : "";
    card.href = `/u/${d.handle}`;
    // a short loop at the top (the card's own background) plays muted, or stays still for less motion
    const topv = d.topvid && d.top ? `<video src="${esc(d.top)}" muted loop playsinline${calm ? "" : " autoplay"}></video>` : "";
    card.innerHTML = `<div class="nc__top${topv ? " v" : ""}" style="${topv ? "" : top}">${topv}</div><div class="nc__body">${av}<div class="nc__n" data-raw${name}>${esc(d.name)}</div><div class="nc__h" data-raw>@${esc(d.handle)}</div>${d.bio ? `<div class="nc__b" data-raw>${esc(d.bio)}</div>` : ""}${d.followers === null ? "" : `<div class="nc__s"><span><b>${short(d.followers)}</b>${T(d.followers === 1 ? "follower" : "followers")}</span><span><b>${short(d.clips)}</b>${T(d.clips === 1 ? "public clip" : "public clips")}</span></div>`}</div>`;
  };
  // the same card standing on a page (after a change of plan): resolves to the element, or null for somebody without a page
  window.echoCard = async (h) => { const d = await get(h); if (!d) return null; const a = document.createElement("a"); a.className = "nc still"; draw(a, d); return a; };

  // from here on: over a picture, with a mouse only (phones open the profile on tap)
  if (!matchMedia("(hover: hover) and (pointer: fine)").matches) return;
  const card = document.createElement("a");
  card.className = "nc"; card.tabIndex = -1; card.setAttribute("aria-hidden", "true"); card.hidden = true;
  document.body.append(card);
  // below the name, or above it when there's no room; never off the side of the window. The site zooms the whole page on
  // big screens, so everything is worked out in the page's own pixels (measured boxes and the window come zoomed).
  const place = (b) => {
    const z = parseFloat(getComputedStyle(document.documentElement).zoom) || 1;
    const r = { top: b.top / z, bottom: b.bottom / z, left: b.left / z }, H = innerHeight / z, W = innerWidth / z, h = card.offsetHeight, w = 300;
    const below = r.bottom + 8 + h < H || r.top - 8 - h < 0;
    card.style.top = `${Math.round(below ? r.bottom + 8 : r.top - 8 - h)}px`;
    card.style.left = `${Math.round(Math.min(Math.max(8, r.left), W - w - 8))}px`;
  };

  // A picture and the name beside it are two links to the same person: they get one card, under the two of them. The box
  // around both counts only while it's one line or two high, so two comments by the same person stay two.
  const pair = (a) => {
    for (let p = a.parentElement, i = 0; p && i < 3; p = p.parentElement, i++) {
      if (p.querySelectorAll(`a[href="${a.getAttribute("href")}"]`).length > 1) return p.offsetHeight < 110 ? p : a;
    }
    return a;
  };
  // where the pair's picture and name are: the box itself can be as wide as the page
  const spot = (el, h) => {
    const r = [...(el.matches("a") ? [el] : el.querySelectorAll(`a[href="/u/${h}"]`))].map((x) => x.getBoundingClientRect());
    return { top: Math.min(...r.map((x) => x.top)), bottom: Math.max(...r.map((x) => x.bottom)), left: Math.min(...r.map((x) => x.left)) };
  };

  let link = null, openT = 0, shutT = 0;
  const shut = () => { clearTimeout(openT); card.classList.remove("on"); shutT = setTimeout(() => { card.hidden = true; card.innerHTML = ""; link = null; }, 150); };
  const later = () => { clearTimeout(shutT); shutT = setTimeout(shut, 180); };
  document.addEventListener("pointerover", (e) => {
    if (card.contains(e.target)) { clearTimeout(shutT); return; }
    const a = e.target.closest && e.target.closest("a[href]");
    // menu rows are not names: a card over the account menu covered its own rows
    const m = a && !a.closest(".ac__pop, [role=menu], [data-nocard]") && a.getAttribute("href").match(/^\/u\/([a-z0-9_]{3,20})$/);
    if (!m) { if (link) later(); return; }
    const el = pair(a);
    if (el === link) { clearTimeout(shutT); if (!card.hidden) card.classList.add("on"); return; }
    // only the picture opens it: the name is a plain link, its underline is enough (20 Dec 2026)
    if (!(e.target.closest("img, .fc") || a.getAttribute("aria-hidden") === "true")) { if (link) later(); return; }
    clearTimeout(openT); clearTimeout(shutT);
    link = el;
    openT = setTimeout(async () => {
      const d = await get(m[1]);
      if (!d || link !== el) return;
      draw(card, d); card.hidden = false; place(spot(el, m[1]));
      requestAnimationFrame(() => card.classList.add("on"));
    }, 400);
  });
  document.addEventListener("scroll", () => link && shut(), { passive: true });
  document.addEventListener("pointerdown", (e) => { if (link && !card.contains(e.target)) shut(); });
})();
