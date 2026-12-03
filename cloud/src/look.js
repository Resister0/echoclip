// How a profile page looks beyond name, picture and colours (2 Dec 2026). Free: a featured clip, top games and numbers, in the
// order you pick. Echo Premium adds a background behind the page (a short muted loop from one of your clips, or a picture), a
// picture banner, a moving profile picture, the name in your two colours, ring styles, and the Best moments, Setup and About
// boxes. Files live in R2 under look/<user>/<kind>. A plan that ends falls back to the free look; the files stay.
const now = () => Math.floor(Date.now() / 1000);

export const LOOK_COLUMNS = [["bg", "TEXT"], ["bgv", "INTEGER NOT NULL DEFAULT 0"], ["bgstill", "TEXT"], ["banner", "TEXT"], ["bannerv", "INTEGER NOT NULL DEFAULT 0"],
  ["av", "TEXT"], ["avv", "INTEGER NOT NULL DEFAULT 0"], ["grad", "INTEGER NOT NULL DEFAULT 0"], ["ringstyle", "TEXT"], ["featured", "TEXT"], ["cases", "TEXT"]];

/// what may be uploaded: the column it's kept in, the biggest size, the kinds of file
const MEDIA = {
  bg: { col: "bg", max: 3_600_000, types: ["image/webp", "image/jpeg", "image/png", "video/webm", "video/mp4"] },
  bgstill: { col: "bgstill", max: 700_000, types: ["image/webp", "image/jpeg", "image/png"] },
  banner: { col: "banner", max: 900_000, types: ["image/webp", "image/jpeg", "image/png"] },
  av: { col: "av", max: 1_300_000, types: ["video/webm", "video/mp4", "image/gif"] },
};
const VER = { bg: "bgv", bgstill: "bgv", banner: "bannerv", av: "avv" };
// the About text went (the bio says it); its links stand under the bio, so About isn't a box any more
export const BOXES = ["featured", "games", "numbers", "moments", "setup"];
const PREMIUM_BOXES = new Set(["moments", "setup"]);
const SETUP = [["gpu", "Graphics"], ["cpu", "Processor"], ["monitor", "Monitor"], ["mouse", "Mouse"], ["keyboard", "Keyboard"], ["headset", "Headset"], ["records", "Records"]];
/// links are names on known sites, never a free address (nobody can hide a scam link in a profile)
const LINKS = {
  twitch: ["Twitch", "#9146ff", (v) => `https://twitch.tv/${v}`], youtube: ["YouTube", "#ff3b30", (v) => `https://youtube.com/@${v}`],
  kick: ["Kick", "#53fc18", (v) => `https://kick.com/${v}`], tiktok: ["TikTok", "#ff0050", (v) => `https://tiktok.com/@${v}`],
  x: ["X", "#a0a0ab", (v) => `https://x.com/${v}`], steam: ["Steam", "#1b9cfc", (v) => `https://steamcommunity.com/id/${v}`],
  discord: ["Discord", "#5865f2", null],
};
export const MOMENT_LABELS = ["Ace", "Clutch", "4K", "3K", "Goal", "Save", "Hat trick", "Rampage", "Win", "Achievement", "Funny", "Fail", "Lucky"];
const RINGS = ["turn", "still", "glow"];

/// the file kind a few first bytes say (the header the browser sends isn't trusted)
export function sniff(b) {
  const s = (i, t) => [...t].every((c, k) => b[i + k] === c.charCodeAt(0));
  if (b[0] === 0xff && b[1] === 0xd8 && b[2] === 0xff) return "image/jpeg";
  if (b[0] === 0x89 && s(1, "PNG")) return "image/png";
  if (s(0, "RIFF") && s(8, "WEBP")) return "image/webp";
  if (s(0, "GIF8")) return "image/gif";
  if (b[0] === 0x1a && b[1] === 0x45 && b[2] === 0xdf && b[3] === 0xa3) return "video/webm";
  if (s(4, "ftyp")) return "video/mp4";
  return "";
}

