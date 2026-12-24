// The pages the server makes itself that aren't a clip or a profile: a link that's gone, thanks after paying, a
// download that isn't there, the report form. One header, one footer and the homepage's colours and font for all of
// them. Everything stands in the page (no stylesheet or script to load), so they also work when the rest doesn't.
import { HEADER } from "./site-shell.js";

const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

// The top bar is the site's own menu (site-shell.js) without its drop-downs, language and theme: the logo, the words and the button are
// read from there. It had a drawing of its own, and stayed small when the site's grew (24 Dec 2026).
const LOGO = HEADER.match(/<span class="ec-logo">(<svg.*?<\/svg>)/s)[1];
const LINKS = [...HEADER.matchAll(/<a class="nav__link" href="([^"]+)"[^>]*>([^<]+)/g)].map(([, href, text]) => [href, text.trim()]);
const BAR = `<header class="top"><div class="w bar"><a class="brand" href="/"><span class="logo">${LOGO}</span>Echo</a><nav aria-label="Main">${LINKS.map(([href, text]) => `<a href="${href}">${text}</a>`).join("")}</nav><a class="btn p" href="/download">Download Echo <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M1 6h9.5M7 2.5 10.5 6 7 9.5"/></svg></a></div></header>`;
// Big screens: the site is laid out for 1600x900 and enlarged from there (echo-head.js). There is no script here, so it goes in steps of 5 %.
const ZOOM = Array.from({ length: 29 }, (_, i) => 1.05 + i * 0.05).map((z) => `@media(min-width:${Math.round(1600 * z)}px) and (min-height:${Math.round(900 * z)}px){html{--z:${z.toFixed(2)}}}`).join("");

