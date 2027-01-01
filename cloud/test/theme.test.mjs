// The profile theme: only checked values are kept, older profiles look the same as before, and the CSS never carries
// anything a person typed.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { cleanTheme, columnFill, nameLook, pageColours, seasonInk, presetsNow, themeOf, themeColumns, themeCss, DEFAULT, PRESETS, SCHEMA } from "../src/theme.js";
import { appLook, frameOf } from "../src/applook.js";
import { SIZES } from "../src/parts.js";

const d = { color: "#7c5cff", color2: "", ink: "#fff", inkOf: () => "#000", pro: true, banner: false, bg: false };

test("colours are #rrggbb or empty, anything else is dropped", () => {
  const t = cleanTheme({ page: { bg: "#AABBCC" }, box: { panel: "red", border: "#12345", title: "#123456;}body{x" }, name: { ink: "" } });
  assert.equal(t.page.bg, "#aabbcc");
  assert.equal(t.box.panel, DEFAULT.box.panel);
  assert.equal(t.box.border, DEFAULT.box.border);
  assert.equal(t.box.title, DEFAULT.box.title);
  assert.equal(t.name.ink, "");
});

test("numbers are clamped and rounded, choices come from the list", () => {
  const t = cleanTheme({ page: { dim: 400, blur: -3 }, box: { gs: 55.6, corner: "xl", bw: "2" }, col: { width: "huge" }, name: { weight: "700", angle: "1e3" } });
  assert.equal(t.page.dim, 90);
  assert.equal(t.page.blur, 0);
  assert.equal(t.box.gs, 56);
  assert.equal(t.box.bw, 2);
  assert.equal(t.box.corner, "l");
  assert.equal(t.col.width, "normal");
  assert.equal(t.name.weight, "700");
  assert.equal(t.name.angle, 360);
  assert.equal(cleanTheme({ page: { dim: "abc" } }).page.dim, DEFAULT.page.dim);
});

test("unknown parts, fields and boxes are dropped", () => {
  const t = cleanTheme({ evil: { a: 1 }, page: { css: "x", bg: "#000000" }, boxes: { games: { panel: "#111111", url: "x" }, header: { panel: "#222222" } } });
  assert.equal(t.evil, undefined);
  assert.equal(t.page.css, undefined);
  assert.deepEqual(t.boxes, { games: { panel: "#111111" } });
  assert.deepEqual(Object.keys(t).sort(), [...Object.keys(SCHEMA), "boxes"].sort());
});

test("a save only changes what it sends; a box set to null goes back to the shared look", () => {
  const first = cleanTheme({ page: { bg: "#101010" }, boxes: { games: { border: "#ff0000" }, setup: { title: "#00ff00" } } });
  const next = cleanTheme({ name: { style: "grad" }, boxes: { games: null } }, first);
  assert.equal(next.page.bg, "#101010");
  assert.equal(next.name.style, "grad");
  assert.deepEqual(next.boxes, { setup: { title: "#00ff00" } });
  assert.deepEqual(cleanTheme({}, first).boxes, first.boxes);
});

test("an older profile maps onto the theme 1:1", () => {
  assert.equal(themeOf({}).av.frame, "none");
  assert.equal(themeOf({ ring: 1, ringstyle: "turn" }).av.frame, "ring");
  assert.equal(themeOf({ ring: 1, ringstyle: "still" }).av.turn, false);
  assert.equal(themeOf({ ring: 1, ringstyle: "glow" }).av.frame, "glow");
  assert.equal(themeOf({ grad: 1 }).name.style, "grad");
  assert.equal(themeOf({ theme: "not json" }).page.dim, DEFAULT.page.dim);
  // a square frame stays square when Echo's tab only says "ring on"
  const sq = JSON.stringify(cleanTheme({ av: { frame: "square" } }));
  assert.equal(themeOf({ ring: 1, ringstyle: "turn", theme: sq }).av.frame, "square");
  assert.equal(themeOf({ ring: 0, theme: sq }).av.frame, "none");
});

