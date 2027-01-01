// A profile's theme (3 Dec 2026): a colour and a few numbers for every part of the profile page - the background, the page
// column, the header, the picture's frame, the name, the badges, every box, the buttons and the effects. It is kept as one
// JSON column and checked field by field: colours only as #rrggbb, numbers clamped, choices from fixed lists. The page's CSS
// is built from those checked values only, so nothing a person types ever reaches the CSS as it is.
// Colours are free; glow strengths, frame styles and effects only show with Echo Premium (the values stay when a plan ends).

// [kind, arg, premium]: c = colour ("" = the automatic one), n = [min, max], p = one of a list, b = on / off
const BOX_FIELDS = {
  panel: ["c"], alpha: ["n", [0, 100]], border: ["c"], bw: ["n", [0, 3]], glow: ["c"], gs: ["n", [0, 100], true],
  corner: ["p", ["s", "m", "l"]], title: ["c"], text: ["c"],
};
export const SCHEMA = {
  page: { bg: ["c"], dim: ["n", [0, 90]], blur: ["n", [0, 20]], full: ["b"], fixed: ["b"] },
  col: { width: ["p", ["narrow", "normal", "wide"]], panel: ["c"], alpha: ["n", [0, 100]], glass: ["n", [0, 24]] },
  head: { height: ["p", ["short", "normal", "tall"]], c1: ["c"], c2: ["c"], panel: ["c"], alpha: ["n", [0, 100]] },
  av: { frame: ["p", ["none", "ring", "square", "glow", "double", "dashed", "frost"]], c1: ["c"], c2: ["c"], glow: ["n", [0, 100], true], turn: ["b"] },
  name: { ink: ["c"], style: ["p", ["plain", "grad"]], g1: ["c"], g2: ["c"], g3: ["c"], angle: ["n", [0, 360]], glow: ["n", [0, 100], true], weight: ["p", ["500", "600", "700"]] },
  badges: { chip: ["b"] },
  box: BOX_FIELDS,
  btn: { bg: ["c"], ink: ["c"], corner: ["p", ["s", "m", "l", "round"]] },
  fx: { pulse: ["b", null, true], shimmer: ["b", null, true], shift: ["b", null, true], speed: ["p", ["slow", "normal", "fast"]] },
};
/// the boxes that can look different from the rest
export const BOX_KEYS = ["games", "numbers", "moments", "setup", "note", "favgame", "toplike"];

export const DEFAULT = {
  page: { bg: "", dim: 45, blur: 0, full: false, fixed: false },
  col: { width: "normal", panel: "", alpha: 0, glass: 0 },
  head: { height: "normal", c1: "", c2: "", panel: "", alpha: 95 },
  av: { frame: "none", c1: "", c2: "", glow: 0, turn: true },
  name: { ink: "", style: "plain", g1: "", g2: "", g3: "", angle: 90, glow: 0, weight: "500" },
  badges: { chip: false },
  box: { panel: "", alpha: 100, border: "", bw: 1, glow: "", gs: 0, corner: "l", title: "", text: "" },
  btn: { bg: "", ink: "", corner: "m" },
  fx: { pulse: false, shimmer: false, shift: false, speed: "normal" },
  boxes: {},
};

const COLOR = /^#[0-9a-f]{6}$/;
/// one field, or `undefined` when the value isn't allowed
function field([kind, arg], v) {
  if (kind === "c") { const s = String(v ?? "").toLowerCase(); return s === "" || COLOR.test(s) ? s : undefined; }
  if (kind === "n") { const n = Number(v); return Number.isFinite(n) ? Math.round(Math.min(arg[1], Math.max(arg[0], n))) : undefined; }
  if (kind === "p") { const s = String(v ?? ""); return arg.includes(s) ? s : undefined; }
  if (kind === "b") return typeof v === "boolean" ? v : v === 1 || v === 0 ? !!v : undefined;
}
function part(fields, input, base) {
  const out = { ...base };
  if (!input || typeof input !== "object" || Array.isArray(input)) return out;
  for (const [k, f] of Object.entries(fields)) {
    if (!(k in input)) continue;
    const v = field(f, input[k]);
    if (v !== undefined) out[k] = v;
  }
  return out;
}
/// a box of its own: only the fields that differ from the shared box are kept ("" and missing = like the others)
function boxOwn(input, base) {
  const out = {};
  if (!input || typeof input !== "object" || Array.isArray(input)) return out;
  for (const [k, f] of Object.entries(BOX_FIELDS)) {
    if (!(k in input) || input[k] === null) continue;
    const v = field(f, input[k]);
    if (v !== undefined && !(f[0] === "c" && v === "")) out[k] = v;
  }
  return Object.keys(out).length ? out : (base || undefined);
}

