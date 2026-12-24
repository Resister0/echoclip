// The parts of the Community page around the cards: the top with its search and tabs, the three best clips, the game
// tiles, the head of a game's page and the empty places that ask for a clip. feed.js puts them together.
import { clipCard, esc, gameHref, many } from "./clipcard.js";

const I = { find: "M10.5 3.5a7 7 0 1 1 0 14 7 7 0 0 1 0-14z M15.5 15.5l5 5", plus: "M12 5v14 M5 12h14" };
const svg = (k) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${I[k]}"/></svg>`;
/// the game's own icon; a clip's picture (cut square) until somebody's Echo has sent the icon
export const gameIcon = (g, lazy) => (g && g.icon ? `<img class="gi" src="/g/${esc(g.icon)}.png" alt=""${lazy ? ' loading="lazy"' : ""}>` : g && g.pic ? `<img src="/s/${esc(g.pic)}.jpg" alt=""${lazy ? ' loading="lazy"' : ""}>` : '<i class="np"></i>');
const searchBox = (q) => `<form class="cl-find" action="/clips" method="get" role="search" autocomplete="off"><label>${svg("find")}<input type="search" name="q" value="${esc(q)}" placeholder="Search people, clips and games" aria-label="Search the Community page" maxlength="60" spellcheck="false"></label><div class="cl-sug" hidden></div></form>`;
/// a blurred clip picture behind the top of the page
export const behind = (s) => (s && s.thumb ? `<div class="cl-bk" aria-hidden="true"><img src="/s/${esc(s.id)}.jpg" alt=""></div>` : "");
export const top = (line, q = "") => `<div class="cl-top"><div class="cl-tt"><h1>Community</h1><p class="cl-sub">${line}</p></div>${searchBox(q)}<a class="cl-btn" href="/links" data-show>Post a clip</a></div>`;
const tabRow = (items, cls, label) => `<nav class="cl-tabs ${cls}" aria-label="${label}">${items.map(([to, t, on]) => `<a href="${esc(to)}"${on ? ' class="on" aria-current="page"' : ""}>${t}${on ? "<i></i>" : ""}</a>`).join("")}</nav>`;
/// on = "", "new", "top", "following", or null when none of them is open (search)
export const tabs = (on) => tabRow([["", "Clips"], ["new", "New"], ["top", "Most watched"], ["following", "People you follow"]].map(([so, t]) => [so ? `/clips?sort=${so}` : "/clips", t, on === so]), "front", "Community");
export const gameTabs = (items) => tabRow(items, "board", "Order");
/// an empty place for the visitor's own clip. The link goes to My links; with JavaScript a list opens (showclip.js)
export const slot = () => `<a class="cl-you" href="/links" data-show>${svg("plus")}<b>Your clip here</b><span>Pick one of your share links</span></a>`;
const howTo = `<a class="cl-you" href="/guides/clip-on-pc"><b>No share link yet?</b><span>In Echo, pick a clip and press Share link</span></a>`;
/// what the first three are the best of (frontclips.js)
const SPAN = { week: "Best this week", month: "Best this month", all: "Best so far" };
/// the first three clips, under a line that says from when. With fewer than three clips nobody gets a place, and the free
/// spots say how to fill them
export const stage = (best, ranked, span) => {
  const side = best.slice(1).map((s, i) => clipCard(s, false, { place: ranked ? i + 2 : 0 }));
  if (side.length < 2) side.push(slot());
  if (side.length < 2) side.push(howTo);
  return `${ranked ? `<h2 class="cl-of">${SPAN[span] || SPAN.all}</h2>` : ""}<div class="cl-stage">${clipCard(best[0], false, { big: true, place: ranked ? 1 : 0 })}<div>${side.join("")}</div></div>`;
};
/// a game's icon, or its first letter while nobody's Echo has sent one
const mark = (g, name, lazy) => (g && g.icon ? gameIcon(g, lazy) : `<i class="gl" aria-hidden="true">${esc([...name.trim()][0]?.toUpperCase() || "")}</i>`);
/// site/sheets.js draws what stands behind the name: the icon in small points. Never somebody's clip: that could be anything
export const tiles = (all, name = "Games") => (all.length > (name === "Games" ? 1 : 0) ? `<section><h2>${name}</h2><div class="cl-games">${all.map((g) => `<a class="cl-g" href="${gameHref(g.game)}"><canvas class="bg" data-sheet="card"></canvas><span>${mark(g, g.game, true)}<b data-raw>${esc(g.game)}</b><small>${many(g.n, "clip", "clips")}</small></span></a>`).join("")}</div></section>` : "");
/// the light behind the top of a game's page, in its icon's two colours (sheets.js)
export const lit = '<div class="cl-bk lit" aria-hidden="true"><canvas class="bg" data-sheet="page"></canvas></div>';
export const board = (game, g, size) => `<p class="cl-up"><a href="/clips">← Community</a></p><div class="cl-board">${mark(g, game)}<span><h1 data-raw>${esc(game)}</h1><p>${[many(size.n || 0, "clip", "clips"), many(size.people || 0, "person", "people"), size.said ? many(size.said, "comment", "comments") : ""].filter(Boolean).join(" · ")}</p></span></div>`;

