// Reads a JPEG into plain pixels, only what profile pictures are: baseline, grey or colour, 8 bits, up to 1024 px. Anything else (progressive,
// CMYK, a broken file) is null, and the caller draws the letter picture instead.
const ZIG = [0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63];
const COS = Float32Array.from({ length: 64 }, (_, i) => Math.cos(((2 * (i >> 3) + 1) * (i & 7) * Math.PI) / 16) * ((i & 7) ? 0.5 : Math.SQRT1_2 / 2));

/// a Huffman table as "bits read so far + code" -> value
function codes(counts, values) {
  const t = new Map();
  for (let len = 1, code = 0, k = 0; len <= 16; len++, code <<= 1) for (let i = 0; i < counts[len - 1]; i++) t.set((1 << len) | code++, values[k++]);
  return t;
}
function idct(c, out, at, stride) {
  const t = new Float32Array(64);
  for (let v = 0; v < 8; v++) for (let x = 0; x < 8; x++) { let s = 0; for (let u = 0; u < 8; u++) s += c[v * 8 + u] * COS[x * 8 + u]; t[v * 8 + x] = s; }
  for (let x = 0; x < 8; x++) for (let y = 0; y < 8; y++) { let s = 128; for (let v = 0; v < 8; v++) s += t[v * 8 + x] * COS[y * 8 + v]; out[at + y * stride + x] = s; }
}

/// { w, h, px } with three bytes a pixel, or null
export function readJpeg(b) {
  try { return read(b); } catch { return null; }
}
function read(b) {
  if (b[0] !== 0xff || b[1] !== 0xd8) return null;
  const q = [], dc = [], ac = [];
  let w = 0, h = 0, comps = [], every = 0, p = 2;
  for (;;) {
    if (b[p] !== 0xff) return null;
    const mark = b[p + 1], len = (b[p + 2] << 8) | b[p + 3], end = p + 2 + len;
    if (mark === 0xff) { p++; continue; }
    if (!(len >= 2) || end > b.length) return null;
    let i = p + 4;
    if (mark === 0xdb) while (i < end) { const id = b[i++], t = (q[id & 15] = new Uint16Array(64)); for (let k = 0; k < 64; k++) t[ZIG[k]] = id >> 4 ? (b[i++] << 8) | b[i++] : b[i++]; }
    else if (mark === 0xc4) while (i < end) { const id = b[i++], n = b.subarray(i, i + 16), sum = n.reduce((a, x) => a + x, 0); (id >> 4 ? ac : dc)[id & 15] = codes(n, b.subarray(i + 16, i + 16 + sum)); i += 16 + sum; }
    else if (mark === 0xdd) every = (b[i] << 8) | b[i + 1];
    else if (mark === 0xc0 || mark === 0xc1) {
      h = (b[i + 1] << 8) | b[i + 2]; w = (b[i + 3] << 8) | b[i + 4];
      if (b[i] !== 8 || !w || !h || w > 1024 || h > 1024 || ![1, 3].includes(b[i + 5])) return null;
      comps = Array.from({ length: b[i + 5] }, (_, k) => ({ id: b[i + 6 + k * 3], sx: b[i + 7 + k * 3] >> 4, sy: b[i + 7 + k * 3] & 15, q: b[i + 8 + k * 3], last: 0 }));
      if (comps.some((c) => !c.sx || !c.sy || c.sx > 4 || c.sy > 4)) return null;
    } else if (mark >= 0xc2 && mark <= 0xcf) return null;   // progressive and rarer kinds
    else if (mark === 0xda) {
      if (!comps.length || b[i] !== comps.length) return null;
      for (let k = 0; k < comps.length; k++) { const c = comps.find((x) => x.id === b[i + 1 + k * 2]), t = b[i + 2 + k * 2]; c.dc = dc[t >> 4]; c.ac = ac[t & 15]; }
      p = end;
      break;
    }
    p = end;
  }
  const mx = Math.max(...comps.map((c) => c.sx)), my = Math.max(...comps.map((c) => c.sy)), nx = Math.ceil(w / (8 * mx)), ny = Math.ceil(h / (8 * my));
  for (const c of comps) { c.stride = nx * c.sx * 8; c.px = new Uint8ClampedArray(c.stride * ny * c.sy * 8); }
  let hold = 0, left = 0;
  const bit = () => {
    if (!left) {
      if (p >= b.length) throw new Error("cut off");
      hold = b[p++]; left = 8;
      if (hold === 0xff) { if (b[p] === 0) p++; else throw new Error("ended early"); }
    }
    return (hold >> --left) & 1;
  };
  const next = (t) => { for (let code = 1, n = 0; n < 16; n++) { code = (code << 1) | bit(); const v = t.get(code); if (v !== undefined) return v; } throw new Error("bad code"); };
  const signed = (n) => { let v = 0; for (let k = 0; k < n; k++) v = (v << 1) | bit(); return n && v < 1 << (n - 1) ? v - (1 << n) + 1 : v; };
  const block = new Float32Array(64);
  for (let m = 0; m < nx * ny; m++) {
    if (every && m && m % every === 0) { left = 0; if (b[p] !== 0xff || (b[p + 1] & 0xf8) !== 0xd0) throw new Error("no restart"); p += 2; for (const c of comps) c.last = 0; }
    const X = m % nx, Y = (m / nx) | 0;
    for (const c of comps) for (let v = 0; v < c.sy; v++) for (let u = 0; u < c.sx; u++) {
      block.fill(0);
      const t = q[c.q];
      block[0] = (c.last += signed(next(c.dc))) * t[0];
      for (let k = 1; k < 64; k++) { const s = next(c.ac), n = s & 15; if (!n) { if (s < 0xf0) break; k += 15; continue; } k += s >> 4; block[ZIG[k]] = signed(n) * t[ZIG[k]]; }
      idct(block, c.px, (Y * c.sy + v) * 8 * c.stride + (X * c.sx + u) * 8, c.stride);
    }
  }
  const px = new Uint8ClampedArray(w * h * 3), at = (c, x, y) => c.px[((y * c.sy / my) | 0) * c.stride + ((x * c.sx / mx) | 0)];
  for (let y = 0, o = 0; y < h; y++) for (let x = 0; x < w; x++, o += 3) {
    const l = at(comps[0], x, y);
    if (comps.length === 1) { px[o] = px[o + 1] = px[o + 2] = l; continue; }
    const cb = at(comps[1], x, y) - 128, cr = at(comps[2], x, y) - 128;
    px[o] = l + 1.402 * cr; px[o + 1] = l - 0.344136 * cb - 0.714136 * cr; px[o + 2] = l + 1.772 * cb;
  }
  return { w, h, px };
}
