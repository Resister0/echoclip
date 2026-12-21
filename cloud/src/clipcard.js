// A public clip as a card (picture, name, who made it) and the small helpers every page with clips on it uses.
import { nameLook } from "./theme.js";
export const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
export const short = (n) => (n >= 1e6 ? `${(n / 1e6).toFixed(1).replace(/\.0$/, "")}M` : n >= 10000 ? `${Math.round(n / 1000)}k` : n >= 1000 ? `${(n / 1000).toFixed(1).replace(/\.0$/, "")}k` : String(n));
const len = (d) => (d ? `${Math.floor(d / 60)}:${String(Math.round(d % 60)).padStart(2, "0")}` : "");
export const many = (n, a, b) => `${short(n)} ${n === 1 ? a : b}`;
export const ago = (t) => {
  const d = Math.max(0, Math.floor(Date.now() / 1000) - t);
  return d < 3600 ? "just now" : d < 86400 ? many(Math.floor(d / 3600), "hour ago", "hours ago") : d < 172800 ? "yesterday" : d < 30 * 86400 ? `${Math.floor(d / 86400)} days ago`
    : new Date(t * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" });
};
const color = (c) => (/^#[0-9a-f]{6}$/i.test(c || "") ? c : "#7c5cff");
// the name in its owner's colour or gradient, like on their profile page (theme.js; colours only, so no Premium check here)
export const nm = (p) => { const st = nameLook(p, false).name; return st ? ` style="${st}"` : ""; };
export const face = (p) => (p.avatar ? `<img class="fc" src="/u/${p.handle}/avatar.jpg?v=${p.avatar}" alt="" loading="lazy">` : `<i class="fc" style="background:${color(p.color)}">${esc((p.pname || p.name || p.handle)[0].toUpperCase())}</i>`);
export const titleOf = (s) => (s.title || s.key.split("/").pop().replace(/\.mp4$/i, "")).trim() || "Clip";
export const href = (s) => `/s/${esc(s.slug || s.id)}`;
export const gameHref = (game) => `/clips?game=${encodeURIComponent(game)}`;
/// a clip's picture. data-v = what plays in it while the mouse rests on it (clips.js); place = 1 to 3 among this week's clips
export const pic = (s, place = 0) => `<span class="th" data-v="/s/${esc(s.id)}.mp4">${s.thumb ? `<img src="/s/${esc(s.id)}.jpg" alt="" loading="lazy">` : ""}${place ? `<em class="p${place}">${place}</em>` : ""}${s.dur ? `<b>${len(s.dur)}</b>` : ""}</span>`;
// the likes and comments sit in their own part: a phone has no room for them next to the name
const counts = (s) => many(s.views || 0, "view", "views") + [s.likes ? many(s.likes, "like", "likes") : "", s.comments ? many(s.comments, "comment", "comments") : ""].filter(Boolean).map((t) => `<i> · ${t}</i>`).join("");
/// a clip as a card: the picture, then two lines next to the person's picture. own = on that person's page, where everything
/// is theirs; "game" = on a game's board, where every clip is that game. big = the first clip of the page, with every number
export const clipCard = (s, own, { place = 0, big = false } = {}) => {
  const by = own === true ? "" : `<a class="cc__by" data-raw href="/u/${esc(s.handle)}"${nm(s)}>${esc(s.pname || s.handle)}</a>`;
  const game = own === "game" || !s.game ? "" : own === true ? esc(s.game) : `<a class="cc__g" data-raw href="${gameHref(s.game)}">${esc(s.game)}</a>`;
  return `<article class="cc${big ? " big" : ""}"><a class="cc__p" href="${href(s)}" tabindex="-1" aria-hidden="true">${pic(s, place)}</a><div class="cc__t${own === true ? " solo" : ""}">${own === true ? "" : `<a class="cc__f" href="/u/${esc(s.handle)}" tabindex="-1" aria-hidden="true">${face(s)}</a>`}<div><a class="cc__n" data-raw href="${href(s)}">${esc(titleOf(s))}</a><p><span>${[by, game].filter(Boolean).join(" · ")}</span><span>${big ? counts(s) : many(s.views || 0, "view", "views")}</span></p></div></div></article>`;
};

// Only the part under the mouse answers: the picture gets a ring (and plays, clips.js), a title, name or game gets a line
// under it. Never both, and nothing moves. The links reach past what they show, so there is no dead strip between them.
export const CARD_CSS = `
.th{position:relative;display:block;overflow:hidden;border-radius:14px;box-shadow:0 0 0 1px #ffffff1f;aspect-ratio:16/9;background:linear-gradient(135deg,rgba(var(--accent-rgb,124,92,255),.20),#1e1e23);outline:2px solid transparent;outline-offset:2px;transition:outline-color .12s}
.th img{width:100%;height:100%;object-fit:cover;display:block}.th b{position:absolute;right:8px;bottom:8px;font-size:12.5px;font-weight:500;line-height:20px;background:#000c;padding:0 7px;border-radius:6px;color:#fff;font-variant-numeric:tabular-nums}
.th video{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;opacity:0;transition:opacity .14s}.th video.go{opacity:1}
.th em{position:absolute;left:0;top:0;min-width:34px;height:34px;display:grid;place-items:center;font-style:normal;font-weight:600;font-size:16px;border-radius:14px 0 10px 0;background:#e3b341;color:#1b1400;z-index:1}.th em.p2{background:#c3c9d2;color:#14161a}.th em.p3{background:#c98a54;color:#1c0f03}
.cc__p:hover .th,.mini .th:hover{outline-color:var(--pc,var(--p-accent,#7c5cff))}
.cc .cc__n:hover,.cc p a:hover,.side .mini>span:not(.mth){align-self:start}.side .mini>span:not(.mth):hover strong{text-decoration:underline;text-decoration-color:var(--pc,var(--p-accent,#7c5cff));text-decoration-thickness:2px;text-underline-offset:3px}
.cc,.cc>a{min-width:0}.cc__p{display:block;position:relative;padding-bottom:6px}.cc__p::after{content:"";position:absolute;inset:-5px -5px 0}.cc__t{display:grid;grid-template-columns:40px minmax(0,1fr);gap:12px;align-items:center;margin-bottom:-8px}.cc__t.solo{grid-template-columns:minmax(0,1fr)}.cc__t>div{min-width:0}
.cc a,.side .mini{text-decoration:none;color:inherit}.cc .cc__n{display:block;padding:6px 0 0 6px;margin-left:-6px;font-weight:500;line-height:22px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.cc p{margin:0;display:flex;justify-content:space-between;gap:12px;color:#a3a3a3;font-size:14px;line-height:20px}.cc p span{white-space:nowrap;padding-bottom:8px}.cc p a{padding:2px 0 8px}.cc p span:first-child{min-width:0;overflow:hidden;text-overflow:ellipsis}.cc p span:last-child{flex:none;font-variant-numeric:tabular-nums}.cc p i{font-style:normal}
.cc .cc__g:hover{color:#efefef}
.cc__f{display:block;padding:6px 0 8px}.cl-pp .fc{display:block}.cl-pp b:hover{text-decoration:underline;text-underline-offset:3px}.cc__f .fc,.cl-pp .fc{transition:box-shadow .15s}.cc__f:hover .fc,.cl-pp .fc:hover{box-shadow:0 0 0 2px #0a0a0a,0 0 0 4px var(--p-accent,#7c5cff)}
.fc{width:40px;height:40px;border-radius:50%;object-fit:cover;flex:none;display:grid;place-items:center;color:#fff;font-style:normal;font-size:16px;font-weight:500}.cl-pp i.fc{display:grid}i.fc:not(:has(*)){display:block;text-align:center;align-content:center;text-box:trim-both cap alphabetic}
@media(prefers-reduced-motion:reduce){.th,.th video{transition:none}}`;
