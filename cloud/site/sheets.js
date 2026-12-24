// What stands behind a game's name on echoclip.link/clips: on its card the icon itself, printed in small points; behind its page a
// faint light in the icon's two colours. The browser draws both, so a game needs nobody's clip for them. Echo draws the same ones
// (prototype-native/src/community/sheets.rs): what changes here changes there.
const PI = Math.PI, rad = (d) => (d * PI) / 180, clamp = (x, a, b) => Math.min(b, Math.max(a, x)), mod = (x, n) => ((x % n) + n) % n;
const toLin = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const toSrgb = (v) => { const c = clamp(v, 0, 1); return c <= 0.0031308 ? c * 12.92 : 1.055 * c ** (1 / 2.4) - 0.055; };
// OKLab: how light, and where between green-red and blue-yellow. Colours mixed or darkened in it keep looking like themselves
const lab = (r, g, b) => {
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b), m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b), s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s];
};
const fromLab = (l, a, b) => {
  const x = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3, y = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3, z = (l - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [4.0767416621 * x - 3.3077115913 * y + 0.2309699292 * z, -1.2684380046 * x + 2.6097574011 * y - 0.3413193965 * z, -0.0041960863 * x - 0.7034186147 * y + 1.707614701 * z];
};
// this light, this strong, this hue: weaker until a screen can show it
const colour = (l, c, h) => {
  for (;;) {
    const v = fromLab(l, c * Math.cos(h), c * Math.sin(h));
    if (c <= 0 || v.every((x) => x >= -0.0005 && x <= 1.0005)) return v.map((x) => clamp(x, 0, 1));
    c = Math.max(0, c - 0.004);
  }
};
const apart = (a, b) => Math.abs(mod(a - b + PI, 2 * PI) - PI);
const smooth = (a, b, x) => { const t = clamp((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t); };

const BINS = 36, STEEL = { h: rad(255), c: 0.018 };
// up to three hues of an icon, strongest first, and how much of it is white or grey
const hues = (d, w) => {
  const dots = [], hist = new Array(BINS).fill(0), mid = (k) => ((k + 0.5) / BINS) * 2 * PI - PI;
  let grey = 0, all = 1e-9, total = 1e-9;
  for (let i = 0; i < d.length; i += 4) {
    const a = d[i + 3] / 255, [l, x, y] = lab(toLin(d[i] / 255), toLin(d[i + 1] / 255), toLin(d[i + 2] / 255)), c = Math.hypot(x, y), h = Math.atan2(y, x), much = a * Math.max(0, c - 0.035) ** 1.2;
    all += a;
    if (c < 0.035 && l > 0.45) grey += a;
    if (much > 0) { hist[Math.floor(((h + PI) / (2 * PI)) * BINS) % BINS] += much; total += much; dots.push([h, c, much, ((i / 4) % w) / (Math.max(2, w) - 1)]); }
  }
  const left = hist.map((v, i) => (hist[(i + BINS - 1) % BINS] + 2 * v + hist[(i + 1) % BINS]) / 4), out = [];
  for (let n = 0; n < 3; n++) {
    const k = left.indexOf(Math.max(...left));
    let sum = 0, sin = 0, cos = 0, c = 0, x = 0;
    for (const p of dots) if (apart(p[0], mid(k)) < rad(28)) { sum += p[2]; sin += p[2] * Math.sin(p[0]); cos += p[2] * Math.cos(p[0]); c += p[2] * p[1]; x += p[2] * p[3]; }
    if (sum / total < 0.1) break;
    out.push({ h: Math.atan2(sin, cos), c: c / sum, x: x / sum });
    left.forEach((_, b) => { if (apart(mid(b), mid(k)) < rad(45)) left[b] = 0; });
  }
  return [out, grey / all];
};
// A dark photo as an icon (Resident Evil 4: half of it under 51 of 255) was printed nearly black on the dark card. Its middle is lifted, each
// colour keeps its hue, black stays black. Drawn icons are far above DARK and stay as they are. d itself isn't touched
const DARK = 110, LIFTED = 150;
export const lift = (d) => {
  const count = new Array(256).fill(0);
  let n = 0;
  for (let i = 0; i < d.length; i += 4) { const v = Math.max(d[i], d[i + 1], d[i + 2]); if (d[i + 3] > 100 && v > 20) { count[v]++; n++; } }
  let mid = 0;
  for (let seen = 0, half = n ? n >> 1 : -1; seen + count[mid] <= half; mid++) seen += count[mid];
  if (!n || mid >= DARK) return d;
  const up = Math.max(0.25, Math.log(LIFTED / 255) / Math.log(mid / 255)), out = new Uint8ClampedArray(d);
  for (let i = 0; i < d.length; i += 4) {
    const v = Math.max(d[i], d[i + 1], d[i + 2]);
    if (!v) continue;
    const k = 1 + (((255 * (v / 255) ** up) / v) - 1) * smooth(8, 40, v);
    for (let c = 0; c < 3; c++) out[i + c] = Math.floor(d[i + c] * k + 0.5);
  }
  return out;
};
// the two colours of a game: the left one and the right one
const pair = (d, w) => {
  const [found, grey] = hues(d, w), of = (q) => ({ h: q.h, c: clamp(q.c, Math.min(0.1, q.c * 1.6), 0.155) });
  if (!found.length) return [STEEL, { ...STEEL, c: 0.03 }];
  if (found.length > 1) return found.slice(0, 2).sort((a, b) => a.x - b.x).map(of);
  const b = of(found[0]), deg = mod((b.h * 180) / PI, 360);
  if (grey > 0.45) return [STEEL, b];
  return [{ h: b.h + rad((deg >= 100 && deg < 230) || (deg >= 280 && deg < 320) ? 7 : -7), c: b.c * 0.85 }, b];
};
const mix = (a, b, k) => a.map((v, n) => v + (b[n] - v) * k);
// the two as they stand on a card, as bright as each other to the eye
const inks = (icon, iw) => pair(icon, Math.max(1, iw)).map((k) => colour(0.64, k.c, k.h).map((v) => toSrgb(v) * 255));

/// how large the print on a card is, in points: it stands at the card's right end, whatever the card's width
export const PRINT = [320, 104];
const CARD = [22, 22, 26], STEP = 6, ROW = STEP * 0.866, SIDE = PRINT[1] * 1.7, LEFT = PRINT[0] - SIDE * 0.86, TOP = (PRINT[1] - SIDE) / 2;

/// The icon (its dots, iw wide; may be empty) printed in small round points for a card, q pixels a point. To the left the
/// points get smaller and paler until nothing is left of them, and the colour between them ends in the card's own ground.
export function draw(own, iw, q) {
  const icon = iw ? lift(own) : own;
  const w = Math.round(PRINT[0] * q), h = Math.round(PRINT[1] * q), out = new Uint8ClampedArray(w * h * 4), [c1, c2] = inks(icon, iw), ih = iw ? icon.length / 4 / iw : 0;
  const side = (x) => mix(c1, c2, smooth(0.45, 0.95, x / PRINT[0])), far = (x) => smooth(30, 290, x);
  // what the icon has around this place: its colour, and how much of it is there
  const look = (x, y) => {
    const u = ((x - LEFT) / SIDE) * iw, v = ((y - TOP) / SIDE) * ih, r = ((STEP / SIDE) * iw) / 2, sum = [0, 0, 0, 0];
    let n = 0;
    for (let b = Math.floor(v - r); b <= v + r; b++) for (let a = Math.floor(u - r); a <= u + r; a++) {
      n++;
      if (a < 0 || b < 0 || a >= iw || b >= ih) continue;
      const o = (b * iw + a) * 4, al = icon[o + 3] / 255;
      for (let k = 0; k < 3; k++) sum[k] += icon[o + k] * al;
      sum[3] += al;
    }
    return sum[3] > 0 ? [sum.slice(0, 3).map((k) => k / sum[3]), sum[3] / n] : [sum, 0];
  };
  // one point of the print: its colour, its radius, how strong it is
  const point = (x, y) => {
    const f = far(x), ground = side(x);
    if (f <= 0) return null;
    const [c, there] = iw ? look(x, y) : [ground, 0], hi = Math.max(...c), sat = hi ? (hi - Math.min(...c)) / hi : 0;
    // its colours stay, white is a light tint of them, black and the holes are a darker shade
    const ink = sat > 0.25 && hi > 51 ? c : hi > 153 ? mix(ground, [235, 235, 240], 0.6) : ground, big = sat > 0.25 && hi > 51 ? 0.95 : hi > 153 ? 0.8 : 0.22;
    const much = there * smooth(LEFT, LEFT + SIDE * 0.45, x), k = 0.22 + (big - 0.22) * much;
    // quieter where the name can stand
    const low = 1 - 0.5 * smooth(0.42, 0.62, y / PRINT[1]) * smooth(PRINT[0] - 20, PRINT[0] - 80, x);
    return [mix(CARD, mix(ground, ink, much), 0.35 + 0.65 * k), STEP * 0.46 * Math.sqrt(k * f), 0.55 * f * low];
  };
  const rows = [];
  for (let r = 0; r * ROW < PRINT[1] + STEP; r++) { const row = []; for (let i = 0; i * STEP < PRINT[0] + STEP; i++) row.push(point(i * STEP + (r % 2) * STEP / 2, r * ROW)); rows.push(row); }
  for (let y = 0, o = 0; y < h; y++) {
    const py = (y + 0.5) / q;
    for (let x = 0; x < w; x++, o += 4) {
      const px = (x + 0.5) / q;
      let c = mix(CARD, side(px), 0.15 * far(px));
      for (const r of [Math.floor(py / ROW), Math.floor(py / ROW) + 1]) {
        const off = (r % 2) * STEP / 2, i = Math.round((px - off) / STEP), d = i < 0 ? null : rows[r]?.[i];
        if (!d) continue;
        const in_ = clamp((d[1] - Math.hypot(px - off - i * STEP, py - r * ROW)) * q + 0.5, 0, 1) * d[2];
        if (in_ > 0) c = mix(c, d[0], in_);
      }
      for (let n = 0; n < 3; n++) out[o + n] = Math.round(c[n]);
      out[o + 3] = 255;
    }
  }
  return out;
}

/// the light behind a game's page: its icon's two colours next to each other. The page itself lets it fade out
export function light(own, iw, w, h) {
  const icon = iw ? lift(own) : own;
  const out = new Uint8ClampedArray(w * h * 4), [a, b] = inks(icon, iw);
  for (let i = 0; i < w * h; i++) { out.set(mix(a, b, smooth(0.1, 0.9, ((i % w) + 0.5) / w)).map(Math.round), i * 4); out[i * 4 + 3] = 255; }
  return out;
}

/// Some icons come with a black box around the drawing (Grand Theft Auto V). It's cut away from the rim inwards; an icon with
/// another ground, or one that would be nearly gone after it, stays as it is. true = something was cut (in d itself).
export function cut(d, w) {
  const h = d.length / 4 / Math.max(1, w);
  if (w < 8 || h < 8) return false;
  const top = (p, i) => Math.max(p[i * 4], p[i * 4 + 1], p[i * 4 + 2]), rim = [], next = [], gone = new Uint8Array(w * h);
  let round = 0, left = w * h;
  const look = (i) => { round++; if (d[i * 4 + 3] > 200) rim.push(top(d, i)); };
  for (let x = 0; x < w; x++) { look(w + x); look((h - 2) * w + x); next.push(x, (h - 1) * w + x); }
  for (let y = 0; y < h; y++) { look(y * w + 1); look(y * w + w - 2); next.push(y * w, y * w + w - 1); }
  rim.sort((a, b) => a - b);
  if (rim.length * 10 < round * 7 || rim[rim.length >> 1] > 40) return false;
  while (next.length) {
    const i = next.pop(), x = i % w;
    if (gone[i] || (d[i * 4 + 3] >= 40 && top(d, i) > 52)) continue;
    gone[i] = 1; left--;
    if (x > 0) next.push(i - 1);
    if (x + 1 < w) next.push(i + 1);
    if (i >= w) next.push(i - w);
    if (i + w < w * h) next.push(i + w);
  }
  // specks that stand alone (the box's own bright corners) aren't part of the drawing
  const seen = gone.slice();
  for (let i = 0; i < w * h; i++) {
    if (seen[i]) continue;
    const one = [i]; seen[i] = 1;
    for (const n of one) { const x = n % w; for (const m of [x > 0 ? n - 1 : -1, x + 1 < w ? n + 1 : -1, n - w, n + w < w * h ? n + w : -1]) if (m >= 0 && !seen[m]) { seen[m] = 1; one.push(m); } }
    if (one.length * 50 < w * h) { for (const n of one) gone[n] = 1; left -= one.length; }
  }
  if (left * 100 < w * h * 8 || left === w * h) return false;
  const was = d.slice();
  for (let i = 0; i < w * h; i++) {
    if (gone[i]) { d.fill(0, i * 4, i * 4 + 4); continue; }
    const x = i % w, y = (i - x) / w;
    let edge = false, full = 1;
    for (let b = Math.max(0, y - 1); b <= Math.min(h - 1, y + 1); b++) for (let a = Math.max(0, x - 1); a <= Math.min(w - 1, x + 1); a++) { const n = b * w + a; if (gone[n]) edge = true; else full = Math.max(full, top(was, n)); }
    if (!edge) continue;
    // a dot at the edge is the drawing mixed with the black behind it: as see-through as it is darker than the dots next to it
    const a = clamp(top(was, i) / full, 0.05, 1);
    for (let n = 0; n < 3; n++) d[i * 4 + n] = Math.min(255, Math.floor(was[i * 4 + n] / a));
    d[i * 4 + 3] = Math.floor(was[i * 4 + 3] * a);
  }
  return true;
}

if (typeof document !== "undefined") {
  const dots = (img, most) => {
    const c = document.createElement("canvas"), k = Math.min(1, most / Math.max(img.naturalWidth, img.naturalHeight));
    c.width = Math.max(1, Math.round(img.naturalWidth * k)); c.height = Math.max(1, Math.round(img.naturalHeight * k));
    const g = c.getContext("2d", { willReadFrequently: true });
    g.drawImage(img, 0, 0, c.width, c.height);
    return [c, g, g.getImageData(0, 0, c.width, c.height)];
  };
  const paint = (to) => {
    const page = to.dataset.sheet === "page", img = (page ? document.querySelector(".cl-board") : to.parentElement)?.querySelector("img.gi"), g = to.getContext("2d");
    const q = Math.min(2, Math.max(1, devicePixelRatio || 1));
    [to.width, to.height] = page ? [160, 8] : PRINT.map((v) => Math.round(v * q));
    const go = (d, w) => { const x = g.createImageData(to.width, to.height); x.data.set(page ? light(d, w, to.width, to.height) : draw(d, w, q)); g.putImageData(x, 0, 0); to.classList.add("on"); };
    if (!img) return go([], 0);
    const ready = () => {
      try {
        const [c, cg, big] = dots(img, 128);
        if (cut(big.data, c.width)) { cg.putImageData(big, 0, 0); img.src = c.toDataURL(); }
        const s = document.createElement("canvas"); s.width = s.height = 64;
        const sg = s.getContext("2d", { willReadFrequently: true });
        sg.drawImage(c, 0, 0, 64, 64);
        go(sg.getImageData(0, 0, 64, 64).data, 64);
      } catch { go([], 0); }
    };
    img.loading = "eager";
    if (img.complete && img.naturalWidth) ready();
    else { img.addEventListener("load", ready, { once: true }); img.addEventListener("error", () => go([], 0), { once: true }); }
  };
  // drawn when it comes near the window, one after the other
  const near = new IntersectionObserver((all) => { for (const e of all) if (e.isIntersecting) { near.unobserve(e.target); setTimeout(paint, 0, e.target); } }, { rootMargin: "300px" });
  document.querySelectorAll("canvas[data-sheet]").forEach((c) => near.observe(c));
}
