// How a profile page looks beyond name, picture and colours (2 Dec 2026). Free: a featured clip, top games and numbers, in the
// order you pick. Echo Premium adds a background behind the page (a short muted loop from one of your clips, or a picture), a
// picture banner, a moving profile picture, the name in your two colours, ring styles, and the Best moments, Setup and About
// boxes. Files live in R2 under look/<user>/<kind>. A plan that ends falls back to the free look; the files stay.
import { picNo } from "./picno.js";
import { wallMode } from "./wall.js";
import { sizeOf, STRIP } from "./linkcard.js";
import { linkOf, songLink, songOf } from "./song.js";
import { BOX_KEYS, cleanTheme, DEFAULT, nameLook, pictureCss, presetsNow, SCHEMA, seasonInk, themeColumns, themeOf, themeStyle } from "./theme.js";
const now = () => Math.floor(Date.now() / 1000);

export const LOOK_COLUMNS = [["bg", "TEXT"], ["bgv", "INTEGER NOT NULL DEFAULT 0"], ["bgstill", "TEXT"], ["banner", "TEXT"], ["bannerv", "INTEGER NOT NULL DEFAULT 0"],
  ["av", "TEXT"], ["avv", "INTEGER NOT NULL DEFAULT 0"], ["grad", "INTEGER NOT NULL DEFAULT 0"], ["ringstyle", "TEXT"], ["featured", "TEXT"], ["cases", "TEXT"], ["theme", "TEXT"],
  ...BOX_KEYS.map((k) => [`bp${k}`, "TEXT"]), ["bpv", "INTEGER NOT NULL DEFAULT 0"], ["card", "TEXT"], ["cardv", "INTEGER NOT NULL DEFAULT 0"],
  ["song", "TEXT"], ["songv", "INTEGER NOT NULL DEFAULT 0"], ["strip", "TEXT"], ["stripv", "INTEGER NOT NULL DEFAULT 0"]];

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
// strip = the banner cut for the card of my links in Discord (linkcard.js); the Customise page makes it from the banner
MEDIA.strip = { col: "strip", max: 300_000, types: ["image/webp", "image/png"] };
const VER = { strip: "stripv", bg: "bgv", bgstill: "bgv", banner: "bannerv", av: "avv", ncard: "cardv", song: "songv" };
// a picture behind each box (bp-games, bp-numbers, ...), small: the box's own panel colour lies over it
for (const k of BOX_KEYS) { MEDIA[`bp-${k}`] = { col: `bp${k}`, max: 700_000, types: ["image/webp", "image/jpeg", "image/png"] }; VER[`bp-${k}`] = "bpv"; }
// the About text went (the bio says it); its links stand under the bio, so About isn't a box any more
// note = a text box with its own title, favgame = one game shown big, toplike = the clip with the most likes (3 Dec 2026)
export const BOXES = ["featured", "games", "numbers", "moments", "setup", "note", "favgame", "toplike"];
// boxes added after people had already ordered theirs start switched off, so nothing new turns up on a page by itself
const NEW_BOXES = new Set(["note", "favgame", "toplike"]);
export const PREMIUM_BOXES = new Set(["moments", "setup"]);
export const SETUP = [["gpu", "Graphics"], ["cpu", "Processor"], ["monitor", "Monitor"], ["mouse", "Mouse"], ["keyboard", "Keyboard"], ["headset", "Headset"], ["records", "Records"]];
/// links are names on known sites, never a free address (nobody can hide a scam link in a profile): the site, its colour, the address, and
/// what the button on a Discord card says (cardbutton.js). Discord is only a name without an address, so it can't be a button
export const LINKS = {
  twitch: ["Twitch", "#9146ff", (v) => `https://twitch.tv/${v}`, "Watch on Twitch"], youtube: ["YouTube", "#ff3b30", (v) => `https://youtube.com/@${v}`, "Watch on YouTube"],
  kick: ["Kick", "#53fc18", (v) => `https://kick.com/${v}`, "Watch on Kick"], tiktok: ["TikTok", "#ff0050", (v) => `https://tiktok.com/@${v}`, "TikTok"],
  x: ["X", "#a0a0ab", (v) => `https://x.com/${v}`, "Posts on X"], steam: ["Steam", "#1b9cfc", (v) => `https://steamcommunity.com/id/${v}`, "Steam profile"],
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
    const kinds = kind === "bg" ? ["bg", "bgstill"] : kind === "banner" ? ["banner", "strip"] : [kind];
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
  if (kind === "strip" && (!p.banner || String(sizeOf(bytes)) !== String(STRIP))) return L.fail("That isn't a banner's strip");
  await env.BUCKET.put(`look/${user.id}/${kind}`, bytes, { httpMetadata: { contentType: type } });
  const v = picNo(p[VER[kind]]);
  await env.DB.prepare(`UPDATE profiles SET ${m.col} = ?, ${VER[kind]} = ?, updated = ? WHERE user_id = ?`).bind(type, v, now(), user.id).run();
  // another banner: the strip of the one before is no longer it
  if (kind === "banner" && p.strip) await env.DB.prepare("UPDATE profiles SET strip = NULL WHERE user_id = ?").bind(user.id).run();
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

/// the boxes as kept: { order, off, moments: [{id, label}], setup: {...}, about: { links: [{k, v}] }, note: { title, text }, favgame }
export function casesOf(p) {
  let c = {};
  try { c = JSON.parse(p.cases || "{}") || {}; } catch { c = {}; }
  const order = (Array.isArray(c.order) ? c.order : []).filter((x) => BOXES.includes(x));
  const off = Array.isArray(c.off) ? c.off.filter((x) => BOXES.includes(x)) : [];
  for (const b of BOXES) if (!order.includes(b)) { order.push(b); if (NEW_BOXES.has(b) && Array.isArray(c.order) && !off.includes(b)) off.push(b); }
  const note = c.note && typeof c.note === "object" ? { title: String(c.note.title || ""), text: String(c.note.text || "") } : { title: "", text: "" };
  return { order, off, moments: Array.isArray(c.moments) ? c.moments : [], note, favgame: typeof c.favgame === "string" ? c.favgame : "", song: songOf(c.song),
    setup: c.setup && typeof c.setup === "object" ? c.setup : {}, about: c.about && typeof c.about === "object" ? c.about : { links: [] } };
}

/// the links under the text of a page, [{ k, site, color, name, url }]: part of Echo Premium, so none without it (pro)
export const linksOf = (p, pro) => (pro ? casesOf(p).about.links || [] : []).filter((x) => Object.hasOwn(LINKS, x.k)).map((x) => { const [site, color, f] = LINKS[x.k]; return { k: x.k, site, color, name: x.v, url: f ? f(x.v) : "" }; });

/// POST /profile/look: { featured, grad, ringstyle, order, off, moments, setup, about, theme }
export async function lookSave(req, user, env, L) {
  const p = await L.profileOf(env, user.id);
  if (!p) return L.fail("Make your profile first");
  const paused = await L.suspension(env, user.id);
  if (paused) return L.fail(L.suspendedText(paused), 403);
  const b = await L.body(req), t = (x, n) => L.cleanText(x, n);
  // { preview: true, theme, color, color2 }: the theme's CSS for what isn't saved yet, so the Customise page's preview follows
  // every change; nothing is saved. try: { bg, banner } = as if the person had Echo Premium, with pictures only their browser has (customize-try.js)
  if (b.preview) {
    if (!(await L.allow(env, `lookpv:${user.id}`, 1200, 3600))) return L.fail("Slow down a little - try again in a while", 429);
    const has = await L.perks(env, user), t = !has && b.try && typeof b.try === "object" ? b.try : null, pro = has || !!t, color = L.cleanColor(b.color || p.color);
    const c2 = b.color2 === undefined ? p.color2 : b.color2, color2 = pro && c2 ? L.cleanColor(c2) : "";
    return L.json({ css: themeStyle({ color, color2, pro, theme: cleanTheme(b.theme, themeOf(p)), banner: t ? !!t.banner : has && p.banner, bg: t ? !!t.bg : has && p.bg }), ...(t ? { pictures: pictureCss(!!t.bg, t.banner && "var(--cz-banner)") } : {}) });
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
    about = { links };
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
  const words = [song ? song.title : "", note.title, note.text, ...Object.values(setup), ...moments.map((x) => x.label), ...about.links.map((x) => x.v)].join(" ");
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
    card: f("ncard", "card", "cardv"), card_type: p.card || "", song: f("song", "song", "songv"), song_type: p.song || "", song_link: (() => { const s = casesOf(p).song; return s && s.site ? linkOf(s) : ""; })(), boxpics: Object.fromEntries(BOX_KEYS.map((k) => [k, f(`bp-${k}`, `bp${k}`, "bpv")])), bg: f("bg", "bg", "bgv"), bg_type: p.bg || "", bgstill: f("bgstill", "bgstill", "bgv"), strip: f("strip", "strip", "stripv"), banner: f("banner", "banner", "bannerv"), av: f("av", "av", "avv"), av_type: p.av || "",
    theme: themeOf(p), theme_fields: SCHEMA, theme_boxes: BOX_KEYS, theme_none: DEFAULT, presets: Object.fromEntries(presetsNow().map(([k, x]) => [k, { name: x.name, theme: cleanTheme(x.t) }])),
    labels: MOMENT_LABELS, links: Object.fromEntries(Object.entries(LINKS).map(([k, x]) => [k, x[0]])), setup_fields: SETUP };
}

/// a profile's files go with it
export async function lookDrop(env, userId) {
  for (const k of Object.keys(MEDIA)) await env.BUCKET.delete(`look/${userId}/${k}`);
}
/// a moderator clears the look: files, boxes' text, featured clip stays (it's a clip that passed the clip rules)
export async function lookClear(env, userId) {
  await lookDrop(env, userId);
  await env.DB.prepare(`UPDATE profiles SET bg = NULL, bgstill = NULL, banner = NULL, strip = NULL, av = NULL, cases = NULL, card = NULL, song = NULL, ${BOX_KEYS.map((k) => `bp${k} = NULL`).join(", ")} WHERE user_id = ?`).bind(userId).run();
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
  const th = themeOf(p), av = seasonInk(th.av), frame = pro ? av.frame : "none";
  return new Response(JSON.stringify({
    namestyle: nameLook(p, pro).name, frame, fc1: av.c1 || color, fc2: av.c2 || color2 || "", turn: av.turn, hc1: th.head.c1 || color, hc2: th.head.c2 || color2 || "",
    handle: p.handle, name: p.name || p.handle, bio: (p.bio || "").slice(0, 140), color, color2, grad: pro && !!p.grad,
    ring: pro && !!p.ring, ringstyle: p.ringstyle || "turn", avatar: p.avatar ? `/u/${p.handle}/avatar.jpg?v=${p.avatar}` : "",
    topvid: !!(pro && p.card && p.card.startsWith("video/")), moving: pro && p.av ? url("av", "avv") : "", gif: pro && p.av === "image/gif", top, pro,
    followers: p.counts === 0 ? null : (f && f.n) || 0, clips: p.counts === 0 ? null : (c && c.n) || 0, since: p.created || 0,
  // kept one minute, like the Community page: a new look shows on both soon after it is saved
  }), { headers: { "content-type": "application/json", "cache-control": "public, max-age=60" } });
}
