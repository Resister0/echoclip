// The page of an album (album.js), echoclip.link/a/<id>: its name, who made it, and the clips as cards like on the Community
// page. The page is the same for everybody; what somebody may do on it comes from album.js in the browser once it knows who is there.
import { ALBUM_ID, albumClips, albumEnter, albumName, albumOpened, albumRow } from "./album.js";
import { CARD_CSS, clipCard, esc, many, nm } from "./clipcard.js";
import { clipsCard, isDiscord } from "./linkpages.js";
import { suspension } from "./mod.js";
import { messageHtml, shell } from "./pages.js";
import { FOOTER, HEAD, HEADER } from "./site-shell.js";

export const ALBUM_PATH = new RegExp(`^/a/(${ALBUM_ID})(/open)?/?$`);
const WHY = { wrong: "That isn't the password.", slow: "Too many tries. Wait an hour and try again." };
const gone = () => messageHtml("This album is gone", "Whoever made it deleted it, or it was taken down.", [["See what Echo does", "/"], ["Community clips", "/clips"]], 404);

const gate = (id, why) => shell("A private album", `<div class="one"><h1>A private album</h1><p class="lead">Whoever sent it to you gave it a password.</p>
<form class="gate" method="post" action="/a/${esc(id)}/open"><label for="pw">Password</label><input id="pw" name="pw" type="password" maxlength="64" autocomplete="off" required autofocus>
<button class="btn p" type="submit">Open the album</button>${WHY[why] ? `<p class="gerr" role="alert">${WHY[why]}</p>` : ""}</form></div>`, { css: `
.one{max-width:560px}.gate{display:grid;gap:8px;max-width:420px;margin-top:32px}.gate label{font-weight:500}.gate .btn{margin-top:8px;justify-self:start}
.gate input{height:48px;padding:0 16px;border-radius:14px;border:1px solid #ffffff33;background:#151515;color:#efefef;font:inherit}.gerr{color:#ff8b84;margin-top:4px}` });

const CSS = `
main.al{--pc:var(--p-accent,#7c5cff);position:relative;isolation:isolate;padding:128px 0 72px;color:#efefef}
.al-bk{position:absolute;z-index:-1;inset:0 0 auto;height:620px;overflow:hidden;pointer-events:none;-webkit-mask-image:linear-gradient(#000,transparent);mask-image:linear-gradient(#000,transparent)}.al-bk img{width:100%;height:100%;object-fit:cover;filter:blur(26px) brightness(.5) saturate(1.15);transform:scale(1.12)}
.al-top{display:flex;flex-wrap:wrap;align-items:end;justify-content:space-between;gap:24px 40px}.al-top>div:first-child{min-width:0;flex:1 1 420px}
.al h1{margin:0;font-size:clamp(32px,2.4vw + 20px,44px);font-weight:500;letter-spacing:-.03em;line-height:1.1;overflow-wrap:anywhere;text-wrap:balance}
.al-by{margin:12px 0 0;color:#c4c4c4;font-size:16px}.al-by a{color:#efefef;text-decoration:none;font-weight:500}.al-by a:hover{text-decoration:underline;text-underline-offset:3px}
.al-go{display:flex;flex-wrap:wrap;gap:10px}
.al-b{display:inline-flex;align-items:center;justify-content:center;gap:8px;min-height:44px;padding:0 22px;border:0;border-radius:999px;background:var(--p-action,#4c57f6);color:#fff;font-family:inherit;font-size:16px;font-weight:500;line-height:1;text-decoration:none;cursor:pointer;transition:background-color .15s ease}.al-b:hover{background:color-mix(in srgb,var(--p-action,#4c57f6) 91%,#fff);color:#fff}
.al-b.s{background:#ffffff14;color:#efefef}.al-b.s:hover{background:#ffffff24}.al-b svg{width:18px;height:18px;fill:none;stroke:currentColor;stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round}.al-b[hidden]{display:none}
.al-head{display:block;width:100%;aspect-ratio:4/1;min-height:160px;object-fit:cover;border-radius:20px;margin:0 0 28px;box-shadow:0 0 0 1px #ffffff1f}
.al-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(280px,100%),1fr));gap:32px 20px;margin-top:36px}
.al-c{position:relative;min-width:0}.al-x{position:absolute;right:8px;top:8px;z-index:2;display:grid;place-items:center;width:36px;height:36px;padding:0;border:0;border-radius:10px;background:#0a0a0acc;color:#efefef;cursor:pointer;opacity:0;transition:opacity .12s,background-color .12s}
.al-c:hover .al-x,.al-x:focus-visible{opacity:1}.al-x:hover{background:#2a2a2e}.al-x svg{width:18px;height:18px;fill:none;stroke:currentColor;stroke-width:2;stroke-linecap:round}@media(hover:none){.al-x{opacity:1}}
.al-none{margin-top:36px;padding:40px 32px;border-radius:20px;border:1px dashed #ffffff2b;color:#c4c4c4;max-width:720px}.al-none p{margin:0}
.al-note{margin:48px 0 0;color:#a3a3a3;font-size:14px}.al-note a{color:#c4c4c4}
@media(max-width:640px){main.al{padding-top:96px}.al-go{width:100%}.al-go .al-b{flex:1;white-space:nowrap}.al-go [data-a=add]{flex:1 0 100%}}`;
const PLUS = "M12 5v14M5 12h14", LINK = "M10 14a4 4 0 0 0 5.66 0l3-3a4 4 0 0 0-5.66-5.66l-1 1 M14 10a4 4 0 0 0-5.66 0l-3 3a4 4 0 0 0 5.66 5.66l1-1", PEN = "M4 20h4L19 9l-4-4L4 16z M14 6l4 4";
const ic = (d) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg>`;

export async function albumPage(req, env, id) {
  const a = await albumRow(env, id), u = new URL(req.url);
  if (!a || a.hidden || (await suspension(env, a.user_id))) return gone();
  if (!(await albumOpened(req, a))) return gate(a.id, u.searchParams.get("no") || "");
  const [clips, by] = await Promise.all([albumClips(env, a.id), env.DB.prepare("SELECT * FROM profiles WHERE user_id = ?").bind(a.user_id).first()]);
  const name = albumName(a), people = new Set(clips.map((c) => c.by_id)).size;
  const line = clips.length ? `${many(clips.length, "clip", "clips")}${people > 1 ? ` from ${people} people` : ""}` : "No clips yet";
  const top = clips.find((c) => c.id === a.head && c.thumb), pic = top || clips.find((c) => c.thumb), at = `${u.origin}/a/${a.id}`;
  // a password: the page isn't kept anywhere, and a preview in a chat never gets here
  const og = `<meta property="og:site_name" content="Echo"><meta property="og:type" content="website"><meta property="og:url" content="${esc(at)}"><meta property="og:title" content="${esc(name)}"><meta property="og:description" content="${esc(line)}">
