// What somebody gets when the server itself failed (a page that threw an error). A browser that asked for a page gets a
// small page that tries again by itself once; Echo, the site's own scripts and everything that isn't a page view get the
// short JSON they have always got. Nothing here asks the database: that is most often what just failed.
import { shell } from "./pages.js";

export const TROUBLE = "Echo Cloud had a problem - try again";
const LASSO = /(^|\.)sonela\.app$/;   // Lasso's picture links live there, without Echo's header

/// did a person's browser ask for a page? fetch() in a script, Echo and video players don't ask for text/html
export const wantsPage = (req) => req.method === "GET" && (req.headers.get("accept") || "").includes("text/html");

/// The page's script: once more after about a second and a half. The time is written down under the page's address first,
/// so a page that fails again within a minute waits for a press instead of loading over and over; without a place to
/// write (storage switched off) it never loads by itself.
export const AGAIN = `(function(){var k="echo_again:"+location.pathname+location.search,l=document.getElementById("again");
document.getElementById("retry").onclick=function(e){e.preventDefault();location.reload()};
try{var t=Number(sessionStorage.getItem(k))||0,n=Date.now();if(n-t<60000)return;sessionStorage.setItem(k,String(n));if(sessionStorage.getItem(k)!==String(n))return}catch(e){return}
l.hidden=false;setTimeout(function(){location.reload()},1300+Math.random()*500)})();`;

const nonceOf = () => btoa(String.fromCharCode(...crypto.getRandomValues(new Uint8Array(16))));
// the empty address is this page: the button works without the script too
const BUTTON = '<a class="btn p" id="retry" href="">Try again</a>';
const WORDS = "That's on our side, not yours. It is usually over in a moment.", SOON = '<p class="fine" id="again" role="status" hidden>Trying again…</p>';

function lassoPage(nonce) {
  return new Response(`<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="robots" content="noindex"><title>Couldn't load this - Sonela Lasso</title>
<style>body{margin:0;min-height:100vh;display:grid;place-items:center;background:#0a0a0a;color:#efefef;font:16px/1.5 system-ui,-apple-system,"Segoe UI",sans-serif;text-align:center}
main{padding:24px}a{color:#36c9a8}h1{font-weight:500;font-size:24px;margin:0 0 8px}p{color:#a3a3a3;margin:0 0 8px}</style></head>
<body><main><h1>Couldn't load this right now.</h1><p>${WORDS}</p><p><a id="retry" href="">Try again</a></p>${SOON}</main><script nonce="${nonce}">${AGAIN}</script></body></html>`, { status: 503, headers: {
    "content-type": "text/html; charset=utf-8", "cache-control": "no-store", "x-robots-tag": "noindex", "x-content-type-options": "nosniff", "referrer-policy": "same-origin",
    "content-security-policy": `default-src 'none'; script-src 'nonce-${nonce}'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'` } });
}

export function trouble(req) {
  if (!wantsPage(req)) return new Response(JSON.stringify({ error: TROUBLE }), { status: 500, headers: { "content-type": "application/json", "cache-control": "no-store" } });
  const nonce = nonceOf();
  const r = LASSO.test(new URL(req.url).hostname) ? lassoPage(nonce)
    : shell("Couldn't load this page", `<div><h1>Couldn't load this page</h1><p class="lead">${WORDS}</p><div class="acts">${BUTTON}<a class="btn s" href="/">Echo's front page</a></div>${SOON}</div>`,
      { status: 503, inline: { nonce, code: AGAIN }, css: "#again{margin-top:20px}" });
  r.headers.set("retry-after", "2");
  return r;
}
