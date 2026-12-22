// The strip on top of a share link's Discord card (linkcard.js) for a profile without a banner of its own: the round picture, the name, the
// person's colours behind them and Echo's logo, drawn as a PNG because the card can't show those side by side by itself. The letters
// and the logo are pixels from site/card-letters.bin (made by tools/card-letters.py).
import { png } from "./glow.js";
import { readJpeg } from "./jpeg.js";

const BASE = [0x16, 0x16, 0x1a], WHITE = [255, 255, 255];
const FACE = 124, RING = 5, LEFT = 40, GAP = 34, RIGHT = 40, SMALLEST = 0.6;
/// goes up when the drawing changes, so every address changes with it
const LOOK = 1;

const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const mix = (a, b, k) => a.map((v, i) => v + (b[i] - v) * k);
const words = (s) => String(s || "").normalize("NFC").replace(/[\s\u200b-\u200f\u2028-\u202e\u2060-\u2069\ufe0f\ufeff]+/g, " ").trim();

let kept = null;
/// the letters and the logo, read once per Worker
export async function lettersOf(env, origin) {
  if (kept) return kept;
  const r = await env.ASSETS.fetch(new Request(`${origin}/card-letters.bin`));
  if (!r.ok) throw new Error(`card letters ${r.status}`);
  return (kept = await unpack(await r.arrayBuffer()));
}
export async function unpack(file) {
  const b = new Uint8Array(await new Response(new Blob([file]).stream().pipeThrough(new DecompressionStream("gzip"))).arrayBuffer());
  const n = new DataView(b.buffer).getUint32(0);
  return { ...JSON.parse(new TextDecoder().decode(b.subarray(4, 4 + n))), px: b.subarray(4 + n) };
}

/// can this name be drawn? Emoji and letters the font doesn't have can't; those cards keep the plain glow and the name as text
export const canDraw = (L, name) => { const t = words(name); return !!t && [...t].every((c) => L.letters[c]); };
/// changes with everything the strip shows, for its address
export function stripKey(name, color, color2, avatar) {
  let h = 0x811c9dc5;
  for (const c of [LOOK, words(name), color, color2, avatar || 0].join("\n")) h = Math.imul(h ^ c.codePointAt(0), 0x01000193) >>> 0;
  return h.toString(36);
}

/// the colours: light at the top left, full, then the second one (or the same one) going dark to the right
function back(color, color2, w, h) {
  const a = rgb(color), b = rgb(color2 || color);
  const stops = [[0, mix(a, WHITE, 0.12)], [0.38, mix(a, BASE, 0.38)], [0.78, mix(b, BASE, 0.62)], [1, mix(b, BASE, 0.8)]];
  const out = new Uint8Array(w * h * 3);
  for (let y = 0, o = 0; y < h; y++) {
    const dy = ((y + 0.5) / h / 2.2) ** 2;
    for (let x = 0; x < w; x++, o += 3) {
      const t = Math.min(1, Math.sqrt(((x + 0.5) / w / 1.2) ** 2 + dy));
      const i = t < 0.38 ? 0 : t < 0.78 ? 1 : 2, [t0, c0] = stops[i], [t1, c1] = stops[i + 1], k = (t - t0) / (t1 - t0);
      const n = ((x * 7 + y * 13 + ((x * y) & 15)) & 15) / 16;   // a little noise against stripes, as in glow.js
      for (let j = 0; j < 3; j++) out[o + j] = c0[j] + (c1[j] - c0[j]) * k + n;
    }
  }
  return out;
}

/// one line of text as a mask, `size` times the baked size: { w, h, base, m, size }
export function line(L, text, size) {
  const track = -0.03 * L.size, glyphs = [];
  let pen = 0, top = 0, low = 0, right = 0;
  for (const c of text) {
    const [adv, x, y, w, h, at] = L.letters[c];
    glyphs.push([Math.round(pen + x), y, w, h, at]);
    top = Math.min(top, y); low = Math.max(low, y + h); right = Math.max(right, Math.round(pen + x) + w);
    pen += adv + track;
  }
  const shift = Math.max(0, -Math.min(0, ...glyphs.map((g) => g[0]))), W = right + shift, H = low - top, m = new Uint8Array(W * H);
  for (const [x, y, w, h, at] of glyphs) for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) {
    const o = (y - top + j) * W + x + shift + i; m[o] = Math.max(m[o], L.px[at + j * w + i]);
  }
  if (size === 1) return { w: W, h: H, base: -top, m, size };
  const s = shrink(m, W, H, 1, Math.max(1, Math.round(W * size)), Math.max(1, Math.round(H * size)));
  return { w: s.w, h: s.h, base: -top * size, m: s.px, size };
}
/// a picture made smaller, every new pixel the average of the ones under it (a small one can also grow)
function shrink(px, w, h, n, W, H) {
  const mid = new Float32Array(W * h * n), out = new Uint8ClampedArray(W * H * n);
  const parts = (from, to) => Array.from({ length: to }, (_, i) => {
    const a = (i * from) / to, b = ((i + 1) * from) / to, list = [];
    for (let k = Math.floor(a); k < Math.min(from, Math.ceil(b)); k++) list.push([k, (Math.min(b, k + 1) - Math.max(a, k)) / (b - a)]);
    return list;
  });
  const px1 = parts(w, W), py1 = parts(h, H);
  for (let y = 0; y < h; y++) for (let x = 0; x < W; x++) for (const [k, f] of px1[x]) for (let c = 0; c < n; c++) mid[(y * W + x) * n + c] += px[(y * w + k) * n + c] * f;
  for (let y = 0; y < H; y++) for (let i = 0; i < W * n; i++) { let s = 0; for (const [k, f] of py1[y]) s += mid[k * W * n + i] * f; out[y * W * n + i] = s; }
  return { w: W, h: H, px: out };
}
/// the name in the room there is: smaller down to 60 %, then cut with an ellipsis
export function fitName(L, name, room) {
  let t = [...words(name)];
  const wide = (s) => line(L, s, 1).w;
  const full = wide(t.join(""));
  if (full <= room) return line(L, t.join(""), 1);
  if (full * SMALLEST <= room) return line(L, t.join(""), room / full);
  while (t.length > 1 && wide(t.join("").trimEnd() + "…") * SMALLEST > room) t = t.slice(0, -1);
  return line(L, t.join("").trimEnd() + "…", SMALLEST);
}

