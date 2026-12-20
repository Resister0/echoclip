// The parts of the Community page around the cards: the top with its search and tabs, this week's three best clips, the game
// tiles, a game's banner and the empty places that ask for a clip. feed.js puts them together.
import { clipCard, esc, gameHref, many } from "./clipcard.js";

const I = { find: "M10.5 3.5a7 7 0 1 1 0 14 7 7 0 0 1 0-14z M15.5 15.5l5 5", plus: "M12 5v14 M5 12h14" };
const svg = (k) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${I[k]}"/></svg>`;
/// the game's own icon; a clip's picture (cut square) until somebody's Echo has sent the icon
export const gameIcon = (g, lazy) => (g && g.icon ? `<img class="gi" src="/g/${esc(g.icon)}.png" alt=""${lazy ? ' loading="lazy"' : ""}>` : g && g.pic ? `<img src="/s/${esc(g.pic)}.jpg" alt=""${lazy ? ' loading="lazy"' : ""}>` : '<i class="np"></i>');
const searchBox = (q) => `<form class="cl-find" action="/clips" method="get" role="search" autocomplete="off"><label>${svg("find")}<input type="search" name="q" value="${esc(q)}" placeholder="Search people, clips and games" aria-label="Search the Community page" maxlength="60" spellcheck="false"></label><div class="cl-sug" hidden></div></form>`;
// the visitor's own switch: the blurred picture, the colours and the clips that play by themselves (visuals.js)
const extra = `<button class="cl-vis" type="button" role="switch" aria-checked="true" hidden><i></i>Extra visuals</button>`;
/// a blurred clip picture behind the top of the page
export const behind = (s) => (s && s.thumb ? `<div class="cl-bk" aria-hidden="true"><img src="/s/${esc(s.id)}.jpg" alt=""></div>` : "");
export const top = (line, q = "") => `<div class="cl-top"><div class="cl-tt"><h1>Community</h1><p class="cl-sub">${line}</p></div>${extra}${searchBox(q)}<a class="cl-btn" href="/links" data-show>Show a clip</a></div>`;
const tabRow = (items, cls, label) => `<nav class="cl-tabs ${cls}" aria-label="${label}">${items.map(([to, t, on]) => `<a href="${esc(to)}"${on ? ' class="on" aria-current="page"' : ""}>${t}${on ? "<i></i>" : ""}</a>`).join("")}</nav>`;
/// on = "", "new", "top", "following", or null when none of them is open (search)
export const tabs = (on, week) => tabRow([["", week ? "This week" : "Clips"], ["new", "New"], ["top", "Most watched"], ["following", "People you follow"]].map(([so, t]) => [so ? `/clips?sort=${so}` : "/clips", t, on === so]), "front", "Community");
export const gameTabs = (items) => tabRow(items, "board", "Order");
/// an empty place for the visitor's own clip. The link goes to My links; with JavaScript a list opens (showclip.js)
export const slot = () => `<a class="cl-you" href="/links" data-show>${svg("plus")}<b>Your clip here</b><span>Pick one of your share links</span></a>`;
const howTo = `<a class="cl-you" href="/guides/clip-on-pc"><b>No share link yet?</b><span>In Echo, pick a clip and press Share link</span></a>`;
/// the first three clips. With fewer than three clips this week nobody gets a place, and the free spots say how to fill them
export const stage = (best, ranked) => {
  const side = best.slice(1).map((s, i) => clipCard(s, false, { place: ranked ? i + 2 : 0 }));
  if (side.length < 2) side.push(slot());
  if (side.length < 2) side.push(howTo);
  return `<div class="cl-stage">${clipCard(best[0], false, { big: true, place: ranked ? 1 : 0 })}<div>${side.join("")}</div></div>`;
};
/// clips.js reads the colour from the icon, so it follows the game and nobody has to pick one
export const tiles = (all) => (all.length > 1 ? `<section><h2>Games</h2><div class="cl-games">${all.map((g) => `<a class="cl-g" href="${gameHref(g.game)}"${g.icon ? ' data-tint' : ""}>${g.pic ? `<img class="bg" src="/s/${esc(g.pic)}.jpg" alt="" loading="lazy">` : ""}<span${g.icon ? "" : ' class="bare"'}>${g.icon ? gameIcon(g, true) : ""}<b>${esc(g.game)}</b><small>${many(g.n, "clip", "clips")}</small></span></a>`).join("")}</div></section>` : "");
export const board = (game, g, size) => `<p class="cl-up"><a href="/clips">← Community</a>${extra}</p><div class="cl-board"${g && g.icon ? " data-tint" : ""}>${g && g.pic ? `<img class="bg" src="/s/${esc(g.pic)}.jpg" alt="">` : ""}<div>${g && g.icon ? gameIcon(g) : ""}<span><h1>${esc(game)}</h1><p>${[many(size.n || 0, "clip", "clips"), many(size.people || 0, "person", "people"), size.said ? many(size.said, "comment", "comments") : ""].filter(Boolean).join(" · ")}</p></span></div></div>`;

