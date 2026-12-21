// How a profile page looks beyond name, picture and colours (2 Dec 2026). Free: a featured clip, top games and numbers, in the
// order you pick. Echo Premium adds a background behind the page (a short muted loop from one of your clips, or a picture), a
// picture banner, a moving profile picture, the name in your two colours, ring styles, and the Best moments, Setup and About
// boxes. Files live in R2 under look/<user>/<kind>. A plan that ends falls back to the free look; the files stay.
import { picNo } from "./picno.js";
import { gameIconOf } from "./social.js";
import { recChips } from "./clipfacts.js";
import { wallMode } from "./wall.js";
import { SONG_CSS, linkOf, songHtml, songLink, songOf } from "./song.js";
import { BOX_KEYS, cleanTheme, colourCss, nameLook, presetsNow, SCHEMA, themeColumns, themeCss, themeOf } from "./theme.js";
const now = () => Math.floor(Date.now() / 1000);

export const LOOK_COLUMNS = [["bg", "TEXT"], ["bgv", "INTEGER NOT NULL DEFAULT 0"], ["bgstill", "TEXT"], ["banner", "TEXT"], ["bannerv", "INTEGER NOT NULL DEFAULT 0"],
  ["av", "TEXT"], ["avv", "INTEGER NOT NULL DEFAULT 0"], ["grad", "INTEGER NOT NULL DEFAULT 0"], ["ringstyle", "TEXT"], ["featured", "TEXT"], ["cases", "TEXT"], ["theme", "TEXT"],
  ...BOX_KEYS.map((k) => [`bp${k}`, "TEXT"]), ["bpv", "INTEGER NOT NULL DEFAULT 0"], ["card", "TEXT"], ["cardv", "INTEGER NOT NULL DEFAULT 0"],
  ["song", "TEXT"], ["songv", "INTEGER NOT NULL DEFAULT 0"]];

/// what may be uploaded: the column it's kept in, the biggest size, the kinds of file
const MEDIA = {
  bg: { col: "bg", max: 8_000_000, types: ["image/webp", "image/jpeg", "image/png", "video/webm", "video/mp4"] },
  bgstill: { col: "bgstill", max: 700_000, types: ["image/webp", "image/jpeg", "image/png"] },
  banner: { col: "banner", max: 900_000, types: ["image/webp", "image/jpeg", "image/png"] },
  av: { col: "av", max: 1_300_000, types: ["video/webm", "video/mp4", "image/gif"] },
};
// card = the top of the small card that opens over your name (a picture, a GIF or a short loop)
MEDIA.ncard = { col: "card", max: 1_300_000, types: ["image/webp", "image/jpeg", "image/png", "image/gif", "video/webm", "video/mp4"] };
// song = an MP3 or WAV that plays on the profile page when a visitor presses play (song.js)
MEDIA.song = { col: "song", max: 15_000_000, types: ["audio/mpeg", "audio/wav"] };
const VER = { bg: "bgv", bgstill: "bgv", banner: "bannerv", av: "avv", ncard: "cardv", song: "songv" };
// a picture behind each box (bp-games, bp-numbers, ...), small: the box's own panel colour lies over it
for (const k of BOX_KEYS) { MEDIA[`bp-${k}`] = { col: `bp${k}`, max: 700_000, types: ["image/webp", "image/jpeg", "image/png"] }; VER[`bp-${k}`] = "bpv"; }
// the About text went (the bio says it); its links stand under the bio, so About isn't a box any more
// note = a text box with its own title, favgame = one game shown big, toplike = the clip with the most likes (3 Dec 2026)
export const BOXES = ["featured", "games", "numbers", "moments", "setup", "note", "favgame", "toplike"];
// boxes added after people had already ordered theirs start switched off, so nothing new turns up on a page by itself
const NEW_BOXES = new Set(["note", "favgame", "toplike"]);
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
  if (s(0, "RIFF") && s(8, "WAVE")) return "audio/wav";
  // an MP3 starts with its ID3 tags or straight with a frame (11 bits set)
  if (s(0, "ID3") || (b[0] === 0xff && (b[1] & 0xe0) === 0xe0)) return "audio/mpeg";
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
  if (!(await L.perks(env, user))) return L.fail(kind === "song" ? "Uploading a song comes with Echo Premium - a link to one works without it" : "Backgrounds, banners and moving pictures come with Echo Premium", 403);
  if (!(await L.allow(env, `look:${user.id}`, 40, 3600))) return L.fail("Slow down a little - try again in a while", 429);
  if (Number(req.headers.get("content-length") || 0) > m.max) return L.fail(tooBig(m.max), 413);
  const bytes = new Uint8Array(await req.arrayBuffer());
  if (bytes.length > m.max) return L.fail(tooBig(m.max), 413);
  const type = bytes.length > 100 ? sniff(bytes) : "";
  if (!m.types.includes(type)) return L.fail(kind === "song" ? "That needs to be an MP3 or a WAV file" : kind === "av" ? "That needs to be a short video (WebM / MP4) or a GIF" : kind === "bg" || kind === "ncard" ? "That needs to be a picture, a GIF or a short video" : "That needs to be a picture (WebP, JPEG or PNG)");
  await env.BUCKET.put(`look/${user.id}/${kind}`, bytes, { httpMetadata: { contentType: type } });
  const v = picNo(p[VER[kind]]);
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