/// a whole theme as sent by the website, laid over `old` (what's kept now); unknown parts and fields are dropped
export function cleanTheme(input, old = DEFAULT) {
  const t = {}, src = input && typeof input === "object" && !Array.isArray(input) ? input : {};
  for (const [name, fields] of Object.entries(SCHEMA)) t[name] = part(fields, src[name], (old && old[name]) || DEFAULT[name]);
  t.boxes = {};
  const ob = (old && old.boxes) || {}, nb = src.boxes && typeof src.boxes === "object" ? src.boxes : null;
  for (const k of BOX_KEYS) {
    const v = nb ? (k in nb ? boxOwn(nb[k]) : ob[k]) : ob[k];
    if (v && Object.keys(v).length) t.boxes[k] = v;
  }
  return t;
}

/// the theme a profile has: what's kept, with the older settings (colour, second colour, gradient name, ring) on top, so
/// Echo's own Profile tab and the website never disagree
export function themeOf(p) {
  let kept = null;
  try { kept = JSON.parse(p.theme || "null"); } catch { kept = null; }
  const t = cleanTheme(kept || {}, DEFAULT);
  t.name.style = p.grad ? "grad" : "plain";
  const rs = p.ringstyle || "turn";
  if (!p.ring) t.av.frame = "none";
  else if (rs === "glow") t.av.frame = "glow";
  else if (t.av.frame === "none" || t.av.frame === "glow") t.av.frame = "ring";
  if (p.ring && rs !== "glow") t.av.turn = rs !== "still";
  return t;
}
/// the older columns a theme sets, so Echo's Profile tab shows the same
export function themeColumns(t) {
  return { grad: t.name.style === "grad" ? 1 : 0, ring: t.av.frame === "none" ? 0 : 1,
    ringstyle: t.av.frame === "glow" ? "glow" : t.av.turn ? "turn" : "still" };
}

/// starting looks; colours only, so every one works without Premium (the Premium parts just add to them). `months` = only
/// offered then (1-12), for the seasons
export const PRESETS = {
  neon: { name: "Neon", t: { page: { bg: "#07060d" }, col: { panel: "#0b0a14", alpha: 70, glass: 10 }, head: { c1: "#ff2bd6", c2: "#22e4ff" },
    av: { frame: "ring", c1: "#ff2bd6", c2: "#22e4ff", glow: 60 }, name: { style: "grad", g1: "#ff2bd6", g2: "#22e4ff", angle: 90, glow: 40, weight: "700" },
    box: { panel: "#0e0c1a", alpha: 85, border: "#ff2bd6", bw: 1, glow: "#ff2bd6", gs: 45, corner: "m", title: "#22e4ff", text: "" }, btn: { bg: "#ff2bd6", ink: "" } } },
  cosy: { name: "Cosy", t: { page: { bg: "#17120e" }, col: { panel: "", alpha: 0, glass: 0 }, head: { c1: "#e08a4f", c2: "#b85c38" },
    av: { frame: "ring", c1: "#e8a66b", c2: "#f3d9b1", glow: 0 }, name: { style: "plain", ink: "#f3e3cf", weight: "600" },
    box: { panel: "#211913", alpha: 100, border: "#3a2c21", bw: 1, glow: "", gs: 0, corner: "l", title: "#e8a66b", text: "#e9dccb" }, btn: { bg: "#e08a4f", ink: "" } } },
  darkred: { name: "Dark red", t: { page: { bg: "#0b0506" }, col: { panel: "#120709", alpha: 60, glass: 6 }, head: { c1: "#9e1622", c2: "#3a0a10" },
    av: { frame: "glow", c1: "#d0283a", c2: "#5c0d16", glow: 50 }, name: { style: "grad", g1: "#ff4b5c", g2: "#9e1622", angle: 180, weight: "700" },
    box: { panel: "#150a0c", alpha: 90, border: "#6b1019", bw: 2, glow: "#d0283a", gs: 30, corner: "s", title: "#ff6b78", text: "" }, btn: { bg: "#b81c2c", ink: "" } } },
  winter: { name: "Winter", months: [12, 1, 2], t: { page: { bg: "#070b12" }, col: { panel: "", alpha: 0, glass: 0 }, head: { c1: "#7fd3ff", c2: "#e8f4ff" },
    av: { frame: "frost", c1: "", c2: "", glow: 40 }, name: { style: "grad", g1: "#e8f6ff", g2: "#7fc8ff", angle: 90, weight: "600" },
    box: { panel: "#0c1320", alpha: 88, border: "#2a4a6b", bw: 1, glow: "#7fd3ff", gs: 30, corner: "l", title: "#9fe0ff", text: "" }, btn: { bg: "#5ab8ff", ink: "" } } },
  summer: { name: "Summer", months: [6, 7, 8], t: { page: { bg: "#120c06" }, col: { panel: "", alpha: 0, glass: 0 }, head: { c1: "#ffb347", c2: "#ff5e62" },
    av: { frame: "ring", c1: "#ffb347", c2: "#ff5e62", glow: 30 }, name: { style: "grad", g1: "#ffd27f", g2: "#ff7a59", angle: 90, weight: "700" },
    box: { panel: "#1a120a", alpha: 90, border: "#5a3a1a", bw: 1, glow: "#ffb347", gs: 25, corner: "l", title: "#ffb347", text: "" }, btn: { bg: "#ff8a3d", ink: "" } } },
  clean: { name: "Clean", t: { page: { bg: "" }, col: { panel: "", alpha: 0, glass: 0 }, head: { c1: "", c2: "" },
    av: { frame: "none", c1: "", c2: "", glow: 0 }, name: { style: "plain", ink: "", glow: 0, weight: "500" },
    box: { ...DEFAULT.box }, btn: { bg: "", ink: "" }, fx: { pulse: false, shimmer: false, shift: false } } },
};

