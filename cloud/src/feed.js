// echoclip.link/clips, the cards of public clips, and what stands next to a clip on its own page.
import { CARD_CSS, ago, clipCard, esc, face, gameHref, href, many, nm, pic, short, titleOf } from "./clipcard.js";
import { activeWeek, enough, find, gameSize, games, list, talked, weekSize } from "./social.js";
import { FOOTER, HEAD, HEADER } from "./site-shell.js";
import { STAGE_CSS, behind, board, gameIcon, gameTabs, slot, stage, tabs, tiles, top } from "./stage.js";
export { CARD_CSS, ago, clipCard, short };

// ----- next to a clip -----
export const SIDE_CSS = `${CARD_CSS}
.lay{display:grid;grid-template-columns:minmax(0,1fr) 340px;gap:40px;align-items:start}.lay.one{grid-template-columns:minmax(0,1fr)}
.side h2{font-size:18px;font-weight:500;letter-spacing:-.01em;margin:0 0 14px}.side section+section{margin-top:28px}
.mini{display:grid;grid-template-columns:148px minmax(0,1fr);gap:12px;margin-bottom:14px}.mini .th{border-radius:10px}.mini strong{display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;font-weight:500;font-size:15px;line-height:1.35;overflow-wrap:anywhere}.mini small{display:block;color:#a3a3a3;font-size:13px;margin-top:2px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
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
.cl-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(280px,100%),1fr));gap:32px 20px}.cl-in>.cl-grid:first-child,.cl-in>.cl-empty:first-child{margin-top:28px}
.cl-btn{display:inline-flex;align-items:center;justify-content:center;min-height:44px;padding:0 22px;border-radius:999px;font-weight:500;background:var(--p-action,#6a4cf5);color:#fff;text-decoration:none;border:0}.cl-btn.s{background:none;color:#efefef;box-shadow:inset 0 0 0 1px #ffffff2b}.cl-btn.s:hover{background:#ffffff12}
#follow{margin-top:28px}.cl-more{display:flex;gap:12px;justify-content:center;margin-top:48px}
.cl-empty{margin-top:28px;padding:40px 32px;border-radius:20px;border:1px dashed #ffffff2b;color:#c4c4c4;max-width:720px}.cl-empty p+p{margin-top:16px}.cl-empty a:not(.cl-btn){color:#efefef;text-decoration:underline;text-underline-offset:3px}
.cl-pp{display:grid;grid-template-columns:40px minmax(0,1fr) auto;gap:12px;align-items:center;padding:10px 0;color:inherit;text-decoration:none}.cl-pp b{font-weight:500;display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.cl-pp small{color:#a3a3a3;font-size:13px}.cl-pp em{font-style:normal;color:#a3a3a3;font-size:13px;font-variant-numeric:tabular-nums}
.cl-ts{display:grid;border-radius:16px;box-shadow:0 0 0 1px #ffffff1f;overflow:hidden}
.cl-t{display:grid;grid-template-columns:128px minmax(0,1fr) auto;gap:16px;align-items:center;padding:12px 16px 12px 12px;color:inherit;text-decoration:none}.cl-t+.cl-t{border-top:1px solid #ffffff14}.cl-t:hover{background:#ffffff08}
.cl-t .th{border-radius:8px}.cl-t strong{display:block;font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.cl-t small{display:block;color:#a3a3a3;font-size:14px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.cl-t q{quotes:none;display:block;margin-top:4px;color:#c4c4c4;font-size:14px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.cl-t q b{font-weight:500;color:#efefef}
.cl-t>span:last-child{text-align:right;min-width:88px}.cl-t>span:last-child b{display:block;font-size:20px;font-weight:500;font-variant-numeric:tabular-nums}.cl-t>span:last-child small{font-size:13px}
@media(max-width:640px){.cl-t{grid-template-columns:96px minmax(0,1fr);gap:2px 12px;padding:10px;align-items:start}.cl-t>.th{grid-row:span 2}.cl-t>span:last-child{grid-column:2;text-align:left;display:flex;gap:6px;align-items:baseline}.cl-t>span:last-child b{font-size:14px}.cl-t q{display:none}}
.cl-find{position:relative;width:300px;margin:0}.cl-find label{display:flex;align-items:center;gap:12px;min-height:44px;padding:0 16px;border-radius:14px;background:#151515e6;box-shadow:inset 0 0 0 1px #ffffff1f;color:#a3a3a3;cursor:text}
.cl-find label:hover{box-shadow:inset 0 0 0 1px #ffffff3d}.cl-find label:focus-within{box-shadow:inset 0 0 0 1px var(--p-accent,#7c5cff),0 0 0 3px #7c5cff33;color:#efefef}
.cl-find svg{width:20px;height:20px;flex:none;fill:none;stroke:currentColor;stroke-width:1.7;stroke-linecap:round;stroke-linejoin:round}
.cl-find input{flex:1;min-width:0;height:42px;border:0;background:none;color:#efefef;font:inherit;font-size:15px;outline:none}.cl-find input::placeholder{color:#8a8a8a}.cl-find input::-webkit-search-cancel-button{filter:invert(1) opacity(.5)}
.cl-sug{position:absolute;z-index:30;right:0;width:max(100%,min(420px,calc(100vw - 32px)));top:calc(100% + 8px);padding:8px;border-radius:14px;background:#151515;box-shadow:0 0 0 1px #ffffff1f,0 18px 48px #000a;max-height:min(70vh,560px);overflow:auto}
.cl-sug p{margin:8px 10px 4px!important;font-size:13px;color:#a3a3a3}.cl-sug p:first-child{margin-top:4px!important}
.cl-sug a{display:grid;grid-template-columns:36px minmax(0,1fr) auto;gap:12px;align-items:center;min-height:48px;padding:6px 10px;border-radius:10px;color:#efefef;text-decoration:none}
.cl-sug a.on,.cl-sug a:hover{background:#ffffff0f}.cl-sug b{font-weight:500;display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.cl-sug small{display:block;color:#a3a3a3;font-size:13px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.cl-sug em{font-style:normal;color:#a3a3a3;font-size:13px}
.cl-sug img,.cl-sug .np{width:36px;height:36px;border-radius:9px;object-fit:cover;background:#232327;display:block}.cl-sug img.gi{object-fit:contain;background:none;border-radius:0}.cl-sug .fc{width:36px;height:36px;border-radius:50%}
.cl-sug .cs{grid-template-columns:64px minmax(0,1fr)}.cl-sug .cs i,.cl-sug .cs img{width:64px;height:36px;border-radius:6px;display:block;background:#232327}
.cl-sug .all{display:flex;justify-content:center;min-height:44px;margin-top:4px;border-top:1px solid #ffffff14;border-radius:0 0 10px 10px;color:#c4c4c4}.cl-sug .none{padding:14px 10px;color:#a3a3a3;font-size:14px}
.cl-gs{display:flex;flex-wrap:wrap;gap:10px}.cl-gs a{display:flex;align-items:center;gap:12px;min-height:56px;padding:8px 16px 8px 10px;border-radius:14px;box-shadow:inset 0 0 0 1px #ffffff1f;color:#efefef;text-decoration:none;max-width:100%}.cl-gs a:hover{background:#ffffff0d}
.cl-gs img,.cl-gs .np{width:36px;height:36px;border-radius:9px;object-fit:cover;flex:none;background:#232327}.cl-gs img.gi{object-fit:contain;background:none;border-radius:0}.cl-gs span{font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.cl-gs em{font-style:normal;color:#a3a3a3;font-size:13px;white-space:nowrap}
.cl-ps{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(280px,100%),1fr));gap:4px 32px}
.cl-note{margin-top:64px!important;font-size:14px;color:#a3a3a3}.cl-note a{color:#c4c4c4}
`;
// who made clips this week (in one game, or all): next to the clips people talk about
async function whoOf(env, game) {
  const people = await activeWeek(env, { game });
  return people.length ? `<div><h2>Clipping this week</h2>${people.map((p) => `<a class="cl-pp" href="/u/${esc(p.handle)}">${face(p)}<span><b${nm(p)}>${esc(p.pname || p.handle)}</b><small>@${esc(p.handle)}</small></span><em>${p.likes ? many(p.likes, "like", "likes") : many(p.n, "clip", "clips")}</em></a>`).join("")}</div>` : "";
}
// one person in a list: picture, name, @name and how many public clips
const person = (p) => `<a class="cl-pp" href="/u/${esc(p.handle)}">${face(p)}<span><b${nm(p)}>${esc(p.pname || p.handle)}</b><small>@${esc(p.handle)}</small></span><em>${p.n ? many(p.n, "clip", "clips") : ""}</em></a>`;
/// the search box's suggestions while typing: a few of each, as JSON
export async function findJson(env, q) {
  const r = await find(env, q, { people: 4, clips: 4, games: 3 });
  return {
    q: r.q,
    games: r.games.map((g) => ({ name: g.game, n: g.n, href: `/clips?game=${encodeURIComponent(g.game)}`, html: gameIcon(g, true) })),
    people: r.people.map((p) => ({ name: p.pname || p.handle, handle: p.handle, n: p.n, href: `/u/${p.handle}`, html: face(p) })),
    clips: r.clips.map((c) => ({ id: c.id, name: titleOf(c), dur: c.dur || 0, by: c.pname || c.handle, game: c.game || "", href: `/s/${c.slug || c.id}`, thumb: c.thumb ? `/s/${c.id}.jpg` : "" })),
  };
}
// the clips people are talking about, as the rows of a forum: newest comment first, with that comment
async function threads(env, game) {
  const rows = await talked(env, { game });
  if (!rows.length) return "";
  const last = await Promise.all(rows.map((r) => env.DB.prepare("SELECT c.text, p.name AS pname, p.handle FROM comments c JOIN profiles p ON p.user_id = c.user_id WHERE c.share_id = ? AND c.hidden = 0 AND c.text != '' AND NOT EXISTS (SELECT 1 FROM suspended u WHERE u.user_id = c.user_id AND (u.until IS NULL OR u.until = 0 OR u.until > ?)) ORDER BY c.at DESC LIMIT 1").bind(r.id, Math.floor(Date.now() / 1000)).first()));
  return `<div><h2>Talked about</h2><div class="cl-ts">${rows.map((r, i) => `<a class="cl-t" href="${href(r)}">${pic(r)}<span><strong>${esc(titleOf(r))}</strong><small>${[esc(r.pname || r.handle), game ? "" : esc(r.game || "")].filter(Boolean).join(" · ")}</small>${last[i] ? `<q><b>${esc(last[i].pname || last[i].handle)}:</b> ${esc(last[i].text)}</q>` : ""}</span><span><b>${short(r.said)}</b><small>${r.said === 1 ? "comment" : "comments"} · ${ago(r.last)}</small></span></a>`).join("")}</div></div>`;
}
const two = (talk, who) => (talk || who ? `<section class="cl-two${talk && who ? "" : " one"}">${talk}${who}</section>` : "");
export async function clipsPage(req, env) {
  const u = new URL(req.url), sort = ["new", "top", "following"].includes(u.searchParams.get("sort")) ? u.searchParams.get("sort") : "";
  const q = String(u.searchParams.get("q") || "").trim().slice(0, 60);
  const game = String(u.searchParams.get("game") || "").slice(0, 60), page = Math.max(1, Math.min(500, Math.round(Number(u.searchParams.get("p")) || 1)));
  const all = await games(env);
  const none = `<div class="cl-empty"><p>No public clips here yet.</p><p>Show one of yours: <a href="/links" data-show>pick one of your share links</a>. A share link stays private to the people who have it until you do.</p></div>`;
  let main = "", title = "Community", back = "";
  if (q) {
    // search: games, then people, then clips; nothing that isn't on the Community page already
    const r = await find(env, q);
    title = `Search: ${q}`;
    const got = r.games.length + r.people.length + r.clips.length;
    main = top(got ? `What we found for “${esc(q)}”` : q.length < 2 ? "Type at least two letters." : `Nothing found for “${esc(q)}”. Try a game's name, someone's @name or a word from a clip's title.`, q) + tabs(null, true) + '<div class="cl-in">'
      + (r.games.length ? `<section><h2>Games</h2><div class="cl-gs">${r.games.map((g) => `<a href="/clips?game=${encodeURIComponent(g.game)}">${gameIcon(g, true)}<span>${esc(g.game)}</span><em>${many(g.n, "clip", "clips")}</em></a>`).join("")}</div></section>` : "")
      + (r.people.length ? `<section><h2>People</h2><div class="cl-ps">${r.people.map(person).join("")}</div></section>` : "")
      + (r.clips.length ? `<section><h2>Clips</h2><div class="cl-grid">${r.clips.map((c) => clipCard(c)).join("")}</div></section>` : "") + "</div>";
  } else if (sort === "following") { title = "People you follow"; main = `${top("The newest public clips of the people you follow")}${tabs("following", true)}<div id="follow" class="cl-in"><p class="cl-sub">Loading.</p></div>`; }
  else if (!sort && !game) {
    title = "Community clips";
    const [week, fresh, size, talk, who] = await Promise.all([list(env, { sort: "week", limit: 7 }), list(env, { sort: "new", limit: 15 }), weekSize(env), threads(env, ""), whoOf(env, "")]);
    // this week's best first; in a quiet week the newest clips fill the stage, without places
    const seen = new Set(), pool = [...week, ...fresh].filter((x) => !seen.has(x.id) && seen.add(x.id)), best = pool.slice(0, 3);
    const rest = pool.slice(3).sort((a, b) => b.public_at - a.public_at).slice(0, 11);
    back = behind(best[0]);
    main = top(size && size.n > 1 ? `${many(size.n, "new clip", "new clips")} this week from ${many(size.people, "person", "people")}` : "Clips Echo players chose to show everyone") + tabs("", week.length > 0) + '<div class="cl-in">'
      + (best.length ? stage(best, week.length > 2) + tiles(all) : none)
      + (rest.length ? `<section><h2>New</h2><div class="cl-grid">${rest.map((r) => clipCard(r)).join("")}${slot()}</div></section>` : "") + two(talk, who) + "</div>";
  } else {
    title = game || (sort === "top" ? "Most watched" : "New clips");
    const rows = await list(env, { sort: sort || "top", game, page }), next = rows.length > 24;
    const q = (p, so = sort) => `/clips?${new URLSearchParams({ ...(game ? { game } : {}), ...(so ? { sort: so } : {}), ...(p > 1 ? { p } : {}) })}`;
    const grid = `${rows.length ? `<div class="cl-grid">${rows.slice(0, 24).map((r, i) => clipCard(r, game ? "game" : false, { place: game && !sort && page === 1 && rows.length > 2 && i < 3 ? i + 1 : 0 })).join("")}${next ? "" : slot()}</div>` : none}${page > 1 || next ? `<div class="cl-more">${page > 1 ? `<a class="cl-btn s" href="${esc(q(page - 1))}">Back</a>` : ""}${next ? `<a class="cl-btn s" href="${esc(q(page + 1))}">More clips</a>` : ""}</div>` : ""}`;
    if (game) {
      // a game is a board of its own: how big it is, its clips, what's being said about them and who clips it
      const g = all.find((x) => x.game === game), [size, who, talk] = await Promise.all([gameSize(env, game), whoOf(env, game), page === 1 ? threads(env, game) : ""]);
      main = board(game, g, size || {}) + gameTabs([["", "Most watched"], ["new", "New"]].map(([so, t]) => [q(1, so), t, (sort === "new") === (so === "new")])) + `<div class="cl-in">${grid}${two(talk, who)}</div>`;
    } else main = top(sort === "top" ? "The most watched clips of all time" : "The newest clips first") + tabs(sort, true) + `<div class="cl-in">${grid}</div>`;
  }
  const index = !q && !sort && !game && (await enough(env));
  const desc = "Clips Echo players made public: aces, saves and things that went wrong, by game.";
  const html = `<!doctype html>
<html lang="en" data-type="software" data-radius="round" data-ground="sage" data-buttons="arrow" data-motion><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>${esc(title)} - Echo</title><meta name="description" content="${desc}"><meta name="theme-color" content="#7c5cff">${index ? `<link rel="canonical" href="${u.origin}/clips">` : '<meta name="robots" content="noindex">'}
<meta property="og:site_name" content="Echo"><meta property="og:title" content="${esc(title)}"><meta property="og:description" content="${desc}"><meta property="og:image" content="${u.origin}/og.png"><meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="/favicon.svg?v=2" type="image/svg+xml">
${HEAD}
<style>${CSS}${CARD_CSS}${STAGE_CSS}</style><script src="/visuals.js"></script></head><body>
${HEADER}
<main id="top" class="cl">${back}<div class="wrap">${main}<p class="cl-note">Clips are made public by the people who recorded them. <a href="/guidelines">Guidelines</a></p></div></main>
${FOOTER}
<script src="/ask.js" defer></script><script src="/clips.js" defer></script><script src="/showclip.js" defer></script><script src="/namecard.js" defer></script></body></html>`;
  return new Response(req.method === "HEAD" ? null : html, { headers: { "content-type": "text/html; charset=utf-8", "cache-control": "public, max-age=60", "x-content-type-options": "nosniff",
    "content-security-policy": "default-src 'none'; script-src 'self' 'sha256-ixmgL8FRSqbaZ57vH9PG6ncXs4GVVUtMnUxtOdfhEv4='; connect-src 'self'; media-src 'self'; img-src 'self' data: blob:; font-src 'self' data:; style-src 'self' 'unsafe-inline'; manifest-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
    "referrer-policy": "strict-origin-when-cross-origin" } });
}