/// the boxes as kept: { order, off, moments: [{id, label}], setup: {...}, about: { text, links: [{k, v}] }, note: { title, text }, favgame }
export function casesOf(p) {
  let c = {};
  try { c = JSON.parse(p.cases || "{}") || {}; } catch { c = {}; }
  const order = (Array.isArray(c.order) ? c.order : []).filter((x) => BOXES.includes(x));
  const off = Array.isArray(c.off) ? c.off.filter((x) => BOXES.includes(x)) : [];
  for (const b of BOXES) if (!order.includes(b)) { order.push(b); if (NEW_BOXES.has(b) && Array.isArray(c.order) && !off.includes(b)) off.push(b); }
  const note = c.note && typeof c.note === "object" ? { title: String(c.note.title || ""), text: String(c.note.text || "") } : { title: "", text: "" };
  return { order, off, moments: Array.isArray(c.moments) ? c.moments : [], note, favgame: typeof c.favgame === "string" ? c.favgame : "", song: songOf(c.song),
    setup: c.setup && typeof c.setup === "object" ? c.setup : {}, about: c.about && typeof c.about === "object" ? c.about : { text: "", links: [] } };
}

/// POST /profile/look: { featured, grad, ringstyle, order, off, moments, setup, about, theme }
export async function lookSave(req, user, env, L) {
  const p = await L.profileOf(env, user.id);
  if (!p) return L.fail("Make your profile first");
  const paused = await L.suspension(env, user.id);
  if (paused) return L.fail(L.suspendedText(paused), 403);
  const b = await L.body(req), t = (x, n) => L.cleanText(x, n);
  // { preview: true, theme, color, color2 }: the theme's CSS for what isn't saved yet, so the Customise page's preview follows
  // every change; nothing is saved
  if (b.preview) {
    if (!(await L.allow(env, `lookpv:${user.id}`, 1200, 3600))) return L.fail("Slow down a little - try again in a while", 429);
    const pro = await L.perks(env, user), color = L.cleanColor(b.color || p.color);
    const c2 = b.color2 === undefined ? p.color2 : b.color2, color2 = pro && c2 ? L.cleanColor(c2) : "";
    return L.json({ css: themeStyle(p, color, color2, pro, { ink: L.inkOn(color), inkOf: L.inkOn }, cleanTheme(b.theme, themeOf(p))) });
  }
  if (!(await L.allow(env, `lookset:${user.id}`, 60, 3600))) return L.fail("Slow down a little - try again in a while", 429);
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
  const note = b.note && typeof b.note === "object" ? { title: t(b.note.title, 32), text: t(b.note.text, 500) } : old.note;
  // the favourite game: one of the games on my own clips
  let favgame = old.favgame;
  if (b.favgame !== undefined) {
    favgame = t(b.favgame, 60);
    if (favgame && !(await env.DB.prepare("SELECT 1 AS x FROM shares WHERE user_id = ? AND game = ? LIMIT 1").bind(user.id, favgame).first())) favgame = "";
  }
  // the song: { link, title }; an empty link takes it off
  let song = old.song;
  if (b.song && typeof b.song === "object") {
    const link = String(b.song.link || "").trim(), s = link ? songLink(link) : null;
    if (link && !s) return L.fail("That song link isn't a Spotify, SoundCloud or YouTube song. Copy the link from the song's Share button.");
    // an uploaded song keeps its name without a link
    song = songOf({ ...(s || {}), title: t(b.song.title, 60) });
  }
  // the word list looks at what people write here, like a bio
  const words = [song ? song.title : "", about.text, note.title, note.text, ...Object.values(setup), ...moments.map((x) => x.label), ...about.links.map((x) => x.v)].join(" ");
  const no = await L.checkProfile(env, { handle: p.handle, old: true, name: "", bio: words });
  if (no) return L.fail(no);
  let grad = b.grad !== undefined ? (b.grad ? 1 : 0) : p.grad || 0;
  let ringstyle = b.ringstyle !== undefined ? (RINGS.includes(b.ringstyle) ? b.ringstyle : "turn") : p.ringstyle || "turn";
  // the website's full theme; the older columns are set from it so Echo's Profile tab shows the same
  let theme = p.theme || null, ring = p.ring ? 1 : 0;
  if (b.theme !== undefined) {
    const t = cleanTheme(b.theme, themeOf(p)), cols = themeColumns(t);
    theme = JSON.stringify(t);
    ({ grad, ringstyle, ring } = cols);
  }
  // the comment wall: "off", "follow" or "all" (wall.js)
  const wall = b.wall !== undefined && wallMode(b.wall) !== null ? wallMode(b.wall) : p.wall || 0;
  await env.DB.prepare("UPDATE profiles SET featured = ?, grad = ?, ringstyle = ?, ring = ?, cases = ?, theme = ?, wall = ?, updated = ? WHERE user_id = ?")
    .bind(featured || null, grad, ringstyle, ring, JSON.stringify({ order, off, moments, setup, about, note, favgame, song }), theme, wall, now(), user.id).run();
  return L.json({ ok: true });
}

