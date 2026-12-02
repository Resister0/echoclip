// echoclip.link/clips, the cards of public clips, and what stands next to a clip on its own page.
import { enough, games, list } from "./social.js";
import { FOOTER, HEAD, HEADER } from "./site-shell.js";
const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
export const short = (n) => (n >= 1e6 ? `${(n / 1e6).toFixed(1).replace(/\.0$/, "")}M` : n >= 10000 ? `${Math.round(n / 1000)}k` : n >= 1000 ? `${(n / 1000).toFixed(1).replace(/\.0$/, "")}k` : String(n));
const len = (d) => (d ? `${Math.floor(d / 60)}:${String(Math.round(d % 60)).padStart(2, "0")}` : "");
const many = (n, a, b) => `${short(n)} ${n === 1 ? a : b}`;
export const ago = (t) => {
  const d = Math.max(0, Math.floor(Date.now() / 1000) - t);
  return d < 3600 ? "just now" : d < 86400 ? many(Math.floor(d / 3600), "hour ago", "hours ago") : d < 172800 ? "yesterday" : d < 30 * 86400 ? `${Math.floor(d / 86400)} days ago`
    : new Date(t * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" });
};
const color = (c) => (/^#[0-9a-f]{6}$/i.test(c || "") ? c : "#7c5cff");
export const face = (p) => (p.avatar ? `<img class="fc" src="/u/${p.handle}/avatar.jpg?v=${p.avatar}" alt="" loading="lazy">` : `<i class="fc" style="background:${color(p.color)}">${esc((p.pname || p.name || p.handle)[0].toUpperCase())}</i>`);
export const titleOf = (s) => (s.title || s.key.split("/").pop().replace(/\.mp4$/i, "")).trim() || "Clip";
const href = (s) => `/s/${esc(s.slug || s.id)}`;
const pic = (s) => `<span class="th">${s.thumb ? `<img src="/s/${s.id}.jpg" alt="" loading="lazy">` : ""}${s.dur ? `<b>${len(s.dur)}</b>` : ""}</span>`;
const counts = (s) => [many(s.views || 0, "view", "views"), s.likes ? many(s.likes, "like", "likes") : ""].filter(Boolean).join(" · ");
const facts = (s) => [s.game, many(s.views || 0, "view", "views"), s.likes ? many(s.likes, "like", "likes") : ""].filter(Boolean).map(esc).join(" · ");
/// a clip as a card: picture, name, who made it. own = on that person's page, where everything is theirs
export const clipCard = (s, own) => `<article class="cc"><a class="cc__p" href="${href(s)}" tabindex="-1" aria-hidden="true">${pic(s)}</a><div class="cc__t">${own === true ? "" : `<a href="/u/${s.handle}" tabindex="-1" aria-hidden="true">${face(s)}</a>`}<div><a class="cc__n" href="${href(s)}">${esc(titleOf(s))}</a><p>${[own === true ? "" : `<a href="/u/${s.handle}">${esc(s.pname || s.handle)}</a>`, esc(s.game || "")].filter(Boolean).join(" · ")}</p><p>${counts(s)}</p></div></div></article>`;

export const CARD_CSS = `
.th{position:relative;display:block;overflow:hidden;border-radius:14px;box-shadow:0 0 0 1px #ffffff1f;aspect-ratio:16/9;background:linear-gradient(135deg,#7c5cff33,#1e1e23)}
.th img{width:100%;height:100%;object-fit:cover;display:block;transition:transform .5s cubic-bezier(.2,.8,.2,1)}.th b{position:absolute;right:8px;bottom:8px;font-size:12.5px;font-weight:500;background:#000c;padding:1px 7px;border-radius:6px;color:#fff}
.cc:hover .th img,.mini:hover .th img,.spot:hover .th img{transform:scale(1.03)}.cc:hover .th,.mini:hover .th{box-shadow:0 0 0 1px #7c5cff}
.cc,.cc>a{min-width:0}.cc__p{display:block}.cc__t{display:flex;gap:12px;margin-top:12px;min-width:0}.cc__t>div{min-width:0}
.cc a,.mini{text-decoration:none;color:inherit}.cc__n{display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;font-weight:500;line-height:1.35;overflow-wrap:anywhere}
.cc p{color:#a3a3a3;font-size:14px;line-height:1.45;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.cc p a:hover,.cc__n:hover{text-decoration:underline;text-underline-offset:3px}
.fc{width:36px;height:36px;border-radius:50%;object-fit:cover;flex:none;display:grid;place-items:center;color:#fff;font-style:normal;font-size:15px;font-weight:500}
@media(prefers-reduced-motion:reduce){.th img{transition:none!important;transform:none!important}}`;

// ----- next to a clip -----
export const SIDE_CSS = `${CARD_CSS}
.lay{display:grid;grid-template-columns:minmax(0,1fr) 340px;gap:40px;align-items:start}.lay.one{grid-template-columns:minmax(0,1fr)}
.side h2{font-size:18px;font-weight:500;letter-spacing:-.01em;margin:0 0 14px}.side section+section{margin-top:28px}
.mini{display:grid;grid-template-columns:148px minmax(0,1fr);gap:12px;margin-bottom:14px}.mini:hover strong{text-decoration:underline;text-underline-offset:3px}.mini .th{border-radius:10px}.mini strong{display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;font-weight:500;font-size:15px;line-height:1.35;overflow-wrap:anywhere}.mini small{display:block;color:#a3a3a3;font-size:13px;margin-top:2px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.side .promo{margin-top:28px;display:block}.side .promo .logo{display:none}.side .promo .btn{margin:16px 0 0;width:100%;justify-content:center}.side .promo .pts{display:none}
@media(max-width:1023px){.lay{grid-template-columns:minmax(0,1fr)}.side .minis{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(300px,100%),1fr));gap:0 20px}}`;
const mini = (s) => `<a class="mini" href="${href(s)}">${pic(s)}<span><strong>${esc(titleOf(s))}</strong><small>${esc(s.pname || s.handle)}</small><small>${esc(many(s.views || 0, "view", "views"))} · ${ago(s.public_at)}</small></span></a>`;
/// more public clips of the same person and the same game; "" = there are none
export async function clipSide(env, row, prof) {
  const mine = prof ? (await list(env, { user: row.user_id, not: row.id, limit: 3 })).slice(0, 3) : [];
  const game = row.game ? (await list(env, { game: row.game, not: row.id, sort: "top", limit: 7 })).filter((s) => !mine.some((m) => m.id === s.id)).slice(0, 4) : [];
  const part = (title, rows) => (rows.length ? `<section><h2>${esc(title)}</h2><div class="minis">${rows.map(mini).join("")}</div></section>` : "");
  return part(`More from ${prof ? prof.name || prof.handle : ""}`, mine) + part(`More ${row.game}`, game);
}

// ----- /clips -----
const CSS = `
.cl{display:grid;grid-template-columns:220px minmax(0,1fr);gap:48px;padding-top:calc(var(--nav,72px) + 40px);padding-bottom:96px;align-items:start}
.cl-nav{display:grid;gap:2px;position:sticky;top:calc(var(--nav,72px) + 24px)}.cl-nav a{display:flex;align-items:center;gap:12px;min-height:44px;padding:0 12px;border-radius:12px;color:#c4c4c4;text-decoration:none}.cl-nav a:hover{background:#ffffff0d;color:#efefef}.cl-nav a.on{background:#151515;color:#efefef;box-shadow:inset 0 0 0 1px #ffffff1f}
.cl-nav p{margin:20px 12px 6px;font-size:14px;color:#a3a3a3}.cl-nav em{margin-left:auto;font-style:normal;font-size:13px;color:#a3a3a3}.cl-nav span{min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.cl-nav svg{width:20px;height:20px;flex:none;fill:none;stroke:currentColor;stroke-width:1.7;stroke-linecap:round;stroke-linejoin:round}.cl-nav img,.cl-nav .np{width:24px;height:24px;border-radius:7px;object-fit:cover;flex:none;background:#232327}
.cl h1{margin:0;font-weight:500;font-size:clamp(30px,1.4vw + 20px,42px);line-height:1.08;letter-spacing:-.035em}.cl h2{font-weight:500;font-size:24px;letter-spacing:-.02em;margin:48px 0 20px}.cl p{margin:0}
.cl-sub{color:#c4c4c4;margin-top:8px}.cl-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(280px,100%),1fr));gap:32px 20px}.cl h1+.cl-grid,.cl-sub+.cl-grid{margin-top:28px}
.spot{display:grid;grid-template-columns:1.7fr 1fr;overflow:hidden;border-radius:20px;background:radial-gradient(420px 300px at 100% 0,rgba(var(--accent-rgb,124,92,255),.15),transparent),#151515;box-shadow:0 0 0 1px #ffffff1f;color:inherit;text-decoration:none;margin-top:28px}.spot:hover{box-shadow:0 0 0 1px var(--p-accent,#7c5cff)}
.spot .th{border-radius:0;box-shadow:none;min-height:340px;height:100%;aspect-ratio:auto}.spot>div{display:flex;flex-direction:column;justify-content:center;align-items:flex-start;gap:14px;padding:32px;min-width:0}.spot strong{font-weight:500;font-size:30px;line-height:1.12;letter-spacing:-.03em;overflow-wrap:anywhere}.spot small{color:#a3a3a3;font-size:15px}.spot .by{display:flex;gap:12px;align-items:center}
.cl-btn{display:inline-flex;align-items:center;justify-content:center;min-height:44px;padding:0 22px;border-radius:999px;font-weight:500;background:var(--p-accent,#6a4cf5);color:#fff;text-decoration:none;border:0}.cl-btn.s{background:none;color:#efefef;box-shadow:inset 0 0 0 1px #ffffff2b}.cl-btn.s:hover{background:#ffffff12}
#follow{margin-top:28px}.cl-more{display:flex;gap:12px;justify-content:center;margin-top:48px}
.cl-empty{margin-top:28px;padding:40px 32px;border-radius:20px;border:1px dashed #ffffff2b;color:#c4c4c4;max-width:720px}.cl-empty p+p{margin-top:16px}.cl-empty a:not(.cl-btn){color:#efefef;text-decoration:underline;text-underline-offset:3px}
.cl-note{margin-top:64px!important;font-size:14px;color:#a3a3a3}.cl-note a{color:#c4c4c4}
@media(max-width:1023px){.cl{grid-template-columns:minmax(0,1fr);gap:24px;padding-top:calc(var(--nav,72px) + 24px)}.cl-nav{position:static;display:flex;gap:8px;overflow-x:auto;margin:0 calc(var(--gut,24px)*-1);padding:2px var(--gut,24px) 8px;scrollbar-width:none}.cl-nav a{flex:none;box-shadow:inset 0 0 0 1px #ffffff1f;border-radius:99px;padding:0 16px}.cl-nav p,.cl-nav em{display:none}}
@media(max-width:800px){.spot{grid-template-columns:minmax(0,1fr)}.spot .th{min-height:0;aspect-ratio:16/9}.spot>div{padding:24px}.spot strong{font-size:24px}}`;
const I = { home: "M12 3.5l2.6 5.3 5.9.9-4.2 4.1 1 5.8L12 16.8l-5.3 2.8 1-5.8L3.5 9.7l5.9-.9z", new: "M12 7.5v5l3 2 M12 3.5a8.5 8.5 0 1 1 0 17 8.5 8.5 0 0 1 0-17z",
  top: "M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z M12 9.2a2.8 2.8 0 1 1 0 5.6 2.8 2.8 0 0 1 0-5.6z", follow: "M9.5 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7z M3 19.5c.8-3.2 3.4-5 6.5-5s5.7 1.8 6.5 5 M18 8v6 M15 11h6" };
const svg = (k) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${I[k]}"/></svg>`;
export async function clipsPage(req, env) {
  const u = new URL(req.url), sort = ["new", "top", "following"].includes(u.searchParams.get("sort")) ? u.searchParams.get("sort") : "";
  const game = String(u.searchParams.get("game") || "").slice(0, 60), page = Math.max(1, Math.min(500, Math.round(Number(u.searchParams.get("p")) || 1)));
  const all = await games(env);
  const link = (q, icon, text, on) => `<a href="/clips${q}"${on ? ' class="on" aria-current="page"' : ""}>${svg(icon)}<span>${text}</span></a>`;
  const nav = `<nav class="cl-nav" aria-label="Clips">${link("", "home", "This week", !sort && !game)}${link("?sort=new", "new", "New", sort === "new" && !game)}${link("?sort=top", "top", "Most watched", sort === "top" && !game)}${link("?sort=following", "follow", "People you follow", sort === "following")}${all.length ? `<p>Games</p>${all.map((g) => `<a href="/clips?game=${encodeURIComponent(g.game)}"${g.game === game ? ' class="on" aria-current="page"' : ""}>${g.pic ? `<img src="/s/${g.pic}.jpg" alt="" loading="lazy">` : '<i class="np"></i>'}<span>${esc(g.game)}</span><em>${g.n}</em></a>`).join("")}` : ""}</nav>`;
  const none = `<div class="cl-empty"><p>No public clips here yet.</p><p>Show one of yours: open <a href="/links">My links</a>, pick a clip and switch on "Show on the Clips page". A share link stays private to the people who have it until you do.</p></div>`;
  let main = "", title = "Clips";
  if (sort === "following") { title = "People you follow"; main = `<h1>${title}</h1><div id="follow"><p class="cl-sub">Loading.</p></div>`; }
  else if (!sort && !game) {
    title = "Clips from Echo players";
    const week = await list(env, { sort: "week", limit: 7 }), fresh = await list(env, { sort: "new", limit: 12 }), top = week[0];
    const spot = top ? `<a class="spot" href="${href(top)}">${pic(top)}<div><small>Clip of the week</small><strong>${esc(titleOf(top))}</strong><span class="by">${face(top)}<span>${esc(top.pname || top.handle)}<br><small>${facts(top)}</small></span></span><span class="cl-btn">Watch</span></div></a>` : "";
    const others = week.slice(1, 7), seen = new Set(week.slice(0, 7).map((x) => x.id)), rest = fresh.filter((x) => !seen.has(x.id)).slice(0, 12);
    main = `<h1>${title}</h1>${spot}${others.length ? `<h2>This week</h2><div class="cl-grid">${others.map(clipCard).join("")}</div>` : ""}${rest.length ? `<h2>New</h2><div class="cl-grid">${rest.map(clipCard).join("")}</div>` : ""}`
      + (top || rest.length ? "" : none);
  } else {
    title = game || (sort === "top" ? "Most watched" : "New clips");
    const rows = await list(env, { sort: sort || "top", game, page }), next = rows.length > 24;
    const q = (p) => `/clips?${new URLSearchParams({ ...(game ? { game } : {}), ...(sort ? { sort } : {}), ...(p > 1 ? { p } : {}) })}`;
    main = `<h1>${esc(title)}</h1>${rows.length ? `<div class="cl-grid">${rows.slice(0, 24).map(clipCard).join("")}</div>` : none}${page > 1 || next ? `<div class="cl-more">${page > 1 ? `<a class="cl-btn s" href="${esc(q(page - 1))}">Back</a>` : ""}${next ? `<a class="cl-btn s" href="${esc(q(page + 1))}">More clips</a>` : ""}</div>` : ""}`;
  }
  const index = !sort && !game && (await enough(env));
  const desc = "Clips Echo players made public: aces, saves and things that went wrong, by game.";
  const html = `<!doctype html>
<html lang="en" data-type="software" data-radius="round" data-ground="sage" data-buttons="arrow" data-motion><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>${esc(title)} - Echo</title><meta name="description" content="${desc}"><meta name="theme-color" content="#7c5cff">${index ? `<link rel="canonical" href="${u.origin}/clips">` : '<meta name="robots" content="noindex">'}
<meta property="og:site_name" content="Echo"><meta property="og:title" content="${esc(title)}"><meta property="og:description" content="${desc}"><meta property="og:image" content="${u.origin}/og.png"><meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="/favicon.svg?v=2" type="image/svg+xml">
${HEAD}
<style>${CSS}${CARD_CSS}</style></head><body>
${HEADER}
<main id="top" class="wrap cl">${nav}<div>${main}<p class="cl-note">Clips are made public by the people who recorded them. <a href="/guidelines">Guidelines</a></p></div></main>
${FOOTER}
<script src="/clips.js" defer></script></body></html>`;
  return new Response(req.method === "HEAD" ? null : html, { headers: { "content-type": "text/html; charset=utf-8", "cache-control": "public, max-age=60", "x-content-type-options": "nosniff",
    "content-security-policy": "default-src 'none'; script-src 'self' 'sha256-ixmgL8FRSqbaZ57vH9PG6ncXs4GVVUtMnUxtOdfhEv4='; connect-src 'self'; img-src 'self' data: blob:; font-src 'self' data:; style-src 'self' 'unsafe-inline'; manifest-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
    "referrer-policy": "strict-origin-when-cross-origin" } });
}