<meta property="og:image" content="${pic ? `${u.origin}/s/${esc(pic.id)}.jpg` : `${u.origin}/og-card.jpg?v=4`}"><meta name="twitter:card" content="summary_large_image">${isDiscord(req) ? await clipsCard(env, u.origin, { title: name, line, rows: clips, path: `/a/${a.id}` }) : ""}`;
  const main = `${pic ? `<div class="al-bk" aria-hidden="true"><img src="/s/${esc(pic.id)}.jpg" alt=""></div>` : ""}<div class="wrap">
${top ? `<img class="al-head" src="/s/${esc(top.id)}.jpg" alt="">` : ""}<div class="al-top"><div><h1${a.name ? " data-raw" : ""}>${esc(name)}</h1><p class="al-by"><span>${line}</span>${by ? ` · <span>made by</span> <a data-raw href="/u/${esc(by.handle)}"${nm(by)}>${esc(by.name || by.handle)}</a>` : ""}</p></div>
<div class="al-go"><button class="al-b" type="button" data-a="add">${ic(PLUS)}Add your clips</button><button class="al-b s" type="button" data-a="copy">${ic(LINK)}Copy link</button><button class="al-b s" type="button" data-a="edit" hidden>${ic(PEN)}Edit</button></div></div>
${clips.length ? `<div class="al-grid">${clips.map((c) => `<div class="al-c" data-clip="${esc(c.id)}">${clipCard(c, !c.handle)}</div>`).join("")}</div>` : '<div class="al-none"><p>Nobody has added a clip yet. Press “Add your clips” and pick some of your share links.</p></div>'}
<p class="al-note">Only people with this link see the album. <a href="/report?a=${esc(a.id)}">Report it</a></p></div>`;
  const html = `<!doctype html>
<html lang="en" data-type="software" data-radius="round" data-ground="sage" data-buttons="arrow" data-motion><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>${esc(name)} - Echo</title><meta name="description" content="${esc(line)}"><meta name="robots" content="noindex"><meta name="theme-color" content="#7c5cff">
${og}
<link rel="icon" href="/favicon.svg?v=3" type="image/svg+xml">
${HEAD}
<script src="/say.js"></script>
<style>${CARD_CSS}${CSS}</style></head><body>
${HEADER.replace(' aria-current="page"', "")}
<main id="top" class="al" data-album="${esc(a.id)}">${main}</main>
${FOOTER}
<script src="/ask.js" defer></script><script src="/clips.js" defer></script><script src="/namecard.js" defer></script><script src="/album.js" defer></script></body></html>`;
  return new Response(req.method === "HEAD" ? null : html, { headers: { "content-type": "text/html; charset=utf-8", "cache-control": "private, no-store", "x-content-type-options": "nosniff", "x-robots-tag": "noindex",
    "content-security-policy": "default-src 'none'; script-src 'self' 'sha256-ixmgL8FRSqbaZ57vH9PG6ncXs4GVVUtMnUxtOdfhEv4='; connect-src 'self'; media-src 'self'; img-src 'self' data: blob:; font-src 'self' data:; style-src 'self' 'unsafe-inline'; manifest-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
    "referrer-policy": "strict-origin-when-cross-origin" } });
}

/// The password form's answer: in, or back with what was wrong
export async function albumDoor(req, env, id, { allow, netOf }) {
  let pw = "";
  try { pw = String((await req.formData()).get("pw") || ""); } catch { /* an empty form */ }
  const r = await albumEnter(env, allow, id, pw, netOf(req));
  return new Response(null, { status: 303, headers: { location: `/a/${id}${r.no && r.no !== "gone" ? `?no=${r.no}` : ""}`, "cache-control": "no-store", ...(r.cookie ? { "set-cookie": r.cookie } : {}) } });
}