const CSS = `
@font-face{font-family:"Host Grotesk";font-weight:400 700;font-display:swap;src:url(/fonts/host-grotesk.woff2) format("woff2")}
*{box-sizing:border-box;margin:0}
html{color-scheme:dark;--g:24px;--z:1;zoom:var(--z)}${ZOOM}@media(min-width:640px){html{--g:48px}}@media(min-width:1024px){html{--g:80px}}
body{min-height:calc(100vh / var(--z));display:flex;flex-direction:column;background:#0a0a0a;color:#efefef;font:16px/1.5 "Host Grotesk",system-ui,-apple-system,"Segoe UI",sans-serif;-webkit-font-smoothing:antialiased}
.w{width:100%;max-width:1440px;margin:0 auto;padding-left:var(--g);padding-right:var(--g)}
a{color:#efefef;text-decoration:underline;text-underline-offset:3px;text-decoration-color:#efefef44}a:hover{text-decoration-color:currentColor}
:focus-visible{outline:2px solid var(--ec-link,#a996ff);outline-offset:3px}
.top{height:72px;border-bottom:1px solid #ffffff1f}
.bar{height:100%;display:flex;align-items:center;gap:64px}
.brand{display:flex;align-items:center;gap:8px;min-height:44px;font-weight:500;font-size:22px;line-height:1;letter-spacing:-.02em;text-decoration:none;flex:none}
.logo{width:38px;height:38px;border-radius:10px;background:linear-gradient(135deg,#8b6cff 0%,#6a4cf5 55%,#4f7bff 100%);box-shadow:0 6px 22px #7c5cff54;display:grid;place-items:center;flex:none}.logo svg{width:30px;height:30px}
.bar nav{display:flex;gap:4px}.bar nav a{position:relative;display:inline-flex;align-items:center;height:36px;padding:0 12px;font-size:15px;font-weight:500;text-decoration:none;white-space:nowrap}
.bar nav a::before{content:"";position:absolute;left:12px;right:12px;bottom:-2px;height:2px;border-radius:2px;background:currentColor;transform:scaleX(0);transform-origin:right;transition:transform .2s cubic-bezier(.2,.8,.2,1)}.bar nav a:hover::before,.bar nav a:focus-visible::before{transform:scaleX(1);transform-origin:left}
.bar .btn{margin-left:auto;padding:0 24px;border-radius:999px;font-size:15px;flex:none}.bar .btn svg{width:12px;height:12px;fill:none;stroke:currentColor;stroke-width:1.6;stroke-linecap:round;stroke-linejoin:round}
@media(max-width:1279px){.bar{gap:32px}.bar nav{gap:0}.bar nav a{padding:0 8px}.bar nav a::before{left:8px;right:8px}}
@media(max-width:1023px){.top{height:56px}.bar nav{display:none}}
@media(max-width:639px){.brand{font-size:20px}.logo{width:32px;height:32px}.logo svg{width:25px;height:25px}}
main{flex:1;padding-top:64px;padding-bottom:72px}main:has(>.two){display:grid;grid-template-columns:minmax(0,1fr);align-content:center}
.two{display:grid;grid-template-columns:minmax(0,5fr) minmax(0,7fr);gap:40px 64px;align-items:center}
h1{font-weight:500;font-size:clamp(38px,3vw + 22px,60px);line-height:1.04;letter-spacing:-.04em;text-wrap:balance}
h2{font-weight:500;font-size:17px;letter-spacing:-.01em}
.lead{margin-top:20px;font-size:17px;color:#d6d6d6;max-width:46ch}
.fine{font-size:14px;color:#c4c4c4}
.acts{display:flex;flex-wrap:wrap;gap:12px;margin-top:32px}
.btn{display:inline-flex;align-items:center;justify-content:center;gap:8px;min-height:44px;padding:0 20px;border:0;border-radius:10px;font:500 16px/1 "Host Grotesk",system-ui,sans-serif;text-decoration:none;color:#efefef;background:transparent;cursor:pointer;transition:transform .15s,background .15s}
.btn.p{background:var(--p-action,#6a4cf5);color:#fff}.btn.p:hover{background:var(--p-accent,#7c5cff)}.btn.s{box-shadow:inset 0 0 0 1px #ffffff2b}.btn.s:hover{background:#ffffff12}
.btn:active{transform:scale(.98)}
.cls{display:grid;grid-template-columns:1fr 1fr;gap:20px}
.cl>span{position:relative;display:block;aspect-ratio:16/9;border-radius:14px;overflow:hidden;box-shadow:0 0 0 1px #ffffff1f;background:#151515}
.cl img{width:100%;height:100%;object-fit:cover;display:block;transition:transform .5s cubic-bezier(.2,.8,.2,1)}.cl:hover img{transform:scale(1.03)}
.cl b{position:absolute;right:8px;bottom:8px;font-size:12.5px;font-weight:500;background:#000c;padding:1px 7px;border-radius:6px}
.cl p{margin-top:10px;font-size:15px;font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.hole>span{display:grid;place-items:center;background:rgba(var(--accent-rgb,124,92,255),.08);box-shadow:none;border:2px dashed rgba(var(--accent-rgb,124,92,255),.50)}
.hole svg{width:40px;height:40px;fill:none;stroke:var(--ec-link,#a996ff);stroke-width:1.6;stroke-linecap:round;stroke-linejoin:round}
.shot img{display:block;width:100%;height:auto;transition:transform .6s cubic-bezier(.2,.8,.2,1)}.shot:hover img{transform:scale(1.02)}
.card{background:#151515;border:1px solid #ffffff1f;border-radius:20px;padding:32px}
.next{list-style:none;padding:0;margin:16px 0 0;display:grid;gap:12px;counter-reset:n;color:#c4c4c4}
.next li{counter-increment:n;position:relative;padding-left:28px}
.next li::before{content:counter(n);position:absolute;left:0;top:0;font-weight:500;color:#a3a3a3}
footer{border-top:1px solid #ffffff14;padding-top:24px;padding-bottom:32px;font-size:14px;color:#a3a3a3;display:flex;flex-wrap:wrap;gap:4px 24px}
footer a{color:#c4c4c4;text-decoration:none;display:inline-flex;align-items:center;min-height:32px}footer a:hover{color:#efefef;text-decoration:underline}
footer span{margin-right:auto;display:inline-flex;align-items:center;min-height:32px}
@keyframes in{from{opacity:0;transform:translateY(10px)}}
@media(prefers-reduced-motion:no-preference){main>*{animation:in .5s cubic-bezier(.2,.8,.2,1) both}}
@media(prefers-reduced-motion:reduce){*{transition:none!important;animation:none!important}}
@media(max-width:900px){main{padding-top:40px}.two{grid-template-columns:minmax(0,1fr)}}
@media(max-width:480px){.acts .btn{width:100%}.card{padding:24px 20px}}
@media(max-width:360px){.bar .btn{padding:0 14px}}`;