// 1 Jan 2027: as high as the whole page, the picture was blown up until only its middle was left
test("a picture behind the whole page is as big as the window, whichever of the two old switches is on", () => {
  const css = (full, fixed) => themeCss(cleanTheme({ page: { full, fixed } }), { color: "#7c5cff", pro: true, bg: true });
  assert.match(css(true, false), /\.bgclip\{position:fixed;inset:0;height:auto\}/);
  assert.equal(css(true, false), css(true, true)); assert.equal(css(false, true), css(true, true));
  assert.doesNotMatch(css(false, false), /\.bgclip\{/);
});

test("the older columns follow the theme", () => {
  assert.deepEqual(themeColumns(cleanTheme({ av: { frame: "glow" }, name: { style: "grad" } })), { grad: 1, ring: 1, ringstyle: "glow" });
  assert.deepEqual(themeColumns(cleanTheme({ av: { frame: "square", turn: false } })), { grad: 0, ring: 1, ringstyle: "still" });
  assert.deepEqual(themeColumns(DEFAULT), { grad: 0, ring: 0, ringstyle: "turn" });
});

test("the default theme only turns the frame off: an untouched page looks as before", () => {
  assert.match(themeCss(cleanTheme({}), d), /^\.ring\{padding:4px;background:none;animation:none\}@media\(prefers-reduced-motion:reduce\)\{[^}]*\}\}$/);
});

test("glow and effects only show with Premium", () => {
  const t = cleanTheme({ box: { gs: 80, glow: "#ff0000" }, fx: { pulse: true }, name: { glow: 50 } });
  assert.match(themeCss(t, d), /box-shadow/);
  const free = themeCss(t, { ...d, pro: false });
  assert.doesNotMatch(free, /box-shadow|pulse|drop-shadow/);
});