// Frames of a season (23 Dec 2026: Frost, winter). They bring their own colours, a picked one goes first, and they stay pickable all year. An Echo
// that doesn't know one draws a ring in these colours.
const SEASON = { frost: ["#d4f1ff", "#4fa9ff"] };
export const seasonInk = (a) => (SEASON[a.frame] ? { ...a, c1: a.c1 || SEASON[a.frame][0], c2: a.c2 || SEASON[a.frame][1] } : a);
// Ice crystals round the ring: a drawing, 100 units wide, whose ring lies at 42. Twelve arms with branches like a snowflake's, big and small by turns
const arm = (r, l, w) => { const y = (k) => (50 - r - l * k).toFixed(1); return `M50 ${y(0)}V${y(1)}M${50 - w} ${y(0.72)}L50 ${y(0.38)}L${50 + w} ${y(0.72)}`; };
const crystals = (c1, c2) => {
  const ring = (n, from, d, c, w) => Array.from({ length: n }, (_, k) => `<path d="${d}" stroke="${c}" stroke-width="${w}" transform="rotate(${from + (k * 360) / n} 50 50)"/>`).join("");
  return `url("data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" fill="none" stroke-linecap="round" stroke-linejoin="round">${ring(6, 0, arm(42.5, 6.6, 2.5), c1, 0.9)}${ring(6, 30, arm(42.5, 4.4, 1.8), c2, 0.8)}${ring(12, 15, "M50 7.1V5.9", c1, 0.9)}</svg>`)}")`;
};
const frost = (c1, c2, turn) => `.ring{position:relative}.ring:before{content:"";position:absolute;inset:-9.5%;pointer-events:none;background:${crystals(c1, c2)} center/100% 100% no-repeat${turn ? ";animation:dashes 60s linear infinite" : ""}}@keyframes dashes{to{transform:rotate(1turn)}}`;

const hex2 = (a) => Math.round(Math.max(0, Math.min(1, a)) * 255).toString(16).padStart(2, "0");
export const withA = (c, a) => c + hex2(a);
export const CORNER = { s: 10, m: 16, l: 20, round: 999 };
export const SPEED = { slow: 9, normal: 6, fast: 3 };

/// the rules for one box (shared or its own); `sel` is the CSS selector, `b` its fields, `base` the page colour
function boxCss(sel, b, base, pro) {
  const r = [];
  // background-color only: a box picture (look.js) stays
  if (b.panel || b.alpha !== undefined) r.push(`background-color:${withA(b.panel || "#131316", (b.alpha ?? 100) / 100)}`);
  if (b.border || b.bw !== undefined) r.push(`border:${b.bw ?? 1}px solid ${b.border || "#ffffff1c"}`);
  if (b.corner) r.push(`border-radius:${CORNER[b.corner]}px`);
  if (pro && b.gs) r.push(`box-shadow:0 0 ${Math.round(b.gs * 0.5)}px ${withA(b.glow || b.border || base, 0.25 + b.gs / 160)}`, `--gs:${Math.round(b.gs * 0.5)}px`, `--gc:${withA(b.glow || b.border || base, 0.25 + b.gs / 160)}`);
  if (b.text) r.push(`color:${b.text}`);
  let css = r.length ? `${sel}{${r.join(";")}}` : "";
  if (b.title) css += `${sel} h2,${sel} h2 i{color:${b.title}}`;
  if (b.text) css += `${sel}.stt b,${sel}.stt span,${sel} .st b,${sel} .st span,${sel} dd,${sel} dt,${sel} .mo small,${sel} .nt{color:${b.text}}`;
  return css;
}

