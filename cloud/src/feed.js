// echoclip.link/clips, the cards of public clips, and what stands next to a clip on its own page.
import { nameLook } from "./theme.js";
import { activeWeek, enough, find, gameSize, games, list, talked, talkNow } from "./social.js";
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
// the name in its owner's colour or gradient, like on their profile page (theme.js; colours only, so no Premium check here)
const nm = (p) => { const st = nameLook(p, false).name; return st ? ` style="${st}"` : ""; };
export const face = (p) => (p.avatar ? `<img class="fc" src="/u/${p.handle}/avatar.jpg?v=${p.avatar}" alt="" loading="lazy">` : `<i class="fc" style="background:${color(p.color)}">${esc((p.pname || p.name || p.handle)[0].toUpperCase())}</i>`);
export const titleOf = (s) => (s.title || s.key.split("/").pop().replace(/\.mp4$/i, "")).trim() || "Clip";
const href = (s) => `/s/${esc(s.slug || s.id)}`;
const pic = (s) => `<span class="th">${s.thumb ? `<img src="/s/${s.id}.jpg" alt="" loading="lazy">` : ""}${s.dur ? `<b>${len(s.dur)}</b>` : ""}</span>`;
const counts = (s) => [many(s.views || 0, "view", "views"), s.likes ? many(s.likes, "like", "likes") : "", s.comments ? many(s.comments, "comment", "comments") : ""].filter(Boolean).join(" · ");
const facts = (s) => [s.game, many(s.views || 0, "view", "views"), s.likes ? many(s.likes, "like", "likes") : ""].filter(Boolean).map(esc).join(" · ");
/// a clip as a card: picture, name, who made it. own = on that person's page, where everything is theirs;
/// "game" = on a game's board, where every clip is that game
export const clipCard = (s, own) => `<article class="cc"><a class="cc__p" href="${href(s)}" tabindex="-1" aria-hidden="true">${pic(s)}</a><div class="cc__t">${own === true ? "" : `<a href="/u/${s.handle}" tabindex="-1" aria-hidden="true">${face(s)}</a>`}<div><a class="cc__n" href="${href(s)}">${esc(titleOf(s))}</a><p>${[own === true ? "" : `<a class="cc__by" href="/u/${s.handle}"${nm(s)}>${esc(s.pname || s.handle)}</a>`, own === "game" ? "" : esc(s.game || "")].filter(Boolean).join(" · ")}</p><p>${counts(s)}</p></div></div></article>`;

