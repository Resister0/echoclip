// echoclip.link/clips: the search box's suggestions, and the clips of the people somebody follows (only their own
// session knows who that is).
(() => {
  const form = document.querySelector(".cl-find");
  if (!form) return;
  const input = form.querySelector("input"), list = form.querySelector(".cl-sug");
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const many = (n, a, b) => `${n} ${n === 1 ? a : b}`;
  let timer = 0, asked = "", shown = "";
  const rows = () => [...list.querySelectorAll("a")];
  const close = () => { list.hidden = true; input.setAttribute("aria-expanded", "false"); };
  const all = (q) => `/clips?q=${encodeURIComponent(q)}`;
  const draw = (x) => {
    if (x.q !== input.value.trim()) return;
    shown = x.q;
    const part = (title, items, row) => (items.length ? `<p>${title}</p>${items.map(row).join("")}` : "");
    const html = part("Games", x.games, (g) => `<a href="${esc(g.href)}">${g.html}<span data-raw><b>${esc(g.name)}</b></span><em>${many(g.n, "clip", "clips")}</em></a>`)
      + part("People", x.people, (p) => `<a href="${esc(p.href)}">${p.html}<span data-raw><b>${esc(p.name)}</b><small>@${esc(p.handle)}</small></span><em>${p.n ? many(p.n, "clip", "clips") : ""}</em></a>`)
      + part("Clips", x.clips, (c) => `<a class="cs" href="${esc(c.href)}">${c.thumb ? `<img src="${esc(c.thumb)}" alt="" loading="lazy">` : "<i></i>"}<span data-raw><b>${esc(c.name)}</b><small>${esc([c.by, c.game].filter(Boolean).join(" · "))}</small></span></a>`);
    list.innerHTML = html ? `${html}<a class="all" href="${esc(all(x.q))}">See everything for “${esc(x.q)}”</a>` : `<div class="none">Nothing found for “${esc(x.q)}”.</div>`;
    list.hidden = false;
    input.setAttribute("aria-expanded", "true");
  };
  const ask = () => {
    const q = input.value.trim();
    if (q.length < 2) { close(); return; }
    if (q === shown) { list.hidden = false; return; }
    if (q === asked) return;
    asked = q;
    fetch(`/clips/find?q=${encodeURIComponent(q)}`).then((r) => (r.ok ? r.json() : null)).then((x) => { if (x) draw(x); }).catch(() => {});
  };
  input.setAttribute("aria-expanded", "false");
  input.addEventListener("input", () => { clearTimeout(timer); timer = setTimeout(ask, 180); });
  input.addEventListener("focus", () => { if (input.value.trim().length >= 2) ask(); });
  input.addEventListener("keydown", (e) => {
    const r = rows(), at = r.findIndex((a) => a.classList.contains("on"));
    if (e.key === "Escape") { if (!list.hidden) { e.preventDefault(); close(); } return; }
    if ((e.key === "ArrowDown" || e.key === "ArrowUp") && !list.hidden && r.length) {
      e.preventDefault();
      const next = e.key === "ArrowDown" ? (at + 1) % r.length : (at <= 0 ? r.length : at) - 1;
      r.forEach((a, i) => a.classList.toggle("on", i === next));
      r[next].scrollIntoView({ block: "nearest" });
    } else if (e.key === "Enter" && at >= 0 && !list.hidden) { e.preventDefault(); location.href = r[at].href; }
  });
  form.addEventListener("submit", (e) => { if (input.value.trim().length < 2) e.preventDefault(); });
  document.addEventListener("pointerdown", (e) => { if (!form.contains(e.target)) close(); });
  form.addEventListener("focusout", (e) => { if (!form.contains(e.relatedTarget)) close(); });
})();

(() => {
  const box = document.getElementById("follow");
  if (!box) return;
  const say = (html) => { box.innerHTML = `<div class="cl-empty">${html}</div>`; };
  let token = "";
  try { token = localStorage.getItem("echo_site_token") || ""; } catch { /* private window */ }
  if (!token) return say('<p>Sign in to see the clips of the people you follow.</p><p><a class="cl-btn" href="/signin?next=/clips?sort=following">Sign in</a></p>');
  fetch("/my/feed", { headers: { authorization: "Bearer " + token } }).then(async (r) => {
    if (r.status === 401) return say('<p>Sign in to see the clips of the people you follow.</p><p><a class="cl-btn" href="/signin?next=/clips?sort=following">Sign in</a></p>');
    if (!r.ok) return say("<p>Couldn't load the clips right now. Try again in a moment.</p>");
    const x = await r.json();
    if (!x.html) return say("<p>Nothing here yet. Follow somebody on their profile page and their public clips show up here.</p>");
    box.innerHTML = `<div class="cl-grid">${x.html}</div>`;
  }).catch(() => say("<p>Couldn't reach echoclip.link. Try again in a moment.</p>"));
})();