const CSP = "default-src 'none'; img-src 'self'; font-src 'self'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";
const HEADERS = {
  "content-type": "text/html; charset=utf-8", "cache-control": "no-store", "x-robots-tag": "noindex", "x-content-type-options": "nosniff",
  "content-security-policy": CSP,
  "referrer-policy": "same-origin",
};

/// The frame: header, `main`, footer. `css` = extra rules of that one page, `script` = a file of the site,
/// `card` = { title, about, url, image }: what Discord and others show when the page is linked,
/// `say` = in the visitor's language (needs a `script`, that opens the page's rules for it; texts in i18n/live.py's tables),
/// `inline` = { nonce, code }: a script that stands in the page itself (trouble.js: nothing else may be needed there).
export function shell(title, main, { status = 200, css = "", script = "", inline = null, card = null, say = false } = {}) {
  const csp = CSP + (script ? "; script-src 'self'; connect-src 'self'" : inline ? `; script-src 'nonce-${inline.nonce}'` : "");
  return new Response(`<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="robots" content="noindex"><meta name="theme-color" content="#0a0a0a"><title>${esc(title)} - Echo</title>
${card ? `<meta name="description" content="${esc(card.about)}"><meta property="og:type" content="website"><meta property="og:site_name" content="Echo"><meta property="og:title" content="${esc(card.title)}"><meta property="og:description" content="${esc(card.about)}"><meta property="og:url" content="${esc(card.url)}"><meta property="og:image" content="${esc(card.image)}"><meta name="twitter:card" content="summary_large_image">${card.discord || ""}` : ""}
<link rel="icon" href="/favicon.svg?v=2" type="image/svg+xml"><style>${CSS}${css}</style>${say ? '<script src="/say.js"></script>' : ""}</head><body>
${BAR}
<main class="w">${main}</main>
<div class="w"><footer><span>Echo, a free clip recorder for Windows and Linux</span><a href="/guidelines">Guidelines</a><a href="/terms">Terms</a><a href="/privacy">Privacy</a><a href="/status">Status</a></footer></div>
${script ? `<script src="${script}" defer></script>` : ""}${inline ? `<script nonce="${inline.nonce}">${inline.code}</script>` : ""}</body></html>`, { status, headers: { ...HEADERS, "content-security-policy": csp } });
}

export const acts = (list) => `<div class="acts">${list.map(([text, href], i) => `<a class="btn ${i ? "s" : "p"}" href="${esc(href)}">${esc(text)}</a>`).join("")}</div>`;
const words = (title, text, list) => `<div><h1>${esc(title)}</h1><p class="lead">${text}</p>${list ? acts(list) : ""}</div>`;
// four clips like they look in Echo; on a page about a missing clip one of them is the empty place it left
const CLIPS = [["ow1", "Overwatch 2", "0:35"], ["cs1", "Counter-Strike 2", "0:28"], ["gi1", "Genshin Impact", "1:01"], ["sw1", "Star Wars Battlefront II", "0:59"]];
const HOLE = `<div class="cl hole"><span><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M10 14a4 4 0 0 0 5.66 0l3-3a4 4 0 0 0-5.66-5.66l-1 1 M14 10a4 4 0 0 0-5.66 0l-3 3a4 4 0 0 0 5.66 5.66l1-1"/></svg></span></div>`;
const clips = (hole) => `<div class="cls" aria-hidden="true">${CLIPS.map(([img, game, len], i) => (hole && i === 1 ? HOLE
  : `<div class="cl"><span><img src="/img/clip-${img}-810.webp" width="810" height="456" alt=""><b>${len}</b></span><p>${game}</p></div>`)).join("")}</div>`;

export const goneHtml = () => shell("This clip is gone",
  `<div class="two">${words("This clip is gone", "The link ran out, or the clip was taken down. Whoever sent it can make a new link in Echo.", [["Get Echo for free", "/download?via=gone"], ["See what Echo does", "/"]])}${clips(true)}</div>`, { status: 404 });