export const CARD_CSS = `
.th{position:relative;display:block;overflow:hidden;border-radius:14px;box-shadow:0 0 0 1px #ffffff1f;aspect-ratio:16/9;background:linear-gradient(135deg,#7c5cff33,#1e1e23)}
.th img{width:100%;height:100%;object-fit:cover;display:block;transition:transform .5s cubic-bezier(.2,.8,.2,1)}.th b{position:absolute;right:8px;bottom:8px;font-size:12.5px;font-weight:500;background:#000c;padding:1px 7px;border-radius:6px;color:#fff}
.cc:hover .th img,.mini:hover .th img,.spot:hover .th img{transform:scale(1.03)}.cc:hover .th,.mini:hover .th{box-shadow:0 0 0 1px #7c5cff}
.cc,.cc>a{min-width:0}.cc__p{display:block}.cc__t{display:flex;gap:12px;margin-top:12px;min-width:0}.cc__t>div{min-width:0}
.cc a,.mini{text-decoration:none;color:inherit}.cc__n{display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;font-weight:500;line-height:1.35;overflow-wrap:anywhere}
.cc p{color:#a3a3a3;font-size:14px;line-height:1.45;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.cc .cc__by:hover,.cc__n:hover{text-decoration:underline;text-underline-offset:3px}.cc .cc__by:hover{color:#efefef}
.cc__t>a .fc,.cl-c>a .fc,.cl-pp .fc,.spot .fc{transition:box-shadow .15s}.cc__t>a:hover .fc,.cl-c>a:hover .fc,.cl-pp:hover .fc{box-shadow:0 0 0 2px #0a0a0a,0 0 0 4px #7c5cff}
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
.cl-nav p{margin:20px 0 8px;padding:24px 12px 0;border-top:1px solid #ffffff14;font-size:14px;color:#a3a3a3}.cl-nav em{margin-left:auto;font-style:normal;font-size:13px;color:#a3a3a3}.cl-nav span{min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.cl-nav svg{width:20px;height:20px;flex:none;fill:none;stroke:currentColor;stroke-width:1.7;stroke-linecap:round;stroke-linejoin:round}.cl-nav img,.cl-nav .np{width:24px;height:24px;border-radius:7px;object-fit:cover;flex:none;background:#232327}.cl-nav img.gi,.cl-board img.gi{object-fit:contain;background:none;border-radius:0}
.cl h1{margin:0;font-weight:500;font-size:clamp(30px,1.4vw + 20px,42px);line-height:1.08;letter-spacing:-.035em}.cl h2{font-weight:500;font-size:24px;letter-spacing:-.02em;margin:48px 0 20px}.cl p{margin:0}
.cl-sub{color:#c4c4c4;margin-top:8px}.cl-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(280px,100%),1fr));gap:32px 20px}.cl h1+.cl-grid,.cl-sub+.cl-grid{margin-top:28px}
.spot{display:grid;grid-template-columns:1.7fr 1fr;overflow:hidden;border-radius:20px;background:radial-gradient(420px 300px at 100% 0,rgba(var(--accent-rgb,124,92,255),.15),transparent),#151515;box-shadow:0 0 0 1px #ffffff1f;color:inherit;text-decoration:none;margin-top:28px}.spot:hover{box-shadow:0 0 0 1px var(--p-accent,#7c5cff)}
.spot .th{border-radius:0;box-shadow:none;min-height:340px;height:100%;aspect-ratio:auto}.spot>div{display:flex;flex-direction:column;justify-content:center;align-items:flex-start;gap:14px;padding:32px;min-width:0}.spot strong{font-weight:500;font-size:30px;line-height:1.12;letter-spacing:-.03em;overflow-wrap:anywhere}.spot small{color:#a3a3a3;font-size:15px}.spot .by{display:flex;gap:12px;align-items:center}
.cl-btn{display:inline-flex;align-items:center;justify-content:center;min-height:44px;padding:0 22px;border-radius:999px;font-weight:500;background:var(--p-accent,#6a4cf5);color:#fff;text-decoration:none;border:0}.cl-btn.s{background:none;color:#efefef;box-shadow:inset 0 0 0 1px #ffffff2b}.cl-btn.s:hover{background:#ffffff12}
#follow{margin-top:28px}.cl-more{display:flex;gap:12px;justify-content:center;margin-top:48px}
.cl-empty{margin-top:28px;padding:40px 32px;border-radius:20px;border:1px dashed #ffffff2b;color:#c4c4c4;max-width:720px}.cl-empty p+p{margin-top:16px}.cl-empty a:not(.cl-btn){color:#efefef;text-decoration:underline;text-underline-offset:3px}
.cl-home{display:grid;grid-template-columns:minmax(0,1fr);gap:0 40px;align-items:start}
@media(min-width:1280px){.cl-home{grid-template-columns:minmax(0,1fr) 300px}.cl-home>.cl-talk{grid-column:2;grid-row:1 / span 9;position:sticky;top:calc(var(--nav,72px) + 24px)}}
.cl-talk h2{font-size:18px!important;margin:0 0 4px!important}.cl-talk section+section{margin-top:36px}
.cl-c{display:grid;grid-template-columns:28px minmax(0,1fr);gap:4px 10px;padding:14px 0;border-bottom:1px solid #ffffff14;font-size:14px;line-height:1.45;color:#a3a3a3}.cl-c:last-child{border-bottom:0}
.cl-c>a:first-child{grid-row:span 3}.cl-c .fc{width:28px;height:28px;font-size:12px}.cl-c a{color:#efefef;text-decoration:none;font-weight:500}.cl-c a:hover{text-decoration:underline;text-underline-offset:3px}
.cl-c q{quotes:none;color:#d6d6d6;display:-webkit-box;-webkit-line-clamp:3;-webkit-box-orient:vertical;overflow:hidden;overflow-wrap:anywhere}.cl-c small{font-size:13px}
.cl-c .on{display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.cl-c .on a{font-weight:400;color:#c4c4c4}
.cl-pp{display:grid;grid-template-columns:36px minmax(0,1fr) auto;gap:12px;align-items:center;padding:10px 0;color:inherit;text-decoration:none}.cl-pp b{font-weight:500;display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.cl-pp small{color:#a3a3a3;font-size:13px}.cl-pp:hover b{text-decoration:underline;text-underline-offset:3px}.cl-pp em{font-style:normal;color:#a3a3a3;font-size:13px;font-variant-numeric:tabular-nums}
@media(max-width:1279px){.cl-talk{order:3;margin-top:48px;display:grid;grid-template-columns:repeat(auto-fit,minmax(min(320px,100%),1fr));gap:36px 40px}.cl-talk section+section{margin-top:0}}
.cl-ts{display:grid;border-radius:16px;box-shadow:0 0 0 1px #ffffff1f;overflow:hidden}
.cl-t{display:grid;grid-template-columns:128px minmax(0,1fr) auto;gap:16px;align-items:center;padding:12px 16px 12px 12px;color:inherit;text-decoration:none}.cl-t+.cl-t{border-top:1px solid #ffffff14}.cl-t:hover{background:#ffffff08}
.cl-t .th{border-radius:8px}.cl-t strong{display:block;font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.cl-t:hover strong{text-decoration:underline;text-underline-offset:3px}.cl-t small{display:block;color:#a3a3a3;font-size:14px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.cl-t q{quotes:none;display:block;margin-top:4px;color:#c4c4c4;font-size:14px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.cl-t q b{font-weight:500;color:#efefef}
.cl-t>span:last-child{text-align:right;min-width:88px}.cl-t>span:last-child b{display:block;font-size:20px;font-weight:500;font-variant-numeric:tabular-nums}.cl-t>span:last-child small{font-size:13px}
@media(max-width:640px){.cl-t{grid-template-columns:96px minmax(0,1fr);gap:2px 12px;padding:10px;align-items:start}.cl-t>.th{grid-row:span 2}.cl-t>span:last-child{grid-column:2;text-align:left;display:flex;gap:6px;align-items:baseline}.cl-t>span:last-child b{font-size:14px}.cl-t q{display:none}}
.cl-board{display:flex;align-items:center;gap:16px}.cl-board img,.cl-board .np{width:56px;height:56px;border-radius:14px;object-fit:cover;flex:none;background:#232327}.cl-board .cl-sub{margin-top:4px}
.cl-tabs{display:flex;gap:8px;margin-top:24px}.cl-tabs a{display:inline-flex;align-items:center;min-height:40px;padding:0 16px;border-radius:10px;color:#c4c4c4;text-decoration:none;box-shadow:inset 0 0 0 1px #ffffff1f}.cl-tabs a:hover{color:#efefef;background:#ffffff0d}.cl-tabs a.on{color:#efefef;background:#151515;box-shadow:inset 0 0 0 1px #ffffff3d}.cl-tabs+.cl-grid,.cl-tabs+.cl-empty{margin-top:28px}.cl .cl-tabs+h2{margin-top:36px}
.cl-find{position:relative;max-width:640px;margin:0 0 36px}.cl-find label{display:flex;align-items:center;gap:12px;min-height:48px;padding:0 16px;border-radius:14px;background:#151515;box-shadow:inset 0 0 0 1px #ffffff1f;color:#a3a3a3;cursor:text}
.cl-find label:hover{box-shadow:inset 0 0 0 1px #ffffff3d}.cl-find label:focus-within{box-shadow:inset 0 0 0 1px var(--p-accent,#7c5cff),0 0 0 3px #7c5cff33;color:#efefef}
.cl-find svg{width:20px;height:20px;flex:none;fill:none;stroke:currentColor;stroke-width:1.7;stroke-linecap:round;stroke-linejoin:round}
.cl-find input{flex:1;min-width:0;height:46px;border:0;background:none;color:#efefef;font:inherit;font-size:15px;outline:none}.cl-find input::placeholder{color:#8a8a8a}.cl-find input::-webkit-search-cancel-button{filter:invert(1) opacity(.5)}
.cl-sug{position:absolute;z-index:30;left:0;right:0;top:calc(100% + 8px);padding:8px;border-radius:14px;background:#151515;box-shadow:0 0 0 1px #ffffff1f,0 18px 48px #000a;max-height:min(70vh,560px);overflow:auto}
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
@media(max-width:1023px){.cl-find{max-width:none;margin-bottom:28px}.cl{grid-template-columns:minmax(0,1fr);gap:24px;padding-top:calc(var(--nav,72px) + 24px)}.cl-nav{position:static;display:flex;gap:8px;overflow-x:auto;margin:0 calc(var(--gut,24px)*-1);padding:2px var(--gut,24px) 8px;scrollbar-width:none}.cl-nav a{flex:none;box-shadow:inset 0 0 0 1px #ffffff1f;border-radius:99px;padding:0 16px}.cl-nav p,.cl-nav em{display:none}}
@media(max-width:800px){.spot{grid-template-columns:minmax(0,1fr)}.spot .th{min-height:0;aspect-ratio:16/9}.spot>div{padding:24px}.spot strong{font-size:24px}}`;
const I = { home: "M12 3.5l2.6 5.3 5.9.9-4.2 4.1 1 5.8L12 16.8l-5.3 2.8 1-5.8L3.5 9.7l5.9-.9z", new: "M12 7.5v5l3 2 M12 3.5a8.5 8.5 0 1 1 0 17 8.5 8.5 0 0 1 0-17z",
  top: "M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z M12 9.2a2.8 2.8 0 1 1 0 5.6 2.8 2.8 0 0 1 0-5.6z", follow: "M9.5 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7z M3 19.5c.8-3.2 3.4-5 6.5-5s5.7 1.8 6.5 5 M18 8v6 M15 11h6",
  find: "M10.5 3.5a7 7 0 1 1 0 14 7 7 0 0 1 0-14z M15.5 15.5l5 5" };
