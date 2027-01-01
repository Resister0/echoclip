// The website's drawing of a profile (echoclip.link/u/<name>): turns the list profilelist.js makes into the page. What the page
// holds and in which order is decided there; here is only how it looks. profile.js is the page's script.
import { keepFor } from "./extras.js";
import { markSvg } from "./marks.js";
import { BADGE_TIP_CSS, badgeHtml } from "./badges.js";
import { CARD_CSS, clipCard, esc, short } from "./clipcard.js";
import { FOLLOW_CSS } from "./followers.js";
import { clipAsk, clipsOnly, moreHref } from "./profileclips.js";
import { profileList } from "./profilelist.js";
import { FOOTER as SHELL_FOOTER, HEAD as SHELL_HEAD, HEADER as SHELL_HEADER } from "./site-shell.js";
import { DOES, SIZES as Z, cleanBox } from "./parts.js";
import { SONG_CSS, SONG_FRAMES, songHtml } from "./song.js";
import { pictureCss, themeStyle } from "./theme.js";
import { isDiscord, personCard } from "./linkpages.js";
import { suspension } from "./mod.js";

// the sizes both the site and Echo use come from parts.js
const clampOf = ([a, vw, b]) => `clamp(${a}px,${vw}vw,${b}px)`;
const s1 = (n) => (n === 1 ? "" : "s");
const len = (d) => (d ? `${Math.floor(d / 60)}:${String(Math.round(d % 60)).padStart(2, "0")}` : "");
const dayOf = (t, month) => new Date(t * 1000).toLocaleDateString("en-GB", { day: "numeric", month, year: "numeric", timeZone: "UTC" });
const PLAY = '<span class="play"><svg viewBox="0 0 24 24"><path d="M8.7 5.5v13l11-6.5z"/></svg></span>';
const thumb = (c, lazy = true) => (c.thumb ? `<img src="/s/${c.id}.jpg" alt=""${lazy ? ' loading="lazy"' : ""}>` : "");
const picOr = (c) => thumb(c) || `<span class="nopic"></span>`;

// ----- the boxes: one drawing for each kind of part; `w` = the class that lets it take the whole row -----
const box = (b, title, inner, raw = "") => `<div class="box${b.wide ? " wide" : ""}" data-k="${b.k}"><h2${raw}>${title}</h2>${inner}</div>`;
export const DRAW = {
  // the numbers as a row of tiles, one figure each with what it is under it (21 Dec 2026: one "Numbers" box holding four
  // small figures read as a dashboard)
  numbers: (b) => {
    const tiles = [[short(b.likes), b.likes === 1 ? "like on clips" : "likes on clips"], [short(b.comments), `comment${s1(b.comments)}`], b.topGame ? [esc(b.topGame), "clipped most"] : null, [dayOf(b.joined, "short"), "joined"]].filter(Boolean);
    return `<div class="sts" style="--n:${tiles.length}">${tiles.map(([v, w]) => `<div class="box stt" data-k="numbers"><b>${v}</b><span>${w}</span></div>`).join("")}</div>`;
  },
  moments: (b) => box(b, "Best moments", `<div class="mos" style="--n:${b.rows.length}">${b.rows.map((m) => `<a class="mo" href="/s/${m.clip.id}">${picOr(m.clip)}<span class="tag" data-raw>${esc(m.word)}</span><small>${esc(m.clip.title)}</small></a>`).join("")}</div>`),
  note: (b) => box(b, esc(b.title || "About me"), `<p class="nt" data-raw>${esc(b.text)}</p>`, b.title ? " data-raw" : ""),
  // the favourite game: its best clip as the picture, how many clips and views
  favgame: (b) => box(b, "Favourite game", `<a class="fg" href="#clips" data-g="${esc(b.game)}">${picOr(b.clip)}<span><b data-raw>${esc(b.game)}</b><small>${b.n} clip${s1(b.n)} · ${short(b.views)} view${s1(b.views)}</small></span></a>`),
  toplike: (b) => box(b, "Most liked clip", `<a class="fg" href="/s/${b.clip.link}">${picOr(b.clip)}<span><b data-raw>${esc(b.clip.title)}</b><small>${short(b.clip.likes)} like${s1(b.clip.likes)}${b.clip.game ? ` · ${esc(b.clip.game)}` : ""}</small></span></a>`),
  setup: (b) => box(b, "Setup", `<dl class="su">${b.rows.map((r) => `<dt>${r.name}</dt><dd data-raw>${esc(r.value)}</dd>`).join("")}</dl>`),
  // a box made of small pieces (parts.js PIECES)
  box: (b) => { const x = cleanBox(b); return box({ ...x, k: "box" }, esc(x.title), x.rows.map((r) => `<div class="pcs">${r.map((q) => PIECE[q.t](q)).join("")}</div>`).join("")); },
};
const TO = { clip: (v) => `/s/${v}`, profile: (v) => `/u/${v}`, game: (v) => `/clips?game=${encodeURIComponent(v)}`, page: (v) => v };
const PIECE = {
  text: (q) => `<span${q.strong ? ' class="s"' : ""}>${esc(q.text)}</span>`, num: (q) => `<span class="n"><b>${esc(q.text)}</b>${esc(q.under || "")}</span>`,
  bar: (q) => `<span class="b"><i style="width:${Math.round((q.part || 0) * 100)}%"></i></span><span>${esc(q.text || "")}</span>`,
  link: (q) => (DOES.includes(q.do) ? `<a href="${esc(TO[q.do](q.to || ""))}">${esc(q.text)}</a>` : ""), pic: (q) => `<a class="p" href="/s/${esc(q.clip)}"><img src="/s/${esc(q.clip)}.jpg" alt="" loading="lazy"></a>`,
};
const PIECE_CSS = ".pcs{display:flex;align-items:center;gap:14px;min-height:32px;font-size:15px;color:#d6d6d6}.pcs .s{color:#f5f5f7;font-weight:500}.pcs .n b{display:block;font-size:20px;font-weight:500;color:#f5f5f7}.pcs .b{flex:1;height:6px;border-radius:999px;background:#ffffff1a;overflow:hidden}.pcs .b i{display:block;height:100%;background:var(--pc)}.pcs a:hover{text-decoration:underline;text-underline-offset:4px}.pcs .p img{display:block;width:160px;aspect-ratio:16/9;object-fit:cover;border-radius:10px}";