/// A page with a title, one line and buttons, next to the app.
export const messageHtml = (title, text, list, status = 200) => shell(title, `<div class="two">${words(title, esc(text), list)}${clips(false)}</div>`, { status });

export const STEPS = (list) => `<ol class="next">${list.map((x) => `<li>${x}</li>`).join("")}</ol>`;

const WHY = { wrong: "That isn't the password.", slow: "Too many tries. Wait an hour and try again.", used: "Somebody just used the last view." };
/// The page in front of a link with a password or a number of views. /gate.js lets its owner and moderators in.
export function gateHtml(id, { pw, views, left, used, why }) {
  const gone = used || why === "used";
  const text = gone ? "This link could be opened a number of times, and they are used up. Whoever sent it can give it more in Echo."
    : pw ? "Whoever sent you this clip gave it a password." : "This clip can only be opened a number of times.";
  const note = views && !gone ? `<p class="fine gnote">${left === 1 ? "It can be opened once more." : `It can be opened ${left} more times.`} Opening it uses one, watching it again in the next 6 hours doesn't.</p>` : "";
  const form = gone ? acts([["Get Echo for free", "/download?via=gone"]]) : `<form class="gate" method="post" action="/s/${esc(id)}/open">
${pw ? `<label for="pw">Password</label><input id="pw" name="pw" type="password" maxlength="64" autocomplete="off" required autofocus>` : ""}
<button class="btn p" type="submit">Watch the clip</button>${WHY[why] ? `<p class="gerr" role="alert">${WHY[why]}</p>` : ""}</form>`;
  const locked = `<div class="lock" aria-hidden="true"><svg viewBox="0 0 24 24"><path d="M6.5 11h11A1.5 1.5 0 0 1 19 12.5v7a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 5 19.5v-7A1.5 1.5 0 0 1 6.5 11z M8 11V7.5a4 4 0 0 1 8 0V11"/></svg></div>`;
  return shell("A private clip", `<div class="two"><div data-id="${esc(id)}"><h1>${gone ? "No views left" : "A private clip"}</h1><p class="lead">${text}</p>${form}${note}</div>${locked}</div>`,
    { status: gone ? 410 : 200, script: "/gate.js", css: `
.gate{display:grid;gap:8px;max-width:420px;margin-top:32px}.gate label{font-weight:500}.gate .btn{margin-top:8px;justify-self:start}
.gate input{height:48px;padding:0 16px;border-radius:14px;border:1px solid #ffffff33;background:#151515;color:#efefef;font:inherit}
.gerr{color:#ff8b84;margin-top:4px}.gnote{margin-top:20px;max-width:46ch}
.lock{display:grid;place-items:center;aspect-ratio:16/9;border-radius:20px;border:1px solid #ffffff1f;background:radial-gradient(90% 120% at 100% 0%,rgba(var(--accent-rgb,124,92,255),.22),transparent 60%),#151515}
.lock svg{width:84px;height:84px;fill:none;stroke:var(--ec-link,#a996ff);stroke-width:1.2;stroke-linecap:round;stroke-linejoin:round}
@media(max-width:900px){.lock{display:none}}` });
}