export const STAGE_CSS = `
.cl{position:relative;isolation:isolate;padding-top:calc(var(--nav,72px) + 44px);padding-bottom:96px;min-height:80vh}.cl h1{margin:0;font-weight:500;font-size:clamp(30px,1.4vw + 20px,42px);line-height:1.08;letter-spacing:-.035em}.cl h2{font-weight:500;font-size:24px;letter-spacing:-.02em;margin:0 0 20px}.cl p{margin:0}.cl section{margin-top:64px;padding:0!important;height:auto!important;min-height:0!important}
.cl-bk{position:absolute;z-index:-1;left:0;right:0;top:0;height:560px;overflow:hidden}.cl-bk img{width:100%;height:100%;object-fit:cover;filter:blur(26px) brightness(.55) saturate(1.15);transform:scale(1.12)}.cl-bk::after{content:"";position:absolute;inset:0;background:linear-gradient(#0a0a0a66,#0a0a0a)}
.cl-top{display:flex;align-items:center;flex-wrap:wrap;gap:16px 20px}.cl-tt{flex:1;min-width:240px}.cl-sub{color:#c4c4c4;margin-top:8px!important}
.cl-tabs{display:flex;gap:28px;margin-top:28px;border-bottom:1px solid #ffffff14;overflow-x:auto;scrollbar-width:none}.cl-tabs::-webkit-scrollbar{display:none}.cl-tabs a{position:relative;display:flex;align-items:center;height:46px;color:#a3a3a3;text-decoration:none;white-space:nowrap}.cl-tabs a:hover,.cl-tabs a.on{color:#efefef}
.cl-tabs i{position:absolute;left:0;right:0;bottom:0;height:2px;border-radius:1px;background:linear-gradient(90deg,#8b6cff,#4f7bff)}.cl-tabs.front i{view-transition-name:cl-front}.cl-tabs.board i{view-transition-name:cl-order}
.cl h2.cl-of{margin:28px 0 0;font-size:20px}.cl-of+.cl-stage{margin-top:16px}.cl-stage{display:grid;grid-template-columns:minmax(0,1fr) 340px;gap:28px;margin-top:28px;align-items:start}.cl-stage>div{display:grid;gap:20px}.cc.big .th{border-radius:20px}.cc.big .th em{min-width:46px;height:42px;font-size:20px;border-radius:20px 0 14px 0}.cc.big .cc__n{font-size:20px;line-height:26px;letter-spacing:-.015em}.cc.big .cc__t{margin-top:2px}
.cl-you{display:grid;place-content:center;justify-items:center;gap:8px;aspect-ratio:16/9;padding:12px;border-radius:14px;border:1px dashed #ffffff38;color:#c4c4c4;font-size:14px;text-align:center;text-decoration:none;transition:border-color .12s}.cl-you:hover{border-color:var(--p-accent,#7c5cff)}.cl-you b{font-weight:500;font-size:16px;color:#efefef}.cl-you svg{width:24px;height:24px;fill:none;stroke:currentColor;stroke-width:1.6;stroke-linecap:round}.cl-grid .cl-you{align-self:start}
.cl-games{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(190px,100%),1fr));gap:14px}.cl-g:only-child{max-width:320px}.cl-g{position:relative;display:block;height:104px;border-radius:14px;overflow:hidden;background:#16161a;box-shadow:0 0 0 1px #ffffff1f;outline:2px solid transparent;outline-offset:2px;transition:outline-color .12s;color:#fff;text-decoration:none}.cl-g:hover{outline-color:var(--p-accent,#7c5cff)}
.bg{opacity:0;transition:opacity .16s}.bg.on{opacity:1}.cl-g .bg{position:absolute;right:0;top:0;width:320px;max-width:none;height:104px}.cl-bk.lit{height:420px}.lit .bg{display:block;width:100%;height:100%}.lit .on{opacity:.2;-webkit-mask:linear-gradient(#000,#0000);mask:linear-gradient(#000,#0000)}.cl-bk.lit::after{display:none}.cl-g span{position:absolute;left:14px;right:14px;bottom:13px;display:grid;grid-template-columns:32px minmax(0,1fr);gap:0 11px;align-items:center;line-height:1.3}.cl-g .gi{width:32px;height:32px;object-fit:contain;grid-row:span 2}.cl-g b{display:block;font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.cl-g small{display:block;font-size:12.5px;color:#d4d4d4}
.gl{display:grid;place-items:center;width:32px;height:32px;grid-row:span 2;border-radius:10px;background:#ffffff14;font-style:normal;font-weight:500;font-size:15px;color:#efefef}
.cl-up{display:flex;align-items:center;justify-content:space-between}.cl-up>a{color:#c4c4c4;text-decoration:none}.cl-up>a:hover{color:#efefef}
.cl-board{display:flex;align-items:center;gap:18px;margin-top:22px}.cl-board .gi,.cl-board .gl{width:64px;height:64px;flex:none}.cl-board .gi{object-fit:contain}.cl-board .gl{border-radius:14px;font-size:28px}.cl-board span{min-width:0}.cl-board h1{overflow-wrap:anywhere}.cl-board p{color:#c4c4c4;margin-top:4px}
.cl-two{display:grid;grid-template-columns:minmax(0,1fr) 340px;gap:48px;align-items:start}.cl-two.one{grid-template-columns:minmax(0,1fr)}
@media(max-width:1023px){.cl{padding-top:calc(var(--nav,72px) + 24px)}.cl-stage,.cl-two{grid-template-columns:minmax(0,1fr)}.cl-stage>div{grid-template-columns:repeat(2,minmax(0,1fr))}.cl-find{order:5;width:100%!important}}
@media(max-width:640px){.cl section{margin-top:44px}.cl-stage>div{grid-template-columns:minmax(0,1fr)}.cl-tt{flex:1 1 0;min-width:min-content}.cl-tt h1{overflow-wrap:normal}.cl-tabs{gap:22px}.cl-games{grid-template-columns:repeat(2,minmax(0,1fr))}.cl-board{gap:14px}.cl-board .gi,.cl-board .gl{width:52px;height:52px}.cc.big .cc__n{font-size:17px}.cc.big p i{display:none}}`;