/// what the clip beside the featured one is (profileclips.js beside)
const SIDE = { liked: "Most liked", newest: "Newest clip", watched: "Most watched clip", more: "Another clip" };
/// the big clip on top; at the bottom of its column another clip of theirs
function featured(f) {
  const c = f.clip, o = f.side && f.side.clip, liked = f.side && f.side.tag === "liked";
  const mid = (f.about ? `<p class="fab" data-raw>${esc(f.about)}</p>` : "") + (f.said ? `<a class="fsay" href="/s/${c.id}#comments"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 5h14a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-5l-4 3v-3H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z"/></svg><span data-raw><b>${esc(f.said.name)}</b> ${esc(f.said.text)}</span></a>` : "");
  const side = o ? `<a class="fside" href="/s/${esc(o.link)}">${picOr(o)}<span><em>${SIDE[f.side.tag]}</em><b data-raw>${esc(o.title)}</b><small>${liked ? `${short(o.likes)} like${s1(o.likes)}` : `${short(o.views)} view${s1(o.views)}`}${o.game ? ` · ${esc(o.game)}` : ""}</small></span></a>` : "";
  const facts = f.recorded.replace(/^Recorded in /, "").split(" · ");
  const rec = f.recorded ? `<span class="rec" title="${f.recorded}">${facts.map((x) => `<span>${x}</span>`).join("")}</span>` : "";
  return `<div class="feat"><a class="clip" href="/s/${c.id}"><span class="th">${thumb(c, false)}${PLAY}${c.dur ? `<b>${len(c.dur)}</b>` : ""}</span></a>
<div class="finfo"><div><span class="ftag">Featured</span><h2 data-raw><a href="/s/${c.id}">${esc(c.title)}</a></h2><p>${f.icon ? `<img class="fgi" src="/g/${esc(f.icon)}.png" alt="">` : ""}${[c.game, f.at ? dayOf(f.at, "short") : ""].filter(Boolean).map(esc).join(" · ")}</p>${rec}<div class="fs"><span><b>${short(c.views)}</b>view${s1(c.views)}</span>${f.shown ? `<span><b>${short(c.likes)}</b>like${s1(c.likes)}</span><span><b>${short(c.comments)}</b>comment${s1(c.comments)}</span>` : ""}</div></div>${mid ? `<div class="fmid">${mid}</div>` : ""}${side}</div></div>`;
}

