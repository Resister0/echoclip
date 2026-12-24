// echoclip.link/clips, the cards of public clips, and what stands next to a clip on its own page.
import { pageGame } from "./onegame.js";
import { clipsCard, isDiscord } from "./linkpages.js";
import { CARD_CSS, ago, clipCard, esc, face, href, many, nm, pic, short, titleOf } from "./clipcard.js";
import { enough, find, gameIconOf, gameSize, games, list, talked, weekSize } from "./social.js";
import { frontClips, frontPeople } from "./frontclips.js";
import { extras, keepFor } from "./extras.js";
import { spread } from "./ranks.js";
import { FOOTER, HEAD, HEADER } from "./site-shell.js";
import { STAGE_CSS, behind, board, gameIcon, gameTabs, lit, slot, stage, tabs, tiles, top } from "./stage.js";
export { CARD_CSS, ago, clipCard, short };

// ----- next to a clip -----
export const SIDE_CSS = `${CARD_CSS}
.lay{display:grid;grid-template-columns:minmax(0,1fr) 340px;gap:40px;align-items:start}.lay.one{grid-template-columns:minmax(0,1fr)}
.side h2{font-size:17px;font-weight:500;letter-spacing:-.01em;margin:0 0 14px}.side section+section{margin-top:28px}
/* when a clip ends (upnext.js): its last frame a little darker, Replay in the middle, the next clip in the corner */
.upn{position:absolute;inset:0;z-index:5;cursor:pointer;background:#0a0a0a73;display:grid;place-items:center}
/* the player's own middle button stays away meanwhile: both showed, one over the other (21 Dec 2026); Replay looks like it */.player:has(.upn) .epbig{opacity:0!important;pointer-events:none!important}.upn__re{width:64px;height:64px;border-radius:50%;border:0;background:#1a1a1f8c;-webkit-backdrop-filter:blur(6px);backdrop-filter:blur(6px);color:#fff;display:grid;place-items:center;cursor:pointer;transition:background-color .15s ease,transform .15s}.upn__re:hover{background:#1a1a1fb3;transform:scale(1.05)}.upn__re svg{width:28px;height:28px;fill:none;stroke:currentColor;stroke-width:2;stroke-linecap:round;stroke-linejoin:round}
/* clear of the seek bar and the buttons under it */.upn__c{position:absolute;right:16px;bottom:108px;display:flex;align-items:flex-start;gap:6px}
.upn__n,.upn__n:hover{position:relative;display:flex;gap:12px;align-items:center;width:330px;padding:8px 12px 8px 8px;border-radius:14px;background:#141414e6;border:1px solid #ffffff1a;color:#fff;text-decoration:none!important;overflow:hidden}
.upn__n:hover{border-color:#ffffff33}.upn__n img{width:112px;aspect-ratio:16/9;object-fit:cover;border-radius:10px;flex:none}
.upn__w{display:flex;flex-direction:column;min-width:0}.upn__w em{font:600 11px/1.4 "JetBrains Mono",ui-monospace,monospace;letter-spacing:.14em;color:#a3a3a3;font-style:normal}
.upn__w strong{font-weight:500;font-size:15px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.upn__w small{color:#a3a3a3;font-size:12.5px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.upn__bar{position:absolute;left:0;bottom:0;height:3px;width:100%;background:var(--p-accent,#7c5cff);transform-origin:left;animation:upnfill linear forwards}
.held .upn__bar{display:none}@keyframes upnfill{from{transform:scaleX(0)}to{transform:scaleX(1)}}
.upn__x{width:28px;height:28px;border-radius:50%;border:0;background:#141414e6;color:#d4d4d4;display:grid;place-items:center;cursor:pointer}.upn__x:hover{color:#fff;background:#262626}.upn__x svg{width:14px;height:14px;fill:none;stroke:currentColor;stroke-width:2.2;stroke-linecap:round}/* after the x the card glides to where the x was (22 Dec 2026: it jumped there) */.upn__x{overflow:hidden;transition:width .22s ease-in-out,margin-left .22s ease-in-out,opacity .15s ease-out,visibility .22s}.held .upn__x{width:0;padding:0;margin-left:-6px;opacity:0;visibility:hidden}@media(prefers-reduced-motion:reduce){.upn__x{transition:none}}
@media(max-width:640px){.upn__c{right:8px;bottom:52px}.upn__n{width:230px}.upn__n img{width:72px}}
.mth{position:relative;display:block}.gc{position:absolute;left:6px;bottom:6px;display:flex;align-items:center;gap:5px;max-width:calc(100% - 60px);padding:2px 7px 2px 5px;border-radius:6px;background:#000000b3;font-weight:500;font-size:11px;line-height:1.5;font-style:normal;color:#fff;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.gc img{width:14px;height:14px;border-radius:3px;flex:none}
.mini{display:grid;grid-template-columns:148px minmax(0,1fr);gap:12px;margin-bottom:14px}.mini .th{border-radius:10px}.mini strong{display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;font-weight:500;font-size:15px;line-height:1.35;overflow-wrap:anywhere}.mini small{display:block;color:#a3a3a3;font-size:12.5px;margin-top:2px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
/* the clip's own picture, blurred, behind the top of its page - as the Community page does with its first clip (21 Dec 2026) */
/* the full width of the window, like the Community page's; the page itself never scrolls sideways for it */
html:has(.xp-bk){overflow-x:clip}main.xp{position:relative;isolation:isolate}.xp-bk{position:absolute;z-index:-1;left:50%;width:100vw;transform:translateX(-50%);top:0;height:900px;overflow:hidden;pointer-events:none}
.xp-bk img{width:100%;height:100%;object-fit:cover;filter:blur(26px) brightness(.55) saturate(1.15);transform:scale(1.12)}.xp-bk::after{content:"";position:absolute;inset:0;background:linear-gradient(#0a0a0a66,#0a0a0a)}
.side .promo{margin-top:28px;display:block}.signed-in .side .promo{display:none}.side .promo .logo{display:none}.side .promo .btn{margin:16px 0 0;width:100%;justify-content:center}.side .promo .pts{display:none}
@media(max-width:1023px){.lay{grid-template-columns:minmax(0,1fr)}.side .minis{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(300px,100%),1fr));gap:0 20px}}`;
// the game on the picture, with its icon when there is one (21 Dec 2026)
const chip = (s, icons) => (s.game ? `<i class="gc">${icons[s.game] ? `<img src="/g/${esc(icons[s.game])}.png" alt="">` : ""}${esc(s.game)}</i>` : "");
const mini = (s, icons = {}) => `<a class="mini" href="${href(s)}"><span class="mth">${pic(s)}${chip(s, icons)}</span><span><strong data-raw>${esc(titleOf(s))}</strong><small data-raw${nm(s)}>${esc(s.pname || s.handle)}</small><small>${esc(many(s.views || 0, "view", "views"))} · ${ago(s.public_at)}</small></span></a>`;
/// more public clips of the same person and the same game, and when the game has few, the Community's popular ones
/// (21 Dec 2026: a signed-in visitor no longer sees the Get Echo card, and the side stood nearly empty); "" = none at all
export async function clipSides(env, row) {
  const mine = (await list(env, { user: row.user_id, not: row.id, limit: 3 })).slice(0, 3);
  const game = row.game ? (await list(env, { game: row.game, not: row.id, sort: "top", limit: 7 })).filter((s) => !mine.some((m) => m.id === s.id)).slice(0, 4) : [];
  const seen = new Set([row.id, ...mine.map((s) => s.id), ...game.map((s) => s.id)]);
  const pop = game.length < 4 ? (await list(env, { not: row.id, sort: "top", limit: 10 })).filter((s) => !seen.has(s.id)).slice(0, 4 - game.length) : [];
  const names = [...new Set([...mine, ...game, ...pop].map((s) => s.game).filter(Boolean))].slice(0, 6);
  const icons = Object.fromEntries(await Promise.all(names.map(async (g) => [g, await gameIconOf(env, g)])));
  return [{ k: "mine", rows: mine, icons }, { k: "game", rows: game, icons }, { k: "pop", rows: pop, icons }];
}
export async function clipSide(env, row, prof) {
  const title = { mine: `More from ${prof ? prof.name || prof.handle : ""}`, game: `More ${row.game}`, pop: "Popular on Echo" };
  return (await clipSides(env, row)).filter((x) => x.rows.length && (prof || x.k !== "mine"))
    .map((x) => `<section><h2>${esc(title[x.k])}</h2><div class="minis">${x.rows.map((s) => mini(s, x.icons)).join("")}</div></section>`).join("");
}