/// POST /profile/media?kind=bg|bgstill|banner|av (the file as the body) or ?kind=..&remove=1
export async function lookMedia(req, user, env, url, L) {
  const kind = url.searchParams.get("kind") || "", m = MEDIA[kind];
  if (!m) return L.fail("Unknown kind of picture");
  const p = await L.profileOf(env, user.id);
  if (!p) return L.fail("Make your profile first");
  const paused = await L.suspension(env, user.id);
  if (paused) return L.fail(L.suspendedText(paused), 403);
  if (url.searchParams.get("remove")) {
    const kinds = kind === "bg" ? ["bg", "bgstill"] : [kind];
    for (const k of kinds) await env.BUCKET.delete(`look/${user.id}/${k}`);
    await env.DB.prepare(`UPDATE profiles SET ${kinds.map((k) => `${MEDIA[k].col} = NULL`).join(", ")}, updated = ? WHERE user_id = ?`).bind(now(), user.id).run();
    return L.json({ ok: true });
  }
  if (!(await L.perks(env, user))) return L.fail("Backgrounds, banners and moving pictures come with Echo Premium", 403);
  if (!(await L.allow(env, `look:${user.id}`, 40, 3600))) return L.fail("Slow down a little - try again in a while", 429);
  if (Number(req.headers.get("content-length") || 0) > m.max) return L.fail(tooBig(m.max), 413);
  const bytes = new Uint8Array(await req.arrayBuffer());
  if (bytes.length > m.max) return L.fail(tooBig(m.max), 413);
  const type = bytes.length > 100 ? sniff(bytes) : "";
  if (!m.types.includes(type)) return L.fail(kind === "av" ? "That needs to be a short video (WebM / MP4) or a GIF" : kind === "bg" ? "That needs to be a picture or a short video" : "That needs to be a picture (WebP, JPEG or PNG)");
  await env.BUCKET.put(`look/${user.id}/${kind}`, bytes, { httpMetadata: { contentType: type } });
  const v = (p[VER[kind]] || 0) + 1;
  await env.DB.prepare(`UPDATE profiles SET ${m.col} = ?, ${VER[kind]} = ?, updated = ? WHERE user_id = ?`).bind(type, v, now(), user.id).run();
  return L.json({ ok: true, type, url: `/u/${p.handle}/${kind}?v=${v}` });
}
const tooBig = (max) => `That file is too big - up to ${(max / 1e6).toFixed(1).replace(/\.0$/, "")} MB`;

/// GET /u/<handle>/<kind>: the file, with byte ranges for the video player
export async function lookFile(req, env, handle, kind) {
  const m = MEDIA[kind];
  const p = m && await env.DB.prepare(`SELECT user_id, ${m.col} AS t FROM profiles WHERE handle = ?`).bind(handle).first();
  if (!p || !p.t) return new Response("not found", { status: 404 });
  const key = `look/${p.user_id}/${kind}`, range = req.headers.get("range");
  const o = await env.BUCKET.get(key, range ? { range: req.headers } : undefined);
  if (!o) return new Response("not found", { status: 404 });
  const h = { "content-type": p.t, "cache-control": "public, max-age=31536000, immutable", "accept-ranges": "bytes", "x-content-type-options": "nosniff" };
  if (range && o.range) {
    const start = o.range.offset || 0, len = o.range.length ?? (o.size - start);
    return new Response(req.method === "HEAD" ? null : o.body, { status: 206, headers: { ...h, "content-range": `bytes ${start}-${start + len - 1}/${o.size}`, "content-length": String(len) } });
  }
  return new Response(req.method === "HEAD" ? null : o.body, { headers: { ...h, "content-length": String(o.size) } });
}

/// the boxes as kept: { order, off, moments: [{id, label}], setup: {...}, about: { text, links: [{k, v}] } }
export function casesOf(p) {
  let c = {};
  try { c = JSON.parse(p.cases || "{}") || {}; } catch { c = {}; }
  const order = (Array.isArray(c.order) ? c.order : []).filter((x) => BOXES.includes(x));
  for (const b of BOXES) if (!order.includes(b)) order.push(b);
  return { order, off: Array.isArray(c.off) ? c.off.filter((x) => BOXES.includes(x)) : [], moments: Array.isArray(c.moments) ? c.moments : [],
    setup: c.setup && typeof c.setup === "object" ? c.setup : {}, about: c.about && typeof c.about === "object" ? c.about : { text: "", links: [] } };
}