export const STAGE_CSS = `
.cl{position:relative;isolation:isolate;padding-top:calc(var(--nav,72px) + 44px);padding-bottom:96px;min-height:80vh}.cl h1{margin:0;font-weight:500;font-size:clamp(30px,1.4vw + 20px,42px);line-height:1.08;letter-spacing:-.035em}.cl h2{font-weight:500;font-size:24px;letter-spacing:-.02em;margin:0 0 20px}.cl p{margin:0}.cl section{margin-top:64px;padding:0!important;height:auto!important;min-height:0!important}
.cl-bk{position:absolute;z-index:-1;left:0;right:0;top:0;height:560px;overflow:hidden}.cl-bk img{width:100%;height:100%;object-fit:cover;filter:blur(26px) brightness(.55) saturate(1.15);transform:scale(1.12)}.cl-bk::after{content:"";position:absolute;inset:0;background:linear-gradient(#0a0a0a66,#0a0a0a)}
.cl-top{display:flex;align-items:center;flex-wrap:wrap;gap:16px 20px}.cl-tt{flex:1;min-width:240px}.cl-sub{color:#c4c4c4;margin-top:8px!important}
.cl-vis{display:inline-flex;align-items:center;gap:10px;min-height:44px;padding:0;border:0;background:none;color:#c4c4c4;font:inherit;font-size:14px;cursor:pointer;white-space:nowrap}.cl-vis[hidden]{display:none}.cl-vis:hover{color:#efefef}.cl-vis i{position:relative;width:34px;height:20px;border-radius:10px;background:#ffffff33;transition:background .15s}.cl-vis i::after{content:"";position:absolute;left:3px;top:3px;width:14px;height:14px;border-radius:50%;background:#fff;transition:transform .15s}
.cl-vis[aria-checked="true"] i{background:var(--p-action,#6a4cf5)}.cl-vis[aria-checked="true"] i::after{transform:translateX(14px)}.cl-vis:focus-visible{outline:2px solid #a996ff;outline-offset:4px;border-radius:6px}
.cl-tabs{display:flex;gap:28px;margin-top:28px;border-bottom:1px solid #ffffff14;overflow-x:auto;scrollbar-width:none}.cl-tabs::-webkit-scrollbar{display:none}.cl-tabs a{position:relative;display:flex;align-items:center;height:46px;color:#a3a3a3;text-decoration:none;white-space:nowrap}.cl-tabs a:hover,.cl-tabs a.on{color:#efefef}
.cl-tabs i{position:absolute;left:0;right:0;bottom:0;height:2px;background:var(--p-accent,#7c5cff)}.cl-tabs.front i{view-transition-name:cl-front}.cl-tabs.board i{view-transition-name:cl-order}
.cl-stage{display:grid;grid-template-columns:minmax(0,1fr) 340px;gap:28px;margin-top:28px;align-items:start}.cl-stage>div{display:grid;gap:20px}.cc.big .th{border-radius:20px}.cc.big .th em{min-width:46px;height:42px;font-size:19px;border-radius:20px 0 14px 0}.cc.big .cc__n{font-size:20px;line-height:26px;letter-spacing:-.015em}.cc.big .cc__t{margin-top:2px}
.cl-you{display:grid;place-content:center;justify-items:center;gap:8px;aspect-ratio:16/9;padding:12px;border-radius:14px;border:1px dashed #ffffff38;color:#c4c4c4;font-size:14px;text-align:center;text-decoration:none;transition:border-color .12s}.cl-you:hover{border-color:var(--p-accent,#7c5cff)}.cl-you b{font-weight:500;font-size:16px;color:#efefef}.cl-you svg{width:24px;height:24px;fill:none;stroke:currentColor;stroke-width:1.6;stroke-linecap:round}.cl-grid .cl-you{align-self:start}
.cl-games{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(190px,100%),1fr));gap:14px}.cl-g{position:relative;display:block;height:104px;border-radius:14px;overflow:hidden;background:#161618;box-shadow:0 0 0 1px #ffffff1f;outline:2px solid transparent;outline-offset:2px;transition:outline-color .12s;color:#fff;text-decoration:none}.cl-g:hover{outline-color:var(--p-accent,#7c5cff)}
.cl-g .bg,.cl-board .bg{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;filter:brightness(.42)}.cl-g span{position:absolute;left:14px;right:14px;bottom:13px;display:grid;grid-template-columns:32px minmax(0,1fr);gap:0 11px;align-items:center;line-height:1.3}.cl-g span.bare{display:block}.cl-g .gi{width:32px;height:32px;object-fit:contain;grid-row:span 2}.cl-g b{display:block;font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.cl-g small{display:block;font-size:13px;color:#d4d4d4}
.cl-g::after,.cl-board::after{content:"";position:absolute;left:0;right:0;bottom:0;height:3px;background:var(--g,transparent)}
.cl-up{display:flex;align-items:center;justify-content:space-between}.cl-up>a{color:#c4c4c4;text-decoration:none}.cl-up>a:hover{color:#efefef}
.cl-board{position:relative;display:flex;align-items:flex-end;min-height:230px;margin-top:20px;padding:28px;border-radius:20px;overflow:hidden;background:#151515;box-shadow:0 0 0 1px #ffffff1f}.cl-board .bg{filter:brightness(.4)}.cl-board>div{position:relative;display:flex;align-items:center;gap:18px;min-width:0}.cl-board .gi{width:56px;height:56px;object-fit:contain;flex:none}.cl-board span{min-width:0}.cl-board h1{overflow-wrap:anywhere}.cl-board p{color:#d4d4d4;margin-top:6px}
.cl-two{display:grid;grid-template-columns:minmax(0,1fr) 340px;gap:48px;align-items:start}.cl-two.one{grid-template-columns:minmax(0,1fr)}
.plain :is(.cl-bk,.cl-g::after,.cl-board::after){display:none}.plain :is(.cc__by,.cl-pp b){background:none!important;color:inherit!important;-webkit-text-fill-color:currentColor!important;text-shadow:none!important}
@media(max-width:1023px){.cl{padding-top:calc(var(--nav,72px) + 24px)}.cl-stage,.cl-two{grid-template-columns:minmax(0,1fr)}.cl-stage>div{grid-template-columns:repeat(2,minmax(0,1fr))}.cl-find{order:5;width:100%!important}}
@media(max-width:640px){.cl section{margin-top:44px}.cl-stage>div{grid-template-columns:minmax(0,1fr)}.cl-tt{flex-basis:100%}.cl-vis{margin-right:auto}.cl-tabs{gap:22px}.cl-games{grid-template-columns:repeat(2,minmax(0,1fr))}.cl-board{min-height:180px;padding:20px}.cc.big .cc__n{font-size:18px}.cc.big p i{display:none}}`;