// ----- /clips -----
const CSS = `
.cl-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(280px,100%),1fr));gap:32px 20px}.cl-in>.cl-grid:first-child,.cl-in>.cl-empty:first-child{margin-top:28px}
.cl-btn{transition:background-color .15s ease,color .15s ease,border-color .15s ease;display:inline-flex;align-items:center;justify-content:center;min-height:44px;padding:0 22px;border-radius:999px;font-weight:500;background:var(--p-action,#6a4cf5);color:#fff;text-decoration:none;border:0}.cl-btn.s{background:none;color:#efefef;box-shadow:inset 0 0 0 1px #ffffff2b}.cl-btn.s:hover{background:#ffffff12}
#follow{margin-top:28px}.cl-more{display:flex;gap:12px;justify-content:center;margin-top:48px}
.cl-empty{margin-top:28px;padding:40px 32px;border-radius:20px;border:1px dashed #ffffff2b;color:#c4c4c4;max-width:720px}.cl-empty p+p{margin-top:16px}.cl-empty a:not(.cl-btn){color:#efefef;text-decoration:underline;text-underline-offset:3px}
.cl-pp{display:grid;grid-template-columns:40px minmax(0,1fr) auto;gap:12px;align-items:center;padding:10px 0;color:inherit;text-decoration:none}.cl-pp b{font-weight:500;display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.cl-pp small{color:#a3a3a3;font-size:12.5px}.cl-pp em{font-style:normal;color:#a3a3a3;font-size:12.5px;font-variant-numeric:tabular-nums}
.cl-ts{display:grid;border-radius:14px;box-shadow:0 0 0 1px #ffffff1f;overflow:hidden}
.cl-t{display:grid;grid-template-columns:128px minmax(0,1fr) auto;gap:16px;align-items:center;padding:12px 16px 12px 12px;color:inherit;text-decoration:none}.cl-t+.cl-t{border-top:1px solid #ffffff14}.cl-t:hover{background:#ffffff08}
.cl-t .th{border-radius:10px}.cl-t strong{display:block;font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.cl-t small{display:block;color:#a3a3a3;font-size:14px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.cl-t q{quotes:none;display:block;margin-top:4px;color:#c4c4c4;font-size:14px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.cl-t q b{font-weight:500;color:#efefef}
.cl-t>span:last-child{text-align:right;min-width:88px}.cl-t>span:last-child b{display:block;font-size:20px;font-weight:500;font-variant-numeric:tabular-nums}.cl-t>span:last-child small{font-size:12.5px}
@media(max-width:640px){.cl-t{grid-template-columns:96px minmax(0,1fr);gap:2px 12px;padding:10px;align-items:start}.cl-t>.th{grid-row:span 2}.cl-t>span:last-child{grid-column:2;text-align:left;display:flex;gap:6px;align-items:baseline}.cl-t>span:last-child b{font-size:14px}.cl-t q{display:none}}
.cl-find{position:relative;width:300px;margin:0}.cl-find label{display:flex;align-items:center;gap:12px;min-height:44px;padding:0 16px;border-radius:14px;background:#151515e6;box-shadow:inset 0 0 0 1px #ffffff1f;color:#a3a3a3;cursor:text}
.cl-find label:hover{box-shadow:inset 0 0 0 1px #ffffff3d}.cl-find label:focus-within{box-shadow:inset 0 0 0 1px var(--p-accent,#7c5cff),0 0 0 3px rgba(var(--accent-rgb,124,92,255),.20);color:#efefef}
.cl-find svg{width:20px;height:20px;flex:none;fill:none;stroke:currentColor;stroke-width:1.7;stroke-linecap:round;stroke-linejoin:round}
.cl-find input{flex:1;min-width:0;height:42px;border:0;background:none;color:#efefef;font:inherit;font-size:15px;outline:none}.cl-find input::placeholder{color:#8a8a8a}.cl-find input::-webkit-search-cancel-button{filter:invert(1) opacity(.5)}
.cl-sug{position:absolute;z-index:30;right:0;width:max(100%,min(420px,calc(100vw - 32px)));top:calc(100% + 8px);padding:8px;border-radius:14px;background:#151515;box-shadow:0 0 0 1px #ffffff1f,0 18px 48px #000a;max-height:min(70vh,560px);overflow:auto}
.cl-sug p{margin:8px 10px 4px!important;font-size:12.5px;color:#a3a3a3}.cl-sug p:first-child{margin-top:4px!important}
.cl-sug a{display:grid;grid-template-columns:36px minmax(0,1fr) auto;gap:12px;align-items:center;min-height:48px;padding:6px 10px;border-radius:10px;color:#efefef;text-decoration:none}
.cl-sug a.on,.cl-sug a:hover{background:#ffffff0f}.cl-sug b{font-weight:500;display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.cl-sug small{display:block;color:#a3a3a3;font-size:12.5px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.cl-sug em{font-style:normal;color:#a3a3a3;font-size:12.5px}
.cl-sug img,.cl-sug .np{width:36px;height:36px;border-radius:10px;object-fit:cover;background:#232327;display:block}.cl-sug img.gi{object-fit:contain;background:none;border-radius:0}.cl-sug .fc{width:36px;height:36px;border-radius:50%}
.cl-sug .cs{grid-template-columns:64px minmax(0,1fr)}.cl-sug .cs i,.cl-sug .cs img{width:64px;height:36px;border-radius:6px;display:block;background:#232327}
.cl-sug .all{display:flex;justify-content:center;min-height:44px;margin-top:4px;border-top:1px solid #ffffff14;border-radius:0 0 10px 10px;color:#c4c4c4}.cl-sug .none{padding:14px 10px;color:#a3a3a3;font-size:14px}
.cl-gs{display:flex;flex-wrap:wrap;gap:10px}.cl-gs a{display:flex;align-items:center;gap:12px;min-height:56px;padding:8px 16px 8px 10px;border-radius:14px;box-shadow:inset 0 0 0 1px #ffffff1f;color:#efefef;text-decoration:none;max-width:100%}.cl-gs a:hover{background:#ffffff0d}
.cl-gs img,.cl-gs .np{width:36px;height:36px;border-radius:10px;object-fit:cover;flex:none;background:#232327}.cl-gs img.gi{object-fit:contain;background:none;border-radius:0}.cl-gs span{font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.cl-gs em{font-style:normal;color:#a3a3a3;font-size:12.5px;white-space:nowrap}
.cl-ps{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(280px,100%),1fr));gap:4px 32px}
.cl-note{margin-top:64px!important;font-size:14px;color:#a3a3a3}.cl-note a{color:#c4c4c4}
`;
// who made clips this week, or lately in a quiet one (in one game, or all): next to the clips people talk about
async function whoOf(env, game) {
  const { week, people } = await frontPeople(env, game);
  return people.length ? `<div data-nocard><h2>${week ? "Clipping this week" : "Clipping lately"}</h2>${people.map((p) => `<a class="cl-pp" href="/u/${esc(p.handle)}">${face(p)}<span><b data-raw${nm(p)}>${esc(p.pname || p.handle)}</b><small>@${esc(p.handle)}</small></span><em>${p.likes ? many(p.likes, "like", "likes") : many(p.n, "clip", "clips")}</em></a>`).join("")}</div>` : "";
}
// one person in a list: picture, name, @name and how many public clips
const person = (p) => `<a class="cl-pp" href="/u/${esc(p.handle)}">${face(p)}<span><b data-raw${nm(p)}>${esc(p.pname || p.handle)}</b><small>@${esc(p.handle)}</small></span><em>${p.n ? many(p.n, "clip", "clips") : ""}</em></a>`;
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
  return `<div><h2>Talked about</h2><div class="cl-ts">${rows.map((r, i) => `<a class="cl-t" href="${href(r)}">${pic(r)}<span><strong data-raw>${esc(titleOf(r))}</strong><small data-raw>${[esc(r.pname || r.handle), game ? "" : esc(r.game || "")].filter(Boolean).join(" · ")}</small>${last[i] ? `<q data-raw><b>${esc(last[i].pname || last[i].handle)}:</b> ${esc(last[i].text)}</q>` : ""}</span><span><b>${short(r.said)}</b><small>${r.said === 1 ? "comment" : "comments"} · ${ago(r.last)}</small></span></a>`).join("")}</div></div>`;
}
const two = (talk, who) => (talk || who ? `<section class="cl-two${talk && who ? "" : " one"}">${talk}${who}</section>` : "");
export async function clipsPage(req, env) {
  const u = new URL(req.url), sort = ["new", "top", "following"].includes(u.searchParams.get("sort")) ? u.searchParams.get("sort") : "";
  const q = String(u.searchParams.get("q") || "").trim().slice(0, 60);
  const game = await pageGame(env, String(u.searchParams.get("game") || "").slice(0, 60)), page = Math.max(1, Math.min(500, Math.round(Number(u.searchParams.get("p")) || 1)));
  // the clips themselves have to be read, the page comes without the rest when it can't be
  const extra = extras("/clips"), all = await extra("games", () => games(env), []);
  const none = `<div class="cl-empty"><p>No public clips here yet.</p><p>A share link stays private to the people who have it until you post it here.</p><p><a href="/links" data-show>Post a clip</a></p></div>`;
  let main = "", title = "Community", back = "", shown = [];   // shown = the clips whose pictures go on Discord's card
  if (q) {
    // search: games, then people, then clips; nothing that isn't on the Community page already
    const r = await find(env, q);
    title = `Search: ${q}`;
    const got = r.games.length + r.people.length + r.clips.length;
    main = top(got ? `What we found for “${esc(q)}”` : q.length < 2 ? "Type at least two letters." : `Nothing found for “${esc(q)}”. Try a game's name, someone's @name or a word from a clip's title.`, q) + tabs(null) + '<div class="cl-in">'
      + (r.games.length ? `<section><h2>Games</h2><div class="cl-gs">${r.games.map((g) => `<a href="/clips?game=${encodeURIComponent(g.game)}">${gameIcon(g, true)}<span data-raw>${esc(g.game)}</span><em>${many(g.n, "clip", "clips")}</em></a>`).join("")}</div></section>` : "")
      + (r.people.length ? `<section data-nocard><h2>People</h2><div class="cl-ps">${r.people.map(person).join("")}</div></section>` : "")
      + (r.clips.length ? `<section><h2>Clips</h2><div class="cl-grid">${r.clips.map((c) => clipCard(c)).join("")}</div></section>` : "") + "</div>";
  } else if (sort === "following") { title = "People you follow"; main = `${top("The newest public clips of the people you follow")}${tabs("following")}<div id="follow" class="cl-in"><p class="cl-sub">Loading…</p></div>`; }
  else if (!sort && !game) {
    title = "Community clips";
    const [clips, size, talk, who] = await Promise.all([frontClips(env, { fresh: 15, rest: 11 }), extra("the week's numbers", () => weekSize(env), null), extra("talked about", () => threads(env, ""), ""), extra("who clips", () => whoOf(env, ""), "")]);
    const { best, rest } = clips;
    back = behind(best[0]); shown = [...best, ...rest];
    main = top(size && size.n > 1 ? `${many(size.n, "new clip", "new clips")} this week from ${many(size.people, "person", "people")}` : "Clips Echo players chose to show everyone") + tabs("") + '<div class="cl-in">'
      + (best.length ? stage(best, clips.ranked, clips.span) + tiles(all) : none)
      + (rest.length ? `<section><h2>New</h2><div class="cl-grid">${rest.map((r) => clipCard(r)).join("")}${slot()}</div></section>` : "") + two(talk, who) + "</div>";
  } else {
    title = game || (sort === "top" ? "Most watched" : "New clips");
    const month = sort === "top" && !game && u.searchParams.get("t") !== "all";
    const got = await list(env, { sort: month ? "month" : sort || "top", game, page }), next = got.length > 24, rows = sort === "new" && !game ? spread(got.slice(0, 24)) : got;
    shown = rows;
    const q = (p, so = sort) => `/clips?${new URLSearchParams({ ...(game ? { game } : {}), ...(so ? { sort: so } : {}), ...(so === "top" && !month ? { t: "all" } : {}), ...(p > 1 ? { p } : {}) })}`;
    const grid = `${rows.length ? `<div class="cl-grid">${rows.slice(0, 24).map((r, i) => clipCard(r, game ? "game" : false, { place: game && !sort && page === 1 && rows.length > 2 && i < 3 ? i + 1 : 0 })).join("")}${next ? "" : slot()}</div>` : none}${page > 1 || next ? `<div class="cl-more">${page > 1 ? `<a class="cl-btn s" href="${esc(q(page - 1))}">Back</a>` : ""}${next ? `<a class="cl-btn s" href="${esc(q(page + 1))}">More clips</a>` : ""}</div>` : ""}`;
    if (game) {
      // a game is a board of its own: how big it is, its clips, what's being said about them and who clips it
      const g = all.find((x) => x.game === game), [size, who, talk] = await Promise.all([extra("the game's numbers", () => gameSize(env, game), null), extra("who clips", () => whoOf(env, game), ""), page === 1 ? extra("talked about", () => threads(env, game), "") : ""]);
      back = lit;
      main = board(game, g, size || {}) + gameTabs([["", "Most watched"], ["new", "New"]].map(([so, t]) => [q(1, so), t, (sort === "new") === (so === "new")])) + `<div class="cl-in">${grid}${two(talk, who)}${who || next ? "" : tiles(all.filter((x) => x.game !== game).slice(0, 4), "Other games")}</div>`;
    } else main = top(sort === "top" ? (month ? "The most watched clips of the last 30 days" : "The most watched clips of all time") : "The newest clips first") + tabs(sort)
      + (sort === "top" ? gameTabs([["/clips?sort=top", "This month", month], ["/clips?sort=top&t=all", "All time", !month]]) : "") + `<div class="cl-in">${grid}</div>`;
  }
  // not known = as if there were enough: one failed count must not tell the search engines to drop the page
  const index = !q && !sort && !game && (await extra("the count for search engines", () => enough(env), true));
  const desc = "Clips Echo players made public: aces, saves and things that went wrong, by game.";
  const card = isDiscord(req) ? await clipsCard(env, u.origin, { title: game ? `${game} clips` : title, line: game ? `The clips of ${game} that Echo players made public` : desc, rows: shown, path: u.pathname + (game ? `?game=${encodeURIComponent(game)}` : sort ? `?sort=${sort}` : "") }) : "";
  const html = `<!doctype html>
<html lang="en" data-type="software" data-radius="round" data-ground="sage" data-buttons="arrow" data-motion><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>${esc(title)} - Echo</title><meta name="description" content="${desc}"><meta name="theme-color" content="#7c5cff">${index ? `<link rel="canonical" href="${u.origin}/clips">` : '<meta name="robots" content="noindex">'}
<meta property="og:site_name" content="Echo"><meta property="og:title" content="${esc(title)}"><meta property="og:description" content="${desc}"><meta property="og:image" content="${u.origin}/og-card.jpg?v=3"><meta name="twitter:card" content="summary_large_image">${card}
<link rel="icon" href="/favicon.svg?v=2" type="image/svg+xml">
${HEAD}
<script src="/say.js"></script>
<link rel="stylesheet" href="/medal.css"><style>${CSS}${CARD_CSS}${STAGE_CSS}</style></head><body>
${HEADER}
<main id="top" class="cl">${back}<div class="wrap">${main}<p class="cl-note">Clips are made public by the people who recorded them. <a href="/guidelines">Guidelines</a></p></div></main>
${FOOTER}
<script src="/ask.js" defer></script><script src="/clips.js" defer></script><script src="/sheets.js" type="module"></script><script src="/postclip.js" defer></script><script src="/showclip.js" defer></script><script src="/namecard.js" defer></script></body></html>`;
  return new Response(req.method === "HEAD" ? null : html, { headers: { "content-type": "text/html; charset=utf-8", "cache-control": keepFor(extra, "public, max-age=60"), "x-content-type-options": "nosniff",
    "content-security-policy": "default-src 'none'; script-src 'self' 'sha256-ixmgL8FRSqbaZ57vH9PG6ncXs4GVVUtMnUxtOdfhEv4='; connect-src 'self'; media-src 'self'; img-src 'self' data: blob:; font-src 'self' data:; style-src 'self' 'unsafe-inline'; manifest-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
    "referrer-policy": "strict-origin-when-cross-origin" } });
}