/// what /profile/me says about the look (the owner sees all of it, also what only shows with Premium)
export function lookMe(p) {
  const f = (kind, col, v) => (p[col] ? `/u/${p.handle}/${kind}?v=${p[v]}` : "");
  return { featured: p.featured || "", wall: ["off", "all", "follow"][p.wall || 0] || "off", grad: !!p.grad, ringstyle: p.ringstyle || "turn", cases: casesOf(p),
    card: f("ncard", "card", "cardv"), card_type: p.card || "", song: f("song", "song", "songv"), song_type: p.song || "", song_link: (() => { const s = casesOf(p).song; return s && s.site ? linkOf(s) : ""; })(), boxpics: Object.fromEntries(BOX_KEYS.map((k) => [k, f(`bp-${k}`, `bp${k}`, "bpv")])), bg: f("bg", "bg", "bgv"), bg_type: p.bg || "", bgstill: f("bgstill", "bgstill", "bgv"), banner: f("banner", "banner", "bannerv"), av: f("av", "av", "avv"), av_type: p.av || "",
    theme: themeOf(p), theme_fields: SCHEMA, theme_boxes: BOX_KEYS, presets: Object.fromEntries(presetsNow().map(([k, x]) => [k, { name: x.name, theme: cleanTheme(x.t) }])),
    labels: MOMENT_LABELS, links: Object.fromEntries(Object.entries(LINKS).map(([k, x]) => [k, x[0]])), setup_fields: SETUP };
}