// ----- a clip plays in its picture while the mouse rests on it, without sound -----
// Only with a mouse, and not with less motion or a browser that saves data. A clip the browser can't
// play just keeps its picture. It asks for the file itself, not the clip's page, so it doesn't count as a view.
(() => {
  if (!matchMedia("(hover: hover) and (pointer: fine)").matches) return;
  const calm = matchMedia("(prefers-reduced-motion: reduce)"), saving = navigator.connection && navigator.connection.saveData;
  const clock = (t) => `${Math.floor(t / 60)}:${String(Math.floor(t % 60)).padStart(2, "0")}`;
  let cur = null;
  const stop = () => {
    if (!cur) return;
    const { v, b, text, wait } = cur;
    cur = null; clearTimeout(wait);
    if (b) b.textContent = text;
    // without its address the browser stops loading the rest of the file
    if (v) { v.classList.remove("go"); setTimeout(() => { v.removeAttribute("src"); v.load(); v.remove(); }, 160); }
  };
  document.addEventListener("pointerover", (e) => {
    // only on the picture itself: on the text under it the picture stays as it is
    const box = e.target.closest && e.target.closest(".cc__p,.th"), th = box && (box.matches(".th[data-v]") ? box : box.querySelector(".th[data-v]"));
    if (cur && cur.th === th) return;
    stop();
    if (!th || calm.matches || saving) return;
    const b = th.querySelector("b"), me = cur = { th, b, text: b ? b.textContent : "" };
    // a mouse that only passes over loads nothing
    me.wait = setTimeout(() => {
      const v = me.v = document.createElement("video");
      v.muted = true; v.loop = true; v.playsInline = true; v.disablePictureInPicture = true; v.src = th.dataset.v;
      v.addEventListener("playing", () => v.classList.add("go"), { once: true });
      v.addEventListener("timeupdate", () => { if (cur === me && b && v.duration) b.textContent = clock(Math.max(0, v.duration - v.currentTime)); });
      th.append(v);
      if (b) th.append(b);
      v.play().catch(() => {});
    }, 220);
  });
  document.addEventListener("pointerleave", stop);
  addEventListener("blur", stop);
  addEventListener("pagehide", stop);
})();

// ----- a game's colour: the strongest one in its own icon -----
(() => {
  const strongest = (img) => {
    const c = document.createElement("canvas"); c.width = c.height = 24;
    const g = c.getContext("2d", { willReadFrequently: true });
    g.drawImage(img, 0, 0, 24, 24);
    const d = g.getImageData(0, 0, 24, 24).data, bins = new Map();
    for (let i = 0; i < d.length; i += 4) {
      const [r, gr, b, a] = [d[i], d[i + 1], d[i + 2], d[i + 3]], hi = Math.max(r, gr, b), lo = Math.min(r, gr, b);
      if (a < 160 || hi < 70 || hi - lo < 40) continue;   // see-through, nearly black or grey
      const k = `${r >> 5},${gr >> 5},${b >> 5}`, x = bins.get(k) || [0, 0, 0, 0];
      x[0] += r; x[1] += gr; x[2] += b; x[3]++; bins.set(k, x);
    }
    // many dots of a bright colour win over as many of a dark one
    const score = (x) => Math.max(x[0], x[1], x[2]), top = [...bins.values()].sort((a, b) => score(b) - score(a))[0];
    return top ? `rgb(${top.slice(0, 3).map((v) => Math.round(v / top[3])).join(",")})` : "#8a8a93";
  };
  for (const box of document.querySelectorAll("[data-tint]")) {
    const img = box.querySelector("img.gi");
    if (!img) continue;
    const go = () => { try { box.style.setProperty("--g", strongest(img)); } catch { /* no colour then */ } };
    img.loading = "eager";
    if (img.complete && img.naturalWidth) go(); else img.addEventListener("load", go, { once: true });
  }
})();