const REPORT_CSS = `
.rp{display:grid;grid-template-columns:minmax(0,7fr) minmax(0,5fr);gap:40px 64px;align-items:start}
.rp h1{font-size:clamp(34px,2vw + 22px,48px)}
fieldset{border:0;padding:0;min-width:0}legend,.lb{display:block;padding:0;font-size:16px;font-weight:500}
.lb{margin-top:28px}.lb small,.hint{font-size:14px;font-weight:400;color:#c4c4c4}
form{margin-top:32px}
.rs{display:grid;grid-template-columns:1fr 1fr;gap:10px;margin-top:12px}
.r{display:flex;align-items:center;gap:12px;min-height:52px;padding:0 16px;border-radius:14px;border:1px solid #ffffff1f;background:#151515;cursor:pointer;transition:border-color .15s,background .15s}
.r:hover{border-color:#ffffff4d}.r:has(:checked){border-color:var(--p-accent,#7c5cff);background:rgba(var(--accent-rgb,124,92,255),.14)}
.r input{appearance:none;width:20px;height:20px;margin:0;flex:none;border-radius:50%;border:2px solid #8c8c8c;transition:border-color .15s,border-width .15s}.r input:checked{border:6px solid #8e74ff}
.r:has(:focus-visible){outline:2px solid var(--ec-link,#a996ff);outline-offset:2px}.r input:focus-visible{outline:none}
textarea,input[type=email]{display:block;width:100%;margin-top:10px;padding:13px 16px;font:inherit;color:#efefef;background:#151515;border:1px solid #ffffff1f;border-radius:14px}
textarea{min-height:120px;resize:vertical}textarea:hover,input[type=email]:hover{border-color:#ffffff4d}textarea:focus,input[type=email]:focus{outline:2px solid var(--p-accent,#7c5cff);outline-offset:-1px}
::placeholder{color:#8c8c8c}
form .btn{margin-top:28px}
.what{overflow:hidden;padding:0}.what .q{font-weight:400;white-space:pre-wrap;overflow-wrap:anywhere}.what .pic{aspect-ratio:16/9;background:linear-gradient(135deg,rgba(var(--accent-rgb,124,92,255),.20),#1e1e23);display:grid;place-items:center}.what .pic img{width:100%;height:100%;object-fit:cover;display:block}
.what .pic.av img,.what .pic.av b{width:112px;height:112px;border-radius:50%}.what .pic.av b{display:grid;place-items:center;font-size:44px;font-weight:500;color:#fff}.what .pic.av b:not(:has(*)){display:block;text-align:center;align-content:center;text-box:trim-both cap alphabetic}
.what .t{padding:20px 24px}.what strong{display:block;font-weight:500;font-size:17px;overflow-wrap:anywhere}.what small{font-size:14px;color:#c4c4c4}
.side{display:grid;gap:24px}
@media(max-width:900px){.rp{grid-template-columns:minmax(0,1fr)}}
@media(max-width:560px){.rs{grid-template-columns:1fr}form .btn{width:100%}}`;

/// t = reportTarget's answer, reasons = [key, text]
export function reportForm(kind, target, t, reasons) {
  const pic = t.thumb ? `<div class="pic"><img src="${esc(t.thumb)}" alt=""></div>`
    : t.kind === "profile" ? `<div class="pic av">${t.avatar ? `<img src="${esc(t.avatar)}" alt="">` : `<b style="background:${esc(t.color || "#7c5cff")}">${esc(t.name[0].toUpperCase())}</b>`}</div>` : "";
  return shell(`Report ${t.what}`, `<div class="rp"><div><h1>Report ${t.what}</h1>
<form method="post" action="/report"><input type="hidden" name="kind" value="${kind}"><input type="hidden" name="target" value="${esc(target)}">
<fieldset><legend>What's wrong with it?</legend><div class="rs">${reasons.map(([k, v], i) => `<label class="r"><input type="radio" name="reason" value="${k}"${i ? "" : " required"}>${esc(v)}</label>`).join("")}</div></fieldset>
<label class="lb" for="details">Details <small>(optional)</small></label><textarea id="details" name="details" maxlength="1000" placeholder="For example: this is my clip, posted without asking"></textarea>
<label class="lb" for="contact">Your email <small>(optional, only if you want an answer)</small></label><input type="email" id="contact" name="contact" maxlength="200" autocomplete="email">
<button class="btn p" type="submit">Send the report</button></form></div>
<aside class="side"><div class="card what">${pic}<div class="t"><strong${t.kind === "comment" ? ' class="q"' : ""}>${esc(t.name)}</strong><small><a href="${esc(t.back)}">Back to ${t.what}</a></small></div></div>
<div class="card"><h2>What happens with a report</h2>${STEPS([
    "Only Echo's moderators read reports.",
    `They look at ${t.what} and take it down when it's against the <a href="/guidelines">guidelines</a>.`,
    "Want an answer? Leave your email in the form."])}</div></aside></div>`, { css: REPORT_CSS });
}

/// What the report page says afterwards (sent, couldn't send, too many).
export const reportResult = (title, text, list, status = 200) => messageHtml(title, text, list, status);
