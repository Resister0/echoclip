// The glow at the top of a profile without a banner, as a picture: the big card of a share link in Discord (linkcard.js) can only show
// pictures. The same two lights in the person's colours as on the page (`.banner` in profilepage.js, --ban1 / --ban2 in theme.js).
const BASE = [0x16, 0x16, 0x1a];   // the page's dark behind the lights
const FAR = 0.7;                   // where a light ends, as a share of its size

const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
/// "66bce1-f0192e" for the address; "" for the second when there is none
export const glowPath = (color, color2) => `/glow/${[color, color2].filter(Boolean).map((c) => c.slice(1).toLowerCase()).join("-")}.png`;

/// the picture's pixels, three bytes each
export function glowPixels(color, color2, w, h) {
  // [middle x, middle y, reach x, reach y, strength, colour], the lower one first
  const lights = [[0.92, 1.2, 0.6, 1.3, color2 ? 0xb3 / 255 : 0x66 / 255, rgb(color2 || color)], [0.2, 0, 0.6, 1.3, 0.8, rgb(color)]]
    .map(([x, y, rx, ry, a, c]) => [Float64Array.from({ length: w }, (_, i) => (((i + 0.5) / w - x) / rx) ** 2), Float64Array.from({ length: h }, (_, i) => (((i + 0.5) / h - y) / ry) ** 2), a, c]);
  const out = new Uint8Array(w * h * 3);
  for (let y = 0, o = 0; y < h; y++) for (let x = 0; x < w; x++, o += 3) {
    let r = BASE[0], g = BASE[1], b = BASE[2];
    for (const [dx, dy, a, c] of lights) {
      const k = a * (1 - Math.sqrt(dx[x] + dy[y]) / FAR);
      if (k > 0) { r += (c[0] - r) * k; g += (c[1] - g) * k; b += (c[2] - b) * k; }
    }
    // a little noise, or the slow change from one shade to the next shows as stripes
    const n = ((x * 7 + y * 13 + ((x * y) & 15)) & 15) / 16;
    out[o] = r + n; out[o + 1] = g + n; out[o + 2] = b + n;
  }
  return out;
}

const CRC = Uint32Array.from({ length: 256 }, (_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
function chunk(tag, data) {
  const b = new Uint8Array(data.length + 12), v = new DataView(b.buffer);
  v.setUint32(0, data.length);
  b.set([...tag].map((c) => c.charCodeAt(0)), 4);
  b.set(data, 8);
  let c = 0xffffffff;
  for (let i = 4; i < data.length + 8; i++) c = CRC[(c ^ b[i]) & 255] ^ (c >>> 8);
  v.setUint32(data.length + 8, (c ^ 0xffffffff) >>> 0);
  return b;
}
/// a PNG of those pixels; each byte is kept as the difference to the pixel before, which packs much smaller
export async function png(px, w, h) {
  const raw = new Uint8Array((w * 3 + 1) * h);
  for (let y = 0, o = 0; y < h; y++) {
    raw[o++] = 1;
    for (let x = 0, p = y * w * 3; x < w * 3; x++, p++) raw[o++] = px[p] - (x < 3 ? 0 : px[p - 3]);
  }
  const packed = new Uint8Array(await new Response(new Blob([raw]).stream().pipeThrough(new CompressionStream("deflate"))).arrayBuffer());
  const head = new Uint8Array(13), v = new DataView(head.buffer);
  v.setUint32(0, w); v.setUint32(4, h); head.set([8, 2, 0, 0, 0], 8);
  return new Blob([new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", head), chunk("IDAT", packed), chunk("IEND", new Uint8Array())]);
}

/// GET /glow/<colour>[-<colour>].png, open to everyone: only the colours in the address decide it, so it's kept for good once drawn
export async function glowFile(req, name, [w, h]) {
  const m = /^([0-9a-f]{6})(?:-([0-9a-f]{6}))?$/.exec(name);
  if (!m) return new Response("not found", { status: 404 });
  const cache = globalThis.caches && caches.default, key = new URL(req.url).origin + `/glow/${name}.png`;
  const had = cache && await cache.match(key);
  if (had) return req.method === "HEAD" ? new Response(null, { headers: had.headers }) : had;
  const file = await (await png(glowPixels(`#${m[1]}`, m[2] && `#${m[2]}`, w, h), w, h)).arrayBuffer();
  const headers = { "content-type": "image/png", "content-length": String(file.byteLength), "cache-control": "public, max-age=31536000, immutable", "x-content-type-options": "nosniff" };
  if (cache) await cache.put(key, new Response(file, { headers }));
  return new Response(req.method === "HEAD" ? null : file, { headers });
}
