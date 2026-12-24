// A profile's look for Echo: the same theme the site turns into CSS (theme.js themeCss), worked out to plain colours and
// numbers, so Echo only draws and never decides. Colours are "#rrggbb" or "#rrggbbaa", sizes px, times seconds.
// A look field added to the site belongs here too: applook.test.mjs fails when a field changes the page's CSS and not this.
import { BOX_KEYS, CORNER, SPEED, buttonFill, columnFill, onColour, seasonInk, themeOf, tint, tintOf, withA } from "./theme.js";
import { SIZES } from "./parts.js";

/// fields the site draws and Echo doesn't, each with why
export const NOT_IN_ECHO = { "col.glass": "Echo has no live blur; a little more of the panel's colour instead" };

const glowOf = (b, base, k = 0.5) => ({ r: Math.round(b.gs * k), c: withA(b.glow || b.border || base, 0.25 + b.gs / 160) });
/// one box over the look it starts from, the way the CSS lays the rules over each other
function boxOver(b, from, base, pro) {
  const o = { ...from };
  if (b.panel || b.alpha !== undefined) o.fill = withA(b.panel || "#131316", (b.alpha ?? 100) / 100);
  if (b.border || b.bw !== undefined) { o.edge = b.border || "#ffffff1c"; o.bw = b.bw ?? 1; }
  if (b.corner) o.r = CORNER[b.corner];
  if (pro && b.gs) o.glow = glowOf(b, base);
  if (b.title) o.title = b.title;
  if (b.text) o.text = b.text;
  return o;
}

/// the frame around a picture. stops = its colours round the picture at 0, .35, .7, .85 and 1 turn
export function frameOf(av, color, color2, pro) {
  const a = seasonInk(av);
  const f1 = a.c1 || color, f2 = a.c2 || color2 || "#ffffffb0", kind = pro ? a.frame : "none";
  return { kind, stops: kind === "none" ? [] : [f1, f2, f1, `${a.c2 || f1}aa`, f1], c1: f1, c2: a.c2 || f1, turn: kind !== "none" && a.turn,
    glow: kind !== "none" && a.glow && kind !== "glow" ? { r: Math.round(a.glow * 0.4), c: withA(f1, 0.3 + a.glow / 200) } : null,
    beat: kind === "glow" ? { r: 18 + Math.round(a.glow * 0.3), c: withA(f1, 0.67) } : null };
}
/// the same for a small picture in a list (Community, comments): nothing when there is no frame to draw. p = a profile's row
export function smallFrame(p, pro) {
  const a = themeOf(p).av, hex = (c) => (/^#[0-9a-f]{6}$/i.test(c || "") ? c : "");
  if (!pro || a.frame === "none") return {};
  const { kind, stops, c2, turn } = frameOf(a, hex(p.color) || "#7c5cff", hex(p.color2), true);
  return { ring: { kind, stops, c2, turn: turn && !!a.turn } };
}

export function appLook(l) {
  const { color, color2, pro, theme: t } = l, c2 = color2 || color, p = t.page, h = t.head, n = t.name, a = t.av, bx = t.box;
  const picture = !!l.bg, moving = l.bgType.startsWith("video/");
  const page = { fill: p.bg || "#0a0a0a", width: SIZES.width[t.col.width],
    pic: moving ? l.bgStill : l.bg, video: moving ? l.bg : "", show: picture ? Math.round((1 - (p.dim / 100) * 0.6) * 100) / 100 : 0, blur: picture ? p.blur : 0,
    // over the picture: one even layer when it covers the page or stays put, else it fades into the page's colour
    veil: picture && (p.full || p.fixed) ? withA(p.bg || "#0a0a0a", p.dim / 100) : "", full: picture && (p.full || p.fixed), fixed: picture && p.fixed,
    col: t.col.alpha > 0 ? withA(columnFill(t, picture), Math.min(1, (t.col.alpha + (t.col.glass ? 6 : 0)) / 100)) : "" };
  // the header stands on a card only over a picture, or when its own colour was picked
  const shared = h.panel || bx.panel, carded = picture || !!h.panel;
  const head = { h: SIZES.head[h.height], c1: withA(h.c1 || color, 0.8), c2: h.c1 || h.c2 ? withA(h.c2 || c2, 0.7) : withA(c2, color2 ? 0.7 : 0.4), banner: l.banner,
    card: carded ? withA(shared || "#0c0c0f", shared || h.alpha !== 95 ? h.alpha / 100 : 0.95) : "", edge: carded ? "#ffffff1a" : "",
    glow: pro && bx.gs && carded ? glowOf(bx, color) : null };
  const frame = frameOf(a, color, color2, pro);
  const name = { colors: n.style === "grad" ? [n.g1 || color, n.g2 || color2 || tint(color), n.g3].filter(Boolean) : [n.ink || "#f5f5f7"], angle: n.angle, weight: Number(n.weight),
    glow: pro && n.glow ? { r: Math.round(n.glow * 0.16), c: withA(n.g1 || n.ink || color, 0.4 + n.glow / 250) } : null };
  // the boxes: the shared look, then each box's own
  const plain = { fill: picture ? "#131316f0" : "#131316", edge: "#ffffff1c", bw: 1, r: SIZES.box, title: "", text: "", glow: null };
  const all = boxOver({ ...bx, alpha: bx.alpha === 100 ? undefined : bx.alpha, bw: bx.bw === 1 && !bx.border ? undefined : bx.bw }, plain, color, pro);
  const own = {};
  for (const k of BOX_KEYS) if (t.boxes[k] || l.boxPics[k]) own[k] = { ...boxOver(t.boxes[k] || {}, all, color, pro), pic: l.boxPics[k] || "" };
  const g = pro && bx.gs ? glowOf(bx, color) : null;
  const clip = { edge: bx.border || "#ffffff1f", bw: bx.border ? bx.bw : 1, glow: g, over: g ? { r: Math.round(g.r * 1.4), c: withA(bx.glow || bx.border || color, Math.min(1, 0.35 + bx.gs / 140)) } : null };
  const b = t.btn, btn = { fill: buttonFill(b.bg || color), ink: b.ink || onColour(b.bg || color), r: b.corner === "round" ? 999 : b.corner === "m" ? 10 : CORNER[b.corner] - 4 };
  return { color, ink: onColour(color), page, head, frame, name, chip: t.badges.chip, box: all, boxes: own, clip, btn,
    tint: tintOf(t, color), line: b.bg || (b.ink ? color : bx.border || color), lead: bx.title || color,
    fx: { pulse: pro && t.fx.pulse, shine: pro && t.fx.shimmer, drift: pro && t.fx.shift, s: SPEED[t.fx.speed] || SPEED.normal } };
}