// the game's own icon; a clip's picture (cut square) until somebody's Echo has sent the icon
const gameIcon = (g, lazy) => (g && g.icon ? `<img class="gi" src="/g/${g.icon}.png" alt=""${lazy ? ' loading="lazy"' : ""}>` : g && g.pic ? `<img src="/s/${g.pic}.jpg" alt=""${lazy ? ' loading="lazy"' : ""}>` : '<i class="np"></i>');
const svg = (k) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${I[k]}"/></svg>`;
// what people say and who is clipping (all games, or one): the side column on wide screens, under the clips on smaller ones
async function sideOf(env, game) {
  const [said, people] = await Promise.all([talkNow(env, { game }), activeWeek(env, { game })]);
  const talk = said.length ? `<section><h2>Latest comments</h2>${said.map((c) => `<div class="cl-c"><a href="/u/${esc(c.handle)}" tabindex="-1" aria-hidden="true">${face(c)}</a><span><a href="/u/${esc(c.handle)}"${nm(c)}>${esc(c.pname || c.handle)}</a> · <small>${ago(c.at)}</small></span><q>${esc(c.text)}</q><span class="on">${c.parent ? "answered" : "on"} <a href="${href({ id: c.sid, slug: c.slug })}">${esc(titleOf(c))}</a></span></div>`).join("")}</section>` : "";
  const who = people.length ? `<section><h2>Clipping this week</h2>${people.map((p) => `<a class="cl-pp" href="/u/${esc(p.handle)}">${face(p)}<span><b${nm(p)}>${esc(p.pname || p.handle)}</b><small>@${esc(p.handle)}</small></span><em>${p.likes ? many(p.likes, "like", "likes") : many(p.n, "clip", "clips")}</em></a>`).join("")}</section>` : "";
  return talk || who ? `<aside class="cl-talk" aria-label="Talk">${talk}${who}</aside>` : "";
}
// one person in a list: picture, name, @name and how many public clips
const person = (p) => `<a class="cl-pp" href="/u/${esc(p.handle)}">${face(p)}<span><b${nm(p)}>${esc(p.pname || p.handle)}</b><small>@${esc(p.handle)}</small></span><em>${p.n ? many(p.n, "clip", "clips") : ""}</em></a>`;
const searchBox = (q) => `<form class="cl-find" action="/clips" method="get" role="search" autocomplete="off"><label>${svg("find")}<input type="search" name="q" value="${esc(q)}" placeholder="Search people, clips and games" aria-label="Search the Community page" maxlength="60" spellcheck="false"></label><div class="cl-sug" hidden></div></form>`;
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
  return `<h2>Talked about</h2><div class="cl-ts">${rows.map((r, i) => `<a class="cl-t" href="${href(r)}">${pic(r)}<span><strong>${esc(titleOf(r))}</strong><small>${[esc(r.pname || r.handle), game ? "" : esc(r.game || "")].filter(Boolean).join(" · ")}</small>${last[i] ? `<q><b>${esc(last[i].pname || last[i].handle)}:</b> ${esc(last[i].text)}</q>` : ""}</span><span><b>${short(r.said)}</b><small>${r.said === 1 ? "comment" : "comments"} · ${ago(r.last)}</small></span></a>`).join("")}</div>`;
}
export async function clipsPage(req, env) {
  const u = new URL(req.url), sort = ["new", "top", "following"].includes(u.searchParams.get("sort")) ? u.searchParams.get("sort") : "";
  const q = String(u.searchParams.get("q") || "").trim().slice(0, 60);
  const game = String(u.searchParams.get("game") || "").slice(0, 60), page = Math.max(1, Math.min(500, Math.round(Number(u.searchParams.get("p")) || 1)));
  const all = await games(env);
  const link = (q, icon, text, on) => `<a href="/clips${q}"${on ? ' class="on" aria-current="page"' : ""}>${svg(icon)}<span>${text}</span></a>`;
  const nav = `<nav class="cl-nav" aria-label="Community">${link("", "home", "This week", !q && !sort && !game)}${link("?sort=new", "new", "New", sort === "new" && !game)}${link("?sort=top", "top", "Most watched", sort === "top" && !game)}${link("?sort=following", "follow", "People you follow", sort === "following")}${all.length ? `<p>Games</p>${all.map((g) => `<a href="/clips?game=${encodeURIComponent(g.game)}"${g.game === game ? ' class="on" aria-current="page"' : ""}>${gameIcon(g, true)}<span>${esc(g.game)}</span><em>${g.n}</em></a>`).join("")}` : ""}</nav>`;
  const none = `<div class="cl-empty"><p>No public clips here yet.</p><p>Show one of yours: open <a href="/links">My links</a>, press ⋯ next to a clip and switch on "On the Community page". A share link stays private to the people who have it until you do.</p></div>`;
  let main = "", title = "Community";
  if (q) {
    // search: games, then people, then clips; nothing that isn't on the Community page already
    const r = await find(env, q);
    title = `Search: ${q}`;
    const got = r.games.length + r.people.length + r.clips.length;
    main = `<h1>Search</h1><p class="cl-sub">${got ? `What we found for “${esc(q)}”` : q.length < 2 ? "Type at least two letters." : `Nothing found for “${esc(q)}”. Try a game's name, someone's @name or a word from a clip's title.`}</p>`
      + (r.games.length ? `<h2>Games</h2><div class="cl-gs">${r.games.map((g) => `<a href="/clips?game=${encodeURIComponent(g.game)}">${gameIcon(g, true)}<span>${esc(g.game)}</span><em>${many(g.n, "clip", "clips")}</em></a>`).join("")}</div>` : "")
      + (r.people.length ? `<h2>People</h2><div class="cl-ps">${r.people.map(person).join("")}</div>` : "")
      + (r.clips.length ? `<h2>Clips</h2><div class="cl-grid">${r.clips.map((c) => clipCard(c)).join("")}</div>` : "");
  } else if (sort === "following") { title = "People you follow"; main = `<h1>${title}</h1><div id="follow"><p class="cl-sub">Loading.</p></div>`; }
  else if (!sort && !game) {
    title = "Community clips";
    const week = await list(env, { sort: "week", limit: 7 }), fresh = await list(env, { sort: "new", limit: 12 }), top = week[0];
    const spot = top ? `<a class="spot" href="${href(top)}">${pic(top)}<div><small>Clip of the week</small><strong>${esc(titleOf(top))}</strong><span class="by">${face(top)}<span><span${nm(top)}>${esc(top.pname || top.handle)}</span><br><small>${facts(top)}</small></span></span><span class="cl-btn">Watch</span></div></a>` : "";
    const others = week.slice(1, 7), seen = new Set(week.slice(0, 7).map((x) => x.id)), rest = fresh.filter((x) => !seen.has(x.id)).slice(0, 12);
    const [side, talk] = await Promise.all([sideOf(env, ""), threads(env, "")]);
    main = `<div class="cl-home"><h1>${title}</h1>${side}<div>${spot}${others.length ? `<h2>This week</h2><div class="cl-grid">${others.map(clipCard).join("")}</div>` : ""}${talk}${rest.length ? `<h2>New</h2><div class="cl-grid">${rest.map(clipCard).join("")}</div>` : ""}`
      + (top || rest.length ? "" : none) + `</div></div>`;
  } else {
    title = game || (sort === "top" ? "Most watched" : "New clips");
    const rows = await list(env, { sort: sort || "top", game, page }), next = rows.length > 24;
    const q = (p, so = sort) => `/clips?${new URLSearchParams({ ...(game ? { game } : {}), ...(so ? { sort: so } : {}), ...(p > 1 ? { p } : {}) })}`;
    const grid = `${rows.length ? `<div class="cl-grid">${rows.slice(0, 24).map((r) => clipCard(r, game ? "game" : false)).join("")}</div>` : none}${page > 1 || next ? `<div class="cl-more">${page > 1 ? `<a class="cl-btn s" href="${esc(q(page - 1))}">Back</a>` : ""}${next ? `<a class="cl-btn s" href="${esc(q(page + 1))}">More clips</a>` : ""}</div>` : ""}`;
    if (game) {
      // a game is a board of its own: how big it is, its clips, what's being said about them and who clips it
      const g = all.find((x) => x.game === game), [size, side, talk] = await Promise.all([gameSize(env, game), sideOf(env, game), page === 1 ? threads(env, game) : ""]);
      const n = (size && size.n) || 0, people = (size && size.people) || 0, said = (size && size.said) || 0;
      const head = `<div class="cl-board">${gameIcon(g)}<div><h1>${esc(game)}</h1><p class="cl-sub">${[many(n, "clip", "clips"), many(people, "person", "people"), said ? many(said, "comment", "comments") : ""].filter(Boolean).join(" · ")}</p></div></div>`;
      const tabs = `<nav class="cl-tabs" aria-label="Order">${[["", "Most watched"], ["new", "New"]].map(([so, t]) => `<a href="${esc(q(1, so))}"${(sort === "new") === (so === "new") ? ' class="on" aria-current="page"' : ""}>${t}</a>`).join("")}</nav>`;
      main = `<div class="cl-home">${head}${side}<div>${tabs}${talk ? `${talk}<h2>${sort === "new" ? "New clips" : "Most watched"}</h2>` : ""}${grid}</div></div>`;
    } else main = `<h1>${esc(title)}</h1>${grid}`;
  }
  const index = !q && !sort && !game && (await enough(env));
  const desc = "Clips Echo players made public: aces, saves and things that went wrong, by game.";
  const html = `<!doctype html>
<html lang="en" data-type="software" data-radius="round" data-ground="sage" data-buttons="arrow" data-motion><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>${esc(title)} - Echo</title><meta name="description" content="${desc}"><meta name="theme-color" content="#7c5cff">${index ? `<link rel="canonical" href="${u.origin}/clips">` : '<meta name="robots" content="noindex">'}
<meta property="og:site_name" content="Echo"><meta property="og:title" content="${esc(title)}"><meta property="og:description" content="${desc}"><meta property="og:image" content="${u.origin}/og.png"><meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="/favicon.svg?v=2" type="image/svg+xml">
${HEAD}
<style>${CSS}${CARD_CSS}</style></head><body>
${HEADER}
<main id="top" class="wrap cl">${nav}<div>${searchBox(q)}${main}<p class="cl-note">Clips are made public by the people who recorded them. <a href="/guidelines">Guidelines</a></p></div></main>
${FOOTER}
<script src="/clips.js" defer></script><script src="/namecard.js" defer></script></body></html>`;
  return new Response(req.method === "HEAD" ? null : html, { headers: { "content-type": "text/html; charset=utf-8", "cache-control": "public, max-age=60", "x-content-type-options": "nosniff",
    "content-security-policy": "default-src 'none'; script-src 'self' 'sha256-ixmgL8FRSqbaZ57vH9PG6ncXs4GVVUtMnUxtOdfhEv4='; connect-src 'self'; media-src 'self'; img-src 'self' data: blob:; font-src 'self' data:; style-src 'self' 'unsafe-inline'; manifest-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
    "referrer-policy": "strict-origin-when-cross-origin" } });
}