// the header as a card: it reaches out by its own edge, so the banner stays in line with the boxes under it
const HEAD_CARD = ".hcard{margin:0 -11px;border:1px solid #ffffff1a;border-radius:20px;padding:10px 10px 26px}.hcard .banner{border-radius:14px}";
/// the page column's colour. Nothing picked: dark over a background picture; on a plain page that was the page's own black, so the
/// strength did nothing anyone could see - there it's the page's colour, a little lighter (22 Dec 2026)
export function columnFill(t, picture) {
  if (t.col.panel || picture) return t.col.panel || "#0c0c0f";
  const bg = t.page.bg || "#0a0a0a";
  return "#" + [1, 3, 5].map((i) => Math.round(parseInt(bg.slice(i, i + 2), 16) * 0.92 + 255 * 0.08).toString(16).padStart(2, "0")).join("");
}

/// the page's CSS from a theme. `d` = { color, color2, ink, pro, banner (a banner picture is set), bg (a background is set) }
export function themeCss(t, d) {
  const { color, pro } = d, c2 = d.color2 || color;
  let css = "";
  const p = t.page;
  if (p.bg) css += `body{background:${p.bg}}`;
  if (d.bg) {
    const fade = (p.dim / 100).toFixed(2);
    // behind the whole page = as big as the window and standing still, like in Echo. As high as the page, a wide picture was
    // blown up until only its middle was left (1 Jan 2027). full and fixed were two switches once and mean the same now
    if (p.full || p.fixed) css += `body{position:relative}.bgclip{position:fixed;inset:0;height:auto}.bgclip:after{background:${withA(p.bg || "#0a0a0a", p.dim / 100)}}`;
    css += `.bgclip video,.bgclip img{opacity:${(1 - fade * 0.6).toFixed(2)}${p.blur ? `;filter:blur(${p.blur}px);transform:scale(1.04)` : ""}}`;
  }
  const col = t.col;
  if (col.width !== "normal") css += `main.xp{max-width:${col.width === "narrow" ? 1040 : 1680}px}`;
  if (col.alpha > 0) css += `main.xp{position:relative;isolation:isolate}main.xp:before{content:"";position:absolute;z-index:-1;left:calc(var(--g) - 24px);right:calc(var(--g) - 24px);top:calc(var(--nav,72px) + 8px);bottom:24px;border-radius:28px;background:${withA(columnFill(t, d.bg), col.alpha / 100)}}}@media(max-width:640px){main.xp:before{left:8px;right:8px}}`;
  // The blur is its own pane, as high as the window and following the scroll, inside a frame the size of the column. On the
  // column itself it was as high as the whole page, and Brave drew its own address bar into it near the end of a long page
  // (21 Dec 2026). Without a background picture there's nothing to blur, so there's no pane.
  if (col.alpha > 0 && col.glass && d.bg) css += `.glass{display:block;position:absolute;z-index:-2;left:calc(var(--g) - 24px);right:calc(var(--g) - 24px);top:calc(var(--nav,72px) + 8px);bottom:24px;border-radius:28px;overflow:clip;pointer-events:none}.glass i{display:block;position:sticky;top:0;height:min(100vh,100%);backdrop-filter:blur(${col.glass}px);-webkit-backdrop-filter:blur(${col.glass}px)}@media(max-width:640px){.glass{left:8px;right:8px}}`;
  const h = t.head;
  // the card around the banner and the name; 95 % of the dark panel is how it always looked. Thinner than that gets a
  // little blur, so the name stays easy to read on a busy background
  // left unset, it takes the boxes' panel colour, so a coloured page doesn't keep one grey card (21 Dec 2026)
  // Over a background picture the header is a card anyway. On a plain page it's one as soon as it has a colour of its own: with
  // the colour alone it was a flat block with a hard bottom edge (21 + 23 Dec 2026). applook.js decides the same for Echo.
  const hp = h.panel || t.box.panel, hsel = h.panel ? "main .hcard" : "body:has(.bgclip) main .hcard";
  if (hp || h.alpha !== 95) css += `${hsel}{background:${withA(hp || "#0c0c0f", h.alpha / 100)}${h.alpha < 80 ? ";backdrop-filter:blur(10px);-webkit-backdrop-filter:blur(10px)" : ""}}`;
  if (h.panel && !d.bg) css += HEAD_CARD;
  if (h.height !== "normal") css += `.banner{height:${h.height === "short" ? "clamp(110px,11vw,150px)" : "clamp(200px,22vw,300px)"}}`;
  if (!d.banner && (h.c1 || h.c2)) css += `.banner{background:radial-gradient(60% 130% at 20% 0%,${withA(h.c1 || color, 0.8)},transparent 70%),radial-gradient(60% 130% at 92% 120%,${withA(h.c2 || c2, 0.7)},transparent 70%),#16161a}`;
  // the frame around the picture
  const a = seasonInk(t.av), a1 = a.c1 || color, a2 = a.c2 || d.color2 || "#ffffffb0";
  // the picture always sits in .ring; without a frame it is only a box around it.
  // Every frame takes the same 4 px a side (padding + border + margin): the header row is as tall as this box and the
  // name hangs from its bottom, so a smaller or bigger box moved the name up or down from page to page (21 Dec 2026)
  if (!pro || a.frame === "none") css += `.ring{padding:4px;background:none;animation:none}`;
  else {
    css += `.ring{background:conic-gradient(from var(--a),${a1},${a2} 35%,${a1} 70%,${a.c2 || a1}aa,${a1})}`;
    if (a.frame === "square") css += `.ring{border-radius:30%}.ring .av,.ring video.av{border-radius:27%}`;
    // two thin rings in the two colours, or one dashed line. Turning, the lines sit in :before so the picture inside stands still; the two
    // rings then fade between both colours, because a ring in one colour looks the same however far it has turned
    const lit = a.glow ? `0 0 ${Math.round(a.glow * 0.4)}px ${withA(a1, 0.3 + a.glow / 200)}` : "";
    if (a.frame === "double" && a.turn) css += `.ring{position:relative;background:conic-gradient(from var(--a),${a1},${a2} 50%,${a1});padding:3px;margin:1px;box-shadow:0 0 0 3px #0a0a0a${lit ? `,0 0 0 6px #0a0a0a,${lit}` : ""}}`
      + `.ring:before{content:"";position:absolute;inset:-6px;padding:3px;border-radius:50%;background:conic-gradient(from var(--a),${a2},${a1} 50%,${a2});-webkit-mask:linear-gradient(#000 0 0) content-box,linear-gradient(#000 0 0);-webkit-mask-composite:xor;mask-composite:exclude;animation:ring 6s linear infinite}`;
    else if (a.frame === "double") css += `.ring{background:${a1};padding:3px;margin:1px;box-shadow:0 0 0 3px #0a0a0a,0 0 0 6px ${a.c2 || a1}${lit ? `,${lit}` : ""}}`;
    if (a.frame === "dashed" && a.turn) css += `.ring{position:relative;background:none;animation:none}.ring:before{content:"";position:absolute;inset:-2px;border-radius:50%;border:3px dashed ${a1}${lit ? `;box-shadow:${lit}` : ""};animation:dashes 12s linear infinite}@keyframes dashes{to{transform:rotate(1turn)}}`;
    else if (a.frame === "dashed") css += `.ring{background:none;padding:3px;margin:-2px;border:3px dashed ${a1}}`;
    if (a.frame === "glow") css += `.ring{animation:${a.turn ? "ring 6s linear infinite," : ""}glow 3s ease-in-out infinite}@keyframes glow{50%{box-shadow:0 0 ${18 + Math.round(a.glow * 0.3)}px ${withA(a1, 0.67)}}}`;
    else if (!a.turn) css += `.ring{animation:none}`;
    if (a.frame === "frost") css += frost(a1, a2, a.turn);
    if (lit && a.frame !== "glow" && a.frame !== "double" && !(a.frame === "dashed" && a.turn)) css += `.ring{box-shadow:${lit}}`;
  }
  // the name
  const n = t.name;
  if (n.style === "grad") css += `h1{background:linear-gradient(${n.angle}deg,${n.g1 || color},${n.g2 || d.color2 || `color-mix(in srgb,${color} 35%,#fff)`}${n.g3 ? `,${n.g3}` : ""});-webkit-background-clip:text;background-clip:text;color:transparent}`;
  else if (n.ink) css += `h1{color:${n.ink}}`;
  if (n.weight !== "500") css += `h1{font-weight:${n.weight}}`;
  if (pro && n.glow) css += `h1{filter:drop-shadow(0 0 ${Math.round(n.glow * 0.16)}px ${withA(n.g1 || n.ink || color, 0.4 + n.glow / 250)})}`;
  // the backing behind the badges is see-through, like the other small boxes on the page (21 Dec 2026)
  // It grows outward: the badges stay where they are without it (22 Dec 2026)
  if (t.badges.chip) css += `.bds{padding:4px;margin:-5px;border-radius:10px;background:#0a0a0a73;border:1px solid #ffffff1a;-webkit-backdrop-filter:blur(10px);backdrop-filter:blur(10px)}`;
  // boxes: the shared look, then each box's own
  const bx = { ...t.box };
  if (bx.alpha === 100) delete bx.alpha;
  if (bx.bw === 1 && !bx.border) delete bx.bw;
  if (bx.corner === "l") delete bx.corner;
  css += boxCss(".box", bx, color, pro);
  if (bx.title) css += `.ftag,.fside em{color:${bx.title}}`;
  // every clip picture on the profile takes the box edge (and below, the glow), and the picked game chip the edge colour (21 Dec 2026)
  // the header card (it is a card only over a background picture) glows like the boxes under it; its edge stays the faint one
  if (pro && bx.gs) css += `${h.panel ? "main .hcard" : "body:has(.bgclip) main .hcard"}{box-shadow:0 0 ${Math.round(bx.gs * 0.5)}px ${withA(bx.glow || bx.border || color, 0.25 + bx.gs / 160)}}`;
  if (bx.border) css += `.gm button.on{border-color:${bx.border}}.feat .th,.pgrid .cc .th,.fside img{box-shadow:0 0 0 ${bx.bw ?? 1}px ${bx.border}}`;
  // the featured clip glows like the boxes. It keeps its thin edge too, and hover only colours the edge and lifts the glow a
  // little: the plain clip hover (a 1 px ring) used to win and swap the glow for a hard line
  if (pro && bx.gs) {
    const r = Math.round(bx.gs * 0.5), gc = bx.glow || bx.border || color;
    css += `.feat .th,.pgrid .cc .th,.fside img{box-shadow:0 0 0 ${bx.border ? `${bx.bw ?? 1}px ${bx.border}` : "1px #ffffff1f"},0 0 ${r}px ${withA(gc, 0.25 + bx.gs / 160)}}.feat .clip:hover .th,.pgrid .cc__p:hover .th{box-shadow:0 0 0 1px var(--pc),0 0 ${Math.round(r * 1.4)}px ${withA(gc, Math.min(1, 0.35 + bx.gs / 140))}}`;
  }
  for (const k of BOX_KEYS) if (t.boxes[k]) css += boxCss(`.box[data-k="${k}"]`, { ...t.boxes[k] }, color, pro);
  const btn = t.btn;
  if (btn.bg || btn.ink) css += `:root{${btn.bg ? `--btn-fill:${buttonFill(btn.bg)};` : ""}--btn-ink:${btn.ink || (btn.bg ? d.inkOf(btn.bg) : d.ink)}}.gm button.on,.lk a:hover{border-color:${btn.bg || color}}`;
  if (tintOf(t, color) !== color) css += `:root{--pt:${tintOf(t, color)}}`;
  if (btn.corner !== "m") css += `.fbtn,#more,.feat a.fwatch{border-radius:${btn.corner === "round" ? 999 : CORNER[btn.corner] - 4}px}`;
  // effects (Premium); "reduce motion" stops all of them
  const fx = t.fx, sp = SPEED[fx.speed] || 6;
  if (pro && fx.pulse) css += `.box{animation:pulse ${sp}s ease-in-out infinite}@keyframes pulse{50%{box-shadow:0 0 calc(var(--gs,12px) * 1.8) var(--gc,${withA(color, 0.5)})}}`;
  if (pro && fx.shimmer) css += `.box{position:relative;overflow:hidden}.box:after{content:"";position:absolute;inset:0;background:linear-gradient(110deg,transparent 42%,#ffffff12 50%,transparent 58%) no-repeat;background-size:260% 100%;animation:shm ${sp}s linear infinite;pointer-events:none}@keyframes shm{from{background-position:130% 0}to{background-position:-130% 0}}`;
  if (pro && fx.shift) css += `h1,.ring,.banner{animation-name:shift;animation-duration:${sp * 2}s;animation-iteration-count:infinite}.ring{animation:ring 6s linear infinite,shift ${sp * 2}s linear infinite}@keyframes shift{50%{filter:hue-rotate(45deg)}}`;
  if (css) css += `@media(prefers-reduced-motion:reduce){.box,.box:after,.ring,.ring:before,h1,.banner{animation:none!important}}`;
  return css;
}

/// text on a filled colour, the same rule as the Echo app (settings.rs on_colour): white, unless white would have a
/// contrast under 2.3 there, then near-black
export function onColour(hex) {
  const [r, g, b] = [1, 3, 5].map((i) => { const v = parseInt(String(hex).slice(i, i + 2), 16) / 255; return !(v >= 0) ? 0 : v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; });
  return 1.05 / (0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05) < 2.3 ? "#0d0d10" : "#ffffff";
}
/// a button's fill from one colour, like the Echo app's buttons for a custom colour: a little lighter, the colour, darker
// flat, like the rest of the site's buttons (20 Dec 2026: the shaded fill looked dated next to them)
export const buttonFill = (c) => c;
/// the colour of the small things on the page (the wall's box, the song's player): the buttons', else the boxes' edge, else the
/// page's own. A person who only coloured the buttons still had everything else in Echo's violet. One too dark to see is passed over.
export function tintOf(t, color) {
  return [t.btn.bg, t.box.border].find((c) => !tooDark(c)) || color;
}
const tooDark = (c) => !(/^#[0-9a-f]{6}$/i.test(c || "") && [1, 3, 5].some((i) => parseInt(c.slice(i, i + 2), 16) > 0x60));

/// the two colours a person's page is known by, for what stands for it elsewhere (the card of a share link in Discord): the header's,
/// else the buttons' or the boxes' edge, else the profile's own. 22 Dec 2026: the card only knew the profile's own colour, so a page
/// with the red look got a blue card. `pro` = the second colour of the profile is part of Echo Premium, a look's colours are free
export function pageColours(p, pro) {
  const t = themeOf(p), own = COLOR.test(String(p.color || "").toLowerCase()) ? String(p.color).toLowerCase() : "#7c5cff";
  const own2 = pro && COLOR.test(String(p.color2 || "").toLowerCase()) ? String(p.color2).toLowerCase() : "", h = t.head;
  const main = tooDark(h.c1) ? tintOf(t, own) : h.c1;
  // the header draws the profile's second colour whenever the look has none, next to a colour of the look too
  return { main, second: h.c2 || own2 };
}

/// the ring round the picture and the border of the boxes, with their light, for the strip on that card. The ring and both glows only
/// with Premium, as on the page; null = the strip's own white ring, no border. ink = the name's colours, null = white
export function stripLook(p, pro) {
  const t = themeOf(p), { main, second } = pageColours(p, pro), a = seasonInk(t.av), b = t.box, lit = pro && b.gs > 0;
  return {
    ring: pro && a.frame !== "none" ? { c1: a.c1 || main, c2: a.c2 || second || a.c1 || main, glow: a.frame === "glow" ? 18 + Math.round(a.glow * 0.3) : Math.round(a.glow * 0.4) } : null,
    edge: (b.border && b.bw) || lit ? { line: b.border && b.bw ? b.border : "", bw: b.bw, glow: lit ? b.glow || b.border || main : "", gs: b.gs } : null,
    ink: ((l) => (l.length ? { colours: l, angle: t.name.style === "grad" ? t.name.angle : 90 } : null))(nameInk(p)),
  };
}

/// the page colours as variables; the page's own CSS only uses these, so a preview can swap the whole look in one go
export function colourCss(d) {
  const c = d.color, c2 = d.color2;
  return `:root{--pc:${c};--pc-fill:${buttonFill(c)};--pc2:${c2 || c};--pc-ink:${d.ink};--pc-20:${c}33;--pc-66:${c}aa;--ban1:${c}cc;--ban2:${c2 ? `${c2}b3` : `${c}66`};--ring2:${c2 || "#ffffffb0"};--ring4:${c2 || c}aa}`;
}

// a background behind the page, and the darker boxes that go with it
const BG_CSS = `.glass{display:none}
.bgclip{position:absolute;left:0;right:0;top:0;height:min(860px,92vh);z-index:-1;overflow:hidden;pointer-events:none}
.bgclip video,.bgclip img{width:100%;height:100%;object-fit:cover;opacity:.55}
.bgclip:after{content:"";position:absolute;inset:0;background:linear-gradient(180deg,#0a0a0a55 0%,#0a0a0a99 45%,#0a0a0a 100%),radial-gradient(70% 60% at 50% 0%,transparent,#0a0a0acc)}
.box{background:#131316f0}
.hcard{background:#0c0c0ff2}${HEAD_CARD}`;
/// what a page with a background or a banner picture of its own gets besides; banner = "url(..)" or a variable that holds one
export const pictureCss = (bg, banner) => (bg ? BG_CSS : "") + (banner ? `.banner{background:${banner} center 35%/cover;border-color:#ffffff26;box-shadow:inset 0 -90px 80px -40px #0a0a0acc}` : "");

/// The page's look as one style block of its own, so the Customise page can swap it for what isn't saved yet.
/// l = the list's look: { color, color2, pro, theme, banner, bg } (banner and bg: is there one)
export function themeStyle(l) {
  const d = { color: l.color, color2: l.color2, ink: onColour(l.color), inkOf: onColour, pro: l.pro, banner: !!l.banner, bg: !!l.bg };
  return colourCss(d) + themeCss(l.theme, d);
}

export const tint = (c) => "#" + [1, 3, 5].map((i) => Math.round(parseInt(c.slice(i, i + 2), 16) * 0.35 + 255 * 0.65).toString(16).padStart(2, "0")).join("");
/// how a name and its small picture look outside the profile page (clip pages, comments, Community), as two style values
/// built from checked colours only. The name's colour is free; the frame shows with Echo Premium (`pro`). A gradient
/// name is only as wide as its text: in a full-width line the gradient spread over the whole row and a short name showed
/// only its first colour.
export function nameLook(p, pro) {
  const t = themeOf(p), ok = (c) => COLOR.test(String(c || "").toLowerCase()) ? String(c).toLowerCase() : "";
  const color = ok(p.color) || "#7c5cff", c2 = ok(p.color2), n = t.name, a = seasonInk(t.av);
  const name = n.style === "grad"
    ? `background:linear-gradient(${n.angle}deg,${[n.g1 || color, n.g2 || c2 || tint(color), n.g3].filter(Boolean).join(",")});-webkit-background-clip:text;background-clip:text;color:transparent;width:fit-content;max-width:100%`
    : n.ink ? `color:${n.ink}` : "";
  const f = a.c1 || color, f2 = a.c2 || c2 || "#ffffffb0";
  // ring / glow / square: the profile page's two-colour ring (10 Dec 2026: it was one solid colour here, so a violet-to-green
  // ring showed only violet on clip pages and comments). Drawn in the picture's own border and padding (a gradient can't be a
  // box-shadow), with a -4px margin so it takes no more room than the old outline; the content layer keeps a letter
  // picture's colour.
  const ring = `box-sizing:content-box;padding:2px;border:2px solid transparent;margin:-4px;background:linear-gradient(${color},${color}) content-box,linear-gradient(#0a0a0a,#0a0a0a) padding-box,conic-gradient(${f},${f2} 35%,${f} 70%,${a.c2 || f}aa,${f}) border-box`;
  const face = !pro || a.frame === "none" ? ""
    : a.frame === "dashed" ? `outline:2px dashed ${f};outline-offset:2px`
    : a.frame === "double" ? `box-shadow:0 0 0 2px #0a0a0a,0 0 0 4px ${f},0 0 0 6px #0a0a0a,0 0 0 8px ${a.c2 || f}`
    : `${ring}${a.frame === "glow" ? `;box-shadow:0 0 14px ${f}` : a.frame === "frost" ? `;box-shadow:0 0 8px ${f2}` : ""}${a.frame === "square" ? ";border-radius:30%" : ""}`;
  return { name, face };
}

/// the colours a person's name is written in, for Echo: none = the text colour, one, or a gradient's two or three
export function nameInk(p) {
  const t = themeOf(p), ok = (c) => (COLOR.test(String(c || "").toLowerCase()) ? String(c).toLowerCase() : ""), n = t.name, color = ok(p.color) || "#7c5cff";
  return n.style === "grad" ? [n.g1 || color, n.g2 || ok(p.color2) || tint(color), n.g3].filter(Boolean) : n.ink ? [n.ink] : [];
}

/// the starter looks offered this month (the seasonal ones only in their months)
export function presetsNow(month = new Date().getUTCMonth() + 1) {
  return Object.entries(PRESETS).filter(([, x]) => !x.months || x.months.includes(month));
}