// ----- the clips -----
const svg = (d) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg>`, DOWN = svg("M6 9l6 6 6-6"), TICK = svg("M5 12.5l4.5 4.5L19 7.5");
const PAD = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7.5 7h9a5.5 5.5 0 0 1 5.2 7.3l-.9 2.6a2.2 2.2 0 0 1-3.7.7L15 15.5H9l-2.1 2.1a2.2 2.2 0 0 1-3.7-.7l-.9-2.6A5.5 5.5 0 0 1 7.5 7z M8 9.8v3.4 M6.3 11.5h3.4 M15.5 11h.1 M17.5 12.5h.1"/></svg>';
const SORTS = [["new", "Newest"], ["old", "Oldest"], ["likes", "Likes"], ["views", "Views"]];
/// the cards, and the "More clips" button when there are more than fit (60 at a time)
function clipParts(c, handle) {
  const iconOf = new Map(c.games.map((g) => [g.name, g.icon])), letter = (g, cls) => `<i${cls} aria-hidden="true">${esc(g.trim().charAt(0).toUpperCase())}</i>`;
  // each clip's game with its icon under the title (21 Dec 2026)
  const mark = (g) => (!g ? "" : iconOf.get(g) ? `<img class="cgi" src="/g/${esc(iconOf.get(g))}.png" alt="">` : letter(g, ' class="cgi"'));
  const cards = c.clips.map((s) => clipCard({ ...s, slug: s.link }, true).replace('<article class="cc"', `<article class="cc" data-g="${esc(s.game)}" data-l="${s.likes}" data-v="${s.views}"`).replace("<p><span>", `<p><span>${mark(s.game)}`)).join("");
  const more = c.more ? `<a class="cmore" href="${esc(moreHref(handle, { g: c.game, s: c.sort, p: c.page }))}#clips" data-more>More clips</a>` : "";
  // up to 5 games the chips stand in a row under the heading, one click each; with more, they sit behind the game button
  const chips = `<div class="gm" id="gm"><button${c.game ? "" : ' class="on"'} data-g="" type="button">All games</button>${c.games.map((g) => `<button data-g="${esc(g.name)}"${g.name === c.game ? ' class="on"' : ""} type="button">${g.icon ? `<img src="/g/${esc(g.icon)}.png" alt="">` : letter(g.name, "")}${esc(g.name)} <em>${g.n}</em></button>`).join("")}</div>`;
  // two buttons on the Clips row (21 Dec 2026): one opens every game as a chip with its icon, one sorts the clips
  const many = c.games.length > 5;
  const gameDD = many ? `<div class="dd"><button class="ddb" id="gmb" type="button" aria-haspopup="true" aria-expanded="false" aria-label="Show the clips of one game"><span class="ddl">${PAD}</span>${DOWN}</button><div class="ddm" hidden><p>Games</p>${chips}</div></div>` : "";
  const sortDD = c.clips.length > 1 ? `<div class="dd"><button class="ddb" type="button" aria-haspopup="true" aria-expanded="false" aria-label="Sort the clips">${svg("M4 6h16 M7 12h10 M10 18h4")}${DOWN}</button><div class="ddm" id="srt" hidden>${SORTS.map(([k, w]) => `<button data-s="${k}" type="button"${k !== c.sort ? "" : ' class="on"'}>${w}${TICK}</button>`).join("")}</div></div>` : "";
  const tools = (gameDD || sortDD ? `<div class="ctools">${gameDD}${sortDD}</div>` : "") + (c.games.length > 1 && !many ? chips.replace('class="gm"', 'class="gm inl"') : "");
  return { cards, more, tools };
}
const clipsRow = (c, handle) => {
  const { cards, more, tools } = clipParts(c, handle), asked = c.more || c.page > 1 || c.game || c.sort !== "new";
  return `<div class="hr"><h2>Clips</h2>${tools}</div><div class="pgrid" id="clips"${asked ? " data-srv" : ""}>${cards}</div>${more}`;
};
const pinnedRow = (b) => `<h2>Pinned clips</h2><div class="pgrid">${b.clips.map((c) => `<a class="clip" href="/s/${c.id}"><span class="th">${thumb(c)}${PLAY}${c.dur ? `<b>${len(c.dur)}</b>` : ""}</span>
<span class="ct"><strong data-raw>${esc(c.title)}</strong>${c.game ? `<small>${esc(c.game)}</small>` : ""}</span></a>`).join("")}</div>`;

// ----- the top -----
// the site's own mark, a coloured square for one without
const dot = (x) => markSvg(x.k) || `<i style="background:${x.color}"></i>`;
function linkRow(links) {
  if (!links.length) return "";
  return `<div class="lk">${links.map((x) => (x.url ? `<a href="${esc(x.url)}" rel="nofollow noopener ugc" target="_blank">${dot(x)}${x.site}</a>` : `<span>${dot(x)}${x.site}: ${esc(x.name)}</span>`)).join("")}</div>`;
}
function picture(h) {
  const v = h.moving, still = h.avatar ? `<img class="av" src="${h.avatar}" alt="">` : `<span class="av">${esc(h.name[0].toUpperCase())}</span>`;
  if (!v) return `<span class="ring">${still}</span>`;
  return `<span class="ring">${h.movingType === "image/gif" ? `<img class="av" src="${v}" alt="">` : `<video class="av" src="${v}" muted loop playsinline autoplay${h.avatar ? ` poster="${h.avatar}"` : ""}></video>`}</span>`;
}
const counted = (n, word) => `<span class="count"><b>${short(n)}</b>${word}${s1(n)}</span>`;
// a name of only small letters, and one with letters that hang below the line, get their badges a little lower (.nm.low, .dsc)
const lowName = (n) => (/^[acegmnopqrsuvwxyz .,_-]+$/.test(n) ? (/[gjpqy]/.test(n) ? " low dsc" : " low") : "");

/// a background behind the page, and the darker boxes that go with it
function background(l) {
  if (!l.bg) return "";
  return l.bgType.startsWith("video/") ? `<div class="bgclip" aria-hidden="true"><video muted loop playsinline${l.bgStill ? ` poster="${l.bgStill}"` : ""} data-src="${l.bg}"></video></div>` : `<div class="bgclip" aria-hidden="true"><img src="${l.bg}" alt=""></div>`;
}
// a box's own picture lies under a dark layer so its text stays readable
const lookCss = (l, parts) => pictureCss(l.bg, l.banner && `url(${l.banner})`)
  + Object.entries(l.boxPics).filter(([k]) => parts.some((b) => b.k === k)).map(([k, u]) => `.box[data-k="${k}"]{background-image:linear-gradient(90deg,#0a0a0ad9,#0a0a0a99),url(${u});background-size:cover;background-position:center}`).join("") + BOX_CSS + (parts.some((b) => b.k === "box") ? PIECE_CSS : "");

/// GET /u/<handle>. L = the server's own helpers: { notFound, SITE_CSP } and what profileList needs
export async function profilePage(req, env, handle, L) {
  const p = await env.DB.prepare("SELECT * FROM profiles WHERE handle = ?").bind(handle).first();
  const url = new URL(req.url), origin = url.origin, ask = clipAsk(url), got = p && await profileList(env, p, ask, L);
  if (!got) return L.notFound(req, env);
  const { look, parts } = got, part = (k) => parts.find((b) => b.k === k), clips = part("clips");
  if (ask.part) { const x = clipParts(clips, p.handle); return clipsOnly(x.cards, x.more); }
  const h = part("head"), lead = part("featured"), pinned = part("pinned"), wall = part("wall");
  // the boxes above the big clip and the ones under the clips, as the list has them
  const at = lead ? parts.indexOf(lead) : 0, drawn = (l) => l.filter((b) => DRAW[b.k]).map((b) => DRAW[b.k](b)).join(""), above = drawn(parts.slice(0, at)), boxes = drawn(parts.slice(at));
  const badges = h.badges.map((m) => badgeHtml(m, h.premiumSince, h.since)).join(""), song = songHtml(h.song, h.song ? h.song.file : "", esc);
  const desc = h.bio || `${h.name} clips with Echo, the lightweight, ad-free game clipper.`;
  // Discord's big card: the strip of the share links, what the page says on top, and three of its clips
  const pics = [...new Set([...(lead ? [lead.clip || lead] : []), ...(pinned ? pinned.clips : []), ...(clips ? clips.clips : [])].filter((c) => c && c.thumb).map((c) => `${origin}/s/${c.id}.jpg`))].slice(0, 3);
  const card = isDiscord(req) ? await personCard(env, p, origin, { title: `${h.name} (@${h.handle})`, about: h.bio, more: pics, buttons: [["See my clips", `${origin}/u/${h.handle}`], ["Get Echo", `${origin}/download?via=card`]],
    line: h.counts ? [["clip", h.counts.clips], ["follower", h.counts.followers], ["view", h.counts.views]].filter((x) => x[1]).map(([w, n]) => `${short(n)} ${w}${s1(n)}`).join(" · ") : "" }, { pro: () => look.pro, suspension }) : "";
  const html = `<!doctype html><html lang="en" data-type="software" data-radius="round" data-ground="sage" data-buttons="arrow" data-motion><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>${esc(h.name)} (@${esc(h.handle)}) - Echo</title>
<meta name="description" content="${esc(desc)}">
<meta name="theme-color" content="${look.color}">
<meta property="og:site_name" content="Echo">
<meta property="og:title" content="${esc(h.name)} (@${esc(h.handle)})">
<meta property="og:description" content="${esc(desc)}">
<meta property="og:type" content="profile">
<meta property="og:url" content="${origin}/u/${h.handle}">
<meta property="og:image" content="${h.avatar ? origin + h.avatar : origin + "/og-card.jpg?v=4"}">
<meta name="twitter:card" content="summary">${card}${h.listed ? "" : `<meta name="robots" content="noindex">`}
<link rel="icon" href="/favicon.svg?v=3" type="image/svg+xml">
${SHELL_HEAD}
<script src="/say.js"></script>
<style>
${PAGE_CSS}${lookCss(look, parts)}${song ? SONG_CSS : ""}${FOLLOW_CSS}${url.searchParams.has("preview") ? "html{scrollbar-width:none}html::-webkit-scrollbar{display:none}" : ""}
</style><style id="look-theme">${themeStyle(look)}</style><link rel="stylesheet" href="/medal.css">${wall ? `<link rel="stylesheet" href="/talk.css">` : ""}</head><body>
${SHELL_HEADER}
${background(look)}
<main id="top" class="xp"><div class="glass" aria-hidden="true"><i></i></div>
<div class="hcard"><div class="banner"></div>
<div class="head">${picture(h)}<div class="who"><div class="nm${lowName(h.name)}"><h1 data-raw>${esc(h.name)}</h1>${badges ? `<div class="bds">${badges}</div>` : ""}</div><div class="handle"><span class="atc" title="Copy">@${esc(h.handle)}</span> · <span>here since ${dayOf(h.since, "long")}</span></div></div>
<div class="meta">${!h.counts ? "" : `${counted(h.counts.views, "view")}${h.counts.clips ? counted(h.counts.clips, "clip") : ""}<button type="button" class="count fl" id="fl" aria-haspopup="dialog"><b>${short(h.counts.followers)}</b>follower${s1(h.counts.followers)}</button>`}<button class="fbtn" id="fbtn" data-h="${esc(h.handle)}"><span class="fofx-t"><svg viewBox="0 0 24 24" width="19" height="19" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8z M3.5 20c0-3.6 2.9-6 6.5-6s6.5 2.4 6.5 6 M19 8v6 M16 11h6"/></svg>Follow</span></button><button id="more" type="button" aria-label="More"></button></div></div>
${h.bio ? `<p class="bio" data-raw>${esc(h.bio)}</p>` : ""}${linkRow(h.links)}${song}</div>
${above ? `<div class="cases">${above}</div>` : ""}
${lead ? featured(lead) : ""}
${pinned ? pinnedRow(pinned) : ""}
${clips ? clipsRow(clips, h.handle) : ""}
${lead || pinned || (clips && clips.clips.length) ? "" : `<p class="empty">No clips here yet.</p>`}
${boxes ? `<div class="cases">${boxes}</div>` : ""}
${wall ? `<section class="talk wall" id="wall" data-h="${esc(h.handle)}" aria-label="Wall"><h2>Wall</h2></section>` : ""}
<p class="xp-foot">Echo profile · <a href="/terms">Terms</a></p>
</main>
${SHELL_FOOTER}
<script src="/ask.js" defer></script>
${wall ? `<script src="/talk.js" defer></script>` : ""}<script src="/followfx.js" defer></script><script src="/profile.js" defer></script>
</body></html>`;
  return new Response(req.method === "HEAD" ? null : html, { headers: {
    "content-type": "text/html; charset=utf-8", "cache-control": keepFor(got, "public, max-age=60"),
    // a linked song's player may load from its site, and only after a press (song.js)
    "content-security-policy": L.SITE_CSP + (song && !h.song.file ? `; frame-src ${SONG_FRAMES}` : ""),
    "x-content-type-options": "nosniff", "referrer-policy": "strict-origin-when-cross-origin",
  } });
}

const PAGE_CSS = `main.xp{--g:24px;max-width:${Z.width.normal}px;margin:0 auto;padding:calc(var(--nav,72px) + 24px) var(--g) 72px}@media(min-width:640px){main.xp{--g:48px}}@media(min-width:1024px){main.xp{--g:80px}}main.xp>section{height:auto!important;min-height:0!important;padding-top:12px!important;padding-bottom:12px!important}main.xp a{color:inherit;text-decoration:none}
.banner{height:${clampOf(Z.head.normal)};border-radius:20px;background:radial-gradient(60% 130% at 20% 0%,var(--ban1),transparent 70%),radial-gradient(60% 130% at 92% 120%,var(--ban2),transparent 70%),#16161a;border:1px solid #26262c}
.head{display:flex;align-items:flex-end;gap:20px;padding:0 32px;margin-top:-${Z.faceUp}px;flex-wrap:wrap}
.av{width:${Z.face}px;height:${Z.face}px;border-radius:50%;object-fit:cover;border:5px solid #0a0a0a;background:var(--pc);display:grid;place-items:center;font-size:44px;font-weight:700;color:#fff;flex:none}span.av:not(:has(*)){display:block;text-align:center;align-content:center;text-box:trim-both cap alphabetic}
.who{padding-bottom:8px;min-width:0}
h1{font-weight:500;font-size:clamp(${Z.name[0]}px,3vw,${Z.name[1]}px);line-height:1.1;letter-spacing:-.03em;word-break:break-word}
.handle{color:#a0a0ab;font-size:15px}
.meta{margin-left:auto;padding-bottom:12px;display:flex;gap:10px;align-items:center}
/* the numbers are one quiet line centred on the buttons, the buttons stand on their own (21 Dec 2026: three stacked tiles with dividers next to two buttons read as a dashboard row and sat just off the name block) */.count{display:inline-flex;align-items:baseline;gap:6px;padding:0;margin:0 0 0 18px;min-width:0;border:0;background:none;font:inherit;font-size:15px;line-height:1.5;color:#a0a0ab;text-align:left}.count:first-child{margin-left:0}.meta .count:has(+.fbtn,+[hidden]){margin-right:14px}.count b{display:inline;font:500 14px/1 "JetBrains Mono",ui-monospace,monospace;color:#f5f5f7;font-variant-numeric:tabular-nums}/* one line under number and word together (a text underline broke at the gap between them) */button.count{cursor:pointer;padding:3px 0;margin-block:-3px;background:linear-gradient(var(--pc),var(--pc)) left bottom/0 1px no-repeat;transition:color .15s ease,background-size .2s ease}button.count:hover,button.count:focus-visible{color:#f5f5f7;background-size:100% 1px}.meta{align-items:center;padding-bottom:0}
.nm{display:flex;align-items:center;gap:10px;flex-wrap:wrap}/* the badges sit on the middle of the capitals; a name of only small letters (nosamayy) has no capitals, so there they sit on the middle of the small letters, else they float above it (21 Dec 2026) */.nm.low .bds{font-size:clamp(28px,3vw,38px);transform:translateY(.095em)}/* "yy" and the like hang below the line, so the word looks lower: the badges follow it, and the @ line moves down to keep its gap (21 Dec 2026) */.nm.low.dsc .bds{transform:translateY(.2em)}.nm.dsc{margin-bottom:5px}/* the counts' words sat 2 px above the @ line's: the row moves down onto the same line (21 Dec 2026) */@media(min-width:861px){.meta{position:relative;top:2px}}.nm.low .bds>*{font-size:1rem}.bds{display:flex;gap:5px}
.bd{position:relative;width:28px;height:28px;--s:28px;display:grid;place-items:center;cursor:default;transition:transform .2s cubic-bezier(.2,1.5,.4,1)}.bd:hover,.bd:focus-visible{transform:translateY(-2px);z-index:6}
.bd svg{stroke-width:2.1}
${BADGE_TIP_CSS}
@property --a{syntax:"<angle>";inherits:false;initial-value:0deg}@keyframes ring{to{--a:360deg}}
.ring{padding:4px;border-radius:50%;background:conic-gradient(from var(--a),var(--pc),var(--ring2) 35%,var(--pc) 70%,var(--ring4),var(--pc));animation:ring 6s linear infinite;flex:none}.ring .av{border-color:#0a0a0a}
@media(prefers-reduced-motion:reduce){.ring{animation:none}.bd,.tip{transition:opacity .15s}}
.fbtn{height:44px;padding:0 22px;border-radius:10px;border:0;font:inherit;font-weight:500;cursor:pointer;transition:filter .15s,transform .15s,background-color .15s ease,color .15s ease,box-shadow .15s ease}/* the icon and word sit in the exact middle (as a plain button they rode a few px high) */.fbtn{display:inline-flex;align-items:center;justify-content:center;line-height:1}.fbtn .fofx-t{display:inline-flex;align-items:center;gap:8px;line-height:1}.fbtn svg{flex:none}/* following is the quiet state: the coloured button is for the step still to take (21 Dec 2026) */.fbtn.fbtn[aria-pressed="true"]{background:#ffffff14;color:#f5f5f7}.fbtn.fbtn[aria-pressed="true"]:hover{background:#ffffff21;filter:none}main.xp .fbtn{color:var(--btn-ink,var(--pc-ink));background:var(--btn-fill,var(--pc-fill,var(--pc)))}
.fbtn:hover{filter:brightness(1.1)}.meta .mb__btn{background:#ffffff14;border-color:transparent;border-radius:10px}.meta .mb__btn:hover{background:#ffffff24}.meta #more svg{width:21px;height:21px;stroke-width:3.4}.info .mb__btn{transition:background-color .15s ease,border-color .15s ease}
.bio{margin:20px 32px 0;color:#d6d6d6;white-space:pre-wrap;overflow-wrap:anywhere;max-width:70ch}
h2{font-size:${Z.title}px;font-weight:500;letter-spacing:-.02em;color:#efefef;margin:${Z.top}px 0 20px}
.pgrid{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(${Z.card}px,100%),1fr));gap:${Z.gap[0]}px ${Z.gap[1]}px}
.clip{display:block;transition:transform .2s cubic-bezier(.2,.8,.2,1)}.clip:hover{transform:translateY(-2px)}
.th{position:relative;display:block;overflow:hidden;border-radius:14px;box-shadow:0 0 0 1px #ffffff1f;aspect-ratio:16/9;background:linear-gradient(135deg,var(--pc-20),#1e1e23)}
.th img{width:100%;height:100%;object-fit:cover;display:block;transition:transform .5s cubic-bezier(.2,.8,.2,1)}.clip:hover img{transform:scale(1.03)}.clip:hover .th{box-shadow:0 0 0 1px var(--pc)}
.th b{position:absolute;right:8px;bottom:8px;font-size:12.5px;background:#000c;padding:1px 6px;border-radius:6px}
.play{position:absolute;left:50%;top:50%;width:46px;height:46px;margin:-23px 0 0 -23px;border-radius:50%;background:#0009;display:grid;place-items:center;opacity:0;transition:opacity .15s}
.clip:hover .play{opacity:1}.play svg{width:22px;height:22px;fill:#fff;stroke:#fff;stroke-width:2;stroke-linejoin:round}
.ct{display:block;padding:12px 2px 0}.ct strong{display:block;font-size:15px;font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.ct small{color:#a3a3a3;font-size:12.5px}
.empty{margin-top:24px;color:#c4c4c4;padding:32px;border-radius:20px;border:1px dashed #ffffff2b}
.xp-foot{margin-top:64px;color:#a3a3a3;font-size:14px}.xp-foot a{color:#c4c4c4!important}.xp-foot button{transition:background-color .15s ease,color .15s ease,border-color .15s ease;font:inherit;color:#c4c4c4;background:none;border:0;padding:0;margin-left:6px;cursor:pointer}.xp-foot button::before{content:"· ";color:#a3a3a3}.xp-foot button:hover{color:#efefef}
${CARD_CSS}.cc__p:hover .th{outline-color:var(--pc)}.cc[hidden]{display:none}
.hr{display:flex;flex-wrap:wrap;gap:12px 24px;align-items:center;justify-content:space-between;margin:48px 0 20px}.hr h2{margin:0}.gm{display:flex;flex-wrap:wrap;gap:2px 22px}.gm button{font:inherit;font-size:15px;min-height:36px;padding:0;border:0;border-bottom:2px solid transparent;border-radius:0!important;background:none;color:#a0a0ab;cursor:pointer;transition:color .15s,border-color .15s}.gm button:hover{color:#efefef}.gm button.on{color:#efefef;border-color:var(--pc)}.gm em{font-style:normal;color:#8e8e98;margin-left:4px;font-size:12.5px}/* the Clips row's game and sort buttons and their menus (21 Dec 2026) */.ctools{display:flex;gap:8px}.dd{position:relative}.ddb{display:inline-flex;align-items:center;gap:6px;min-height:40px;padding:0 10px 0 12px;border:1px solid #ffffff12;border-radius:10px;background:#ffffff0d;-webkit-backdrop-filter:blur(14px) saturate(1.3);backdrop-filter:blur(14px) saturate(1.3);color:#e4e4ea;font:inherit;font-size:15px;cursor:pointer;transition:background-color .15s,border-color .15s}.ddb:hover,.ddb[aria-expanded="true"]{background:#ffffff14}.ddb.on{border-color:var(--pc);background:color-mix(in oklab,var(--pc) 18%,transparent)}.ddb svg{width:20px;height:20px;fill:none;stroke:currentColor;stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round}.ddb>svg:last-child{width:16px;height:16px;color:#a0a0ab;transition:transform .15s}.ddb[aria-expanded="true"]>svg:last-child{transform:rotate(180deg)}.ddl{display:inline-flex;align-items:center;gap:8px}.ddl img,.ddl i{width:22px;height:22px;border-radius:6px;object-fit:cover}.ddl i{display:grid;place-items:center;font-style:normal;font-size:11px;font-weight:600;background:color-mix(in oklab,var(--pc) 35%,#1a1a1f);color:#fff}.ddm{position:absolute;right:0;top:calc(100% + 8px);z-index:20;padding:8px;border:1px solid #ffffff14;border-radius:14px;background:#18181bb8;-webkit-backdrop-filter:blur(20px) saturate(1.3);backdrop-filter:blur(20px) saturate(1.3);box-shadow:0 16px 40px #0007;min-width:180px}.ddm>p{margin:4px 6px 10px;font-size:12.5px;color:#8e8e98}#srt button{display:flex;align-items:center;justify-content:space-between;gap:24px;width:100%;min-height:40px;padding:0 10px;border:0;border-radius:10px;background:none;color:#e4e4ea;font:inherit;font-size:15px;cursor:pointer;text-align:left}#srt button:hover{background:#ffffff0d}#srt button svg{width:18px;height:18px;fill:none;stroke:currentColor;stroke-width:2;stroke-linecap:round;stroke-linejoin:round;visibility:hidden}#srt button.on{color:var(--pc)}#srt button.on svg{visibility:visible}#gm{display:flex;flex-wrap:wrap;gap:8px;width:min(440px,calc(100vw - 48px))}#gm.inl{order:3;flex-basis:100%;width:auto;margin-top:4px}/* on the profile a clip says its game with its icon, then its views, from the left edge like the picture above (21 Dec 2026) */.pgrid .cc p{justify-content:flex-start;gap:0}.pgrid .cc p span:first-child{display:inline-flex;align-items:center;gap:7px}.pgrid .cc p span:first-child:not(:empty)+span:before{content:"·";margin:0 7px}.cgi{width:18px;height:18px;border-radius:6px;flex:none}.cmore{display:flex;width:fit-content;margin:28px auto 0;padding:11px 22px;border-radius:10px;border:1px solid #ffffff14;background:#ffffff0d;color:#e4e4e7;font-weight:500;text-decoration:none;transition:background .15s}.cmore:hover{background:#ffffff17}.cmore.busy{opacity:.6;pointer-events:none}i.cgi{display:grid;place-items:center;font-style:normal;font-size:10px;font-weight:600;background:color-mix(in oklab,var(--pc) 35%,#1a1a1f);color:#fff}#gm button{display:inline-flex;align-items:center;gap:9px;min-height:40px;padding:0 14px 0 8px;border:1px solid #ffffff14;border-radius:10px!important;background:#ffffff08;color:#c4c4cc;font-size:15px;transition:background-color .15s,border-color .15s,color .15s}#gm button:first-child{padding-left:14px}#gm button:hover{background:#ffffff12;color:#f5f5f7}#gm button.on{background:color-mix(in oklab,var(--pt,var(--pc)) 20%,transparent);border-color:var(--pt,var(--pc));color:#f5f5f7}#gm em{font:500 13px/1 "JetBrains Mono",ui-monospace,monospace;color:#8e8e98;margin-left:2px}#gm img,#gm i{width:24px;height:24px;border-radius:6px;flex:none;object-fit:cover}#gm i{display:grid;place-items:center;font-style:normal;font-size:12.5px;font-weight:600;background:color-mix(in oklab,var(--pc) 35%,#1a1a1f);color:#fff}
:focus-visible{outline:2px solid #a996ff;outline-offset:3px}
/* the header stays above the boxes after it: its entrance leaves a transform, which made its ... menu open under them (21 Dec 2026) */.hcard{position:relative;z-index:4}.hcard{animation:rise .5s cubic-bezier(.2,.8,.2,1) both}@keyframes rise{from{opacity:0;transform:translateY(10px)}}
@media(prefers-reduced-motion:reduce){.hcard{animation:none}.clip,.th img,.get,.fbtn{transition:none}.clip:hover,.clip:hover img{transform:none}}
@media(max-width:860px){.meta{margin-left:0;width:100%;padding-bottom:0}.meta .fbtn{margin-left:auto}.meta{align-items:center}}@media(max-width:400px){.meta{flex-wrap:wrap}}
@media(max-width:640px){.head{padding:0 8px}.bio{margin:16px 8px 0}}
/* phones (22 Dec 2026): a badge's box stands right above the name, as wide as the row. It lay along the bottom of the screen, but a
   look with a blurred box behind the badges makes that box what "fixed" counts from, and the text got one or two words per line.
   The numbers keep their width; when Follow doesn't fit next to them it gets a line of its own */
@media(max-width:640px){.nm{position:relative}.nm .bds{-webkit-backdrop-filter:none;backdrop-filter:none}.nm .bd{position:static}.nm .bd .tip{position:absolute;left:0;right:0;bottom:calc(100% + 10px);width:auto;max-width:none}.nm .bd .tip:after{display:none}
.who{width:100%}.meta{flex-wrap:wrap;row-gap:14px}.meta .count{flex:none}.meta .fbtn{flex:1 0 auto}}
`;
const BOX_CSS = `
.feat{display:grid;grid-template-columns:minmax(0,1.7fr) minmax(240px,1fr);gap:40px;align-items:stretch;margin-top:40px}/* the bottom of the featured column: another clip of theirs, its picture level with the clip's bottom edge (21 Dec 2026: Watch stood there alone in an empty column) */.fside{margin-top:8px;padding-top:24px;border-top:1px solid #ffffff12;display:grid;grid-template-columns:minmax(0,46%) minmax(0,1fr);gap:16px;align-items:center;text-decoration:none!important;color:inherit}.fside img,.fside .nopic{width:100%;aspect-ratio:16/9;object-fit:cover;border-radius:10px;display:block;background:#1e1e23;box-shadow:0 0 0 1px #ffffff1f;transition:transform .5s}.fside:hover img{transform:scale(1.02)}.fside span{display:grid;gap:4px;min-width:0}.fside em{font-style:normal;font-size:12.5px;font-weight:600;letter-spacing:.04em;text-transform:uppercase;color:var(--pc)}.fside b{font-size:17px;font-weight:500;color:#f5f5f7;overflow-wrap:anywhere}.fside small{font-size:14px;color:#a0a0ab}/* the numbers as tiles, one figure each; the arrow cursor, as they are read, not typed in */.sts{grid-column:1/-1;display:grid;grid-template-columns:repeat(var(--n,4),minmax(0,1fr));gap:16px}.box.stt{display:grid;place-content:center;justify-items:center;gap:6px;padding:26px 16px;text-align:center;cursor:default}.stt b{font-size:24px;font-weight:600;letter-spacing:-.01em;color:#f5f5f7;max-width:100%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.stt span{font-size:15px;color:#a0a0ab}@media(max-width:760px){.sts{grid-template-columns:repeat(2,minmax(0,1fr));gap:12px}}/* the text beside the clip lines up with it: the name with its top edge, the numbers and Watch with its bottom one (21 Dec 2026: the column floated in the middle with Watch on its own) */.finfo{display:flex;flex-direction:column;justify-content:flex-start;gap:24px;min-width:0;padding:2px 0}.finfo p{display:flex;align-items:center;gap:8px}.fgi{width:18px;height:18px;border-radius:6px;flex:none}.finfo h2+p{margin-bottom:12px}.finfo .rec{display:flex;flex-wrap:wrap;gap:4px 14px;font:12.5px/1.4 "JetBrains Mono",ui-monospace,monospace;text-transform:uppercase;letter-spacing:.04em;color:#8e8e98}.feat .finfo h2{font-size:28px}.finfo h2 a{color:inherit;text-decoration:none}.finfo h2 a:hover{color:var(--pc)}.fmid{display:grid;gap:14px}.fab{margin:0;color:#c4c4cc;line-height:1.5;display:-webkit-box;-webkit-line-clamp:3;-webkit-box-orient:vertical;overflow:hidden}.fsay{display:flex;gap:10px;align-items:flex-start;padding:12px 14px;border-radius:10px;background:#ffffff0a;color:#c4c4cc;font-size:14px;line-height:1.45;text-decoration:none!important;transition:background-color .15s ease}.fsay:hover{background:#ffffff12}.fsay svg{width:16px;height:16px;flex:none;margin-top:2px;fill:none;stroke:#8e8e98;stroke-width:1.8;stroke-linejoin:round}.fsay span{display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}.fsay b{color:#f5f5f7;font-weight:500}.feat a.fwatch{display:inline-flex;align-items:center;text-decoration:none}
.feat .clip,.feat .clip:hover{transform:none}.feat .th{transform:translateZ(0);isolation:isolate;transition:box-shadow .2s}
.feat .th{border-radius:${Z.big}px}.feat .th .play{opacity:1;width:64px;height:64px;margin:-32px 0 0 -32px}.feat .play svg{width:28px;height:28px}
.ftag{display:inline-block;font-size:12.5px;font-weight:600;letter-spacing:.04em;text-transform:uppercase;color:var(--pc);margin-bottom:10px}
.feat h2{margin:0;color:#f5f5f7;font-size:24px;font-weight:500;letter-spacing:-.02em;line-height:1.15;overflow-wrap:anywhere}.feat p{color:#a3a3a3;margin-top:8px}
.fs{display:flex;gap:24px;margin-top:20px}.fs span{color:#a0a0ab;font-size:12.5px}.fs b{display:block;color:#f5f5f7;font-size:20px;font-weight:500}
.cases{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:${Z.boxGap}px;margin-top:40px}
.box{border:1px solid #ffffff1c;background:#131316;border-radius:${Z.box}px;padding:${Z.boxPad[0]}px ${Z.boxPad[1]}px;min-width:0}.box.wide{grid-column:1/-1}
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
.lk i{width:9px;height:9px;border-radius:3px;display:block}.lk svg{width:20px;height:20px;flex:none;display:block}
video.av{object-fit:cover}
@media(max-width:900px){.feat,.cases{grid-template-columns:minmax(0,1fr)}.gts[style*="--n:4"],.mos[style*="--n:4"]{grid-template-columns:repeat(2,minmax(0,1fr))}}
@media(max-width:640px){.lk a,.lk span{height:44px}.gm button{min-height:44px}}
@media(max-width:600px){.wide .st{grid-template-columns:repeat(2,minmax(0,1fr))}.wide .su{grid-template-columns:auto 1fr}.gts,.mos{grid-template-columns:repeat(2,minmax(0,1fr))}}`;