/// a profile's files go with it
export async function lookDrop(env, userId) {
  for (const k of Object.keys(MEDIA)) await env.BUCKET.delete(`look/${userId}/${k}`);
}
/// a moderator clears the look: files, boxes' text, featured clip stays (it's a clip that passed the clip rules)
export async function lookClear(env, userId) {
  await lookDrop(env, userId);
  await env.DB.prepare(`UPDATE profiles SET bg = NULL, bgstill = NULL, banner = NULL, av = NULL, cases = NULL, card = NULL, song = NULL, ${BOX_KEYS.map((k) => `bp${k} = NULL`).join(", ")} WHERE user_id = ?`).bind(userId).run();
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
.hcard{margin:0 -11px;background:#0c0c0ff2;border:1px solid #ffffff1a;border-radius:20px;padding:10px 10px 26px}.hcard .banner{border-radius:14px}`;
  }
  if (pro && p.banner) css += `.banner{background:url(${url("banner", "banner", "bannerv")}) center 35%/cover;border-color:#ffffff26;box-shadow:inset 0 -90px 80px -40px #0a0a0acc}`;
  if (pro && p.av) {
    const src = url("av", "av", "avv");
    avatar = p.av === "image/gif" ? `<img class="av" src="${src}" alt="">` : `<video class="av" src="${src}" muted loop playsinline autoplay${p.avatar ? ` poster="/u/${p.handle}/avatar.jpg?v=${p.avatar}"` : ""}></video>`;
  }

  // the boxes, in the order picked
  const box = {};
  if (p.featured) {
    const s = await env.DB.prepare("SELECT * FROM shares WHERE id = ? AND user_id = ? AND hidden = 0 AND gate IS NULL AND (expires = 0 OR expires > ?)").bind(p.featured, p.user_id, t).first();
    if (s) {
      const game = d.gameOf(s);
      const gi = game && s.public > 0 ? await gameIconOf(env, game) : "";
      // the middle of the column: the clip's own words and its newest comment, when it has them (21 Dec 2026: it was empty)
      const about = String(s.about || "").replace(/\s+/g, " ").trim().slice(0, 240);
      const said = s.public > 0 && s.talk ? await env.DB.prepare("SELECT c.text, p.name AS pname, p.handle FROM comments c JOIN profiles p ON p.user_id = c.user_id WHERE c.share_id = ? AND c.hidden = 0 AND c.text != '' AND NOT EXISTS (SELECT 1 FROM suspended u WHERE u.user_id = c.user_id AND (u.until IS NULL OR u.until = 0 OR u.until > ?)) ORDER BY c.at DESC LIMIT 1").bind(s.id, t).first() : null;
      const mid = (about ? `<p class="fab" data-raw>${esc(about)}</p>` : "") + (said ? `<a class="fsay" href="/s/${s.id}#comments"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 5h14a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-5l-4 3v-3H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z"/></svg><span data-raw><b>${esc(said.pname || said.handle)}</b> ${esc(String(said.text).slice(0, 200))}</span></a>` : "");
      box.featured = `<div class="feat"><a class="clip" href="/s/${s.id}"><span class="th">${s.thumb ? `<img src="/s/${s.id}.jpg" alt="">` : ""}<span class="play"><svg viewBox="0 0 24 24"><path d="M8.7 5.5v13l11-6.5z"/></svg></span>${s.dur ? `<b>${len(s.dur)}</b>` : ""}</span></a>
<div class="finfo"><div><span class="ftag">Featured</span><h2 data-raw>${esc(d.titleOf(s))}</h2><p>${gi ? `<img class="fgi" src="/g/${esc(gi)}.png" alt="">` : ""}${[game, s.created ? new Date(s.created * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" }) : ""].filter(Boolean).map(esc).join(" · ")}</p>${recChips(s)}<div class="fs"><span><b>${short(s.views || 0)}</b>view${s.views === 1 ? "" : "s"}</span>${s.public > 0 ? `<span><b>${short(s.likes || 0)}</b>like${s.likes === 1 ? "" : "s"}</span><span><b>${short(s.comments || 0)}</b>comment${s.comments === 1 ? "" : "s"}</span>` : ""}</div></div>${mid ? `<div class="fmid">${mid}</div>` : ""}<!--fside--></div></div>`;
    }
  }
  const games = new Map();
  for (const s of d.open) if (s.game) { const g = games.get(s.game) || { n: 0, s }; g.n++; games.set(s.game, g); }
  // Top games was taken off the page (21 Dec 2026): the game button over the clips lists every game with its icon

  const likes = await env.DB.prepare("SELECT SUM(likes) AS n, SUM(comments) AS c FROM shares WHERE user_id = ? AND public > 0 AND hidden = 0").bind(p.user_id).first();
  const days = Math.max(1, Math.round((t - (p.created || t)) / 86400));
  // the numbers as a row of tiles, one figure each with what it is under it (21 Dec 2026: one "Numbers" box holding four
  // small figures read as a dashboard)
  const topGame = [...games].sort((a, b) => b[1].n - a[1].n)[0];
  const tiles = [[short((likes && likes.n) || 0), likes && likes.n === 1 ? "like on clips" : "likes on clips"], [short((likes && likes.c) || 0), `comment${likes && likes.c === 1 ? "" : "s"}`],
    topGame ? [esc(topGame[0]), "clipped most"] : null, [new Date((p.created || t) * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" }), "joined"]].filter(Boolean);
  box.numbers = `<div class="sts" style="--n:${tiles.length}">${tiles.map(([v, w]) => `<div class="box stt" data-k="numbers"><b>${v}</b><span>${w}</span></div>`).join("")}</div>`;
  if (pro && c.moments.length) {
    const rows = [];
    for (const m of c.moments) {
      const s = await env.DB.prepare("SELECT * FROM shares WHERE id = ? AND user_id = ? AND hidden = 0 AND gate IS NULL AND (expires = 0 OR expires > ?)").bind(m.id, p.user_id, t).first();
      if (s) rows.push(`<a class="mo" href="/s/${s.id}">${s.thumb ? `<img src="/s/${s.id}.jpg" alt="" loading="lazy">` : `<span class="nopic"></span>`}<span class="tag" data-raw>${esc(m.label)}</span><small>${esc(d.titleOf(s))}</small></a>`);
    }
    if (rows.length) box.moments = `<div class="box" data-k="moments"><h2>Best moments</h2><div class="mos" style="--n:${rows.length}">${rows.join("")}</div></div>`;
  }
  if (c.note.text) box.note = `<div class="box" data-k="note"><h2${c.note.title ? " data-raw" : ""}>${esc(c.note.title || "About me")}</h2><p class="nt" data-raw>${esc(c.note.text)}</p></div>`;
  // the favourite game: its best clip as the picture, how many clips and views
  if (c.favgame && games.has(c.favgame)) {
    const mine = d.open.filter((s) => s.game === c.favgame), best = [...mine].sort((a, b) => (b.views || 0) - (a.views || 0))[0];
    const views = mine.reduce((n, s) => n + (s.views || 0), 0);
    box.favgame = `<div class="box" data-k="favgame"><h2>Favourite game</h2><a class="fg" href="#clips" data-g="${esc(c.favgame)}">${best.thumb ? `<img src="/s/${best.id}.jpg" alt="" loading="lazy">` : `<span class="nopic"></span>`}<span><b data-raw>${esc(c.favgame)}</b><small>${mine.length} clip${mine.length === 1 ? "" : "s"} · ${short(views)} view${views === 1 ? "" : "s"}</small></span></a></div>`;
  }
  const liked = [...d.open].filter((s) => (s.likes || 0) > 0).sort((a, b) => (b.likes || 0) - (a.likes || 0))[0];
  if (liked) box.toplike = `<div class="box" data-k="toplike"><h2>Most liked clip</h2><a class="fg" href="/s/${liked.slug || liked.id}">${liked.thumb ? `<img src="/s/${liked.id}.jpg" alt="" loading="lazy">` : `<span class="nopic"></span>`}<span><b data-raw>${esc(d.titleOf(liked))}</b><small>${short(liked.likes)} like${liked.likes === 1 ? "" : "s"}${liked.game ? ` · ${esc(liked.game)}` : ""}</small></span></a></div>`;
  const su = SETUP.filter(([k]) => c.setup[k]);
  if (pro && su.length) box.setup = `<div class="box" data-k="setup"><h2>Setup</h2><dl class="su">${su.map(([k, n]) => `<dt>${n}</dt><dd data-raw>${esc(c.setup[k])}</dd>`).join("")}</dl></div>`;
  let linkRow = "";
  if (pro && (c.about.links || []).length) {
    const links = (c.about.links || []).filter((x) => LINKS[x.k]).map((x) => {
      const [n, col, f] = LINKS[x.k];
      return f ? `<a href="${esc(f(x.v))}" rel="nofollow noopener ugc" target="_blank"><i style="background:${col}"></i>${n}</a>` : `<span><i style="background:${col}"></i>${n}: ${esc(x.v)}</span>`;
    });
    if (links.length) linkRow = `<div class="lk">${links.join("")}</div>`;
  }
  // a box's own picture (Premium), under a dark layer so its text stays readable
  for (const k of BOX_KEYS) if (pro && p[`bp${k}`] && box[k]) css += `.box[data-k="${k}"]{background-image:linear-gradient(90deg,#0a0a0ad9,#0a0a0a99),url(${url(`bp-${k}`, `bp${k}`, "bpv")});background-size:cover;background-position:center}`;
  const order = c.order.filter((k) => box[k] && !c.off.includes(k) && (pro || !PREMIUM_BOXES.has(k)));
  let featured = order.includes("featured") ? box.featured : "";
  if (featured) {
    const other = liked && liked.id !== p.featured ? [liked, "Most liked"] : [d.open.find((s) => s.id !== p.featured), "Newest clip"];
    const [o, tag] = other;
    // the most liked clip is shown once: in the column when it isn't the featured clip, and not at all when it is
    if (liked && order.includes("toplike")) order.splice(order.indexOf("toplike"), 1);
    featured = featured.replace("<!--fside-->", o ? `<a class="fside" href="/s/${esc(o.slug || o.id)}">${o.thumb ? `<img src="/s/${o.id}.jpg" alt="" loading="lazy">` : `<span class="nopic"></span>`}<span><em>${tag}</em><b data-raw>${esc(d.titleOf(o))}</b><small>${tag === "Most liked" ? `${short(o.likes)} like${o.likes === 1 ? "" : "s"}` : `${short(o.views || 0)} view${o.views === 1 ? "" : "s"}`}${o.game ? ` · ${esc(o.game)}` : ""}</small></span></a>` : "");
  }
  // the picture rows (games, moments) take the whole row; a box pairs with the next one that fits half a row, pulled up if
  // a picture row is in between, so no box stands next to a hole. One left over takes the whole row. The one-clip boxes
  // (favourite game, most liked) fit half a row since 20 Dec 2026: on their own row they left most of it empty.
  // one or two best moments sit in a half-row box (21 Dec 2026: one moment across the whole row was one huge picture)
  const small = (k) => (k !== "moments" || /--n:[12]"/.test(box.moments)) && k !== "numbers" && k !== "games", wide = (k) => box[k].replace('class="box"', 'class="box wide"');
  const rest = order.filter((k) => k !== "featured"), cells = [];
  while (rest.length) {
    const k = rest.shift();
    if (!small(k)) { cells.push(wide(k)); continue; }
    const j = rest.findIndex(small);
    cells.push(...(j < 0 ? [wide(k)] : [box[k], box[rest.splice(j, 1)[0]]]));
  }
  const grid = cells.join("");
  css += BOX_CSS;
  // the song (song.js): an uploaded one only while Premium runs, a link for everyone
  const file = pro && p.song ? url("song", "song", "songv") : "", song = songHtml(c.song, file, esc);
  if (song) css += SONG_CSS;
  // the colours, the name, the frame, the boxes and the rest of the theme (theme.js) go in a style block of their own, so the
  // Customise page can swap it for what's not saved yet
  const theme = themeStyle(p, d.color, d.color2, pro, L_INK(d));
  return { css, theme, bg, avatar, links: linkRow, song, frames: !!song && !file, featured: featured ? p.featured : "", // the featured clip leads, the clip list follows it, and the boxes and numbers come after the clips (21 Dec 2026)
    boxes: featured, rest: grid ? `<div class="cases">${grid}</div>` : "" };
}

const L_INK = (d) => ({ ink: d.ink || "#fff", inkOf: d.inkOf || (() => "#fff") });
/// the theme's style block: page colours as variables, then everything the theme sets
export function themeStyle(p, color, color2, pro, { ink, inkOf }, theme = themeOf(p)) {
  const d = { color, color2, ink, inkOf, pro, banner: !!(pro && p.banner), bg: !!(pro && p.bg) };
  return colourCss(d) + themeCss(theme, d);
}

/// GET /u/<handle>/card: the small card that opens over a name on clip pages and the Community page. Not a visit; cached 5 minutes.
export async function lookCard(env, handle, L) {
  const p = await env.DB.prepare("SELECT * FROM profiles WHERE handle = ?").bind(handle).first();
  const paused = p && await L.suspension(env, p.user_id);
  if (!p || (paused && paused.hide)) return new Response("{}", { status: 404, headers: { "content-type": "application/json" } });
  const owner = await env.DB.prepare("SELECT id, email, polar_sub, sub_cents, plan_until FROM users WHERE id = ?").bind(p.user_id).first();
  const pro = owner ? await L.perks(env, owner) : false;
  const f = await env.DB.prepare("SELECT COUNT(*) AS n FROM follows WHERE followee = ?").bind(p.user_id).first();
  const c = await env.DB.prepare("SELECT COUNT(*) AS n FROM shares WHERE user_id = ? AND public > 0 AND hidden = 0 AND gate IS NULL").bind(p.user_id).first();
  const url = (kind, v) => `/u/${p.handle}/${kind}?v=${p[v]}`;
  // the card's picture: the banner, else the background's still (or the background itself when it's a picture)
  const top = !pro ? "" : p.card ? url("ncard", "cardv") : p.banner ? url("banner", "bannerv") : p.bgstill ? url("bgstill", "bgv") : p.bg && p.bg.startsWith("image/") ? url("bg", "bgv") : "";
  const color = L.cleanColor(p.color), color2 = pro && p.color2 ? L.cleanColor(p.color2) : "";
  // the name and frame as on the profile page (theme.js): the name's style, and the frame's kind and colours
  const th = themeOf(p), av = th.av, frame = pro ? av.frame : "none";
  return new Response(JSON.stringify({
    namestyle: nameLook(p, pro).name, frame, fc1: av.c1 || color, fc2: av.c2 || color2 || "", turn: av.turn, hc1: th.head.c1 || color, hc2: th.head.c2 || color2 || "",
    handle: p.handle, name: p.name || p.handle, bio: (p.bio || "").slice(0, 140), color, color2, grad: pro && !!p.grad,
    ring: pro && !!p.ring, ringstyle: p.ringstyle || "turn", avatar: p.avatar ? `/u/${p.handle}/avatar.jpg?v=${p.avatar}` : "",
    topvid: !!(pro && p.card && p.card.startsWith("video/")), moving: pro && p.av ? url("av", "avv") : "", gif: pro && p.av === "image/gif", top, pro,
    followers: p.counts === 0 ? null : (f && f.n) || 0, clips: p.counts === 0 ? null : (c && c.n) || 0, since: p.created || 0,
  // kept one minute, like the Community page: a new look shows on both soon after it is saved
  }), { headers: { "content-type": "application/json", "cache-control": "public, max-age=60" } });
}

const BOX_CSS = `
.feat{display:grid;grid-template-columns:minmax(0,1.7fr) minmax(240px,1fr);gap:40px;align-items:stretch;margin-top:40px}/* the bottom of the featured column: another clip of theirs, its picture level with the clip's bottom edge (21 Dec 2026: Watch stood there alone in an empty column) */.fside{margin-top:8px;padding-top:24px;border-top:1px solid #ffffff12;display:grid;grid-template-columns:minmax(0,46%) minmax(0,1fr);gap:16px;align-items:center;text-decoration:none!important;color:inherit}.fside img,.fside .nopic{width:100%;aspect-ratio:16/9;object-fit:cover;border-radius:10px;display:block;background:#1e1e23;box-shadow:0 0 0 1px #ffffff1f;transition:transform .5s}.fside:hover img{transform:scale(1.02)}.fside span{display:grid;gap:4px;min-width:0}.fside em{font-style:normal;font-size:12.5px;font-weight:600;letter-spacing:.04em;text-transform:uppercase;color:var(--pc)}.fside b{font-size:17px;font-weight:500;color:#f5f5f7;overflow-wrap:anywhere}.fside small{font-size:14px;color:#a0a0ab}/* the numbers as tiles, one figure each; the arrow cursor, as they are read, not typed in */.sts{grid-column:1/-1;display:grid;grid-template-columns:repeat(var(--n,4),minmax(0,1fr));gap:16px}.box.stt{display:grid;place-content:center;justify-items:center;gap:6px;padding:26px 16px;text-align:center;cursor:default}.stt b{font-size:24px;font-weight:600;letter-spacing:-.01em;color:#f5f5f7;max-width:100%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.stt span{font-size:15px;color:#a0a0ab}@media(max-width:760px){.sts{grid-template-columns:repeat(2,minmax(0,1fr));gap:12px}}/* the text beside the clip lines up with it: the name with its top edge, the numbers and Watch with its bottom one (21 Dec 2026: the column floated in the middle with Watch on its own) */.finfo{display:flex;flex-direction:column;justify-content:flex-start;gap:24px;min-width:0;padding:2px 0}.finfo p{display:flex;align-items:center;gap:8px}.fgi{width:18px;height:18px;border-radius:6px;flex:none}.finfo h2+p{margin-bottom:12px}.finfo .rec{display:flex;flex-wrap:wrap;gap:4px 14px;font:12.5px/1.4 "JetBrains Mono",ui-monospace,monospace;text-transform:uppercase;letter-spacing:.04em;color:#8e8e98}.feat .finfo h2{font-size:28px}.fmid{display:grid;gap:14px}.fab{margin:0;color:#c4c4cc;line-height:1.5;display:-webkit-box;-webkit-line-clamp:3;-webkit-box-orient:vertical;overflow:hidden}.fsay{display:flex;gap:10px;align-items:flex-start;padding:12px 14px;border-radius:10px;background:#ffffff0a;color:#c4c4cc;font-size:14px;line-height:1.45;text-decoration:none!important;transition:background-color .15s ease}.fsay:hover{background:#ffffff12}.fsay svg{width:16px;height:16px;flex:none;margin-top:2px;fill:none;stroke:#8e8e98;stroke-width:1.8;stroke-linejoin:round}.fsay span{display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}.fsay b{color:#f5f5f7;font-weight:500}.fbot{display:flex;flex-direction:column;align-items:flex-start;gap:22px}.fbot .fs{margin-top:0}.feat a.fwatch{display:inline-flex;align-items:center;text-decoration:none}
.feat .clip,.feat .clip:hover{transform:none}.feat .th{transform:translateZ(0);isolation:isolate;transition:box-shadow .2s}
.feat .th{border-radius:20px}.feat .th .play{opacity:1;width:64px;height:64px;margin:-32px 0 0 -32px}.feat .play svg{width:28px;height:28px}
.ftag{display:inline-block;font-size:12.5px;font-weight:600;letter-spacing:.04em;text-transform:uppercase;color:var(--pc);margin-bottom:10px}
.feat h2{margin:0;color:#f5f5f7;font-size:24px;font-weight:500;letter-spacing:-.02em;line-height:1.15;overflow-wrap:anywhere}.feat p{color:#a3a3a3;margin-top:8px}
.fs{display:flex;gap:24px;margin-top:20px}.fs span{color:#a0a0ab;font-size:12.5px}.fs b{display:block;color:#f5f5f7;font-size:20px;font-weight:500}
.cases{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:20px;margin-top:40px}
.box{border:1px solid #ffffff1c;background:#131316;border-radius:20px;padding:22px 24px;min-width:0}.box.wide{grid-column:1/-1}
.box h2{margin:0 0 16px;font-size:12.5px;font-weight:500;letter-spacing:.06em;text-transform:uppercase;color:#a0a0ab;margin-bottom:16px;display:flex;justify-content:space-between;gap:12px}
.box h2 i{font-style:normal;text-transform:none;letter-spacing:0;color:#8e8e98}
.gts,.mos{display:grid;grid-template-columns:repeat(var(--n,4),minmax(0,1fr));gap:12px}.gts[style*="--n:1"] .gt,.gts[style*="--n:2"] .gt{aspect-ratio:16/6}
.gt{position:relative;display:block;border-radius:14px;overflow:hidden;aspect-ratio:16/8;background:linear-gradient(135deg,var(--pc-20),#1e1e23)}.gt img{width:100%;height:100%;object-fit:cover;transition:transform .5s}.gt:hover img{transform:scale(1.03)}
.gt span{position:absolute;inset:auto 0 0 0;padding:28px 12px 10px;background:linear-gradient(transparent,#000c)}.gt b{display:block;font-weight:500;font-size:15px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.gt small{color:#c4c4c4;font-size:12.5px}
.mo{position:relative;display:block;min-width:0}.mo img,.mo .nopic{width:100%;aspect-ratio:16/9;object-fit:cover;border-radius:10px;display:block;background:#1e1e23}
.mo .tag{position:absolute;left:6px;top:6px;font-size:12.5px;font-weight:600;padding:2px 8px;border-radius:6px;background:var(--pc);color:var(--pc-ink)}.mo small{display:block;color:#a3a3a3;font-size:12.5px;margin-top:6px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.st{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:18px 8px}.st b{display:block;font-size:28px;font-weight:500;letter-spacing:-.02em;line-height:1.1;font-variant-numeric:tabular-nums;color:#f5f5f7}.st span{color:#a0a0ab;font-size:12.5px}.wide .st{grid-template-columns:repeat(4,max-content);column-gap:clamp(40px,8vw,96px)}
.box:has(>.st){display:flex;flex-direction:column}.box>.st{flex:1;align-content:center}
.su{display:grid;grid-template-columns:auto 1fr;gap:9px 18px;font-size:15px}.su dt{color:#a0a0ab}.su dd{margin:0;color:#e6e6e6;overflow-wrap:anywhere}.wide .su{grid-template-columns:auto 1fr auto 1fr;column-gap:24px}
.lk{display:flex;gap:8px;flex-wrap:wrap;margin:16px 32px 0}@media(max-width:640px){.lk{margin:14px 8px 0}}
.nt{margin:0;color:#d6d6d6;white-space:pre-wrap;overflow-wrap:anywhere;line-height:1.55;max-width:75ch}
.fg{display:grid;grid-template-columns:minmax(0,260px) minmax(0,1fr);gap:20px;align-items:center}.box:not(.wide) .fg{grid-template-columns:minmax(0,46%) minmax(0,1fr);gap:16px}.box:not(.wide) .fg b{font-size:17px}.fg img,.fg .nopic{width:100%;aspect-ratio:16/9;object-fit:cover;border-radius:10px;display:block;background:#1e1e23;transition:transform .5s}
.fg:hover img{transform:scale(1.02)}.fg b{display:block;font-size:20px;font-weight:500;letter-spacing:-.01em;overflow-wrap:anywhere}.fg small{color:#a0a0ab;font-size:14px}
@media(max-width:600px){.fg{grid-template-columns:minmax(0,1fr);gap:12px}}
.lk{gap:4px 22px}.lk a,.lk span{display:inline-flex;align-items:center;gap:8px;height:32px;font-size:15px;color:#c4c4cc;transition:color .15s}.lk a:hover{color:#fff;text-decoration:underline;text-underline-offset:4px}
.lk i{width:9px;height:9px;border-radius:3px;display:block}
video.av{object-fit:cover}
@media(max-width:900px){.feat,.cases{grid-template-columns:minmax(0,1fr)}.gts[style*="--n:4"],.mos[style*="--n:4"]{grid-template-columns:repeat(2,minmax(0,1fr))}}
@media(max-width:640px){.lk a,.lk span{height:44px}.gm button{min-height:44px}}
@media(max-width:600px){.wide .st{grid-template-columns:repeat(2,minmax(0,1fr))}.wide .su{grid-template-columns:auto 1fr}.gts,.mos{grid-template-columns:repeat(2,minmax(0,1fr))}}`;