/// p = { name, color, color2, face: the profile picture's JPEG bytes or null }; three bytes a pixel
export function stripPixels(L, p, w, h) {
  const out = back(p.color, p.color2, w, h);
  const put = (x, y, c, k) => { if (k <= 0 || x < 0 || y < 0 || x >= w || y >= h) return; const o = (y * w + x) * 3; for (let j = 0; j < 3; j++) out[o + j] += (c[j] - out[o + j]) * k; };
  const text = (l, x, base, c = WHITE) => { for (let j = 0; j < l.h; j++) for (let i = 0; i < l.w; i++) put(Math.round(x) + i, Math.round(base - l.base) + j, c, l.m[j * l.w + i] / 255); };
  // the picture in its ring; without one the first letter on the darker colour, like on the page
  const pic = p.face && readJpeg(p.face), side = pic && Math.min(pic.w, pic.h), r = FACE / 2, cx = LEFT + r, cy = h / 2;
  let img = null;
  if (pic) {
    const cut = new Uint8Array(side * side * 3), x0 = (pic.w - side) >> 1, y0 = (pic.h - side) >> 1;
    for (let y = 0; y < side; y++) cut.set(pic.px.subarray(((y + y0) * pic.w + x0) * 3, ((y + y0) * pic.w + x0 + side) * 3), y * side * 3);
    img = shrink(cut, side, side, 3, FACE, FACE).px;
  }
  const plain = mix(rgb(p.color), BASE, 0.45);
  for (let y = -RING - 1; y <= FACE + RING; y++) for (let x = -RING - 1; x <= FACE + RING; x++) {
    const d = Math.hypot(x + 0.5 - r, y + 0.5 - r), X = LEFT + x, Y = Math.round(cy - r) + y;
    put(X, Y, WHITE, 0.85 * Math.min(1, Math.max(0, r + RING - d + 0.5)));
    const o = (y * FACE + x) * 3;
    if (d < r + 0.5) put(X, Y, img && x >= 0 && y >= 0 && x < FACE && y < FACE ? [img[o], img[o + 1], img[o + 2]] : plain, Math.min(1, r - d + 0.5));
  }
  if (!img) { const first = [...words(p.name)][0].toUpperCase(), l = line(L, L.letters[first] ? first : [...words(p.name)][0], 0.72); text(l, cx - l.w / 2, cy + (L.cap * 0.72) / 2); }
  // the logo sits in the middle of its picture, with a glow around it
  const [size, at] = L.logo, lx = w - RIGHT - Math.round(size * 0.9), ly = Math.round((h - size) / 2);
  for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) { const o = at + (y * size + x) * 4; put(lx + x, ly + y, [L.px[o], L.px[o + 1], L.px[o + 2]], L.px[o + 3] / 255); }
  const x0 = LEFT + FACE + GAP, l = fitName(L, p.name, lx - x0 - 14);
  text(l, x0, cy + (L.cap * l.size) / 2);
  return out;
}

/// GET /u/<handle>/card.png, open to everyone like the page itself; drawn once per look (not per address, so asking with other ?v= costs nothing) and kept.
/// lib = { perks, cleanColor }
export async function nameStrip(req, env, handle, lib, [w, h]) {
  const none = () => new Response("not found", { status: 404 }), prof = await env.DB.prepare("SELECT * FROM profiles WHERE handle = ?").bind(handle).first();
  if (!prof) return none();
  const origin = new URL(req.url).origin, L = await lettersOf(env, origin), name = prof.name || prof.handle;
  if (!canDraw(L, name)) return none();
  const owner = prof.color2 && await env.DB.prepare("SELECT id, email, polar_sub, sub_cents, plan_until FROM users WHERE id = ?").bind(prof.user_id).first();
  const color = lib.cleanColor(prof.color), color2 = owner && (await lib.perks(env, owner)) ? lib.cleanColor(prof.color2) : "";
  const cache = globalThis.caches && caches.default, key = `${origin}/u/${handle}/card.png?k=${stripKey(name, color, color2, prof.avatar)}`;
  const headers = { "content-type": "image/png", "cache-control": "public, max-age=86400", "x-content-type-options": "nosniff" };
  const had = cache && await cache.match(key);
  if (had) return new Response(req.method === "HEAD" ? null : had.body, { headers });
  const o = prof.avatar ? await env.BUCKET.get(`avatars/${prof.user_id}.jpg`) : null;
  const px = stripPixels(L, { name, color, color2, face: o && new Uint8Array(await o.arrayBuffer()) }, w, h), file = await (await png(px, w, h)).arrayBuffer();
  if (cache) await cache.put(key, new Response(file, { headers }));
  return new Response(req.method === "HEAD" ? null : file, { headers });
}
