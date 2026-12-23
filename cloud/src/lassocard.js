// The big card a Lasso link gets in Discord (as linkcard.js for Echo's clips): a strip with the picture's size and Lasso's rope, the
// screenshot and two buttons. The og: tags stay under it for everything that doesn't read the card.
// "off:link_card" on the admin page turns it off together with Echo's, "off:lasso_card" only this one.
import { flagsFor } from "./switches.js";
import { CARD_MAX, plain } from "./linkcard.js";
import { lettersOf, line } from "./namestrip.js";
import { png } from "./glow.js";

const EDGE = 0x128a71, SITE = "https://sonela.app/lasso";
/// goes up when the drawing changes, so Discord asks for it again
const LOOK = 1;

/// the strip's address: only the picture's size decides how it looks
export const stripPath = (w, h) => `/s/strip/${w > 0 && h > 0 && w < 1e5 && h < 1e5 ? `${Math.round(w)}x${Math.round(h)}` : "shot"}.png?v=${LOOK}`;

/// c = { title, picture, page, strip }; a picture without a name of its own has "Screenshot" on the strip already
export function lassoCard(c) {
  const button = (label, url) => ({ type: 2, style: 5, label, url }), name = plain(c.title, 120);
  return { component: { type: 17, accent_color: EDGE, components: [
    { type: 12, items: [{ media: { url: c.strip } }] },
    ...(name && name !== "Screenshot" ? [{ type: 10, content: `### ${name}` }] : []),
    { type: 12, items: [{ media: { url: c.picture } }] },
    { type: 1, components: [button("Open full size", c.page), button("Get Lasso", SITE)] },
  ] } };
}

/// the tag for the page's head; "" = the card from before. A view-once picture or one behind a password never shows in a card
export async function lassoTag(env, row, o) {
  try {
    if (row.once || row.gate) return "";
    const off = await flagsFor(env, "site");
    if (off.includes("off:link_card") || off.includes("off:lasso_card")) return "";
    const s = JSON.stringify(lassoCard({ title: row.title, picture: o.picture, page: o.page, strip: o.origin + stripPath(row.w, row.h) })).replace(/</g, "\\u003c");
    return new TextEncoder().encode(s).length <= CARD_MAX ? `<script id="discord:component-embed" type="application/json">${s}</script>` : "";
  } catch (e) {
    console.log("lasso card:", e && e.message);
    return "";
  }
}

const STOPS = [[0, [0x15, 0x19, 0x1b]], [0.45, [0x12, 0x26, 0x24]], [0.82, [0x0f, 0x6e, 0x5f]], [1, [0x17, 0xa3, 0x87]]];
/// dark on the left, Lasso's green and the big rope on the right; three bytes a pixel
export function lassoPixels(L, size, w, h) {
  const out = new Uint8Array(w * h * 3), cos = Math.sin(100 * Math.PI / 180), sin = -Math.cos(100 * Math.PI / 180), long = w * cos + h * sin;
  for (let y = 0, o = 0; y < h; y++) for (let x = 0; x < w; x++, o += 3) {
    const t = Math.min(1, Math.max(0, ((x + 0.5) * cos + (y + 0.5) * sin) / long)), i = t < 0.45 ? 0 : t < 0.82 ? 1 : 2, [t0, a] = STOPS[i], [t1, b] = STOPS[i + 1];
    const n = ((x * 7 + y * 13 + ((x * y) & 15)) & 15) / 16;   // a little noise against stripes, as in glow.js
    for (let j = 0; j < 3; j++) out[o + j] = a[j] + (b[j] - a[j]) * (t - t0) / (t1 - t0) + n;
  }
  const put = (x, y, k) => { if (k <= 0 || x < 0 || y < 0 || x >= w || y >= h) return; const o = (y * w + x) * 3; for (let j = 0; j < 3; j++) out[o + j] += (255 - out[o + j]) * k; };
  const [rw, rh, at] = L.lasso;
  for (let y = 0; y < rh; y++) for (let x = 0; x < rw; x++) put(w - rw + x, y, L.px[at + y * rw + x] / 255 * 0.92);
  const text = (words, scale, base, k) => { const l = line(L, words, scale), top = Math.round(base - l.base); for (let j = 0; j < l.h; j++) for (let i = 0; i < l.w; i++) put(40 + i, top + j, l.m[j * l.w + i] / 255 * k); };
  text("Screenshot", 0.54, size ? 106 : 129, 1);
  if (size) text(size.replace("x", " × "), 0.31, 151, 0.72);
  return out;
}

/// GET /s/strip/<w>x<h>.png or /s/strip/shot.png, open to everyone: nothing of the picture is in it, so it's kept for good once drawn
export async function lassoStrip(req, env, size, [w, h], origin) {
  const cache = globalThis.caches && caches.default, key = `${origin}/s/strip/${size || "shot"}.png?k=${LOOK}`;
  const headers = { "content-type": "image/png", "cache-control": "public, max-age=31536000, immutable", "x-content-type-options": "nosniff" };
  const had = cache && await cache.match(key);
  if (had) return new Response(req.method === "HEAD" ? null : had.body, { headers });
  const file = await (await png(lassoPixels(await lettersOf(env, "https://echoclip.link"), size, w, h), w, h)).arrayBuffer();
  if (cache) await cache.put(key, new Response(file, { headers }));
  return new Response(req.method === "HEAD" ? null : file, { headers });
}