/// POST /profile/look: { featured, grad, ringstyle, order, off, moments, setup, about }
export async function lookSave(req, user, env, L) {
  const p = await L.profileOf(env, user.id);
  if (!p) return L.fail("Make your profile first");
  const paused = await L.suspension(env, user.id);
  if (paused) return L.fail(L.suspendedText(paused), 403);
  if (!(await L.allow(env, `lookset:${user.id}`, 60, 3600))) return L.fail("Slow down a little - try again in a while", 429);
  const b = await L.body(req), t = (x, n) => L.cleanText(x, n);
  const old = casesOf(p);
  // the featured clip: one of my own public-able links (no password, no view limit, not hidden)
  let featured = p.featured || "";
  if (b.featured !== undefined) {
    featured = String(b.featured || "");
    if (featured) {
      const s = await env.DB.prepare("SELECT id FROM shares WHERE id = ? AND user_id = ? AND hidden = 0 AND gate IS NULL AND kind != 'image' AND (expires = 0 OR expires > ?)").bind(featured, user.id, now()).first();
      if (!s) return L.fail("That clip can't be featured - it isn't yours, is gone, or has a password / view limit");
    }
  }
  const order = Array.isArray(b.order) ? [...new Set(b.order.filter((x) => BOXES.includes(x)))] : old.order;
  const off = Array.isArray(b.off) ? [...new Set(b.off.filter((x) => BOXES.includes(x)))] : old.off;
  let moments = old.moments;
  if (Array.isArray(b.moments)) {
    moments = [];
    for (const x of b.moments.slice(0, 4)) {
      const id = String(x && x.id || ""), label = t(x && x.label, 14) || "Moment";
      const s = id && await env.DB.prepare("SELECT id FROM shares WHERE id = ? AND user_id = ? AND hidden = 0 AND gate IS NULL AND (expires = 0 OR expires > ?)").bind(id, user.id, now()).first();
      if (s) moments.push({ id, label });
    }
  }
  const pick = (x) => Object.fromEntries(SETUP.map(([k]) => [k, t(x[k], 48)]).filter(([, v]) => v));
  // `setup` replaces the box (the website); `setup_add` only fills in what it brings (Echo: graphics card, processor, quality)
  const setup = b.setup && typeof b.setup === "object" ? pick(b.setup) : b.setup_add && typeof b.setup_add === "object" ? { ...old.setup, ...pick(b.setup_add) } : old.setup;
  let about = old.about;
  if (b.about && typeof b.about === "object") {
    const links = (Array.isArray(b.about.links) ? b.about.links : []).slice(0, 6)
      // a pasted address (twitch.tv/mira, youtube.com/@mira) keeps only the name at the end
      .map((x) => ({ k: String(x && x.k || ""), v: String(x && x.v || "").trim().replace(/[?#].*$/, "").split("/").filter(Boolean).pop()?.replace(/^@/, "") || "" }))
      .filter((x) => LINKS[x.k] && /^[A-Za-z0-9_.\-]{2,40}$/.test(x.v));
    about = { text: t(b.about.text, 300), links };
  }
  // the word list looks at what people write here, like a bio
  const words = [about.text, ...Object.values(setup), ...moments.map((x) => x.label), ...about.links.map((x) => x.v)].join(" ");
  const no = await L.checkProfile(env, { handle: p.handle, old: true, name: "", bio: words });
  if (no) return L.fail(no);
  const grad = b.grad !== undefined ? (b.grad ? 1 : 0) : p.grad || 0;
  const ringstyle = b.ringstyle !== undefined ? (RINGS.includes(b.ringstyle) ? b.ringstyle : "turn") : p.ringstyle || "turn";
  await env.DB.prepare("UPDATE profiles SET featured = ?, grad = ?, ringstyle = ?, cases = ?, updated = ? WHERE user_id = ?")
    .bind(featured || null, grad, ringstyle, JSON.stringify({ order, off, moments, setup, about }), now(), user.id).run();
  return L.json({ ok: true });
}

/// what /profile/me says about the look (the owner sees all of it, also what only shows with Premium)
export function lookMe(p) {
  const f = (kind, col, v) => (p[col] ? `/u/${p.handle}/${kind}?v=${p[v]}` : "");
  return { featured: p.featured || "", grad: !!p.grad, ringstyle: p.ringstyle || "turn", cases: casesOf(p),
    bg: f("bg", "bg", "bgv"), bg_type: p.bg || "", bgstill: f("bgstill", "bgstill", "bgv"), banner: f("banner", "banner", "bannerv"), av: f("av", "av", "avv"), av_type: p.av || "",
    labels: MOMENT_LABELS, links: Object.fromEntries(Object.entries(LINKS).map(([k, x]) => [k, x[0]])), setup_fields: SETUP };
}

/// a profile's files go with it
export async function lookDrop(env, userId) {
  for (const k of Object.keys(MEDIA)) await env.BUCKET.delete(`look/${userId}/${k}`);
}
/// a moderator clears the look: files, boxes' text, featured clip stays (it's a clip that passed the clip rules)
export async function lookClear(env, userId) {
  await lookDrop(env, userId);
  await env.DB.prepare("UPDATE profiles SET bg = NULL, bgstill = NULL, banner = NULL, av = NULL, cases = NULL WHERE user_id = ?").bind(userId).run();
}

const short = (n) => (n >= 1e6 ? `${(n / 1e6).toFixed(1).replace(/\.0$/, "")}M` : n >= 10000 ? `${Math.round(n / 1000)}k` : n >= 1000 ? `${(n / 1000).toFixed(1).replace(/\.0$/, "")}k` : String(n));
const len = (d) => (d ? `${Math.floor(d / 60)}:${String(Math.round(d % 60)).padStart(2, "0")}` : "");

/// the parts of the profile page that come from the look. `d` = { color, color2, pro, open (public clips), total, esc, titleOf, gameOf }
export async function lookPage(env, p, d) {
  const { esc, pro } = d, c = casesOf(p), t = now();
  const url = (kind, col, v) => `/u/${p.handle}/${kind}?v=${p[v]}`;
  let css = "", bg = "", avatar = "";
  if (pro && p.bg) {
    const still = p.bgstill ? ` poster="${url("bgstill", "bgstill", "bgv")}"` : "";
    bg = p.bg.startsWith("video/")
      ? `<div class="bgclip" aria-hidden="true"><video muted loop playsinline${still} data-src="${url("bg", "bg", "bgv")}"></video></div>`
      : `<div class="bgclip" aria-hidden="true"><img src="${url("bg", "bg", "bgv")}" alt=""></div>`;
    css += `.bgclip{position:absolute;left:0;right:0;top:0;height:min(860px,92vh);z-index:-1;overflow:hidden;pointer-events:none}
.bgclip video,.bgclip img{width:100%;height:100%;object-fit:cover;opacity:.55}
.bgclip:after{content:"";position:absolute;inset:0;background:linear-gradient(180deg,#0a0a0a55 0%,#0a0a0a99 45%,#0a0a0a 100%),radial-gradient(70% 60% at 50% 0%,transparent,#0a0a0acc)}
.box{background:#131316f0}
.hcard{margin:0 -11px;background:#0c0c0ff2;border:1px solid #ffffff1a;border-radius:22px;padding:10px 10px 26px}.hcard .banner{border-radius:14px}`;
  }
  if (pro && p.banner) css += `.banner{background:url(${url("banner", "banner", "bannerv")}) center 35%/cover;border-color:#ffffff26;box-shadow:inset 0 -90px 80px -40px #0a0a0acc}`;
  if (pro && p.av) {
    const src = url("av", "av", "avv");
    avatar = p.av === "image/gif" ? `<img class="av" src="${src}" alt="">` : `<video class="av" src="${src}" muted loop playsinline autoplay${p.avatar ? ` poster="/u/${p.handle}/avatar.jpg?v=${p.avatar}"` : ""}></video>`;
  }
  // without a second colour the name fades from the main colour to a light tint of it
  if (pro && p.grad) css += `h1{background:linear-gradient(90deg,${d.color},${d.color2 || `color-mix(in srgb,${d.color} 35%,#fff)`});-webkit-background-clip:text;background-clip:text;color:transparent}`;
  if (pro && p.ringstyle === "still") css += `.ring{animation:none}`;
  if (pro && p.ringstyle === "glow") css += `.ring{animation:ring 6s linear infinite,glow 3s ease-in-out infinite}@keyframes glow{50%{box-shadow:0 0 28px ${d.color}aa}}`;

  // the boxes, in the order picked
  const box = {};
  if (p.featured) {
    const s = await env.DB.prepare("SELECT * FROM shares WHERE id = ? AND user_id = ? AND hidden = 0 AND gate IS NULL AND (expires = 0 OR expires > ?)").bind(p.featured, p.user_id, t).first();
    if (s) {
      const game = d.gameOf(s);
      box.featured = `<div class="feat"><a class="clip" href="/s/${s.id}"><span class="th">${s.thumb ? `<img src="/s/${s.id}.jpg" alt="">` : ""}<span class="play"><svg viewBox="0 0 24 24"><path d="M8 5v14l11-7z"/></svg></span>${s.dur ? `<b>${len(s.dur)}</b>` : ""}</span></a>
<div><span class="ftag">Featured</span><h2>${esc(d.titleOf(s))}</h2><p>${[game, s.created ? new Date(s.created * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" }) : ""].filter(Boolean).map(esc).join(" · ")}</p><div class="fs"><span><b>${short(s.views || 0)}</b>view${s.views === 1 ? "" : "s"}</span>${s.public > 0 ? `<span><b>${short(s.likes || 0)}</b>like${s.likes === 1 ? "" : "s"}</span><span><b>${short(s.comments || 0)}</b>comment${s.comments === 1 ? "" : "s"}</span>` : ""}</div><a class="fbtn fwatch" href="/s/${s.id}">Watch</a></div></div>`;
    }
  }
  const games = new Map();
  for (const s of d.open) if (s.game) { const g = games.get(s.game) || { n: 0, s }; g.n++; games.set(s.game, g); }
  // with one clip per game it would only repeat the clip list below
  if ([...games.values()].some((g) => g.n > 1)) {
    const top = [...games].sort((a, b) => b[1].n - a[1].n).slice(0, 4);
    box.games = `<div class="box"><h2>Top games <i>from the clips</i></h2><div class="gts" style="--n:${top.length}">${top.map(([g, x]) => `<a class="gt" href="#clips" data-g="${esc(g)}">${x.s.thumb ? `<img src="/s/${x.s.id}.jpg" alt="" loading="lazy">` : ""}<span><b>${esc(g)}</b><small>${x.n} clip${x.n === 1 ? "" : "s"}</small></span></a>`).join("")}</div></div>`;
  }
  const likes = await env.DB.prepare("SELECT SUM(likes) AS n, SUM(comments) AS c FROM shares WHERE user_id = ? AND public > 0 AND hidden = 0").bind(p.user_id).first();
  const days = Math.max(1, Math.round((t - (p.created || t)) / 86400));
  box.numbers = `<div class="box"><h2>Numbers</h2><div class="st"><div><b>${short((likes && likes.n) || 0)}</b><span>like${likes && likes.n === 1 ? "" : "s"}</span></div><div><b>${short((likes && likes.c) || 0)}</b><span>comment${likes && likes.c === 1 ? "" : "s"}</span></div><div><b>${games.size}</b><span>game${games.size === 1 ? "" : "s"} clipped</span></div><div><b>${short(days)}</b><span>day${days === 1 ? "" : "s"} with Echo</span></div></div></div>`;
  if (pro && c.moments.length) {
    const rows = [];
    for (const m of c.moments) {
      const s = await env.DB.prepare("SELECT * FROM shares WHERE id = ? AND user_id = ? AND hidden = 0 AND gate IS NULL AND (expires = 0 OR expires > ?)").bind(m.id, p.user_id, t).first();
      if (s) rows.push(`<a class="mo" href="/s/${s.id}">${s.thumb ? `<img src="/s/${s.id}.jpg" alt="" loading="lazy">` : `<span class="nopic"></span>`}<span class="tag">${esc(m.label)}</span><small>${esc(d.titleOf(s))}</small></a>`);
    }
    if (rows.length) box.moments = `<div class="box"><h2>Best moments</h2><div class="mos" style="--n:${rows.length}">${rows.join("")}</div></div>`;
  }
  const su = SETUP.filter(([k]) => c.setup[k]);
  if (pro && su.length) box.setup = `<div class="box"><h2>Setup</h2><dl class="su">${su.map(([k, n]) => `<dt>${n}</dt><dd>${esc(c.setup[k])}</dd>`).join("")}</dl></div>`;
  let linkRow = "";
  if (pro && (c.about.links || []).length) {
    const links = (c.about.links || []).filter((x) => LINKS[x.k]).map((x) => {
      const [n, col, f] = LINKS[x.k];
      return f ? `<a href="${esc(f(x.v))}" rel="nofollow noopener ugc" target="_blank"><i style="background:${col}"></i>${n}</a>` : `<span><i style="background:${col}"></i>${n}: ${esc(x.v)}</span>`;
    });
    if (links.length) linkRow = `<div class="lk">${links.join("")}</div>`;
  }
  const order = c.order.filter((k) => box[k] && !c.off.includes(k) && (pro || !PREMIUM_BOXES.has(k)));
  const featured = order.includes("featured") ? box.featured : "";
  // picture boxes take the whole row; a text box pairs with the next text box, pulled up if a picture box is in between,
  // so no box stands next to a hole. One left over takes the whole row.
  const small = (k) => k !== "games" && k !== "moments", wide = (k) => box[k].replace('class="box', 'class="box wide');
  const rest = order.filter((k) => k !== "featured"), cells = [];
  while (rest.length) {
    const k = rest.shift();
    if (!small(k)) { cells.push(wide(k)); continue; }
    const j = rest.findIndex(small);
    cells.push(...(j < 0 ? [wide(k)] : [box[k], box[rest.splice(j, 1)[0]]]));
  }
  const grid = cells.join("");
  css += BOX_CSS(d.color, d.ink || "#fff");
  return { css, bg, avatar, links: linkRow, featured: featured ? p.featured : "", boxes: (order.indexOf("featured") === 0 ? featured + (grid ? `<div class="cases">${grid}</div>` : "") : (grid ? `<div class="cases">${grid}</div>` : "") + featured) };
}

/// GET /u/<handle>/card: the small card that opens over a name on clip pages and the Community page. Not a visit; cached 5 minutes.
export async function lookCard(env, handle, L) {
  const p = await env.DB.prepare("SELECT * FROM profiles WHERE handle = ?").bind(handle).first();
  const paused = p && await L.suspension(env, p.user_id);
  if (!p || (paused && paused.hide)) return new Response("{}", { status: 404, headers: { "content-type": "application/json" } });
  const owner = await env.DB.prepare("SELECT id, email, polar_sub, sub_cents FROM users WHERE id = ?").bind(p.user_id).first();
  const pro = owner ? await L.perks(env, owner) : false;
  const f = await env.DB.prepare("SELECT COUNT(*) AS n FROM follows WHERE followee = ?").bind(p.user_id).first();
  const c = await env.DB.prepare("SELECT COUNT(*) AS n FROM shares WHERE user_id = ? AND public > 0 AND hidden = 0 AND gate IS NULL").bind(p.user_id).first();
  const url = (kind, v) => `/u/${p.handle}/${kind}?v=${p[v]}`;
  // the card's picture: the banner, else the background's still (or the background itself when it's a picture)
  const top = !pro ? "" : p.banner ? url("banner", "bannerv") : p.bgstill ? url("bgstill", "bgv") : p.bg && p.bg.startsWith("image/") ? url("bg", "bgv") : "";
  const color = L.cleanColor(p.color), color2 = pro && p.color2 ? L.cleanColor(p.color2) : "";
  return new Response(JSON.stringify({
    handle: p.handle, name: p.name || p.handle, bio: (p.bio || "").slice(0, 140), color, color2, grad: pro && !!p.grad,
    ring: pro && !!p.ring, ringstyle: p.ringstyle || "turn", avatar: p.avatar ? `/u/${p.handle}/avatar.jpg?v=${p.avatar}` : "",
    moving: pro && p.av ? url("av", "avv") : "", gif: pro && p.av === "image/gif", top, pro,
    followers: (f && f.n) || 0, clips: (c && c.n) || 0, since: p.created || 0,
  }), { headers: { "content-type": "application/json", "cache-control": "public, max-age=300" } });
}

const BOX_CSS = (color, ink) => `
.feat{display:grid;grid-template-columns:minmax(0,1.7fr) minmax(240px,1fr);gap:28px;align-items:center;margin-top:40px}
.feat .clip,.feat .clip:hover{transform:none}.feat .th{transform:translateZ(0);isolation:isolate;transition:box-shadow .2s}
.feat .th{border-radius:20px}.feat .th .play{opacity:1;width:64px;height:64px;margin:-32px 0 0 -32px}.feat .play svg{width:28px;height:28px}
.ftag{display:inline-block;font-size:12px;font-weight:600;letter-spacing:.04em;text-transform:uppercase;color:${color};margin-bottom:10px}
.feat a.fwatch{display:inline-flex;align-items:center;margin-top:24px;text-decoration:none;color:${ink}}
.feat h2{margin:0;color:#f5f5f7;font-size:26px;font-weight:500;letter-spacing:-.02em;line-height:1.15;overflow-wrap:anywhere}.feat p{color:#a3a3a3;margin-top:8px}
.fs{display:flex;gap:24px;margin-top:20px}.fs span{color:#a0a0ab;font-size:13px}.fs b{display:block;color:#f5f5f7;font-size:20px;font-weight:500}
.cases{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:20px;margin-top:40px}
.box{border:1px solid #ffffff1c;background:#131316;border-radius:20px;padding:22px 24px;min-width:0}.box.wide{grid-column:1/-1}
.box h2{margin:0 0 16px;font-size:13px;font-weight:500;letter-spacing:.06em;text-transform:uppercase;color:#a0a0ab;margin-bottom:16px;display:flex;justify-content:space-between;gap:12px}
.box h2 i{font-style:normal;text-transform:none;letter-spacing:0;color:#8e8e98}
.gts,.mos{display:grid;grid-template-columns:repeat(var(--n,4),minmax(0,1fr));gap:12px}.gts[style*="--n:1"] .gt,.gts[style*="--n:2"] .gt{aspect-ratio:16/6}
.gt{position:relative;display:block;border-radius:14px;overflow:hidden;aspect-ratio:16/8;background:linear-gradient(135deg,${color}33,#1e1e23)}.gt img{width:100%;height:100%;object-fit:cover;transition:transform .5s}.gt:hover img{transform:scale(1.03)}
.gt span{position:absolute;inset:auto 0 0 0;padding:28px 12px 10px;background:linear-gradient(transparent,#000c)}.gt b{display:block;font-weight:500;font-size:15px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.gt small{color:#c4c4c4;font-size:12.5px}
.mo{position:relative;display:block;min-width:0}.mo img,.mo .nopic{width:100%;aspect-ratio:16/9;object-fit:cover;border-radius:10px;display:block;background:#1e1e23}
.mo .tag{position:absolute;left:6px;top:6px;font-size:12px;font-weight:600;padding:2px 8px;border-radius:6px;background:${color};color:#fff}.mo small{display:block;color:#a3a3a3;font-size:12.5px;margin-top:6px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.st{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:16px 8px}.st b{display:block;font-family:"JetBrains Mono",monospace;font-size:24px;font-weight:600;color:#f5f5f7}.st span{color:#a0a0ab;font-size:13px}.wide .st{grid-template-columns:repeat(4,minmax(0,1fr))}
.su{display:grid;grid-template-columns:auto 1fr;gap:9px 18px;font-size:14.5px}.su dt{color:#a0a0ab}.su dd{margin:0;color:#e6e6e6;overflow-wrap:anywhere}.wide .su{grid-template-columns:auto 1fr auto 1fr;column-gap:24px}
.lk{display:flex;gap:8px;flex-wrap:wrap;margin:16px 32px 0}@media(max-width:640px){.lk{margin:14px 8px 0}}
.lk a,.lk span{display:inline-flex;align-items:center;gap:8px;height:36px;padding:0 14px;border-radius:10px;border:1px solid #ffffff26;font-size:14px;color:#e6e6e6}.lk a:hover{border-color:${color}}
.lk i{width:8px;height:8px;border-radius:2px;display:block}
video.av{object-fit:cover}
@media(max-width:900px){.feat,.cases{grid-template-columns:minmax(0,1fr)}.gts[style*="--n:4"],.mos[style*="--n:4"]{grid-template-columns:repeat(2,minmax(0,1fr))}}
@media(max-width:640px){.lk a,.lk span{height:44px}.gm button{min-height:44px}}
@media(max-width:600px){.wide .st{grid-template-columns:repeat(2,minmax(0,1fr))}.wide .su{grid-template-columns:auto 1fr}.gts,.mos{grid-template-columns:repeat(2,minmax(0,1fr))}}`;