test("every preset is a clean theme and its CSS only has checked values", () => {
  for (const [k, p] of Object.entries(PRESETS)) {
    const t = cleanTheme(p.t);
    assert.deepEqual(cleanTheme(t), t, k);
    // the Frost frame's own drawing is the one address allowed in there
    const css = themeCss(t, d).replace(/url\("data:image\/svg\+xml,[\w%.()-]+"\)/, "");
    assert.doesNotMatch(css, /url\(|expression|<|javascript/i, k);
  }
});

test("nothing typed reaches the CSS", () => {
  const bad = "#fff}body{background:url(//x.example/a)}";
  const t = cleanTheme({ page: { bg: bad }, box: { panel: bad, corner: "l;x" }, boxes: { games: { title: bad } }, btn: { bg: bad } });
  assert.doesNotMatch(themeCss(t, d), /url|x\.example/);
});

test("a name looks the same outside the profile page; the frame needs Premium", () => {
  assert.deepEqual(nameLook({ color: "#7C5CFF" }, true), { name: "", face: "" });
  const g = nameLook({ color: "#7c5cff", grad: 1 }, false);
  assert.match(g.name, /^background:linear-gradient\(90deg,#7c5cff,#[0-9a-f]{6}\)/);
  assert.equal(g.face, "");
  const theme = JSON.stringify(cleanTheme({ av: { frame: "ring", c1: "#ff0000" } }));
  assert.match(nameLook({ color: "#7c5cff", ring: 1, theme }, true).face, /#ff0000/);
  assert.equal(nameLook({ color: "#7c5cff", ring: 1, theme }, false).face, "");
  // both ring colours show outside the profile page too, like the profile and the hover card
  const two = JSON.stringify(cleanTheme({ av: { frame: "ring", c1: "#5b2bff", c2: "#4ee26e" } }));
  const face = nameLook({ color: "#7c5cff", ring: 1, theme: two }, true).face;
  assert.match(face, /conic-gradient\(#5b2bff,#4ee26e 35%/);
  assert.match(face, /margin:-4px/, "takes no more room than before");
  const dbl = JSON.stringify(cleanTheme({ av: { frame: "double", c1: "#5b2bff", c2: "#4ee26e" } }));
  assert.match(nameLook({ color: "#7c5cff", ring: 1, theme: dbl }, true).face, /^box-shadow:.*#5b2bff.*#4ee26e/);
  assert.doesNotMatch(JSON.stringify(nameLook({ color: "red;}x{", color2: "url(x)", grad: 1 }, true)), /url|red;|x\{/);
});

test("seasonal looks only in their months; new frames keep the ring on in Echo's tab", () => {
  assert.ok(presetsNow(12).some(([k]) => k === "winter"));
  assert.ok(!presetsNow(4).some(([k]) => k === "winter" || k === "summer"));
  const dbl = cleanTheme({ av: { frame: "double" } });
  assert.equal(themeColumns(dbl).ring, 1);
  assert.equal(themeOf({ ring: 1, ringstyle: "turn", theme: JSON.stringify(dbl) }).av.frame, "double");
  assert.match(themeCss(cleanTheme({ av: { frame: "dashed", c1: "#00ff00" } }), d), /dashed #00ff00/);
});

test("text on a colour follows the Echo app: white unless white is too faint, buttons fill flat", async () => {
  const { onColour, buttonFill } = await import("../src/theme.js");
  assert.equal(onColour("#ff2bd6"), "#ffffff");
  assert.equal(onColour("#7c5cff"), "#ffffff");
  assert.equal(onColour("#5ab8ff"), "#0d0d10");
  assert.equal(onColour("#ffd54a"), "#0d0d10");
  assert.equal(onColour("bad"), "#ffffff");
  assert.equal(buttonFill("#7c5cff"), "#7c5cff");
});

// The header row is as tall as the picture's box, and the name hangs from its bottom: a frame that takes more or less
// room moved the name up or down (off: 128 px, ring: 136, double: 134, dashed: 140 - a name sat up to 12 px higher on one
// page than on another, 21 Dec 2026). Every frame takes the same 4 px a side.
test("every frame takes the same room around the picture", () => {
  const side = (css) => {
    const last = (re, start) => { let v = start; for (const m of css.matchAll(/\.ring\{([^}]*)\}/g)) { const f = m[1].match(re); if (f) v = Number(f[1]); } return v; };
    return last(/(?:^|;)padding:(-?\d+)(?:px)?(?:;|$)/, 4) + last(/(?:^|;)border:(\d+)px/, 0) + last(/(?:^|;)margin:(-?\d+)(?:px)?(?:;|$)/, 0);
  };
  for (const frame of ["none", "ring", "square", "glow", "double", "dashed"]) {
    assert.equal(side(themeCss(cleanTheme({ av: { frame } }), d)), 4, frame);
    assert.equal(side(themeCss(cleanTheme({ av: { frame } }), { ...d, pro: false })), 4, frame + ", free");
  }
});

// "Turns slowly" did nothing on Double and Dashed: the turn only moved the colours of the ring's own gradient, and those two
// had none (22 Dec 2026). Now their lines turn, on the site and in Echo.
test("double and dashed frames turn, and stand still when that's off", () => {
  const css = (frame, turn, o = {}) => themeCss(cleanTheme({ av: { frame, turn, c1: "#ff0000", c2: "#00ff00" } }), { ...d, ...o });
  assert.match(css("double", true), /\.ring:before\{[^}]*conic-gradient\(from var\(--a\)[^}]*animation:ring /);
  assert.match(css("dashed", true), /\.ring:before\{[^}]*dashed #ff0000[^}]*animation:dashes .*@keyframes dashes/);
  assert.match(css("dashed", true), /prefers-reduced-motion:reduce\)\{[^}]*\.ring:before/);
  for (const frame of ["double", "dashed"]) {
    assert.doesNotMatch(css(frame, false), /\.ring:before\{/);
    assert.doesNotMatch(css(frame, true, { pro: false }), /\.ring:before\{/);
    const a = cleanTheme({ av: { frame, turn: true, c1: "#ff0000" } }).av;
    assert.equal(frameOf(a, "#7c5cff", "", true).turn, true);
    assert.equal(frameOf({ ...a, turn: false }, "#7c5cff", "", true).turn, false);
    assert.equal(frameOf(a, "#7c5cff", "", false).turn, false);
  }
});

test("the small things take the buttons' colour, else the boxes' edge, and never one too dark to see", () => {
  const of = (x) => /--pt:(#[0-9a-f]{6})/.exec(themeCss(cleanTheme(x), d))?.[1] || "";
  assert.equal(of({ btn: { bg: "#c81e2e" }, box: { border: "#00ff88" } }), "#c81e2e");
  assert.equal(of({ box: { border: "#00ff88" } }), "#00ff88");
  assert.equal(of({ btn: { bg: "#101010" } }), "", "falls back to the page's colour");
});

test("the column's blur is never higher than the window, and only over a background picture", () => {
  const t = cleanTheme({ col: { panel: "#120709", alpha: 60, glass: 6 } });
  const css = themeCss(t, { ...d, bg: true });
  assert.doesNotMatch(/main\.xp:before\{[^}]*\}/.exec(css)[0], /backdrop-filter/, "the column is as high as the page");
  assert.match(css, /\.glass i\{[^}]*height:min\(100vh,100%\)[^}]*backdrop-filter:blur\(6px\)/);
  assert.doesNotMatch(themeCss(t, { ...d, bg: false }), /backdrop-filter:blur\(6px\)/);
});

test("the page column shows on a plain page: its own colour is never the page's", () => {
  const light = (h) => [1, 3, 5].reduce((n, i) => n + parseInt(h.slice(i, i + 2), 16), 0);
  for (const bg of ["", "#050a14", "#17120e"]) {
    const t = cleanTheme({ page: { bg }, col: { alpha: 100 } }), c = columnFill(t, false);
    assert.ok(light(c) - light(bg || "#0a0a0a") >= 45, `${bg}: ${c}`);
    assert.ok(themeCss(t, { ...d, bg: false }).includes(c));
  }
  assert.equal(columnFill(cleanTheme({ col: { alpha: 60 } }), true), "#0c0c0f", "dark over a picture");
  assert.equal(columnFill(cleanTheme({ col: { alpha: 60, panel: "#120709" } }), false), "#120709", "a picked colour stays");
});

test("the preview on Customise is as wide as the widest page column", () => {
  const css = readFileSync(new URL("../site/sub.css", import.meta.url), "utf8");
  assert.equal(Number(/\.cz-pvw iframe \{[^}]*width: (\d+)px/.exec(css)[1]), SIZES.width.wide);
});

test("the badges' dark backing takes no room: they stay where they are without it", () => {
  const r = /\.bds\{([^}]*)\}/.exec(themeCss(cleanTheme({ badges: { chip: true } }), d))[1], px = (k) => Number(new RegExp(`(?:^|;)${k}:(-?\\d+)px`).exec(r)[1]);
  assert.equal(px("padding") + px("border") + px("margin"), 0);
});

test("a page's two colours are its look's, else the profile's own", () => {
  const of = (theme, x = {}, pro = true) => pageColours({ color: "#2fa8e0", theme: JSON.stringify(theme), ...x }, pro);
  assert.deepEqual(of(PRESETS.darkred.t), { main: "#9e1622", second: "#3a0a10" }, "the red look on a blue profile is red");
  assert.deepEqual(of({}), { main: "#2fa8e0", second: "" });
  assert.deepEqual(of({}, { color2: "#f0192e" }), { main: "#2fa8e0", second: "#f0192e" });
  assert.deepEqual(of({}, { color2: "#f0192e" }, false), { main: "#2fa8e0", second: "" }, "the second colour is part of Premium");
  assert.deepEqual(of({ head: { c1: "#c81e2e" } }, { color2: "#f0192e" }), { main: "#c81e2e", second: "#f0192e" }, "the header draws it next to the look's colour");
  assert.deepEqual(of({ btn: { bg: "#c81e2e" } }), { main: "#c81e2e", second: "" }, "only the buttons were coloured");
  assert.equal(of({ head: { c1: "#0a0a0a" } }).main, "#2fa8e0", "one too dark to see is passed over");
  assert.deepEqual(pageColours({ color: "red;}", theme: "{broken" }, true), { main: "#7c5cff", second: "" });
});

test("the Frost frame has its own colours until some are picked, and an Echo without it draws a ring in them", () => {
  const t = cleanTheme({ av: { frame: "frost" } }), css = themeCss(t, d);
  assert.ok(css.includes("#d4f1ff") && css.includes("dashes") && css.includes("data:image/svg+xml,"));
  assert.deepEqual([seasonInk(t.av).c1, t.av.c1], ["#d4f1ff", ""], "what's saved stays empty: another frame has the page's colour again");
  assert.equal(seasonInk({ frame: "frost", c1: "#ff0000", c2: "" }).c1, "#ff0000");
  assert.equal(seasonInk({ frame: "ring", c1: "", c2: "" }).c1, "");
  assert.deepEqual([frameOf(t.av, "#7c5cff", "", true).kind, frameOf(t.av, "#7c5cff", "", true).stops[0]], ["frost", "#d4f1ff"]);
  assert.ok(!themeCss(t, { ...d, pro: false }).includes("svg"), "with Echo Premium only");
});
