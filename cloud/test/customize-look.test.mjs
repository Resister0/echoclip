// The Look part of /customize, pressed without a browser: what a starter look keeps, see-through boxes and back, one switch for
// the background picture, and a colour on top of the page that counts again.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";
import { BOX_KEYS, cleanTheme, DEFAULT, pageColours, PRESETS, SCHEMA } from "../src/theme.js";

const src = readFileSync(new URL("../site/customize-theme.js", import.meta.url), "utf8"), plain = (x) => JSON.parse(JSON.stringify(x));
/// the page with this look; press(what, value) = a click on the button with data-<what>, pick(part, key, value) = a field
function page(theme, { bg = "/u/a/bg?v=1" } = {}) {
  const on = {}, bodies = {}, sec = { addEventListener: (k, f) => { on[k] = f; }, querySelector: () => null };
  const root = { querySelector: (q) => (q === "#th" ? sec : (/data-body="(\w+)"/.exec(q) || [])[1] ? (bodies[/data-body="(\w+)"/.exec(q)[1]] ||= {}) : null) };
  const ctx = { window: { czTry: { on: () => false, has: () => false, drawn: () => { }, html: () => "", wire: () => { } } }, document: { getElementById: () => null }, addEventListener: () => { }, setTimeout: () => 0, clearTimeout: () => { } };
  vm.runInNewContext(src, ctx);
  const look = { theme: cleanTheme(theme), theme_fields: SCHEMA, theme_boxes: BOX_KEYS, theme_none: DEFAULT, bg, presets: Object.fromEntries(Object.entries(PRESETS).map(([k, x]) => [k, { name: x.name, theme: cleanTheme(x.t) }])) };
  const html = ctx.window.czTheme.html(look, true);
  let n = 0;
  ctx.window.czTheme.wire(root, () => { n++; });
  const el = (what, v) => ({ dataset: { [what]: v ?? "" }, closest: (q) => (q === `[data-${what}]` ? el(what, v) : null) });
  return { html, root, bodies, t: () => plain(ctx.window.czTheme.value()), changes: () => n, colour: (k, c) => ctx.window.czTheme.pageColour(root, k, c),
    press: (what, v) => on.click({ target: el(what, v) }),
    tick: (part, k, v) => on.input({ target: { type: "checkbox", checked: v, dataset: { k }, closest: (q) => (q === "[data-part]" ? { dataset: { part } } : null) } }) };
}

test("a starter look brings its colours and leaves sizes and the background's settings alone", () => {
  const mine = { head: { height: "tall" }, col: { width: "wide" }, page: { dim: 20, blur: 6, full: true }, badges: { chip: true }, btn: { corner: "round" } };
  for (const k of Object.keys(PRESETS)) {
    const p = page(mine), own = cleanTheme(PRESETS[k].t);
    p.press("pre", k);
    const t = p.t();
    assert.deepEqual([t.head.height, t.col.width, t.page.dim, t.page.blur, t.page.full, t.page.fixed, t.badges.chip, t.btn.corner], ["tall", "wide", 20, 6, true, true, true, "round"], k);
    assert.deepEqual([t.head.c1, t.head.c2, t.box, t.name, t.btn.bg, t.page.bg], [own.head.c1, own.head.c2, plain(own.box), plain(own.name), own.btn.bg, own.page.bg], k);
  }
});

test("see-through boxes can be made solid again, also after a save", () => {
  const p = page({});
  assert.match(p.html, /data-glass>Use</);
  p.press("glass");
  const thin = p.t();
  assert.deepEqual([thin.box.alpha, thin.head.alpha, thin.page.full, thin.page.fixed], [35, 35, true, true]);
  // saved and opened again: no step back left
  const q = page({ ...thin, box: { ...thin.box, panel: "#224466" } });
  assert.match(q.html, /data-glass>Make solid</);
  q.press("glass");
  const t = q.t();
  assert.deepEqual([t.box.alpha, t.head.alpha], [DEFAULT.box.alpha, DEFAULT.head.alpha]);
  assert.deepEqual([t.box.panel, t.head.panel], ["#224466", ""], "a colour picked since then stays, the see-through one goes");
  assert.match(q.bodies.box.innerHTML, /data-glass>Use</);
  assert.ok(q.t().page.full, "the picture stays behind the whole page");
});

test("a starter look still offers see-through boxes, and a header set by hand keeps its strength", () => {
  for (const k of Object.keys(PRESETS)) { const p = page({}); p.press("pre", k); assert.match(page(p.t()).html, /data-glass>Use</, k); }
  const p = page({ box: { alpha: 30 }, head: { panel: "#331122", alpha: 40 } });
  p.press("glass");
  assert.deepEqual([p.t().box.alpha, p.t().head.alpha, p.t().head.panel], [100, 40, "#331122"]);
});

test("one switch for the background picture, and it can be turned off on a page that had only the second one on", () => {
  const p = page({ page: { fixed: true } });
  assert.match(p.html, /id="th-page-full" data-k="full" checked/);
  assert.doesNotMatch(p.html, /data-k="fixed"/);
  p.tick("page", "full", false);
  assert.deepEqual([p.t().page.full, p.t().page.fixed], [false, false]);
});

test("a page colour counts again after a starter look, on the page and on the card of a share link", () => {
  const p = page({});
  p.press("pre", "neon");
  const before = p.t(), n = p.changes(), me = { color: "#7c5cff", color2: "#00ff88" }, card = () => pageColours({ ...me, theme: JSON.stringify(p.t()) }, true);
  assert.equal(card().second, before.head.c2, "the starter look's own colours cover it");
  p.colour(2, "#00ff88");
  const t = p.t();
  assert.equal(p.changes(), n + 1);
  assert.deepEqual(t, { ...before, head: { ...before.head, c2: "#00ff88" }, av: { ...before.av, c2: "#00ff88" }, name: { ...before.name, g2: "#00ff88" } }, "only its own places change");
  assert.deepEqual(card(), { main: before.head.c1, second: "#00ff88" });
  p.colour(2, "#00ff88");
  assert.equal(p.changes(), n + 1, "the same colour again is no change");
  p.colour(1, "#2fa8e0");
  assert.deepEqual(card(), { main: "#2fa8e0", second: "#00ff88" });
  // none, and then one again: the places are empty now and follow the profile's own
  p.colour(2, "");
  assert.equal(p.t().head.c2, "");
  me.color2 = "#f0192e";
  assert.equal(card().second, "#f0192e");
});

test("every box in the list of single looks has its name", () => {
  assert.doesNotMatch(page({}).html, /undefined/);
});
